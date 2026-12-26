#!/usr/bin/env python3
"""Load the built plugin into a server and check it against InnoDB.

    python3 engine/test.py SERVER [BUILD]

SERVER  a directory holding a MariaDB server's packages unpacked, the one
        the plugin was built for (bench/README.md, "Another server")
BUILD   where ha_mysup.so is, engine/build by default

The same rows go into a table in each engine, and every query below has
to answer the same from both; so do the scripts of tests/scripts.txt, which
several sessions run step by step. Starts a server of its own on a fresh data
directory under /var/tmp/mysup-bench, as the bench harness does, and stops
it. As root.
"""

import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "bench"))
sys.path.insert(0, os.path.join(HERE, "tests"))
import beside_innodb  # noqa: E402
from client import Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-test"
ROWS = 5000

# sysbench's table, with k drawn so that a value holds five rows.
SBTEST = ("(id INT NOT NULL, k INT NOT NULL DEFAULT 0, "
          "c CHAR(120) NOT NULL DEFAULT '', pad CHAR(60) NOT NULL DEFAULT '', "
          "PRIMARY KEY (id){key}) ENGINE={engine}")
FILL = ("INSERT INTO {t} SELECT seq, (seq * 7919) % 1000 + 1, "
        "CONCAT(LPAD(seq * 104729 % 99999989, 11, '0'), '-', "
        "LPAD(seq * 15485863 % 99999989, 11, '0')), "
        "LPAD(seq * 32452843 % 99999989, 11, '0') FROM seq_1_to_" + str(ROWS))

# Every one of these answers the same from InnoDB and from MySup.
QUERIES = [
    "SELECT COUNT(*), SUM(id), SUM(k), SUM(CRC32(c)), SUM(CRC32(pad)) FROM {t}",
    "SELECT c FROM {t} WHERE id = 1",
    "SELECT c FROM {t} WHERE id = 2500",
    "SELECT c FROM {t} WHERE id = 5000",
    "SELECT c FROM {t} WHERE id = 5001",
    "SELECT c FROM {t} WHERE id = 0",
    "SELECT c FROM {t} WHERE id = -7",
    "SELECT * FROM {t} WHERE id IN (5, 17, 4000, 9999) ORDER BY id",
    "SELECT c FROM {t} WHERE id BETWEEN 100 AND 199 ORDER BY id",
    "SELECT SUM(k) FROM {t} WHERE id BETWEEN 100 AND 199",
    "SELECT SUM(k), COUNT(*) FROM {t} WHERE id BETWEEN 4950 AND 5049",
    "SELECT c FROM {t} WHERE id BETWEEN 100 AND 199 ORDER BY c",
    "SELECT DISTINCT c FROM {t} WHERE id BETWEEN 100 AND 199 ORDER BY c",
    "SELECT id FROM {t} WHERE id > 4990 ORDER BY id",
    "SELECT id FROM {t} WHERE id >= 4990 AND id < 4995 ORDER BY id",
    "SELECT COUNT(*) FROM {t} WHERE id > 100 AND id <= 2600",
    "SELECT id, k, c, pad FROM {t} WHERE k IN "
    "(1, 2, 500, 999, 1000, 1001, 0, 77, 78, 79) ORDER BY id",
    "SELECT COUNT(k) FROM {t} WHERE k BETWEEN 10 AND 15 "
    "OR k BETWEEN 900 AND 905 OR k BETWEEN 995 AND 1005",
    "SELECT id FROM {t} WHERE k = 77 ORDER BY id",
    "SELECT id, c FROM {t} WHERE k = 77 ORDER BY id",
    "SELECT k, COUNT(*) FROM {t} WHERE k > 990 GROUP BY k ORDER BY k",
    "SELECT k, id FROM {t} FORCE INDEX (k_1) WHERE k >= 998 ORDER BY k, id",
    "SELECT COUNT(*) FROM {t} FORCE INDEX (k_1) WHERE k >= 0",
    "SELECT SUM(LENGTH(c)) FROM {t} FORCE INDEX (PRIMARY)",
    "SELECT MIN(id), MIN(k) FROM {t}",
    "SELECT MAX(id), MAX(k) FROM {t}",
    "SELECT MAX(id) FROM {t} WHERE id < 4000",
    "SELECT MAX(id) FROM {t} WHERE k = 77",
    # A descending order: sorted by the server, since no cursor goes
    # backward.
    "SELECT id FROM {t} WHERE id BETWEEN 100 AND 110 ORDER BY id DESC",
    "SELECT id, k FROM {t} WHERE k BETWEEN 10 AND 12 ORDER BY k DESC, id DESC",
    "SELECT id FROM {t} ORDER BY id DESC LIMIT 3",
    "SELECT COUNT(*) FROM {t} a JOIN {t} b ON b.id = a.k WHERE a.id < 200",
    "SELECT COUNT(*), SUM(b.id) FROM {t} a JOIN {t} b ON b.k = a.k "
    "WHERE a.id <= 50",
    "SELECT a.id, b.id FROM {t} a JOIN {t} b ON b.k = a.k AND b.id > a.id "
    "WHERE a.id BETWEEN 10 AND 12 ORDER BY a.id, b.id",
]

# Keys that are not sysbench's: signed and unsigned, wide and narrow, and
# a primary key of two columns read by its first.
WIDE = ("(a BIGINT NOT NULL, b SMALLINT UNSIGNED NOT NULL, "
        "x TINYINT NOT NULL, y MEDIUMINT NOT NULL, v CHAR(8) NOT NULL, "
        "PRIMARY KEY (x, y), KEY a (a), KEY b (b, a)) ENGINE={engine}")
WIDE_FILL = ("INSERT INTO {t} SELECT (n - 150) * 30000000019, "
             "n * 263 % 65536, n % 11 - 5, n - 150, LPAD(n, 8, '0') "
             "FROM (SELECT CAST(seq AS SIGNED) n FROM seq_1_to_300) s")
WIDE_QUERIES = [
    "SELECT COUNT(*), SUM(a), SUM(b), SUM(x), SUM(y), SUM(CRC32(v)) FROM {t}",
    "SELECT x, y FROM {t} ORDER BY x, y",
    "SELECT v FROM {t} WHERE x = -5 ORDER BY y",
    "SELECT v FROM {t} WHERE x = 3 AND y > 0 ORDER BY y",
    "SELECT v FROM {t} WHERE x = 3 AND y = 14",
    "SELECT v FROM {t} WHERE x > 3 ORDER BY x, y",
    "SELECT v FROM {t} WHERE x BETWEEN -1 AND 1 AND y < -100 ORDER BY x, y",
    "SELECT a FROM {t} WHERE a > -3000000000000 AND a < 3000000000000 "
    "ORDER BY a",
    "SELECT a, v FROM {t} WHERE a < 0 ORDER BY a",
    "SELECT v FROM {t} WHERE a = 30000000019",
    "SELECT b, a FROM {t} WHERE b > 60000 ORDER BY b, a",
    "SELECT v FROM {t} WHERE b = 263",
    "SELECT COUNT(*) FROM {t} WHERE b BETWEEN 1000 AND 30000",
]

# Statements that change the tables: every engine has to say the same of how
# many rows, and to hold the same after each.
CHANGES = [
    "UPDATE {t} SET k = k + 1 WHERE id = 2500",
    "UPDATE {t} SET c = REPEAT('x', 120) WHERE id = 2501",
    "UPDATE {t} SET k = k + 7 WHERE k BETWEEN 70 AND 80",
    "UPDATE {t} SET id = id + 100000 WHERE id BETWEEN 300 AND 309",
    "UPDATE {t} SET k = 5",
    "UPDATE {t} SET k = 5",
    "UPDATE {t} SET k = (id * 7919) % 1000 + 1",
    "DELETE FROM {t} WHERE id = 17",
    "DELETE FROM {t} WHERE id = 17",
    "INSERT INTO {t} VALUES (17, 77, 'again', 'pad')",
    "DELETE FROM {t} WHERE k IN (1, 2, 78)",
    "DELETE FROM {t} WHERE id > 100000",
    "INSERT INTO {t} SELECT id + 40000, k, c, pad FROM {t} WHERE id <= 1000",
    "REPLACE INTO {t} VALUES (18, 77, 'other', 'pad'), (60000, 1, 'c', 'p')",
    "INSERT INTO {t} VALUES (18, 1, 'c', 'p'), (60001, 1, 'c', 'p') "
    "ON DUPLICATE KEY UPDATE k = 79",
    "DELETE FROM {t} WHERE id >= 40000 ORDER BY id LIMIT 500",
]

# What the access to each of sysbench's queries is, to see that the
# optimizer chose for MySup what it chose for InnoDB.
PLANS = [
    "SELECT c FROM {t} WHERE id = 2500",
    "SELECT SUM(k) FROM {t} WHERE id BETWEEN 100 AND 199",
    "SELECT c FROM {t} WHERE id BETWEEN 100 AND 199",
    "SELECT id, k, c, pad FROM {t} WHERE k IN "
    "(1, 2, 500, 999, 1000, 1001, 0, 77, 78, 79)",
    "SELECT COUNT(k) FROM {t} WHERE k BETWEEN 10 AND 15 "
    "OR k BETWEEN 900 AND 905 OR k BETWEEN 995 AND 1005",
]


# The settings of the engine's own, at their defaults.
OURS = {"mysup_lock_wait_timeout": "50",
        "mysup_max_transaction_bytes": "1073741824",
        "mysup_memory_budget": str(256 << 20)}


class Check:
    def __init__(self):
        self.failed = 0

    def __call__(self, what, ok, got=""):
        print(("ok     " if ok else "FAILED ") + what
              + (f": {got}" if got != "" else ""), flush=True)
        self.failed += not ok


def refused(inst, query):
    """Whether the server refused a statement, and its error."""
    cmd = inst._client() + ["-e", query]
    r = subprocess.run(cmd, capture_output=True, text=True,
                       env=inst.flavor.env())
    errors = [line for line in r.stderr.splitlines() if "ERROR" in line]
    return r.returncode != 0, errors[-1] if errors else r.stderr.strip()


def same(inst, check, queries, tables, label):
    """Each query answers the same from every table as from the first."""
    wrong = 0
    session = Session(inst.sock)
    for q in queries:
        want = session.sql(q.format(t=tables[0]))
        for t in tables[1:]:
            got = session.sql(q.format(t=t))
            if got != want:
                wrong += 1
                check(f"{t}: {q}", False,
                      f"{len(got)} rows {got[:2]} for {len(want)} {want[:2]}")
    session.close()
    check(f"{label}: {len(queries)} queries answer as InnoDB's do", not wrong)


def changes(inst, check, tables):
    """Each statement of CHANGES changes as many rows in every table, and
    leaves the same behind, by the rows and by the index."""
    look = ("SELECT COUNT(*), SUM(id), SUM(k), SUM(CRC32(CONCAT(id, c, pad))) "
            "FROM {t} FORCE INDEX (PRIMARY)",
            "SELECT COUNT(*), SUM(id), SUM(k), SUM(CRC32(CONCAT(k, ':', id))) "
            "FROM {t} FORCE INDEX (k_1) WHERE k >= 0")
    wrong = 0
    for q in CHANGES:
        all_ = "; ".join([q, "SELECT ROW_COUNT()", *look])
        want = inst.sql(all_.format(t=tables[0]))
        got = inst.sql(all_.format(t=tables[1]))
        if got != want:
            wrong += 1
            check(q, False, f"{got} for {want}")
    check(f"{len(CHANGES)} statements change what they change in InnoDB",
          not wrong)
    same(inst, check, QUERIES, tables, "after them")
    checked = inst.sql(f"CHECK TABLE {tables[1]}")
    check("CHECK TABLE finds the table whole", checked[0][-1] == "OK", checked)


def plan(inst, query, t):
    row = inst.sql("EXPLAIN " + query.format(t=t))[0]
    return row[3], row[5]          # the access type and the key


def settings(build, more=()):
    return [
        ("skip-networking", None),
        # The plugin's directory in place of the server's: the last
        # setting of a name wins.
        ("plugin_dir", build),
        # It says what it is, and a stable server loads nothing below
        # gamma unless told to.
        ("plugin_maturity", "experimental"),
        ("plugin-load-add", "ha_mysup.so"),
    ] + list(more)


def main():
    server = sys.argv[1]
    build = os.path.abspath(sys.argv[2] if len(sys.argv) > 2
                            else os.path.join(HERE, "build"))
    check = Check()
    if os.path.exists(WORK):
        shutil.rmtree(WORK)
    os.makedirs(WORK)
    inst = Instance(Flavor(server), WORK, "engine-test")
    inst.write_cnf(settings(build))
    inst.init()
    inst.start()
    try:
        print(inst.flavor.version())
        row = inst.sql(
            "SELECT PLUGIN_STATUS, PLUGIN_TYPE, PLUGIN_LIBRARY, "
            "PLUGIN_MATURITY FROM information_schema.PLUGINS "
            "WHERE PLUGIN_NAME='MYSUP'")
        check("the server loaded the plugin", bool(row)
              and row[0][:3] == ["ACTIVE", "STORAGE ENGINE", "ha_mysup.so"],
              row)
        status = dict(inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup%'"))
        check("the Rust core answers through the plugin",
              len(status.get("Mysup_supdb_commit", "")) == 40
              and status.get("Mysup_core_abi") == "6",
              {k: v for k, v in status.items() if not k.startswith("Mysup_z")})
        check("supdb's counters are shown",
              status.get("Mysup_z_reads", "").isdigit()
              and status.get("Mysup_z_form_files", "").isdigit(),
              sum(k.startswith("Mysup_z_") for k in status))
        variables = dict(inst.sql("SHOW GLOBAL VARIABLES LIKE 'mysup%'"))
        check("the options are at their defaults",
              variables == {**OURS, "mysup_read_advice": "adaptive",
                            "mysup_scan_prefetch": "off",
                            "mysup_zpages": "auto"}, variables)

        # sysbench's table, three ways: InnoDB, MySup with its index
        # from the start, and MySup with the index added after the load,
        # which is how sysbench makes it.
        inst.sql("CREATE DATABASE d")
        key = ", KEY k_1 (k)"
        inst.sql("CREATE TABLE d.i " + SBTEST.format(key=key, engine="InnoDB"))
        inst.sql("CREATE TABLE d.m " + SBTEST.format(key=key, engine="MYSUP"))
        inst.sql("CREATE TABLE d.late " + SBTEST.format(key="", engine="MYSUP"))
        store = os.path.join(inst.datadir, "#mysup")
        check("one store holds every table",
              os.path.exists(os.path.join(store, "manifest"))
              and not [f for f in os.listdir(os.path.join(inst.datadir, "d"))
                       if not f.endswith((".frm", ".ibd", ".opt"))],
              sorted(os.listdir(os.path.join(inst.datadir, "d"))))
        check("and is no database",
              "#mysup" not in inst.sql_text("SHOW DATABASES"))
        inst.sql(FILL.format(t="d.i"), db="d")
        inst.sql("INSERT INTO d.m SELECT * FROM d.i")
        inst.sql(FILL.format(t="d.late"), db="d")
        inst.sql("CREATE INDEX k_1 ON d.late (k)")
        check("an index added after the load is there",
              "KEY `k_1`" in inst.sql_text("SHOW CREATE TABLE d.late"))
        tables = ["d.i", "d.m", "d.late"]
        same(inst, check, QUERIES, tables, "before ANALYZE")
        for t in tables:
            inst.sql(f"OPTIMIZE TABLE {t}")
            inst.sql(f"ANALYZE TABLE {t}")
        same(inst, check, QUERIES, tables, "after OPTIMIZE and ANALYZE")
        rows = inst.sql("SELECT TABLE_NAME, TABLE_ROWS FROM "
                        "information_schema.TABLES WHERE TABLE_SCHEMA='d' "
                        "AND ENGINE='MYSUP' ORDER BY 1")
        check("it knows how many rows it holds",
              rows == [["late", str(ROWS)], ["m", str(ROWS)]], rows)
        for q in PLANS:
            want = plan(inst, q, "d.i")
            got = plan(inst, q, "d.m")
            check(f"the plan is InnoDB's, {want[0]} on {want[1]}",
                  got == want, "" if got == want else f"{got}: {q}")

        # A descending order is the server's sort over a forward read,
        # where InnoDB reads its index backward.
        desc = "SELECT id FROM {t} WHERE id BETWEEN 100 AND 110 ORDER BY id DESC"
        extra = [inst.sql("EXPLAIN " + desc.format(t=t))[0][-1]
                 for t in ("d.i", "d.m")]
        check("a descending order is sorted, not read backward",
              "filesort" not in extra[0] and "filesort" in extra[1], extra)

        inst.sql("CREATE TABLE d.wi " + WIDE.format(engine="InnoDB"))
        inst.sql("CREATE TABLE d.wm " + WIDE.format(engine="MYSUP"))
        inst.sql(WIDE_FILL.format(t="d.wi"), db="d")
        inst.sql("INSERT INTO d.wm SELECT * FROM d.wi")
        inst.sql("ANALYZE TABLE d.wi, d.wm")
        same(inst, check, WIDE_QUERIES, ["d.wi", "d.wm"], "other keys")

        # A statement that writes more rows than the engine commits at
        # once, and then the copy of the whole table behind CREATE INDEX.
        many = FILL.replace("seq_1_to_" + str(ROWS), "seq_1_to_25000")
        for t, engine in (("d.bi", "InnoDB"), ("d.bm", "MYSUP")):
            inst.sql(f"CREATE TABLE {t} " + SBTEST.format(key="", engine=engine))
            inst.sql(many.format(t=t), db="d")
            inst.sql(f"CREATE INDEX k_1 ON {t} (k)")
        same(inst, check, QUERIES, ["d.bi", "d.bm"],
             "25,000 rows from one statement")
        changes(inst, check, ["d.bi", "d.bm"])

        # What it does not do is refused, and leaves the table as it was.
        for what, q in [
            ("a second row of one key",
             "INSERT INTO d.m VALUES (17, 1, 'c', 'pad')"),
            ("a table with no primary key",
             "CREATE TABLE d.x (a INT NOT NULL) ENGINE=MYSUP"),
            ("a key on a column that is not an integer",
             "CREATE TABLE d.x (a INT NOT NULL PRIMARY KEY, "
             "c CHAR(8) NOT NULL, KEY (c)) ENGINE=MYSUP"),
            ("a key on a column that may be NULL",
             "CREATE TABLE d.x (a INT NOT NULL PRIMARY KEY, b INT, KEY (b)) "
             "ENGINE=MYSUP"),
            ("a second unique key",
             "CREATE TABLE d.x (a INT NOT NULL PRIMARY KEY, b INT NOT NULL, "
             "UNIQUE (b)) ENGINE=MYSUP"),
            ("a BLOB", "CREATE TABLE d.x (a INT NOT NULL PRIMARY KEY, b BLOB) "
                       "ENGINE=MYSUP"),
            ("a foreign key",
             "CREATE TABLE d.x (a INT NOT NULL PRIMARY KEY, "
             "FOREIGN KEY (a) REFERENCES d.m (id)) ENGINE=MYSUP"),
            ("a temporary table",
             "CREATE TEMPORARY TABLE d.x (a INT NOT NULL PRIMARY KEY) "
             "ENGINE=MYSUP"),
            ("a partitioned table",
             "CREATE TABLE d.x (a INT NOT NULL PRIMARY KEY) ENGINE=MYSUP "
             "PARTITION BY HASH (a) PARTITIONS 2"),
            ("SERIALIZABLE",
             "SET SESSION TRANSACTION ISOLATION LEVEL SERIALIZABLE; "
             "SELECT * FROM d.m WHERE id = 1"),
            ("an XA transaction",
             "XA START 'x'; SELECT * FROM d.m WHERE id = 1"),
        ]:
            no, why = refused(inst, q)
            check(f"refused: {what}", no, why)
        same(inst, check, QUERIES[:1], tables, "after what was refused")
        # But a look at the whole table is not refused at SERIALIZABLE: the
        # server would say that the table is corrupt.
        looked = Session(inst.sock, "d")
        looked.sql("SET SESSION TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        said = [looked.sql(f"{what} TABLE m")[-1][-1] for what in
                ("CHECK", "ANALYZE", "OPTIMIZE")]
        sums = [r[1] for r in looked.sql("CHECKSUM TABLE i, m")]
        looked.close()
        check("CHECK, ANALYZE, OPTIMIZE and CHECKSUM at SERIALIZABLE",
              said == ["OK"] * 3 and sums[0] and sums[0] == sums[1],
              [said, sums])

        # A scan in groups, whose ranges are of the index's second column. The
        # server hands them over with keys that say nothing of the first.
        looked = Session(inst.sock, "d")
        looked.sql("CREATE TABLE late_range (b INT NOT NULL PRIMARY KEY, a INT "
                   "NOT NULL, KEY k (a, b)) ENGINE=MYSUP")
        looked.sql("INSERT INTO late_range SELECT seq, seq % 8 FROM seq_1_to_20")
        looked.sql("ANALYZE TABLE late_range")
        wrong, grouped = [], 0
        for what in ("b > 0 AND (a = 5 OR b <= 2)",
                     "b > 0 AND (a > 1 OR b <= 2)",
                     "(a = 1 OR b < 9) AND (b > 0 OR b = -1)",
                     "(a > 3 OR b < 3) AND (b > 0 OR b = -5)"):
            q = f"SELECT DISTINCT a, b FROM late_range {{}} WHERE {what}"
            grouped += "group-by" in str(looked.sql("EXPLAIN " + q.format("")))
            got, right = (sorted(looked.sql(q.format(hint)))
                          for hint in ("", "IGNORE INDEX (k)"))
            if got != right:
                wrong.append((what, got, right))
        looked.sql("DROP TABLE late_range")
        looked.close()
        check("a scan in groups with ranges of a later column",
              grouped and not wrong, [grouped, wrong])

        failed = beside_innodb.main(inst.sock, say=lambda line: print(
            line if line[:6] in ("ok    ", "FAILED") else "       " + line))
        check("sessions beside one another are answered as InnoDB's",
              not failed)

        inst.sql("RENAME TABLE d.late TO d.moved")
        tables[2] = "d.moved"
        inst.stop()
        inst.start()
        same(inst, check, QUERIES, tables, "after a rename and a restart")
        same(inst, check, WIDE_QUERIES, ["d.wi", "d.wm"],
             "other keys, after the restart")

        # supdb's other read advice and its compact form built for every
        # table: the same answers.
        inst.stop()
        inst.write_cnf(settings(build, [("mysup_read_advice", "prefetch"),
                                        ("mysup_zpages", "always")]))
        inst.start()
        variables = dict(inst.sql("SHOW GLOBAL VARIABLES LIKE 'mysup%'"))
        check("supdb's options are the server's to set",
              variables == {**OURS, "mysup_read_advice": "prefetch",
                            "mysup_scan_prefetch": "off",
                            "mysup_zpages": "always"}, variables)
        inst.sql("OPTIMIZE TABLE d.m, d.moved, d.wm")
        same(inst, check, QUERIES, tables,
             "asking ahead, with the compact form")
        same(inst, check, WIDE_QUERIES, ["d.wi", "d.wm"],
             "other keys, asking ahead, with the compact form")
        status = dict(inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup_z%'"))
        print("       " + ", ".join(
            f"{k[8:]} {v}" for k, v in sorted(status.items()) if v != "0"))

        # supdb's experiment for a range read from the compact form, which
        # asks for the pages the range will cross: the same answers. These
        # tables are too small for supdb to build that form of, so nothing
        # is asked here; the bench's table shows the asks.
        inst.stop()
        inst.write_cnf(settings(build, [("mysup_zpages", "always"),
                                        ("mysup_scan_prefetch", "on")]))
        inst.start()
        variables = dict(inst.sql("SHOW GLOBAL VARIABLES LIKE 'mysup%'"))
        check("asking ahead through the compact form is the server's to set",
              variables == {**OURS, "mysup_read_advice": "adaptive",
                            "mysup_scan_prefetch": "on",
                            "mysup_zpages": "always"}, variables)
        inst.sql("OPTIMIZE TABLE d.m, d.moved, d.wm")
        same(inst, check, QUERIES, tables, "with that set")
        same(inst, check, WIDE_QUERIES, ["d.wi", "d.wm"],
             "other keys, with that set")
        status = dict(inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup_z%'"))
        print("       " + ", ".join(
            f"{k[8:]} {v}" for k, v in sorted(status.items()) if v != "0"))

        # Killed, it comes back with what was committed, and with nothing of
        # a transaction that was open.
        inst.sql("UPDATE d.m SET k = k + 1; DELETE FROM d.m WHERE id < 100")
        want = inst.sql(QUERIES[0].format(t="d.m"))
        open_one = Session(inst.sock, "d")
        open_one.sql("BEGIN")
        open_one.sql("UPDATE m SET k = 0")
        open_one.sql("DELETE FROM moved WHERE id > 100")
        inst.kill()
        inst.start()
        check("killed and started, it holds what was committed",
              inst.sql(QUERIES[0].format(t="d.m")) == want)
        same(inst, check, QUERIES, ["d.i", "d.moved"],
             "after an open transaction was cut off")
        checked = inst.sql("CHECK TABLE d.m, d.moved, d.wm, d.bm")
        check("CHECK TABLE finds every table whole",
              [r[-1] for r in checked] == ["OK"] * 4, checked)

        inst.sql("DROP DATABASE d")
        inst.sql("CREATE DATABASE d")
        inst.sql("CREATE TABLE d.m " + SBTEST.format(key=key, engine="MYSUP"))
        check("a table made where one was dropped is empty",
              inst.sql("SELECT COUNT(*) FROM d.m") == [["0"]])
        check("the server is still up", inst.sql("SELECT 1") == [["1"]])
    finally:
        inst.stop()
        inst.cgroup.destroy()
    with open(inst.errlog, errors="replace") as f:
        log = f.read()
    bad = [line for line in log.splitlines()
           if ("[ERROR]" in line or "got signal" in line)
           # What the server writes down for error 1020, and for an index
           # merge that has failed, of any engine.
           and "Got error 123 when reading table" not in line
           and "Got error 128 when reading table" not in line]
    check("nothing in the server's error log", not bad, bad[:3] or "")
    sys.exit(1 if check.failed else 0)


if __name__ == "__main__":
    main()
