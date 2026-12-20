#!/usr/bin/env python3
"""Load the built plugin into a server and check it against InnoDB.

    python3 engine/test.py SERVER [BUILD]

SERVER  a directory holding a MariaDB server's packages unpacked, the one
        the plugin was built for (bench/README.md, "Another server")
BUILD   where ha_mysup.so is, engine/build by default

The same rows go into a table in each engine, and every query below has
to answer the same from both. Starts a server of its own on a fresh data
directory under /var/tmp/mysup-bench, as the bench harness does, and stops
it. As root.
"""

import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "bench"))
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
    # A descending order: sorted by the server, since nothing reads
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
    for q in queries:
        want = inst.sql(q.format(t=tables[0]))
        for t in tables[1:]:
            got = inst.sql(q.format(t=t))
            if got != want:
                wrong += 1
                check(f"{t}: {q}", False,
                      f"{len(got)} rows {got[:2]} for {len(want)} {want[:2]}")
    check(f"{label}: {len(queries)} queries answer as InnoDB's do", not wrong)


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
              and status.get("Mysup_core_abi") == "4",
              {k: v for k, v in status.items() if not k.startswith("Mysup_z")})
        check("supdb's counters are shown",
              status.get("Mysup_z_reads", "").isdigit()
              and status.get("Mysup_z_form_files", "").isdigit(),
              sum(k.startswith("Mysup_z_") for k in status))
        variables = dict(inst.sql("SHOW GLOBAL VARIABLES LIKE 'mysup%'"))
        check("supdb's options are at its defaults",
              variables == {"mysup_read_advice": "adaptive",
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
        store = os.path.join(inst.datadir, "d", "m.supdb")
        check("CREATE TABLE made a supdb store",
              os.path.exists(os.path.join(store, "manifest")))
        inst.sql(FILL.format(t="d.i"), db="d")
        inst.sql("INSERT INTO d.m SELECT * FROM d.i")
        inst.sql(FILL.format(t="d.late"), db="d")
        inst.sql("CREATE INDEX k_1 ON d.late (k)")
        check("an index added after the load is there",
              "KEY `k_1`" in inst.sql_text("SHOW CREATE TABLE d.late"))
        tables = ["d.i", "d.m", "d.late"]
        same(inst, check, QUERIES, tables, "before ANALYZE")
        for t in tables:
            inst.sql(f"ANALYZE TABLE {t}")
        same(inst, check, QUERIES, tables, "after ANALYZE")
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

        # What it does not do is refused, and leaves the table as it was.
        for what, q in [
            ("a second row of one key",
             "INSERT INTO d.m VALUES (17, 1, 'c', 'pad')"),
            ("an update", "UPDATE d.m SET k = 1 WHERE id = 17"),
            ("a delete", "DELETE FROM d.m WHERE id = 17"),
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
            ("the greatest key, which needs a way backward",
             "SELECT MAX(id) FROM d.m"),
        ]:
            no, why = refused(inst, q)
            check(f"refused: {what}", no, why)
        same(inst, check, QUERIES[:1], tables, "after what was refused")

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
              variables == {"mysup_read_advice": "prefetch",
                            "mysup_scan_prefetch": "off",
                            "mysup_zpages": "always"}, variables)
        inst.sql("ANALYZE TABLE d.m, d.moved, d.wm")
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
              variables == {"mysup_read_advice": "adaptive",
                            "mysup_scan_prefetch": "on",
                            "mysup_zpages": "always"}, variables)
        inst.sql("ANALYZE TABLE d.m, d.moved, d.wm")
        same(inst, check, QUERIES, tables, "with that set")
        same(inst, check, WIDE_QUERIES, ["d.wi", "d.wm"],
             "other keys, with that set")
        status = dict(inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup_z%'"))
        print("       " + ", ".join(
            f"{k[8:]} {v}" for k, v in sorted(status.items()) if v != "0"))

        inst.sql("DROP TABLE d.m")
        check("DROP TABLE removed the store", not os.path.exists(store))
        check("the server is still up", inst.sql("SELECT 1") == [["1"]])
    finally:
        inst.stop()
        inst.cgroup.destroy()
    with open(inst.errlog, errors="replace") as f:
        log = f.read()
    bad = [line for line in log.splitlines()
           if "[ERROR]" in line or "got signal" in line]
    check("nothing in the server's error log", not bad, bad[:3] or "")
    sys.exit(1 if check.failed else 0)


if __name__ == "__main__":
    main()
