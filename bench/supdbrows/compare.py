#!/usr/bin/env python3
"""supdb's calls set against InnoDB's own code, query by query.

    python3 compare.py

Reads supdb's rows under ../runs/supdb/{mem,limit}/, InnoDB's rows of the
same day under ../runs/supdb/innodb/, and MyRocks' rows of M0 under
../runs/ for what its glue cost, and prints the tables of
docs/supdb-rows.md.

What a table sets side by side was not measured the same way. InnoDB's
part of an event is its share of the server's CPU by the profile, plus its
wait on disk reads, inside a server answering a client. supdb's is the
time a thread spends in a loop of the same calls with nothing else in the
process. The second is a floor.
"""

import glob
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
sys.path.insert(0, HERE)
from mysupbench import report  # noqa: E402
import measure  # noqa: E402

RUNS = os.path.join(HERE, "..", "runs")
SERVER = "mariadb-12.3.4"
# A sysbench test, and the calls that answer it.
TESTS = [
    ("oltp_point_select", ["point"]),
    ("sum100", ["sum100"]),
    ("range100", ["range100"]),
    ("oltp_read_only", ["readonly"]),
    ("select_random_points", ["kpoints", "kcount"]),
    ("select_random_ranges", ["kranges"]),
]


def supdb_cells(name):
    path = sorted(glob.glob(os.path.join(RUNS, "supdb", name, "*.json")))[-1]
    with open(path) as f:
        doc = json.load(f)
    groups = {}
    for r in doc["cells"]:
        if r["snapshot"] == 1:
            groups.setdefault((r["op"], r["threads"]), []).append(r)
    return {k: measure.Cell(v) for k, v in groups.items()}


def server_side(runs, cond, arm, owner):
    """{(test, threads): (event µs, owner's CPU µs, wait on disk µs,
    disk reads)} per event."""
    docs = [d for d in report.load(runs, [cond]) if d["_tag"] == SERVER]
    cells = report.cells_of(docs)
    out = {}
    for threads in (1, 4):
        profiles = report.profiles_of(docs, threads)
        for test, _ in TESTS:
            c = cells.get((cond, arm, test, threads))
            p = profiles.get((cond, arm, test))
            if not c or not c.n or not p:
                continue
            k = c.q_per_tx
            share = p["owners"].get(owner, 0) / p["samples"]
            out[(test, threads)] = (
                c.wall_us * k, share * c.cpu_us_total * k,
                c.disk_wait_us * k, c.reads * k)
    return out


def us(x):
    return f"{x:.1f} µs" if x < 99.95 else f"{x:,.0f} µs"


def gain(event, old, new):
    return f"{event / (event - old + new) - 1:+.0%}"


def main():
    innodb = os.path.join(RUNS, "supdb", "innodb")
    print("## In memory\n")
    sup = supdb_cells("mem")
    inno = server_side(innodb, "mem", "innodb", "innodb")
    glue = server_side(RUNS, "mem", "myrocks", "myrocks")
    rows = []
    for test, ops in TESTS:
        for t in (1, 4):
            if (test, t) not in inno:
                continue
            event, own, _wait, _reads = inno[(test, t)]
            mine = sum(sup[(op, t)].thread_ns for op in ops) / 1e3
            g = glue[(test, t)][1]
            rows.append([f"`{test}`" if t == 1 else "", t, us(event), us(own),
                         us(mine), f"{own / mine:.1f}×",
                         gain(event, own, mine), us(g),
                         gain(event, own, mine + g)])
    print(report.table(
        ["Test", "Threads", "An event with InnoDB", "InnoDB's own code",
         "supdb's calls", "InnoDB ÷ supdb", "Gain if the glue cost nothing",
         "MyRocks' glue", "Gain with glue at that price"], rows))
    print("\n## Under the memory limit\n")
    sup = supdb_cells("limit")
    inno = server_side(innodb, "limit", "innodb", "innodb")
    rows = []
    for test, ops in TESTS:
        for t in (1, 4):
            if (test, t) not in inno or (ops[0], t) not in sup:
                continue
            event, own, wait, reads = inno[(test, t)]
            mine = sum(sup[(op, t)].thread_ns for op in ops) / 1e3
            mine_reads = sum(sup[(op, t)].reads for op in ops)
            rows.append([f"`{test}`" if t == 1 else "", t, us(event),
                         us(own + wait), f"{reads:.2f}", us(mine),
                         f"{mine_reads:.2f}", f"{(own + wait) / mine:.2f}×",
                         gain(event, own + wait, mine)])
    print(report.table(
        ["Test", "Threads", "An event with InnoDB",
         "InnoDB's CPU and its wait on disk", "its disk reads",
         "supdb's calls", "their disk reads", "InnoDB ÷ supdb",
         "Gain if the glue cost nothing"], rows))


if __name__ == "__main__":
    main()
