"""How long a server takes to come back from a kill, past memory.

    python3 bench/tools/recovery.py --server DIR [--rounds 2] [--seconds 150]
        ARM[/NAME[:setting=value;...]] ...

For each arm, in another order each round: the table the harness loaded, the
server held to the condition `limit`, oltp_update_index at four clients, and
SIGKILL in the middle of it after that many seconds. Then the page cache is
dropped and the server started. Timed: the start until the server answers,
the first read and the first update of the table, and ten seconds of the same
test. One server is up at a time. Settings named here take the place of the
arm's own, so an arm can be given twice under two names.
"""

import argparse
import os
import random
import re
import statistics
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                ".."))
from mysupbench import plan, run, sysbench  # noqa: E402
from mysupbench.server import drop_page_cache  # noqa: E402

TEST, CLIENTS = "oltp_update_index", 4


def by_second(text):
    return [float(x) for x in re.findall(r"tps: ([\d.]+)", text)]


def with_settings(cnf, settings):
    for name, value in settings:
        cnf = re.sub(rf"(?m)^{name}=.*\n", "", cnf) + f"{name}={value}\n"
    return cnf


def once(r, arm, settings, seconds, seed):
    """One kill and one return, and what was seen on the way."""
    inst, _load = r.prepare(arm)
    text = inst.cnf_text()
    with open(inst.cnf, "w") as f:
        f.write(with_settings(text, settings))
    innodb = plan.ARMS[arm]["engine"] == "innodb"
    try:
        r._start(inst, arm, restore=True)
        load = subprocess.Popen(
            r._cmd(inst, arm, TEST, CLIENTS, seconds + 60, seed),
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        time.sleep(seconds)
        if load.poll() is not None:
            sys.exit(f"{arm}: sysbench ended before the kill")
        waiting = int(inst.sql("SHOW GLOBAL STATUS LIKE "
                               "'Innodb_checkpoint_age'")[0][1]) \
            if innodb else None
        inst.kill()
        before = by_second(load.communicate()[0])
        inst.cgroup.destroy()
        drop_page_cache()
        times = []
        for step in (
                lambda: inst.start(limit=r.cond["limit"]),
                lambda: inst.sql("SELECT k FROM sbtest1 WHERE id=8000000",
                                 db="sbtest"),
                lambda: inst.sql("UPDATE sbtest1 SET k=k+1 WHERE id=8000001",
                                 db="sbtest")):
            t = time.monotonic()
            step()
            times.append(time.monotonic() - t)
        after = by_second(sysbench.run(
            r._cmd(inst, arm, TEST, CLIENTS, 10, seed + 1))[0])
        inst.stop()
        return times, statistics.mean(before[-20:]), waiting, after
    finally:
        inst.kill()
        inst.cgroup.destroy()
        with open(inst.cnf, "w") as f:
            f.write(text)
        inst.discard()


def main():
    p = argparse.ArgumentParser()
    p.add_argument("arms", nargs="+")
    p.add_argument("--server", required=True)
    p.add_argument("--workdir", default="/var/tmp/mysup-bench")
    p.add_argument("--rounds", type=int, default=2)
    p.add_argument("--seconds", type=int, default=150)
    args = p.parse_args()
    asked = []
    for a in args.arms:
        name, _, settings = a.partition(":")
        asked.append((name.split("/")[0], name, [
            s.split("=", 1) for s in settings.split(";") if s]))
    ups = {name: [] for _arm, name, _s in asked}
    with tempfile.TemporaryDirectory() as out:
        r = run.Run("limit", args.workdir, out, 1, 1, None, args.server)
        for n in range(args.rounds):
            for arm, name, settings in random.Random(n).sample(
                    asked, len(asked)):
                (up, read, wrote), before, waiting, after = once(
                    r, arm, settings, args.seconds, 5 + n)
                ups[name].append(up)
                log = "" if waiting is None else \
                    f", {waiting >> 20} MiB of log waiting"
                print(f"{n} {name}: {before:.0f} tps before the kill{log}; "
                      f"up after {up:.1f} s, first read {read:.2f} s, first "
                      f"update {wrote:.2f} s, then tps by second "
                      f"{[round(x) for x in after]}", flush=True)
    for name, v in ups.items():
        print(f"{name}: up after {', '.join(f'{x:.1f}' for x in v)} s")


if __name__ == "__main__":
    main()
