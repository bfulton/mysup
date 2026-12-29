#!/usr/bin/env python3
"""How the server reads MySup's tables, and InnoDB's with the same rows.

    python3 engine/tests/plans.py SERVER [PLUGIN] [QUERIES] [SEED]

SERVER   a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN   where ha_mysup.so is, engine/build by default
QUERIES  300 by default

Tables of a shop, whose values are as uneven as they are in one: most orders are
done and few are open, some customers have many and most have few, some tenants are
large. Random queries of one table and of several are asked of both engines. Nobody
says ANALYZE: what the engines know they have found out by themselves.

Where both are read in the same order and by the same indexes there is nothing to
say. Where they are not, MySup's tables are read in both ways, and the way the
server chose is to be no slower than the one it chose for InnoDB's.
"""

import math
import os
import random
import shutil
import statistics
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "bench"))
sys.path.insert(0, HERE)
from client import Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-plans"
DAYS = 1000
# A plan is slower than another where it takes this much more, and so many ms.
SLOWER, MS = 1.3, 0.5
# And all that are read in another way than InnoDB's, where they take so much more on
# average.
WORSE = 1.1

TABLES = {
    # Rows, columns and keys, and what the columns hold: SQL over `n`, the row's
    # number, and random numbers that are the same for both engines.
    "customers": (20_000, """id INT NOT NULL PRIMARY KEY, region INT NOT NULL,
        tier TINYINT NOT NULL, joined INT NOT NULL, name CHAR(40) NOT NULL,
        KEY region (region), KEY tier (tier, joined)""",
        "n, FLOOR(POW({r}, 3) * 50), IF({r} < 0.97, 0, 1 + FLOOR({r} * 3)), "
        f"FLOOR({{r}} * {DAYS}), MD5(n)"),
    "orders": (200_000, """id INT NOT NULL PRIMARY KEY, customer INT NOT NULL,
        status TINYINT NOT NULL, day INT NOT NULL, amount INT NOT NULL,
        note CHAR(100) NOT NULL, KEY customer (customer),
        KEY status (status, day), KEY day (day)""",
        "n, 1 + FLOOR(POW({r}, 4) * 19999), IF({r} < 0.95, 3, "
        f"IF({{r}} < 0.9, 2, FLOOR({{r}} * 2))), FLOOR(n / 200000 * {DAYS}), "
        "FLOOR({r} * 100000), MD5(n)"),
    "items": (500_000, """`order` INT NOT NULL, line TINYINT NOT NULL,
        product INT NOT NULL, pieces INT NOT NULL, note CHAR(30) NOT NULL,
        PRIMARY KEY (`order`, line), KEY product (product, pieces)""",
        "1 + n DIV 4, n MOD 4, FLOOR(POW({r}, 2) * 5000), "
        "1 + FLOOR(POW({r}, 6) * 50), 'x'"),
    # Its keys lie anywhere among all there can be.
    "events": (200_000, """id BIGINT UNSIGNED NOT NULL PRIMARY KEY,
        tenant INT NOT NULL, kind SMALLINT NOT NULL, at INT NOT NULL,
        customer INT NOT NULL, body CHAR(80) NOT NULL,
        KEY tenant (tenant, kind, at), KEY at (at), KEY customer (customer)""",
        "CAST(CONV(LEFT(MD5(n), 15), 16, 10) AS UNSIGNED), "
        "FLOOR(POW({r}, 8) * 2000), FLOOR({r} * 20), FLOOR({r} * 5000000), "
        "1 + FLOOR({r} * 20000), 'x'"),
}
# Columns that say the same thing in two tables.
JOINS = [("orders.customer", "customers.id"), ("items.order", "orders.id"),
         ("events.customer", "customers.id"),
         ("events.customer", "orders.customer")]
VALUES = {
    "customers": {"id": 20_000, "region": 50, "tier": 4, "joined": DAYS},
    "orders": {"id": 200_000, "customer": 20_000, "status": 4, "day": DAYS,
               "amount": 100_000},
    "items": {"order": 125_000, "line": 4, "product": 5000, "pieces": 51},
    "events": {"id": 1 << 60, "tenant": 2000, "kind": 20, "at": 5_000_000,
               "customer": 20_000},
}


def fill(s):
    for db, engine in (("i", "InnoDB"), ("m", "MYSUP")):
        s.sql(f"CREATE DATABASE {db}")
        for name, (_, columns, _) in TABLES.items():
            s.sql(f"CREATE TABLE {db}.{name} ({columns}) ENGINE={engine}")
    for seed, (name, (rows, _, values)) in enumerate(TABLES.items()):
        n = [0]

        def r():
            # A number of its own for each use, from the row's.
            n[0] += 1
            return (f"(CONV(LEFT(MD5(CONCAT(n, '/{seed}/{n[0]}')), 8), 16, 10)"
                    " / 4294967296)")
        parts = values.split("{r}")
        values = parts[0] + "".join(r() + p for p in parts[1:])
        for db in "im":
            for at in range(0, rows, 20_000):
                s.sql(f"INSERT INTO {db}.{name} SELECT {values} FROM (SELECT "
                      f"seq + {at} AS n FROM i.seq_0_to_19999) x")


class Query:
    """Conditions on tables that are joined, and what is asked of the rows."""

    def __init__(self, dice):
        first = dice.choice(list(TABLES))
        self.tables, self.on = [first], []
        for _ in range(dice.choice((0, 0, 0, 1, 1, 2))):
            can = [(a, b) for a, b in JOINS
                   if (a.split(".")[0] in self.tables)
                   != (b.split(".")[0] in self.tables)]
            if not can:
                break
            a, b = dice.choice(can)
            self.on.append(f"{self.name(a)} = {self.name(b)}")
            self.tables += {x.split(".")[0] for x in (a, b)} - set(self.tables)
        self.where = []
        for table in self.tables:
            for _ in range(dice.choice((0, 1, 1, 2)) or table == first):
                self.where.append(self.condition(dice, table))
        one = self.name(f"{first}.{dice.choice(list(VALUES[first]))}")
        self.what, self.tail = dice.choice((
            ("COUNT(*)", ""), (f"SUM({one})", ""),
            (f"COUNT(*), MAX({one})", ""),
            (f"{one}, COUNT(*)", f" GROUP BY {one} ORDER BY {one} LIMIT 20"),
            (f"{one}", f" ORDER BY {one} LIMIT {dice.choice((1, 10, 100))}")))

    @staticmethod
    def name(column):
        return "`" + column.replace(".", "`.`") + "`"

    def condition(self, dice, table):
        column = dice.choice(list(VALUES[table]))
        most, name = VALUES[table][column], self.name(f"{table}.{column}")
        a = dice.randrange(int(most ** dice.random()) or 1)
        way = dice.random()
        if way < 0.45:
            return f"{name} = {a}"
        if way < 0.6:
            some = sorted({dice.randrange(most) for _ in range(
                dice.randrange(2, 6))})
            return f"{name} IN ({', '.join(map(str, some))})"
        if way < 0.9:
            return (f"{name} BETWEEN {a} AND "
                    f"{a + int(most ** (dice.random() * 0.9))}")
        return f"{name} {dice.choice(('<', '>='))} {a}"

    def sql(self, plan=None):
        """As the server likes, or by a plan: the tables in this order, each by
        an index or by none."""
        tables, word = [(t, "") for t in self.tables], ""
        if plan:
            word = "STRAIGHT_JOIN "
            keys = {t: k for t, _, k in plan}
            tables = [(t, f" FORCE INDEX ({'`%s`' % k if k != 'PRIMARY' else k})"
                       if (k := keys[t]) else " USE INDEX ()")
                      for t, _, _ in plan]
        froms = ", ".join(f"{t}{hint}" for t, hint in tables)
        return (f"SELECT {word}{self.what} FROM {froms} WHERE "
                f"{' AND '.join(self.on + self.where)}{self.tail}")


def plan_of(s, sql):
    """Which tables are read, in their order, and how: `ref`, by which index. And
    what the server thinks there is."""
    rows = s.sql("EXPLAIN " + sql)
    if rows[0][2] is None:
        return None, 0
    return ([(r[2], r[3], r[5]) for r in rows],
            math.prod(int(r[8] or 1) for r in rows))


def same(a, b):
    """The same tables by the same indexes. By which of two ways a table is read
    to its end, by itself or by an index that has all, says little."""
    return [(t, k) for t, _, k in a] == [(t, k) for t, _, k in b]


def timed(s, sqls, turns=5):
    """Milliseconds of each, the median, by turns."""
    took = [[] for _ in sqls]
    for turn in range(turns):
        for i in range(len(sqls)) if turn % 2 else reversed(range(len(sqls))):
            began = time.perf_counter()
            s.sql(sqls[i])
            took[i].append((time.perf_counter() - began) * 1000)
    return [statistics.median(t) for t in took]


def estimates(s, dice, n):
    """How far the rows that the server expects of one condition on an index are
    from those there are, in each engine: the factor, of the worst and so on."""
    off = {"i": [], "m": []}
    keys = [("customers", "region"), ("orders", "customer"), ("orders", "day"),
            ("orders", "id"), ("items", "product"), ("items", "order"),
            ("events", "tenant"), ("events", "at"), ("events", "id"),
            ("orders", "status"), ("customers", "tier"), ("events", "customer")]
    q = Query(dice)
    for i in range(n):
        table, column = keys[i % len(keys)]
        while column not in (where := q.condition(dice, table)):
            pass
        real = None
        for db in "im":
            s.sql(f"USE {db}")
            index = {"items.order": "PRIMARY"}.get(
                f"{table}.{column}", "PRIMARY" if column == "id" else column)
            sql = (f"SELECT COUNT(*) FROM {table} FORCE INDEX ({index}) WHERE "
                   f"{where}")
            if real is None:
                real = int(s.sql(sql)[0][0])
            row = s.sql("EXPLAIN " + sql)[0]
            if row[2] is None:
                continue
            said = int(row[8])
            off[db].append((max(said, 1) / max(real, 1), where, said, real))
    return off


def main():
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else
                             os.path.join(HERE, "..", "build"))
    n = int(sys.argv[3]) if len(sys.argv) > 3 else 300
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else random.randrange(10**6)
    print(f"seed {seed}")
    dice = random.Random(seed)
    shutil.rmtree(WORK, ignore_errors=True)
    inst = Instance(Flavor(server), WORK, "engine-plans")
    inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                    ("plugin_maturity", "experimental"),
                    ("plugin-load-add", "ha_mysup.so"),
                    ("innodb_buffer_pool_size", "1G"),
                    ("innodb_flush_log_at_trx_commit", "0")])
    inst.init()
    inst.start()
    failed = False
    try:
        s = Session(inst.sock, timeout=300)
        # Which MySup's tables do not take part in: this is about the numbers.
        s.sql("SET optimizer_switch = 'rowid_filter=off'")
        began = time.time()
        fill(s)
        print(f"filled in {time.time() - began:.0f} s", flush=True)
        # InnoDB counts ten seconds after the last time, and MySup in one.
        time.sleep(12)
        failed = known(s, dice, n) | plans(s, dice, n, "by what the engines know")
        for db in "im":
            for t in TABLES:
                s.sql(f"ANALYZE TABLE {db}.{t} PERSISTENT FOR ALL")
        failed |= plans(s, dice, n, "by what the server counted in every column")
    finally:
        inst.stop() if sys.exc_info()[0] is None else inst.kill()
        inst.cgroup.destroy()
    sys.exit(failed)


def known(s, dice, n):
    """What the engines say of the indexes, and of ranges."""
    for db, name in (("i", "InnoDB"), ("m", "MySup")):
        cards = s.sql("SELECT table_name, index_name, GROUP_CONCAT(cardinality "
                      "ORDER BY seq_in_index) FROM information_schema.statistics"
                      f" WHERE table_schema = '{db}' GROUP BY 1, 2")
        print(f"{name:7} " + ", ".join(
            f"{t}.{k} {c}" for t, k, c in cards), flush=True)
    off, worst = estimates(s, dice, n), {}
    for db, name in (("i", "InnoDB"), ("m", "MySup")):
        by = sorted(off[db], key=lambda o: max(o[0], 1 / o[0]))
        factor = [max(o[0], 1 / o[0]) for o in by]
        worst[db] = factor[int(len(by) * .9)]
        print(f"{name:7} is off by a factor of {statistics.median(factor):.2f} "
              f"at the median, {worst[db]:.2f} at the 90th of a hundred, "
              f"{factor[-1]:.1f} at most: {by[-1][1]} has {by[-1][3]} "
              f"and {by[-1][2]} are expected")
    return worst["m"] > worst["i"]


def plans(s, dice, n, by):
    """Ask random queries, and where the server reads the two in other ways, read
    MySup's in both."""
    others, bad, good, merged, asked, ratios = 0, [], [], 0, 0, []
    for i in range(4 * n):
        # So few are read in another way that a single one with bad luck can be
        # what makes the average. Then more are asked.
        if i and i % n == 0 and statistics.fmean(ratios or [0]) <= math.log(WORSE):
            break
        q = Query(dice)
        plans = {}
        for db in "im":
            s.sql(f"USE {db}")
            plans[db] = plan_of(s, q.sql())
        if plans["i"][0] is None or plans["m"][0] is None:
            continue
        asked += 1
        if same(plans["i"][0], plans["m"][0]):
            continue
        others += 1
        sqls = [q.sql(), None]
        if not any("," in (k or "") for _, _, k in plans["i"][0]):
            sqls[1] = q.sql(plans["i"][0])
            there = plan_of(s, sqls[1])[0]
        if not sqls[1] or not there or not same(there, plans["i"][0]):
            # Two indexes of a table at once: the server cannot be told to.
            merged += 1
            continue
        own, other = timed(s, sqls)
        ratios.append(math.log(max(own, MS) / max(other, MS)))
        words = (f"{own:.1f} ms and {other:.1f} as InnoDB: {q.sql()}\n"
                 f"    {plans['m']}\n    {plans['i']}")
        if own > other * SLOWER and own > other + MS:
            bad.append((own / other, words))
        if other > own * SLOWER and other > own + MS:
            good.append((other / own, words))
    mean = math.exp(statistics.fmean(ratios or [0]))
    print(f"{by}: {asked} queries, {asked - others} read in the same way; of the "
          f"others {len(good)} are faster than as InnoDB's, {len(bad)} slower, and "
          f"{merged} cannot be read as InnoDB's; they take {mean:.2f} of the time")
    for _, words in sorted(bad, reverse=True):
        print("  " + words)
    # Neither engine knows what is in a column without an index, nor how the values
    # of two tables go together: which way is taken is luck then. On average it is to
    # be no worse than InnoDB's.
    return mean > WORSE


if __name__ == "__main__":
    main()
