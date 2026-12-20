# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m1-nodive/` by `python3 -m mysupbench report --runs runs/m1-nodive --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query |
|---|
| Point select by primary key |
| SUM over a 100-row range |
| Return a 100-row range |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| select_random_points | InnoDB | 95.7 µs | 83.3 µs | 4.0 µs | 8.1 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 414 |
| select_random_points | MySup | 37.5 µs | 26.0 µs | 3.8 µs | 7.5 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 417 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | InnoDB, no index dives for IN lists tps | against InnoDB |
|---|---|---|---|---|---|---|
| select_random_points | 1 | 8498 (8009) | 13943 (13357) | +64% | 10396 (9780) | +22% |
| select_random_points | 4 | 43147 (42067) | 111745 (107223) | +159% | 62934 (59892) | +46% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| select_random_points | 1 | InnoDB, no index dives for IN lists | +22% | +26% | +24% | +22% |
| select_random_points | 1 | MySup | +64% | +62% | +77% | +64% |
| select_random_points | 4 | InnoDB, no index dives for IN lists | +46% | +42% | +46% | +47% |
| select_random_points | 4 | MySup | +159% | +147% | +169% | +159% |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| select_random_points | 1 | InnoDB | 8498 | 1 | 104.3 µs | 0.00 | 0.0 | 0.18 | 10.7% | 400 |
| select_random_points | 1 | InnoDB, no index dives for IN lists | 10396 | 1 | 82.8 µs | 0.00 | 0.0 | 0.15 | 8.4% | 400 |
| select_random_points | 1 | MySup | 13943 | 1 | 58.3 µs | 0.00 | 0.0 | 0.11 | 6.3% | 393 |
| select_random_points | 4 | InnoDB | 43147 | 1 | 84.8 µs | 0.00 | 0.0 | 0.15 | 4.6% | 414 |
| select_random_points | 4 | InnoDB, no index dives for IN lists | 62934 | 1 | 55.9 µs | 0.00 | 0.0 | 0.11 | 5.7% | 414 |
| select_random_points | 4 | MySup | 111745 | 1 | 28.5 µs | 0.00 | 0.0 | 0.08 | 5.5% | 417 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 9 | 0 | the C library's |
| InnoDB, no index dives for IN lists | 232 | 243 | 1.29 |  | 8 | 0 | the C library's |
| MySup | 254 | 266 | 1.41 |  | 8 | 0 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261220T004505Z-129f43c.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.38–10.28 | 32–43 |

