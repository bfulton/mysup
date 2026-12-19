# MySup

A MySQL storage engine built on [supdb](https://github.com/bfulton/supdb), in
the way MyRocks is built on RocksDB.

**Goal:** double-digit throughput gains over InnoDB on sysbench, where an
engine can make them, on the same server and host.

## Status

No engine yet. M0, the baselines, is done: InnoDB is measured by a harness
that is kept, the brief's tables are taken again, and the goal is fixed as a
rule the harness can test. supdb has been measured alone on sysbench's
rows: in memory its calls cost a fifth to a twelfth of InnoDB's own code,
and under the memory limit it is level on rows by id, ahead on the
secondary index and behind on ranges. The server is MariaDB 12.3.4 for now,
and the engine's skeleton builds outside its source tree and loads: a table
is created, scanned and dropped, and holds no rows yet. Next: M1, the read
path.

The goal was against both InnoDB and MyRocks until 2026-11-27. MyRocks'
rows and its arms in the harness stay as a reference.

| where | what |
|---|---|
| [`docs/brief.md`](docs/brief.md) | the project brief: what is decided, what is open, the design, the milestones |
| [`docs/baselines.md`](docs/baselines.md) | M0: the goal as registered, what InnoDB measures, what that changes in the brief |
| [`docs/supdb-rows.md`](docs/supdb-rows.md) | supdb alone on sysbench's rows, against InnoDB's own code |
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
