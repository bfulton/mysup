# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-review/` by `python3 -m mysupbench report --runs runs/m2-review --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 48.0 (52.7) | 49.2 (51.5) | 1.03× |
| SUM over a 100-row range | 97.2 (102.7) | 98.2 (102.3) | 1.01× |
| Return a 100-row range | 100.5 (105.6) | 98.5 (104.3) | 0.98× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 91.3 µs | 23.0 µs | 29.3 µs | 14.5 µs | 24.5 µs | 36.3 µs | 0.85 | 13.6 | 764 |
| Point select by primary key | MySup | 83.1 µs | 21.4 µs | 30.1 µs | 13.9 µs | 17.7 µs | 29.0 µs | 0.75 | 3.0 | 1024 |
| SUM over a 100-row range | InnoDB | 177.9 µs | 60.7 µs | 43.9 µs | 15.6 µs | 57.8 µs | 78.2 µs | 1.98 | 31.6 | 764 |
| SUM over a 100-row range | MySup | 157.3 µs | 54.0 µs | 48.0 µs | 14.3 µs | 41.0 µs | 66.8 µs | 1.71 | 18.0 | 1024 |
| Return a 100-row range | InnoDB | 188.7 µs | 62.3 µs | 45.8 µs | 21.0 µs | 59.4 µs | 79.7 µs | 1.98 | 31.6 | 764 |
| Return a 100-row range | MySup | 166.4 µs | 54.3 µs | 50.3 µs | 19.6 µs | 42.3 µs | 66.9 µs | 1.70 | 17.9 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 107.5 µs | 24.1 µs | 20.8 µs | 13.0 µs | 49.7 µs | 47.9 µs | 0.84 | 13.4 | 786 |
| oltp_point_select | MySup | 101.2 µs | 18.9 µs | 26.4 µs | 13.7 µs | 42.1 µs | 39.8 µs | 0.80 | 3.4 | 1024 |
| sum100 | InnoDB | 241.7 µs | 65.2 µs | 44.5 µs | 20.0 µs | 112.0 µs | 104.4 µs | 1.98 | 31.6 | 786 |
| sum100 | MySup | 243.5 µs | 61.6 µs | 60.1 µs | 20.6 µs | 101.1 µs | 112.6 µs | 1.75 | 21.4 | 1024 |
| range100 | InnoDB | 244.8 µs | 68.1 µs | 43.4 µs | 23.3 µs | 110.0 µs | 104.6 µs | 1.97 | 31.5 | 786 |
| range100 | MySup | 204.8 µs | 51.8 µs | 49.2 µs | 22.3 µs | 81.4 µs | 137.2 µs | 1.73 | 22.7 | 1024 |
| oltp_read_only | InnoDB | 149.8 µs | 40.2 µs | 29.6 µs | 17.7 µs | 62.3 µs | 53.4 µs | 1.02 | 16.3 | 786 |
| oltp_read_only | MySup | 135.4 µs | 33.1 µs | 33.8 µs | 17.7 µs | 50.7 µs | 52.4 µs | 0.98 | 6.6 | 1024 |
| select_random_points | InnoDB | 1.17 ms | 209.0 µs | 159.4 µs | 30.1 µs | 771.8 µs | 803.9 µs | 14.08 | 225.3 | 786 |
| select_random_points | MySup | 727.5 µs | 121.7 µs | 171.9 µs | 28.4 µs | 405.5 µs | 432.7 µs | 9.16 | 37.6 | 1024 |
| select_random_ranges | InnoDB | 116.4 µs | 107.6 µs | 1.7 µs | 6.8 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 786 |
| select_random_ranges | MySup | 79.4 µs | 69.7 µs | 3.0 µs | 6.4 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_point_select | 1 | 12202 (10989) | 13222 (11975) | +8% |
| oltp_point_select | 4 | 40302 (38140) | 42551 (39790) | +6% |
| sum100 | 1 | 6562 (5786) | 6884 (6273) | +5% |
| sum100 | 4 | 17772 (17071) | 17830 (16667) | +0% |
| range100 | 1 | 6214 (5627) | 6626 (6041) | +7% |
| range100 | 4 | 17312 (16330) | 22779 (20185) | +32% |
| oltp_read_only | 1 | 587 (537) | 685 (626) | +17% |
| oltp_read_only | 4 | 1786 (1664) | 2006 (1845) | +12% |
| select_random_points | 1 | 1402 (1211) | 2165 (1890) | +54% |
| select_random_points | 4 | 3756 (3442) | 6079 (5412) | +62% |
| select_random_ranges | 1 | 7272 (6765) | 8949 (8449) | +23% |
| select_random_ranges | 4 | 35679 (34333) | 54686 (50100) | +53% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +8% | +13% | +10% | +5% |
| oltp_point_select | 4 | MySup | +6% | +17% | +5% | +4% |
| sum100 | 1 | MySup | +5% | +19% | +6% | +6% |
| sum100 | 4 | MySup | +0% | +20% | +1% | -5% |
| range100 | 1 | MySup | +7% | +43% | +5% | +1% |
| range100 | 4 | MySup | +32% | +30% | +35% | +21% |
| oltp_read_only | 1 | MySup | +17% | +15% | +16% | +11% |
| oltp_read_only | 4 | MySup | +12% | +10% | +10% | +16% |
| select_random_points | 1 | MySup | +54% | +63% | +53% | +54% |
| select_random_points | 4 | MySup | +62% | +70% | +61% | +55% |
| select_random_ranges | 1 | MySup | +23% | +25% | +31% | +22% |
| select_random_ranges | 4 | MySup | +53% | +46% | +60% | +40% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 11187 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 37.4 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | sum100 | 1 | 6098 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 50.0 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | range100 | 1 | 6146 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 54.6 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | sum100 | 4 | 16162 | 1.75 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 86.2 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | range100 | 4 | 19272 | 1.72 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 93.5 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | oltp_point_select | 4 | 38939 | 0.80 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 76.5 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | oltp_read_only | 1 | 564 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 74.2 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | oltp_read_only | 4 | 1739 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 72.5 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | select_random_points | 1 | 1688 | 9.10 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 66.9 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | select_random_points | 4 | 5214 | 9.17 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 61.5 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | select_random_ranges | 1 | 8213 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 61.5 µs | 4.4 µs | 1.9 µs |
| MySup | 1 | select_random_ranges | 4 | 48159 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 61.5 µs | 4.4 µs | 1.9 µs |
| MySup | 2 | oltp_point_select | 1 | 12804 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 23.9 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | sum100 | 1 | 6796 | 1.72 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 31.9 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | range100 | 1 | 6301 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.3 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | sum100 | 4 | 17128 | 1.74 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 62.9 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | range100 | 4 | 19855 | 1.74 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 71.9 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | oltp_point_select | 4 | 40817 | 0.80 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 57.7 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | oltp_read_only | 1 | 667 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 55.2 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | oltp_read_only | 4 | 1873 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 53.8 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | select_random_points | 1 | 2114 | 9.11 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 48.8 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | select_random_points | 4 | 5857 | 9.15 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 45.2 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | select_random_ranges | 1 | 8772 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 45.2 µs | 7.4 µs | 1.9 µs |
| MySup | 2 | select_random_ranges | 4 | 54222 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 45.1 µs | 7.4 µs | 1.9 µs |
| MySup | 3 | oltp_point_select | 1 | 12111 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 32.9 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | sum100 | 1 | 6176 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 44.1 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | range100 | 1 | 5584 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 50.7 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | sum100 | 4 | 15996 | 1.76 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 82.9 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | range100 | 4 | 19475 | 1.73 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 89.5 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | oltp_point_select | 4 | 38876 | 0.80 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 73.3 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | oltp_read_only | 1 | 628 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 70.7 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | oltp_read_only | 4 | 1927 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 68.0 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | select_random_points | 1 | 1898 | 9.09 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 61.9 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | select_random_points | 4 | 5423 | 9.17 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 57.5 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | select_random_ranges | 1 | 8425 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 57.4 µs | 15.2 µs | 1.7 µs |
| MySup | 3 | select_random_ranges | 4 | 48694 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 56.6 µs | 15.2 µs | 1.7 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 12202 | 1 | 48.0 µs | 0.85 | 0.0 | 0.19 | 18.1% | 764 |
| oltp_point_select | 1 | MySup | 13222 | 1 | 49.2 µs | 0.75 | 0.0 | 0.17 | 16.7% | 1024 |
| oltp_point_select | 4 | InnoDB | 40302 | 1 | 42.0 µs | 0.84 | 0.0 | 0.26 | 15.1% | 786 |
| oltp_point_select | 4 | MySup | 42551 | 1 | 42.7 µs | 0.80 | 0.1 | 0.28 | 4.7% | 1024 |
| sum100 | 1 | InnoDB | 6562 | 1 | 97.2 µs | 1.98 | 0.0 | 0.37 | 24.9% | 764 |
| sum100 | 1 | MySup | 6884 | 1 | 98.2 µs | 1.71 | 0.0 | 0.30 | 14.6% | 1024 |
| sum100 | 4 | InnoDB | 17772 | 1 | 101.1 µs | 1.98 | 0.0 | 0.53 | 14.4% | 786 |
| sum100 | 4 | MySup | 17830 | 1 | 117.1 µs | 1.75 | 0.9 | 0.54 | 7.7% | 1024 |
| range100 | 1 | InnoDB | 6214 | 1 | 100.5 µs | 1.98 | 0.0 | 0.35 | 28.3% | 764 |
| range100 | 1 | MySup | 6626 | 1 | 98.5 µs | 1.70 | 0.0 | 0.30 | 9.7% | 1024 |
| range100 | 4 | InnoDB | 17312 | 1 | 104.8 µs | 1.97 | 0.0 | 0.54 | 6.5% | 786 |
| range100 | 4 | MySup | 22779 | 1 | 91.1 µs | 1.73 | 1.8 | 0.49 | 9.6% | 1024 |
| oltp_read_only | 1 | InnoDB | 587 | 16 | 1.05 ms | 16.28 | 0.0 | 2.83 | 16.0% | 786 |
| oltp_read_only | 1 | MySup | 685 | 16 | 972.0 µs | 15.69 | 0.7 | 2.41 | 17.1% | 1024 |
| oltp_read_only | 4 | InnoDB | 1786 | 16 | 1.05 ms | 16.25 | 0.0 | 3.55 | 8.5% | 786 |
| oltp_read_only | 4 | MySup | 2006 | 16 | 988.4 µs | 15.64 | 1.7 | 3.58 | 12.7% | 1024 |
| select_random_points | 1 | InnoDB | 1402 | 1 | 360.0 µs | 14.11 | 0.0 | 1.47 | 23.9% | 786 |
| select_random_points | 1 | MySup | 2165 | 1 | 250.6 µs | 9.10 | 0.5 | 1.02 | 18.1% | 1024 |
| select_random_points | 4 | InnoDB | 3756 | 1 | 344.2 µs | 14.08 | 0.0 | 2.07 | 19.3% | 786 |
| select_random_points | 4 | MySup | 6079 | 1 | 278.7 µs | 9.16 | 0.4 | 1.52 | 14.8% | 1024 |
| select_random_ranges | 1 | InnoDB | 7272 | 1 | 126.5 µs | 0.00 | 0.0 | 0.20 | 7.3% | 786 |
| select_random_ranges | 1 | MySup | 8949 | 1 | 101.0 µs | 0.00 | 0.0 | 0.17 | 5.6% | 1024 |
| select_random_ranges | 4 | InnoDB | 35679 | 1 | 105.4 µs | 0.00 | 0.0 | 0.16 | 4.1% | 786 |
| select_random_ranges | 4 | MySup | 54686 | 1 | 67.3 µs | 0.00 | 0.0 | 0.13 | 9.6% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7483 | 490 | 2.61 |  | 139 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261221T115816Z-bae29d6.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.27–10.43 | 47–21213 |

