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
  every table's keys. New ones go behind everything else, so merging the tables
  does not touch the log, and most of its files are never written a second time.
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

sysbench's writing tests, each server with its own way to keep the log: throughput of MySup with
the log inside, with one client and with four. Runs are under
[`bench/runs/m4-inside/`](../bench/runs/m4-inside).

In memory, a million rows, three passes:

| Test | against InnoDB with the log inside InnoDB | against InnoDB with the log in files, which is the default |
|---|---|---|
| `oltp_write_only` | +10%, +2% | +60%, +39% |
| `oltp_read_write` | +2%, +3% | +14%, +33% |
| `oltp_update_index` | +12%, +7% | +121%, +111% |
| `oltp_update_non_index` | -8%, +4% | +74%, +102% |
| `oltp_insert` | -4%, -7% | +94%, +91% |

Data larger than memory, two passes:

| Test | against InnoDB with the log inside InnoDB | against InnoDB with the log in files |
|---|---|---|
| `oltp_write_only` | +6%, +30% | +29%, +84% |
| `oltp_read_write` | -14%, +15% | -6%, +15% |
| `oltp_update_index` | +42%, +35% | +96%, +30% |

- **Most of the gain is of keeping the log in an engine at all**, and InnoDB has it too: its own
  writes in memory go up by 12% to 104% when its log moves inside.
- **In memory the two engines are then about level.** The sync is most of a transaction and both
  make one. Only updates of an indexed column with one client, and `oltp_write_only` with one,
  are 10% ahead or more, and inserts are behind.
- **Two passes past memory are few.** The four-client ratios moved between -1% and +71% from one
  pass to the other for `oltp_write_only`, and between +20% and +52% for `oltp_update_index`.
- **Past memory the log costs MySup more than it costs InnoDB** with four clients: updates of an
  indexed column run at 55% of what they do without a log, InnoDB's at 74%.

### Why the log costs more past memory

supdb collects writes in memory and writes them out in one small file for each range of keys.
Four small files over a range are merged with that range's table file, whatever their size. The log
fills the memory three times as fast, so the tables' share of each small file is thin: 1.4 MB of
changes had a table file of 45 MB written again. Over three minutes that was 10.1 GB written again
for 590 MB of changes, and 3.3 GB for 276 MB without the log. While such a round runs, 10
to 20 seconds, the server makes 2,500 to 6,500 transactions a second, and between rounds 9,300
to 13,000.

A run of 30 seconds sees one round or none, so the 55% above says as much of when a run began as of
the engine. Over three minutes MySup with the log inside makes 80% of what it makes without.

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
- **supdb's log written past the page cache**: between 1% slower and 5% faster, which is
  within what two runs differ by.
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
