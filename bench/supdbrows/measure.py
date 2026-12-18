#!/usr/bin/env python3
"""supdb alone on sysbench's rows: load a store, run the grid, draw the table.

    python3 measure.py load   --dir D --rows N
    python3 measure.py run    --dir D --rows N --name mem
    python3 measure.py run    --dir D --rows N --name limit --bound BYTES --warm 60 --seconds 20
    python3 measure.py report ../runs/supdb/mem/*.json

`run` starts `supdbrows run` once per cell, in a memory cgroup of its own,
with the page cache dropped first where there is a bound: a page already
in the cache is charged to whoever read it first, so a second process
would otherwise read it for nothing. One file of rows per run goes under
bench/runs/supdb/NAME/. As root, on a host doing nothing else, after
`cargo build --release` here.
"""

import argparse
import datetime
import json
import os
import re
import statistics
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from mysupbench import probes  # noqa: E402
from mysupbench.report import percentile, table  # noqa: E402
from mysupbench.run import host_meta  # noqa: E402
from mysupbench.server import MemCgroup, drop_page_cache  # noqa: E402

BIN = os.path.join(HERE, "target", "release", "supdbrows")
OPS = ["point", "sum100", "range100", "readonly", "kpoints", "kcount",
       "kranges"]
WHAT = {
    "point": "one row by id (oltp_point_select)",
    "sum100": "SUM(k) over 100 rows by id",
    "range100": "c of 100 rows by id",
    "readonly": "ten rows by id and four ranges of 100 (oltp_read_only)",
    "kpoints": "ten values of k, each one's rows (select_random_points)",
    "kcount": "ten values of k, each one's rows counted",
    "kranges": "ten ranges of six values of k, counted "
               "(select_random_ranges)",
}
MIB = 1 << 20


def supdb_rev():
    with open(os.path.join(HERE, "Cargo.toml")) as f:
        return re.search(r'rev = "([0-9a-f]+)"', f.read()).group(1)


def sha():
    r = subprocess.run(["git", "-C", HERE, "rev-parse", "--short", "HEAD"],
                       capture_output=True, text=True)
    d = subprocess.run(["git", "-C", HERE, "status", "--porcelain", "--",
                        HERE], capture_output=True, text=True)
    return r.stdout.strip() + ("-dirty" if d.stdout.strip() else "")


def sizes(directory):
    """Bytes allocated under the store, by the kind of file."""
    kinds = {"par": "records (.sup)", "ord": "ordered index (.oidx)",
             "wal": "log", "manifest": "manifest"}
    out = {}
    for base, _dirs, files in os.walk(directory):
        for name in files:
            if name == "load.json":
                continue
            kind = next((v for k, v in kinds.items() if name.startswith(k)),
                        os.path.splitext(name)[1] or name)
            b = os.lstat(os.path.join(base, name)).st_blocks * 512
            out[kind] = out.get(kind, 0) + b
    return out


def cmd_load(args):
    os.makedirs(args.dir)
    spec = [args.dir, str(args.rows), args.layout, args.zpages]
    out = subprocess.run([BIN, "load"] + spec, check=True,
                         capture_output=True, text=True).stdout
    load = json.loads(out)
    load.update(json.loads(subprocess.run(
        [BIN, "verify"] + spec, check=True, capture_output=True,
        text=True).stdout))
    load.update(layout=args.layout, zpages=args.zpages, supdb=supdb_rev(),
                bytes=sizes(args.dir))
    with open(os.path.join(args.dir, "load.json"), "w") as f:
        json.dump(load, f, indent=1)
    print(json.dumps(load, indent=1))


def cmd_run(args):
    with open(os.path.join(args.dir, "load.json")) as f:
        load = json.load(f)
    assert load["rows"] == args.rows, "the store holds another table"
    dev = probes.block_device_of(args.dir)
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime(
        "%Y%m%dT%H%M%SZ")
    outdir = os.path.join(args.out, args.name)
    os.makedirs(outdir, exist_ok=True)
    path = os.path.join(outdir, f"{stamp}-{sha()}.json")
    doc = {
        "name": args.name, "started": stamp, "sha": sha(),
        "supdb": supdb_rev(), "rows": args.rows, "layout": load["layout"],
        "zpages": args.zpages or load["zpages"], "bound": args.bound,
        "warm": args.warm,
        "seconds": args.seconds, "passes": args.passes,
        "host": host_meta(args.dir), "load": load,
        "scan_readahead_bytes": args.scan_readahead_bytes,
        "read_advice": args.read_advice,
        "bytes_now": None, "cells": [],
    }
    for pass_no in range(args.passes):
        for threads in args.threads:
            for snapshot in args.snapshot:
                for op in args.ops:
                    row = cell(args, load, dev, op, threads, snapshot,
                               100 * (pass_no + 1) + threads)
                    row["pass"] = pass_no
                    doc["cells"].append(row)
                    doc["bytes_now"] = sizes(args.dir)
                    with open(path + ".partial", "w") as f:
                        json.dump(doc, f, indent=1)
                    say(row)
    os.replace(path + ".partial", path)
    print("done:", path)


def cell(args, load, dev, op, threads, snapshot, seed):
    if args.bound:
        drop_page_cache()
    cg = MemCgroup("supdbrows")
    cg.create(args.bound)
    cmd = [BIN, "run", args.dir, str(args.rows), load["layout"],
           args.zpages or load["zpages"], op, str(threads), str(args.warm),
           str(args.seconds), str(seed), str(snapshot),
           os.path.join(dev, "stat")]
    env = dict(os.environ)
    if args.scan_readahead_bytes is not None:
        env["SUPDBROWS_SCAN_READAHEAD_BYTES"] = str(args.scan_readahead_bytes)
    if args.read_advice:
        env["SUPDBROWS_READ_ADVICE"] = args.read_advice
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         text=True, preexec_fn=cg.enter, env=env)
    out, err = p.communicate()
    row = {"op": op, "threads": threads, "snapshot": snapshot,
           "cgroup": cg.read(),
           "warm_by_second": [int(x) for x in re.findall(
               r"^warm \d+: (\d+) queries/s", err, re.M)]}
    cg.destroy()
    if p.returncode != 0:
        row["failed"] = p.returncode
        row["stderr"] = err[-2000:]
    else:
        row.update(json.loads(out))
    return row


def say(row):
    if "failed" in row:
        print(f"{row['op']} x{row['threads']}: FAILED {row['failed']}, "
              f"oom kills {row['cgroup']['oom_kill']}", flush=True)
        return
    q = row["queries"]
    print(f"{row['op']} x{row['threads']} snapshot {row['snapshot']}: "
          f"{q / row['wall_ns'] * 1e9:.0f} queries/s, "
          f"{row['cpu_ns'] / q:.0f} ns cpu/query, "
          f"{row['read_ios'] / q:.2f} reads/query, "
          f"peak {row['cgroup']['peak'] / MIB:.0f} MiB", flush=True)


class Cell:
    """A cell's rows as one number each, by the harness's rule for a read:
    the best tenth of measured seconds, the median beside it, and counts
    as totals over the cell."""

    def __init__(self, rows):
        self.failed = [r for r in rows if "failed" in r]
        rows = [r for r in rows if "failed" not in r]
        self.n = len(rows)
        if not rows:
            return
        t = rows[0]["threads"]
        qps, cpu = [], []
        for r in rows:
            for q, c, w in zip(r["queries_by_second"], r["cpu_ns_by_second"],
                               r["wall_ns_by_second"]):
                if q:
                    qps.append(q / w * 1e9)
                    cpu.append(c / q)
        q = sum(r["queries"] for r in rows)
        self.qps, self.qps_mid = percentile(qps, 90), statistics.median(qps)
        self.cpu, self.cpu_mid = percentile(cpu, 10), statistics.median(cpu)
        self.thread_ns = sum(r["wall_ns"] for r in rows) * t / q
        self.cpu_total = sum(r["cpu_ns"] for r in rows) / q
        self.sys_share = (sum(r["system_ns"] for r in rows)
                          / max(1, sum(r["cpu_ns"] for r in rows)))
        self.reads = sum(r["read_ios"] for r in rows) / q
        self.read_kb = sum(r["read_sectors"] for r in rows) / q / 2
        self.read_us = sum(r["read_ms"] for r in rows) / q * 1e3
        self.peak = max(r["cgroup"]["peak"] for r in rows)
        self.handed = sum(r["rows_handed"] for r in rows) / q


def us(ns):
    return f"{ns / 1e3:.2f} µs" if ns < 99_950 else f"{ns / 1e3:,.0f} µs"


def cmd_report(args):
    for path in args.files:
        with open(path) as f:
            doc = json.load(f)
        bound = (f"{doc['bound'] / MIB:.0f} MiB" if doc["bound"]
                 else "none")
        print(f"## {doc['name']}: {doc['rows']:,} rows, memory bound "
              f"{bound}\n")
        ahead = doc.get("scan_readahead_bytes")
        print(f"supdb at `{doc['supdb'][:7]}`, layout {doc['layout']}, "
              f"zpages {doc['zpages']}, "
              + (f"scan_readahead_bytes {ahead}, " if ahead is not None else "")
              + (f"read_advice {doc['read_advice']}, "
                 if doc.get("read_advice") else "")
              + f"{doc['passes']} passes of "
              f"{doc['seconds']} s after {doc['warm']} s of warm-up. "
              f"From `{os.path.basename(path)}`.\n")
        groups = {}
        for r in doc["cells"]:
            groups.setdefault((r["op"], r["threads"], r["snapshot"]),
                              []).append(r)
        rows = []
        for (op, t, snap), rs in sorted(
                groups.items(),
                key=lambda kv: (kv[0][2], kv[0][1], OPS.index(kv[0][0]))):
            c = Cell(rs)
            if not c.n:
                rows.append([op, t, "yes" if snap else "no", "killed"]
                            + [""] * 8)
                continue
            rows.append([
                op, t, "yes" if snap else "no",
                f"{us(c.cpu)} ({us(c.cpu_mid)})",
                f"{c.sys_share:.0%}", us(c.thread_ns),
                us(max(0.0, c.thread_ns - c.cpu_total)),
                f"{c.reads:.2f}", f"{c.read_kb:.1f}", us(c.read_us * 1e3),
                f"{c.qps:.0f} ({c.qps_mid:.0f})",
                # Unbounded, the cache was warm before the cell began and
                # is charged to nobody it can be read from.
                f"{c.peak / MIB:.0f}" if doc["bound"] else ""])
        print(table(["Query", "Threads", "Snapshot", "CPU per query",
                     "of it in the kernel", "Thread time per query",
                     "Off the CPU", "Disk reads", "KiB read",
                     "Device time in reads", "Queries per second",
                     "Peak MiB"], rows))
        print()
        b = doc["bytes_now"] or doc["load"]["bytes"]
        total = sum(b.values())
        print("Bytes on disk: " + ", ".join(
            f"{k} {v / MIB:.0f} MiB" for k, v in sorted(b.items()) if v >= MIB)
            + f"; {total / MIB:.0f} MiB in all, "
            f"{total / doc['rows']:.0f} bytes a row, "
            f"{total / doc['rows'] / 188:.2f} per byte stored. "
            f"Loaded in {doc['load']['rows_s']:.1f} s for the rows, "
            f"{doc['load']['index_s']:.1f} s for the index and "
            f"{doc['load']['settle_s']:.1f} s to settle.\n")


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    ld = sub.add_parser("load")
    rn = sub.add_parser("run")
    for s in (ld, rn):
        s.add_argument("--dir", required=True)
        s.add_argument("--rows", type=int, required=True)
    ld.add_argument("--layout", default="one", choices=["one", "two"])
    ld.add_argument("--zpages", default="auto",
                    choices=["auto", "off", "always"])
    rn.add_argument("--name", required=True)
    rn.add_argument("--zpages", choices=["auto", "off", "always"],
                    help="open the store under another setting than it "
                         "was loaded under")
    rn.add_argument("--bound", type=int)
    rn.add_argument("--read-advice", choices=["normal", "random"],
                    help="supdb's Options::read_advice, where its default, "
                         "adaptive, is not what is measured")
    rn.add_argument("--scan-readahead-bytes", type=int,
                    help="supdb's Options::scan_readahead_bytes, where the "
                         "default of 256 KiB is not what is measured")
    rn.add_argument("--ops", default=",".join(OPS),
                    type=lambda s: s.split(","))
    rn.add_argument("--threads", default="1,4",
                    type=lambda s: [int(x) for x in s.split(",")])
    rn.add_argument("--snapshot", default="1",
                    type=lambda s: [int(x) for x in s.split(",")])
    rn.add_argument("--passes", type=int, default=2)
    rn.add_argument("--warm", type=int, default=3)
    rn.add_argument("--seconds", type=int, default=10)
    rn.add_argument("--out", default=os.path.join(HERE, "..", "runs",
                                                  "supdb"))
    rp = sub.add_parser("report")
    rp.add_argument("files", nargs="+")
    args = p.parse_args()
    {"load": cmd_load, "run": cmd_run, "report": cmd_report}[args.cmd](args)


if __name__ == "__main__":
    main()
