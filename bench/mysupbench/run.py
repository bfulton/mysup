"""Load an arm, then measure it: the order of operations.

Load (`prepare`):
    a fresh data directory; sysbench's own prepare with the seed applied
    (lua/seeded_prepare.lua says why stock prepare ignores it), one
    thread, so every arm holds the same rows; the engine's deferred work
    brought to rest (RocksDB flushed and compacted to one level, InnoDB
    shut down slowly); statistics analysed; the stopped data directory
    kept as the arm's snapshot.

Measure (`measure`):
    the snapshot copied back; the page cache dropped; the server started
    inside its cgroup, under the condition's limit; then per workload a
    warm-up run and `reps` measured runs. The cell after one that writes
    starts from the snapshot again, so each test sees the loaded table and
    not what the test before it left. After a cell that writes, the table
    has to hold as many rows as it should, and the same by its rows as by
    its index.
"""

import datetime
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import time

from . import plan, probes, profile, sysbench
from .server import (Flavor, Instance, ServerDied, drop_page_cache,
                     tree_bytes)

LOAD_SEED = 20261126
# The answers check: this many events of each read workload, one thread,
# this seed.
ANSWER_EVENTS = 300
ANSWER_SEED = 11
_NEXT = "--next-statement--"
LOADER = os.path.normpath(os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "lua",
    "seeded_prepare.lua"))


def log(msg):
    stamp = datetime.datetime.now().strftime("%H:%M:%S")
    print(f"[{stamp}] {msg}", flush=True)


def git_sha():
    here = os.path.dirname(os.path.abspath(__file__))
    r = subprocess.run(["git", "-C", here, "rev-parse", "--short", "HEAD"],
                       capture_output=True, text=True)
    sha = r.stdout.strip() if r.returncode == 0 else "uncommitted"
    d = subprocess.run(["git", "-C", here, "status", "--porcelain", "--",
                        here], capture_output=True, text=True)
    return sha + ("-dirty" if d.stdout.strip() else "")


def host_meta(workdir):
    cpu = "unknown"
    with open("/proc/cpuinfo") as f:
        for line in f:
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
    with open("/proc/meminfo") as f:
        mem_kb = int(f.readline().split()[1])
    osname = ""
    with open("/etc/os-release") as f:
        for line in f:
            if line.startswith("PRETTY_NAME="):
                osname = line.split("=", 1)[1].strip().strip('"')
    dev = probes.block_device_of(workdir)
    return {
        "cpu_model": cpu,
        "vcpus": os.cpu_count(),
        "mem_bytes": mem_kb * 1024,
        "kernel": platform.release(),
        "os": osname,
        "block_device": dev,
        "mount": probes.mount_of(workdir),
    }


class Run:
    """One invocation: one condition, some arms, one file of rows."""

    def __init__(self, condition, workdir, outdir, reps, seconds,
                 warmup=None, server_root=None, isolation=None):
        self.condition = condition
        self.cond = dict(plan.CONDITIONS[condition])
        if warmup is not None:
            self.cond["warmup"] = warmup
        if isolation is not None:
            self.cond["isolation"] = isolation
        self.workdir = workdir
        os.makedirs(workdir, exist_ok=True)
        self.reps = reps
        self.seconds = seconds
        self.profile_threads = 1
        self.profile_keep = None
        self.flavor = Flavor(server_root)
        self.tag = self.flavor.tag()
        self.dev = probes.block_device_of(workdir)
        stamp = datetime.datetime.now(datetime.timezone.utc).strftime(
            "%Y%m%dT%H%M%SZ")
        sha = git_sha()
        os.makedirs(os.path.join(outdir, condition), exist_ok=True)
        self.path = os.path.join(outdir, condition, f"{stamp}-{sha}.json")
        self.doc = {
            "condition": condition,
            "condition_def": self.cond,
            "started": stamp,
            "sha": sha,
            "reps": reps,
            "seconds": seconds,
            "host": host_meta(workdir),
            "server": self.flavor.version(),
            "server_tag": self.tag,
            "sysbench": sysbench.version(),
            "floors": {},
            "arms": {},
            "rows": [],
            "profiles": [],
        }

    def save(self, done=False):
        """Write the rows so far. Until the run is done they live beside
        their final name as `.partial`, which nothing reads and git
        ignores: a file under runs/ is a run that finished."""
        tmp = self.path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(self.doc, f, indent=1, sort_keys=True)
            f.write("\n")
        os.replace(tmp, self.path if done else self.path + ".partial")
        if done and os.path.exists(self.path + ".partial"):
            os.unlink(self.path + ".partial")

    def floors(self, label):
        """How fast the host's CPU and disk are at this moment."""
        drop_page_cache()
        self.doc["floors"][label] = {
            "cpu": probes.cpu_floor(),
            "disk_read_16k": probes.disk_read_floor(self.workdir),
            "disk_sync_4k": probes.disk_sync_floor(self.workdir),
        }
        self.save()

    def _table_arm(self, arm):
        """The arm whose loaded table this arm reads: its own or the one
        it names, or under a limit the one it names as loaded and rested
        for it."""
        if self.cond["past"]:
            arm = plan.ARMS[arm].get("rested_table_of", arm)
        return plan.ARMS[arm].get("table_of", arm)

    def instance(self, arm, copy=0):
        """The arm's server, over its table, or over a `copy` of it by
        number: a second server cannot open files the first holds."""
        d = os.path.join(self.workdir, self.tag,
                         f"{self.condition}-{self._table_arm(arm)}")
        snapdir = os.path.join(d, "snapshot")
        if copy:
            d += f"-copy{copy}"
        os.makedirs(d, exist_ok=True)
        inst = Instance(self.flavor, d, f"{self.condition}-{arm}",
                        preload=self.cond["malloc"].get(arm))
        inst.snapdir = snapdir
        inst.write_cnf(plan.arm_settings(arm, self.cond["cache"],
                                         self.flavor.kind),
                       plan.running_settings(arm, self.condition, self.cond))
        return inst

    # -- load -----------------------------------------------------------

    def prepare(self, arm, force=False):
        owner = self._table_arm(arm)
        if owner != arm:
            _inst, load = self.prepare(owner, force)
            log(f"{arm}: opens the table {owner} loaded")
            # The same directory, with this arm's settings written to it.
            return self.instance(arm), dict(load, table_of=owner)
        inst = self.instance(arm)
        marker = os.path.join(inst.dir, "load.json")
        if inst.has_snapshot() and os.path.exists(marker) and not force:
            with open(marker) as f:
                load = json.load(f)
            if load.get("cnf") == inst.table_cnf() and \
                    load.get("rows") == self.cond["rows"] and \
                    load.get("loader") == _loader() and \
                    load.get("plugin") == _plugin_of(arm) and \
                    ("rest" in load) == self._rests(arm):
                log(f"{arm}: loaded already")
                return inst, load
        engine = plan.ARMS[arm]["engine"]
        rows = self.cond["rows"]
        log(f"{arm}: loading {rows} rows")
        inst.init()
        inst.start()
        try:
            inst.sql("CREATE DATABASE sbtest")
            pid = inst.pid
            c0 = probes.proc_cpu_ns(pid)
            cmd = sysbench.command(
                inst, LOADER, engine, rows,
                ["--threads=1", f"--rand-seed={LOAD_SEED}"]
                + plan.ARMS[arm].get("prepare", []) + ["prepare"])
            _out, _client, wall = sysbench.run(cmd)
            t0 = time.monotonic()
            if engine == "rocksdb":
                inst.sql("SET GLOBAL rocksdb_force_flush_memtable_now=1")
                inst.sql("SET GLOBAL rocksdb_compact_cf='default'")
            if engine == "mysup":
                # sysbench adds the index to a full table, which makes a copy
                # of it, and MySup deletes the first one's rows afterwards. A
                # table is measured once they are gone.
                while inst.sql("SHOW GLOBAL STATUS LIKE "
                               "'Mysup_dropped_indexes'")[0][1] != "0":
                    time.sleep(0.2)
                # Everything written gets its place in the files.
                inst.sql("OPTIMIZE TABLE sbtest1", db="sbtest")
            inst.sql("ANALYZE TABLE sbtest1", db="sbtest")
            settle = time.monotonic() - t0
            load = {
                "rows": rows,
                "insert_wall_s": wall,
                "settle_wall_s": settle,
                "server_cpu_s": (probes.proc_cpu_ns(pid) - c0) / 1e9,
                "count": int(inst.sql("SELECT COUNT(*) FROM sbtest1",
                                      db="sbtest")[0][0])
                if engine != "blackhole" else 0,
                "fingerprint": _fingerprint(inst, engine),
                "plugin": _plugin_of(arm),
                "loader": _loader(),
            }
            if engine == "rocksdb":
                load["sst"] = [
                    dict(zip(("files", "algo", "entries", "raw_key",
                              "raw_value", "data_block", "index_block",
                              "filter_block"), r))
                    for r in inst.sql(
                        "SELECT COUNT(*), COMPRESSION_ALGO, SUM(ENTRIES), "
                        "SUM(RAW_KEY_SIZE), SUM(RAW_VALUE_SIZE), "
                        "SUM(DATA_BLOCK_SIZE), SUM(INDEX_BLOCK_SIZE), "
                        "SUM(FILTER_BLOCK_SIZE) FROM "
                        "information_schema.ROCKSDB_SST_PROPS "
                        "WHERE COLUMN_FAMILY=0 GROUP BY COMPRESSION_ALGO")]
                load["levels"] = _rocksdb_levels(inst)
        finally:
            inst.stop(slow=True)
        if self._rests(arm):
            load["rest"] = self._rest_under_limit(inst, arm)
        load["bytes"] = _sizes(inst.datadir, engine)
        load["cnf"] = inst.table_cnf()
        inst.snapshot()
        with open(marker, "w") as f:
            json.dump(load, f, indent=1)
        log(f"{arm}: loaded in {load['insert_wall_s']:.0f} s, "
            f"settled in {load['settle_wall_s']:.0f} s, "
            f"{load['bytes']['table'] / 1e6:.0f} MB of table files")
        return inst, load

    def _rests(self, arm):
        return bool(self.cond["past"]
                    and plan.ARMS[arm].get("rest_under_limit"))

    def _rest_under_limit(self, inst, arm, least=30, quiet=15, most=1800):
        """Bring a loaded table to the form it is measured in. The server
        is started under the condition's limit and sysbench reads rows and
        ranges, for `least` seconds at least, until the engine has decided
        which form it reads the table in (`_undecided`) and the table's
        files have not changed for `quiet` seconds. What the engine built
        in that time is in the snapshot, and in the bytes on disk. The
        load's pages go from the cache first: they are not counted to this
        server's group, so that it would read them all from memory."""
        engine = plan.ARMS[arm]["engine"]
        before = _sizes(inst.datadir, engine)["table"]
        drop_page_cache()
        inst.start(limit=self.cond["limit"])
        reader = subprocess.Popen(
            self._cmd(inst, arm, "oltp_read_only", 1, most + 60, 3),
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            t0 = time.monotonic()
            last, still = None, 0
            while (still < quiet or time.monotonic() - t0 < least
                   or _undecided(inst, engine)):
                if time.monotonic() - t0 > most:
                    sys.exit(f"{arm}: it was still changing the table's "
                             f"form {most} s after the load")
                if reader.poll() is not None:
                    sys.exit(f"{arm}: sysbench stopped reading while the "
                             "table came to rest")
                time.sleep(1)
                now = _files(inst.datadir)
                still = still + 1 if now == last else 0
                last = now
            wall = time.monotonic() - t0
        finally:
            reader.terminate()
            reader.wait()
            inst.stop(slow=True)
        after = _sizes(inst.datadir, engine)["table"]
        log(f"{arm}: at rest under the limit after {wall:.0f} s of reads, "
            f"{before / 1e6:.0f} MB of table files became "
            f"{after / 1e6:.0f} MB")
        return {"wall_s": wall, "table_before": before, "table": after}

    # -- measure --------------------------------------------------------

    def _start(self, inst, arm, restore):
        if restore and plan.ARMS[arm]["engine"] != "blackhole":
            inst.restore()
        drop_page_cache()
        self.warm = set()
        log_size = inst.innodb_log_size()
        inst.start(limit=self.cond["limit"])
        if plan.ARMS[arm]["engine"] == "innodb" and \
                inst.innodb_log_size() != log_size:
            # The arm is given another log than its table was loaded with,
            # and the start has made it.
            inst.stop()
            inst.write_innodb_log()
            drop_page_cache()
            inst.start(limit=self.cond["limit"])
        if not inst.preloaded():
            inst.kill()
            sys.exit(f"{arm}: the server started without {inst.preload}; "
                     "bench/setup.sh installs it")
        if self.cond["preload"] and plan.ARMS[arm]["engine"] != "blackhole":
            inst.sql("SELECT SUM(LENGTH(c)) FROM sbtest1 "
                     "FORCE INDEX (PRIMARY)", db="sbtest")
            inst.sql("SELECT COUNT(k) FROM sbtest1 FORCE INDEX (k_1)",
                     db="sbtest")

    def _stop(self, inst, arm):
        """Stop a server that has been measured. If it dies of that, what it
        was measured at stands, and the run says so and goes on: its copy of
        the table is not used again."""
        try:
            inst.stop()
        except ServerDied as e:
            what = str(e).splitlines()[0]
            log(f"{self.condition} {what}")
            last = self.doc["rows"][-1] if self.doc["rows"] else {}
            self.doc.setdefault("died_at_shutdown", []).append(
                {"arm": arm, "what": what,
                 **{k: last.get(k) for k in ("workload", "threads", "pass")}})
            self.save()

    def _cmd(self, inst, arm, workload, threads, seconds, seed):
        w = plan.WORKLOADS[workload]
        return sysbench.command(
            inst, w["test"], plan.ARMS[arm]["engine"], self.cond["rows"],
            w["opts"] + [f"--threads={threads}", f"--time={seconds}",
                         "--events=0", "--report-interval=1",
                         "--percentile=99", f"--rand-seed={seed}", "run"])

    def measure(self, arm, cells, profile_cells=(), pass_no=0):
        """An arm's read cells, one after another on one start of its
        server, and its profiles."""
        self.pass_no = pass_no
        inst, load = self.prepare(arm)
        engine = plan.ARMS[arm]["engine"]
        if engine == "blackhole":
            cells = [c for c in cells if c[0] in plan.BLACKHOLE_WORKLOADS]
            profile_cells = [c for c in profile_cells
                             if c in plan.BLACKHOLE_WORKLOADS]
        self._arm_info(inst, arm, load)
        self.floors(f"pass {pass_no} before {arm}")
        self._start(inst, arm, restore=True)
        try:
            self._know(inst, arm, load, cells)
            fresh = True
            for seq, (workload, threads) in enumerate(cells):
                if not self._cell(inst, arm, workload, threads, seq):
                    # The server is gone. Say so in the rows and go on
                    # with the next cell from the snapshot.
                    inst.kill()
                    self._start(inst, arm, restore=True)
            for workload in profile_cells:
                if not fresh:
                    self._stop(inst, arm)
                    self._start(inst, arm, restore=True)
                fresh = not plan.WORKLOADS[workload]["writes"]
                self._profile(inst, arm, workload)
        except BaseException:
            inst.kill()
            raise
        self._stop(inst, arm)
        inst.cgroup.destroy()
        if engine != "blackhole":
            inst.discard()

    def writes(self, arms, cells, pass_no=0):
        """The cells that write, each from the loaded table and a server
        just started, so nothing is lost by going round the arms in every
        cell: what is compared was measured a minute or two apart, one
        server up at a time, and the first to go moves on by one."""
        self.pass_no = pass_no
        ready = {arm: self.prepare(arm)[1] for arm in arms}
        self.floors(f"pass {pass_no} before the writes")
        for seq, (workload, threads) in enumerate(cells):
            for place in range(len(arms)):
                arm = arms[(pass_no + seq + place) % len(arms)]
                if plan.ARMS[arm]["engine"] == "blackhole" and \
                        workload not in plan.BLACKHOLE_WORKLOADS:
                    continue
                # Arms over one table have one directory and write their
                # settings to it, the last to be made ready last.
                inst, load = self.instance(arm), ready[arm]
                self._start(inst, arm, restore=True)
                try:
                    if arm not in self.doc["arms"]:
                        self._arm_info(inst, arm, load)
                        self._know(inst, arm, load, [])
                    if self._cell(inst, arm, workload, threads, seq, place):
                        self._stop(inst, arm)
                    else:
                        inst.kill()
                except BaseException:
                    inst.kill()
                    raise
                inst.cgroup.destroy()
                if plan.ARMS[arm]["engine"] != "blackhole":
                    inst.discard()

    def _arm_info(self, inst, arm, load):
        self.doc["arms"][arm] = {
            "load": load, "cnf": inst.cnf_text(),
            "malloc": inst.preload or "the C library's"}

    def _know(self, inst, arm, load, cells):
        """What a started arm holds and answers, checked against the arms
        before it, and what it runs with."""
        info = self.doc["arms"][arm]
        engine = plan.ARMS[arm]["engine"]
        if "fingerprint" not in load:
            # A table loaded before rows were fingerprinted.
            load["fingerprint"] = _fingerprint(inst, engine)
            with open(os.path.join(inst.dir, "load.json"), "w") as f:
                json.dump(load, f, indent=1)
        info["variables"] = _variables(inst)
        info["held"] = held(engine, info["variables"], inst.cgroup.read(),
                            os.sched_getaffinity(inst.pid))
        self._same_terms(arm, info["held"])
        self._same_rows(arm, load)
        if engine != "blackhole":
            info["answers"] = self._answers(inst, arm, cells)
            self._same_answers(arm, info["answers"])
        if engine == "mysup":
            info["mysup"] = dict(
                inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup%'"))
        info["explain"] = {
            k: inst.sql_text("EXPLAIN " + q, db="sbtest")
            for k, q in plan.EXPLAINS.items()}
        self.save()

    def turns(self, arms, cells, rounds, starts=2):
        """The arms' servers up together, each in a group of its own under
        the condition's limit, and each cell measured by turns: a run of
        every arm a round, one after another, the first to go moving on by
        one each round. What the host does to one arm it does to the next
        a few seconds later, where the arms of a pass (`measure`) are
        minutes apart. Arms that read one table have a copy of it each, and
        change copies from one start to the next, since where a copy lies
        on the disk is not the arm's doing. A cell that writes is the last
        its servers see: the next one has them started again, from the
        table as it was loaded."""
        loads = {arm: self.prepare(arm)[1] for arm in arms}
        self.doc["turns"] = {"arms": arms, "rounds": rounds,
                             "starts": starts}
        for start in range(starts):
            self.floors(f"before start {start}")
            seq = 0
            for group in _by_table(cells):
                insts = {arm: self.instance(arm, copy)
                         for arm, copy in self._copies(arms, start).items()}
                try:
                    for arm in arms:
                        self._start(insts[arm], arm, restore=True)
                        if arm not in self.doc["arms"]:
                            self._arm_info(insts[arm], arm, loads[arm])
                            self._know(insts[arm], arm, loads[arm], cells)
                    for i, (workload, threads) in enumerate(group):
                        self._turns_cell(insts, arms, workload, threads,
                                         rounds, start, seq, fresh=i == 0)
                        seq += 1
                    for arm, inst in insts.items():
                        self._stop(inst, arm)
                except BaseException:
                    for inst in insts.values():
                        inst.kill()
                    raise
                for inst in insts.values():
                    inst.cgroup.destroy()

    def _copies(self, arms, start):
        """Which copy of its table each arm opens at a start, by number."""
        out = {}
        for arm in arms:
            same = [a for a in arms
                    if self._table_arm(a) == self._table_arm(arm)]
            out[arm] = (same.index(arm) + start) % len(same)
        return out

    def _turns_cell(self, insts, arms, workload, threads, rounds, start,
                    seq, fresh):
        # A server just started has the whole of its cache to fill.
        warm = self.cond["warmup"] * (4 if fresh else 1)
        writes = plan.WORKLOADS[workload]["writes"]
        for arm in arms if warm else ():
            sysbench.run(self._cmd(insts[arm], arm, workload, threads,
                                   warm, 99 + start))
        for rnd in range(rounds):
            for place in range(len(arms)):
                arm = arms[(rnd + place) % len(arms)]
                if writes:
                    _quiet([inst.pid for inst in insts.values()])
                # One seed a round: every arm is asked for the same rows.
                row = sysbench.measured(
                    insts[arm], self.dev,
                    self._cmd(insts[arm], arm, workload, threads,
                              self.seconds, 1000 * (start + 1) + rnd))
                row.update(arm=arm, workload=workload, threads=threads,
                           seq=seq, rep=rnd, place=place)
                row["pass"] = start
                self.doc["rows"].append(row)
        self.save()
        mine = {arm: [r["transactions"] / r["seconds"]
                      for r in self.doc["rows"][-rounds * len(arms):]
                      if r["arm"] == arm] for arm in arms}
        log(f"start {start} {workload} x{threads}: " + ", ".join(
            f"{arm} {sum(v) / len(v):.0f} tps" for arm, v in mine.items()))

    def _same_terms(self, arm, mine):
        """Every arm of a run has the same machine, memory and isolation, and
        an answered commit is on the device in each, or the run stops: what
        an engine gains by being given more or by promising less is no
        result."""
        if not mine["durable"]:
            sys.exit(f"{arm} may lose or tear what it has answered: {mine}")
        for other, info in self.doc["arms"].items():
            theirs = info.get("held")
            if other != arm and theirs and mine != theirs:
                sys.exit(f"{arm} is held to other terms than {other}: "
                         f"{mine} against {theirs}")

    def _same_rows(self, arm, load):
        """Every arm of a run holds the same rows, or the run stops: an
        engine that reads a different table is not being compared."""
        mine = load.get("fingerprint")
        for other, info in self.doc["arms"].items():
            theirs = info["load"].get("fingerprint")
            if other != arm and mine and theirs and mine != theirs:
                sys.exit(f"{arm} holds other rows than {other}: "
                         f"{mine} against {theirs}")

    def _answers(self, inst, arm, cells):
        """What the arm answers to sysbench's own statements. Per read
        workload: a short run at one thread from a fixed seed, its
        statements taken from the server's log and sent again through one
        client. A statement's rows are compared as a set, since most of
        them ask for no order; `in_order` is the same without sorting."""
        out = {}
        inst.sql("SET GLOBAL log_output='TABLE'")
        for workload in dict.fromkeys(w for w, _t in cells):
            w = plan.WORKLOADS[workload]
            if w["writes"]:
                continue
            inst.sql("TRUNCATE mysql.general_log")
            inst.sql("SET GLOBAL general_log=1")
            cmd = sysbench.command(
                inst, w["test"], plan.ARMS[arm]["engine"],
                self.cond["rows"],
                w["opts"] + ["--threads=1", "--time=0",
                             f"--events={ANSWER_EVENTS}",
                             f"--rand-seed={ANSWER_SEED}", "run"])
            r = subprocess.run(cmd, capture_output=True, text=True)
            inst.sql("SET GLOBAL general_log=0")
            if r.returncode:
                sys.exit(f"{arm} {workload}: sysbench failed: "
                         f"{r.stdout[-500:]}")
            asked = sorted(
                row[0] for row in inst.sql(
                    "SELECT REPLACE(CONVERT(argument USING latin1), "
                    "'\\n', ' ') FROM mysql.general_log "
                    "WHERE command_type='Execute'")
                if row[0].lstrip().upper().startswith("SELECT"))
            text = inst.script(
                "".join(f"{q};\nSELECT '{_NEXT}';\n" for q in asked),
                db="sbtest")
            parts = text.split(_NEXT + "\n")
            if len(parts) != len(asked) + 1 or parts[-1]:
                sys.exit(f"{arm} {workload}: {len(asked)} statements "
                         f"sent, {len(parts) - 1} answered")
            as_sets = "\0".join(
                "\n".join(sorted(p.splitlines())) for p in parts)
            out[workload] = {
                "statements": len(asked),
                "rows": sum(p.count("\n") for p in parts),
                "asked": _sha("\n".join(asked)),
                "answered": _sha(as_sets),
                "in_order": _sha(text),
            }
        inst.sql("TRUNCATE mysql.general_log")
        return out

    def _same_answers(self, arm, mine):
        """Every arm of a run answers the benchmark's statements alike,
        or the run stops: a faster wrong answer is not a result."""
        for other, info in self.doc["arms"].items():
            theirs = info.get("answers")
            if other == arm or not theirs:
                continue
            for workload, a in mine.items():
                b = theirs.get(workload)
                if not b:
                    continue
                if a["asked"] != b["asked"]:
                    sys.exit(f"{workload}: sysbench sent {arm} other "
                             f"statements than {other}")
                if a["answered"] != b["answered"]:
                    sys.exit(f"{workload}: {arm} answers otherwise than "
                             f"{other}: {a} against {b}")
                if a["in_order"] != b["in_order"]:
                    log(f"{workload}: {arm} and {other} answer with the "
                        "same rows in another order")
        log(f"{arm}: answers to " + ", ".join(
            f"{v['statements']} of {k} ({v['rows']} rows)"
            for k, v in mine.items()))

    def _cell(self, inst, arm, workload, threads, seq=0, place=0):
        self.warm.add(workload)
        tag = f"{self.condition} {arm} {workload} x{threads}"
        ident = dict(arm=arm, workload=workload, threads=threads)
        ident["pass"] = self.pass_no
        # Where the cell came in its pass. Read cells share one server
        # start, so a cell is measured on what the cells before it left.
        # And of a write cell, which arm went first.
        ident["seq"], ident["place"] = seq, place
        warm = self.cond["warmup"]
        done, first = 0, len(self.doc["rows"])
        for rep in range(-1 if warm else 0, self.reps):
            # rep -1 is the warm-up: the same command, not kept.
            secs = warm if rep < 0 else self.seconds
            seed = 100 * (self.pass_no + 1) + rep
            cmd = self._cmd(inst, arm, workload, threads, secs, seed)
            try:
                if rep < 0:
                    text, _client, _wall = sysbench.run(cmd)
                    done += sysbench.parse(text)["transactions"]
                    inst.check()
                    continue
                row = sysbench.measured(inst, self.dev, cmd)
                done += row["transactions"]
            except (ServerDied, sysbench.SysbenchFailed) as e:
                died = inst.proc is None or inst.proc.poll() is not None
                if not died:
                    raise
                cg = inst.cgroup.read()
                self.doc["rows"].append(dict(
                    ident, rep=rep, failed="server died",
                    cgroup=cg, detail=str(e)[-600:]))
                self.save()
                log(f"{tag} rep {rep}: SERVER DIED, cgroup oom_kill="
                    f"{cg['oom_kill']} failcnt={cg['failcnt']} "
                    f"peak {cg['peak'] / 2**20:.0f} MiB")
                return False
            row.update(ident, rep=rep)
            self.doc["rows"].append(row)
            self.save()
            q = row["queries"]
            log(f"{tag} rep {rep}: {row['transactions'] / row['seconds']:.0f}"
                f" tps, {row['server']['cpu_s'] / q * 1e6:.1f} us cpu/query,"
                f" {row['block']['read_ios'] / q:.2f} reads/query,"
                f" peak {row['cgroup']['peak'] / 2**20:.0f} MiB")
        if plan.WORKLOADS[workload]["writes"] and \
                plan.ARMS[arm]["engine"] != "blackhole":
            try:
                self._written(inst, arm, workload, threads, done)
            except ServerDied as e:
                # Nobody knows then whether its rows were there, so what it
                # was measured at is no result.
                for row in self.doc["rows"][first:]:
                    row.update(failed="server died while its rows were "
                               "counted", detail=str(e)[-600:])
                self.save()
                log(f"{tag}: SERVER DIED while its rows were counted, no "
                    f"result: {str(e).splitlines()[0]}")
                return False
        return True

    def _written(self, inst, arm, workload, threads, done):
        """What `done` transactions of a workload left behind, or the run
        stops: a fast write that loses rows is not a result."""
        by_row, by_key = (
            inst.sql(f"SELECT COUNT(*), SUM(k), SUM(CRC32(CONCAT(k, ':', "
                     f"id))) FROM sbtest1 FORCE INDEX ({index}) WHERE "
                     f"{column} > -1", db="sbtest")[0]
            for index, column in (("PRIMARY", "id"), ("k_1", "k")))
        if by_row != by_key:
            sys.exit(f"{arm} {workload} x{threads}: the rows say {by_row} "
                     f"and the index says {by_key}")
        rows, want = int(by_row[0]), self.cond["rows"]
        if workload == "oltp_insert":
            want += done
        if rows != want:
            sys.exit(f"{arm} {workload} x{threads}: {rows} rows where "
                     f"{want} should be")
        log(f"{self.condition} {arm} {workload} x{threads}: {done} "
            f"transactions left {rows} rows, by the rows and by the index")

    def _profile(self, inst, arm, workload, seconds=20):
        threads = self.profile_threads
        tag = f"{self.condition} {arm} {workload} x{threads}"
        if workload not in self.warm:
            # Nothing has run this workload on this server since it
            # started: bring its cache to where the workload keeps it.
            subprocess.run(
                self._cmd(inst, arm, workload, threads,
                          self.cond["warmup"], 5),
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            inst.check()
            self.warm.add(workload)
        data = os.path.join(inst.dir, f"perf-{workload}.data")
        cmd = self._cmd(inst, arm, workload, threads, seconds + 4, 7)
        sb = subprocess.Popen(cmd, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True)
        try:
            time.sleep(2)
            pid = inst.pid
            c0 = probes.proc_cpu_ns(pid)
            b0 = probes.block_stat(self.dev)
            w0 = time.monotonic()
            profile.record(pid, seconds, data)
            wall = time.monotonic() - w0
            cpu = (probes.proc_cpu_ns(pid) - c0) / 1e9
            blk = probes.delta(probes.block_stat(self.dev), b0)
        finally:
            out = sb.communicate()[0]
        res = profile.attribute(profile.script(data))
        res.update(arm=arm, workload=workload, threads=threads,
                   **{"pass": self.pass_no},
                   hz=profile.HZ, seconds=seconds,
                   window_wall_s=wall, window_server_cpu_s=cpu,
                   window_read_ms=blk["read_ms"],
                   window_read_ios=blk["read_ios"],
                   sysbench=sysbench.parse(out))
        self.doc["profiles"].append(res)
        self.save()
        if self.profile_keep:
            os.makedirs(self.profile_keep, exist_ok=True)
            kept = os.path.join(
                self.profile_keep,
                f"{self.condition}-{arm}-{workload}-x{threads}.data")
            shutil.move(data, kept)
            log(f"{tag} perf data kept: {kept}")
        else:
            os.unlink(data)
        n = res["samples"] or 1
        shares = ", ".join(f"{k} {v / n:.1%}"
                           for k, v in sorted(res["owners"].items()))
        log(f"{tag} profile: {res['samples']} samples "
            f"({res['rooted'] / n:.0%} unwound to the root): {shares}")


# What an engine has to be set to for an answered commit to be there after a
# power cut, and whole. MySup and BLACKHOLE have no setting that says
# otherwise; what each promises beyond this is in bench/README.md.
DURABLE = {
    "innodb": {"innodb_flush_log_at_trx_commit": ("1", "3"),
               "innodb_doublewrite": ("ON", "1", "fast"),
               "innodb_checksum_algorithm": (
                   "full_crc32", "strict_full_crc32", "crc32",
                   "strict_crc32")},
    "rocksdb": {"rocksdb_flush_log_at_trx_commit": ("1",)},
}


def held(engine, variables, cgroup, cpus):
    """The terms a started server runs on, by what it says itself and what
    the kernel holds it to, and not by what `plan` asked for."""
    wants = dict(DURABLE.get(engine, {}))
    if variables.get("log_bin") == "ON" and \
            not variables.get("binlog_storage_engine"):
        wants["sync_binlog"] = ("1",)
    return {
        "memory": cgroup["limit"],
        "swap": cgroup["swap"],
        "processors": sorted(cpus),
        "isolation": variables.get("transaction_isolation",
                                   variables.get("tx_isolation")),
        "durable": all(variables.get(k) in v for k, v in wants.items()),
    }


def _variables(inst):
    keep = ("innodb_", "rocksdb_", "mysup_")
    names = {"version", "version_comment", "character_set_server",
             "collation_server", "query_cache_type", "query_cache_size",
             "performance_schema", "thread_handling", "log_bin",
             "sync_binlog", "binlog_format", "binlog_storage_engine",
             "tx_isolation", "transaction_isolation",
             "max_connections",
             "table_open_cache", "optimizer_switch", "join_cache_level"}
    return {r[0]: (r[1] if len(r) > 1 else "")
            for r in inst.sql("SHOW GLOBAL VARIABLES")
            if r and (r[0].startswith(keep) or r[0] in names)}


def _rocksdb_levels(inst):
    """The default column family's level table from the engine's status:
    how many files and bytes sit at each level after the load settled."""
    text = inst.sql_text("SHOW ENGINE ROCKSDB STATUS")
    text = text.replace("\\n", "\n")
    out = []
    grab = False
    for line in text.splitlines():
        if line.startswith("** Compaction Stats [default] **"):
            grab = True
            continue
        if grab:
            parts = line.split()
            if len(parts) > 3 and "/" in parts[1] and \
                    (parts[0] == "Sum" or parts[0][1:].isdigit()):
                out.append({"level": parts[0],
                            "files": int(parts[1].split("/")[0]),
                            "size": " ".join(parts[2:4])})
            elif parts and parts[0] in ("Int", "**"):
                break
    return out


def _undecided(inst, engine):
    """Whether the engine may yet change the form a table is read in: supdb
    counts what a more compact one would save (phase 1), and builds it (2)
    once reads have paid for that. A minute of reads or ten: it depends on
    the reads, and a table saved before is measured in a form it does not
    keep."""
    return engine == "mysup" and any(
        value in ("1", "2") for _name, value in
        inst.sql("SHOW GLOBAL STATUS LIKE 'Mysup_z_phase'"))


def _files(datadir):
    """Every file under a data directory with its size, to see whether
    anything is still being written."""
    out = []
    for root, _dirs, names in os.walk(datadir):
        for n in names:
            try:
                out.append((os.path.join(root, n),
                            os.path.getsize(os.path.join(root, n))))
            except OSError:
                out.append((os.path.join(root, n), -1))
    return sorted(out)


def _sizes(datadir, engine):
    if engine == "rocksdb":
        # MariaDB keeps them in #rocksdb/, Percona in .rocksdb/.
        table = tree_bytes(datadir, lambda p: "rocksdb" in p.split("/")[0]
                           and p.endswith(".sst"))
    elif engine == "innodb":
        table = tree_bytes(datadir, lambda p: p.startswith("sbtest")
                           and p.endswith(".ibd"))
    elif engine == "mysup":
        table = tree_bytes(datadir, lambda p: p.startswith("#mysup/"))
    else:
        table = 0
    return {"table": table, "datadir": tree_bytes(datadir)}


def _fingerprint(inst, engine):
    """What the table holds, as numbers any engine can be asked for."""
    if engine == "blackhole":
        return None
    return inst.sql("SELECT COUNT(*), SUM(id), SUM(k), SUM(CRC32(c)), "
                    "SUM(CRC32(pad)) FROM sbtest1", db="sbtest")[0]


def _sha(text):
    return hashlib.sha256(text.encode("latin1", "replace")).hexdigest()[:16]


def _loader():
    """What wrote the rows: a table loaded by another script or from
    another seed is loaded again."""
    with open(LOADER, "rb") as f:
        return f"{hashlib.sha256(f.read()).hexdigest()[:16]} seed {LOAD_SEED}"


def _plugin_of(arm):
    """The build of an engine that is not the server's own, so that a
    table loaded by another build is loaded again."""
    if plan.ARMS[arm]["engine"] != "mysup":
        return None
    build = dict(plan.ARMS[arm]["settings"])["plugin_dir"]
    path = os.path.join(plan.ENGINE_BUILDS[build], "ha_mysup.so")
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:16]


def cells_named(text):
    """The cells of `--cells`, in the order given: a server carries what
    one cell left into the next, and an order is how that is measured."""
    cells = []
    for item in text.split(","):
        workload, _, threads = item.partition(":")
        if workload not in plan.WORKLOADS or not threads.isdigit() \
                or int(threads) < 1:
            sys.exit(f"--cells: {item!r} is not workload:threads")
        cells.append((workload, int(threads)))
    return cells


def _by_table(cells):
    """The cells in runs that may share one start of the servers: each run
    ends with the first cell that writes."""
    groups = [[]]
    for cell in cells:
        groups[-1].append(cell)
        if plan.WORKLOADS[cell[0]]["writes"]:
            groups.append([])
    return [g for g in groups if g]


def _quiet(pids, most=5, every=0.2, share=0.05):
    """Waits until none of the servers does more than `share` of a CPU's
    work: what an engine puts off until after its turn is not to be done in
    the next one's. Not longer than `most` seconds."""
    end = time.monotonic() + most
    while True:
        a, t = [probes.proc_cpu_ns(p) for p in pids], time.monotonic()
        time.sleep(every)
        b, u = [probes.proc_cpu_ns(p) for p in pids], time.monotonic()
        if max(y - x for x, y in zip(a, b)) < share * (u - t) * 1e9:
            return True
        if u > end:
            return False


def check_turns(arms, cells, prof):
    """What can be measured by turns: two arms or more, and no profile."""
    if len(arms) < 2 or len(set(arms)) < len(arms):
        sys.exit("--turns: two arms or more, each once")
    if prof:
        sys.exit("--turns profiles nothing")


def main_run(args):
    cells = []
    for suite in args.suite.split(","):
        for cell in plan.SUITES[suite]:
            if cell not in cells:
                cells.append(cell)
    if args.cells:
        cells = cells_named(args.cells)
    if args.threads:
        want = {int(t) for t in args.threads.split(",")}
        cells = [c for c in cells if c[1] in want]
    if args.workloads:
        want = set(args.workloads.split(","))
        cells = [c for c in cells if c[0] in want]
    prof = [w for w in (args.profile.split(",") if args.profile else [])]
    for w in prof:
        if w not in plan.WORKLOADS:
            sys.exit(f"unknown workload {w}")
    arms = args.arms.split(",")
    for arm in arms:
        if arm not in plan.ARMS:
            sys.exit(f"unknown arm {arm}")
    if args.turns:
        check_turns(arms, cells, prof)
    run = Run(args.condition, args.workdir, args.out, args.reps, args.time,
              args.warmup, args.server, args.isolation)
    log(f"writing {run.path}")
    if args.turns:
        run.turns(arms, cells, args.turns, args.passes)
        run.floors("end")
        run.save(done=True)
        log(f"done: {run.path}")
        return
    run.doc["passes"] = args.passes
    run.profile_threads = args.profile_threads
    run.profile_keep = args.profile_keep
    writes = [c for c in cells if plan.WORKLOADS[c[0]]["writes"]]
    reads = [c for c in cells if c not in writes]
    for pass_no in range(args.passes):
        last = pass_no == args.passes - 1
        for arm in arms if reads or (prof and last) else ():
            run.measure(arm, reads, prof if last else (), pass_no)
        if writes:
            run.writes(arms, writes, pass_no)
    run.floors("end")
    run.save(done=True)
    log(f"done: {run.path}")
