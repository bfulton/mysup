# MySup

A MySQL storage engine built on [supdb](https://github.com/bfulton/supdb), in
the way MyRocks is built on RocksDB.

**Goal:** double-digit throughput gains over InnoDB on sysbench, where an
engine can make them, on the same server and host.

## Status

M1, the read path, is built and measured. MySup reads a table the server
loads into it: a row by its primary key, a range of them, a secondary
index on an integer column; it does not transact or write durably yet. In
memory it is ahead of InnoDB on every sysbench read test, by double digits
in ten of twelve cells, because the engine's part of a query costs MySup a
third to an eighth of what it costs InnoDB. Under the memory limit each
test is decided by the disk reads a query makes, and supdb at its defaults
chooses how to read its table on the server's CPU rather than its own:
MySup is ahead on ranges and behind on `oltp_read_only` and
`select_random_points`. [`docs/m1.md`](docs/m1.md) has the numbers, the
gate's answer and what supdb needs, which is M2. The server is MariaDB
12.3.4 for now.

The goal was against both InnoDB and MyRocks until 2026-11-27. MyRocks'
rows and its arms in the harness stay as a reference.

| where | what |
|---|---|
| [`docs/brief.md`](docs/brief.md) | the project brief: what is decided, what is open, the design, the milestones |
| [`docs/baselines.md`](docs/baselines.md) | M0: the goal as registered, what InnoDB measures, what that changes in the brief |
| [`docs/supdb-rows.md`](docs/supdb-rows.md) | supdb alone on sysbench's rows, against InnoDB's own code |
| [`docs/m1.md`](docs/m1.md) | M1: the read path against InnoDB, in memory and under the limit, and what supdb needs |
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
