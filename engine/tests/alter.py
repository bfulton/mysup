#!/usr/bin/env python3
"""ALTER TABLE: the same as InnoDB's, beside others who write, and cut short.

    python3 engine/tests/alter.py SERVER [PLUGIN] [SECONDS] [SEED] [PART ...]
    python3 engine/tests/alter.py points DEBUG_SERVER DEBUG_PLUGIN

SERVER   a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN   where ha_mysup.so is, engine/build by default
SECONDS  60 by default, a third for each part
PART     twins, load, killed: all by default

twins   A table in InnoDB and one in MySup are altered in the same random way and
        written to between, and are the same after each step, by every index. What
        MySup is said to do without a copy (docs/m4.md) it has to do so.
load    One session alters a table again and again. Others move something from row
        to row, in transactions of every kind, and it stays as much as it was. How
        long they were held up is printed.
killed  The same, and the server is killed in the middle. What it comes back with is
        the table as it was before the ALTER or as it is after it.
points  The debug server is stopped dead at each step of an ALTER that it has a name
        for. Each time MySup's table is what InnoDB's is, and the binary log has the
        ALTER where the table does.
"""

import datetime
import glob
import os
import random
import re
import shutil
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
from client import Error, Gone, Session, until  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-alter"
# "not supported for this operation": the server would have to copy.
COPIES = (1845, 1846)
INTEGERS = {"TINYINT": 8, "SMALLINT": 16, "MEDIUMINT": 24, "INT": 32,
            "BIGINT": 64}


# -- twins ------------------------------------------------------------------

class Column:
    """A column's definition, and values for it."""

    def __init__(self, dice, name, key=False):
        self.name, self.more = name, 0
        self.kind = dice.choice(list(INTEGERS) if key or dice.random() < 0.4 else (
            "VARCHAR", "VARCHAR", "CHAR", "DATE", "DATETIME", "DECIMAL", "ENUM",
            "SET", "DOUBLE", "BIT", "YEAR", "BINARY", "TIME"))
        self.unsigned = dice.random() < 0.5
        self.size = dice.choice((1, 3, 20, 63, 64, 100, 300))
        self.charset = dice.choice(("utf8mb4", "latin1"))
        self.null = not key and dice.random() < 0.6
        self.default = None
        if dice.random() < 0.6 or self.kind in ("DATE", "DATETIME"):
            self.default = self.value(dice, null=False)

    def members(self):
        return "'a','b'" + "".join(f",'m{i}'" for i in range(self.more))

    def type(self):
        if self.kind in INTEGERS:
            return self.kind + (" UNSIGNED" if self.unsigned else "")
        return {"VARCHAR": f"VARCHAR({self.size}) CHARACTER SET {self.charset}",
                "CHAR": f"CHAR({min(self.size, 60)}) CHARACTER SET "
                        f"{self.charset}",
                "DATETIME": "DATETIME(3)", "DECIMAL": "DECIMAL(12,3)",
                "ENUM": f"ENUM({self.members()})",
                "SET": f"SET({self.members()})", "BIT": "BIT(11)",
                "BINARY": "BINARY(4)", "TIME": "TIME(2)"}.get(
                    self.kind, self.kind)

    def value(self, dice, null=True):
        if null and self.null and dice.random() < 0.3:
            return "NULL"
        kind = self.kind
        if kind in INTEGERS:
            bits = INTEGERS[kind] - (not self.unsigned)
            low = 0 if self.unsigned else -(1 << bits)
            return str(dice.choice((low, (1 << bits) - 1, 0, 1,
                                    dice.randrange(100))))
        if kind in ("VARCHAR", "CHAR"):
            n = dice.choice((0, 1, min(self.size, 60)))
            return "'" + "".join(dice.choice("abcxyz ") for _ in range(n)) + "'"
        return {"DATE": lambda: f"'20{dice.randrange(10, 40)}-02-03'",
                "DATETIME": lambda: f"'2020-01-01 10:00:{dice.randrange(10, 60)}"
                                    ".125'",
                "DECIMAL": lambda: f"{dice.randrange(-10**6, 10**6)}.375",
                "ENUM": lambda: dice.choice(self.members().split(",")),
                "SET": lambda: "'" + self.members().replace("'", "") + "'",
                "DOUBLE": lambda: f"{dice.randrange(1000)}.5",
                "BIT": lambda: f"b'{dice.randrange(1 << 11):b}'",
                "YEAR": lambda: str(dice.randrange(1950, 2100)),
                "BINARY": lambda: f"x'{dice.randrange(1 << 32):08x}'",
                "TIME": lambda: f"'{dice.randrange(10, 23)}:10:20.25'"}[kind]()

    def define(self):
        return (self.type() + (" NULL" if self.null else " NOT NULL")
                + (f" DEFAULT {self.default}" if self.default else ""))


class Twins:
    """One table in both engines."""

    def __init__(self, s, dice):
        self.s, self.dice, self.names = s, dice, 0
        self.numbered = dice.random() < 0.5
        self.columns = [Column(dice, self.name("c"), i < 2)
                        for i in range(dice.randrange(2, 9))]
        self.indexes, self.checks = {}, {}
        lines = ["id INT NOT NULL" + (" AUTO_INCREMENT" if self.numbered else "")]
        lines += [f"{c.name} {c.define()}" for c in self.columns] + [
            "PRIMARY KEY (id)"]
        for _ in range(dice.randrange(3)):
            name, columns = self.name("i"), self.key()
            self.indexes[name] = columns
            lines.append(f"KEY {name} ({', '.join(columns)})")
        for t, engine in (("ti", "InnoDB"), ("tm", "MYSUP")):
            s.sql(f"DROP TABLE IF EXISTS {t}")
            s.sql(f"CREATE TABLE {t} ({', '.join(lines)}) ENGINE={engine} "
                  "DEFAULT CHARSET=utf8mb4")
        self.steps, self.log = 0, []

    def name(self, of):
        self.names += 1
        return f"{of}{self.names}"

    def key(self):
        """Columns an index can have, or None."""
        can = [c.name for c in self.columns if c.kind in INTEGERS and not c.null]
        if not can:
            return None
        return self.dice.sample(can, self.dice.randrange(1, min(len(can), 3) + 1))

    def write(self):
        """The same changes to both."""
        dice = self.dice
        for _ in range(dice.randrange(1, 6)):
            way = dice.randrange(6)
            some = f"id % {dice.randrange(2, 5)} = 0 AND id < {10**6}"
            c = dice.choice(self.columns)
            if way < 4:
                names = [c.name for c in self.columns if dice.random() < 0.8
                         or not c.default]
                rows = []
                for _ in range(dice.randrange(1, 30)):
                    value = {c.name: c.value(dice) for c in self.columns}
                    rows.append("(" + ", ".join(
                        [str(dice.randrange(1, 400))]
                        + [value[n] for n in names]) + ")")
                q = ("INSERT IGNORE INTO {t} (" + ", ".join(["id"] + names)
                     + ") VALUES " + ", ".join(rows))
            elif way == 4:
                q = f"UPDATE IGNORE {{t}} SET {c.name} = {c.value(dice)} WHERE {some}"
            else:
                q = f"DELETE FROM {{t}} WHERE {some} AND id % 3 = 0"
            self.both(q)
        if self.numbered and dice.random() < 0.3:
            must = [c for c in self.columns if not c.default and not c.null]
            self.both("INSERT INTO {t} (" + ", ".join(c.name for c in must)
                      + ") VALUES (" + ", ".join(c.value(dice, null=False)
                                                 for c in must) + ")")

    def both(self, q):
        a, b = (self.s.ask(q.format(t=t)) for t in ("ti", "tm"))
        self.log.append(q.format(t="tm"))
        if (repr(a), a.last_id) != (repr(b), b.last_id):
            raise AssertionError(f"InnoDB answers {a} {a.last_id}, MySup {b} "
                                 f"{b.last_id} {b.error or ''}: {q}")
        return a

    def clause(self, used):
        """Something to alter: its words, whether it takes a copy, and what to do
        to this idea of the table once it is done."""
        dice, columns = self.dice, self.columns
        free = [c for c in columns if c.name not in used]
        in_index = {n for i in self.indexes.values() for n in i}
        way = dice.randrange(17)
        if way < 4:
            c = Column(dice, self.name("c"))
            copy = False
            at = dice.randrange(len(columns) + 1)
            where = (" FIRST" if at == 0 else f" AFTER {columns[at - 1].name}")
            if at and columns[at - 1].name in used:
                where, at = "", len(columns)
            elif at == 0 and dice.random() < 0.5:
                where = " AFTER id"
            elif at == len(columns) and dice.random() < 0.7:
                where = ""
            words = f"ADD COLUMN {c.name} {c.define()}"
            if c.kind == "BIGINT" and not c.unsigned and dice.random() < 0.3:
                # One value for all rows, and one for each.
                expression, copy = dice.choice((("(1 + 2 * 3)", False),
                                                ("(LENGTH(USER()))", False),
                                                ("(id + 1)", True)))
                words = f"ADD COLUMN {c.name} BIGINT DEFAULT {expression}"
                c.null, c.default = True, expression

            def done():
                columns.insert(at, c)
            return words + where, copy, done, [c.name]
        if way == 4 and len(free) > 2:
            c = dice.choice(free)
            if c.name in in_index and dice.random() < 0.7:
                return None
            # An index of nothing else goes with it.

            def done():
                columns.remove(c)
                for name, of in list(self.indexes.items()):
                    rest = [n for n in of if n != c.name]
                    self.indexes[name] = rest
                    if not rest:
                        del self.indexes[name]
            if any(c.name in q for q in self.checks.values()):
                return None
            return f"DROP COLUMN {c.name}", False, done, [c.name]
        if way in (5, 6, 7) and free:
            c = dice.choice(free)
            new = Column(random.Random(0), c.name)
            new.__dict__.update(c.__dict__)
            copy = False
            what = dice.randrange(5)
            if what == 0 and c.name not in in_index:
                new.null, copy = not c.null, c.null
            elif what == 1 and c.kind in ("VARCHAR", "CHAR"):
                new.size = c.size + dice.choice((1, 10, 200))
            elif what == 2 and c.kind in ("ENUM", "SET"):
                new.more = c.more + 1
                copy = c.more + 2 == 8 and c.kind == "SET"
            elif what >= 2 and c.kind in INTEGERS:
                # Any other. Where values do not fit, both engines are asked to copy,
                # and both refuse.
                new.kind = dice.choice(list(INTEGERS))
                new.unsigned = dice.random() < 0.5
                wider = INTEGERS[new.kind] - INTEGERS[c.kind]
                copy = not (wider > 0 and (c.unsigned or not new.unsigned)
                            or wider == 0 and c.unsigned == new.unsigned)
                if new.default:
                    new.default = new.value(dice, null=False)
            else:
                new.default = new.value(dice, null=False)
            where = dice.choice(("", "", " FIRST"))

            def done():
                at = 0 if where else columns.index(c)
                columns.remove(c)
                columns.insert(at, new)
            return (f"MODIFY COLUMN {c.name} {new.define()}{where}", copy, done,
                    [c.name])
        if way == 8 and free:
            c = dice.choice(free)
            name = self.name("c")
            if any(c.name in q for q in self.checks.values()):
                return None

            def done():
                for of in self.indexes.values():
                    of[:] = [name if n == c.name else n for n in of]
                c.name = name
            return (f"RENAME COLUMN {c.name} TO {name}", bool(self.checks), done,
                    [c.name, name])
        if way in (9, 10, 11) and len(self.indexes) < 8:
            columns = self.key()
            if not columns or set(columns) & used:
                return None
            name = self.name("i")

            def done():
                self.indexes[name] = columns
            return f"ADD KEY {name} ({', '.join(columns)})", False, done, columns
        if way == 12 and self.indexes:
            name = dice.choice(list(self.indexes))
            if set(self.indexes[name]) & used or name in used:
                return None
            if dice.random() < 0.5:
                return (f"DROP KEY {name}", False,
                        lambda: self.indexes.pop(name), [name])
            to = self.name("i")

            def done():
                self.indexes[to] = self.indexes.pop(name)
            return f"RENAME KEY {name} TO {to}", False, done, [name]
        if way == 13:
            return dice.choice((
                (f"COMMENT 'the {self.steps}th'", False),
                ("ROW_FORMAT=DYNAMIC", False), ("ROW_FORMAT=COMPACT", False),
                ("FORCE", True))) + (lambda: None, [])
        if way == 14 and self.numbered:
            n = dice.choice((0, 5, 500, 5000))
            return f"AUTO_INCREMENT={n}", False, lambda: None, []
        if way == 15:
            can = [c.name for c in free if c.kind in INTEGERS]
            if self.checks and dice.random() < 0.6:
                name = dice.choice(list(self.checks))
                return (f"DROP CONSTRAINT {name}", False,
                        lambda: self.checks.pop(name), [name])
            if not can:
                return None
            name = self.name("k")
            c = dice.choice(can)
            words = f"{c} <> {dice.choice((1, 77, 10**7))}"

            def done():
                self.checks[name] = words
            return (f"ADD CONSTRAINT {name} CHECK ({words})", True, done,
                    [c, name])
        if way == 16 and free:
            c = dice.choice(free)
            default = c.value(dice, null=False)

            def done():
                c.default = default
            return (f"ALTER COLUMN {c.name} SET DEFAULT {default}", False, done,
                    [c.name])
        return None

    def alter(self):
        dice = self.dice
        clauses, used = [], set()
        for _ in range(dice.choice((1, 1, 1, 2, 3, 4))):
            one = self.clause(used)
            if one and not used & set(one[3]):
                clauses.append(one)
                used |= set(one[3])
        if not clauses:
            return None
        words = ", ".join(c[0] for c in clauses)
        self.steps += 1
        copy = any(c[1] for c in clauses)
        # A rename beside a CHECK, whichever came first.
        if "RENAME COLUMN" in words and "CHECK" in words:
            copy = True
        locked = dice.random() < 0.1
        if locked:
            self.s.sql("LOCK TABLES ti WRITE, tm WRITE")
        a = self.s.ask(f"ALTER TABLE ti {words}, ALGORITHM="
                       + ("COPY" if copy else "DEFAULT"))
        q = f"ALTER TABLE tm {words}"
        self.log.append(q)
        b = self.s.ask(q + (", ALGORITHM=COPY" if copy else
                            ", ALGORITHM=NOCOPY, LOCK=NONE"))
        if locked:
            self.s.sql("UNLOCK TABLES")
        if b.error and b.error.code in COPIES:
            raise AssertionError(f"a copy: {b.error}: {q}")
        # How many rows were copied is each engine's own affair.
        if bool(a.error) != bool(b.error) or a.error and repr(a) != repr(b):
            raise AssertionError(f"InnoDB answers {a} {a.error or ''}, MySup "
                                 f"{b} {b.error or ''}: {q}")
        if not a.error:
            for c in clauses:
                c[2]()
        return copy

    def compare(self):
        def shown(t):
            text = self.s.sql(f"SHOW CREATE TABLE {t}")[0][1]
            text = text.replace(f"`{t}`", "`t`", 1)
            return re.sub(r"ENGINE=\w+", "", text)
        a, b = shown("ti"), shown("tm")
        if a != b:
            raise AssertionError(f"definitions:\n{a}\n{b}")
        queries = ["SELECT * FROM {t} FORCE INDEX (PRIMARY) ORDER BY id"]
        for name, of in self.indexes.items():
            all_ = " AND ".join(f"{c} IS NOT NULL" for c in of)
            queries.append(
                f"SELECT {', '.join(of)}, id FROM {{t}} FORCE INDEX ({name}) "
                f"WHERE {all_} ORDER BY {', '.join(of)}, id")
            queries.append(f"SELECT * FROM {{t}} FORCE INDEX ({name}) WHERE "
                           f"{of[0]} BETWEEN 0 AND 50 ORDER BY id")
        for q in queries:
            a, b = (self.s.ask(q.format(t=t)) for t in ("ti", "tm"))
            if a.error or b.error or a.rows != b.rows:
                raise AssertionError(f"{q}: {a.error} {b.error} "
                                     f"{len(a.rows or [])} rows, "
                                     f"{len(b.rows or [])}: "
                                     + str([(x, y) for x, y in zip(
                                         a.rows or [], b.rows or [])
                                         if x != y][:2]))
        if self.dice.random() < 0.3:
            found = self.s.sql("CHECK TABLE tm")
            if found[-1][-1] != "OK":
                raise AssertionError(f"CHECK TABLE: {found}")


def twins(inst, seconds, seed):
    end = time.monotonic() + seconds
    lock, told = threading.Lock(), {"tables": 0, "alters": 0, "copies": 0}
    wrong = []

    def client(who):
        s = Session(inst.sock)
        s.sql(f"CREATE DATABASE w{who}")
        s.sql(f"USE w{who}")
        turn = 0
        while time.monotonic() < end and not wrong:
            turn += 1
            dice = random.Random(f"{seed} {who} {turn}")
            two = Twins(s, dice)
            try:
                two.write()
                for _ in range(dice.choice((5, 20, 60))):
                    copied = two.alter()
                    if copied is None:
                        continue
                    if dice.random() < 0.7:
                        two.write()
                    two.compare()
                    with lock:
                        told["alters"] += 1
                        told["copies"] += copied
                    if time.monotonic() > end or wrong:
                        break
            except (AssertionError, Error) as e:
                wrong.append(f"client {who}, table {turn}: {e}\n  "
                             + "\n  ".join(x[:300] for x in two.log[-8:]))
                return
            with lock:
                told["tables"] += 1
    run_all([lambda who=who: client(who) for who in range(3)], wrong)
    return wrong, ", ".join(f"{n} {k}" for k, n in told.items())


def run_all(them, wrong):
    def one(what):
        try:
            what()
        except Exception as e:  # noqa: BLE001: told below
            wrong.append(repr(e))
    threads = [threading.Thread(target=one, args=(t,)) for t in them]
    for t in threads:
        t.start()
    for t in threads:
        t.join()


# -- beside others ----------------------------------------------------------

ROWS, EACH = 3000, 100
AGAIN = (1213, 1205, 1020, 1412)


def make(s, rows=ROWS):
    s.sql("DROP TABLE IF EXISTS busy")
    s.sql("CREATE TABLE busy (id INT PRIMARY KEY, k INT NOT NULL, held INT NOT "
          "NULL, note VARCHAR(20), KEY k (k)) ENGINE=MYSUP")
    s.sql(f"INSERT INTO busy SELECT seq, seq % 50, {EACH}, 'x' "
          f"FROM seq_1_to_{rows}")


class Beside:
    """Those who use the table meanwhile."""

    def __init__(self, inst, dice, rows=ROWS):
        self.inst, self.rows = inst, rows
        self.stop, self.wrong = threading.Event(), []
        self.done, self.longest, self.looked = 0, 0.0, 0
        seeds = [dice.random() for _ in range(5)]
        self.threads = [threading.Thread(target=self.run, args=(f, seed),
                                         daemon=True)
                        for f, seed in zip([self.move] * 3 + [self.look] * 2,
                                           seeds)]
        for t in self.threads:
            t.start()

    def run(self, step, seed):
        dice = random.Random(seed)
        try:
            s = Session(self.inst.sock, "d")
            s.sql("SET innodb_lock_wait_timeout = 50")
            while not self.stop.is_set():
                try:
                    s = step(s, dice) or s
                except Error as e:
                    if e.code not in AGAIN:
                        raise
                    s.sql("ROLLBACK")
        except (Gone, OSError):
            pass
        except Exception as e:  # noqa: BLE001: told by whoever asks
            self.wrong.append(repr(e))

    def end(self):
        self.stop.set()
        for t in self.threads:
            t.join(60)
            if t.is_alive():
                self.wrong.append("a client that hangs")

    def move(self, s, dice):
        """Something from one row to another, their places in the indexes with
        it."""
        a, b = dice.sample(range(1, self.rows + 1), 2)
        much = dice.randrange(1, 9)
        began = time.monotonic()
        name = None
        if dice.random() < 0.2:
            name = f"'{dice.randrange(1 << 60):x}'"
            s.sql(f"XA START {name}")
        else:
            s.sql("BEGIN")
        for row, by in ((a, -much), (b, much)):
            s.sql(f"UPDATE busy SET held = held + {by}, "
                  f"k = {dice.randrange(50)} WHERE id = {row}")
        if dice.random() < 0.2:
            # Out and in again.
            row = s.sql(f"SELECT k, held FROM busy WHERE id = {a}")[0]
            s.sql(f"DELETE FROM busy WHERE id = {a}")
            s.sql(f"INSERT INTO busy (id, k, held, note) VALUES ({a}, {row[0]}, "
                  f"{row[1]}, 'again')")
        if name:
            s.sql(f"XA END {name}")
            s.sql(f"XA PREPARE {name}")
            if dice.random() < 0.3:
                # Its session goes, and somebody else decides.
                s.close()
                s = Session(self.inst.sock, "d")
                while True:
                    a = s.ask(f"XA COMMIT {name}")
                    if not a.error:
                        break
                    if a.error.code != 1397:
                        raise a.error
            else:
                s.sql(f"XA COMMIT {name}")
        else:
            s.sql(dice.choice(("COMMIT", "COMMIT", "COMMIT", "ROLLBACK")))
        self.longest = max(self.longest, time.monotonic() - began)
        self.done += 1
        return s

    def look(self, s, dice):
        """The sum, by whichever index there is, in views old and new."""
        s.sql("BEGIN")
        for _ in range(dice.randrange(1, 4)):
            index = dice.choice(("PRIMARY", "k", "i1", "i2"))
            a = s.ask(f"SELECT SUM(held), COUNT(*) FROM busy FORCE INDEX "
                      f"({index}) WHERE k >= 0 AND held > -100000000")
            if a.error:
                # Not there now, or newer than the view.
                if a.error.code == 1176:
                    continue
                raise a.error
            if a.rows != [[str(EACH * self.rows), str(self.rows)]]:
                self.wrong.append(f"by {index}: {a}")
                self.stop.set()
            self.looked += 1
        s.sql("COMMIT")


def alters(dice, note):
    """What to do to the table, one after another, for ever. `note` has how long
    the column of that name is."""
    columns, n, indexes = [], 0, set()
    while True:
        way = dice.randrange(7)
        if way < 2:
            i = dice.choice(("i1", "i2"))
            if i in indexes:
                indexes.remove(i)
                yield f"DROP KEY {i}"
            else:
                indexes.add(i)
                yield f"ADD KEY {i} ({'held, k' if i == 'i1' else 'k, held'})"
        elif way == 2 or not columns:
            n += 1
            columns.append(f"c{n}")
            yield (f"ADD COLUMN c{n} "
                   + dice.choice(("INT NOT NULL DEFAULT 7", "VARCHAR(9)",
                                  "DATETIME DEFAULT NOW()", "CHAR(5) DEFAULT "
                                  "'x'")) + dice.choice(("", " FIRST",
                                                         " AFTER k")))
        elif way == 3:
            c = columns.pop(dice.randrange(len(columns)))
            yield f"DROP COLUMN {c}"
        elif way == 4:
            yield f"COMMENT 'as of {n}'"
        elif way == 5:
            # It is in indexes, and they are made again beside the old ones. Asked
            # for a second time it is nothing.
            yield "MODIFY k BIGINT NOT NULL"
        else:
            note[0] += dice.randrange(1, 40)
            yield f"MODIFY note VARCHAR({note[0]})"


def busy_table(s, rows=ROWS):
    """What is wrong with it, or None."""
    for index in [r[0] for r in s.sql(
            "SELECT DISTINCT INDEX_NAME FROM information_schema.STATISTICS "
            "WHERE TABLE_SCHEMA = 'd' AND TABLE_NAME = 'busy'")]:
        got = s.sql(f"SELECT SUM(held), COUNT(*) FROM busy FORCE INDEX ({index}) "
                    "WHERE k >= 0 AND held > -100000000")
        if got != [[str(EACH * rows), str(rows)]]:
            return f"by {index}: {got}"
    found = s.sql("CHECK TABLE busy")
    return None if found[-1][-1] == "OK" else str(found)


def load(inst, seconds, seed):
    dice = random.Random(f"load {seed}")
    s = Session(inst.sock)
    s.sql("CREATE DATABASE IF NOT EXISTS d")
    s.sql("USE d")
    made, slowest, wrong = 0, 0.0, []
    end = time.monotonic() + seconds
    while time.monotonic() < end and not wrong:
        make(s)
        beside = Beside(inst, dice)
        for q in alters(dice, [20]):
            began = time.monotonic()
            a = s.ask(f"ALTER TABLE busy {q}, ALGORITHM=NOCOPY, LOCK=NONE")
            if a.error and a.error.code in COPIES:
                # After so many forms of its rows a copy is due.
                a = s.ask("ALTER TABLE busy FORCE")
                if a.error and a.error.code not in AGAIN:
                    raise a.error
                break
            if a.error:
                wrong.append(f"{q}: {a.error}")
            slowest = max(slowest, time.monotonic() - began)
            made += 1
            if time.monotonic() > end or beside.wrong or wrong:
                break
            time.sleep(dice.random() * 0.02)
        beside.end()
        wrong += beside.wrong
        if not wrong:
            wrong += filter(None, [busy_table(s)])
        done = beside.done, beside.looked, beside.longest
    return wrong, (f"{made} ALTERs, the longest {slowest:.2f} s; the last table "
                   f"had {done[0]} transactions beside it and {done[1]} sums, and "
                   f"the longest transaction took {done[2]:.2f} s")


def killed(inst, seconds, seed):
    dice = random.Random(f"killed {seed}")
    s = Session(inst.sock)
    s.sql("CREATE DATABASE IF NOT EXISTS d")
    s.sql("USE d")
    rows = 20000
    make(s, rows)
    end, rounds, met, wrong = time.monotonic() + seconds, 0, {}, []
    note = [20]
    todo = alters(dice, note)

    def shape(s):
        return re.sub(" COMMENT.*", "", s.sql("SHOW CREATE TABLE busy")[0][1])
    while time.monotonic() < end and not wrong:
        rounds += 1
        beside = Beside(inst, dice, rows)
        state = {"told": 0}

        def alter():
            try:
                for q in todo:
                    state["before"], state["q"] = shape(s), q
                    a = s.ask(f"ALTER TABLE busy {q}, ALGORITHM=NOCOPY")
                    if a.error and a.error.code in COPIES:
                        s.sql("ALTER TABLE busy FORCE")
                    elif a.error:
                        wrong.append(f"{q}: {a.error}")
                        return
                    state["told"] += 1
            except (Gone, OSError):
                pass
            except Exception as e:  # noqa: BLE001: told below
                wrong.append(repr(e))
        altering = threading.Thread(target=alter, daemon=True)
        altering.start()
        time.sleep(dice.random() * 0.6)
        inst.kill()
        altering.join(30)
        beside.end()
        inst.start()
        s = Session(inst.sock, "d")
        for r in s.sql("XA RECOVER"):
            s.sql(f"XA ROLLBACK '{r[3]}'")
        wrong += beside.wrong
        bad = busy_table(s, rows)
        if bad:
            wrong.append(f"after {state.get('q')}: {bad}")
        now = shape(s)
        q = state.get("q", "")
        done = now != state.get("before")
        key = (" ".join(q.split()[:2]) if q else "none", done)
        met[key] = met.get(key, 0) + 1
        # The names it uses from here on are those that are there.
        there = set(re.findall(r"^  (?:KEY )?`(\w+)`", now, re.M))
        todo = again(dice, note, there)
    return wrong, f"{rounds} rounds: " + ", ".join(
        f"{k[0]} {'done' if k[1] else 'not done'} {n}"
        for k, n in sorted(met.items()))


def again(dice, note, there):
    """As `alters`, for a table that has these columns and indexes."""
    for q in alters(dice, note):
        words = q.split()
        name = words[2] if len(words) > 2 else ""
        if words[0] == "ADD" and words[1] == "COLUMN":
            name = f"n{dice.randrange(1 << 40):x}"
            words[2] = name
            there.add(name)
        elif words[0] == "ADD":
            if name in there:
                words = ["DROP", "KEY", name]
                there.discard(name)
            else:
                there.add(name)
        elif words[0] == "DROP" and words[1] == "KEY":
            if name not in there:
                continue
            there.discard(name)
        elif words[0] == "DROP":
            can = [c for c in there if c[0] in "cn" and c != "note"]
            if not can:
                continue
            words[2] = dice.choice(sorted(can))
            there.discard(words[2])
        yield " ".join(words)


# -- crash points -----------------------------------------------------------

# Where the server crashes when told to, and where it can be told to wait.
CRASHES = ("after_create_frm", "after_prepare_inplace", "after_create_table",
           "after_copy", "after_log", "after_rename_to_backup",
           "after_rename_to_backup_log", "after_rename_to_original",
           "after_delete_backup", "after_drop_original_table",
           "after_rename_frm", "before_rename_triggers", "after_rename_triggers")
WAITS = ("alter_table_inplace_after_lock_downgrade",
         "alter_table_inplace_before_commit", "alter_table_inplace_after_commit")
ALTERED = ("ADD COLUMN n INT NOT NULL DEFAULT 7 FIRST",
           "ADD KEY kv (k, v), DROP KEY k",
           "DROP COLUMN v, ADD KEY kk (k), RENAME TO q")


def point_one(inst, engine, way):
    """What each table was after each crash."""
    inst.start()
    s, found, wrong = Session(inst.sock), {}, []
    s.sql("CREATE DATABASE d")
    s.sql("USE d")
    n = 0
    for what in ALTERED:
        for point in CRASHES + WAITS:
            n += 1
            s.sql("DROP TABLE IF EXISTS p, q")
            s.sql("CREATE TABLE p (id INT PRIMARY KEY, k INT NOT NULL, v INT NOT "
                  f"NULL, KEY k (k)) ENGINE={engine}")
            s.sql("INSERT INTO p SELECT seq, seq % 7, seq % 5 FROM seq_1_to_500")
            s.sql("CREATE TRIGGER t BEFORE INSERT ON p FOR EACH ROW SET NEW.k = 3")
            if point in WAITS:
                s.sql(f"SET debug_sync = '{point} SIGNAL there WAIT_FOR never'")
            else:
                s.sql("SET @debug_crash_counter = 1, SESSION debug_dbug = "
                      f"'+d,ddl_log_alter_{point}'")
            q = f"ALTER TABLE p COMMENT '{n}', {what}, ALGORITHM={way}"
            try:
                if point in WAITS:
                    other = Session(inst.sock)
                    s.send(q)
                    until(lambda: s.ready() or other.sql(
                        "SELECT 1 FROM information_schema.PROCESSLIST WHERE "
                        "STATE LIKE 'debug sync point%'"), 30)
                    if s.ready():
                        # Not on its way.
                        s.answer()
                        s.sql("SET debug_sync = 'RESET'")
                        continue
                    inst.kill()
                else:
                    a = s.ask(q)
                    if a.error:
                        wrong.append(f"{q}: {a.error}")
                    s.sql("SET SESSION debug_dbug = ''")
                    continue
            except (Gone, OSError):
                inst.proc.wait(30)
                inst.proc = None
            inst.start()
            s = Session(inst.sock, "d")
            tables = [r[0] for r in s.sql("SHOW TABLES")]
            t = tables[0]
            text = s.sql(f"SHOW CREATE TABLE {t}")[0][1]
            rows = s.sql(f"SELECT * FROM {t} ORDER BY id")
            for index in re.findall(r"KEY `(\w+)`", text):
                got = s.sql(f"SELECT COUNT(*) FROM {t} FORCE INDEX ({index}) "
                            "WHERE k >= 0")
                if got != [["500"]]:
                    wrong.append(f"{point}, {what}: {got} by {index}")
            s.sql(f"INSERT INTO {t} (id, k" + ", v" * ("`v`" in text)
                  + ") VALUES (999, 1" + ", 1" * ("`v`" in text) + ")")
            trigger = s.sql(f"SELECT k FROM {t} WHERE id = 999")
            checked = s.sql(f"CHECK TABLE {t}")[-1][-1]
            left = [f for f in os.listdir(os.path.join(inst.datadir, "d"))
                    if f.startswith("#sql")]
            logged = subprocess.run(
                [inst.flavor._find("mariadb-binlog"), "--no-defaults",
                 *sorted(glob.glob(f"{inst.datadir}/log.*[0-9]"))],
                capture_output=True, text=True, errors="replace",
                env=inst.flavor.env(), check=True).stdout.count(q)
            done = f"COMMENT='{n}'" in text
            if checked != "OK" or left or trigger != [["3"]] or len(tables) != 1 \
                    or logged != done:
                wrong.append(f"{point}, {what}: {tables} {checked} {left} "
                             f"{trigger}, done {done}, logged {logged}")
            found[what, point] = (re.sub(r"ENGINE=\w+", "", text), rows)
    inst.stop()
    return found, wrong


def points(server, plugin):
    shutil.rmtree(WORK, ignore_errors=True)
    results, insts, began = {}, {}, time.monotonic()
    ways = [(e, w) for w in ("INPLACE", "COPY") for e in ("InnoDB", "MYSUP")]
    first = None
    for engine, way in ways:
        name = f"{engine}-{way}".lower()
        inst = Instance(Flavor(server), os.path.join(WORK, name),
                        "engine-alter-" + name)
        inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                        ("plugin_maturity", "experimental"),
                        ("plugin-load-add", "ha_mysup.so"),
                        ("log-bin", f"{inst.datadir}/log"), ("server-id", "1"),
                        ("binlog_format", "ROW"), ("core-file", "0"),
                        ("debug-sync-timeout", "60")])
        if first:
            shutil.copytree(first.datadir, inst.datadir, symlinks=True)
        else:
            inst.init()
            first = inst
        insts[engine, way] = inst
    wrong = []

    def one(engine, way):
        inst = insts[engine, way]
        try:
            results[engine, way] = point_one(inst, engine, way)
        finally:
            inst.kill()
            inst.cgroup.destroy()
    run_all([lambda w=w: one(*w) for w in ways], wrong)
    for (engine, way), (found, bad) in results.items():
        wrong += [f"{engine} {way}: {b}" for b in bad]
    for way in ("INPLACE", "COPY"):
        if wrong:
            break
        a, b = results["InnoDB", way][0], results["MYSUP", way][0]
        for at in sorted(set(a) | set(b)):
            if a.get(at) != b.get(at):
                x, y = a.get(at), b.get(at)
                wrong.append(f"{way} {at}: InnoDB\n{x and x[0]}\nMySup\n"
                             f"{y and y[0]}")
        print(f"{way}: {len(b)} crashes, {sum('COMMENT' in t for t, _ in b.values())}"
              " with the table altered")
    print(f"{time.monotonic() - began:.0f} s")
    for w in wrong:
        print("WRONG", w)
    sys.exit(bool(wrong))


PARTS = {"twins": twins, "load": load, "killed": killed}


def main():
    if sys.argv[1] == "points":
        points(sys.argv[2], os.path.abspath(sys.argv[3]))
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else
                             os.path.join(HERE, "..", "build"))
    seconds = float(sys.argv[3]) if len(sys.argv) > 3 else 60
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else random.randrange(10**6)
    parts = sys.argv[5:] or list(PARTS)
    print(f"seed {seed}, {datetime.datetime.now():%H:%M:%S}")
    shutil.rmtree(WORK, ignore_errors=True)
    inst = Instance(Flavor(server), WORK, "engine-alter")
    inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                    ("plugin_maturity", "experimental"),
                    ("plugin-load-add", "ha_mysup.so")])
    inst.init()
    inst.start()
    failed = 0
    try:
        for part in parts:
            wrong, told = PARTS[part](inst, seconds / len(parts), seed)
            print(f"{'FAILED ' if wrong else 'ok     '}{part}: {told}",
                  flush=True)
            for w in wrong:
                print("  " + w)
            failed += bool(wrong)
        with open(os.path.join(WORK, "error.log"), errors="replace") as log:
            bad = [x.strip() for x in log if "[ERROR]" in x and "MySup" in x]
        if bad:
            failed += 1
            print("FAILED the error log", *bad[:10], sep="\n  ")
    finally:
        inst.stop() if sys.exc_info()[0] is None else inst.kill()
        inst.cgroup.destroy()
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()
