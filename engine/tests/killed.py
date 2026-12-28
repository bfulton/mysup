#!/usr/bin/env python3
"""Kill a server under load again and again, and hold what it comes back with
against what its clients had been told.

    python3 engine/tests/killed.py SERVER [PLUGIN] [ROUNDS] [SEED]

SERVER  a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN  where ha_mysup.so is, engine/build by default
ROUNDS  how often it is killed, 25 by default: about a minute

Each client knows the last thing it was told and the one thing it had asked
for when the server went. After each start:

- a transaction that was answered is there, whole; the one that was not is
  there whole or not at all, in every table and index it wrote;
- no AUTO_INCREMENT number that was handed out is handed out again;
- a table made, renamed or dropped is so in the server's dictionary and the
  engine's alike, or the name can be used again;
- CHECK TABLE finds nothing.

A killed process loses nothing that it wrote to a file, synced or not: what
only a sync keeps is the business of engine/core/power.
"""

import os
import random
import shutil
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
from client import Error, Gone, Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-killed"
MOVERS = 6
ACCOUNTS = 40
EACH = 1000     # what an account begins with
KEPT = 30       # rows of its log a mover keeps
# Errors in the log that are none. The second and the third are the server's own
# words, for InnoDB's tables too, where the kill met a CREATE or an ALTER TABLE
# between making a .frm and writing it: it goes on to remove the file.
KNOWN = ("error 123", "Incorrect information in file: './d/",
         "DDL_LOG: Got error 1033 when trying to execute action for entry")
BULK = 4000     # rows in one statement of the bulk loader

# What a statement may say while others are at work: try again.
AGAIN = (1213, 1205, 1020)


class Client(threading.Thread):
    """Does one step after another until the server is gone. `step` is given
    the session; what it was told, it keeps in itself."""

    def __init__(self, sock, dice):
        super().__init__(daemon=True)
        self.sock, self.dice, self.wrong = sock, dice, None

    def run(self):
        try:
            s = Session(self.sock, "d")
            while True:
                try:
                    self.step(s)
                except Error as e:
                    if e.code not in AGAIN:
                        raise
                    s.sql("ROLLBACK")
        except (Gone, OSError):
            pass
        except Exception as e:  # noqa: BLE001: told to the main thread
            self.wrong = f"{type(self).__name__}: {e!r}"


class Mover(Client):
    """Moves money between accounts, and keeps a log of it in a second table
    and the log's length in a third."""

    def __init__(self, sock, dice, who, told):
        super().__init__(sock, dice)
        self.who, self.told, self.asked = who, told, told

    def step(self, s):
        a, b = self.dice.sample(range(ACCOUNTS), 2)
        n, much = self.told + 1, self.dice.randrange(1, 50)
        s.sql("BEGIN")
        for account, by in ((a, -much), (b, much)):
            s.sql(f"UPDATE account SET held = held + {by}, k = k + 1 "
                  f"WHERE id = {account}")
        s.sql(f"INSERT INTO log VALUES ({self.who}, {n}, {n % 7}, {much})")
        if n > KEPT:
            s.sql(f"DELETE FROM log WHERE who = {self.who} AND n = {n - KEPT}")
        if self.dice.random() < 0.2:
            s.sql("SAVEPOINT p")
            s.sql(f"DELETE FROM log WHERE who = {self.who}")
            s.sql("ROLLBACK TO p")
        s.sql(f"UPDATE last SET n = {n} WHERE who = {self.who}")
        self.asked = n
        s.sql("COMMIT")
        self.told = n

    def look(self, s):
        n = int(s.sql(f"SELECT n FROM last WHERE who = {self.who}")[0][0])
        if n not in (self.told, self.asked):
            return f"mover {self.who} was told {self.told}, asked for " \
                   f"{self.asked}, and finds {n}"
        want = [[str(i)] for i in range(max(1, n - KEPT + 1), n + 1)]
        for index in ("PRIMARY", "k"):
            got = s.sql(f"SELECT n FROM log FORCE INDEX ({index}) WHERE "
                        f"who = {self.who} AND k >= 0 ORDER BY n")
            if got != want:
                return f"mover {self.who}'s log by {index}, at {n}: {got}"
        self.told = self.asked = n
        return None


class Counter(Client):
    """Inserts rows that the server numbers."""

    def __init__(self, sock, dice, told):
        super().__init__(sock, dice)
        self.told = told

    def step(self, s):
        rows = self.dice.randrange(1, 4)
        a = s.ask("INSERT INTO numbered (v) VALUES "
                  + ", ".join(["(1)"] * rows))
        if a.error:
            raise a.error
        self.told = a.last_id + rows - 1
        if self.dice.random() < 0.1:
            s.sql(f"DELETE FROM numbered WHERE id > {self.told - 2}")

    def look(self, s):
        s.sql("DELETE FROM numbered WHERE v = 2")
        a = s.ask("INSERT INTO numbered (v) VALUES (2)")
        if a.error or a.last_id <= self.told:
            return f"number {self.told} was handed out, and then {a} " \
                   f"{a.last_id}"
        self.told = a.last_id
        return None


class Loader(Client):
    """Writes and changes and deletes many rows a statement."""

    def __init__(self, sock, dice):
        super().__init__(sock, dice)
        self.told = self.asked = {}

    def ask(self, s, sql, then):
        self.asked = then
        s.sql(sql)
        self.told = then

    def step(self, s):
        n = self.dice.randrange(6)
        part = f"id BETWEEN {n * BULK + 1} AND {(n + 1) * BULK}"
        if n not in self.told:
            self.ask(s, f"INSERT INTO bulk SELECT seq + {n * BULK}, 1, 'x' "
                        f"FROM seq_1_to_{BULK}", {**self.told, n: 1})
        elif self.dice.random() < 0.6:
            self.ask(s, "UPDATE bulk SET k = k + 1, c = REPEAT(k, 20) WHERE "
                     + part, {**self.told, n: self.told[n] + 1})
        else:
            self.ask(s, f"DELETE FROM bulk WHERE {part}",
                     {m: k for m, k in self.told.items() if m != n})

    def look(self, s):
        rows = s.sql(f"SELECT (id - 1) DIV {BULK}, MIN(k), MAX(k), COUNT(*) "
                     "FROM bulk GROUP BY 1")
        if any(r[1] != r[2] or r[3] != str(BULK) for r in rows):
            return f"a part of a statement: {rows}"
        got = {int(r[0]): int(r[1]) for r in rows}
        if got not in (self.told, self.asked):
            return f"the loader was told {self.told}, asked for " \
                   f"{self.asked}, and finds {got}"
        self.told = self.asked = got
        return None


class Definer(Client):
    """Makes, renames and drops tables."""

    def __init__(self, sock, dice):
        super().__init__(sock, dice)
        self.told, self.asked = {}, {}

    def ask(self, s, sql, then):
        self.asked = then
        s.sql(sql)
        self.told = then

    def step(self, s):
        name = f"t{self.dice.randrange(4)}"
        if name not in self.told:
            rows = self.dice.randrange(1, 300)
            self.ask(s, f"CREATE TABLE {name} (id INT PRIMARY KEY, k INT NOT "
                        "NULL, KEY (k)) ENGINE=MYSUP AS SELECT seq id, seq % 9 k "
                        f"FROM seq_1_to_{rows}", {**self.told, name: rows})
            return
        rest = {t: n for t, n in self.told.items() if t != name}
        way = self.dice.randrange(4)
        if way == 0:
            self.ask(s, f"DROP TABLE {name}", rest)
        elif way == 1:
            self.ask(s, f"TRUNCATE TABLE {name}", {**rest, name: 0})
        elif way == 2:
            what = self.dice.choice(("ADD KEY IF NOT EXISTS kk (k, id)",
                                     "DROP KEY IF EXISTS kk", "FORCE"))
            how = self.dice.choice(("COPY", "DEFAULT"))
            self.ask(s, f"ALTER TABLE {name} {what}, ALGORITHM={how}",
                     self.told)
        else:
            to = f"t{self.dice.randrange(4)}"
            if to not in self.told:
                self.ask(s, f"RENAME TABLE {name} TO {to}",
                         {**rest, to: self.told[name]})

    def look(self, s):
        found, broken = {}, []
        for name in ("t0", "t1", "t2", "t3"):
            a = s.ask(f"SELECT COUNT(*) FROM {name}")
            if a.error and a.error.code != 1146:
                broken.append((name, a.error.code, a.error.text))
            elif not a.error:
                found[name] = int(a.rows[0][0])
        same = [t for t in ("t0", "t1", "t2", "t3")
                if self.told.get(t) == self.asked.get(t)]
        for t in same:
            if found.get(t) != self.told.get(t):
                return f"table {t} was {self.told.get(t)} and is {found.get(t)}"
        for t, rows in found.items():
            if rows not in (self.told.get(t), self.asked.get(t)):
                return f"table {t} has {rows} rows; told {self.told}, asked " \
                       f"for {self.asked}"
        if any(b[0] in same for b in broken):
            return f"a table that nobody touched is broken: {broken}"
        # Whatever a statement that was cut off left, its names can be used.
        for t in ("t0", "t1", "t2", "t3"):
            if t not in same:
                s.sql(f"DROP TABLE IF EXISTS {t}")
                s.sql(f"CREATE TABLE {t} (id INT PRIMARY KEY) ENGINE=MYSUP")
                s.sql(f"DROP TABLE {t}")
                found.pop(t, None)
        self.told = self.asked = found
        return None


def make(s):
    s.sql("CREATE DATABASE d")
    s.sql("USE d")
    for sql in (
            "CREATE TABLE account (id INT PRIMARY KEY, k INT NOT NULL, held INT "
            "NOT NULL, KEY (k)) ENGINE=MYSUP",
            "INSERT INTO account SELECT seq - 1, 0, "
            f"{EACH} FROM seq_1_to_{ACCOUNTS}",
            "CREATE TABLE log (who INT NOT NULL, n INT NOT NULL, k INT NOT NULL, "
            "much INT, PRIMARY KEY (who, n), KEY k (k)) ENGINE=MYSUP",
            "CREATE TABLE last (who INT PRIMARY KEY, n INT) ENGINE=MYSUP",
            f"INSERT INTO last SELECT seq - 1, 0 FROM seq_1_to_{MOVERS}",
            "CREATE TABLE numbered (id INT AUTO_INCREMENT PRIMARY KEY, v INT) "
            "ENGINE=MYSUP",
            "CREATE TABLE bulk (id INT PRIMARY KEY, k INT NOT NULL, c CHAR(200), "
            "KEY (k)) ENGINE=MYSUP"):
        s.sql(sql)


def look(s, clients):
    """What is wrong with the store, or None."""
    held = s.sql("SELECT SUM(held), COUNT(*) FROM account")
    if held != [[str(EACH * ACCOUNTS), str(ACCOUNTS)]]:
        return f"the accounts hold {held}"
    tables = [r[0] for r in s.sql("SHOW TABLES")]
    checked = s.sql("CHECK TABLE " + ", ".join(tables))
    if any(r[-1] != "OK" for r in checked):
        return f"CHECK TABLE: {[r for r in checked if r[-1] != 'OK']}"
    for c in clients:
        wrong = c.look(s)
        if wrong:
            return wrong
    return None


def main():
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else
                             os.path.join(HERE, "..", "build"))
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 25
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else random.randrange(10**6)
    dice = random.Random(seed)
    print(f"seed {seed}")
    shutil.rmtree(WORK, ignore_errors=True)
    inst = Instance(Flavor(server), WORK, "engine-killed")
    inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                    ("plugin_maturity", "experimental"),
                    ("plugin-load-add", "ha_mysup.so")])
    inst.init()
    inst.start()
    clients, began, moved = [], time.monotonic(), 0
    try:
        make(Session(inst.sock))
        for r in range(rounds):
            def new(kind, *more):
                return kind(inst.sock, random.Random(dice.random()), *more)
            old = clients or [None] * (MOVERS + 3)
            told = [getattr(c, "told", 0) for c in old]
            clients = [new(Mover, i, told[i]) for i in range(MOVERS)]
            clients += [new(Counter, told[MOVERS]), new(Loader), new(Definer)]
            for c, was in zip(clients[-2:], old[-2:]):
                c.told = c.asked = was.told if was else {}
            before = sum(told[:MOVERS])
            for c in clients:
                c.start()
            time.sleep(dice.choice((0.05, 0.3, 0.8, 1.5)) * (0.5 + dice.random()))
            inst.kill()
            for c in clients:
                c.join(30)
                if c.is_alive() or c.wrong:
                    sys.exit(f"round {r}: {c.wrong or 'a client that hangs'}")
            inst.start()
            wrong = look(Session(inst.sock, "d"), clients)
            if wrong:
                sys.exit(f"round {r}, seed {seed}: {wrong}")
            moved += sum(c.told for c in clients[:MOVERS]) - before
    finally:
        inst.stop() if sys.exc_info()[0] is None else inst.kill()
        inst.cgroup.destroy()
    with open(inst.errlog, errors="replace") as f:
        bad = [line for line in f if "[ERROR]" in line and
               not any(known in line for known in KNOWN)]
    print(f"killed {rounds} times in {time.monotonic() - began:.0f} s, over "
          f"{moved} transfers: all that was told is there")
    if bad:
        sys.exit("in the server's log: " + "".join(bad[:5]))


if __name__ == "__main__":
    main()
