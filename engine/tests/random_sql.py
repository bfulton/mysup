#!/usr/bin/env python3
"""Random tables and random statements on InnoDB and on MySup: each answer the
same, each table the same after every change.

    python3 engine/tests/random_sql.py SERVER [PLUGIN] [SECONDS] [SEED]

SERVER   a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN   where ha_mysup.so is, engine/build by default
SECONDS  50 by default, by three clients

A client makes two tables of the same shape in both engines, with keys of one
to three integer columns of every width, and their values close together or at
the ends of what the type holds. Then it changes them and asks them, in
transactions and without, and at last has CHECK TABLE look at them. What differs
is printed with the statement, and the seed plays it again.

Left out is what the server itself gets wrong whatever the engine: an index
scan in groups under two lists of ORs, and statements whose outcome depends on
the order in which their rows are met.
"""

import collections
import os
import random
import shutil
import sys
import threading
import time
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
from client import Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-random"
ENGINES = ("InnoDB", "MYSUP")
BITS = {"TINYINT": 8, "SMALLINT": 16, "MEDIUMINT": 24, "INT": 32,
        "BIGINT": 64}
# Ways for the optimizer to go about a statement.
SWITCHES = (
    "index_merge=off", "index_merge_sort_intersection=on", "mrr=off",
    "mrr=on,mrr_sort_keys=on,mrr_cost_based=off", "semijoin=off",
    "mrr=on,mrr_cost_based=off,join_cache_bka=on", "materialization=off",
    "firstmatch=off", "loosescan=off", "extended_keys=off",
    "rowid_filter=off", "join_cache_hashed=off", "not_null_range_scan=on",
    "in_to_exists=off", "exists_to_in=off", "index_condition_pushdown=off",
    "subquery_cache=off")
# What a debug server stops at an assertion with, and no fault of MySup's. An
# intersection of indexes in a subquery that runs twice is begun once
# (opt_range.cc:1674), and handler.cc:4162 minds; and InnoDB's row0sel.cc:4112.
SERVERS = "index_merge_intersection=off"
INNODBS = "index_condition_pushdown=off,rowid_filter=off"


class Table:
    """A table's shape, and values for it."""

    def __init__(self, dice, name):
        self.dice, self.name, self.columns = dice, name, {}
        width = dice.choice((1, 1, 1, 2, 2, 3))
        for i in range(width + dice.randint(1, 4)):
            kind, unsigned = dice.choice(list(BITS)), dice.random() < 0.4
            bits = BITS[kind]
            low, high = ((0, 2**bits - 1) if unsigned else
                         (-2**(bits - 1), 2**(bits - 1) - 1))
            few = dice.choice((3, 6, 12, 40, 100))
            at = max(low, dice.choice((0, 0, 0, low, high - few, -few // 2)))
            self.columns[f"c{i}"] = (kind + " UNSIGNED" * unsigned, low, high,
                                     at, min(high, at + few))
        names = list(self.columns)
        self.keys = [dice.sample(names, width)]
        for _ in range(dice.randint(0, 4)):
            parts = dice.sample(names, min(len(names),
                                           dice.choice((1, 1, 1, 2, 2, 3))))
            if parts not in self.keys:
                self.keys.append(parts)
        self.primary = self.keys[0]
        self.list = ", ".join(names + ["x", "s"])

    def make(self):
        parts = [f"{c} {k[0]} NOT NULL" for c, k in self.columns.items()]
        self.dice.shuffle(parts)
        parts += ["x INT", "s VARCHAR(20)",
                  f"PRIMARY KEY ({', '.join(self.primary)})"]
        parts += [f"KEY k{i} ({', '.join(k)})"
                  for i, k in enumerate(self.keys[1:])]
        return f"CREATE TABLE {self.name} ({', '.join(parts)}) ENGINE={{e}}"

    def value(self, column):
        _, low, high, a, b = self.columns[column]
        if self.dice.random() < 0.93:
            return self.dice.randint(a, b)
        return self.dice.choice((low, high, low + 1, high - 1))

    def rows(self, n):
        return ", ".join(
            "(" + ", ".join([str(self.value(c)) for c in self.columns]
                            + [self.dice.choice(("NULL", "1", "7", "20")),
                               "'" + "ab" * self.dice.randint(0, 5) + "'"])
            + ")" for _ in range(n))

    # -- conditions -----------------------------------------------------

    def one(self, a=""):
        """A condition on one column, mostly the first of a key."""
        d = self.dice
        key = d.choice(self.keys)
        c = key[0] if d.random() < 0.6 else d.choice(list(self.columns))
        v = [self.value(c) for _ in range(5)]
        low, high = sorted(v[:2])
        return d.choice((
            f"{a}{c} = {v[0]}", f"{a}{c} = {v[0]}",
            f"{a}{c} {d.choice(('<', '<=', '>', '>='))} {v[0]}",
            f"{a}{c} BETWEEN {low} AND {high}",
            f"{a}{c} > {low} AND {a}{c} < {high}",
            f"{a}{c} IN ({', '.join(map(str, v[:d.randint(1, 5)]))})",
            f"{a}{c} <> {v[0]}"))

    def prefix(self, a=""):
        """Equalities on a key's first columns, and a bound on the next."""
        d = self.dice
        key = d.choice(self.keys)
        n = d.randint(1, len(key))
        parts = [f"{a}{c} = {self.value(c)}" for c in key[:n]]
        if n < len(key):
            parts.append(f"{a}{key[n]} {d.choice(('<', '<=', '>', '>='))} "
                         f"{self.value(key[n])}")
        return " AND ".join(parts)

    def where(self, a="", deep=0):
        d, way = self.dice, self.dice.random()
        if way < 0.35:
            return self.prefix(a)
        if way < 0.6 or deep > 1:
            return self.one(a)
        by = " OR " if way < 0.8 else " AND "
        return by.join(f"({self.where(a, deep + 1)})"
                       for _ in range(d.randint(2, 3)))

    def hint(self):
        d = self.dice
        if len(self.keys) == 1 or d.random() > 0.35:
            return ""
        name = d.choice([f"k{i}" for i in range(len(self.keys) - 1)]
                        + ["PRIMARY"])
        return f" {d.choice(('FORCE', 'USE', 'IGNORE'))} INDEX ({name})"


def question(d, tables):
    """A SELECT, and whether the order of its rows is given."""
    t, u = d.choice(tables), d.choice(tables)
    key = d.choice(t.keys)
    lock = d.choice(("",) * 6 + (" FOR UPDATE", " LOCK IN SHARE MODE"))
    where = f"{t.hint()} WHERE {t.where()}"
    way = d.randrange(8)
    if way == 0:
        what = d.choice(("*", ", ".join(key), "COUNT(*)",
                         f"COUNT(*), MIN({key[0]}), MAX({key[-1]}), COUNT(x)"))
        return f"SELECT {what} FROM {t.name}{where}{lock}", False
    if way == 1:
        c = d.choice(key)
        return (f"SELECT MIN({c}), MAX({c}) FROM {t.name}{t.hint()}"
                + d.choice(("", f" WHERE {t.prefix()}", f" WHERE {t.one()}"))
                + lock), False
    if way == 2:
        by = key[:d.randint(1, len(key))]
        what = by + [f"MIN({c}), MAX({c})" for c in key[len(by):][:1]] + \
            d.choice(([], ["COUNT(*)"]))
        return (f"SELECT {', '.join(what)} FROM {t.name}{t.hint()}"
                + d.choice(("", f" WHERE {t.prefix()}", f" WHERE {t.one()}"))
                + f" GROUP BY {', '.join(by)}"), False
    if way == 3:
        down = d.choice(("", " DESC"))
        by = key + [c for c in t.primary if c not in key]
        return (f"SELECT {d.choice(('*', ', '.join(by)))} FROM {t.name}{where} "
                f"ORDER BY {', '.join(c + down for c in by)}"
                + d.choice(("", f" LIMIT {d.randint(1, 10)}",
                            f" LIMIT {d.randint(1, 10)} OFFSET 3")) + lock), True
    c, other = d.choice(key), d.choice(d.choice(u.keys))
    if way in (4, 5):
        join = d.choice(("JOIN", "JOIN", "LEFT JOIN", "STRAIGHT_JOIN"))
        return (f"SELECT COUNT(*), SUM(a.{c}), SUM(b.{other}), MAX(b.s) FROM "
                f"{t.name} a{t.hint()} {join} {u.name} b{u.hint()} ON a.{c} = "
                f"b.{other} WHERE {t.where('a.')}"
                + d.choice(("", f" AND ({u.where('b.')})")) + lock), False
    inner = f"{u.name} b WHERE {u.where('b.')}"
    test = d.choice((
        f"a.{c} IN (SELECT b.{other} FROM {inner})",
        f"a.{c} NOT IN (SELECT b.{other} FROM {inner})",
        f"EXISTS (SELECT 1 FROM {u.name} b WHERE b.{other} = a.{c} AND "
        f"({u.where('b.')}))",
        f"a.{c} <= (SELECT {d.choice(('MIN', 'MAX'))}(b.{other}) FROM "
        f"{inner})"))
    return (f"SELECT COUNT(*), SUM(a.{c}) FROM {t.name} a{t.hint()} WHERE "
            f"{test} AND ({t.where('a.')}){lock}"), False


def change(d, tables):
    """A statement that changes a table, whatever order it meets rows in."""
    t, u = d.choice(tables), d.choice(tables)
    others = [c for c in t.columns if c not in t.primary] or ["x"]

    def put(c, a=""):
        if c == "x":
            return f"{a}x = {d.randint(0, 99)}"
        return f"{a}{c} = " + d.choice((
            str(t.value(c)), f"{a}{c} + 1", f"{a}{c} - 1", f"{a}{c} + 10"))
    some = d.sample(others, d.randint(1, min(2, len(others))))
    sets = ", ".join(put(c) for c in some)
    ordered = f" ORDER BY {', '.join(t.primary)} LIMIT {d.randint(1, 9)}"
    way = d.randrange(10)
    if way < 2:
        return f"UPDATE {t.name} SET {sets} WHERE {t.where()}" + \
            d.choice(("", "", ordered))
    if way == 2:
        # One row's own key, so that no order matters.
        c = d.choice(t.primary)
        at = " AND ".join(f"{p} = {t.value(p)}" for p in t.primary)
        return f"UPDATE {t.name} SET {c} = {t.value(c)} WHERE {at}"
    if way == 3:
        return f"DELETE FROM {t.name} WHERE {t.where()}" + \
            d.choice(("", "", ordered))
    if way in (4, 5):
        rows = f"{t.name} ({t.list}) VALUES {t.rows(d.randint(1, 30))}"
        return d.choice((
            f"INSERT INTO {rows}", f"INSERT IGNORE INTO {rows}",
            f"REPLACE INTO {rows}",
            f"INSERT INTO {rows} ON DUPLICATE KEY UPDATE {sets}"))
    if way == 6:
        source = ", ".join([str(t.value(c)) if d.random() < 0.5 else
                            d.choice(list(u.columns)) for c in t.columns]
                           + ["x", "'q'"])
        verb = d.choice(("INSERT IGNORE", "REPLACE"))
        return f"{verb} INTO {t.name} ({t.list}) SELECT {source} FROM " \
               f"{u.name} WHERE {u.where()} ORDER BY {', '.join(u.primary)}"
    c, other = d.choice(d.choice(t.keys)), d.choice(d.choice(u.keys))
    tie = f"{t.name} a JOIN {u.name} b ON a.{c} = b.{other}"
    if way == 7:
        return f"DELETE {d.choice(('a', 'a, b'))} FROM {tie} WHERE " + \
            t.where("a.")
    if way == 8:
        return f"UPDATE {tie} SET a.x = 5, b.x = 77 WHERE {t.where('a.')}"
    inner = f"(SELECT {other} FROM {u.name} WHERE {u.where()})"
    return d.choice((f"DELETE FROM {t.name} WHERE {c} IN {inner}",
                     f"UPDATE {t.name} SET x = x + 1 WHERE {c} IN {inner}"))


class Differs(Exception):
    pass


class Client(threading.Thread):
    def __init__(self, sock, seed, end):
        super().__init__(daemon=True)
        self.dice, self.seed, self.end = random.Random(seed), seed, end
        self.sock, self.counts, self.wrong = sock, collections.Counter(), None
        self.said = []

    def both(self, sql, ordered=True, compare=True):
        """Ask both. An error is an answer as any other."""
        self.said.append(sql)
        got = [s.ask(sql.replace("{e}", e))
               for s, e in zip(self.sessions, ENGINES)]
        self.counts[sql.split()[0]] += 1
        for a in got:
            if a.error and a.error.code in (1064, 1054):
                raise Differs(f"a bad statement: {a.error}")
        if not ordered:
            for a in got:
                a.rows and a.rows.sort(key=repr)
        if compare and repr(got[0]) != repr(got[1]):
            raise Differs("\n".join(
                f"  {e:6} {a!r:.600}" + (f" {a.error.text}" if a.error else "")
                for e, a in zip(ENGINES, got)))
        return got[1]

    def contents(self, tables):
        for t in tables:
            self.both(f"SELECT {t.list} FROM {t.name} FORCE INDEX (PRIMARY) "
                      f"ORDER BY {', '.join(t.primary)}")

    def scene(self):
        d = self.dice
        self.said = []
        self.both("SET optimizer_switch = default")
        tables = [Table(d, "t0"), Table(d, "t1")]
        for t in tables:
            self.both(f"DROP TABLE IF EXISTS {t.name}")
            self.both(t.make())
            for _ in range(d.choice((0, 1, 1, 1, 6))):
                self.both(f"INSERT IGNORE INTO {t.name} ({t.list}) VALUES "
                          + t.rows(d.choice((1, 5, 50, 300))))
        for _ in range(d.randint(2, 4)):
            for t in tables:
                if d.random() < 0.6:
                    self.both(f"ANALYZE TABLE {t.name}", compare=False)
            self.both("SET optimizer_switch = default")
            for _ in range(d.randint(0, 3)):
                self.both(f"SET optimizer_switch = '{d.choice(SWITCHES)}'")
            if self.debug:
                self.both(f"SET optimizer_switch = '{SERVERS}'")
                self.sessions[0].sql(f"SET optimizer_switch = '{INNODBS}'")
            self.both(f"SET join_cache_level = {d.randint(0, 8)}")
            self.both("SET SESSION TRANSACTION ISOLATION LEVEL "
                      + d.choice(("REPEATABLE READ", "READ COMMITTED")))
            inside = d.random() < 0.6
            if inside:
                self.both("BEGIN")
                self.both("SAVEPOINT s")
            for _ in range(d.randint(0, 5)):
                self.both(change(d, tables))
                self.contents(tables)
                if inside and d.random() < 0.15:
                    self.both("ROLLBACK TO s")
                    self.contents(tables)
                self.both(*question(d, tables))
            for _ in range(d.randint(5, 20)):
                self.both(*question(d, tables))
            if inside:
                self.both(d.choice(("COMMIT", "COMMIT", "ROLLBACK")))
                self.contents(tables)
        for t in tables:
            said = self.sessions[1].sql(f"CHECK TABLE {t.name}")
            if said[-1][-1] != "OK":
                raise Differs(f"CHECK TABLE {t.name}: {said}")
        self.counts["scenes"] += 1

    def run(self):
        self.sessions = []
        try:
            for e in ENGINES:
                s = Session(self.sock, timeout=120)
                name = f"{e}{self.seed}".lower()
                for sql in (f"CREATE DATABASE {name}", f"USE {name}",
                            "SET sql_mode = 'NO_ENGINE_SUBSTITUTION'"):
                    s.sql(sql)
                self.sessions.append(s)
            self.debug = "debug" in s.sql("SELECT VERSION()")[0][0]
            while time.monotonic() < self.end:
                self.scene()
        except Differs as e:
            made = [q for q in self.said if q.startswith("CREATE")][-2:]
            sets = [q for q in self.said if q.startswith("SET ")][-6:]
            self.wrong = "\n".join([f"seed {self.seed}, statement "
                                    f"{len(self.said)}:", *made, *sets,
                                    self.said[-2][:900], self.said[-1][:900],
                                    str(e)])
        except Exception:  # noqa: BLE001: told to the main thread
            self.wrong = f"seed {self.seed}: {traceback.format_exc()}" \
                         f"{self.said[-1][:900]}"


def main():
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else
                             os.path.join(HERE, "..", "build"))
    seconds = float(sys.argv[3]) if len(sys.argv) > 3 else 50
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else random.randrange(10**6)
    shutil.rmtree(WORK, ignore_errors=True)
    inst = Instance(Flavor(server), WORK, "engine-random")
    inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                    ("plugin_maturity", "experimental"),
                    ("plugin-load-add", "ha_mysup.so"),
                    ("innodb_flush_log_at_trx_commit", 0)])
    inst.init()
    inst.start()
    try:
        end = time.monotonic() + seconds
        clients = [Client(inst.sock, seed + n, end) for n in range(3)]
        for c in clients:
            c.start()
        for c in clients:
            c.join()
        counts = sum((c.counts for c in clients), collections.Counter())
        wrong = [c.wrong for c in clients if c.wrong]
    finally:
        inst.stop()
        inst.cgroup.destroy()
    print(f"seed {seed}: " + ", ".join(
        f"{n} {what}" for what, n in counts.most_common()))
    for w in wrong:
        print("DIFFERS", w)
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
