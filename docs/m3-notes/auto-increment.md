# AUTO_INCREMENT for MySup

A proposal for M3. The design page has one sentence on it: "AUTO_INCREMENT comes last in M3". The code can come last. One
part cannot: **where the counter is stored belongs to the store's format**, and today's layout has no place for it.

Contents: 1 the proposal in short, 2 what the server asks of an engine, 3 what InnoDB answers, 4 the design, 5 differences
to add to the list, 6 tests.

Server lines are of MariaDB 12.3.4. Runs were made on the built 12.3.4 with InnoDB and MyRocks at their defaults. Files
named here are beside this one.

## 1. In short

- Each table has a counter in memory, the next value to be given, under a small mutex of its own.
- Every group that moves the counter writes it to the store in the same batch as its rows. So after a crash it is above
  every id that is there.
- `get_auto_increment` takes values from the counter for good. A rollback gives none back.
- There is no table lock for it. This is InnoDB's lock mode 2, and it is right for MySup because its changes go to the
  binary log as rows.
- The numbers are InnoDB's. A model of the server's side and of this proposal gives the counter, the ids and the error
  that InnoDB gave in all 41 steps of section 3 (`ai_model.py`).

## 2. What the server asks

| What | Where | What the engine does |
|---|---|---|
| The flag | `HA_NO_AUTO_INCREMENT` makes the server refuse the column (`sql_table.cc:3497`) | take it out of `table_flags()`. Leave `HA_AUTO_PART_KEY` out: the server then refuses a column that is not first in its key |
| A row without an id | the engine's `write_row` calls `update_auto_increment()` where `table->next_number_field && buf == table->record[0]` (InnoDB: `ha_innodb.cc:7977-7996`) | return its error |
| Values | `get_auto_increment(offset, increment, wish, &first, &got)` (`handler.h:4633`), called when the values reserved for the statement are used up (`handler.cc:4697-4755`) | give `got` values from `first` on |
| The wish | the rows announced by `ha_start_bulk_insert(n)`, else the rows in VALUES, else 1, 2, 4 and so on up to 65,535 | see 4.3 |
| Failure | `first == ULONGLONG_MAX` becomes `HA_ERR_AUTOINC_READ_FAILED`; a value the column cannot hold becomes `HA_ERR_AUTOINC_ERANGE` (167) | |
| The default | reads the last key with `ha_index_last` and reserves without end (`handler.cc:4905-4984`) | **must be overridden**. MySup has no last key, and two sessions would get the same values |
| `info(HA_STATUS_AUTO)` | read by SHOW TABLE STATUS, `information_schema`, ALTER (`sql_table.cc:8778`), DELETE of a period | set `stats.auto_increment_value` |
| SHOW CREATE TABLE | `update_create_info` (`ha_innodb.cc:11729`) | the same value, unless the statement gave one (`HA_CREATE_USED_AUTO`) |
| CREATE ... AUTO_INCREMENT=n, and every ALTER by copy | `create()` finds n, or the old table's counter, in `info->auto_increment_value`; 0 means 1 | begin there. The rows an ALTER copies then raise it |
| TRUNCATE | the default `truncate()` calls `reset_auto_increment(0)`; an engine that recreates the table gets a `create()` with 0 | begin at 1 |
| DELETE without WHERE | row by row | the counter stays |
| Statement-based logging | `autoinc_lock_mode_stmt_unsafe()` (`handler.h:5639`) | does not matter once `HA_BINLOG_STMT_CAPABLE` is gone from `table_flags()`, as the page's difference 1 asks. It is still there today |

## 3. What InnoDB answers

The statements are in `ai_InnoDB.sql`, the answers in `ai_InnoDB.out` and `ai_RocksDB.out`. "Next" is the counter after the
step. MyRocks is given where it differs.

| Step | Next | Ids it gave | MyRocks |
|---|---|---|---|
| table made with `AUTO_INCREMENT=7` | 7 | | |
| one row | 8 | 7 | |
| two rows, rolled back | 10 | | |
| one row | 11 | 10 | |
| an explicit 20 | 21 | | |
| an explicit 30, rolled back | 31 | | |
| VALUES (null), (40), (null) | 42 | 31, 41 | |
| INSERT IGNORE of 20, which is there | 42 | | |
| INSERT IGNORE (null), (20), (null) | 45 | 42, 43 | 44 |
| ON DUPLICATE KEY UPDATE of 20, another column | 45 | | 44 |
| ON DUPLICATE KEY UPDATE that moves 20 to 60 | 61 | | |
| REPLACE of 60, then of a new 70 | 61, 71 | | |
| UPDATE 70 to 90, then 90 to 5 | 91, 91 | | |
| an explicit -3 | 91 | | |
| INSERT ... SELECT of five rows | 98 | 91 to 95 | 96 |
| DELETE without WHERE (one row more before it) | 99 | 98 | 97 |
| TRUNCATE | 1 | | |
| ALTER ... AUTO_INCREMENT=50, over ids 1 and 2 | 50 | | |
| ALTER ... AUTO_INCREMENT=5, over a highest id of 50 | 51 | | |
| ALTER by copy after three rows were rolled back at 52 | 55 | | |
| CREATE ... LIKE | 1 | | |
| CREATE ... SELECT of ids up to 55 | 56 | | |
| CREATE ... SELECT that numbers five rows | 8 | 1 to 5 | 6 |
| increment 10, offset 5: two rows | 25 | 5, 15 | 16 |
| the same: an explicit 26, then one row | 45 | 35 | 36 |
| TINYINT at 127: one row | 128 | 127 | 127 |
| TINYINT past its end: one row | 128 | error 167 | error 1062 |
| an explicit 0 under `NO_AUTO_VALUE_ON_ZERO` | unchanged | 0 is stored | |

After a restart (`ai2.sql`). `kill -9` and a clean stop gave InnoDB the same counters.

| Table | Running | InnoDB after | MyRocks after |
|---|---|---|---|
| three rows, then two rolled back | 6 | 6 | **4** |
| three rows, the last two deleted | 4 | 4 | 4 |
| `AUTO_INCREMENT=100`, no row | 100 | 100 | 100 |
| id 1 moved to 50 and then to 5 | 51 | 52 | 51 |
| three rows, then INSERT IGNORE (2), (null), (3) | 7 | 5 | 5 |
| INSERT ... SELECT of five | 8 | 6 | 6 |
| three rows, then two in a transaction still open | 6 | 6 | **4** |

So neither engine keeps the whole counter over a restart. What both keep is that it stands above every id in the table.

## 4. The design

### 4.1 In memory

In the core's table object: `next`, the next value to be given (at least 1), and `saved`, what the store has. Both under one
mutex a table, held for a few instructions. Values are unsigned 64 bits. `next` may stand one step past the column's
greatest value: that is how the end is noticed (TINYINT: 128).

### 4.2 In the store

```
00 r <id>     a table's rows and its next AUTO_INCREMENT value, 8 bytes each
```

`<id>` is the primary key's index id, as for `00 c`, which keeps what ANALYZE counted and is written by ANALYZE alone.

- **The leader writes it in the group's own batch**, once for each table of the group whose rows or counter moved. It reads
  `next` under the mutex as it stages the batch. That may be more than the group used, never less: a row's id was taken
  from the counter, or raised it, before the row went into a buffer.
- **The rows it writes are those after this group**: the count in memory and what the group adds. The count in memory
  itself moves only when the group is published. Written as it is in memory, it would be one group behind for ever.
- So at every point a crash can fall on, `next` is above every id in the store. That is the one thing that must hold.
- A failed group writes nothing, and `saved` stays as it was.
- CREATE writes the record with the dictionary's entry. TRUNCATE and DROP delete the old id's in the same commit.
- `mysup_stop` writes it for every table where `next != saved`. After a clean stop nothing is lost.
- At the start it is read with the dictionary. No table is searched for its greatest id.

It takes the place of the row count the page writes "with a commit at most once a second", and mends that too: the count
is then exact after a crash. The cost is one put of some 30 bytes a group for each table that gained or lost rows or used
ids. sysbench's update tests write none, and `oltp_write_only`, which deletes an id and inserts it again, none either.

**This has to be settled before the format is.** Written once a second, or by the next commit that comes along, the counter
could stand below an id that was committed and answered. The next insert would then be 1062 for a client that gave no id.

### 4.3 Taking values

```
reserve(offset, increment, n, max):
    under the mutex
    if offset > increment: offset = 0                    as the server does
    first = the least value >= next that is offset + i * increment
    if first > max: answer first, change nothing          the server makes it error 167
    next  = first + n * increment                         stop at 2^64 - 1
    answer first
```

`n` is not always the server's wish. InnoDB takes over a wish only where nothing is left of the last one, and counts down
a row at a time (`trx->n_autoinc_rows`, `ha_innodb.cc:17365-17394`, `:8024`). That is why VALUES (null), (40), (null) ends at
42: the server's second wish is two, and one row is left. The plugin does the same with one number for each session:

- `get_auto_increment`: where `left == 0`, `left = max(wish, 1)`. Reserve `left`.
- `write_row`, after each row whose id was the server's business: `left -= 1` where it is above 0.
- the end of a statement: `left = 0`.

Values reserved and not used are gaps, as in InnoDB. `release_auto_increment()` stays empty.

### 4.4 Values the client gives

`raise(value, offset, increment, max)`: where `value` is not above `max`, `next` becomes the least fitting value above it, if
that is more than it was. Negative values are above `max` once read as unsigned, and so are left out.

| Where | When |
|---|---|
| `write_row` | after the row went into the buffer |
| `write_row`, a duplicate | in REPLACE, INSERT ... SELECT, REPLACE ... SELECT and LOAD ... REPLACE (`ha_innodb.cc:8035-8050`) |
| `update_row` | where the column is in the write set, also from ON DUPLICATE KEY UPDATE (`ha_innodb.cc:8842-8880`) |

It is raised at once and not at COMMIT, so a rollback leaves it raised. A row must have raised the counter before its
transaction can commit, or 4.2 does not hold.

### 4.5 Between sessions

A statement takes its mutex once for a VALUES list, so the ids of one list follow each other. An INSERT ... SELECT takes
several blocks, and another session's may lie between them. InnoDB's default, lock mode 1, holds a table lock to the end
of such a statement, so that its ids follow each other. MySup does as lock mode 2 does. That matters to a statement-based
binary log, which MySup does not have, and to a client that works out the ids of an INSERT ... SELECT from
`LAST_INSERT_ID()` and the row count.

### 4.6 The calls

`mysup_table_create(..., next, replace)`, `mysup_auto_reserve`, `mysup_auto_raise`, `mysup_auto_next`: see `interface.md`. In the
plugin, `write_row` begins with

```cpp
if (table->next_number_field && buf == table->record[0])
{
  if (int error= update_auto_increment())
    return error;              // before the key is made: the id is part of it
  counted= true;
}
```

A column that leads a secondary key and is not the primary key needs nothing more.

### 4.7 The harness

`--auto_inc=off` goes from MySup's load (`bench/mysupbench/plan.py:167`), so that both engines have the same table.
`oltp_insert` then runs as it is: it sends id 0 (`oltp_insert.lua:54-59`).

## 5. For the list of differences

1. The ids of one INSERT ... SELECT may have another session's between them (InnoDB's lock mode 2; its default is 1).
2. After a crash, ids that were given out and never committed can be given out again, as MyRocks does. InnoDB kept them
   in the runs above.
3. The counter after a restart can differ from InnoDB's in the gaps (rows 4, 5 and 6 of the restart table). After a clean stop
   MySup's is what it was.

## 6. Tests

- The table of section 3 as a script for both engines, compared step by step. The restart table with `kill -9`, and with a
  clean stop.
- **The rule of 4.2, under crashes.** Many sessions insert without an id and with explicit ones, some roll back. Cut the
  power, or kill the server, at any point. After the start the counter is above the greatest id, and an insert without
  an id succeeds. A build that writes the record in a commit of its own must fail this test.
- The core alone: sessions reserve and raise at once; no value is given twice, and each block follows the offset and the
  increment.
- The end of TINYINT, of BIGINT UNSIGNED, and an increment that steps over the end.
- LAST_INSERT_ID after VALUES lists, INSERT IGNORE and ON DUPLICATE KEY UPDATE.
- A TRUNCATE, an ALTER and a RENAME, each followed by a crash.
- MariaDB's own: `storage_engine` (`autoincrement`, `autoinc_vars`, `autoinc_secondary`, `tbl_opt_ai`, `truncate_table`), `innodb`
  (`innodb-autoinc`, `autoinc_persist`, `innodb-alter-autoinc`, `innodb-autoinc-44030`), `main.auto_increment_ranges_innodb`, `rocksdb`
  (`autoinc_vars`, `autoinc_vars_thread`, `autoinc_crash_safe`, `autoinc_debug`).