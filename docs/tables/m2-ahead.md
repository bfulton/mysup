# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-ahead/` by `python3 -m mysupbench report --runs runs/m2-ahead --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 53.4 (57.1) | 53.2 (56.3) | 1.00× |
| SUM over a 100-row range | 109.3 (120.3) | 112.2 (117.5) | 1.03× |
| Return a 100-row range | 113.2 (118.3) | 113.4 (117.4) | 1.00× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 94.9 µs | 26.1 µs | 32.4 µs | 16.2 µs | 20.1 µs | 32.9 µs | 0.85 | 13.6 | 764 |
| Point select by primary key | MySup | 86.5 µs | 23.3 µs | 33.2 µs | 15.4 µs | 14.7 µs | 26.2 µs | 0.75 | 3.0 | 1024 |
| SUM over a 100-row range | InnoDB | 196.3 µs | 71.9 µs | 50.9 µs | 18.1 µs | 55.4 µs | 78.1 µs | 1.98 | 31.6 | 764 |
| SUM over a 100-row range | MySup | 176.9 µs | 63.9 µs | 55.4 µs | 17.3 µs | 40.3 µs | 67.7 µs | 1.71 | 18.1 | 1024 |
| Return a 100-row range | InnoDB | 197.9 µs | 70.7 µs | 50.6 µs | 23.4 µs | 53.2 µs | 74.8 µs | 1.97 | 31.6 | 764 |
| Return a 100-row range | MySup | 179.4 µs | 59.8 µs | 58.2 µs | 22.6 µs | 38.8 µs | 65.1 µs | 1.70 | 18.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup, a range through the compact form asked for ahead tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 11854 (10528) | 12473 (11575) | +5% | 12358 (11616) | +4% |
| sum100 | 1 | 5855 (5173) | 6130 (5743) | +5% | 6433 (5870) | +10% |
| range100 | 1 | 5682 (5172) | 5915 (5586) | +4% | 5858 (5438) | +3% |
| oltp_read_only | 1 | 551 (518) | 580 (536) | +5% | 562 (521) | +2% |
| select_random_points | 1 | 1290 (1161) | 1920 (1794) | +49% | 1900 (1763) | +47% |
| select_random_ranges | 1 | 6338 (6032) | 7491 (7304) | +18% | 7633 (7397) | +20% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +5% | +5% | +13% | +3% |
| oltp_point_select | 1 | MySup, a range through the compact form asked for ahead | +4% | +9% | +18% | -1% |
| sum100 | 1 | MySup | +5% | +15% | +7% | +2% |
| sum100 | 1 | MySup, a range through the compact form asked for ahead | +10% | +21% | +15% | -2% |
| range100 | 1 | MySup | +4% | +14% | +5% | +1% |
| range100 | 1 | MySup, a range through the compact form asked for ahead | +3% | +17% | +8% | -4% |
| oltp_read_only | 1 | MySup | +5% | +10% | +7% | +1% |
| oltp_read_only | 1 | MySup, a range through the compact form asked for ahead | +2% | +18% | -1% | -3% |
| select_random_points | 1 | MySup | +49% | +60% | +57% | +44% |
| select_random_points | 1 | MySup, a range through the compact form asked for ahead | +47% | +58% | +59% | +40% |
| select_random_ranges | 1 | MySup | +18% | +22% | +20% | +17% |
| select_random_ranges | 1 | MySup, a range through the compact form asked for ahead | +20% | +23% | +23% | +18% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 11244 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 29.6 µs | 3.6 µs | 2.9 µs |
| MySup | 1 | sum100 | 1 | 5453 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 39.7 µs | 3.6 µs | 2.9 µs |
| MySup | 1 | range100 | 1 | 5443 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 45.1 µs | 3.6 µs | 2.9 µs |
| MySup | 1 | oltp_read_only | 1 | 508 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 44.5 µs | 3.6 µs | 2.9 µs |
| MySup | 1 | select_random_points | 1 | 1765 | 8.29 | 29.98 | 0.00 | COMPACT: compact | 0, 0, 0 | 36.6 µs | 3.6 µs | 2.9 µs |
| MySup | 1 | select_random_ranges | 1 | 7189 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 36.4 µs | 3.6 µs | 2.9 µs |
| MySup | 2 | oltp_point_select | 1 | 11309 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 28.9 µs | 15.8 µs | 2.0 µs |
| MySup | 2 | sum100 | 1 | 5571 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.7 µs | 15.8 µs | 2.0 µs |
| MySup | 2 | range100 | 1 | 5540 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 45.5 µs | 15.8 µs | 2.0 µs |
| MySup | 2 | oltp_read_only | 1 | 556 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 43.7 µs | 15.8 µs | 2.0 µs |
| MySup | 2 | select_random_points | 1 | 1810 | 8.33 | 30.02 | 0.00 | COMPACT: compact | 0, 0, 0 | 35.5 µs | 15.8 µs | 2.0 µs |
| MySup | 2 | select_random_ranges | 1 | 7296 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 35.3 µs | 15.8 µs | 2.0 µs |
| MySup | 3 | oltp_point_select | 1 | 12119 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 25.8 µs | 17.0 µs | 2.1 µs |
| MySup | 3 | sum100 | 1 | 5934 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.1 µs | 17.0 µs | 2.1 µs |
| MySup | 3 | range100 | 1 | 5741 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 41.3 µs | 17.0 µs | 2.1 µs |
| MySup | 3 | oltp_read_only | 1 | 525 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 41.1 µs | 17.0 µs | 2.1 µs |
| MySup | 3 | select_random_points | 1 | 1803 | 8.30 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 35.1 µs | 17.0 µs | 2.1 µs |
| MySup | 3 | select_random_ranges | 1 | 7329 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 34.9 µs | 17.0 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 1 | oltp_point_select | 1 | 11359 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 27.9 µs | 15.5 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 1 | sum100 | 1 | 5781 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 37.6 µs | 15.5 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 1 | range100 | 1 | 5522 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 43.4 µs | 15.5 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 1 | oltp_read_only | 1 | 547 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 42.4 µs | 15.5 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 1 | select_random_points | 1 | 1676 | 8.32 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 35.5 µs | 15.5 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 1 | select_random_ranges | 1 | 7219 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 35.3 µs | 15.5 µs | 2.1 µs |
| MySup, a range through the compact form asked for ahead | 2 | oltp_point_select | 1 | 11905 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 25.8 µs | 13.0 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 2 | sum100 | 1 | 6125 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 35.2 µs | 13.0 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 2 | range100 | 1 | 5506 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.4 µs | 13.0 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 2 | oltp_read_only | 1 | 491 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 41.1 µs | 13.0 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 2 | select_random_points | 1 | 1852 | 8.32 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 33.9 µs | 13.0 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 2 | select_random_ranges | 1 | 7554 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 33.7 µs | 13.0 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 3 | oltp_point_select | 1 | 11188 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 27.4 µs | 15.6 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 3 | sum100 | 1 | 5501 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 39.3 µs | 15.6 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 3 | range100 | 1 | 5219 | 1.70 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 45.1 µs | 15.6 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 3 | oltp_read_only | 1 | 499 | 0.93 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 44.1 µs | 15.6 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 3 | select_random_points | 1 | 1701 | 8.29 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 36.4 µs | 15.6 µs | 2.0 µs |
| MySup, a range through the compact form asked for ahead | 3 | select_random_ranges | 1 | 7339 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 36.2 µs | 15.6 µs | 2.0 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 11854 | 1 | 53.4 µs | 0.85 | 0.0 | 0.23 | 16.4% | 764 |
| oltp_point_select | 1 | MySup | 12473 | 1 | 53.2 µs | 0.75 | 0.0 | 0.18 | 8.8% | 1024 |
| oltp_point_select | 1 | MySup, a range through the compact form asked for ahead | 12358 | 1 | 54.5 µs | 0.75 | 0.0 | 0.18 | 2.1% | 1024 |
| sum100 | 1 | InnoDB | 5855 | 1 | 109.3 µs | 1.98 | 0.0 | 0.48 | 12.0% | 764 |
| sum100 | 1 | MySup | 6130 | 1 | 112.2 µs | 1.71 | 0.0 | 0.38 | 3.1% | 1024 |
| sum100 | 1 | MySup, a range through the compact form asked for ahead | 6433 | 1 | 111.1 µs | 1.71 | 0.0 | 0.38 | 8.6% | 1024 |
| range100 | 1 | InnoDB | 5682 | 1 | 113.2 µs | 1.97 | 0.0 | 0.42 | 14.2% | 764 |
| range100 | 1 | MySup | 5915 | 1 | 113.4 µs | 1.70 | 0.0 | 0.38 | 2.6% | 1024 |
| range100 | 1 | MySup, a range through the compact form asked for ahead | 5858 | 1 | 115.6 µs | 1.70 | 0.0 | 0.40 | 6.4% | 1024 |
| oltp_read_only | 1 | InnoDB | 551 | 16 | 1.17 ms | 16.26 | 0.0 | 3.22 | 13.9% | 764 |
| oltp_read_only | 1 | MySup | 580 | 16 | 1.19 ms | 14.98 | 0.0 | 3.28 | 9.1% | 1024 |
| oltp_read_only | 1 | MySup, a range through the compact form asked for ahead | 562 | 16 | 1.19 ms | 14.98 | 0.0 | 3.46 | 5.1% | 1024 |
| select_random_points | 1 | InnoDB | 1290 | 1 | 400.6 µs | 14.07 | 0.0 | 1.73 | 11.7% | 764 |
| select_random_points | 1 | MySup | 1920 | 1 | 292.2 µs | 8.31 | 0.0 | 1.11 | 1.6% | 1024 |
| select_random_points | 1 | MySup, a range through the compact form asked for ahead | 1900 | 1 | 294.8 µs | 8.31 | 0.0 | 1.15 | 4.7% | 1024 |
| select_random_ranges | 1 | InnoDB | 6338 | 1 | 143.3 µs | 0.00 | 0.0 | 0.30 | 4.6% | 764 |
| select_random_ranges | 1 | MySup | 7491 | 1 | 121.1 µs | 0.00 | 0.0 | 0.22 | 0.8% | 1024 |
| select_random_ranges | 1 | MySup, a range through the compact form asked for ahead | 7633 | 1 | 119.0 µs | 0.00 | 0.0 | 0.21 | 3.1% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7451 | 488 | 2.60 |  | 182 | 2 | the C library's |
| MySup, a range through the compact form asked for ahead | 7451 | 488 | 2.60 |  | 182 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261220T143332Z-1d63149.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.77–9.32 | 40–19592 |

