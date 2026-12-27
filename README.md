# MySup

A MySQL storage engine built on [supdb](https://github.com/bfulton/supdb), in
the way MyRocks is built on RocksDB.

**Goal:** double-digit throughput gains over InnoDB on sysbench, where an
engine can make them, on the same server and host.

## Status

M3, transactions, is built: row locks, a write buffer with savepoints,
InnoDB's isolation and its errors, commits in groups with one sync, and
recovery after a crash. A client written for InnoDB gets the same answers,
but for nine differences that [`docs/m3.md`](docs/m3.md) lists. Its write
tests are not measured against InnoDB yet, in runs that count.

The read tests are, as of M2, in runs where both servers take turns. With a
table larger than memory MySup is ahead of InnoDB in all twelve cells, by 6%
to 45%, and by ten points or more in ten of them
([`docs/m2.md`](docs/m2.md)). In memory it was ahead in all twelve in M1, by
double digits in ten ([`docs/m1.md`](docs/m1.md)). The server is MariaDB
12.3.4 for now.

Not there yet, and M4: prepared transactions, the binary log, and statistics
kept for the optimizer.

The goal was against both InnoDB and MyRocks until 2026-11-27. MyRocks'
rows and its arms in the harness stay as a reference.

| where | what |
|---|---|
| [`docs/brief.md`](docs/brief.md) | the project brief: what is decided, what is open, the design, the milestones |
| [`docs/baselines.md`](docs/baselines.md) | M0: the goal as registered, what InnoDB measures, what that changes in the brief |
| [`docs/supdb-rows.md`](docs/supdb-rows.md) | supdb alone on sysbench's rows, against InnoDB's own code |
| [`docs/m1.md`](docs/m1.md) | M1: the read path against InnoDB, in memory and under the limit, and what supdb needs |
| [`docs/m2.md`](docs/m2.md) | M2: what supdb needed, one item at a time, and the reads under the limit after it |
| [`docs/m3.md`](docs/m3.md) | M3: transactions: what a client gets, the design, how it is tested |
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
