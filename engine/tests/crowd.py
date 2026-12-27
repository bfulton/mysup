#!/usr/bin/env python3
"""Many sessions on a few rows of MySup, some of them killed at random moments:
nothing lost, nothing done twice, and every read of one moment.

    python3 engine/tests/crowd.py SERVER [PLUGIN] [SECONDS] [SEED] [ENGINE]

SERVER   a MariaDB server's packages unpacked, as for engine/test.py
PLUGIN   where ha_mysup.so is, engine/build by default
SECONDS  40 by default
ENGINE   MYSUP, or InnoDB to see what is the server's own doing

Two dozen accounts have a balance whose sum stays, and a counter that every
change raises by one. The sessions move money, change ranges by every index,
delete rows and put them back, and move them to another key, at both isolation
levels, some with a view that they read before. Each notes what it was told: the
counters have to come to that, every read to the sum, the reads of one view to
one another, the views of all the sessions to an order, and a locked row to what
it was. CHECK TABLE at the end.

A KILL QUERY can make the server answer OK, with no row changed, for an UPDATE
that it had not begun: of any engine. So a session asks for its rows' number
where it can know it, and takes 0 for "killed" while kills go on.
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
from client import Error, Gone, Session  # noqa: E402
from mysupbench.server import Flavor, Instance  # noqa: E402

WORK = "/var/tmp/mysup-bench/engine-crowd"
SESSIONS, ACCOUNTS, BALANCE = 11, 24, 1000
COLUMNS = "id, k, v, n, b"
# Ways to read the whole table, each by another index or none.
WAYS = ("t", "t FORCE INDEX (k) WHERE k >= 0", "t ORDER BY id DESC",
        "t FORCE INDEX (kv) WHERE k >= 0 AND v >= 0",
        "t FORCE INDEX (PRIMARY) WHERE id >= 0")
# A lock not had in time, a deadlock, a conflict, a kill.
ENDS = (1205, 1213, 1020, 1317)


class Wrong(Exception):
    pass


class Player(threading.Thread):
    def __init__(self, crowd, who):
        super().__init__(daemon=True)
        self.crowd, self.who = crowd, who
        self.dice = random.Random(crowd.seed * 100 + who)
        self.said = collections.deque(maxlen=12)
        self.counts = collections.Counter()
        self.session = Session(crowd.sock, "d", str(who), timeout=90)
        self.session.sql(f"SET {crowd.wait} = 20")

    def ask(self, sql):
        a = self.session.ask(sql)
        self.said.append(f"{sql}  ->  {a!r:.300}")
        if a.error:
            raise a.error
        return a

    def change(self, sql, rows=None):
        """Run it; `rows` is how many it has to change."""
        n = self.ask(sql).changed
        if rows is not None and n != rows:
            if n == 0 and self.crowd.kills:
                raise Error(1317, "taken for killed")
            raise Wrong(f"changed {n} rows, not {rows}")
        self.raised += n
        return n

    def rows(self, sql):
        return [tuple(map(int, r)) for r in self.ask(sql).rows]

    def whole(self, lock=""):
        """The whole table, by some index: sorted, and its sum right.

        Under locks there is no one moment: a row that another session moves
        from in front of the scan to behind it is not met, where the key that is
        scanned by can change.
        """
        way = self.dice.choice(WAYS)
        rows = sorted(self.rows(f"SELECT {COLUMNS} FROM {way}{lock}"))
        total = sum(r[4] for r in rows)
        partly = lock and ("(k" in way or "SKIP" in lock)
        if not partly and total != ACCOUNTS * BALANCE:
            raise Wrong(f"the sum is {total}")
        return rows

    def locked(self, rows):
        """Rows that were read under locks, before any change: those of the
        transaction's view, if it has one."""
        if self.first and not set(rows) <= set(self.first):
            raise Wrong(f"locked rows {rows}, where the view has {self.first}")
        return rows

    # -- what they do; each says whether to commit --------------------------

    def read(self, repeatable):
        first = self.whole()
        for _ in range(self.dice.randrange(4)):
            if repeatable:
                n = [(len(first), sum(r[3] for r in first), first[-1][0])]
                if self.rows("SELECT COUNT(*), SUM(n), MAX(id) FROM t") != n:
                    raise Wrong("a sum of another moment")
                one = self.dice.choice(first)
                if self.rows(f"SELECT {COLUMNS} FROM t WHERE id = {one[0]}") \
                        != [one]:
                    raise Wrong("a row of another moment")
            if self.whole() != first and repeatable:
                raise Wrong("two reads of one view differ")
        if repeatable:
            self.view = {r[0]: r[3] for r in first}
        return True

    def pay(self, repeatable):
        way = self.dice.randrange(4)

        def add(to, sum_):
            sets = f"v = {self.dice.randrange(99)}, n = n + 1"
            if way < 2:
                lock = (" FOR UPDATE", " LOCK IN SHARE MODE")[way]
                old = self.locked(self.rows(
                    f"SELECT {COLUMNS} FROM t WHERE id = {to}{lock}"))
                return old and self.change(
                    f"UPDATE t SET b = {old[0][4] + sum_}, {sets} "
                    f"WHERE id = {to}", 1)
            return self.change(
                f"UPDATE t SET b = b + ({sum_}), {sets}, k = (k + {way}) % 6 "
                f"WHERE id = {to}" + " ORDER BY k LIMIT 1" * (way == 3))
        a, b = self.dice.sample(range(ACCOUNTS), 2)
        if self.dice.random() < 0.3:
            before = self.raised
            self.ask("SAVEPOINT s")
            add(a, 7)
            self.ask("ROLLBACK TO s")
            self.raised = before
        paid = self.dice.randrange(50)
        return bool(add(a, -paid) and add(b, paid))

    def span(self, repeatable):
        n = self.dice.randrange(6)
        where = self.dice.choice((
            f"k = {n}", f"k BETWEEN {n} AND {n + 2}", "1 = 1",
            f"id BETWEEN {n * 3} AND {n * 3 + 6}", f"k = {n} OR id = {n}"))
        self.change(self.dice.choice((
            f"UPDATE t SET n = n + 1, k = (k + 1) % 6 WHERE {where}",
            f"UPDATE t SET n = n + 1, v = {n} WHERE {where}",
            f"UPDATE t SET n = n + 1 WHERE {where} ORDER BY id DESC",
            f"UPDATE t FORCE INDEX (k) SET n = n + 1 WHERE {where}",
            f"UPDATE t SET n = n + 1 WHERE id IN (SELECT id FROM o WHERE id < "
            f"{n + 3})",
            f"UPDATE t SET n = n + 1, v = (SELECT o.v FROM o WHERE o.id = t.id)"
            f" WHERE k = {n}")))
        return True

    def lock(self, repeatable):
        held = self.locked(self.whole(self.dice.choice((
            " FOR UPDATE", " LOCK IN SHARE MODE", " FOR UPDATE NOWAIT",
            " FOR UPDATE SKIP LOCKED", " FOR UPDATE WAIT 1"))))
        for row in self.dice.sample(held, min(3, len(held))):
            if self.rows(f"SELECT {COLUMNS} FROM t WHERE id = {row[0]} "
                         "FOR UPDATE") != [row]:
                raise Wrong(f"a locked row was {row}")
            self.change(f"UPDATE t SET n = {row[3] + 1} WHERE id = {row[0]} "
                        f"AND n = {row[3]}", 1)
        return True

    def move(self, repeatable):
        i = self.dice.randrange(ACCOUNTS)
        row = self.locked(self.rows(
            f"SELECT {COLUMNS} FROM t WHERE id = {i} FOR UPDATE"))
        if not row:
            return False
        _, _, v, n, b = row[0]
        put = f"({i}, {self.dice.randrange(6)}, {v}, {n + 1}, {b})"
        before = self.raised
        way = self.dice.randrange(3)
        if way == 0:
            self.change(f"DELETE FROM t WHERE id = {i}", 1)
            self.change(f"INSERT INTO t VALUES {put}", 1)
        elif way == 1:
            self.change(f"REPLACE INTO t VALUES {put}", 2)
        else:
            self.change(f"UPDATE t SET id = id + 1000 WHERE id = {i}", 1)
            self.rows(f"SELECT {COLUMNS} FROM t WHERE k = 1")
            self.change("UPDATE t SET id = id - 1000, n = n + 1 WHERE id = "
                        f"{i + 1000}", 1)
        self.raised = before + 1
        return True

    def both(self, repeatable):
        n = self.dice.randrange(6)
        changed = self.ask("UPDATE t JOIN o ON o.id = t.id SET t.n = t.n + 1, "
                           f"o.v = o.v + 1 WHERE t.k = {n}").changed
        if changed % 2:
            raise Wrong(f"changed {changed} rows of two tables")
        self.raised += changed // 2
        return True

    def number(self, repeatable):
        for _ in range(self.dice.randrange(1, 3)):
            m = self.dice.randrange(1, 4)
            a = self.ask("INSERT INTO l (who) VALUES "
                         + ", ".join([f"({self.who})"] * m))
            self.ids += range(a.last_id, a.last_id + m)
        return True

    def one(self):
        repeatable = self.dice.random() < 0.6
        what = self.dice.choice((self.read, self.read, self.pay, self.pay,
                                 self.span, self.lock, self.move, self.both,
                                 self.number))
        self.raised, self.ids = 0, []
        self.view = self.first = None
        began = time.monotonic()
        try:
            self.ask("SET TRANSACTION ISOLATION LEVEL " + (
                "REPEATABLE READ" if repeatable else "READ COMMITTED"))
            alone = what == self.span and self.dice.random() < 0.4
            if not alone:
                self.ask("BEGIN")
                if self.dice.random() < 0.3:
                    first = self.whole()
                    self.first = first if repeatable else None
            stays = what(repeatable)
            if not alone:
                stays = stays and self.dice.random() > 0.1
                self.ask("COMMIT" if stays else "ROLLBACK")
            if stays:
                self.crowd.note(self.raised, self.ids, began, self.view)
                self.counts[what.__name__] += 1
        except Error as e:
            # A killed sort has an error of its own.
            code = 1317 if e.code == 1028 and "interrupt" in e.text else e.code
            if code not in ENDS:
                raise
            # The transaction goes back whole: the client does not commit.
            self.counts[code] += 1
            while self.session.ask("ROLLBACK").error:
                pass

    def run(self):
        try:
            while not self.crowd.over():
                self.one()
        except (Wrong, Error, Gone) as e:
            self.crowd.wrong.append("\n    ".join(
                [f"session {self.who}: {e}", *self.said]))
        except Exception:  # noqa: BLE001: told to the main thread
            self.crowd.wrong.append(traceback.format_exc())


class Crowd:
    def __init__(self, inst, engine, seed, seconds):
        self.sock, self.seed, self.wrong = inst.sock, seed, []
        self.wait = {"MYSUP": "mysup_lock_wait_timeout"}.get(
            engine, "innodb_lock_wait_timeout")
        self.mutex, self.kills = threading.Lock(), seed % 4 != 0
        self.raised, self.ids, self.views = 0, [], []
        table = f"(id INT PRIMARY KEY, {{}}) ENGINE={engine}"
        for sql in (
                "CREATE DATABASE d", "USE d", "CREATE TABLE t " + table.format(
                    "k INT NOT NULL, v INT NOT NULL, n INT NOT NULL, "
                    "b INT NOT NULL, KEY k (k), KEY kv (k, v)"),
                "CREATE TABLE o " + table.format("v INT"),
                "CREATE TABLE l (id INT AUTO_INCREMENT PRIMARY KEY, who INT "
                f"NOT NULL, KEY (who)) ENGINE={engine}",
                f"INSERT INTO t SELECT seq, seq % 6, 0, 0, {BALANCE} FROM "
                f"seq_0_to_{ACCOUNTS - 1}",
                f"INSERT INTO o SELECT seq, 0 FROM seq_0_to_{ACCOUNTS - 1}"):
            inst.sql(sql if sql.startswith(("CREATE DATABASE", "USE"))
                     else "USE d; " + sql)
        self.end = time.monotonic() + seconds

    def over(self):
        return self.wrong or time.monotonic() > self.end

    def note(self, raised, ids, began, view):
        with self.mutex:
            self.raised += raised
            self.ids += ids
            if view:
                self.views.append((began, time.monotonic(), view))

    def kill(self, players):
        """Kill what a session is at, now and then."""
        dice, session = random.Random(self.seed), Session(self.sock)
        while not self.over():
            time.sleep(dice.random() * 0.06)
            if self.kills:
                session.ask(f"KILL QUERY {dice.choice(players).session.id}")

    def play(self):
        players = [Player(self, who) for who in range(SESSIONS)]
        killer = threading.Thread(target=self.kill, args=(players,),
                                  daemon=True)
        for thread in [*players, killer]:
            thread.start()
        for player in players:
            player.join(max(0, self.end - time.monotonic()) + 60)
            if player.is_alive():
                self.wrong.append(f"session {player.who} hangs: "
                                  + "\n    ".join(player.said))
        killer.join(10)
        return sum((p.counts for p in players), collections.Counter())

    def check(self, session):
        """What is there at the end, against what the sessions were told."""
        def rows(sql):
            return [tuple(map(int, r)) for r in session.sql(sql)]

        def expect(what, got, expected):
            if got != expected:
                self.wrong.append(f"{what}: {got}, and not {expected}")
        got = rows(f"SELECT {COLUMNS} FROM t")
        expect("accounts", len(got), ACCOUNTS)
        expect("their sum", sum(r[4] for r in got), ACCOUNTS * BALANCE)
        expect("changes", sum(r[3] for r in got), self.raised)
        expect("numbers", [r[0] for r in rows("SELECT id FROM l ORDER BY id")],
               sorted(self.ids))
        for t in "tol":
            expect(f"CHECK TABLE {t}", session.sql(f"CHECK TABLE {t}")[-1][-1],
                   "OK")
        # Of any two views one has everything the other has: each row's counter
        # says how far it was. So the views' sums give their order.
        views = sorted((v for _, _, v in self.views),
                       key=lambda v: sum(v.values()))
        for a, b in zip(views, views[1:]):
            if any(a[i] > b.get(i, a[i]) for i in a):
                self.wrong.append(f"two views in no order: {a} {b}")
                break
        # And one that began after another had ended is not older.
        moments = [(began, 0, sum(v.values())) for began, _, v in self.views]
        moments += [(end, 1, sum(v.values())) for _, end, v in self.views]
        newest = 0
        for _, ends, n in sorted(moments):
            if ends:
                newest = max(newest, n)
            elif n < newest:
                self.wrong.append(f"a later view is older: {n} and {newest}")
                break


def main():
    server = sys.argv[1]
    plugin = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else
                             os.path.join(HERE, "..", "build"))
    seconds = float(sys.argv[3]) if len(sys.argv) > 3 else 40
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else random.randrange(10**6)
    engine = sys.argv[5] if len(sys.argv) > 5 else "MYSUP"
    shutil.rmtree(WORK, ignore_errors=True)
    inst = Instance(Flavor(server), WORK, "engine-crowd")
    inst.write_cnf([("skip-networking", None), ("plugin_dir", plugin),
                    ("plugin_maturity", "experimental"),
                    ("plugin-load-add", "ha_mysup.so")])
    inst.init()
    inst.start()
    try:
        crowd = Crowd(inst, engine, seed, seconds)
        counts = crowd.play()
        crowd.check(Session(inst.sock, "d"))
        status = inst.sql("SHOW GLOBAL STATUS WHERE Variable_name IN "
                          "('Mysup_lock_waits', 'Mysup_folds', "
                          "'Mysup_commits', 'Mysup_commit_groups')")
    finally:
        inst.stop()
        inst.cgroup.destroy()
    print(f"seed {seed}{'' if crowd.kills else ', nobody killed'}: "
          f"{crowd.raised} changes, {len(crowd.views)} views, "
          f"{len(crowd.ids)} numbers; " + ", ".join(
              f"{n} {what}" for what, n in counts.most_common()))
    print(", ".join(" ".join(row) for row in status))
    for w in crowd.wrong[:3]:
        print("WRONG", w)
    sys.exit(1 if crowd.wrong else 0)


if __name__ == "__main__":
    main()
