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
([`docs/m4.md`](docs/m4.md#how-fast-it-is) has every figure and how sure it is):

| | Table larger than memory | Table in memory |
|---|---|---|
| Reads, 12 tests | all ahead, 9% to 45% | 11 ahead, 7% to 107%; one cannot be told |
| Reads and writes mixed | +30%, +42% | +6%, -4% |
| Writes: `oltp_write_only` | +26%, +150% | +7%, +8% |
| Updates of an indexed column | +72%, +194% | +15%, +10% |
| Updates of a plain column | +34%, +97% (M3) | +3%, -3% |
| Inserts | -4%, -5% (M3) | 0%, -6% |

**Three of these are not one figure but two.** This machine's disk takes random writes at
full speed only for a time, and with four clients that only write past memory InnoDB was held
back by that in about half of the runs, and MySup, which writes in order, in none. Where
InnoDB was not held back MySup was 64% to 90% ahead in `oltp_write_only`, 75% to 119% in updates
of the indexed column and 12% to 19% in those of a plain one; where it was, 134% to 292%.
InnoDB also had a cache that left a quarter of its memory unused. Both are in
[`docs/m5.md`](docs/m5.md), and all of it is being measured again.

With the binary log on, MySup can keep it in its own store
(`binlog_storage_engine=mysup`), where a transaction and its events are one commit
([`docs/binlog.md`](docs/binlog.md)). Against InnoDB with the log in the server's files, which
is the default, that is 30% to 135% ahead past memory and 21% to 139% in memory. InnoDB can keep
the log inside too. Against that MySup is 29% to 117% ahead past memory and about level in it, with
inserts at four clients 9% behind.

Over ten minutes of writes on end, with a table larger than memory and four
clients, MySup did 2.7 times InnoDB's mixed writes and 2.3 times its updates
of a plain column (M3).

[`ROADMAP.md`](ROADMAP.md) has what is left, with four improvements to supdb.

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
