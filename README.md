# MySup

A MySQL storage engine built on [supdb](https://github.com/bfulton/supdb), in
the way MyRocks is built on RocksDB.

**Goal:** double-digit throughput gains over InnoDB on sysbench, where an
engine can make them, on the same server and host.

## Status

M3, transactions, is built: row locks, a write buffer with savepoints,
InnoDB's isolation and its errors, commits in groups with one sync, and
recovery after a crash. A client written for InnoDB gets the same answers,
but for nine differences that [`docs/m3.md`](docs/m3.md) lists.

Against InnoDB on MariaDB 12.3.4, with sysbench, one client and four
([`docs/m3.md`](docs/m3.md#the-write-tests-against-innodb) has every figure and
what it does not say):

| | Table larger than memory | Table in memory |
|---|---|---|
| Reads, 12 tests | all ahead, 11% to 43% | 11 ahead, 6% to 107%; one cannot be told |
| Reads and writes mixed | +28%, +34% | +7%, +15% |
| Writes: `oltp_write_only` | +24%, +151% | +14%, +17% |
| Updates of an indexed column | +75%, +123% | +11%, +6% |
| Updates of a plain column | +34%, +97% | +3%, -3% |
| Inserts | -4%, -5% | 0%, -3% |

Over ten minutes of writes on end, with a table larger than memory and four
clients, MySup does 2.7 times InnoDB's mixed writes and 2.3 times its updates
of a plain column.

Built since, and not measured whole yet: prepared transactions,
schema changes with writes going on, and statistics kept for the optimizer
([`docs/m4.md`](docs/m4.md)), and the server's binary log, in its files or in MySup's own
store, where a transaction and its events are one commit
([`docs/binlog.md`](docs/binlog.md)). [`ROADMAP.md`](ROADMAP.md) has what is left, with
three improvements to supdb.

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
