# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-turns-ranges/` by `python3 -m mysupbench report --runs runs/m2-turns-ranges --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query |
|---|
| Point select by primary key |
| SUM over a 100-row range |
| Return a 100-row range |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| SUM over a 100-row range | MySup | 216.7 µs | 77.3 µs | 73.2 µs | 26.6 µs | 39.6 µs | 79.7 µs | 1.00 | 17.1 | 1024 |
| Return a 100-row range | MySup | 222.8 µs | 77.1 µs | 75.5 µs | 34.8 µs | 35.4 µs | 76.3 µs | 1.00 | 17.1 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| sum100 | MySup | 307.1 µs | 78.2 µs | 83.2 µs | 37.8 µs | 108.0 µs | 95.1 µs | 1.00 | 17.2 | 1024 |
| range100 | MySup | 301.7 µs | 75.9 µs | 79.5 µs | 41.5 µs | 104.7 µs | 85.7 µs | 1.00 | 16.8 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup on supdb's main tps | against InnoDB |
|---|---|---|---|---|---|---|

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | MySup on supdb's main tps | MySup against MySup on supdb's main |
|---|---|---|---|---|---|
| sum100 | 4 | 32 | 13024 | 12695 | +2.5% [+0.3%, +4.8%] |
| range100 | 4 | 32 | 13260 | 12766 | +3.8% [+2.2%, +5.5%] |
| sum100 | 1 | 32 | 4614 | 4622 | -0.5% [-4.3%, +3.4%] |
| range100 | 1 | 32 | 4488 | 4221 | +6.5% [+3.3%, +9.8%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| sum100 | 4 | MySup | 307.1 µs | 78.2 µs | 83.2 µs | 37.8 µs | 108.0 µs | 95.1 µs | 1.00 | 17.2 |
| sum100 | 4 | MySup on supdb's main | 315.1 µs | 77.6 µs | 86.2 µs | 37.4 µs | 113.9 µs | 148.7 µs | 1.69 | 17.8 |
| range100 | 4 | MySup | 301.7 µs | 75.9 µs | 79.5 µs | 41.5 µs | 104.7 µs | 85.7 µs | 1.00 | 16.8 |
| range100 | 4 | MySup on supdb's main | 313.3 µs | 77.8 µs | 82.7 µs | 41.5 µs | 111.3 µs | 136.3 µs | 1.69 | 17.3 |
| sum100 | 1 | MySup | 216.7 µs | 77.3 µs | 73.2 µs | 26.6 µs | 39.6 µs | 79.7 µs | 1.00 | 17.1 |
| sum100 | 1 | MySup on supdb's main | 216.4 µs | 78.7 µs | 76.6 µs | 26.1 µs | 35.0 µs | 108.8 µs | 1.69 | 17.6 |
| range100 | 1 | MySup | 222.8 µs | 77.1 µs | 75.5 µs | 34.8 µs | 35.4 µs | 76.3 µs | 1.00 | 17.1 |
| range100 | 1 | MySup on supdb's main | 236.9 µs | 79.8 µs | 80.8 µs | 35.5 µs | 40.7 µs | 111.4 µs | 1.69 | 17.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | sum100 | 4 | 12145 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 88.9 µs | none | 12.4 µs |
| MySup | 1 | range100 | 4 | 12415 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 88.2 µs | none | 12.4 µs |
| MySup | 1 | sum100 | 1 | 4166 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 84.6 µs | none | 12.4 µs |
| MySup | 1 | range100 | 1 | 4322 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 80.9 µs | none | 12.4 µs |
| MySup | 2 | sum100 | 4 | 13902 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 76.3 µs | none | none |
| MySup | 2 | range100 | 4 | 14105 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 75.0 µs | none | none |
| MySup | 2 | sum100 | 1 | 5062 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 70.9 µs | none | none |
| MySup | 2 | range100 | 1 | 4654 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 68.4 µs | none | none |
| MySup on supdb's main | 1 | sum100 | 4 | 12113 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 117.3 µs | none | 44.8 µs |
| MySup on supdb's main | 1 | range100 | 4 | 12056 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 118.6 µs | none | 44.8 µs |
| MySup on supdb's main | 1 | sum100 | 1 | 4258 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 113.1 µs | none | 44.8 µs |
| MySup on supdb's main | 1 | range100 | 1 | 4060 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 109.1 µs | none | 44.8 µs |
| MySup on supdb's main | 2 | sum100 | 4 | 13278 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 107.9 µs | none | none |
| MySup on supdb's main | 2 | range100 | 4 | 13476 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 105.9 µs | none | none |
| MySup on supdb's main | 2 | sum100 | 1 | 4986 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 99.5 µs | none | none |
| MySup on supdb's main | 2 | range100 | 1 | 4382 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 96.2 µs | none | none |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| sum100 | 1 | MySup | 5360 | 1 | 137.5 µs | 1.00 | 0.1 | 0.43 | 6.8% | 1024 |
| sum100 | 1 | MySup on supdb's main | 5398 | 1 | 140.9 µs | 1.69 | 0.3 | 0.43 | 4.7% | 1024 |
| sum100 | 4 | MySup | 14446 | 1 | 147.5 µs | 1.00 | 0.2 | 0.73 | 8.8% | 1024 |
| sum100 | 4 | MySup on supdb's main | 14165 | 1 | 150.1 µs | 1.69 | 0.3 | 0.75 | 9.8% | 1024 |
| range100 | 1 | MySup | 5180 | 1 | 142.0 µs | 1.00 | 0.1 | 0.43 | 0.1% | 1024 |
| range100 | 1 | MySup on supdb's main | 4849 | 1 | 147.4 µs | 1.69 | 0.1 | 0.46 | 9.7% | 1024 |
| range100 | 4 | MySup | 14522 | 1 | 144.6 µs | 1.00 | 0.0 | 0.70 | 8.4% | 1024 |
| range100 | 4 | MySup on supdb's main | 13793 | 1 | 150.6 µs | 1.69 | 0.2 | 0.74 | 4.0% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| MySup | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |
| MySup on supdb's main | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261225T154536Z-c0b7021.json | Intel(R) Xeon(R) Processor @ 2.60GHz | 5.64–8.78 | 74–87 |

