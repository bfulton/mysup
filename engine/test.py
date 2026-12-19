#!/usr/bin/env python3
"""Load the built plugin into a server and check what the skeleton does.

    python3 engine/test.py SERVER [BUILD]

SERVER  a directory holding a MariaDB server's packages unpacked, the one
        the plugin was built for (bench/README.md, "Another server")
BUILD   where ha_mysup.so is, engine/build by default

Starts a server of its own on a fresh data directory under
/var/tmp/mysup-bench, as the bench harness does, and stops it. As root.
"""

import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "bench"))
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-test"


class Check:
    def __init__(self):
        self.failed = 0

    def __call__(self, what, ok, got=""):
        print(("ok    " if ok else "FAILED ") + what
              + (f": {got}" if got != "" else ""), flush=True)
        self.failed += not ok


def refused(inst, query):
    """The client's error for a statement the engine should refuse."""
    cmd = inst._client() + ["-e", query]
    r = subprocess.run(cmd, capture_output=True, text=True,
                       env=inst.flavor.env())
    errors = [line for line in r.stderr.splitlines() if "ERROR" in line]
    return r.returncode != 0, errors[-1] if errors else r.stderr.strip()


def main():
    server = sys.argv[1]
    build = os.path.abspath(sys.argv[2] if len(sys.argv) > 2
                            else os.path.join(HERE, "build"))
    check = Check()
    if os.path.exists(WORK):
        shutil.rmtree(WORK)
    os.makedirs(WORK)
    inst = Instance(Flavor(server), WORK, "engine-test")
    inst.write_cnf([
        ("skip-networking", None),
        # The plugin's directory in place of the server's: the last
        # setting of a name wins.
        ("plugin_dir", build),
        # It says what it is, and a stable server loads nothing below
        # gamma unless told to.
        ("plugin_maturity", "experimental"),
        ("plugin-load-add", "ha_mysup.so"),
    ])
    inst.init()
    inst.start()
    try:
        print(inst.flavor.version())
        row = inst.sql(
            "SELECT PLUGIN_STATUS, PLUGIN_TYPE, PLUGIN_LIBRARY, "
            "PLUGIN_MATURITY, PLUGIN_AUTHOR FROM information_schema.PLUGINS "
            "WHERE PLUGIN_NAME='MYSUP'")
        check("the server loaded the plugin", bool(row)
              and row[0][:3] == ["ACTIVE", "STORAGE ENGINE", "ha_mysup.so"],
              row)
        engines = {r[0]: r[1] for r in inst.sql("SHOW ENGINES")}
        check("MYSUP is among the engines", engines.get("MYSUP") == "YES",
              engines.get("MYSUP"))
        status = dict(inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup%'"))
        check("the Rust core answers through the plugin",
              len(status.get("Mysup_supdb_commit", "")) == 40
              and status.get("Mysup_core_abi") == "1", status)

        inst.sql("CREATE DATABASE d")
        inst.sql("CREATE TABLE d.t (id INT NOT NULL, k INT NOT NULL, "
                 "c CHAR(120) NOT NULL, pad CHAR(60) NOT NULL) ENGINE=MYSUP")
        store = os.path.join(inst.datadir, "d", "t.supdb")
        check("CREATE TABLE made a supdb store",
              os.path.exists(os.path.join(store, "manifest")),
              sorted(os.listdir(store)) if os.path.isdir(store) else "none")
        check("the table says which engine it is in",
              "ENGINE=MYSUP" in inst.sql_text("SHOW CREATE TABLE d.t"))
        check("a scan of it ends at once",
              inst.sql("SELECT COUNT(*) FROM d.t") == [["0"]]
              and inst.sql("SELECT * FROM d.t") == [])
        check("one statement opens it twice",
              inst.sql("SELECT COUNT(*) FROM d.t a JOIN d.t b") == [["0"]])
        no, why = refused(inst, "INSERT INTO d.t VALUES (1, 2, 'c', 'pad')")
        check("a write is refused, not lost", no, why)
        no, why = refused(inst, "RENAME TABLE d.t TO d.u")
        check("a rename is refused, not half done",
              no and os.path.isdir(store), why)
        no, why = refused(inst, "CREATE TABLE d.b (b BLOB) ENGINE=MYSUP")
        check("a column it cannot hold is refused", no, why)
        no, why = refused(
            inst, "CREATE TABLE d.k (id INT PRIMARY KEY) ENGINE=MYSUP")
        check("a key is refused", no, why)

        inst.stop()
        inst.start()
        check("the table is there after a restart",
              inst.sql("SELECT COUNT(*) FROM d.t") == [["0"]])
        inst.sql("DROP TABLE d.t")
        check("DROP TABLE removed the store", not os.path.exists(store))
        check("the server is still up",
              inst.sql("SELECT 1") == [["1"]])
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
