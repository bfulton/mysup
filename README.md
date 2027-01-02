# MySup

A MySQL storage engine built on [supdb](https://github.com/bfulton/supdb), in
the way MyRocks is built on RocksDB.

**Goal:** double-digit throughput gains over InnoDB on sysbench, where an
engine can make them, on the same server and host.

## Status

MySup has transactions as InnoDB has them (M3), and a server can replicate
from it (M4): row locks, InnoDB's isolation and its errors, commits in groups
with one sync, recovery after a crash, prepared transactions and XA, a binary
log that agrees with the tables, schema changes with writes going on, and
statistics kept for the optimizer. A client written for InnoDB gets the same
answers, but for eight differences that [`docs/m3.md`](docs/m3.md) lists.

Against InnoDB on MariaDB 12.3.4, with sysbench, one client and four, no binary log
([`docs/m5.md`](docs/m5.md) has every figure and how sure it is):

| | Table larger than memory | Table in memory |
|---|---|---|
| Reads, 12 tests | 9 ahead, 6% to 43%; 3 about level, 1% to 4% | 10 ahead, 14% to 141%; 2 about level, 2% and 4% |
| Reads and writes mixed | +18%, +20% | +3%, -1% |
| Writes: `oltp_write_only` | +24%, +148%* | +5%, +4% |
| Updates of an indexed column | +52%, +103%* | +15%, -2% |
| Updates of a plain column | +14%, +103%* | +3%, -6% |
| Inserts | -7%, -8% | -4%, -7% |

All of it is of 2027-01-01, against InnoDB with the settings that were found to be its best here,
and both servers held to the same memory ([`docs/m5.md`](docs/m5.md)). Until then InnoDB had a cache
that left a quarter of its memory unused past memory, and the reads there stood at 9% to 45%.
With the table in memory a write is mostly the wait for the log to reach the disk, and there the two
are about level.

**\* These are mostly the disk's doing.** This machine's disk takes random writes at full speed
only for a time. With four clients that only write, InnoDB was held back by that in all or a part
of eight runs of nine, and MySup, which writes in order, in none. In the one that was free of it
MySup was 53% ahead (updates of an indexed column). Measured again at READ COMMITTED, when the
disk let most runs be, the three were 14% to 20%, 51% to 88% and 39% ahead
([`docs/m5.md`](docs/m5.md#at-read-committed)).

With the binary log on, MySup can keep it in its own store
(`binlog_storage_engine=mysup`), where a transaction and its events are one commit
([`docs/binlog.md`](docs/binlog.md)). Against InnoDB with the log in the server's files, which
is the default, that is 20% to 114% ahead past memory and 18% to 129% in memory. InnoDB can keep
the log inside too. Against that MySup is ahead past memory by 11% to 70%, and 6% and 12% behind at
inserts. In memory it is level in the mixed tests, level to 13% ahead at updates of an indexed
column, and 5% to 13% behind at inserts and updates of a plain one.

Over ten minutes of writes on end, with a table larger than memory and four
clients, MySup did 2.7 times InnoDB's mixed writes and 2.3 times its updates
of a plain column (M3, against InnoDB as it was set then).

[`ROADMAP.md`](ROADMAP.md) has what is left, with five improvements to supdb.

The goal was against both InnoDB and MyRocks until 2026-11-27. MyRocks'
rows and its arms in the harness stay as a reference.

| where | what |
|---|---|
| [`ROADMAP.md`](ROADMAP.md) | what is left: the milestones, and what supdb could do better |
| [`docs/brief.md`](docs/brief.md) | the project brief: what is decided, what is open, the design, the milestones |
| [`docs/baselines.md`](docs/baselines.md) | M0: the goal as registered, what InnoDB measures, what that changes in the brief |
| [`docs/supdb-rows.md`](docs/supdb-rows.md) | supdb alone on sysbench's rows, against InnoDB's own code |
| [`docs/m1.md`](docs/m1.md) | M1: the read path against InnoDB, in memory and under the limit, and what supdb needs |
| [`docs/m2.md`](docs/m2.md) | M2: what supdb needed, one item at a time, and the reads under the limit after it |
| [`docs/m3.md`](docs/m3.md) | M3: transactions: what a client gets, the design, how it is tested, and reads and writes against InnoDB |
| [`docs/m4.md`](docs/m4.md) | M4: prepared transactions, the server's binary log, altering tables, and what the optimizer is told |
| [`docs/binlog.md`](docs/binlog.md) | the binary log in MySup's store |
| [`docs/m5.md`](docs/m5.md) | M5, under way: InnoDB's best settings, both engines held to the same terms, and every test against it again |
| [`docs/tables/`](docs/tables/) | every table, drawn from the rows |
| [`docs/servers.md`](docs/servers.md) | MySQL or MariaDB: what was read, with sources |
| [`engine/`](engine/) | the engine: a C++ plugin for the server and a Rust core on supdb |
| [`bench/`](bench/) | the harness, its rows under `bench/runs/`, and how a row becomes a number |
| [`bench/supdbrows/`](bench/supdbrows/) | the program that measures supdb with no MySQL |

## Reproducing the baselines

On Ubuntu 24.04, as root, on a host doing nothing else:

```sh
sh bench/setup.sh
cd bench && python3 -m mysupbench run --condition smoke --arms innodb
```

[`bench/README.md`](bench/README.md) has the full runs and what each
measures.
