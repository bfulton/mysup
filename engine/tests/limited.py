#!/usr/bin/env python3
"""A server under a memory limit, with more rows and more connections than
the limit holds: it lives, and what it answers is right.

    python3 engine/tests/limited.py SERVER [PLUGIN] [MIB] [SESSIONS] [SECONDS]

SERVER    a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN    where ha_mysup.so is, engine/build by default
MIB       the limit, 512 by default
SESSIONS  how many are at work at once, 64 by default
SECONDS   for how long, 40 by default

The server has a memory group of its own, which wants root and the cgroup v1
memory controller, and the engine has its own settings. Under the limit it

- loads a table of more than the limit, with an index;
- serves the sessions: each moves an amount between rows, in transactions that
  also read ranges;
- serves as many again, while the first stay connected and rest;
- is killed at that, and started again;
- drops the index, and then the table.

The kernel kills nothing of it for want of memory, nor comes near to it: an
eighth of the limit is left at every moment. Every sum is what it was, and the
index agrees with the rows: before the kill and after it.
"""

import os
import random
import shutil
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
from client import Error, Gone, Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-limited"
ROW = 280           # bytes of a row in the store, about
BATCH = 50_000      # rows a statement loads

# What a statement may say while others are at work: try again.
AGAIN = (1213, 1205, 1020)


class Mover(threading.Thread):
    """Moves amounts between rows until the server is gone, or it is told to
    stop."""

    def __init__(self, sock, seed, rows):
        super().__init__(daemon=True)
        self.sock, self.dice, self.rows = sock, random.Random(seed), rows
        self.stop, self.wrong, self.done = False, None, 0
        self.session = None

    def step(self, s):
        dice, rows = self.dice, self.rows
        a, b = (dice.randrange(1, rows + 1) for _ in range(2))
        s.sql("BEGIN")
        for _ in range(3):
            at = dice.randrange(1, rows - 100)
            got = s.sql("SELECT COUNT(*), MIN(LENGTH(p)) FROM t WHERE id "
                        f"BETWEEN {at} AND {at + 99}")
            if got != [["100", "240"]]:
                self.wrong = f"a hundred rows from {at} are {got}"
                self.stop = True
        for i, by in ((min(a, b), -7), (max(a, b), 7)):
            s.sql(f"UPDATE t SET v = v + {by}, k = {dice.randrange(1000)} "
                  f"WHERE id = {i}")
        s.sql("COMMIT")
        self.done += 1

    def run(self):
        try:
            s = self.session = Session(self.sock, "d", timeout=300)
            while not self.stop:
                try:
                    self.step(s)
                except Error as e:
                    if e.code not in AGAIN:
                        raise
                    s.sql("ROLLBACK")
        except (Gone, OSError):
            pass
        except Exception as e:  # noqa: BLE001: told to the main thread
            self.wrong = f"a session: {e!r}"


class Watch(threading.Thread):
    """Says after each part what the most memory was that the server held, the
    page cache aside, and ends the test where the kernel had to kill."""

    def __init__(self, inst):
        super().__init__(daemon=True)
        self.inst, self.at, self.most = inst, time.monotonic(), 0
        self.start()

    def run(self):
        while True:
            try:
                self.most = max(self.most, self.inst.cgroup.read()["rss"])
            except OSError:
                pass        # between two servers there is no group
            time.sleep(0.02)

    def part(self, what):
        now = time.monotonic()
        most, group = self.most, self.inst.cgroup.read()
        print(f"   {what}: {now - self.at:.0f} s, {most >> 20} MiB at the most",
              flush=True)
        self.at, self.most = now, 0
        if group["oom_kill"]:
            sys.exit(f"{what}: the kernel killed the server for its memory")
        if most > group["limit"] * 7 // 8:
            sys.exit(f"{what}: too near to the limit")
        self.inst.check()


def total(s, rows, when):
    """Every row is there once, no amount is lost, and the index has the rows'
    keys. Each index is read by itself: by the other, a row at a time, these
    would be millions of reads from the disk."""
    each = "SELECT COUNT(*), SUM(id), SUM(CRC32(CONCAT(k, ' ', id)))"
    by_row = s.sql(f"{each}, SUM(v) FROM t FORCE INDEX (PRIMARY) WHERE id > 0")[0]
    if by_row[:2] + by_row[3:] != [str(rows), str(rows * (rows + 1) // 2), "0"]:
        sys.exit(f"{when}, of {rows} rows: {by_row}")
    by_key = s.sql(f"{each} FROM t FORCE INDEX (k) WHERE k >= 0")[0]
    if by_key != by_row[:3]:
        sys.exit(f"{when}: the index has {by_key}, and the rows are {by_row}")


def emptied(s, when):
    """Wait until nothing that was dropped is left in the store."""
    until = time.monotonic() + 300
    while s.sql("SHOW STATUS LIKE 'Mysup_dropped_indexes'")[0][1] != "0":
        if time.monotonic() > until:
            sys.exit(f"{when}: what was dropped is still there after 300 s")
        time.sleep(0.2)


def main():
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else
                             os.path.join(HERE, "..", "build"))
    limit, sessions, seconds = (
        int(sys.argv[n]) if len(sys.argv) > n else d
        for n, d in ((3, 512), (4, 64), (5, 40)))
    rows = (limit << 20) * 5 // 4 // ROW // BATCH * BATCH
    shutil.rmtree(WORK, ignore_errors=True)
    inst = Instance(Flavor(server), WORK, "engine-limited")
    inst.write_cnf([
        ("skip-networking", None), ("plugin_dir", plugin),
        ("plugin-load-add", "ha_mysup.so"), ("plugin_maturity", "experimental"),
        ("innodb_buffer_pool_size", "16M"), ("max_connections", "512"),
    ])
    inst.init()
    inst.start(limit=limit << 20)
    watch = Watch(inst)
    try:
        s = Session(inst.sock, timeout=600)
        s.sql("CREATE DATABASE d")
        s.sql("USE d")
        s.sql("CREATE TABLE t (id INT PRIMARY KEY, k INT NOT NULL, v INT NOT NULL, "
              "p CHAR(240) CHARACTER SET latin1 NOT NULL, KEY k (k)) ENGINE=MYSUP")
        for at in range(0, rows, BATCH):
            # Text that does not press to nothing.
            s.sql(f"INSERT INTO t SELECT seq + {at}, seq * 7919 % 1000, 0, "
                  f"CONCAT(SHA2(seq + {at}, 512), LEFT(SHA2(-seq - {at}, 512), "
                  f"112)) FROM seq_1_to_{BATCH}")
        watch.part(f"{rows} rows loaded")
        done, all_movers = 0, []
        for turn in range(2):
            movers = [Mover(inst.sock, 1000 * turn + i, rows) for i in range(sessions)]
            all_movers += movers
            for m in movers:
                m.start()
            time.sleep(seconds)
            watch.part(f"{sessions} sessions")
            if turn:
                inst.kill()
            for m in movers:
                m.stop = True
            for m in movers:
                m.join(120)
                if m.wrong or m.is_alive():
                    sys.exit(m.wrong or "a session waits for ever")
                done += m.done
            if min(m.done for m in movers) == 0:
                sys.exit("a session came to nothing")
            if turn:
                inst.cgroup.destroy()
                watch.at, watch.most = time.monotonic(), 0
                inst.start(limit=limit << 20)
                s = Session(inst.sock, "d", timeout=600)
                watch.part("killed, and there again")
            total(s, rows, "after a kill" if turn else "after the sessions")
            watch.part("read whole twice")
        s.sql("ALTER TABLE t DROP KEY k, ALGORITHM=COPY")
        emptied(s, "ALTER TABLE")
        watch.part("copied without its index")
        if s.sql("SELECT COUNT(*), SUM(v) FROM t") != [[str(rows), "0"]]:
            sys.exit("the copy has not the rows")
        s.sql("DROP TABLE t")
        emptied(s, "DROP TABLE")
        watch.part("dropped")
        print(f"under {limit} MiB, {done} transactions of {sessions} sessions: "
              "nothing killed, nothing lost")
    finally:
        inst.stop() if sys.exc_info()[0] is None else inst.kill()
        inst.cgroup.destroy()
        shutil.rmtree(WORK, ignore_errors=True)


if __name__ == "__main__":
    main()
