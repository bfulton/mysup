# The binary log in MySup's store

Built 2026-12-28. A server started with

```ini
log_bin
binlog_storage_engine=mysup
```

keeps its binary log in MySup's store and not in files. What a transaction did to the
tables and what the log says of it are then one commit, with one sync. MariaDB 12.3
has the interface for it, and InnoDB is the engine that used it so far.

## Why

A log in files is synced by the server and the tables by the engine: two syncs for
each transaction, whatever the engine ([`m4.md`](m4.md#what-the-binary-log-costs)).
And because a crash can come between the two, the transaction has to be prepared
first and looked up afterwards.

With the log in the store there is nothing between the two. A crash leaves both or
neither, no transaction of MySup's is prepared, and nothing is to be recovered.
([One of more than one engine](#transactions-of-other-engines) is another matter.)

## How it is kept

```text
ff ff ff ff ff <number>          an event group: which file it is of, where in it, its events
ff ff ff ff fe <id> <part>       a piece of a large one, written while its transaction ran
00 b <file>                      where a file begins, and the GTID state then
00 m <number>                    the GTID state before that group
00 o <id>                        whose the pieces with this id are
00 x <name>                      what the log says of an XA transaction
00 g                             every group below this number is deleted
```

- **A group is one record**, under a number that goes up by one. The numbers lie above
  every table's keys, and new ones go behind everything else. So the log soon has files of
  its own, which merging the tables does not touch: they are written once, but for the
  first few, which are merged with the last of the tables'.
  A reader asks for the next number and scans nothing.
- **There are no files.** The server names files and places in them, so each group says
  which file it is of and where it begins there. `binlog-000003.sup` is a number.
- **A large transaction** is written in pieces while it runs, as with InnoDB. The
  commit writes a record that names them. Pieces of one that was rolled back are
  deleted in the background, and those left by a crash at the next start.
- **GTID states** are written with the first group of a file and then once a
  mebibyte. A replica that connects, and a server that starts, look for the last state
  that is not too late, and read on from there.
- **A reader gets what is on the device** and nothing else. A replica can therefore not
  have a transaction that its primary loses in a crash.
- **A purge** forgets the files at once and deletes the groups in the background, a few
  at a time while others commit.

### Transactions of other engines

One of InnoDB's is prepared there first and then written to the log, by itself, and
then committed there. Its name stays in the store until InnoDB has its commit on the
device. After a crash InnoDB asks for the names of what it has prepared. The same goes
for XA transactions, and for those of more than one engine.

InnoDB may say that it has committed before that is on the device. So a thousand names
are collected, every engine is told to write down what it has, and then all thousand
are forgotten at once.

A transaction that changes an Aria table made with `TRANSACTIONAL=1` as well is the one case
that is not safe in a crash. Aria cannot prepare, and then the server prepares nobody and
commits one after the other: the log can have a transaction whose rows are not there. That
is so with the log in files and in InnoDB, too.

### When the disk is full

A commit for which there is no room fails. Neither its rows nor its events are there, the
client is told, and the server goes on. Two kinds of commit cannot be refused, because
somebody relies on them already:

- **`XA COMMIT` of a prepared transaction.** The client was told that it can be committed.
- **A transaction that a replica applies beside others.** The server lets the next one go
  as soon as this one has its place in the log, and does not wait for more. The replica's
  position is then behind both, and it would never ask for this one again.

MySup keeps 8 MiB of the disk aside. As long as that is whole, a mebibyte of such commits
may be in the line, and what is kept is for them. Where it is not whole, or they are
larger, the next transaction is let go only when this one is done. If one of them cannot be
written in spite of that, for example because the device fails, the server stops, and its
next start goes on from what is there. A replica whose disk was full stops with an error,
as it should, and has every transaction once there is room and it is started again.

With `gtid_strict_mode` on, `START SLAVE` is not enough for that, and the replica's server has
to be started again: MariaDB counts a transaction before it asks any log to take it, and does
not accept the same number a second time.

What a replica applies behind a transaction that found no room is refused with it, until
that one has come again. The server says of a transaction that failed that it is over, just as of
one that committed, and lets the next one go. If that one were written, the log would
have the two the other way round, or never have the first.

### Three things about the server

- **InnoDB's `commit_ordered` writes to InnoDB's own log** as soon as any engine keeps the
  log, whichever that is. With the log in MySup the server stood still at the first
  transaction of InnoDB's. MySup takes that call away from the other engines when it has the
  log. They commit in `commit()` then, after the log is on the device.
- **The log is asked for a group after the engines' `commit_ordered`**, not in it. So MySup
  only notes there whose turn it is, and gives the changes and the group into the line
  together in the call that follows, under the same lock of the server's.
- **A statement can fill two of the server's caches**, one for tables with transactions and
  one for those without: with a trigger that writes into a MyISAM table, an `UPDATE` of two
  tables, or a sequence. The engine is given one of them, and has to ask for the other.
  InnoDB does so only if the transaction is its own. So with the log in InnoDB and the tables
  in another engine, MariaDB 12.3.4 loses what such a statement did to the table without
  transactions. With the log in MySup it is there, whatever engine the tables are in.

## What a client sees

As with the log in InnoDB: replicas have to use GTIDs, and `mariadb-binlog` reads from the
server (`-R`, with a GTID to start at), as there is no file to open. `PURGE`, `FLUSH` and
`RESET`, `max_binlog_size`, `binlog_expire_logs_seconds` and `max_binlog_total_size` do what
they do there. The differences:

| | the log in InnoDB | the log in MySup |
|---|---|---|
| `binlog_format` | any | rows, for MySup's tables: they allow no other |
| `SHOW BINARY LOGS` | sizes of files | sizes 0 |
| `SHOW BINLOG EVENTS` | places of events | 0 |
| `PURGE`, `RESET MASTER` while a transaction that has written to the log runs or is prepared | refused | done; what the transaction wrote stays with it |
| `--binlog-directory` | another directory | the server does not start |

And two things to know:

- **Where the log is may be changed after an orderly stop**, and not after a crash: the log
  has the names by which other engines recover, and only the server that finds it there
  asks for them.
- `innodb_flush_log_at_trx_commit=0` with tables in InnoDB and the log in MySup: a crash
  may lose rows that the log has. InnoDB's own log would lose both. MySup syncs its commits
  always.

## What it gives

sysbench's writing tests, each server with its own way to keep the log.

**In memory**, a million rows, by turns on 2027-01-01, InnoDB with [the best settings found for
it](m5.md#innodbs-best): four servers up together, 30 rounds of 3 s over three starts, with the interval
that holds the mean 19 times in 20 ([`tables/m5-binlog.md`](tables/m5-binlog.md)). Transactions a second:

| Test | Clients | MySup, log inside | InnoDB, log inside | InnoDB, log in files | MySup over InnoDB, both inside | MySup inside over InnoDB in files |
|---|---|---|---|---|---|---|
| `oltp_write_only` | 1 | 1,632 | 1,567 | 1,048 | +4% [0%, +8%] | +55% [+50%, +61%] |
| `oltp_write_only` | 4 | 4,861 | 4,813 | 3,296 | +1% [-2%, +3%] | +47% [+44%, +51%] |
| `oltp_read_write` | 1 | 556 | 537 | 469 | +3% [+2%, +5%] | +18% [+16%, +21%] |
| `oltp_read_write` | 4 | 1,743 | 1,790 | 1,371 | -2% [-6%, +2%] | +27% [+23%, +31%] |
| `oltp_update_index` | 1 | 5,662 | 5,001 | 2,463 | +13% [+8%, +19%] | +129% [+116%, +142%] |
| `oltp_update_index` | 4 | 11,141 | 11,136 | 5,740 | 0% [-4%, +4%] | +94% [+86%, +102%] |
| `oltp_update_non_index` | 1 | 5,309 | 5,578 | 2,563 | -5% [-10%, 0%] | +108% [+95%, +123%] |
| `oltp_update_non_index` | 4 | 11,901 | 13,656 | 6,123 | -13% [-16%, -9%] | +95% [+86%, +104%] |
| `oltp_insert` | 1 | 5,652 | 6,012 | 2,800 | -6% [-11%, -2%] | +101% [+92%, +111%] |
| `oltp_insert` | 4 | 12,296 | 13,825 | 6,687 | -11% [-15%, -8%] | +83% [+77%, +90%] |

On 2026-12-30 ([`tables/m4-turns-log.md`](tables/m4-turns-log.md)) MySup had stood 4 points better in the
mean where both logs are inside. [That is the hour](m5.md#from-one-run-to-the-next).

**Past memory**, 16 million rows under 1 GiB, three passes on 2027-01-02, InnoDB with its best settings there
too, with one client and with four ([`m5.md`](m5.md#the-binary-log-past-memory) has each pass):

| Test | MySup over InnoDB, both inside | MySup inside over InnoDB in files |
|---|---|---|
| `oltp_write_only` | +21%, +51% | +72%, +75% |
| `oltp_read_write` | +14%, +19% | +20%, +25% |
| `oltp_update_index` | +42%, +70% | +109%, +114% |
| `oltp_update_non_index` | +11%, +29% | +81%, +95% |
| `oltp_insert` | -6%, -12% | +82%, +77% |

- **Most of the gain in memory is of keeping the log in an engine at all**, and InnoDB has it too:
  its own writes go up by 15% to 123% when its log moves inside.
- **In memory the two engines are then level in the mixed tests**, or MySup is ahead by 3% and 4%. Of the
  tests whose transaction is one row, it is 13% ahead at updates of an indexed column with one client,
  and level with four. **It is behind at inserts, by 6% and 11%, and at updates of a plain column, by 5%
  and 13%.** A transaction of these two takes MySup 6% to 7% more CPU, some 7 µs, where without the log
  they take about the same; in the other tests it takes MySup 3% to 21% less. The rest is waiting.
- **Past memory MySup is ahead with the log inside both, but for the inserts.** It writes less: for a
  transaction of `oltp_write_only` 15 to 18 KiB where InnoDB writes 100 to 105, and for one of
  `oltp_update_index` 7 to 8 against 44 to 47. With four clients [the disk's limit](m5.md#the-disk-here) has a part in
  three of the leads: where it left InnoDB alone they were 16%, 52% and 6%.
- **The log costs MySup** 2% to 6% there with one client. With four it is 9% of `oltp_read_write`, 17%
  of `oltp_write_only` and 20% of `oltp_update_index` (M4, [`tables/m4-final.md`](tables/m4-final.md)).
- **With both logs in the server's files**, MySup is 14% to 42% ahead of InnoDB past memory in the mixed tests and
  at updates of an indexed column, level and 11% ahead at updates of a plain one, and 5% and 7% behind at
  inserts.

### Where a commit waits in memory

Four clients that insert, the log inside, timed step by step (looked at and not kept as rows). About
1.7 transactions share a commit, and one commit after the other takes 92 µs:

| Step | |
|---|---|
| the sync | 67 to 71 µs |
| the thread that makes the next commit is woken | 14 µs |
| the rows and the events are put into supdb and written to its log | 8 to 9 µs |

By what the disk was given to write in the runs above, a round is 98 µs in MySup and 83 in InnoDB.
InnoDB's sessions write their changes to its log side by side, where MySup has one thread at a time do
it: that is 8 of the 15 µs between them, and where the others go is not known. So there is less
than a tenth to be won by it.

Letting the next group sync while the one before it still does is no way out. In a small program
that does nothing but write and sync on this disk, two syncs at a time cost 4 clients a sixth of
their commits and 16 a twentieth, and a sync for each client by itself a third and more than half.

### Why the log costs more past memory

supdb collects writes in memory and writes them out in one small file for each range of keys.
The log fills the memory three times as fast, so the tables' share of each small file is thin.
Four small files over a range used to be merged with that range's table file, whatever their size,
and 1.4 MB of changes had a table file of 45 MB written again. Over three minutes that was 10.1 GB
written again for 590 MB of changes, and 3.3 GB for 276 MB without the log.

supdb's branch now merges small files with each other first, until together they are a quarter of
the table file or of its keys. Updates of an indexed column, four clients, the log inside, the same
table by turns with supdb before and after, twice for three minutes:

| | before | after |
|---|---|---|
| transactions a second | 8,661 and 9,249 | 9,328 and 10,222 |
| written a transaction | 25.2 and 23.9 KB | 8.8 and 8.4 KB |
| CPU a transaction | 205 and 188 µs | 175 and 156 µs |

In one-minute runs the writes and the CPU go down as much, and the throughput is level. In memory
nothing changes. Without the log the tables' share is larger, and there was less to save.

In memory, with one client, the log costs an update of one row 18 µs of CPU. 10 of them are the
server's, which makes the events and copies them into the group, 3 are MySup's commit, and 5 are
writing memory out and merging.

## What was tried to make it faster

A commit of one client is the server's work, a write and a sync. With several clients
one of them commits for all who wait, and how long a round takes decides. At four
clients on this machine a round of about 90 µs was 60 of sync, 10 of commit, and 16 to 18
of waking the next to go. What helped:

- **The next in line is woken before those who have their answers.** Waking a thread takes
  about 13 µs here, which is more than the commit. Both were done in the wrong order,
  also without a log.
- **supdb's upkeep thread is not started.** MySup has switched off the one thing it looks
  after, but it looked after every commit all the same: 5 to 8 µs of CPU a transaction.
  Also without a log.
- **Names are forgotten a thousand at a time**, not one by one.

What did not help, and was not kept:

- **Letting the next group commit while the last one syncs**: 20% slower at four
  clients. The groups got smaller and the syncs more.
- **supdb's log written past the page cache**: between 1% slower and 5% faster, in a trial too
  short to tell them apart. A longer one without the binary log had it
  [about 3% faster at inserts](m5.md#why-inserts-are-behind).
- **Writing memory out at 128 MiB instead of 32**: updates 6% slower, inserts 12% faster.
- **Keeping the events only in supdb's write-ahead log**, as RocksDB lets one do. It would
  save the copy in memory and its way to a file, which is 3 of about 94 µs of CPU.

What it costs still: the store writes about 2.5 KB for an update of one row, with events
of 650 bytes, against 0.4 KB without the log. Each time memory is written out it is mostly log, so
the tables' part of it is small, which costs what is said [above](#why-the-log-costs-more-past-memory).

## How it is tested

- [`engine/tests/binlog.py`](../engine/tests/binlog.py): the same statements with the log in
  InnoDB and in MySup give the same events, also after a kill, and also those that change
  tables with transactions and without. Then purge, reset, reading as a replica does,
  domains that are taken out of the state and stay out over a kill, and the names of what
  InnoDB has prepared, which are forgotten only once InnoDB's own log is on the device.
  `binlog.py suite` runs the server's own 56 tests of a log in an engine. 29 of them pass
  with the tables in InnoDB, and 24 with the tables in MySup.
  [`binlog_differs.txt`](../engine/tests/binlog_differs.txt) has the reason for every other
  one: most open InnoDB's files.
- [`engine/tests/phases.py`](../engine/tests/phases.py): killed at each step of a commit, of
  one engine and of two, and of an XA transaction; replicas of a primary that is killed again
  and again; every transaction that was answered counted. And a replica that applies in
  parallel and finds no room for every 40th transaction: its log has all of the primary's, each
  once and in the same order. That one was written after the full disk had shown a fault: the
  transactions behind a refused one were written now and then.
- [`engine/tests/full.py`](../engine/tests/full.py) with `log` and `replica`: the disk is filled
  to the last byte again and again under a server that keeps its log, and under a replica that
  applies up to eight transactions at a time. In the end a replica that read the log has the
  same rows.
- [`engine/core/power`](../engine/core/power/): power cuts and failing disks with a dozen
  threads at work. In every other round the log is in the store, one thread purges and resets it, and
  two follow it. Afterwards the log has what the tables have, and everything that
  anybody had read.
- The core's own tests, 164 with those of the tables, with random transactions, savepoints,
  purges, failures and restarts against a model.
