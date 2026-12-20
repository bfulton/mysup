# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-cold/` by `python3 -m mysupbench report --runs runs/m2-cold --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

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
| oltp_read_only | InnoDB | 147.3 µs | 39.7 µs | 31.7 µs | 18.6 µs | 57.3 µs | 45.4 µs | 1.02 | 16.4 | 786 |
| oltp_read_only | MySup | 180.7 µs | 40.7 µs | 46.7 µs | 19.8 µs | 73.6 µs | 93.4 µs | 1.34 | 12.5 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup, a range through the compact form asked for ahead tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_read_only | 4 | 1767 (1705) | 1583 (1468) | -10% | 1786 (1623) | +1% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_read_only | 4 | MySup | -10% | -10% | -9% | -17% |
| oltp_read_only | 4 | MySup, a range through the compact form asked for ahead | +1% | -1% | -4% | +7% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_read_only | 4 | 1479 | 1.28 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 320.3 µs | 30.6 µs | 11.8 µs |
| MySup | 2 | oltp_read_only | 4 | 1412 | 1.28 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 404.6 µs | 28.1 µs | 11.1 µs |
| MySup | 3 | oltp_read_only | 4 | 1259 | 1.47 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 462.0 µs | 26.8 µs | 11.4 µs |
| MySup, a range through the compact form asked for ahead | 1 | oltp_read_only | 4 | 1440 | 0.99 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 451.0 µs | 26.8 µs | 10.8 µs |
| MySup, a range through the compact form asked for ahead | 2 | oltp_read_only | 4 | 1522 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 348.2 µs | 27.9 µs | 11.7 µs |
| MySup, a range through the compact form asked for ahead | 3 | oltp_read_only | 4 | 1553 | 0.99 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 396.9 µs | 29.6 µs | 12.9 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_read_only | 4 | InnoDB | 1767 | 16 | 1.11 ms | 16.36 | 0.0 | 3.55 | 2.8% | 786 |
| oltp_read_only | 4 | MySup | 1583 | 16 | 1.28 ms | 21.42 | 30.7 | 9.83 | 8.6% | 1024 |
| oltp_read_only | 4 | MySup, a range through the compact form asked for ahead | 1786 | 16 | 1.15 ms | 15.84 | 40.6 | 10.54 | 12.6% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7451 | 488 | 2.60 |  | 182 | 2 | the C library's |
| MySup, a range through the compact form asked for ahead | 7451 | 488 | 2.60 |  | 182 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261220T182630Z-0dfcedd.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.63–10.33 | 45–53 |

