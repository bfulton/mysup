#!/usr/bin/env python3
"""Transactions in two phases: with the server's log, with another engine, and
in a client's own hands.

    python3 engine/tests/phases.py SERVER PLUGIN crash DEBUG_SERVER DEBUG_PLUGIN
    python3 engine/tests/phases.py SERVER PLUGIN xa
    python3 engine/tests/phases.py SERVER PLUGIN count [ROUNDS]
    python3 engine/tests/phases.py SERVER PLUGIN replica [SECONDS] [SEED] [ENGINE] [LOG]
    python3 engine/tests/phases.py SERVER PLUGIN refused DEBUG_SERVER DEBUG_PLUGIN

SERVER  a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN  where ha_mysup.so is

crash   The debug server is crashed at each point of a commit it has a name for,
        with its log in files, inside InnoDB and inside MySup, and with none but
        two engines. Then the log, MySup and InnoDB must all have the
        transaction, or none of them.
xa      What sessions say of XA transactions, over disconnects and kills, held
        against what they say of InnoDB's.
count   Sessions commit in InnoDB, and in both engines at once, as fast as they can,
        until the server is killed. What its log has is then in the tables, and
        nothing else is. With the log in each place, one after the other. Best with
        a server's debug build, whose InnoDB takes longer over its own log.
replica A primary under load, with its log where LOG says (files, innodb or
        mysup), and replicas that apply in parallel, with their logs in each of
        the three places. All are killed again and again, and in the end hold the
        same.
refused A replica that applies in parallel, with its log inside MySup, which finds
        no room for every 40th transaction the first time it comes. In the end its
        log has all of the primary's transactions, each once and in the same order.
"""

import glob
import os
import random
import re
import shutil
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
import killed  # noqa: E402
from client import Error, Gone, Session, until  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-phases"
IN_FILES = [("log-bin", "log"), ("sync_binlog", "1")]
IN_INNODB = [("log-bin", None), ("binlog_storage_engine", "innodb"),
             ("max_binlog_size", "16M")]
IN_MYSUP = [("log-bin", None), ("binlog_storage_engine", "mysup"),
            ("max_binlog_size", "1M")]
LOGS = {"files": IN_FILES, "innodb": IN_INNODB, "mysup": IN_MYSUP, "none": []}


def instance(server, plugin, name, settings):
    inst = Instance(Flavor(server), os.path.join(WORK, name),
                    "engine-phases-" + name.replace("/", "-"))
    inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                    ("plugin_maturity", "experimental"),
                    ("plugin-load-add", "ha_mysup.so"),
                    ("server_id", "1"), ("binlog_format", "ROW"),
                    ("innodb_buffer_pool_size", "64M"), *settings])
    inst.log_in = dict(settings).get("binlog_storage_engine")
    return inst


def make(server, plugin, names):
    """Instances with a fresh data directory each: {name: settings}."""
    shutil.rmtree(WORK, ignore_errors=True)
    all_, first = {}, None
    for name, settings in names.items():
        inst = all_[name] = instance(server, plugin, name, settings)
        if first:
            shutil.copytree(first.datadir, inst.datadir, symlinks=True)
        else:
            inst.init()
            first = inst
    return all_


def at_once(work):
    """Run these together. The first error of any is raised."""
    errors = []

    def one(what):
        try:
            what()
        except BaseException as e:  # noqa: BLE001: raised again below
            errors.append(e)
    threads = [threading.Thread(target=one, args=(w,)) for w in work]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    if errors:
        raise errors[0]


def in_log(inst, text):
    """Whether the server's log has a whole transaction with this in it."""
    if inst.log_in == "mysup":
        s = Session(inst.sock)
        for name, *_ in reversed(s.sql("SHOW BINARY LOGS")):
            events = [(e[2], e[5]) for e in
                      s.sql(f"SHOW BINLOG EVENTS IN '{name}'")]
            for i, (_, info) in enumerate(events):
                if text in info:
                    ends = [what for what, _ in events[i:]
                            if what in ("Xid", "Gtid")]
                    return ends[:1] == ["Xid"]
        return False
    fl = inst.flavor
    files = sorted(glob.glob(f"{inst.datadir}/log.*[0-9]")
                   + glob.glob(f"{inst.datadir}/binlog-*.ibb"))
    said = subprocess.run([fl._find("mariadb-binlog"), "--no-defaults", *files],
                          capture_output=True, text=True, errors="replace",
                          env=fl.env(), check=True).stdout
    at = said.rfind(text)
    if at < 0:
        return False
    # What comes first after it: its end, or another beginning.
    return bool(re.match(r"(?:(?!\tGTID |\tStart: ).)*?\tXid = ", said[at:],
                         re.DOTALL))


# -- crash --------------------------------------------------------------------

# Where the server can be told to crash, and whether the transaction is there
# afterwards: None where either will do, as long as all agree.
POINTS = {
    "crash_commit_before": False,
    "crash_commit_after_prepare": False,
    "crash_before_writing_xid": False,
    "crash_before_engine_commit": None,
    "crash_commit_after_log": True,
    "crash_commit_before_unlog": True,
    "crash_commit_after": True,
}
# Those that are not on the way, with each log.
NOT_IN = {"files": (), "innodb": ("crash_before_writing_xid",),
          "mysup": ("crash_before_writing_xid",),
          "none": ("crash_before_writing_xid", "crash_before_engine_commit")}


def crash_one(inst, log):
    inst.start()
    s = Session(inst.sock)
    s.sql("CREATE DATABASE d")
    s.sql("USE d")
    for t, engine in (("m", "MYSUP"), ("i", "InnoDB")):
        s.sql(f"CREATE TABLE {t} (id INT PRIMARY KEY, k INT NOT NULL, KEY (k)) "
              f"ENGINE={engine}")
        s.sql(f"INSERT INTO {t} VALUES (0, 0)")
    n, lost, wrong = 0, 0, []
    for tables in (("m", "i"), ("i", "m"), ("m",)):
        for point, there in POINTS.items():
            if point in NOT_IN[log] or log == "none" and len(tables) == 1:
                continue
            for alone in (False, True) if len(tables) == 1 else (False,):
                n += 1
                if not alone:
                    s.sql("BEGIN")
                    for t in tables:
                        s.sql(f"INSERT INTO {t} VALUES ({n}, {n % 5})")
                        s.sql(f"UPDATE {t} SET k = {1000 + n} WHERE id = 0")
                s.sql(f"SET SESSION debug_dbug = '+d,{point}'")
                try:
                    s.sql(f"INSERT INTO m VALUES ({n}, {n % 5})" if alone
                          else "COMMIT")
                    wrong.append(f"{point}: no crash")
                    s.sql("SET SESSION debug_dbug = ''")
                    continue
                except (Gone, OSError):
                    pass
                inst.proc.wait(30)
                inst.proc = None
                inst.start()
                s = Session(inst.sock, "d")
                has = {}
                for t in tables:
                    row = s.sql(f"SELECT COUNT(*) FROM {t} WHERE id = {n}")
                    zero = s.sql(f"SELECT k FROM {t} WHERE id = 0")[0][0]
                    has[t] = row[0][0] == "1"
                    if not alone and has[t] != (zero == str(1000 + n)):
                        wrong.append(f"{point} {tables}: a part of it in {t}")
                if log != "none":
                    has["log"] = in_log(inst, f"INSERT INTO m VALUES ({n}, ")
                say = f"{point} {'+'.join(tables)}{' alone' * alone}: {has}"
                if log == "none":
                    # After a crash the server rolls back whatever is prepared,
                    # without a look at the file that says what it had decided
                    # (12.3.4). InnoDB leaves its last commits to that file and
                    # loses them, and MySup does not.
                    if point == "crash_commit_after_log":
                        # Decided, and neither engine has synced it. Either may
                        # have it on the device all the same, if somebody else's
                        # commit took it along, and then it is there by half.
                        lost += not all(has.values())
                        has = {"m": True}
                    elif there and not has.pop("i"):
                        lost += 1
                if len(set(has.values())) != 1 or (
                        there is not None and there not in has.values()):
                    wrong.append(say)
                # Nothing is left over, and nothing of it is locked.
                left = s.sql("SHOW GLOBAL STATUS LIKE 'mysup_prepared'")
                if left[0][1] != "0" or s.sql("XA RECOVER"):
                    wrong.append(f"{say}: {left} is left prepared")
                s.sql("SET SESSION mysup_lock_wait_timeout = 5")
                for t in tables:
                    s.sql(f"UPDATE {t} SET k = 7 WHERE id <= {n}")
    checked = s.sql("CHECK TABLE m, i")
    if any(r[-1] != "OK" for r in checked):
        wrong.append(f"CHECK TABLE: {checked}")
    inst.stop()
    return n, lost, wrong


def crash(server, plugin):
    began, results = time.monotonic(), {}
    insts = make(server, plugin, LOGS)

    def one(name):
        try:
            results[name] = crash_one(insts[name], name)
        finally:
            insts[name].kill()
            insts[name].cgroup.destroy()
    at_once([lambda n=n: one(n) for n in insts])
    bad = False
    for name, (n, lost, wrong) in results.items():
        print(f"log {name}: crashed {n} times, {len(wrong)} wrong"
              + f"; {lost} times the server's start lost what it had decided"
              * (lost > 0))
        for w in wrong:
            print("   WRONG", w)
        bad = bad or wrong
    print(f"{time.monotonic() - began:.0f} s")
    return bad


# -- count --------------------------------------------------------------------

class Inserter(threading.Thread):
    """One row in InnoDB, or a row in each engine, a transaction."""

    def __init__(self, sock, both):
        super().__init__(daemon=True)
        self.sock, self.both = sock, both

    def run(self):
        try:
            s = Session(self.sock, "d")
            while True:
                if self.both:
                    s.sql("BEGIN")
                    s.sql("SET @id = UUID_SHORT()")
                    s.sql("INSERT INTO m VALUES (@id, 1)")
                    s.sql("INSERT INTO b VALUES (@id, 1)")
                    s.sql("COMMIT")
                else:
                    s.sql("INSERT INTO i (k) VALUES (1)")
        except (Gone, OSError):
            pass


def count(server, plugin, rounds=20):
    bad = []
    for name in ("files", "innodb", "mysup"):
        inst = make(server, plugin, {name: LOGS[name]})[name]
        began, wrong = time.monotonic(), 0
        try:
            inst.start()
            s = Session(inst.sock)
            s.sql("CREATE DATABASE d")
            s.sql("CREATE TABLE d.i (id BIGINT AUTO_INCREMENT PRIMARY KEY, k INT) "
                  "ENGINE=InnoDB")
            for t, engine in (("m", "MYSUP"), ("b", "InnoDB")):
                s.sql(f"CREATE TABLE d.{t} (id BIGINT PRIMARY KEY, k INT) "
                      f"ENGINE={engine}")

            def logged():
                at = s.sql("SELECT @@gtid_binlog_pos")[0][0]
                return int(at.rsplit("-", 1)[1])
            before, rows, off = logged(), 0, 0
            for _ in range(rounds):
                load = [Inserter(inst.sock, i % 2) for i in range(12)]
                for c in load:
                    c.start()
                time.sleep(random.uniform(0.3, 1))
                inst.kill()
                for c in load:
                    c.join(30)
                inst.start()
                s = Session(inst.sock)
                i, m, b = (int(s.sql(f"SELECT COUNT(*) FROM d.{t}")[0][0])
                           for t in "imb")
                rows = i + m
                # What one kill lost is still away after the next.
                if (rows - (logged() - before), b - m) != (off, 0):
                    off = rows - (logged() - before)
                    wrong += 1
                    bad.append(f"log {name}: {logged() - before} transactions, "
                               f"{i} rows in InnoDB, {m} and {b} in both")
            inst.stop()
        finally:
            inst.kill()
            inst.cgroup.destroy()
        print(f"log {name}: killed {rounds} times, {wrong} wrong, {rows} "
              f"transactions, {time.monotonic() - began:.0f} s", flush=True)
    return bad


# -- xa -----------------------------------------------------------------------

# A step is who, and what they say; "a-" ends a's session, "!" kills the
# server and starts it, and XA RECOVER is told in order. {e} is the engine.
XA = {
    "one session": """
        a XA START 'x'
        a INSERT INTO t VALUES (10, 10, 10)
        a UPDATE t SET v = 21 WHERE id = 2
        a COMMIT
        a XA PREPARE 'x'
        a XA END 'x'
        a SELECT v FROM t WHERE id = 2
        b SELECT * FROM t
        a XA PREPARE 'x'
        b SELECT * FROM t
        b XA RECOVER
        b UPDATE t SET v = 0 WHERE id = 2
        a SELECT * FROM t
        a XA START 'y'
        b XA COMMIT 'x'
        a XA COMMIT 'x'
        a SELECT * FROM t
        b SELECT * FROM t
        b XA RECOVER""",
    "one phase, and undone": """
        a XA START 'x'
        a DELETE FROM t WHERE id = 1
        a XA END 'x'
        a XA COMMIT 'x' ONE PHASE
        b SELECT * FROM t
        a XA START 'x'
        a DELETE FROM t WHERE id = 2
        a XA END 'x'
        a XA ROLLBACK 'x'
        a XA START 'x'
        a DELETE FROM t WHERE id = 3
        a XA END 'x'
        a XA PREPARE 'x'
        a XA ROLLBACK 'x'
        b SELECT * FROM t
        b XA COMMIT 'x'
        b XA ROLLBACK 'nobody'""",
    "another decides": """
        a XA START 'x', 'branch', 7
        a INSERT INTO t VALUES (10, 10, 10)
        a DELETE FROM t WHERE id = 1
        a XA END 'x', 'branch', 7
        a XA PREPARE 'x', 'branch', 7
        a-
        b XA RECOVER
        b SELECT * FROM t
        b INSERT INTO t VALUES (10, 1, 1)
        b UPDATE t SET v = 0 WHERE id = 1
        b UPDATE t SET v = 0 WHERE id = 3
        b XA COMMIT 'x', 'branch', 7
        b SELECT * FROM t
        b UPDATE t SET v = v + 1
        a XA START 'x'
        a UPDATE t SET v = 0
        a XA END 'x'
        a XA PREPARE 'x'
        a-
        c XA ROLLBACK 'x'
        b UPDATE t SET v = v + 1
        b SELECT * FROM t""",
    "over a kill": """
        a XA START 'x'
        a INSERT INTO t VALUES (10, 10, 10)
        a UPDATE t SET k = 21 WHERE id = 2
        a XA END 'x'
        a XA PREPARE 'x'
        b XA START X'00ff', 'y', 1
        b DELETE FROM t WHERE id = 3
        b XA END X'00ff', 'y', 1
        b XA PREPARE X'00ff', 'y', 1
        b-
        c XA START 'z'
        c UPDATE t SET v = 100 WHERE id = 1
        c XA END 'z'
        !
        a XA RECOVER
        a XA RECOVER
        a SELECT * FROM t
        a UPDATE t SET v = 0 WHERE id = 2
        a UPDATE t SET v = 0 WHERE id = 3
        a UPDATE t SET v = v + 1 WHERE id = 1
        a INSERT INTO t VALUES (10, 1, 1)
        a XA COMMIT 'z'
        a XA COMMIT 'x'
        a SELECT * FROM t FORCE INDEX (k) WHERE k > 0 ORDER BY k
        !
        b XA RECOVER
        b XA ROLLBACK X'00ff', 'y', 1
        b SELECT * FROM t
        b UPDATE t SET v = v + 1
        b XA RECOVER""",
    "with nothing changed": """
        a XA START 'x'
        a SELECT * FROM t
        a XA END 'x'
        a XA PREPARE 'x'
        a XA COMMIT 'x'
        a XA START 'x'
        a SELECT * FROM t WHERE id = 1 FOR UPDATE
        a XA END 'x'
        a XA PREPARE 'x'
        a-
        b UPDATE t SET v = 5 WHERE id = 1
        b SELECT * FROM t
        b XA COMMIT 'x'
        b XA COMMIT 'x'""",
    "two tables' engines": """
        a XA START 'x'
        a UPDATE t SET v = v + 1
        a UPDATE other SET v = v + 1
        a XA END 'x'
        a XA PREPARE 'x'
        a-
        !
        b XA RECOVER
        b UPDATE t SET v = 0 WHERE id = 3
        b UPDATE other SET v = 0 WHERE id = 3
        b XA COMMIT 'x'
        b SELECT t.v, other.v FROM t JOIN other USING (id)
        b UPDATE t SET v = 9 WHERE id = 3
        b UPDATE other SET v = 9 WHERE id = 3""",
    "definitions wait": """
        a XA START 'x'
        a UPDATE t SET v = 5 WHERE id = 1
        a XA END 'x'
        a XA PREPARE 'x'
        b SET lock_wait_timeout = 1
        b DROP TABLE t
        b ALTER TABLE t FORCE
        a XA COMMIT 'x'
        b ALTER TABLE t FORCE
        b SELECT * FROM t""",
    "savepoints and a duplicate": """
        a XA START 'x'
        a SAVEPOINT p
        a INSERT INTO t VALUES (1, 1, 1)
        a INSERT INTO t VALUES (4, 1, 1)
        a ROLLBACK TO p
        a INSERT INTO t VALUES (5, 1, 1)
        a XA END 'x'
        a XA PREPARE 'x'
        a XA COMMIT 'x'
        a SELECT * FROM t""",
}


def xa_run(inst, script, engine):
    """What everybody was told."""
    other = "InnoDB" if engine == "MYSUP" else "MYSUP"
    s = Session(inst.sock)
    s.sql("CREATE OR REPLACE DATABASE d")
    for t, e in (("t", engine), ("other", other)):
        s.sql(f"CREATE TABLE d.{t} (id INT PRIMARY KEY, k INT NOT NULL, v INT, "
              f"KEY k (k)) ENGINE={e}")
        s.sql(f"INSERT INTO d.{t} VALUES (1, 10, 1), (2, 20, 2), (3, 30, 3)")
    who, said = {}, []
    for step in filter(None, map(str.strip, script.splitlines())):
        if step == "!":
            inst.kill()
            inst.start()
            who = {}
            continue
        if step.endswith("-"):
            gone = who.pop(step[0])
            number = gone.sql("SELECT CONNECTION_ID()")[0][0]
            gone.close()
            # What it had prepared is anybody's when the server has noticed.
            while s.sql("SELECT 1 FROM information_schema.processlist "
                        f"WHERE id = {number}"):
                time.sleep(0.001)
            continue
        name, sql = step.split(" ", 1)
        if name not in who:
            who[name] = Session(inst.sock, "d", name)
            who[name].sql("SET innodb_lock_wait_timeout = 1")
            who[name].sql("SET mysup_lock_wait_timeout = 1")
        a = who[name].ask(sql)
        if sql == "XA RECOVER" and a.rows is not None:
            a.rows.sort()
        if sql.startswith("ALTER"):
            a.changed = 0   # rows copied
        said.append(f"{step}: {a}")
    for one in who.values():
        one.close()
    return said


def xa_defining(inst, say):
    """Definitions wait for what is prepared and has no session: here InnoDB
    does otherwise, and drops the table under it."""
    s, a = Session(inst.sock), Session(inst.sock)
    s.sql("CREATE OR REPLACE TABLE d.w (id INT PRIMARY KEY, v INT) ENGINE=MYSUP")
    s.sql("INSERT INTO d.w VALUES (1, 1), (2, 2)")
    s.sql("SET mysup_lock_wait_timeout = 1")
    for sql in ("XA START 'w'", "UPDATE d.w SET v = 9 WHERE id = 1", "XA END 'w'",
                "XA PREPARE 'w'"):
        a.sql(sql)
    a.close()
    until(lambda: s.sql("XA RECOVER"))
    for again in (False, True):
        if again:
            inst.kill()
            inst.start()
            s = Session(inst.sock)
            s.sql("SET mysup_lock_wait_timeout = 1")
        for sql in ("DROP TABLE d.w", "TRUNCATE TABLE d.w",
                    "ALTER TABLE d.w FORCE", "ALTER TABLE d.w ADD KEY (v)",
                    "OPTIMIZE TABLE d.w", "DROP DATABASE d"):
            told = s.ask(sql)
            say(f"{sql}, beside a prepared transaction{' found again' * again}",
                told.error or (told.rows and told.rows[-1][-1] != "OK"), told)
            say("   and the table is there",
                s.sql("SELECT COUNT(*) FROM d.w") == [["2"]], "")
    s.sql("SET mysup_lock_wait_timeout = 20")
    s.send("ALTER TABLE d.w FORCE")
    say("an ALTER waits", not s.ready(0.5), "")
    b = Session(inst.sock)
    b.sql("XA COMMIT 'w'")
    told = s.answer()
    say("and goes on when it is decided", not told.error, told)
    say("with what was decided",
        s.sql("SELECT * FROM d.w") == [["1", "9"], ["2", "2"]], "")


def xa(server, plugin):
    began, bad = time.monotonic(), []
    insts = make(server, plugin, LOGS)

    def one(name):
        inst, lines, wrong = insts[name], [], []

        def say(what, ok, more):
            lines.append(f"{'ok    ' if ok else 'WRONG '} log {name}: {what}")
            if not ok:
                wrong.append(what)
                lines.append(f"       {more}")
        try:
            inst.start()
            for title, script in XA.items():
                want = xa_run(inst, script, "InnoDB")
                got = xa_run(inst, script, "MYSUP")
                differs = [f"{w}\n       MySup: {g.split(': ', 1)[1]}"
                           for w, g in zip(want, got) if w != g]
                say(title, not differs, "\n       ".join(differs))
            xa_defining(inst, say)
            inst.stop()
        finally:
            inst.kill()
            inst.cgroup.destroy()
            print("\n".join(lines))
            bad.extend(wrong)
    at_once([lambda n=n: one(n) for n in insts])
    print(f"{time.monotonic() - began:.0f} s")
    return bad


# -- replica ------------------------------------------------------------------

def replica(server, plugin, seconds=40, seed=None, engine="MYSUP", log="files"):
    seed = random.randrange(10**6) if seed is None else seed
    dice = random.Random(seed)
    print(f"seed {seed}, {engine}, the primary's log: {log}")
    fast = [("log_slave_updates", "1"), ("gtid_strict_mode", "1"),
            ("innodb_flush_log_at_trx_commit", "2"),
            # A replica with its log inside InnoDB cannot read what it was sent
            # with checksums once it was killed, whatever the tables (12.3.4).
            ("skip-slave-start", None), ("binlog_checksum", "NONE")]
    names = {"primary": LOGS[log] + fast,
             "files": IN_FILES + fast + [
                 ("server_id", "2"), ("slave_parallel_threads", "6"),
                 ("slave_parallel_mode", "optimistic"),
                 ("gtid_pos_auto_engines", engine)],
             "innodb": IN_INNODB + fast + [
                 ("server_id", "3"), ("slave_parallel_threads", "6"),
                 ("slave_parallel_mode", "aggressive")],
             "mysup": IN_MYSUP + fast + [
                 ("server_id", "4"), ("slave_parallel_threads", "6"),
                 ("slave_parallel_mode", "optimistic"),
                 ("gtid_pos_auto_engines", engine)]}
    insts = make(server, plugin, names)
    replicas = [name for name in insts if name != "primary"]
    primary, others = insts["primary"], [insts[name] for name in replicas]
    # The replicas reach the primary by a port of its own.
    port = 33300 + seed % 100
    with open(primary.cnf) as f:
        text = f.read().replace("skip-networking\n",
                                f"port={port}\nbind-address=127.0.0.1\n")
    with open(primary.cnf, "w") as f:
        f.write(text)
    for inst in insts.values():
        inst.start()
    clients, kills = [], dict.fromkeys(insts, 0)

    class Say(Session):
        """In the engine that was asked for."""

        def send(self, sql):
            super().send(sql.replace("ENGINE=MYSUP", f"ENGINE={engine}"))
    killed.Session = Say
    try:
        s = Say(primary.sock)
        s.sql("CREATE USER r@'127.0.0.1' IDENTIFIED BY ''")
        s.sql("GRANT ALL ON *.* TO r@'127.0.0.1'")
        killed.make(s)
        for inst in others:
            r = Session(inst.sock)
            r.sql(f"CHANGE MASTER TO master_host='127.0.0.1', master_user='r', "
                  f"master_port={port}, master_use_gtid=slave_pos, "
                  "master_connect_retry=1, master_ssl=0")
            r.sql("START SLAVE")
        end = time.monotonic() + seconds

        def load(told, defining):
            """`defining`: with tables made and dropped. A replica that is killed
            between the log and the record of how far it came does such a
            statement twice, with InnoDB's tables too."""
            new = [killed.Mover(primary.sock, random.Random(dice.random()), i,
                                told[i].told if told else 0)
                   for i in range(killed.MOVERS)]
            for kind in (killed.Loader,) + (killed.Definer,) * defining:
                c = kind(primary.sock, random.Random(dice.random()))
                old = [o for o in told if type(o) is kind]
                c.told = c.asked = old[0].told if old else {}
                new.append(c)
            for c in new:
                c.start()
            return new
        clients = load([], True)
        while time.monotonic() < end:
            time.sleep(dice.uniform(0.3, 3))
            defining = end - time.monotonic() > seconds / 2
            name = "primary" if defining or dice.random() < 0.2 or \
                len(clients) > killed.MOVERS + 1 else \
                dice.choice(replicas)
            insts[name].kill()
            kills[name] += 1
            if name == "primary":
                for c in clients:
                    c.join(30)
                    if c.is_alive() or c.wrong:
                        return [f"{c.wrong or 'a client that hangs'}"]
            insts[name].start()
            if name != "primary":
                # It has the rest of the primary's log sent again: its copy may
                # be torn.
                Session(insts[name].sock).sql("START SLAVE")
            if name == "primary":
                wrong = killed.look(Say(primary.sock, "d"), clients)
                if wrong:
                    return [f"the primary: {wrong}"]
                if not defining:
                    # What was made before is over there before one is killed.
                    at = s_of(primary).sql("SELECT @@gtid_binlog_pos")[0][0]
                    for inst in others:
                        s_of(inst).sql(f"SELECT MASTER_GTID_WAIT('{at}', 60)")
                clients = load(clients, defining)
        # The load ends with the sessions, and the replicas are to come after.
        # The server forgets a KILL that comes between two statements of a session,
        # whatever the tables (12.3.4): it is said until they are gone.
        s = Say(primary.sock, "d")

        def gone():
            ids = [r[0] for r in s.sql(
                "SELECT id FROM information_schema.processlist WHERE db = 'd' "
                "AND id <> CONNECTION_ID()")]
            for i in ids:
                s.ask(f"KILL {i}")
            return not ids
        if not until(gone, 60, 0.1):
            return ["sessions of the primary's that no KILL ends"]
        for c in clients:
            c.join(30)
        at = s.sql("SELECT @@gtid_binlog_pos")[0][0]
        wrong = []
        tables = [r[0] for r in s.sql("SHOW TABLES")]
        want = state(s, tables)
        for name in replicas:
            r = s_of(insts[name])
            r.sql("USE d")
            came = r.sql(f"SELECT MASTER_GTID_WAIT('{at}', 60)")
            if came != [["0"]]:
                full = r.sql("SHOW SLAVE STATUS")[0]
                wrong.append(f"{name} does not come after: "
                             f"{[v for v in full if v and len(v) > 40]}")
                continue
            if [t[0] for t in r.sql("SHOW TABLES")] != tables:
                wrong.append(f"{name} has other tables")
                continue
            got = state(r, tables)
            wrong += [f"{name}: {t} is {got[t]} and not {want[t]}"
                      for t in tables if got[t] != want[t]]
            checked = r.sql("CHECK TABLE " + ", ".join(tables))
            wrong += [f"{name}: {c}" for c in checked if c[-1] != "OK"]
            retried = r.sql("SHOW GLOBAL STATUS LIKE "
                            "'slave_retried_transactions'")[0][1]
            print(f"{name}: at {at}, {retried} transactions retried since its "
                  f"start, {sum(int(want[t][0]) for t in tables)} rows alike")
        # A replica that is told to shut down while it applies can wait for ever:
        # the thread that ends the circles of its workers is the first to go,
        # whatever the tables (12.3.4).
        for inst in others:
            s_of(inst).sql("STOP SLAVE")
        for inst in insts.values():
            inst.stop()
        return wrong
    finally:
        print(f"killed {kills}")
        for inst in insts.values():
            inst.kill()
            inst.cgroup.destroy()


def s_of(inst):
    return Session(inst.sock, timeout=200)


def state(s, tables):
    """How many rows each table has, and a sum over all of them."""
    return {t: s.sql(f"SELECT COUNT(*) FROM {t}")[0]
            + s.sql(f"CHECKSUM TABLE {t} EXTENDED")[0][1:] for t in tables}


def refused(server, plugin):
    fast = IN_MYSUP + [("log_slave_updates", "1"), ("binlog_commit_wait_count", "6"),
                       ("binlog_commit_wait_usec", "4000")]
    modes = ("conservative", "optimistic")
    insts = make(server, plugin, {"primary": fast} | {
        mode: IN_MYSUP + [
            ("log_slave_updates", "1"), ("server_id", str(i + 2)),
            ("slave_parallel_threads", "8"), ("slave_parallel_mode", mode),
            ("skip-slave-start", None), ("gtid_pos_auto_engines", "MYSUP"),
            ("debug_dbug", "+d,mysup_refuse_some")]
        for i, mode in enumerate(modes)})
    port, wrong, tried = 33300, [], {}
    with open(insts["primary"].cnf) as f:
        text = f.read().replace("skip-networking\n",
                                f"port={port}\nbind-address=127.0.0.1\n")
    with open(insts["primary"].cnf, "w") as f:
        f.write(text)
    try:
        at_once([inst.start for inst in insts.values()])
        s = s_of(insts["primary"])
        s.sql("CREATE USER r@'127.0.0.1' IDENTIFIED BY ''")
        s.sql("GRANT ALL ON *.* TO r@'127.0.0.1'")
        s.sql("CREATE DATABASE d")
        writers = range(8)
        for w in writers:
            s.sql(f"CREATE TABLE d.t{w} (id INT PRIMARY KEY, k INT NOT NULL, "
                  "KEY (k)) ENGINE=MYSUP")

        def write(w):
            c = Session(insts["primary"].sock, "d")
            for n in range(500):
                c.sql(f"INSERT INTO t{w} VALUES ({n}, {n % 7})")
        at_once([lambda w=w: write(w) for w in writers])
        at = s.sql("SELECT @@gtid_binlog_pos")[0][0]

        def gtids(c):
            return [e[5].split("GTID ")[1].split()[0]
                    for name, *_ in c.sql("SHOW BINARY LOGS")
                    for e in c.sql(f"SHOW BINLOG EVENTS IN '{name}'") if e[2] == "Gtid"]
        want = gtids(s)

        def follow(mode):
            r, stops = s_of(insts[mode]), 0
            r.sql(f"CHANGE MASTER TO master_host='127.0.0.1', master_user='r', "
                  f"master_port={port}, master_use_gtid=slave_pos, master_ssl=0")
            r.sql("START SLAVE")
            end = time.monotonic() + 100
            while r.sql(f"SELECT MASTER_GTID_WAIT('{at}', 0.05)") != [["0"]]:
                running, why = r.sql(
                    "SELECT slave_sql_running, last_sql_error "
                    "FROM information_schema.slave_status")[0]
                if time.monotonic() > end:
                    wrong.append(f"{mode}: it does not get there: {why}")
                    return
                if running != "Yes":
                    stops += 1
                    r.sql("STOP SLAVE")
                    r.sql("START SLAVE")
            got = gtids(r)
            tried[mode] = int(r.sql(
                "SHOW GLOBAL STATUS LIKE 'Slave_retried_transactions'")[0][1])
            print(f"{mode}: {len(got)} transactions, stopped {stops} times, "
                  f"{tried[mode]} tried once more")
            if got != want:
                first = [i for i, two in enumerate(zip(want, got))
                         if two[0] != two[1]][:1] or [min(len(want), len(got))]
                wrong.append(f"{mode}: another order from {first[0]} on: "
                             f"{want[first[0]:first[0] + 5]} are "
                             f"{got[first[0]:first[0] + 5]}")
            if stops + tried[mode] < 20:
                wrong.append(f"{mode}: hardly any was refused")
        at_once([lambda m=m: follow(m) for m in modes])
        if not wrong:
            # One after the other: one that is refused has nobody with it, stands when
            # it is tried once more, and keeps nobody from what comes next.
            r = s_of(insts["optimistic"])
            for n in range(50):
                s.sql(f"INSERT INTO d.t0 VALUES ({n + 1000}, 0)")
                at = s.sql("SELECT @@gtid_binlog_pos")[0][0]
                if r.sql(f"SELECT MASTER_GTID_WAIT('{at}', 20)") != [["0"]]:
                    wrong.append(f"alone: it stopped at {at}: " + r.sql(
                        "SELECT last_sql_error FROM "
                        "information_schema.slave_status")[0][0])
                    break
            again = int(r.sql("SHOW GLOBAL STATUS LIKE "
                              "'Slave_retried_transactions'")[0][1])
            if not wrong and again == tried["optimistic"]:
                wrong.append("alone: none was refused")
    finally:
        for inst in insts.values():
            inst.kill()
    if not wrong:
        shutil.rmtree(WORK)
    return wrong


def main():
    server, plugin, what, *more = sys.argv[1:]
    plugin = os.path.abspath(plugin)
    if what == "crash":
        bad = crash(more[0], os.path.abspath(more[1]))
    elif what == "refused":
        bad = refused(more[0], os.path.abspath(more[1]))
        for w in bad:
            print("WRONG", w)
    elif what == "xa":
        bad = xa(server, plugin)
    elif what == "count":
        bad = count(server, plugin, *map(int, more[:1]))
        for w in bad:
            print("WRONG", w)
    else:
        bad = replica(server, plugin, *map(int, more[:2]), *more[2:])
        for w in bad:
            print("WRONG", w)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
