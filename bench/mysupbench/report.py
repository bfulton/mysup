"""Tables from the rows under bench/runs/.

A cell is (condition, arm, workload, threads). Where more than one run
file holds a cell, the newest file wins whole: rows from different runs
are never pooled, because they were not taken under the same hour's host.

How a cell's samples become one number:

    Reads. Throughput and CPU per query are taken over every measured
    second of the cell, all runs and passes together, and the number is
    the edge of the best tenth: the 90th percentile of throughput, the
    10th of CPU per query. The median stands beside it. A read-only
    workload on a warm cache does the same work every second, so what
    varies is the host, and the host only ever takes time away. Measured
    on the first rows: between passes ten minutes apart the median moved
    by up to 12% and the best tenth by half that or less.

    Writes. Throughput is the cell's transactions over its seconds, the
    plain mean. An engine that stalls to flush or compact has spent that
    time, and trimming its slow seconds would hide it.

    By turns. Where a run kept its arms' servers up together and measured
    them by turns (`run --turns`), a cell has a second reading that needs
    no best tenth: the ratio of two arms within a round, seconds apart,
    and its geometric mean over the rounds with a 95% interval. That is
    the number to quote for a difference of a few percent.

    Counts (disk reads, their duration) are totals over the cell divided
    by its queries: they are sums, and a sum has no outliers to resist.
"""

import collections
import glob
import json
import math
import os
import re
import statistics

from . import plan, profile


def load(runs, conditions):
    docs = []
    for cond in conditions:
        for path in sorted(glob.glob(os.path.join(runs, cond, "*.json"))):
            with open(path) as f:
                doc = json.load(f)
            doc["_file"] = os.path.relpath(path, runs)
            doc["_tag"] = doc.get("server_tag") or _tag(doc["server"])
            docs.append(doc)
    docs.sort(key=lambda d: d["started"])
    return docs


def terms(docs, cond):
    """What the runs drawn for a condition were held to, by their own files:
    its definition, its memory limit and its isolation level in words. Runs
    on different terms do not go into one table."""
    every = {(d["condition_def"].get("limit"),
              # None was set before 2026-12-31: the server's default.
              d["condition_def"].get("isolation", "REPEATABLE-READ")): d
             for d in docs if d["condition"] == cond}
    if len(every) != 1:
        raise SystemExit(f"{cond}: runs on different terms: "
                         + ", ".join(map(str, every)))
    ((limit, isolation), doc), = every.items()
    return (doc["condition_def"],
            f"{limit / 2**30:.0f} GiB" if limit else "none", isolation)


def _tag(version_text):
    """The server tag of a row file written before rows carried one."""
    m = re.search(r"Ver (\d+\.\d+\.\d+)", version_text)
    family = ("percona" if "Percona" in version_text
              else "mariadb" if "MariaDB" in version_text else "mysql")
    return f"{family}-{m.group(1)}"


def quartiles(xs):
    xs = sorted(xs)
    n = len(xs)
    if n == 0:
        return None
    return (xs[n // 4], statistics.median(xs), xs[(3 * n) // 4])


def percentile(xs, p):
    """Nearest-rank percentile: the smallest value with at least p percent
    of the samples at or below it."""
    xs = sorted(xs)
    k = max(0, -(-len(xs) * p // 100) - 1)
    return xs[int(k)]


class Cell:
    def __init__(self, doc, rows):
        self.doc = doc
        self.failed = [r for r in rows if "failed" in r]
        self.rows = [r for r in rows if "failed" not in r]
        rs = self.rows
        self.n = len(rs)
        if not rs:
            return
        self.threads = rs[0]["threads"]
        q = sum(r["queries"] for r in rs)
        tx = sum(r["transactions"] for r in rs)
        secs = sum(r["seconds"] for r in rs)
        self.queries, self.transactions, self.seconds = q, tx, secs
        self.q_per_tx = q / tx
        tps, cpu = [], []
        for r in rs:
            tps += r["tps_by_second"]
            for c, qps, dt in zip(r.get("server_cpu_by_second", []),
                                  r["qps_by_second"], r.get("tick_s", [])):
                if qps > 0:
                    cpu.append(c / (qps * dt) * 1e6)
        self.tps = quartiles(tps)
        self.cpu_us = quartiles(cpu)
        self.tps_total = tx / secs
        self.cpu_us_total = sum(r["server"]["cpu_s"] for r in rs) / q * 1e6
        # The server's CPU by thread name, over the threads that lived
        # through a run: the engine's own.
        self.thread_cpu_s = collections.Counter()
        for r in rs:
            self.thread_cpu_s.update(r["server"].get("threads", {}))
        self.writes = plan.WORKLOADS[rs[0]["workload"]]["writes"]
        if self.writes or not cpu:
            self.rate, self.cpu = self.tps_total, self.cpu_us_total
        else:
            self.rate, self.cpu = percentile(tps, 90), percentile(cpu, 10)
        self.rate_by_pass = {}
        ut = sum(r["server"]["utime_s"] for r in rs)
        stt = sum(r["server"]["stime_s"] for r in rs)
        self.sys_share = stt / (ut + stt) if ut + stt else 0.0
        self.client_us = sum(r["client"]["utime_s"] + r["client"]["stime_s"]
                             for r in rs) / q * 1e6
        self.wall_us = secs * self.threads / q * 1e6
        self.reads = sum(r["block"]["read_ios"] for r in rs) / q
        self.read_kb = sum(r["block"]["read_sectors"] for r in rs) / q / 2
        self.read_wait_us = sum(r["block"]["read_ms"] for r in rs) / q * 1e3
        # Time per query that neither the server nor the client was on a
        # CPU. At one thread that is the wait: for the device, or for a
        # wake-up.
        self.off_cpu_us = max(
            0.0, self.wall_us - self.cpu_us_total - self.client_us)
        # The wait for disk reads: off the CPU, and no longer than the
        # device says the reads took. The device's time alone overstates
        # it, because a request is still open while the thread that sent
        # it is on the CPU sending it and again collecting it.
        self.disk_wait_us = min(self.read_wait_us, self.off_cpu_us)
        self.write_kb = sum(r["block"]["write_sectors"] for r in rs) / q / 2
        self.writes_per_tx = sum(r["block"]["write_ios"] for r in rs) / tx
        self.flushes = sum(r["block"]["flush_ios"] for r in rs) / tx
        self.peak = max(r["cgroup"]["peak"] for r in rs)
        self.p99_ms = statistics.median(r["lat_p99_ms"] for r in rs)
        self.errors = sum(r["ignored_errors"] for r in rs)
        self.passes = sorted({r.get("pass", 0) for r in rs})
        self.by_pass = {}
        # What the disk took for a write, which tells the passes its limit on
        # random writes was met in from the others (docs/m5.md).
        self.write_ms_by_pass = {}
        # What sysbench took of a CPU for an event. Its work for one is the
        # same in every pass, so this tells how fast the machine was.
        self.client_us_by_pass = {}
        for p in self.passes:
            mine = [r for r in rs if r.get("pass", 0) == p]
            xs = [x for r in mine for x in r["tps_by_second"]]
            self.by_pass[p] = statistics.median(xs)
            self.write_ms_by_pass[p] = (
                sum(r["block"]["write_ms"] for r in mine)
                / max(1, sum(r["block"]["write_ios"] for r in mine)))
            self.client_us_by_pass[p] = (
                sum(r["client"]["utime_s"] + r["client"]["stime_s"]
                    for r in mine)
                / sum(r["transactions"] for r in mine) * 1e6)
            self.rate_by_pass[p] = (
                sum(r["transactions"] for r in mine)
                / sum(r["seconds"] for r in mine)
                if self.writes else percentile(xs, 90))


def cells_of(docs):
    """{(condition, arm, workload, threads): Cell}.

    Every arm of one (condition, workload, threads) is taken from one
    file, so that arms set side by side were measured in the same run:
    the file holding the most arms for it, and of those the newest.
    """
    per_doc = []
    for doc in docs:
        groups = collections.defaultdict(list)
        for r in doc["rows"]:
            groups[(doc["condition"], r["arm"], r["workload"],
                    r["threads"])].append(r)
        per_doc.append((doc, groups))
    best = {}
    for i, (doc, groups) in enumerate(per_doc):
        arms = collections.Counter((c, w, t) for (c, _a, w, t) in groups)
        for key, n in arms.items():
            if key not in best or (n, i) >= best[key][:2]:
                best[key] = (n, i)
    out = {}
    for i, (doc, groups) in enumerate(per_doc):
        for key, rows in groups.items():
            c, _a, w, t = key
            if best[(c, w, t)][1] == i:
                out[key] = Cell(doc, rows)
    return out


def profiles_of(docs, threads=1):
    out = {}
    for doc in docs:
        for p in doc.get("profiles", []):
            if p.get("threads", 1) == threads:
                out[(doc["condition"], p["arm"], p["workload"])] = p
    return out


def arms_of(docs):
    out = {}
    for doc in docs:
        for arm, info in doc["arms"].items():
            out[(doc["condition"], arm)] = info
    return out


# -- formatting ----------------------------------------------------------

def us(x):
    return f"{x:.1f} µs" if x < 1000 else f"{x / 1000:.2f} ms"


def med_iqr(q, fmt="{:.1f}"):
    lo, mid, hi = q
    return f"{fmt.format(mid)} ({fmt.format(lo)}–{fmt.format(hi)})"


def table(header, rows):
    out = ["| " + " | ".join(header) + " |",
           "|" + "|".join("---" for _ in header) + "|"]
    for r in rows:
        out.append("| " + " | ".join(str(c) for c in r) + " |")
    return "\n".join(out)


MICRO = [("oltp_point_select", "Point select by primary key"),
         ("sum100", "SUM over a 100-row range"),
         ("range100", "Return a 100-row range")]


def cpu_table(cells, cond):
    arms = [a for a in ("blackhole", "innodb", "mysup", "myrocks",
                        "myrocks-default")
            if (cond, a, "oltp_point_select", 1) in cells]
    head = ["Query"] + [plan.ARMS[a]["title"] for a in arms]
    extra = "blackhole" in arms and "innodb" in arms
    if extra:
        head += ["InnoDB over BLACKHOLE", "MyRocks ÷ InnoDB"]
    if "mysup" in arms and "innodb" in arms:
        head += ["MySup ÷ InnoDB"]
    rows = []
    for w, title in MICRO:
        cs = {a: cells.get((cond, a, w, 1)) for a in arms}
        if not cs or not all(c and c.n for c in cs.values()):
            continue
        row = [title] + [f"{cs[a].cpu:.1f} ({cs[a].cpu_us[1]:.1f})"
                         for a in arms]
        if extra:
            b, i = cs["blackhole"].cpu, cs["innodb"].cpu
            row.append(f"{(i - b) / i:.0%}")
            row.append(f"{cs['myrocks'].cpu / i:.2f}×"
                       if "myrocks" in cs else "")
        if "mysup" in cs and "innodb" in cs:
            row.append(f"{cs['mysup'].cpu / cs['innodb'].cpu:.2f}×")
        rows.append(row)
    return table(head, rows) if rows else None


def split_table(cells, cond, threads=1, workloads=None):
    """Where a query's time goes. The time is the client threads' seconds
    over the queries they finished: at one thread, the wall time from one
    query to the next."""
    workloads = workloads or MICRO
    rows = []
    for w, title in workloads:
        for a in ("blackhole", "innodb", "mysup", "myrocks",
                  "myrocks-default"):
            c = cells.get((cond, a, w, threads))
            if not c or not c.n:
                continue
            srv = c.cpu_us_total
            rows.append([
                title, plan.ARMS[a]["title"], us(c.wall_us),
                us(srv * (1 - c.sys_share)), us(srv * c.sys_share),
                us(c.client_us), us(c.off_cpu_us), us(c.read_wait_us),
                f"{c.reads:.2f}", f"{c.read_kb:.1f}",
                f"{c.peak / 2**20:.0f}"])
    if not rows:
        return None
    return table(["Query", "Arm", "Wall" if threads == 1 else "Thread time",
                  "Server user", "Server kernel",
                  "Client CPU", "Neither", "Device time in reads",
                  "Disk reads", "KiB read", "Peak MiB"], rows)


def write_table(cells, cond):
    """A write test's event: its time, the CPU in it, and the rest, which
    is the wait for the log to reach the device."""
    rows = []
    for (c, a, w, t), cell in sorted(
            cells.items(), key=lambda kv: (
                list(plan.WORKLOADS).index(kv[0][2]), kv[0][3],
                list(plan.ARMS).index(kv[0][1]))):
        if c != cond or not cell.n or not cell.writes:
            continue
        k = cell.q_per_tx
        cpu = (cell.cpu_us_total + cell.client_us) * k
        wall = cell.wall_us * k
        rows.append([
            w, t, plan.ARMS[a]["title"], f"{cell.tps_total:.0f}", us(wall),
            us(cell.cpu_us_total * k), us(cell.client_us * k),
            us(wall - cpu), f"{cell.flushes:.2f}",
            f"{cell.write_kb * k:.1f}", f"{cell.writes_per_tx:.2f}",
            ", ".join(f"{ms:.2f}" for ms in cell.write_ms_by_pass.values()),
            ", ".join(f"{x:.3g}" for x in cell.client_us_by_pass.values()),
            cell.errors])
    if not rows:
        return None
    return table(["Test", "Threads", "Arm", "tps", "Thread time per event",
                  "Server CPU", "Client CPU", "Neither (waiting)",
                  "Device flushes per event", "KiB written per event",
                  "Disk writes per event", "Disk ms per write, by pass",
                  "Client CPU µs, by pass",
                  "Errors sysbench retried"], rows)


OWNERS = [("rocksdb_core", "RocksDB core"),
          ("rocksdb_txn", "RocksDB transaction utilities"),
          ("myrocks", "MyRocks"),
          ("supdb", "supdb"),
          ("mysup_core", "MySup's core"),
          ("mysup_plugin", "MySup's plugin"),
          ("innodb", "InnoDB")]


def clock_counts(p):
    """A profile's samples in threads working by the clock
    (profile.CLOCK_THREADS), by owner: all of them, and those in the
    kernel.

    A profile written before these were counted apart still has its
    samples by thread name. Such a thread's are then its owner's, and as
    many of them in the kernel as of that owner's samples altogether: of
    supdb's under a memory limit 96% are, nearly all of them this
    thread's own."""
    bc = p.get("by_clock")
    if bc is not None:
        return bc["owners"], bc["kernel"]
    owners, kernel = {}, {}
    for name, n in p.get("by_thread", {}).items():
        o = profile.thread_owner(name)
        if not o or not profile.CLOCK_THREADS.match(name):
            continue
        mine = p["owners"].get(o, 0)
        owners[o] = owners.get(o, 0) + n
        kernel[o] = kernel.get(o, 0.0) + (
            n * p["kernel"].get(o, 0) / mine if mine else 0.0)
    return owners, kernel


def by_clock_us(p, c, owners=None, kernel=False):
    """CPU per query of the cell that `owners` took in threads working
    by the clock: of all of it, or of the part in the kernel.

    The cell measured it: every run reads the server's CPU by thread at
    both ends. A profile cannot say it. Such a thread does the same work
    each second whatever the queries do, and a profile slows the
    queries; and what the thread does depends on the state the store is
    in, which at the end of a pass, where the profiles are taken, is not
    the state every cell ran in. The profile says only how much of the
    thread's time is in the kernel; with no sample of it there, the
    share of its owner's samples that are."""
    if not c.queries:
        return 0.0
    if owners is None:
        owners = [o for o in p["owners"] if o != "server"]
    total = 0.0
    counts, in_kernel = clock_counts(p)
    for name, cpu_s in getattr(c, "thread_cpu_s", {}).items():
        o = profile.thread_owner(name)
        if o not in owners or not profile.CLOCK_THREADS.match(name):
            continue
        part = cpu_s / c.queries * 1e6
        if kernel:
            if counts.get(o):
                part *= in_kernel.get(o, 0) / counts[o]
            elif p["owners"].get(o):
                part *= p["kernel"].get(o, 0) / p["owners"][o]
            else:
                part = 0.0
        total += part
    return total


def owned_us(p, c, owners=None, kernel=False):
    """Server CPU per query that a profile gives to `owners`, every owner
    but the server by default: the engine's own code and what it called.
    With `kernel`, the part of it spent in the kernel.

    The profile says what share of the samples in user code were theirs,
    and what share of the samples in the kernel. The clock says how much
    user and kernel CPU a query took with nothing sampling. Each kind is
    scaled by its own clock, because sampling adds kernel time: of a
    four-thread point select's samples 41% are in the kernel, and of its
    CPU by the clock 26%. One share over all samples would dilute the
    engine by that.

    What a thread working by the clock took is set apart first, as the
    cell measured it (by_clock_us): it comes off both clocks and the
    thread's samples off both counts, the rest is shared out as above,
    and it is added back to whoever owns the thread."""
    if owners is None:
        owners = [o for o in p["owners"] if o != "server"]
    everyone = list(p["owners"])
    clock, clock_kernel = clock_counts(p)

    def count(of, who):
        return sum(of.get(o, 0) for o in who)

    ck_all = count(clock_kernel, everyone)
    cu_all = count(clock, everyone) - ck_all
    kern = sum(p["kernel"].values()) - ck_all
    user = p["samples"] - sum(p["kernel"].values()) - cu_all
    mine_ck = count(clock_kernel, owners)
    mine_cu = count(clock, owners) - mine_ck
    mine_k = count(p["kernel"], owners) - mine_ck
    mine_u = (count(p["owners"], owners) - count(p["kernel"], owners)
              - mine_cu)
    clock_k = by_clock_us(p, c, everyone, kernel=True)
    clock_u = by_clock_us(p, c, everyone) - clock_k
    k_us = max(0.0, c.cpu_us_total * c.sys_share - clock_k)
    u_us = max(0.0, c.cpu_us_total * (1 - c.sys_share) - clock_u)
    mine_clock_k = by_clock_us(p, c, owners, kernel=True)
    in_kernel = (k_us * mine_k / kern if kern else 0.0) + mine_clock_k
    if kernel:
        return in_kernel
    return ((u_us * mine_u / user if user else 0.0) + in_kernel
            + by_clock_us(p, c, owners) - mine_clock_k)


def parts_table(cells, profiles, cond, threads=1):
    """Each arm's server CPU per query in three parts: the engine's, the
    server's own user code, and the server's time in the kernel. Where a
    candidate is faster, this says which part got smaller. Of the
    engine's part, what a thread of its that works by the clock took in
    the cell is shown beside it: no query waits for that, and it is the
    engine's all the same."""
    arms = [a for a in list(plan.BASELINE_ARMS) + list(plan.CANDIDATE_ARMS)
            if any(c == cond and x == a for (c, x, _w) in profiles)]
    if not any(a in plan.CANDIDATE_ARMS for a in arms):
        return None
    rows = []
    clocked = False
    for w in plan.WORKLOADS:
        for a in arms:
            p = profiles.get((cond, a, w))
            c = cells.get((cond, a, w, threads))
            if not p or not c or not c.n:
                continue
            engine = owned_us(p, c)
            engine_k = owned_us(p, c, kernel=True)
            k_us = c.cpu_us_total * c.sys_share
            mysup = plan.ARMS[a]["engine"] == "mysup"
            store = owned_us(p, c, ["supdb"]) if mysup else None
            behind = by_clock_us(p, c)
            clocked = clocked or behind > 0
            rows.append([
                w, plan.ARMS[a]["title"], us(c.cpu_us_total), us(engine),
                us(store) if store is not None else "",
                us(behind) if mysup else "",
                us(c.cpu_us_total - k_us - (engine - engine_k)),
                us(k_us - engine_k), us(c.wall_us)])
    head = ["Test", "Arm", "Server CPU per query", "The engine's",
            "of it supdb", "of it supdb's thread that works by the clock",
            "The server's own user code",
            "The server's time in the kernel", "Thread time per query"]
    if not clocked:
        rows = [r[:5] + r[6:] for r in rows]
        head = head[:5] + head[6:]
    return table(head, rows)


def profile_table(profiles, cond, arm):
    ws = [(w, t) for w, t in MICRO if (cond, arm, w) in profiles]
    if not ws:
        return None
    ps = [profiles[(cond, arm, w)] for w, _ in ws]
    head = [""] + [t for _, t in ws]
    rows = []
    shown = [(k, t) for k, t in OWNERS
             if any(p["owners"].get(k) for p in ps)]
    for key, title in shown:
        rows.append([title] + [
            f"{p['owners'].get(key, 0) / p['samples']:.1%}" for p in ps])
    if len(shown) > 1:
        rows.append(["Engine, all of it"] + [
            f"{1 - p['owners'].get('server', 0) / p['samples']:.1%}"
            for p in ps])
    rows.append(["Server outside the engine"] + [
        f"{p['owners'].get('server', 0) / p['samples']:.1%}" for p in ps])
    rows.append(["of which in the kernel"] + [
        f"{p['kernel'].get('server', 0) / p['samples']:.1%}" for p in ps])
    rows.append(["Samples"] + [str(p["samples"]) for p in ps])
    return table(head, rows)


def room_table(cells, profiles, cond, threads=1):
    """What is InnoDB's to lose: the part of an event's time that is
    InnoDB's CPU or its wait on the disk, and what throughput would gain
    if an engine did that part for nothing. A ceiling, not a forecast.

    An event's time is the client threads' seconds over the events they
    finished. At one thread that is the wall time between two events; at
    more it is the same quantity per thread, and on a host with no idle
    CPU it is the CPU and disk time an event costs, client included."""
    rows = []
    for w in plan.WORKLOADS:
        p = profiles.get((cond, "innodb", w))
        c = cells.get((cond, "innodb", w, threads))
        if not p or not c or not c.n or not p["owners"].get("innodb"):
            continue
        engine = owned_us(p, c)
        share = engine / c.cpu_us_total
        wait = c.disk_wait_us
        mine = engine + wait
        # A tenth more events in the same time is 1/11 less time each.
        need = (c.wall_us / 11) / mine
        rows.append([
            w, f"{share:.1%}", us(c.wall_us * c.q_per_tx),
            us(engine * c.q_per_tx), us(wait * c.q_per_tx),
            f"{mine / c.wall_us:.0%}",
            f"+{c.wall_us / (c.wall_us - mine) - 1:.0%}",
            f"+{c.wall_us / (c.wall_us - mine / 2) - 1:.0%}",
            f"{need:.0%} of it" if need < 1 else "more than all of it"])
    if not rows:
        return None
    return table(["Test", "InnoDB's share of server CPU", "Time per event",
                  "InnoDB CPU per event", "Waiting on disk per event",
                  "InnoDB's part of it", "Gain if that part were free",
                  "Gain if it were halved",
                  "What +10% takes away"], rows)


def profile_table_any(profiles, cond, arm):
    """profile_table over whichever workloads were profiled."""
    ws = [w for w in plan.WORKLOADS if (cond, arm, w) in profiles]
    if not ws:
        return None
    ps = [profiles[(cond, arm, w)] for w in ws]
    rows = []
    shown = [(k, t) for k, t in OWNERS
             if any(p["owners"].get(k) for p in ps)]
    for w, p in zip(ws, ps):
        n = p["samples"]
        rows.append([w] + [f"{p['owners'].get(k, 0) / n:.1%}"
                           for k, _ in shown]
                    + [f"{1 - p['owners'].get('server', 0) / n:.1%}",
                       f"{p['kernel'].get('server', 0) / n:.1%}", str(n)])
    return table(["Test"] + [t for _, t in shown]
                 + ["Engine, all of it", "Server's kernel time", "Samples"],
                 rows)


ENTRY = [(("records_in_range",), "Estimating rows for the optimizer"),
         (("index_read",), "Finding the first row of a lookup or range"),
         (("general_fetch", "index_next", "rnd_next"),
          "Stepping to the next row"),
         (("write_row", "update_row", "delete_row"), "Changing a row"),
         (("innobase_commit", "innobase_xa_prepare"),
          "Committing: the log write and its sync")]


def entry_table(profiles, cond):
    """InnoDB's share of server CPU by the handler call it was reached
    through. InnoDB is known in a profile by its entry points, so the
    innermost one in a sample's stack is what the server had asked for.
    What its own threads did was asked for by no call."""
    rows = []
    for w in plan.WORKLOADS:
        p = profiles.get((cond, "innodb", w))
        if not p or not p["owners"].get("innodb"):
            continue
        n = p["samples"]
        frames = p["top_owner_frames"].get("innodb", [])
        row = [w, f"{p['owners']['innodb'] / n:.1%}"]
        seen = 0
        for keys, _ in ENTRY:
            c = sum(k for name, k in frames
                    if any(key in name.split("(")[0] for key in keys))
            seen += c
            row.append(f"{c / n:.1%}")
        own = p.get("own_threads", {}).get("innodb", 0)
        row.append(f"{own / n:.1%}")
        # A sample in InnoDB's own thread that also passed an entry point
        # would be in both; its threads pass none.
        row.append(f"{max(0, p['owners']['innodb'] - seen - own) / n:.1%}")
        rows.append(row)
    if not rows:
        return None
    return table(["Test", "InnoDB, all"] + [t for _, t in ENTRY]
                 + ["In its own threads", "Everything else"], rows)


def throughput_table(cells, cond):
    """Every test: InnoDB's throughput, and beside it each candidate's and
    its ratio to its own rival's. An arm the runs do not have gets no column,
    and no ratio is to it."""
    here = {a for (c, a, _w, _t) in cells if c == cond}
    arms = [a for a in dict.fromkeys(plan.BASELINE_ARMS + plan.CANDIDATE_ARMS)
            if a in here]
    judged = {a for a in arms
              if a in plan.CANDIDATE_ARMS and plan.rival_of(a) in here}
    keys = sorted({(w, t) for (c, a, w, t) in cells
                   if c == cond and a in arms},
                  key=lambda k: (list(plan.WORKLOADS).index(k[0]), k[1]))
    rows = []
    for w, t in keys:
        row = [w, t]
        for a in arms:
            c = cells.get((cond, a, w, t))
            if c and c.n:
                row.append(f"{c.rate:.0f} ({c.tps[1]:.0f})")
            else:
                row.append("server died" if c and c.failed else "")
            if a in judged:
                base = cells.get((cond, plan.rival_of(a), w, t))
                row.append(f"{c.rate / base.rate - 1:+.0%}"
                           if c and c.n and base and base.n else "")
        rows.append(row)
    if not rows:
        return None
    head = ["Test", "Threads"]
    for a in arms:
        head.append(plan.ARMS[a]["title"] + " tps")
        if a in judged:
            head.append(f"against {plan.ARMS[plan.rival_of(a)]['title']}")
    return table(head, rows)


def shutdowns(docs, cond):
    """Which servers died while they shut down. What they were measured at
    was written down before."""
    ends = [f"{plan.ARMS[d['arm']]['title']} after {d['workload']} "
            f"x{d['threads']} in pass {d['pass'] + 1}"
            for doc in docs if doc["condition"] == cond
            for d in doc.get("died_at_shutdown", ())]
    return ("Measured to the end, and then killed or dead while they shut "
            "down: " + "; ".join(ends) + ".") if ends else None


def passes_table(cells, cond):
    """Each candidate's ratio to its rival, pass by pass: a pass measures
    every arm once, one after another, so a ratio within a pass is of
    measurements minutes apart."""
    rows, most = [], 0
    for (c, a, w, t), cell in sorted(
            cells.items(), key=lambda kv: (
                list(plan.WORKLOADS).index(kv[0][2]), kv[0][3],
                list(plan.ARMS).index(kv[0][1]))):
        base = cells.get((cond, plan.rival_of(a), w, t)
                         if a in plan.CANDIDATE_ARMS else None)
        if c != cond or a not in plan.CANDIDATE_ARMS or not cell.n \
                or not base or not base.n:
            continue
        both = [p for p in cell.passes if p in base.rate_by_pass]
        if len(both) < 2:
            continue
        most = max(most, len(both))
        rows.append([w, t, plan.ARMS[a]["title"],
                     f"{cell.rate / base.rate - 1:+.0%}"]
                    + [f"{cell.rate_by_pass[p] / base.rate_by_pass[p] - 1:+.0%}"
                       for p in both])
    if not rows:
        return None
    rows = [r + [""] * (4 + most - len(r)) for r in rows]
    return table(["Test", "Threads", "Arm", "All passes"]
                 + [f"Pass {i + 1}" for i in range(most)], rows)


def interval(ratios):
    """The geometric mean of the ratios and its 95% interval, by Student's
    t on their logarithms."""
    logs = [math.log(r) for r in ratios]
    n, mid = len(logs), statistics.fmean(logs)
    z, f = statistics.NormalDist().inv_cdf(0.975), n - 1
    # Student's quantile from the normal's (Abramowitz and Stegun
    # 26.7.5): within 0.01 of the tables from five degrees of freedom on.
    t = (z + (z**3 + z) / (4 * f) + (5 * z**5 + 16 * z**3 + 3 * z)
         / (96 * f**2) + (3 * z**7 + 19 * z**5 + 17 * z**3 - 15 * z)
         / (384 * f**3))
    half = t * statistics.stdev(logs) / math.sqrt(n)
    return math.exp(mid), math.exp(mid - half), math.exp(mid + half)


def turns_of(docs, cond):
    """The newest run by turns under the condition, as (its arms, {(workload,
    threads): [{arm: row} a round]}), rounds an arm is missing from left
    out; or None."""
    docs = [d for d in docs if d["condition"] == cond and d.get("turns")]
    if not docs:
        return None
    doc = docs[-1]
    arms, cells = doc["turns"]["arms"], {}
    for r in doc["rows"]:
        if "failed" not in r:
            cells.setdefault((r["workload"], r["threads"]), {}).setdefault(
                (r["seq"], r["pass"], r["rep"]), {})[r["arm"]] = r
    return arms, {key: [x for x in rounds.values() if len(x) == len(arms)]
                  for key, rounds in cells.items()}


# What of two arms' turns is set side by side: its name, where it is in a
# row, and how it is shown.
RATE = ("tps", lambda r: r["transactions"] / r["seconds"], ".0f")
SLOWEST = ("p99 ms", lambda r: r["lat_p99_ms"], ".2f")


def turns_pairs(arms):
    """Which arm is set beside which: MySup's default, or its log inside
    itself, or else the first arm, beside every other; and any other arm of
    MySup's beside its rival."""
    one = next((a for a in ("mysup", "mysup-binlog-inside") if a in arms),
               arms[0])
    out = [(one, a) for a in arms if a != one]
    return out + [(a, plan.rival_of(a)) for a in arms
                  if a != one and a in plan.CANDIDATE_ARMS
                  and plan.ARMS[a]["engine"] == "mysup"
                  and plan.rival_of(a) in arms]


def turns_table(turns, what=RATE):
    """The arms that took turns, one beside another as `turns_pairs` has
    them."""
    name, of, shown = what
    arms, cells = turns
    pairs = turns_pairs(arms)
    arms = [pairs[0][0]] + [a for a in arms if a != pairs[0][0]]
    title = {a: plan.ARMS[a]["title"] for a in arms}
    rows = []
    for (w, t), rounds in cells.items():
        if len(rounds) < 3:
            continue
        row = [w, t, len(rounds)]
        row += [f"{statistics.fmean(of(x[a]) for x in rounds):{shown}}"
                for a in arms]
        for one, a in pairs:
            mid, lo, hi = interval([of(x[one]) / of(x[a]) for x in rounds])
            row.append(f"{mid - 1:+.1%} [{lo - 1:+.1%}, {hi - 1:+.1%}]")
        rows.append(row)
    if not rows:
        return None
    return table(["Test", "Threads", "Rounds"]
                 + [f"{title[a]} {name}" for a in arms]
                 + [f"{title[one]} against {title[a]}" for one, a in pairs],
                 rows)


def turns_split_table(turns, doc=None):
    arms, cells = turns
    rows = []
    for (w, t), rounds in cells.items():
        for a in arms:
            if not rounds:
                continue
            c = Cell(doc, [x[a] for x in rounds])
            srv = c.cpu_us_total
            rows.append([
                w, t, plan.ARMS[a]["title"], us(c.wall_us),
                us(srv * (1 - c.sys_share)), us(srv * c.sys_share),
                us(c.client_us), us(c.off_cpu_us), us(c.read_wait_us),
                f"{c.reads:.2f}", f"{c.read_kb:.1f}"])
    return table(["Test", "Threads", "Arm", "Thread time", "Server user",
                  "Server kernel", "Client CPU", "Neither",
                  "Device time in reads", "Disk reads", "KiB read"], rows)


# supdb's name for each phase of its controller, by the number it shows.
PHASES = ["FITS", "SUSPECT", "building", "COMPACT", "trial"]
# The gate it publishes to its readers: which form a point read goes to.
GATES = ["raw", "raw, counted", "compact"]


def controller_table(docs, cond):
    """What supdb's controller did, cell by cell in the order the cells
    ran. The cells of a pass share one server start, so the controller
    comes to each with what the cells before it taught it. The counts are
    of the measured runs; the form, the exits and the costs are as they
    stood when the cell's last run ended."""
    rows = []
    several = sum(1 for d in docs if d["condition"] == cond
                  and any("supdb" in r for r in d["rows"])) > 1
    for doc in docs:
        if doc["condition"] != cond:
            continue
        groups, order = {}, []
        for r in doc["rows"]:
            if "supdb" not in r or "failed" in r:
                continue
            key = (r["arm"], r.get("pass", 0), r.get("seq", 0),
                   r["workload"], r["threads"])
            if key not in groups:
                groups[key] = []
                order.append(key)
            groups[key].append(r)
        order.sort(key=lambda k: (list(plan.ARMS).index(k[0]), k[1]))
        for key in order:
            arm, p, _seq, w, t = key
            rs = groups[key]
            q = sum(r["queries"] for r in rs)

            def per_query(*names):
                return sum(r["status"].get("Mysup_z_" + n, 0)
                           for r in rs for n in names) / q
            end = rs[-1]["supdb"]

            def ns(name):
                v = end.get(name, 0)
                if not v:
                    return "none"
                return f"{v} ns" if v < 1000 else f"{v / 1000:.1f} µs"
            row = [plan.ARMS[arm]["title"], p + 1, w, t,
                   f"{sum(r['transactions'] for r in rs) / sum(r['seconds'] for r in rs):.0f}",
                   f"{sum(r['block']['read_ios'] for r in rs) / q:.2f}",
                   f"{per_query('reads', 'counts'):.2f}",
                   f"{per_query('scans'):.2f}",
                   f"{PHASES[end['phase']]}: {GATES[end['gate']]}",
                   "{sel_exit_e1}, {sel_exit_e2}, {sel_exit_e3}".format(**end),
                   ns("sel_t_f_ns"), ns("sel_t_hit_ns"), ns("sel_t_z_ns")]
            rows.append(([doc["_file"]] if several else []) + row)
    if not rows:
        return None
    return table((["Run"] if several else [])
                 + ["Arm", "Pass", "Test", "Threads", "tps",
                    "Disk reads per query",
                    "Point reads and counts the compact form answered, "
                    "per query",
                    "Scans it served, per query",
                    "Phase and form at the end",
                    "Times it has left the compact form: E1, E2, E3",
                    "A fault, as it prices one", "A read that hits",
                    "A read through the compact form"], rows)


def detail_table(cells, cond):
    rows = []
    for (c, a, w, t), cell in sorted(
            cells.items(), key=lambda kv: (
                list(plan.WORKLOADS).index(kv[0][2]), kv[0][3],
                list(plan.ARMS).index(kv[0][1]))):
        if c != cond:
            continue
        if not cell.n:
            f = cell.failed[0]
            rows.append([w, t, plan.ARMS[a]["title"], "server died",
                         "", "", "", "", "", "",
                         f"{f['cgroup']['peak'] / 2**20:.0f}"])
            continue
        drift = ""
        if len(cell.by_pass) > 1:
            v = list(cell.rate_by_pass.values())
            drift = f"{(max(v) - min(v)) / statistics.median(v):.1%}"
        died = f" (and died {len(cell.failed)}×)" if cell.failed else ""
        rows.append([
            w, t, plan.ARMS[a]["title"],
            f"{cell.rate:.0f}{died}", f"{cell.q_per_tx:.0f}",
            us(cell.cpu * cell.q_per_tx),
            f"{cell.reads * cell.q_per_tx:.2f}",
            f"{cell.write_kb * cell.q_per_tx:.1f}",
            f"{cell.p99_ms:.2f}", drift, f"{cell.peak / 2**20:.0f}"])
    return table(["Test", "Threads", "Arm", "tps", "Queries per event",
                  "Server CPU per event", "Disk reads per event",
                  "KiB written per event", "p99 ms",
                  "Between passes", "Peak MiB"], rows)


def size_table(arms, cond):
    rows = []
    for a in plan.ARMS:
        info = arms.get((cond, a))
        if not info or a == "blackhole":
            continue
        load = info["load"]
        n = load["rows"]
        b = load["bytes"]["table"]
        algo = ""
        if "sst" in load:
            algo = ", ".join(f"{s['algo']} ×{s['files']}"
                             for s in load["sst"])
        rows.append([plan.ARMS[a]["title"], f"{b / 2**20:.0f}",
                     f"{b / n:.0f}", f"{b / n / plan.ROW_BYTES:.2f}",
                     algo, f"{load['insert_wall_s']:.0f}",
                     f"{load['settle_wall_s']:.0f}",
                     info.get("malloc", "the C library's")])
    return table(["Arm", "Table files, MiB", "Bytes per row",
                  "Per byte stored", "SST compression",
                  "Insert, s", "Settle, s", "Allocator"], rows)


def floors_table(docs, cond):
    rows = []
    for doc in docs:
        if doc["condition"] != cond:
            continue
        cpus = [f["cpu"]["iters_per_cpu_s"] / 1e6
                for f in doc["floors"].values()]
        reads = [f["disk_read_16k"]["mean_us"] for f in doc["floors"].values()]
        if cpus:
            rows.append([doc["_file"], doc["host"]["cpu_model"],
                         f"{min(cpus):.2f}–{max(cpus):.2f}",
                         f"{min(reads):.0f}–{max(reads):.0f}"])
    return table(["Run", "CPU", "CPU floor, M iterations/s",
                  "16 KiB direct read, µs"], rows)


def servers_table(docs, cond):
    """The one-statement workloads on every server measured, side by side.
    Each server's rows come from its own run, so two servers were not
    measured in the same hour; read differences of a few percent as
    nothing."""
    tags = []
    for d in docs:
        if d["condition"] == cond and d["_tag"] not in tags:
            tags.append(d["_tag"])
    if len(tags) < 2:
        return None
    rows = []
    for w, title in MICRO:
        for tag in tags:
            mine = [d for d in docs if d["_tag"] == tag]
            cells, profs = cells_of(mine), profiles_of(mine)
            cs = {a: cells.get((cond, a, w, 1))
                  for a in ("blackhole", "innodb", "myrocks")}
            if not all(c and c.n for c in cs.values()):
                continue

            def share(arm):
                p = profs.get((cond, arm, w))
                if not p or len(p["owners"]) < 2:
                    return ""
                return f"{1 - p['owners'].get('server', 0) / p['samples']:.1%}"
            rows.append([
                title, tag,
                f"{cs['blackhole'].cpu:.1f}", f"{cs['innodb'].cpu:.1f}",
                f"{cs['myrocks'].cpu:.1f}",
                f"{cs['myrocks'].cpu / cs['innodb'].cpu:.2f}×",
                f"{cs['innodb'].rate:.0f}", f"{cs['myrocks'].rate:.0f}",
                share("innodb"), share("myrocks")])
    return table(["Query", "Server", "BLACKHOLE µs", "InnoDB µs",
                  "MyRocks µs", "MyRocks ÷ InnoDB", "InnoDB qps",
                  "MyRocks qps", "InnoDB's share of its server's CPU",
                  "MyRocks' share"], rows)


TITLES = {"mem": "In memory", "limit": "Under the memory limit"}

PARTS_NOTE = (
    "Whole-run means per query. The engine's part is its own code and "
    "whatever it called, kernel included; the profile gives its share of "
    "the samples in user code and of those in the kernel, and each share "
    "is applied to that kind of CPU as the clock counted it with nothing "
    "sampling. The other two columns are what is left: the server's code "
    "with no engine below it, and the server's time in the kernel, which "
    "at one thread is mostly the socket and the wake-up.\n")


def main_report(args):
    conds = args.conditions.split(",")
    every = load(args.runs, conds)
    docs = [d for d in every if d["_tag"] == args.server]
    cells = cells_of(docs)
    profiles = profiles_of(docs)
    arms = arms_of(docs)
    here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    runs = os.path.relpath(args.runs, here)
    where = "" if runs == "runs" else f" --runs {runs}"
    out = [f"# Tables: {args.server}\n",
           f"Drawn from the rows under `bench/{runs}/` by "
           f"`python3 -m mysupbench report{where} --server {args.server}`. "
           "Not edited by hand. [`bench/README.md`](../../bench/README.md) "
           "says how a cell's samples become its number.\n"]
    for cond in conds:
        t = servers_table(every, cond)
        if t:
            out.append(f"## {TITLES.get(cond, cond)}, every server "
                       "measured\n")
            out.append("Server CPU per query in microseconds and queries "
                       "per second at one client thread, the best tenth "
                       "of seconds. Each server's rows are from its own "
                       "run.\n")
            out.append(t + "\n")
    for cond in conds:
        if not any(d["condition"] == cond for d in docs):
            continue
        cd, lim, level = terms(docs, cond)
        out.append(f"## {TITLES.get(cond, cond)}\n")
        out.append(f"{cd['rows']:,} rows, engine cache "
                   f"{cd['cache'] / 2**20:.0f} MiB, memory limit {lim}, "
                   f"{level}.\n")
        t = cpu_table(cells, cond)
        if t:
            out.append("### Server CPU per query, one client thread\n")
            out.append("Microseconds: the best tenth of measured seconds, "
                       "with the median in brackets.\n")
            out.append(t + "\n")
        t = split_table(cells, cond)
        if t:
            out.append("### Where a query's time goes, one client thread\n")
            out.append("Whole-run means. The two CPU columns, the "
                       "client's and Neither add up to the wall time. "
                       "Neither is time no one was on a CPU: the wait for "
                       "the device, or for a wake-up. The device's own time "
                       "in reads is beside it and is longer, because a "
                       "request is still open while its thread is on the "
                       "CPU sending and collecting it.\n")
            out.append(t + "\n")
        for arm in ("innodb", "mysup", "myrocks", "myrocks-default"):
            t = profile_table(profiles, cond, arm)
            if t:
                out.append(f"### Share of server CPU by owner, "
                           f"{plan.ARMS[arm]['title']}\n")
                out.append(t + "\n")
        for arm in ("innodb", "mysup", "myrocks"):
            extra = {k: v for k, v in profiles.items()
                     if k[2] not in dict(MICRO)}
            pt = profile_table_any(extra, cond, arm)
            if pt:
                out.append(f"### Share of server CPU by owner, "
                           f"{plan.ARMS[arm]['title']}, sysbench's tests\n")
                out.append(pt + "\n")
        t = entry_table(profiles, cond)
        if t:
            out.append("### What the server asked InnoDB for, one client "
                       "thread\n")
            out.append("Share of server CPU, by the handler call InnoDB "
                       "was entered through.\n")
            out.append(t + "\n")
        t = parts_table(cells, profiles, cond)
        if t:
            out.append("### Whose CPU a query takes, one client thread\n")
            out.append(PARTS_NOTE)
            out.append(t + "\n")
        t = room_table(cells, profiles, cond)
        if t:
            out.append("### Room against InnoDB, one client thread\n")
            out.append("InnoDB's share is of the server's CPU by the "
                       "clock, the profile's user samples and kernel "
                       "samples each scaled by its own; the times are "
                       "whole-run means. Waiting on disk is the time off "
                       "the CPU, and no more than the device's time in "
                       "reads.\n")
            out.append(t + "\n")
        reads = [(w, w) for w, d in plan.WORKLOADS.items()
                 if not d["writes"]]
        for n in (4,):
            t = split_table(cells, cond, n, reads)
            if t:
                out.append(f"### Where a query's time goes, {n} client "
                           "threads\n")
                out.append("Per query, not per event. Thread time is the "
                           "client threads' seconds over the queries they "
                           "finished. Neither is the part of it no one was "
                           "on a CPU for.\n")
                out.append(t + "\n")
            pn = profiles_of(docs, n)
            for arm in ("innodb", "mysup", "myrocks"):
                pt = profile_table_any(pn, cond, arm)
                if pt:
                    out.append(f"### Share of server CPU by owner, "
                               f"{plan.ARMS[arm]['title']}, {n} client "
                               "threads\n")
                    out.append(pt + "\n")
            t = entry_table(pn, cond)
            if t:
                out.append(f"### What the server asked InnoDB for, {n} "
                           "client threads\n")
                out.append(t + "\n")
            t = parts_table(cells, pn, cond, n)
            if t:
                out.append(f"### Whose CPU a query takes, {n} client "
                           "threads\n")
                out.append(t + "\n")
            t = room_table(cells, pn, cond, n)
            if t:
                out.append(f"### Room against InnoDB, {n} client threads\n")
                out.append(t + "\n")
        t = throughput_table(cells, cond)
        if t:
            out.append("### sysbench throughput\n")
            out.append("Transactions per second. Reads: the best tenth of "
                       "measured seconds, median in brackets. Writes: the "
                       "whole run's mean, median second in brackets.\n")
            out.append(t + "\n")
        t = passes_table(cells, cond)
        if t:
            rivals = list(dict.fromkeys(
                plan.rival_of(a) for a in plan.CANDIDATE_ARMS
                if any(k[0] == cond and k[1] == a for k in cells)))
            out.append("### Against "
                       + " and ".join(plan.ARMS[r]["title"] for r in rivals)
                       + ", pass by pass\n")
            out.append("Throughput against the rival's in the same pass. "
                       "A pass measures each arm once, one after the "
                       "other.\n")
            out.append(t + "\n")
        turns = turns_of(docs, cond)
        t = turns_table(turns) if turns else None
        if t:
            out.append("### By turns\n")
            out.append("The arms' servers up together, a run of each arm a "
                       "round, seconds apart. Transactions per second are "
                       "the mean of the runs; the ratios are the geometric "
                       "mean of the rounds' own, with its 95% interval.\n")
            out.append(t + "\n")
            out.append("The 99th percentile of a transaction's time in each "
                       "of those runs, in the same way; lower is better:\n")
            out.append(turns_table(turns, SLOWEST) + "\n")
            out.append("Where a query's time goes in those runs, per "
                       "query:\n")
            out.append(turns_split_table(turns) + "\n")
        t = controller_table(docs, cond)
        if t:
            out.append("### What supdb's controller did, cell by cell\n")
            out.append("In the order the cells ran. The cells of a pass "
                       "share one server start, so the controller comes to "
                       "each with what the cells before it left. tps and "
                       "the per-query counts are of the cell's measured "
                       "runs together. The phase, the exits and the three "
                       "costs are as they stood when its last run ended: "
                       "E1 is the model saying the store fits, E2 a trial "
                       "of the raw form that found it fits, E3 the form "
                       "not repaying its CPU.\n")
            out.append(t + "\n")
        t = write_table(cells, cond)
        if t:
            out.append("### Where a write's time goes\n")
            out.append("Whole-run means per event. What sysbench does for an "
                       "event is the same in every pass, so where its CPU "
                       "time goes up from one pass of an arm to another, the "
                       "machine was slower. Between arms, one that keeps it "
                       "waiting longer costs it some 15% more.\n")
            out.append(t + "\n")
        out.append("### Every cell\n")
        out.append(detail_table(cells, cond) + "\n")
        t = shutdowns(docs, cond)
        if t:
            out.append(t + "\n")
        out.append("### Bytes on disk after the load\n")
        out.append(size_table(arms, cond) + "\n")
        out.append("### The host while it ran\n")
        out.append(floors_table(docs, cond) + "\n")
    print("\n".join(out))
