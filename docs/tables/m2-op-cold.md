# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-op-cold/` by `python3 -m mysupbench report --runs runs/m2-op-cold --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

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
| oltp_read_only | InnoDB | 162.1 µs | 42.8 µs | 34.2 µs | 20.5 µs | 64.7 µs | 49.8 µs | 1.02 | 16.4 | 779 |
| oltp_read_only | MySup | 162.2 µs | 40.4 µs | 42.3 µs | 21.1 µs | 58.4 µs | 46.0 µs | 0.97 | 6.7 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup, a range through the compact form asked for ahead tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_read_only | 4 | 1624 (1540) | 1607 (1547) | -1% | 1614 (1533) | -1% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_read_only | 4 | MySup | -1% | +4% | -5% | +3% |
| oltp_read_only | 4 | MySup, a range through the compact form asked for ahead | -1% | +3% | -3% | +3% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_read_only | 4 | 1524 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 69.9 µs | 31.8 µs | 9.8 µs |
| MySup | 2 | oltp_read_only | 4 | 1531 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 65.1 µs | 29.8 µs | 11.2 µs |
| MySup | 3 | oltp_read_only | 4 | 1569 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 62.9 µs | 31.7 µs | 13.0 µs |
| MySup, a range through the compact form asked for ahead | 1 | oltp_read_only | 4 | 1490 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 71.4 µs | 34.4 µs | 12.6 µs |
| MySup, a range through the compact form asked for ahead | 2 | oltp_read_only | 4 | 1551 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 64.6 µs | 33.0 µs | 12.4 µs |
| MySup, a range through the compact form asked for ahead | 3 | oltp_read_only | 4 | 1511 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 67.6 µs | 30.4 µs | 10.3 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_read_only | 4 | InnoDB | 1624 | 16 | 1.19 ms | 16.35 | 0.0 | 4.00 | 8.1% | 779 |
| oltp_read_only | 4 | MySup | 1607 | 16 | 1.29 ms | 15.49 | 0.0 | 4.17 | 2.4% | 1024 |
| oltp_read_only | 4 | MySup, a range through the compact form asked for ahead | 1614 | 16 | 1.28 ms | 15.48 | 0.0 | 5.05 | 3.2% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7452 | 488 | 2.60 |  | 147 | 2 | the C library's |
| MySup, a range through the compact form asked for ahead | 7452 | 488 | 2.60 |  | 147 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261221T003452Z-f187159.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.79–9.39 | 36–57 |

