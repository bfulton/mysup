#!/usr/bin/env python3
"""The scripts of scripts.txt on InnoDB and on MySup, step by step: every
answer the same, but for the differences the scripts name.

    python3 engine/tests/beside_innodb.py SOCKET [PART OF A NAME ...]

SOCKET is a running server's with MySup loaded. Many scripts run at once, each
in a database of its own and on both engines.
"""

import concurrent.futures
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from client import Gone, Session  # noqa: E402

LEVELS = {"RU": "READ UNCOMMITTED", "RC": "READ COMMITTED",
          "RR": "REPEATABLE READ"}
WAIT = {"InnoDB": "innodb_lock_wait_timeout",
        "MYSUP": "mysup_lock_wait_timeout"}
NEXT = ("SELECT AUTO_INCREMENT FROM information_schema.TABLES "
        "WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='n'")
# How long an answer may take before the session is said to wait.
GRACE = 0.4


def parse(path):
    """The scripts: (name, level, setup, steps), a step being (sessions,
    statement, what MySup answers instead)."""
    scripts, name = [], None
    with open(path) as f:
        lines = f.read().splitlines()
    for n, line in enumerate(lines, 1):
        if not line or line.startswith("# ") or line == "#":
            continue
        if line.startswith("## "):
            name, _, levels = line[3:].partition("|")
            setup, steps = [], []
            for level in levels.split() or ["RR"]:
                scripts.append((f"{name.strip()} [{level}]", level, setup,
                                steps))
            continue
        if line.startswith("+"):
            steps.append(("", line, None))
            continue
        who, colon, text = line.partition(": ")
        assert colon and name and len(who) < 6, f"{path}:{n}: {line}"
        text, _, instead = text.partition(" => ")
        parts = [p.strip().replace("\\;", ";")
                 for p in re.split(r"(?<!\\); ?", text) if p.strip()]
        assert not instead or len(who) == 1, f"{path}:{n}"
        for i, part in enumerate(parts):
            mine = instead if i == len(parts) - 1 else None
            if who == "0":
                setup.append(part)
            else:
                steps += [(s, part, mine or None) for s in who]
    return scripts


def run(socket, script, engine, db):
    """What every step was answered, or that it waits, and with it what those
    who waited were answered in the meantime."""
    _, level, setup, steps = script
    names = sorted({s for s, _, _ in steps if s})
    root = Session(socket)
    root.sql(f"CREATE OR REPLACE DATABASE {db}")
    sessions = {n: Session(socket, db, n) for n in names}
    fill = {"e": engine, "wait": WAIT[engine], "next": NEXT}
    fill.update({n: str(s.id) for n, s in sessions.items()})

    def filled(text):
        return re.sub(r"\{(\w+)\}", lambda m: fill[m[1]], text)

    first = Session(socket, db)
    for text in ["CREATE TABLE t(id INT PRIMARY KEY, k INT NOT NULL, v INT, "
                 "KEY(k)) ENGINE={e}",
                 "INSERT INTO t VALUES (1,10,1),(2,20,2),(3,30,3)"] + setup:
        first.sql(filled(text))
    first.close()
    for s in sessions.values():
        s.sql(f"SET SESSION TRANSACTION ISOLATION LEVEL {LEVELS[level]}")

    def answered(s):
        try:
            return repr(s.answer())
        except Gone:
            s.waits, s.gone = False, True
            return "gone"

    waiting, seen = [], []
    for who, text, _ in steps:
        now = []
        if text.startswith("+"):
            time.sleep(float(text[1:]))
        elif text == "\\quit":
            sessions.pop(who).close()
        elif sessions[who].waits:
            now.append("still waits")
        elif getattr(sessions[who], "gone", False):
            now.append("gone")
        else:
            s = sessions[who]
            s.send(filled(text))
            if s.ready(GRACE):
                now.append(answered(s))
            else:
                now.append("waits")
                waiting.append(who)
        end = time.monotonic() + GRACE
        for other in list(waiting):
            if other == who and now == ["waits"]:
                continue
            if sessions[other].ready(max(0, end - time.monotonic())):
                now.append(f"{other}: {answered(sessions[other])}")
                waiting.remove(other)
        seen.append("; ".join(now) or "-")
    for s in sessions.values():
        s.close()
    # Whatever was left open is undone; then the tables have to be whole.
    end = []
    tables = [r[0] for r in root.sql(f"SHOW FULL TABLES FROM {db} "
                                     "WHERE Table_type='BASE TABLE'")]
    for t in tables:
        rows = root.sql(f"SELECT * FROM {db}.{t} ORDER BY 1")
        check = root.sql(f"CHECK TABLE {db}.{t}")[-1][-1]
        end.append(f"{t}: {check} {rows}")
    root.sql(f"DROP DATABASE {db}")
    root.close()
    return seen, end


def compare(socket, number, script):
    """The lines to print about a script, and whether all is well."""
    name, _, _, steps = script
    try:
        theirs, their_end = run(socket, script, "InnoDB", f"i{number}")
        mine, my_end = run(socket, script, "MYSUP", f"m{number}")
    except Exception as e:  # noqa: BLE001: it is this script's result
        return [f"FAILED {name}: {type(e).__name__}: {e}"], False
    wrong = []
    for (who, text, instead), a, b in zip(steps, theirs, mine):
        if instead:
            instead = instead.partition(" ;; ")[0].strip()
            if b != instead:
                wrong.append(f"    {who}: {text}\n        MySup  {b}\n"
                             f"        expected {instead}")
            elif a == b:
                wrong.append(f"    {who}: {text}\n        both {a}: no "
                             "difference any more")
        elif a != b:
            wrong.append(f"    {who}: {text}\n        InnoDB {a}\n"
                         f"        MySup  {b}")
    differs = any(i for _, _, i in steps)
    for a, b in zip(their_end, my_end):
        if a != b and not differs or ": OK " not in b:
            wrong.append(f"    at the end\n        InnoDB {a}\n"
                         f"        MySup  {b}")
    if wrong:
        return [f"FAILED {name}"] + wrong, False
    return [f"ok     {name}"], True


def main(socket, parts=(), say=print):
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "scripts.txt")
    scripts = [s for s in parse(path)
               if not parts or any(p in s[0] for p in parts)]
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        jobs = [pool.submit(compare, socket, n, s)
                for n, s in enumerate(scripts)]
        for job in jobs:
            lines, ok = job.result()
            failed += not ok
            if not ok or parts:
                for line in lines:
                    say(line)
    say(f"{len(scripts) - failed} of {len(scripts)} scripts answer as they "
        "should")
    return failed


if __name__ == "__main__":
    sys.exit(1 if main(sys.argv[1], sys.argv[2:]) else 0)
