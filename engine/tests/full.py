#!/usr/bin/env python3
"""Fill the disk under a server to its last byte, and make room again.

    python3 engine/tests/full.py SERVER [PLUGIN [log | replica]]

SERVER  a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN  where ha_mysup.so is, engine/build by default
log     the server's binary log is in the store, too: whatever is there is in
        the log, and nothing else is, as a replica has it that begins when all
        is over
replica it is a replica's disk, whose store has its log, too, and which applies
        several transactions at once: whenever it was stopped by the full disk
        and goes on, it has every transaction once, in the primary's order

The store is given a filesystem of its own, 160 MB in a file, which wants
root and a loop device. While that is full:

- a write is refused and undone, or answered and there: also after the
  server has been killed;
- reads go on, and the server stays up;
- a table is renamed and dropped all the same, and one whose ALTER is
  refused is there as it was, with nothing left of the ALTER;
- a transaction that was prepared is committed or rolled back, by its own
  session or another, or by the next server, which starts on the full disk.

With room again, writes go on without a restart.
"""

import os
import shutil
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
import phases  # noqa: E402
from client import Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

# What a read ends with that is under way when a commit fails for good and the
# store is opened again. The next one is answered.
ENDED = "the store failed and was opened again"

WORK = "/var/tmp/mysup-bench/engine-full"
DISK = WORK + "/disk"
SIZE = 160 << 20
ROWS = 40       # that a statement inserts, or changes
LARGE = ("large0", "large1")    # transactions


def run(*command):
    subprocess.run(command, check=True, capture_output=True)


def fill():
    """To the last byte."""
    with open(DISK + "/ballast", "ab", buffering=0) as f:
        for step in (1 << 20, 4096, 1):
            try:
                while True:
                    f.write(b"b" * step)
            except OSError:
                pass


class Writer(threading.Thread):
    """Inserts and changes blocks of rows, and knows what each came to."""

    def __init__(self, sock, who):
        super().__init__(daemon=True)
        self.s, self.who = Session(sock, "d", timeout=120), who
        self.told, self.refused, self.wrong = {}, [], None
        self.stop = False

    def step(self, n):
        block = self.who * 1000 + n % 40
        if block in self.told:
            sql = f"UPDATE t SET k = k + 1, p = REPEAT(SHA2(RAND(), 512), 3) " \
                  f"WHERE block = {block}"
        else:
            sql = f"INSERT INTO t SELECT {block}, seq, 1, " \
                  f"REPEAT(SHA2(RAND(), 512), 3) FROM seq_1_to_{ROWS}"
        a = self.s.ask(sql)
        if a.error:
            self.refused.append(str(a.error))
        else:
            self.told[block] = self.told.get(block, 0) + 1

    def run(self):
        n = 0
        try:
            while not self.stop:
                self.step(n)
                n += 1
        except Exception as e:  # noqa: BLE001: told to the main thread
            self.wrong = f"writer {self.who}: {e!r}"


class Changer(threading.Thread):
    """Copies, renames and drops tables."""

    def __init__(self, sock, who):
        super().__init__(daemon=True)
        self.s, self.who = Session(sock, "d", timeout=120), who
        self.stop, self.wrong = False, None
        self.done, self.refused = 0, []

    def turn(self, n):
        a, b, c = (f"{x}{self.who}" for x in "abc")
        if self.s.ask(f"CREATE TABLE {c} LIKE {a}").error is None:
            self.s.sql(f"DROP TABLE {c}")
        refused = self.s.ask(f"ALTER TABLE {a} FORCE, ALGORITHM=COPY").error
        if refused:
            self.refused.append(str(refused))
        self.s.sql(f"RENAME TABLE {a} TO {b}")
        self.s.sql(f"RENAME TABLE {b} TO {a}")
        for _ in range(5):
            got = self.s.ask(f"SELECT COUNT(*), SUM(v) FROM {a}")
            if ENDED not in str(got.error):
                break
        if got.error or got.rows != [["500", "125250"]]:
            self.wrong = f"{a} has {got.error or got.rows}"
            self.stop = True
        self.done += 1

    def run(self):
        try:
            while not self.stop:
                self.turn(self.done)
        except Exception as e:  # noqa: BLE001: told to the main thread
            self.wrong = f"changer {self.who}: {e!r}"


class Preparer(threading.Thread):
    """Prepares blocks of rows and decides them, itself or by another session. A
    transaction that is prepared has to be decided, whatever the disk has."""

    def __init__(self, sock, who):
        super().__init__(daemon=True)
        self.sock, self.who = sock, who
        self.told, self.refused, self.wrong = {}, [], None
        self.committed = self.undone = self.taken = 0
        self.left, self.stop, self.longest = None, False, 0.0

    def decide(self, s, sql):
        """Until its own session has left it the server knows of no such
        transaction, whatever engine it is in."""
        began = time.monotonic()
        until = began + 20
        while True:
            error = s.ask(sql).error
            if not error:
                self.longest = max(self.longest, time.monotonic() - began)
                return
            if "XAER_NOTA" not in str(error) or time.monotonic() > until:
                raise RuntimeError(f"{sql}: {error}")
            time.sleep(0.001)

    def step(self, n):
        block, name = self.who * 1000 + n % 40, f"'x{self.who}-{n}'"
        s = Session(self.sock, "d", timeout=120)
        s.sql(f"XA START {name}")
        if block in self.told:
            sql = f"UPDATE t SET k = k + 1, p = REPEAT(SHA2(RAND(), 512), 3) " \
                  f"WHERE block = {block}"
        else:
            sql = f"INSERT INTO t SELECT {block}, seq, 1, " \
                  f"REPEAT(SHA2(RAND(), 512), 3) FROM seq_1_to_{ROWS}"
        error = s.ask(sql).error
        # After an error that ended the transaction there is nothing to prepare.
        error = s.ask(f"XA END {name}").error or error
        error = error or s.ask(f"XA PREPARE {name}").error
        if error:
            self.refused.append(str(error))
            s.ask(f"XA ROLLBACK {name}")
            s.close()
            return
        self.left = (block, name)
        if self.stop:
            s.close()
            return
        if n % 3 == 0:
            s.close()
            s = Session(self.sock, "d", timeout=120)
            self.taken += 1
        if n % 4 == 3:
            self.decide(s, f"XA ROLLBACK {name}")
            self.undone += 1
        else:
            self.decide(s, f"XA COMMIT {name}")
            self.told[block] = self.told.get(block, 0) + 1
            self.committed += 1
        self.left = None
        s.close()

    def run(self):
        n = 0
        try:
            # The last one is left to the next server.
            while self.left is None:
                self.step(n)
                n += 1
        except Exception as e:  # noqa: BLE001: told to the main thread
            self.wrong = f"preparer {self.who}: {e!r}"


def prepare_large(sock, name):
    """Some megabytes, by a session that leaves them to another."""
    s = Session(sock, "d", timeout=60)
    s.sql(f"XA START '{name}'")
    s.sql(f"INSERT INTO large SELECT {LARGE.index(name)}, seq, "
          "REPEAT(SHA2(RAND(), 512), 3) FROM seq_1_to_6000")
    s.sql(f"XA END '{name}'")
    s.sql(f"XA PREPARE '{name}'")
    s.close()


def decide_large(sock, name):
    s = Session(sock, "d", timeout=20)
    until = time.monotonic() + 20
    while True:
        try:
            error = s.ask(f"XA COMMIT '{name}'").error
        except OSError as e:
            error = e
        if not error:
            break
        if "XAER_NOTA" not in str(error) or time.monotonic() > until:
            sys.exit(f"the disk is full, and {name} is not committed: {error!r}")
        time.sleep(0.01)
    s.close()


def look(s, writers, when):
    """Every block is what its writer was told last."""
    want = {b: k for w in writers for b, k in w.told.items()}
    for index in ("PRIMARY", "k"):
        rows = s.sql("SELECT block, MIN(k), MAX(k), COUNT(*) FROM t "
                     f"FORCE INDEX ({index}) WHERE k > 0 GROUP BY block")
        if any(r[1] != r[2] or r[3] != str(ROWS) for r in rows):
            sys.exit(f"{when}: a part of a statement: {rows}")
        got = {int(r[0]): int(r[1]) for r in rows}
        if got != want:
            more = {b: k for b, k in got.items() if want.get(b) != k}
            less = {b: k for b, k in want.items() if got.get(b) != k}
            sys.exit(f"{when}, by {index}: there is {more}, told was {less}")
    for table in ("t", "kept"):
        rows = s.sql(f"CHECK TABLE {table} EXTENDED")
        if rows[-1][-1] != "OK":
            sys.exit(f"{when}: {rows}")
    if s.sql("SELECT COUNT(*), SUM(v) FROM kept") != [["1000", "500500"]]:
        sys.exit(f"{when}: rows that nobody wrote have changed")


def make_disk(size=SIZE):
    if os.path.ismount(DISK):
        run("umount", DISK)
    shutil.rmtree(WORK, ignore_errors=True)
    os.makedirs(DISK)
    with open(WORK + "/image", "wb") as f:
        f.truncate(size)
    run("mkfs.ext4", "-q", "-m", "0", WORK + "/image")
    run("mount", "-o", "loop", WORK + "/image", DISK)


def make(server, plugin, name, settings, on_disk):
    inst = Instance(Flavor(server), f"{WORK}/{name}", "full-" + name)
    inst.write_cnf([
        ("plugin_dir", plugin), ("plugin-load-add", "ha_mysup.so"),
        ("plugin_maturity", "experimental"), ("innodb_buffer_pool_size", "16M"),
    ] + settings)
    inst.init()
    if on_disk:
        os.mkdir(DISK + "/store")
        os.symlink(DISK + "/store", inst.datadir + "/#mysup")
    return inst


# For the servers of one test that talk to each other.
PORT = 33391
NET = [("port", str(PORT)), ("bind-address", "127.0.0.1")]
ALONE = [("skip-networking", None)]


def follow(inst, start):
    r = Session(inst.sock, timeout=120)
    r.sql("CHANGE MASTER TO master_host='127.0.0.1', master_user='r', "
          f"master_port={PORT}, master_use_gtid=slave_pos, master_ssl=0, "
          "master_connect_retry=1")
    r.sql(start)
    return r


def user(s):
    s.sql("CREATE USER r@'127.0.0.1' IDENTIFIED BY ''")
    s.sql("GRANT ALL ON *.* TO r@'127.0.0.1'")


def status(r):
    """Whether its transactions are applied, and why not."""
    return r.sql("SELECT slave_sql_running = 'Yes', last_sql_error, last_io_error "
                 "FROM information_schema.slave_status")[0]


def same(one, other):
    """What differs between two servers' tables."""
    wrong = []
    names = [[r[0] for r in s.sql("SHOW TABLES IN d")] for s in (one, other)]
    if names[0] != names[1]:
        return [f"tables {names}"]
    for name in names[0]:
        rows = [s.sql(f"CHECKSUM TABLE d.{name} EXTENDED") for s in (one, other)]
        if rows[0] != rows[1]:
            wrong.append(f"{name}: {rows}")
    return wrong


def replica(server, plugin):
    """Transactions of all sizes, on a replica whose disk is full now and then."""
    log = phases.IN_MYSUP + [("log_slave_updates", "1")]
    primary = make(server, plugin, "primary", log + NET, False)
    copy = make(server, plugin, "replica", log + ALONE + [
        ("server_id", "2"), ("slave_parallel_threads", "8"), ("skip-slave-start", None),
        ("gtid_pos_auto_engines", "MYSUP"), ("innodb_flush_log_at_trx_commit", "2"),
    ], True)
    try:
        primary.start()
        copy.start()
        s = Session(primary.sock, timeout=120)
        user(s)
        s.sql("CREATE DATABASE d")
        for w in range(6):
            s.sql(f"CREATE TABLE d.t{w} (id INT PRIMARY KEY, k INT NOT NULL, "
                  "p VARCHAR(400), KEY (k)) ENGINE=MYSUP")
        stop, wrong = threading.Event(), []

        def write(w):
            try:
                c, n = Session(primary.sock, "d", timeout=120), 0
                while not stop.is_set():
                    rows = 200 if (n + w) % 9 == 0 else 1
                    c.sql(f"REPLACE INTO t{w} SELECT (seq * 7 + {n}) % 4000, {n}, "
                          f"REPEAT(SHA2(CONCAT({n}, seq), 512), 3) "
                          f"FROM seq_1_to_{rows}")
                    n += 1
                    time.sleep(0.03)
            except Exception as e:  # noqa: BLE001: told to the main thread
                wrong.append(f"writer {w}: {e!r}")
        r = follow(copy, "SET GLOBAL slave_parallel_mode='conservative'")
        r.sql("START SLAVE")
        writers = [threading.Thread(target=write, args=(w,)) for w in range(6)]
        for w in writers:
            w.start()
        stops, reasons = 0, set()
        for turn in range(12):
            time.sleep(1)
            fill()
            until = time.monotonic() + 5
            while time.monotonic() < until:
                now = status(r)
                if now[0] != "1":
                    break
                fill()
                time.sleep(0.05)
            os.remove(DISK + "/ballast")
            if now[0] != "1":
                stops += 1
                reasons.add(now[1])
            r.sql("STOP SLAVE")
            if turn == 5:
                r.sql("SET GLOBAL slave_parallel_mode='optimistic'")
            r.sql("START SLAVE")
        stop.set()
        for w in writers:
            w.join(60)
        if wrong:
            sys.exit(f"the primary: {wrong}")
        at, until = s.sql("SELECT @@gtid_binlog_pos")[0][0], time.monotonic() + 120
        while r.sql(f"SELECT MASTER_GTID_WAIT('{at}', 1)") != [["0"]]:
            now = status(r)
            if time.monotonic() > until:
                sys.exit(f"it does not get there: {now}")
            # The disk was full just before it went on last.
            if now[0] != "1":
                r.sql("STOP SLAVE")
                r.sql("START SLAVE")
        gtids = [[e[5].split("GTID ")[1].split()[0]
                  for name, *_ in t.sql("SHOW BINARY LOGS")
                  for e in t.sql(f"SHOW BINLOG EVENTS IN '{name}'") if e[2] == "Gtid"]
                 for t in (s, r)]
        differ = same(s, r)
        less = sorted(set(gtids[0]) - set(gtids[1]))
        if less or gtids[0] != gtids[1]:
            differ.append(f"{len(less)} of {len(gtids[0])} transactions are not in its "
                          f"log: {less[:5]}")
        if differ:
            sys.exit(f"a replica that was stopped {stops} times: " + "; ".join(differ))
        print(f"{len(gtids[0])} transactions, and a replica whose disk was full 12 times "
              f"and which stopped {stops} times has each of them, in order")
        for reason in sorted(reasons)[:4]:
            print("  ", reason[:200])
        if not stops:
            sys.exit("it was never stopped")
    finally:
        for inst in (primary, copy):
            inst.kill()
            inst.cgroup.destroy()
        run("umount", DISK)


def look_at_log(server, plugin, s):
    """A replica that reads all of the log has what is there."""
    copy = make(server, plugin, "replica", ALONE + [
        ("server_id", "2"), ("gtid_pos_auto_engines", "MYSUP")], False)
    try:
        copy.start()
        r = follow(copy, "START SLAVE")
        at = s.sql("SELECT @@gtid_binlog_pos")[0][0]
        if r.sql(f"SELECT MASTER_GTID_WAIT('{at}', 120)") != [["0"]]:
            sys.exit(f"the log cannot be read: {status(r)}")
        differ = same(s, r)
        prepared = [sorted(x[3] for x in t.sql("XA RECOVER")) for t in (s, r)]
        if prepared[0] != prepared[1]:
            differ.append(f"prepared: {prepared}")
        if differ:
            sys.exit("what is in the log is not what is there: " + "; ".join(differ))
        print(f"a replica has all of it, by the log up to {at}")
    finally:
        copy.kill()
        copy.cgroup.destroy()


def main():
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2
                             else os.path.join(HERE, "..", "build"))
    what = sys.argv[3] if len(sys.argv) > 3 else None
    # With the log in it, of which nothing is forgotten here, the store needs more: to
    # merge, it writes all of that once again first.
    make_disk({"log": 6 * SIZE, "replica": 3 * SIZE}.get(what, SIZE))
    if what == "replica":
        return replica(server, plugin)
    log = phases.IN_MYSUP + NET if what == "log" else ALONE
    inst = make(server, plugin, "server", log, True)
    try:
        inst.start()
        s = Session(inst.sock, timeout=120)
        user(s)
        s.sql("CREATE DATABASE d")
        s.sql("USE d")
        s.sql("CREATE TABLE kept (id INT PRIMARY KEY, v INT NOT NULL) ENGINE=MYSUP")
        s.sql("INSERT INTO kept SELECT seq, seq FROM seq_1_to_1000")
        s.sql("CREATE TABLE t (block INT, n INT, k INT NOT NULL, p VARCHAR(400), "
              "PRIMARY KEY (block, n), KEY (k)) ENGINE=MYSUP")
        s.sql("CREATE TABLE large (v INT, n INT, p VARCHAR(400), PRIMARY KEY (v, n)) "
              "ENGINE=MYSUP")
        for a in ("a0", "a1"):
            s.sql(f"CREATE TABLE {a} (id INT PRIMARY KEY, v INT NOT NULL) ENGINE=MYSUP")
            s.sql(f"INSERT INTO {a} SELECT seq, seq FROM seq_1_to_500")
        writers = [Writer(inst.sock, who) for who in range(3)]
        changers = [Changer(inst.sock, who) for who in range(2)]
        preparers = [Preparer(inst.sock, who) for who in range(3, 6)]
        for w in writers + changers + preparers:
            w.start()
        read, ended = 0, 0
        for turn in range(3):
            time.sleep(1)
            fill()
            until, was = time.monotonic() + 12, [len(w.refused) for w in writers]
            changed = [c.done for c in changers]
            while time.monotonic() < until:
                fill()
                error = s.ask("SELECT COUNT(*) FROM t WHERE block < 2000").error
                if error and ENDED not in str(error):
                    sys.exit(f"the disk is full, and a read has {error}")
                read, ended = read + 1, ended + bool(error)
                time.sleep(0.2)
            if any(len(w.refused) == n for w, n in zip(writers, was)):
                sys.exit("the disk is full, and nobody was refused")
            if any(c.wrong or c.done == n for c, n in zip(changers, changed)):
                sys.exit(f"the disk is full, and {[c.wrong or c.done for c in changers]}")
            if any(p.wrong for p in preparers):
                sys.exit(f"the disk is full, and {[p.wrong for p in preparers]}")
            os.remove(DISK + "/ballast")
            until, was = time.monotonic() + 30, [sum(w.told.values()) for w in writers]
            while any(sum(w.told.values()) == n for w, n in zip(writers, was)):
                if time.monotonic() > until or any(w.wrong for w in writers):
                    sys.exit("there is room, and a writer does not go on: "
                             f"{[w.wrong or w.refused[-1] for w in writers]}")
                time.sleep(0.05)
        fill()
        for w in writers + changers + preparers:
            w.stop = True
        os.remove(DISK + "/ballast")
        for w in writers + changers + preparers:
            w.join(60)
            if w.wrong or w.is_alive():
                sys.exit(w.wrong or "a writer waits for ever")
        if ended > read / 4:
            sys.exit(f"{ended} of {read} reads were ended by a store opened again")
        # Nobody else writes, so nothing but what was kept for them makes room for
        # these: one is decided here, the other by the next server.
        for name in LARGE:
            prepare_large(inst.sock, name)
        fill()
        decide_large(inst.sock, LARGE[0])
        left = [p.left for p in preparers]
        names = sorted([name.strip("'") for _, name in left] + [LARGE[1]])
        if sorted(r[3] for r in s.sql("XA RECOVER")) != names:
            sys.exit(f"prepared are {s.sql('XA RECOVER')}, and not {names}")
        look(s, writers + preparers, "in the server that saw it")
        inst.kill()
        fill()
        inst.start()
        s = Session(inst.sock, "d", timeout=120)
        look(s, writers + preparers, "after a kill, on a full disk")
        if sorted(r[3] for r in s.sql("XA RECOVER")) != names:
            sys.exit(f"after a kill prepared are {s.sql('XA RECOVER')}, and not {names}")
        decide_large(inst.sock, LARGE[1])
        for p in preparers[:2]:
            block, name = p.left
            s.sql(f"XA COMMIT {name}")
            p.told[block] = p.told.get(block, 0) + 1
        s.sql(f"XA ROLLBACK {preparers[2].left[1]}")
        look(s, writers + preparers, "when the next server had decided")
        os.remove(DISK + "/ballast")
        inst.kill()
        inst.start()
        s = Session(inst.sock, "d", timeout=120)
        look(s, writers + preparers, "after another kill")
        if s.sql("SELECT COUNT(*), COUNT(DISTINCT v) FROM large") != [["12000", "2"]]:
            sys.exit("a large transaction that was committed is not there")
        if s.sql("XA RECOVER"):
            sys.exit(f"decided, and prepared again: {s.sql('XA RECOVER')}")
        if s.sql("SHOW TABLES") != [["a0"], ["a1"], ["kept"], ["large"], ["t"]]:
            sys.exit(f"there are {s.sql('SHOW TABLES')}")
        with open(inst.errlog, errors="replace") as f:
            left = [line for line in f if "there is a table" in line]
        if left:
            sys.exit("left of a table: " + "".join(left))
        if what == "log":
            look_at_log(server, plugin, s)
        reasons = {r for w in writers for r in w.refused}
        print(f"{sum(sum(w.told.values()) for w in writers)} statements answered, "
              f"{sum(len(w.refused) for w in writers)} refused, the disk full "
              f"three times: nothing is lost; {ended} of {read} reads ended")
        print(f"{sum(c.done for c in changers)} turns of a copy, two renames and a drop, "
              f"{sum(len(c.refused) for c in changers)} copies refused")
        print(f"{sum(p.committed for p in preparers)} prepared transactions committed, "
              f"{sum(p.undone for p in preparers)} rolled back, "
              f"{sum(p.taken for p in preparers)} of them by another session, "
              f"{sum(len(p.refused) for p in preparers)} not prepared; the longest "
              f"decision took {max(p.longest for p in preparers):.2f} s")
        reasons |= {r for c in changers + preparers for r in c.refused}
        for r in sorted(reasons)[:8]:
            print("  ", r)
    finally:
        inst.stop() if sys.exc_info()[0] is None else inst.kill()
        inst.cgroup.destroy()
        run("umount", DISK)


if __name__ == "__main__":
    main()
