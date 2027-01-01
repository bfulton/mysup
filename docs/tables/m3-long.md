# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m3-long/` by `python3 -m mysupbench report --runs runs/m3-long --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB, REPEATABLE-READ.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query |
|---|
| Point select by primary key |
| SUM over a 100-row range |
| Return a 100-row range |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_write_only | 4 | 1812 (1551) | 4842 (5311) | +167% |
| oltp_update_non_index | 4 | 6585 (5829) | 15437 (16767) | +134% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_write_only | 4 | 4842 | 0.49 | 0.67 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 1.5 µs | 12.1 µs |
| MySup | 1 | oltp_update_non_index | 4 | 15437 | 0.83 | 0.95 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 32.9 µs | 12.2 µs |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 1812 | 2.21 ms | 434.6 µs | 100.5 µs | 1.67 ms | 0.00 | 110.2 | 4.13 | 4.58 | 100 | 0 |
| oltp_write_only | 4 | MySup | 4842 | 826.1 µs | 394.8 µs | 103.1 µs | 328.2 µs | 0.00 | 25.0 | 1.02 | 0.10 | 103 | 0 |
| oltp_update_non_index | 4 | InnoDB | 6585 | 607.5 µs | 105.5 µs | 20.1 µs | 481.9 µs | 0.00 | 32.7 | 1.64 | 3.01 | 20.1 | 0 |
| oltp_update_non_index | 4 | MySup | 15437 | 259.1 µs | 109.4 µs | 20.5 µs | 129.2 µs | 0.00 | 8.1 | 0.73 | 0.06 | 20.5 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 1812 | 6 | 434.6 µs | 2.80 | 110.2 | 34.33 |  | 780 |
| oltp_write_only | 4 | MySup | 4842 | 6 | 394.8 µs | 2.92 | 25.0 | 3.25 |  | 1024 |
| oltp_update_non_index | 4 | InnoDB | 6585 | 1 | 105.5 µs | 0.84 | 32.7 | 17.32 |  | 770 |
| oltp_update_non_index | 4 | MySup | 15437 | 1 | 109.4 µs | 0.83 | 8.1 | 0.94 |  | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| MySup | 7317 | 480 | 2.55 |  | 169 | 29 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261228T012043Z-3b8b86c.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 5.30–9.93 | 40–41 |

