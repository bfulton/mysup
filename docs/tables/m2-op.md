# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-op/` by `python3 -m mysupbench report --runs runs/m2-op --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 51.4 (53.8) | 52.3 (54.5) | 1.02× |
| SUM over a 100-row range | 104.2 (110.7) | 105.2 (110.6) | 1.01× |
| Return a 100-row range | 101.3 (115.1) | 106.5 (112.4) | 1.05× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 85.7 µs | 23.9 µs | 29.8 µs | 14.9 µs | 17.1 µs | 29.2 µs | 0.85 | 13.6 | 764 |
| Point select by primary key | MySup | 81.9 µs | 23.0 µs | 31.2 µs | 14.8 µs | 12.8 µs | 24.2 µs | 0.75 | 3.0 | 1024 |
| SUM over a 100-row range | InnoDB | 168.9 µs | 65.0 µs | 44.8 µs | 15.8 µs | 43.3 µs | 65.9 µs | 1.98 | 31.6 | 764 |
| SUM over a 100-row range | MySup | 158.3 µs | 58.3 µs | 51.8 µs | 15.4 µs | 32.8 µs | 59.2 µs | 1.71 | 18.1 | 1024 |
| Return a 100-row range | InnoDB | 177.0 µs | 64.0 µs | 47.5 µs | 21.0 µs | 44.4 µs | 66.4 µs | 1.98 | 31.6 | 764 |
| Return a 100-row range | MySup | 166.7 µs | 57.5 µs | 54.1 µs | 20.8 µs | 34.4 µs | 59.9 µs | 1.70 | 18.1 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 107.5 µs | 24.0 µs | 24.1 µs | 14.5 µs | 44.9 µs | 40.7 µs | 0.84 | 13.5 | 786 |
| oltp_point_select | MySup | 105.5 µs | 19.0 µs | 30.4 µs | 15.8 µs | 40.2 µs | 33.0 µs | 0.80 | 3.2 | 1024 |
| sum100 | InnoDB | 241.2 µs | 67.9 µs | 48.4 µs | 21.0 µs | 103.8 µs | 92.9 µs | 1.98 | 31.6 | 779 |
| sum100 | MySup | 246.2 µs | 62.6 µs | 67.0 µs | 22.6 µs | 94.0 µs | 82.9 µs | 1.74 | 18.8 | 1024 |
| range100 | InnoDB | 247.3 µs | 69.1 µs | 49.0 µs | 25.5 µs | 103.7 µs | 91.1 µs | 1.97 | 31.6 | 786 |
| range100 | MySup | 239.5 µs | 56.6 µs | 61.1 µs | 26.6 µs | 95.2 µs | 159.1 µs | 1.74 | 27.0 | 1024 |
| oltp_read_only | InnoDB | 154.4 µs | 41.1 µs | 32.9 µs | 19.8 µs | 60.7 µs | 46.7 µs | 1.02 | 16.3 | 786 |
| oltp_read_only | MySup | 141.7 µs | 33.9 µs | 37.6 µs | 20.2 µs | 50.1 µs | 44.8 µs | 0.98 | 6.4 | 1024 |
| select_random_points | InnoDB | 1.15 ms | 222.5 µs | 175.2 µs | 32.5 µs | 723.5 µs | 750.9 µs | 14.12 | 225.9 | 786 |
| select_random_points | MySup | 706.1 µs | 125.9 µs | 188.3 µs | 30.1 µs | 361.8 µs | 380.9 µs | 9.14 | 36.6 | 1024 |
| select_random_ranges | InnoDB | 125.4 µs | 115.5 µs | 2.2 µs | 7.3 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 786 |
| select_random_ranges | MySup | 86.4 µs | 75.8 µs | 3.3 µs | 6.9 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_point_select | 1 | 12439 (11648) | 12889 (12152) | +4% |
| oltp_point_select | 4 | 39632 (37584) | 40959 (38259) | +3% |
| sum100 | 1 | 6354 (5906) | 6823 (6261) | +7% |
| sum100 | 4 | 17484 (16488) | 16829 (16283) | -4% |
| range100 | 1 | 6297 (5525) | 6383 (5974) | +1% |
| range100 | 4 | 17463 (15923) | 19820 (17697) | +14% |
| oltp_read_only | 1 | 594 (551) | 668 (633) | +12% |
| oltp_read_only | 4 | 1687 (1617) | 1852 (1768) | +10% |
| select_random_points | 1 | 1343 (1273) | 2096 (1918) | +56% |
| select_random_points | 4 | 3626 (3469) | 5973 (5658) | +65% |
| select_random_ranges | 1 | 6717 (6367) | 8371 (7958) | +25% |
| select_random_ranges | 4 | 33346 (31577) | 50437 (46767) | +51% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +4% | +3% | +7% | +3% |
| oltp_point_select | 4 | MySup | +3% | -0% | +6% | +3% |
| sum100 | 1 | MySup | +7% | +6% | +1% | +7% |
| sum100 | 4 | MySup | -4% | -3% | +1% | -4% |
| range100 | 1 | MySup | +1% | +4% | +15% | -1% |
| range100 | 4 | MySup | +14% | +20% | +23% | +14% |
| oltp_read_only | 1 | MySup | +12% | +10% | +17% | +12% |
| oltp_read_only | 4 | MySup | +10% | +6% | +12% | +9% |
| select_random_points | 1 | MySup | +56% | +50% | +58% | +59% |
| select_random_points | 4 | MySup | +65% | +58% | +66% | +65% |
| select_random_ranges | 1 | MySup | +25% | +16% | +27% | +24% |
| select_random_ranges | 4 | MySup | +51% | +38% | +51% | +51% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 11895 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 25.9 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | sum100 | 1 | 6202 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 34.7 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | range100 | 1 | 5841 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 39.6 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | sum100 | 4 | 15831 | 1.74 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 68.1 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | range100 | 4 | 16530 | 1.74 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 79.6 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | oltp_point_select | 4 | 35864 | 0.80 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 64.4 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | oltp_read_only | 1 | 573 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 62.2 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | oltp_read_only | 4 | 1710 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 60.2 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | select_random_points | 1 | 1818 | 9.10 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 54.6 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | select_random_points | 4 | 5414 | 9.13 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 50.3 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | select_random_ranges | 1 | 7269 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 50.3 µs | 1.3 µs | 1.9 µs |
| MySup | 1 | select_random_ranges | 4 | 42622 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.6 µs | 1.3 µs | 1.9 µs |
| MySup | 2 | oltp_point_select | 1 | 12112 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 23.8 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | sum100 | 1 | 6089 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.6 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | range100 | 1 | 6027 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 38.1 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | sum100 | 4 | 16390 | 1.74 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 66.2 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | range100 | 4 | 16712 | 1.75 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 77.3 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | oltp_point_select | 4 | 38148 | 0.80 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 62.0 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | oltp_read_only | 1 | 634 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 59.3 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | oltp_read_only | 4 | 1778 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 57.1 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | select_random_points | 1 | 1924 | 9.07 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 51.9 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | select_random_points | 4 | 5661 | 9.13 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 47.9 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | select_random_ranges | 1 | 8017 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 47.9 µs | 1.5 µs | 1.9 µs |
| MySup | 2 | select_random_ranges | 4 | 46726 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 47.8 µs | 1.5 µs | 1.9 µs |
| MySup | 3 | oltp_point_select | 1 | 12623 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 23.8 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | sum100 | 1 | 6657 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 31.2 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | range100 | 1 | 6130 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 35.8 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | sum100 | 4 | 16530 | 1.74 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 62.4 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | range100 | 4 | 16860 | 1.75 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 74.4 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | oltp_point_select | 4 | 39766 | 0.80 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 59.7 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | oltp_read_only | 1 | 659 | 0.98 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 57.1 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | oltp_read_only | 4 | 1805 | 0.97 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 55.2 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | select_random_points | 1 | 2023 | 9.06 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 50.0 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | select_random_points | 4 | 5919 | 9.15 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 46.0 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | select_random_ranges | 1 | 8225 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 46.0 µs | 14.3 µs | 1.7 µs |
| MySup | 3 | select_random_ranges | 4 | 49519 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 45.9 µs | 14.3 µs | 1.7 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 12439 | 1 | 51.4 µs | 0.85 | 0.0 | 0.15 | 8.2% | 764 |
| oltp_point_select | 1 | MySup | 12889 | 1 | 52.3 µs | 0.75 | 0.0 | 0.17 | 5.1% | 1024 |
| oltp_point_select | 4 | InnoDB | 39632 | 1 | 45.6 µs | 0.84 | 0.0 | 0.25 | 5.7% | 786 |
| oltp_point_select | 4 | MySup | 40959 | 1 | 46.3 µs | 0.80 | 0.0 | 0.29 | 8.7% | 1024 |
| sum100 | 1 | InnoDB | 6354 | 1 | 104.2 µs | 1.98 | 0.0 | 0.34 | 7.3% | 764 |
| sum100 | 1 | MySup | 6823 | 1 | 105.2 µs | 1.71 | 0.0 | 0.30 | 10.6% | 1024 |
| sum100 | 4 | InnoDB | 17484 | 1 | 111.6 µs | 1.98 | 0.0 | 0.56 | 5.8% | 779 |
| sum100 | 4 | MySup | 16829 | 1 | 125.5 µs | 1.74 | 0.0 | 0.56 | 4.4% | 1024 |
| range100 | 1 | InnoDB | 6297 | 1 | 101.3 µs | 1.98 | 0.0 | 0.37 | 16.6% | 764 |
| range100 | 1 | MySup | 6383 | 1 | 106.5 µs | 1.70 | 0.0 | 0.31 | 5.4% | 1024 |
| range100 | 4 | InnoDB | 17463 | 1 | 111.5 µs | 1.97 | 0.0 | 0.56 | 11.4% | 786 |
| range100 | 4 | MySup | 19820 | 1 | 104.1 µs | 1.74 | 3.0 | 0.71 | 5.2% | 1024 |
| oltp_read_only | 1 | InnoDB | 594 | 16 | 1.10 ms | 16.29 | 0.0 | 2.66 | 11.1% | 786 |
| oltp_read_only | 1 | MySup | 668 | 16 | 1.00 ms | 15.66 | 0.0 | 2.39 | 12.4% | 1024 |
| oltp_read_only | 4 | InnoDB | 1687 | 16 | 1.14 ms | 16.29 | 0.0 | 3.75 | 4.3% | 786 |
| oltp_read_only | 4 | MySup | 1852 | 16 | 1.10 ms | 15.61 | 0.7 | 3.82 | 5.8% | 1024 |
| select_random_points | 1 | InnoDB | 1343 | 1 | 386.8 µs | 14.12 | 0.0 | 1.39 | 2.0% | 786 |
| select_random_points | 1 | MySup | 2096 | 1 | 262.9 µs | 9.08 | 0.2 | 0.96 | 7.9% | 1024 |
| select_random_points | 4 | InnoDB | 3626 | 1 | 383.6 µs | 14.12 | 0.0 | 2.01 | 5.0% | 786 |
| select_random_points | 4 | MySup | 5973 | 1 | 299.8 µs | 9.14 | 0.0 | 1.40 | 9.3% | 1024 |
| select_random_ranges | 1 | InnoDB | 6717 | 1 | 136.0 µs | 0.00 | 0.0 | 0.23 | 7.0% | 786 |
| select_random_ranges | 1 | MySup | 8371 | 1 | 108.7 µs | 0.00 | 0.0 | 0.18 | 12.4% | 1024 |
| select_random_ranges | 4 | InnoDB | 33346 | 1 | 112.7 µs | 0.00 | 0.0 | 0.18 | 6.5% | 786 |
| select_random_ranges | 4 | MySup | 50437 | 1 | 72.9 µs | 0.00 | 0.0 | 0.13 | 15.0% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7452 | 488 | 2.60 |  | 147 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261221T005317Z-f187159.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.71–10.28 | 45–61 |

