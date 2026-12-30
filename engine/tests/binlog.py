#!/usr/bin/env python3
"""The server's binary log in MySup's store (binlog_storage_engine=mysup).

    python3 engine/tests/binlog.py SERVER [PLUGIN]
    python3 engine/tests/binlog.py suite DEBUG_SERVER DEBUG_PLUGIN [TEST ...]

The first runs the same statements on two servers, one with its log in InnoDB
and one with it in MySup, and holds the logs to the same events, before and
after a kill. Then it purges, resets, and reads as a replica does.

The second runs MariaDB's own tests of a log in an engine, which are written
for InnoDB's, on a log in MySup: once with the tables in InnoDB and once with
them in MySup. The tests that binlog_differs.txt names are left out, or answer
otherwise, for the reason it gives. A debug build of the server is needed, with
mariadb-test in it. Works in a copy under /var/tmp/mysup-bench.

DEBUG_SERVER of `suite` is a directory with mariadb-test and lib in it.
PLUGIN is the directory of ha_mysup.so, engine/build by default.
"""

import concurrent.futures
import difflib
import glob
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import mtr  # noqa: E402
import phases  # noqa: E402
from client import Error, Session  # noqa: E402

PARTS = 3
SUITE = "binlog_in_mysup"

# -- the same statements into both logs --------------------------------------

TABLES = [
    "CREATE DATABASE d", "USE d",
    "CREATE TABLE m (id INT PRIMARY KEY, k INT NOT NULL, c VARCHAR(200) "
    "NOT NULL DEFAULT '', KEY (k)) ENGINE=MYSUP",
    "CREATE TABLE i (id INT PRIMARY KEY, k INT NOT NULL, KEY (k)) "
    "ENGINE=InnoDB",
    "CREATE TABLE a (id INT PRIMARY KEY, k INT) ENGINE=Aria "
    "TRANSACTIONAL=0"]
STATEMENTS = [
    "INSERT INTO m (id, k) VALUES (1,1), (2,2)",
    "BEGIN", "UPDATE m SET k = k + 1", "INSERT INTO m (id, k) VALUES (3,3)",
    "COMMIT",
    # Both engines, one alone, and nothing.
    "BEGIN", "INSERT INTO m (id, k) VALUES (4,4)",
    "INSERT INTO i VALUES (4,4)", "COMMIT",
    "INSERT INTO i VALUES (5,5)",
    "BEGIN", "INSERT INTO m (id, k) VALUES (6,6)", "ROLLBACK",
    # What cannot be taken back stands before the rest.
    "BEGIN", "INSERT INTO m (id, k) VALUES (7,7)",
    "INSERT INTO a VALUES (1,1)", "COMMIT",
    "BEGIN", "INSERT INTO m (id, k) VALUES (8,8)",
    "INSERT INTO a VALUES (2,2)", "ROLLBACK",
    # Larger than the cache a session has, and with a savepoint within it.
    "BEGIN",
    "INSERT INTO m SELECT seq + 100, seq, REPEAT('x', seq % 200) "
    "FROM seq_1_to_3000",
    "SAVEPOINT s",
    "INSERT INTO m SELECT seq + 10000, seq, '' FROM seq_1_to_3000",
    "ROLLBACK TO s", "INSERT INTO m (id, k) VALUES (99999, 1)", "COMMIT",
    "BEGIN",
    "INSERT INTO m SELECT seq + 200000, seq, '' FROM seq_1_to_3000",
    "ROLLBACK",
    "XA START 'x'", "INSERT INTO m (id, k) VALUES (50,5)", "XA END 'x'",
    "XA PREPARE 'x'", "XA COMMIT 'x'",
    "XA START 'y'", "INSERT INTO m (id, k) VALUES (51,5)", "XA END 'y'",
    "XA PREPARE 'y'", "XA ROLLBACK 'y'",
    "XA START 'z'", "INSERT INTO m (id, k) VALUES (52,5)", "XA END 'z'",
    "XA COMMIT 'z' ONE PHASE",
    "XA START 'w'",
    "INSERT INTO m SELECT seq + 300000, seq, '' FROM seq_1_to_3000",
    "XA END 'w'", "XA PREPARE 'w'", "other: FLUSH BINARY LOGS",
    "XA COMMIT 'w'",
    "ALTER TABLE m ADD KEY kk (k, id)", "DELETE FROM m WHERE id > 1000",
    "TRUNCATE TABLE i", "FLUSH BINARY LOGS",
    "INSERT INTO m (id, k) VALUES (60,6)"]

# Statements that change tables with transactions and without, which the server
# collects apart, and gives an engine as one event group.
MIXED = [
    "CREATE DATABASE {0}", "USE {0}",
    "CREATE TABLE t (id INT PRIMARY KEY, k INT, c CHAR(50)) ENGINE={1}",
    "CREATE TABLE n (id INT PRIMARY KEY, k INT, c CHAR(50)) ENGINE=MyISAM",
    "CREATE SEQUENCE s ENGINE=InnoDB",
    "INSERT INTO n VALUES (1, 1, ''), (2, 2, '')",
    "CREATE TRIGGER also AFTER INSERT ON t FOR EACH ROW "
    "INSERT INTO n VALUES (NEW.id + 100000, NEW.k, NEW.c)",
    "INSERT INTO t VALUES (1, 1, ''), (2, 2, '')",
    "UPDATE t, n SET t.k = t.k + 1, n.k = n.k + 1 WHERE t.id = n.id",
    "INSERT INTO t VALUES (3, NEXT VALUE FOR s, ''), (4, NEXT VALUE FOR s, '')",
    # Either is too large for the cache, and both, and none after that.
    "INSERT INTO t SELECT seq + 10, seq, REPEAT('x', 50) FROM seq_1_to_2000",
    "DROP TRIGGER also",
    "INSERT INTO n SELECT seq + 10, seq, REPEAT('x', 50) FROM seq_1_to_2000",
    "UPDATE t, n SET t.k = 7, n.k = 7 WHERE t.id = n.id AND t.id > 1",
    "UPDATE t, n SET t.k = 8, n.k = 8 WHERE t.id = 1 AND n.id > 1",
    "UPDATE t, n SET t.k = 9, n.k = 9 WHERE t.id > 1 AND n.id = 1",
    "BEGIN", "INSERT INTO t VALUES (5, 5, '')", "UPDATE n SET k = 1",
    "UPDATE t, n SET t.k = 3, n.k = 3 WHERE t.id = n.id", "COMMIT",
    "INSERT INTO t VALUES (6, 6, '')"]

failed = 0


def check(what, good, more=""):
    global failed
    if not good:
        failed += 1
    print(("ok     " if good else "FAILED ") + what
          + (f": {str(more)[:900]}" if not good and more else ""), flush=True)


def files(s):
    return [name for name, _ in s.sql("SHOW BINARY LOGS")]


def events(s):
    """All of the log, but for the places of the events and the files."""
    out = []
    for name in files(s):
        try:
            found = s.sql(f"SHOW BINLOG EVENTS IN '{name}'")
        except Error:
            # InnoDB names one that nothing is in yet.
            if out and name == files(s)[-1] and name.endswith(".ibb"):
                break
            raise
        for _, _, kind, _, _, info in found:
            if kind in ("Format_desc", "Gtid_list", "Binlog_checkpoint",
                        "Rotate", "Stop", "Start_encryption"):
                continue
            info = re.sub(r"(xid=|table_id: )\d+", r"\1#", info)
            # The number that a transaction has in the server.
            info = re.sub(r"cid=\d+", "cid=#", info)
            out.append((kind, info))
    return out


def mixed(x, y):
    """Both servers have the same of `MIXED`, whatever engine the tables are in. But
    the log in InnoDB has it only of tables in InnoDB: of others MariaDB 12.3.4
    loses what the statement did to those without transactions."""
    logs = []
    for s, name, engine in ((x, "mixed", "InnoDB"), (y, "mixed", "InnoDB"),
                            (y, "mixes", "MYSUP")):
        for q in MIXED:
            s.sql(q.format(name, engine))
        log = [(kind, info.replace("mixes", "mixed").replace(
            "ENGINE=MYSUP", "ENGINE=InnoDB")) for kind, info in events(s)]
        # The last time that this was done. The numbers of the groups differ.
        first = max(i for i, (_, info) in enumerate(log)
                    if "CREATE DATABASE mixed" in info)
        logs.append([(kind, re.sub(r"GTID [0-9-]+", "GTID", info))
                     for kind, info in log[first:]])
        s.sql("USE d")
    for log, of in zip(logs[1:], ("InnoDB", "MySup")):
        diff = [d for d in difflib.unified_diff(
            [f"{k} {i}" for k, i in logs[0]], [f"{k} {i}" for k, i in log],
            "InnoDB", "MySup", "", "", 0, "")]
        check(f"{len(log)} events of statements on tables with transactions, in {of}, "
              "and without", len(log) > 100 and not diff, "\n".join(diff[:20]))


def rows(s):
    return [s.sql(f"SELECT COUNT(*), SUM(id), SUM(k) FROM d.{t}")
            for t in "mia"]


def refused(s, statement):
    try:
        s.sql(statement)
        return ""
    except Error as e:
        return str(e)


def same(server, plugin):
    phases.WORK = "/var/tmp/mysup-bench/engine-binlog"
    options = [("binlog_cache_size", "8K"), ("sync_binlog", "1"),
               ("max_binlog_size", "1G"), ("binlog_format", "ROW")]
    insts = phases.make(server, plugin, {
        engine: [("log-bin", None), ("binlog_storage_engine", engine)]
        + options for engine in ("innodb", "mysup")})
    a, b = insts["innodb"], insts["mysup"]
    try:
        for inst in (a, b):
            inst.start()
            s, other = Session(inst.sock), Session(inst.sock)
            for q in TABLES + STATEMENTS:
                if q.startswith("other: "):
                    other.sql(q[7:])
                else:
                    s.sql(q)
        x, y = Session(a.sock), Session(b.sock)
        check("the log is in MySup", y.sql(
            "SELECT @@binlog_storage_engine")[0][0].upper() == "MYSUP"
            and all(re.fullmatch(r"binlog-\d{6}\.sup", f) for f in files(y))
            and len(files(y)) == 3, files(y))
        ex, ey = events(x), events(y)
        diff = [d for d in difflib.unified_diff(
            [f"{k} {i}" for k, i in ex], [f"{k} {i}" for k, i in ey],
            "InnoDB", "MySup", "", "", 0, "")]
        check(f"{len(ex)} events are the same in both", ex and not diff,
              "\n".join(diff[:20]))
        check("the tables too", rows(x) == rows(y), (rows(x), rows(y)))
        state = "SELECT @@gtid_binlog_state, @@gtid_binlog_pos"
        check("and the GTID state", x.sql(state) == y.sql(state))
        mixed(x, y)
        was = events(y), y.sql(state), rows(y), files(y)
        b.kill()
        b.start()
        y = Session(b.sock)
        now = events(y), y.sql(state), rows(y), files(y)
        check("all of it is there after a kill", was == now,
              [w == n for w, n in zip(was, now)])
        reads(b, y)
        purges(b, y, state)
        b.stop()
        b.start()
        y = Session(b.sock)
        check("nor after a stop", files(y)[0] == "binlog-000000.sup"
              and "0-1-5" in str(y.sql(state)), (files(y), y.sql(state)))
        names(y)
        y.sql("SET gtid_domain_id = 7")
        y.sql("INSERT INTO d.m (id, k) VALUES (80, 1)")
        y.sql("SET gtid_domain_id = 0")
        y.sql("FLUSH BINARY LOGS")
        y.sql(f"PURGE BINARY LOGS TO '{files(y)[-1]}'")
        was = str(y.sql(state))
        y.sql("FLUSH BINARY LOGS DELETE_DOMAIN_ID = (7)")
        now = y.sql(state)[0][0]
        b.kill()
        b.start()
        y = Session(b.sock)
        check("a domain that was deleted does not come back", "7-1-1" in was
              and "7-" not in now and y.sql(state)[0][0] == now,
              (was, now, y.sql(state)))
    finally:
        for inst in (a, b):
            inst.kill()
    with open(b.errlog, errors="replace") as f:
        bad = [li for li in f if "[ERROR]" in li or "Assertion" in li]
    # The kill leaves Aria's table open.
    bad = [li for li in bad if "marked as crashed" not in li]
    check("nothing else in the error log", not bad, bad[:5])
    if not failed:
        shutil.rmtree(phases.WORK)


def dump(inst, *more):
    """The log as mariadb-binlog gets it from the server."""
    fl = inst.flavor
    return subprocess.run(
        [fl._find("mariadb-binlog"), "--no-defaults", "-R", "-uroot",
         "-S", inst.sock, "-vv", *more], capture_output=True, text=True,
        errors="replace", env=fl.env(), timeout=60)


def reads(inst, s):
    """As a replica reads it: from the beginning, and from a GTID on."""
    first = files(s)[0]
    r = dump(inst, "--to-last-log", first)
    check("mariadb-binlog reads by file from no log in an engine",
          "GTID" in r.stderr, r.stderr[-300:])
    last = int(re.search(r"0-1-(\d+)", str(s.sql(
        "SELECT @@gtid_binlog_pos")))[1])
    for after in (1, 5, last - 1):
        r = dump(inst, f"--start-position=0-1-{after}", "--to-last-log",
                 first)
        got = [int(n) for n in re.findall(r"GTID 0-1-(\d+)", r.stdout)]
        check(f"read from after transaction {after} on",
              got == list(range(after + 1, last + 1)),
              (r.returncode, got[:5], got[-3:], last, r.stderr[-300:]))


def purges(inst, s, state):
    names = files(s)
    was = s.sql(state)
    check("no file of another name is purged to", "1373" in refused(
        s, "PURGE BINARY LOGS TO 'binlog-000099.sup'"))
    s.sql(f"PURGE BINARY LOGS TO '{names[1]}'")
    check("a file is purged", files(s) == names[1:], files(s))
    check("the GTID state stays", s.sql(state) == was)
    check("what is purged is gone", "ERROR" in refused(
        s, f"SHOW BINLOG EVENTS IN '{names[0]}'").upper()
        or refused(s, f"SHOW BINLOG EVENTS IN '{names[0]}'"))
    # A transaction with much of it in the log, in a file that goes.
    t = Session(inst.sock)
    t.sql("USE d")
    t.sql("BEGIN")
    t.sql("INSERT INTO d.m SELECT seq + 400000, seq, '' FROM seq_1_to_3000")
    s.sql("FLUSH BINARY LOGS")
    s.sql("FLUSH BINARY LOGS")
    s.sql(f"PURGE BINARY LOGS TO '{files(s)[-1]}'")
    t.sql("COMMIT")
    got = events(s)
    check("a transaction keeps what it wrote before a purge",
          len(files(s)) == 1 and got[-1][0] == "Xid"
          and sum(k.startswith("Write_rows") for k, _ in got) > 3,
          [k for k, _ in got])
    by_itself(s)
    held(inst, s)
    # One prepared, and one with much of it in the log, over a reset.
    t.sql("XA START 'p'")
    t.sql("INSERT INTO d.m SELECT seq + 500000, seq, '' FROM seq_1_to_3000")
    t.sql("XA END 'p'")
    t.sql("XA PREPARE 'p'")
    u = Session(inst.sock)
    u.sql("USE d")
    u.sql("BEGIN")
    u.sql("INSERT INTO d.m SELECT seq + 600000, seq, '' FROM seq_1_to_3000")
    s.sql("RESET MASTER")
    check("a log that was reset is empty",
          files(s) == ["binlog-000000.sup"] and not events(s)
          and s.sql(state) == [["", ""]], (files(s), s.sql(state)))
    for i in range(3):
        s.sql(f"INSERT INTO d.m (id, k) VALUES ({70 + i}, 1)")
    check("and begins anew", re.findall(r"GTID 0-1-(\d+)", str(events(s)))
          == ["1", "2", "3"], events(s))
    t.sql("XA COMMIT 'p'")
    u.sql("COMMIT")
    # Without an `Xid` where it was an XA's.
    got = " ".join("W" if k.startswith("Write_rows") else k
                   for k, _ in events(s)).split("Gtid ")[-2:]
    check("what was under way at a reset is written whole",
          re.fullmatch("Annotate_rows Table_map (W ){4,}Query ", got[0])
          and re.fullmatch("Annotate_rows Table_map (W ){4,}Xid", got[1])
          and "0-1-5" in str(s.sql(state)), (got, s.sql(state)))


def held(inst, s):
    """A file that somebody still reads stays, and those after it."""
    s.sql("USE d")
    s.sql("FLUSH BINARY LOGS")
    before = s.sql("SELECT @@gtid_binlog_pos")[0][0]
    # More than what the server has to send can wait on its way.
    s.sql("CREATE TABLE h (id INT PRIMARY KEY, c VARCHAR(2000)) ENGINE=MYSUP")
    for i in range(4):
        s.sql("INSERT INTO h SELECT seq, REPEAT('x', 2000) FROM "
              f"seq_{i * 1000 + 1}_to_{i * 1000 + 1000}")
    reads_it = files(s)[-1]
    for i in range(2):
        s.sql("FLUSH BINARY LOGS")
        s.sql(f"INSERT INTO h VALUES ({i + 5000}, '')")
    fl = inst.flavor
    reader = subprocess.Popen(
        [fl._find("mariadb-binlog"), "--no-defaults", "-R", "-uroot", "-S",
         inst.sock, f"--start-position={before}", "--to-last-log", reads_it],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=fl.env())
    try:
        # It takes nothing until it is asked below.
        until = time.time() + 20
        while time.time() < until and not s.sql(
                "SELECT 1 FROM information_schema.processlist WHERE "
                "command = 'Binlog Dump' AND state = 'Writing to net'"):
            time.sleep(0.05)
        was = files(s)
        said = refused(s, f"PURGE BINARY LOGS TO '{was[-1]}'")
        now = files(s)
        check("a file that is read stays", "1378" in said
              and now == was[was.index(reads_it):] and len(now) == 3,
              (said, reads_it, was, now))
        out = reader.communicate(timeout=60)[0].decode(errors="replace")
    finally:
        reader.kill()
    first = int(before.split(",")[0].split("-")[2]) + 1
    got = [int(n) for n in re.findall(r"GTID 0-1-(\d+)", out)]
    check("and who reads it gets all of it", reader.returncode == 0
          and got == list(range(first, first + 7)), (got, first, out[-300:]))
    s.sql(f"PURGE BINARY LOGS TO '{was[-1]}'")
    check("then it is purged", files(s) == was[-1:], files(s))
    s.sql("DROP TABLE h")


def names(s):
    """The log has the names of InnoDB's transactions until InnoDB has them on the
    device, which here it does by itself only once a second."""
    def now():
        got = {name.lower(): int(value) for name, value in s.sql(
            "SHOW GLOBAL STATUS WHERE Variable_name IN "
            "('Mysup_log_names', 'Innodb_lsn_current', 'Innodb_lsn_flushed')")}
        return (got["mysup_log_names"], got["innodb_lsn_current"],
                got["innodb_lsn_flushed"])

    s.sql("SET GLOBAL innodb_flush_log_at_trx_commit = 0")
    s.sql("CREATE TABLE d.names (id INT PRIMARY KEY AUTO_INCREMENT, k INT) "
          "ENGINE = InnoDB")
    most, last, there = 0, 0, []
    for _ in range(3500):
        s.sql("INSERT INTO d.names (k) VALUES (1)")
        kept, current, flushed = now()
        if kept < most // 2:
            # Before the last commit there was so much of InnoDB's log.
            there.append(flushed > last)
            most = 0
        most, last = max(most, kept), current
    s.sql("SET GLOBAL innodb_flush_log_at_trx_commit = 1")
    check("names are forgotten once InnoDB has written what it did",
          len(there) == 3 and all(there), (there, most))


def by_itself(s):
    """The purges that nobody asks for: by how large the log is, and by how old."""
    for name, value in (("slave_connections_needed_for_purge", 0),
                        ("max_binlog_size", 65536)):
        s.sql(f"SET GLOBAL {name} = {value}")
    s.sql("USE d")

    def fill():
        for _ in range(12):
            s.sql("UPDATE m SET k = k + 1 WHERE id > 700000")
    s.sql("INSERT INTO m SELECT seq + 700000, seq, REPEAT('y', 150) "
          "FROM seq_1_to_300")
    fill()
    many = files(s)
    check("a file ends at max_binlog_size", len(many) >= 10, many)
    s.sql("SET GLOBAL max_binlog_total_size = 200000")
    fill()
    few = files(s)
    check("the log keeps to max_binlog_total_size",
          2 <= len(few) <= 5 and few[0] > many[-1], few)
    s.sql("SET GLOBAL max_binlog_total_size = 0")
    fill()
    before = files(s)
    s.sql("SET GLOBAL binlog_expire_logs_seconds = 1")
    time.sleep(2.5)
    # It is looked at by the first who writes to another file.
    s.sql("FLUSH BINARY LOGS")
    s.sql("INSERT INTO m (id, k) VALUES (65, 1)")
    check("and to binlog_expire_logs_seconds",
          len(files(s)) <= 2 and len(before) >= 10, (before, files(s)))
    s.sql("SET GLOBAL binlog_expire_logs_seconds = 0")
    s.sql("SET GLOBAL max_binlog_size = 1073741824")


# -- the server's own tests --------------------------------------------------


def listed():
    """What binlog_differs.txt says: {tables: {test: (how, why)}}."""
    out = {"innodb": {}, "mysup": {}}
    with open(f"{HERE}/binlog_differs.txt") as f:
        for line in f:
            if line.strip() and not line.startswith("#"):
                name, tables, how, why = line.strip().split(None, 3)
                assert how in ("not", "differs"), line
                for t in out if tables == "both" else (tables,):
                    out[t][name] = (how, why)
    return out


def translate(text, path, tables):
    """A file of the suite for a log in MySup, and tables in `tables`."""
    text = text.replace(".ibb", ".sup")
    text = text.replace("suite/binlog_in_engine", f"suite/{SUITE}")
    text = re.sub(r"(?i)(binlog[-_]storage[-_]engine=)innodb", r"\1mysup",
                  text)
    text = re.sub(r"--binlog-directory=\S+", "", text)
    text = text.replace("include/have_innodb_binlog.inc",
                        f"suite/{SUITE}/include/have_mysup_binlog.inc")
    # A file in MySup is there as soon as it is named.
    text = text.replace("include/wait_for_engine_binlog.inc",
                        f"suite/{SUITE}/include/no_wait.inc")
    # MySup keeps what a transaction wrote whatever is purged.
    text = re.sub(r"(?m)^--error (ER_LOG_IN_USE|ER_BINLOG_IN_USE_TRX)$",
                  r"--error 0,\1", text)
    if tables == "mysup":
        text = re.sub(r"(?i)(engine *= *)innodb\b", r"\1MYSUP", text)
        text = re.sub(r"(?i)(create sequence .*engine *= *)mysup",
                      r"\1InnoDB", text)
        # What MySup has no columns for, and no rows of that length.
        text = re.sub(
            r"(?im)^((?:eval )?(?:create|alter) table .*)$",
            lambda m: re.sub(
                r"(?i)\b(LONG)?BLOB\b", "VARBINARY(60000)", re.sub(
                    r"(?i)\b(LONG)?TEXT\b",
                    "VARCHAR(60000) CHARACTER SET latin1", m[1])), text)
        text = re.sub(r"(?i)(repeat\([^()]*, *)100000\)", r"\g<1>50000)",
                      text)
        text = text.replace(
            "t1 (a INT, b VARCHAR(100)) ENGINE=MYSUP",
            "t1 (a INT, b VARCHAR(100), n BIGINT INVISIBLE AUTO_INCREMENT "
            "PRIMARY KEY) ENGINE=MYSUP")
        text = text.replace("t (a INT) ENGINE=MYSUP",
                            "t (a INT PRIMARY KEY) ENGINE=MYSUP")
    if path.endswith(".cnf"):
        more = ("\nplugin-load-add=ha_mysup.so"
                "\nplugin-maturity=experimental")
        if tables == "mysup":
            more += "\ngtid-pos-auto-engines=mysup"
        text = re.sub(r"(?m)^(binlog-storage-engine=mysup)$", r"\1" + more,
                      text)
    return text


def plain(text):
    """An answer without what is to differ: names, numbers and sizes of files,
    an engine's name, and the lengths `translate` changed."""
    text = re.sub(r"(binlog|master-bin|slave-bin)-\d+\.sup", r"\1-N.sup",
                  text)
    text = re.sub(r"(?m)^(\S+\.sup\t)\d+$", r"\1#", text)
    text = re.sub(r"(?i)engine *= *(innodb|mysup)", "ENGINE=X", text)
    text = text.replace("binlog_storage_engine\ninnodb",
                        "binlog_storage_engine\nmysup")
    text = re.sub(r"\t100000$", "\t50000", text, flags=re.M)
    refusal = "A purgeable log is in use, will not purge"
    return [li for li in text.split("\n") if refusal not in li]


def suite_of(server, plugin, tables, only):
    mtr.WORK = f"/var/tmp/mysup-bench/engine-binlog-{tables}"
    tests = mtr.prepare(server, plugin)
    new = f"{tests}/suite/{SUITE}"
    shutil.copytree(f"{server}/mariadb-test/suite/binlog_in_engine", new)
    for path in glob.glob(f"{new}/**", recursive=True):
        if os.path.isfile(path):
            with open(path, errors="surrogateescape") as f:
                text = f.read()
            with open(path, "w", errors="surrogateescape") as f:
                f.write(translate(text, path, tables))
    inc = f"{server}/mariadb-test/include/have_innodb_binlog"
    with open(f"{inc}.opt") as f:
        opt = f.read().replace("engine=innodb", "engine=mysup")
    with open(f"{inc}.inc") as f:
        have = f.read() + (
            '\nif (`SELECT @@GLOBAL.binlog_storage_engine != "mysup"`)\n{\n'
            "  --die the log is not in MySup\n}\n")
    for name, text in (("have_mysup_binlog.opt", opt),
                       ("have_mysup_binlog.inc", have),
                       ("no_wait.inc", "--let $wait_notfound= 0\n")):
        with open(f"{new}/include/{name}", "w") as f:
            f.write(text)
    differs = listed()[tables]
    all_of_it = sorted(os.path.basename(p)[:-5]
                       for p in glob.glob(f"{new}/*.test"))
    unknown = set(differs) - set(all_of_it)
    check("every test that is listed is there", not unknown, unknown)
    names = only or [n for n in all_of_it
                     if differs.get(n, ("",))[0] != "not"]
    want = {}
    for n in names:
        with open(f"{new}/{n}.result", errors="replace") as f:
            want[n] = f.read()

    def one(part):
        mine = names[part::PARTS]
        if not mine:
            return ""
        base = 70 if tables == "mysup" else 80
        r = subprocess.run(
            ["perl", "mariadb-test-run.pl", f"--suite={SUITE}", "--force",
             "--max-test-fail=0", "--retry=0", "--testcase-timeout=2",
             "--max-save-datadir=0", "--max-save-core=0", "--record",
             f"--vardir={mtr.WORK}/var-{part}", *mine],
            cwd=tests, env=dict(os.environ, MTR_BUILD_THREAD=str(base + part)),
            capture_output=True, text=True, errors="replace")
        with open(f"{mtr.WORK}/out-{part}.txt", "w") as f:
            f.write(r.stdout + r.stderr)
        return r.stdout

    with concurrent.futures.ThreadPoolExecutor(PARTS) as pool:
        out = list(pool.map(one, range(PARTS)))
    seen, bad = {}, 0
    for text in out:
        for part in re.split(rf"(?m)^(?={SUITE}\.\S+ .*\[ )", text)[1:]:
            name, how = re.match(rf"{SUITE}\.(\S+).*?\[ (.+?) \]",
                                 part).groups()
            if how == "fail" and "Found warnings" in part.split("\n")[0]:
                # Said of every engine whose name is not in small letters.
                said = [li for li in part.split("^ Found warnings")[0]
                        .split("\n")[1:]
                        if re.match(r"\d{4}-\d\d-\d\d ", li)
                        and "gtid_slave_pos_MYSUP" not in li]
                how = "fail" if said else "pass"
            if how == "pass":
                with open(f"{new}/{name}.result", errors="replace") as f:
                    diff = list(difflib.unified_diff(
                        plain(want[name]), plain(f.read()), "InnoDB",
                        "MySup", "", "", 1, ""))
                if diff:
                    how = "differs"
                    with open(f"{mtr.WORK}/{name}.diff", "w") as f:
                        f.write("\n".join(diff))
            seen.setdefault(name, set()).add(how)
            expected = "differs" if name in differs else "pass"
            if how not in (expected, "skipped"):
                bad += 1
                print(f"FAILED tables in {tables}, {name}: {how}, and "
                      f"{expected} is expected; see {mtr.WORK}\n"
                      + "\n".join(part.split("\n")[1:12]), flush=True)
    missing = set(names) - set(seen)
    ran = sum(h != {"skipped"} for h in seen.values())
    check(f"tables in {tables}: {ran} of the server's tests pass on a log in "
          f"MySup, {len(all_of_it) - len(names)} are left out",
          not bad and not missing and ran, missing)
    if not bad and not missing and not only:
        shutil.rmtree(mtr.WORK)


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "suite":
        server, plugin = map(os.path.abspath, sys.argv[2:4])
        only = sys.argv[4:]
        for tables in ("innodb", "mysup"):
            suite_of(server, plugin, tables, only)
    else:
        same(os.path.abspath(sys.argv[1]), os.path.abspath(
            sys.argv[2] if len(sys.argv) > 2
            else os.path.join(HERE, "..", "build")))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
