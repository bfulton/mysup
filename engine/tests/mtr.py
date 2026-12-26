#!/usr/bin/env python3
"""MariaDB's suite of tests for any storage engine, on MySup and held against
InnoDB's answers.

    python3 engine/tests/mtr.py SERVER [PLUGIN]

SERVER  a server's directory with mariadb-test in it, of a build that can
        take the plugin; best one with assertions
PLUGIN  the directory of ha_mysup.so, engine/build by default

The suite's own results are old, so its tests first run on InnoDB, which
records them, and then on MySup, which has to answer the same but for the
tests that mtr_differs.txt names. mtr_overlay gives each table without a
primary key a hidden one, in both engines. Works in a copy of the suite under
/var/tmp/mysup-bench and leaves the server's directory as it is.
"""

import concurrent.futures
import glob
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = "/var/tmp/mysup-bench/mtr"
OPTIONS = ("--plugin-load-add=ha_mysup.so --plugin-maturity=experimental "
           "--innodb --innodb-lock-wait-timeout=1 "
           "--loose-mysup-lock-wait-timeout=1\n")
PARTS = 3


def links(src, dst, but=()):
    """A directory with a link to everything in another, but for a few."""
    os.makedirs(dst)
    for name in os.listdir(src):
        if name not in but:
            os.symlink(os.path.join(src, name), os.path.join(dst, name))


def prepare(server, plugin):
    if os.path.exists(WORK):
        shutil.rmtree(WORK)
    root = os.path.join(WORK, "root")
    links(server, root, ("mariadb-test", "lib"))
    links(f"{server}/lib", f"{root}/lib", ("plugin",))
    links(f"{server}/lib/plugin", f"{root}/lib/plugin", ("ha_mysup.so",))
    shutil.copy(f"{plugin}/ha_mysup.so", f"{root}/lib/plugin/")
    tests = f"{root}/mariadb-test"
    links(f"{server}/mariadb-test", tests,
          ("suite", "plugin", "lib", "mariadb-test-run.pl"))
    # Perl looks for its modules, and mtr for the server, from here.
    shutil.copytree(f"{server}/mariadb-test/lib", f"{tests}/lib")
    shutil.copy(f"{server}/mariadb-test/mariadb-test-run.pl", tests)
    links(f"{server}/mariadb-test/suite", f"{tests}/suite",
          ("storage_engine",))
    shutil.copytree(f"{server}/mariadb-test/suite/storage_engine",
                    f"{tests}/suite/storage_engine")
    overlay = f"{tests}/plugin/mysup/storage_engine"
    shutil.copytree(f"{HERE}/mtr_overlay", overlay)
    os.makedirs(f"{overlay}/trx")
    for d in (overlay, f"{overlay}/trx"):
        with open(f"{d}/suite.opt", "w") as f:
            f.write(OPTIONS)
    return tests


def run(tests, engine, part, suite, names):
    """One run of mtr: what it printed."""
    record = ["--record"] if engine == "InnoDB" else []
    env = dict(os.environ, ENGINE=engine, MTR_BUILD_THREAD=str(60 + part))
    var = f"{WORK}/var-{engine}-{part}"
    r = subprocess.run(
        ["perl", "mariadb-test-run.pl", f"--suite={suite}", "--force",
         "--max-test-fail=0", "--retry=0", "--testcase-timeout=3",
         f"--vardir={var}", *record, *names],
        cwd=tests, env=env, capture_output=True, text=True, errors="replace")
    with open(f"{WORK}/{engine}-{part}.txt", "w") as f:
        f.write(r.stdout + r.stderr)
    for log in glob.glob(f"{var}/**/mysqld*.err", recursive=True):
        with open(log, errors="replace") as f:
            for line in f:
                if "got signal" in line or "Assertion" in line:
                    print(f"FAILED {engine}: {line.strip()}")
    return r.stdout


def main():
    server = os.path.abspath(sys.argv[1])
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2
                             else os.path.join(HERE, "..", "build"))
    tests = prepare(server, plugin)
    differs = {}
    with open(f"{HERE}/mtr_differs.txt") as f:
        for line in f:
            if line.strip() and not line.startswith("#"):
                name, why = line.strip().split(None, 1)
                differs[name] = why
    names = {d: sorted(os.path.basename(p)[:-5] for p in
                       glob.glob(f"{tests}/suite/storage_engine/{d}*.test"))
             for d in ("", "trx/")}
    parts = [("storage_engine-mysup", names[""][i::PARTS - 1])
             for i in range(PARTS - 1)]
    parts.append(("storage_engine/trx-mysup", names["trx/"]))
    seen = {}
    for engine in ("InnoDB", "MYSUP"):
        with concurrent.futures.ThreadPoolExecutor(PARTS) as pool:
            jobs = [pool.submit(run, tests, engine, i, *p)
                    for i, p in enumerate(parts)]
            seen[engine] = {}
            for job in jobs:
                for suite, name, how in re.findall(
                        r"^storage_engine(/trx)?-mysup\.(\w+) +(?:'\S+' +)?"
                        r"(?:w\d+ )?\[ (\w+)", job.result(), re.M):
                    seen[engine]["trx." * bool(suite) + name] = how
    failed = 0
    for name, how in sorted(seen["MYSUP"].items()):
        if how == "fail" and name not in differs:
            print(f"FAILED {name}: not InnoDB's answers")
        elif how == "pass" and name in differs:
            print(f"FAILED {name}: InnoDB's answers, though it is said to "
                  f"differ: {differs[name]}")
        else:
            continue
        failed += 1
    count = {how: sum(h == how for h in seen["MYSUP"].values())
             for how in ("pass", "fail")}
    if (set(seen["MYSUP"]) != set(seen["InnoDB"])
            or "fail" in seen["InnoDB"].values() or not count["pass"]):
        print("FAILED the two runs are not of the same tests, or InnoDB "
              f"failed some: see {WORK}")
        failed += 1
    print(f"{count['pass']} tests answer as InnoDB does, {count['fail']} "
          f"differ, {len(differs)} are to")
    if not failed:
        shutil.rmtree(WORK)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
