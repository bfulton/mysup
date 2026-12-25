# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-turns/` by `python3 -m mysupbench report --runs runs/m2-turns --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 92.3 (99.3) | 86.3 (92.3) | 0.94× |
| SUM over a 100-row range | 174.7 (213.9) | 137.0 (150.3) | 0.78× |
| Return a 100-row range | 182.0 (192.1) | 141.3 (149.2) | 0.78× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 149.8 µs | 42.7 µs | 56.2 µs | 22.0 µs | 28.9 µs | 55.1 µs | 0.85 | 13.5 | 754 |
| Point select by primary key | MySup | 139.4 µs | 35.8 µs | 56.3 µs | 24.3 µs | 23.1 µs | 46.6 µs | 0.74 | 2.9 | 1024 |
| SUM over a 100-row range | InnoDB | 321.2 µs | 107.1 µs | 93.7 µs | 30.4 µs | 90.0 µs | 130.1 µs | 1.97 | 31.5 | 754 |
| SUM over a 100-row range | MySup | 220.7 µs | 83.4 µs | 71.7 µs | 25.4 µs | 40.2 µs | 75.7 µs | 0.97 | 15.9 | 1024 |
| Return a 100-row range | InnoDB | 323.7 µs | 104.4 µs | 93.9 µs | 37.4 µs | 88.0 µs | 127.4 µs | 1.97 | 31.5 | 754 |
| Return a 100-row range | MySup | 225.6 µs | 82.4 µs | 73.3 µs | 34.0 µs | 35.9 µs | 70.5 µs | 0.94 | 15.9 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 187.2 µs | 38.5 µs | 47.1 µs | 28.7 µs | 72.9 µs | 59.4 µs | 0.83 | 13.4 | 777 |
| oltp_point_select | MySup | 168.6 µs | 31.4 µs | 48.4 µs | 26.0 µs | 62.7 µs | 50.8 µs | 0.77 | 3.1 | 1024 |
| sum100 | InnoDB | 351.8 µs | 93.4 µs | 79.8 µs | 32.1 µs | 146.6 µs | 134.0 µs | 1.96 | 31.4 | 777 |
| sum100 | MySup | 273.8 µs | 71.8 µs | 75.7 µs | 34.7 µs | 91.6 µs | 77.9 µs | 0.99 | 16.7 | 1024 |
| range100 | InnoDB | 365.7 µs | 96.5 µs | 81.6 µs | 39.1 µs | 148.4 µs | 131.7 µs | 1.95 | 31.2 | 777 |
| range100 | MySup | 286.2 µs | 74.8 µs | 75.7 µs | 39.8 µs | 95.9 µs | 77.8 µs | 1.00 | 16.8 | 1024 |
| oltp_read_only | InnoDB | 232.3 µs | 57.0 µs | 54.6 µs | 31.4 µs | 89.3 µs | 68.6 µs | 1.00 | 15.9 | 777 |
| oltp_read_only | MySup | 200.0 µs | 46.4 µs | 53.7 µs | 30.1 µs | 69.9 µs | 58.5 µs | 0.80 | 6.4 | 1024 |
| select_random_points | InnoDB | 1.18 ms | 241.7 µs | 231.7 µs | 45.7 µs | 658.3 µs | 687.9 µs | 9.38 | 150.1 | 777 |
| select_random_points | MySup | 1.06 ms | 175.9 µs | 298.7 µs | 46.3 µs | 538.5 µs | 580.7 µs | 8.90 | 35.6 | 1024 |
| select_random_ranges | InnoDB | 158.1 µs | 140.5 µs | 1.4 µs | 13.0 µs | 3.2 µs | 0.0 µs | 0.00 | 0.0 | 777 |
| select_random_ranges | MySup | 134.3 µs | 116.5 µs | 2.9 µs | 12.5 µs | 2.4 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup on supdb's main tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 7597 (6703) | 8181 (6987) | +8% | 8109 (7263) | +7% |
| oltp_point_select | 4 | 22423 (21296) | 25963 (23440) | +16% | 25940 (23903) | +16% |
| sum100 | 1 | 3949 (2878) | 5715 (4622) | +45% | 5515 (4634) | +40% |
| sum100 | 4 | 11844 (11427) | 15126 (14631) | +28% | 14827 (14317) | +25% |
| range100 | 1 | 3642 (3189) | 5303 (4752) | +46% | 4997 (4670) | +37% |
| range100 | 4 | 11449 (10989) | 14556 (14026) | +27% | 14307 (13779) | +25% |
| oltp_read_only | 1 | 389 (343) | 445 (409) | +14% | 441 (400) | +13% |
| oltp_read_only | 4 | 1143 (1095) | 1327 (1261) | +16% | 1345 (1248) | +18% |
| select_random_points | 1 | 1092 (947) | 1363 (1153) | +25% | 1384 (1167) | +27% |
| select_random_points | 4 | 3654 (3423) | 4068 (3890) | +11% | 4042 (3735) | +11% |
| select_random_ranges | 1 | 5650 (5417) | 5914 (5621) | +5% | 5931 (5738) | +5% |
| select_random_ranges | 4 | 29799 (25616) | 35291 (31244) | +18% | 35459 (33388) | +19% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +8% | +9% | +6% |
| oltp_point_select | 1 | MySup on supdb's main | +7% | +6% | +18% |
| oltp_point_select | 4 | MySup | +16% | +16% | +16% |
| oltp_point_select | 4 | MySup on supdb's main | +16% | +14% | +18% |
| sum100 | 1 | MySup | +45% | +42% | +56% |
| sum100 | 1 | MySup on supdb's main | +40% | +36% | +77% |
| sum100 | 4 | MySup | +28% | +29% | +32% |
| sum100 | 4 | MySup on supdb's main | +25% | +26% | +28% |
| range100 | 1 | MySup | +46% | +45% | +47% |
| range100 | 1 | MySup on supdb's main | +37% | +37% | +45% |
| range100 | 4 | MySup | +27% | +27% | +26% |
| range100 | 4 | MySup on supdb's main | +25% | +25% | +25% |
| oltp_read_only | 1 | MySup | +14% | +15% | +20% |
| oltp_read_only | 1 | MySup on supdb's main | +13% | +13% | +17% |
| oltp_read_only | 4 | MySup | +16% | +16% | +18% |
| oltp_read_only | 4 | MySup on supdb's main | +18% | +19% | +13% |
| select_random_points | 1 | MySup | +25% | +25% | +9% |
| select_random_points | 1 | MySup on supdb's main | +27% | +26% | +17% |
| select_random_points | 4 | MySup | +11% | +11% | +15% |
| select_random_points | 4 | MySup on supdb's main | +11% | +10% | +9% |
| select_random_ranges | 1 | MySup | +5% | +4% | +3% |
| select_random_ranges | 1 | MySup on supdb's main | +5% | +5% | +4% |
| select_random_ranges | 4 | MySup | +18% | +19% | +26% |
| select_random_ranges | 4 | MySup on supdb's main | +19% | +20% | +30% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup on supdb's main tps | MySup against InnoDB | MySup against MySup on supdb's main |
|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 12 | 7172 | 6676 | 7292 | +7.4% [+4.5%, +10.3%] | -1.9% [-6.2%, +2.6%] |
| sum100 | 1 | 12 | 4532 | 3114 | 4581 | +44.9% [+36.6%, +53.8%] | -2.0% [-10.1%, +6.8%] |
| range100 | 1 | 12 | 4433 | 3089 | 4454 | +42.8% [+34.5%, +51.5%] | -1.2% [-6.7%, +4.7%] |
| sum100 | 4 | 12 | 14611 | 11369 | 14223 | +28.5% [+26.7%, +30.4%] | +2.8% [+1.1%, +4.4%] |
| range100 | 4 | 12 | 13977 | 10939 | 13691 | +27.8% [+25.3%, +30.3%] | +2.1% [-0.4%, +4.6%] |
| oltp_point_select | 4 | 12 | 23728 | 21368 | 23845 | +11.0% [+8.9%, +13.2%] | -0.4% [-3.8%, +3.1%] |
| oltp_read_only | 1 | 12 | 381 | 333 | 391 | +14.3% [+6.4%, +22.8%] | -2.8% [-8.5%, +3.2%] |
| oltp_read_only | 4 | 12 | 1250 | 1076 | 1239 | +16.3% [+12.9%, +19.7%] | +0.9% [-2.0%, +3.9%] |
| select_random_points | 1 | 12 | 1142 | 949 | 1166 | +19.8% [+13.1%, +27.0%] | -2.4% [-5.5%, +0.9%] |
| select_random_points | 4 | 12 | 3776 | 3397 | 3700 | +11.2% [+6.3%, +16.3%] | +2.1% [-1.2%, +5.4%] |
| select_random_ranges | 1 | 12 | 5576 | 5272 | 5613 | +5.9% [+3.3%, +8.6%] | -0.6% [-1.8%, +0.6%] |
| select_random_ranges | 4 | 12 | 29791 | 25308 | 31702 | +17.2% [+8.0%, +27.1%] | -6.4% [-14.7%, +2.7%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 149.8 µs | 42.7 µs | 56.2 µs | 22.0 µs | 28.9 µs | 55.1 µs | 0.85 | 13.5 |
| oltp_point_select | 1 | MySup | 139.4 µs | 35.8 µs | 56.3 µs | 24.3 µs | 23.1 µs | 46.6 µs | 0.74 | 2.9 |
| oltp_point_select | 1 | MySup on supdb's main | 137.1 µs | 35.8 µs | 55.9 µs | 24.4 µs | 21.1 µs | 44.9 µs | 0.74 | 2.9 |
| sum100 | 1 | InnoDB | 321.2 µs | 107.1 µs | 93.7 µs | 30.4 µs | 90.0 µs | 130.1 µs | 1.97 | 31.5 |
| sum100 | 1 | MySup | 220.7 µs | 83.4 µs | 71.7 µs | 25.4 µs | 40.2 µs | 75.7 µs | 0.97 | 15.9 |
| sum100 | 1 | MySup on supdb's main | 218.3 µs | 79.6 µs | 75.6 µs | 25.1 µs | 37.9 µs | 100.9 µs | 1.63 | 16.0 |
| range100 | 1 | InnoDB | 323.7 µs | 104.4 µs | 93.9 µs | 37.4 µs | 88.0 µs | 127.4 µs | 1.97 | 31.5 |
| range100 | 1 | MySup | 225.6 µs | 82.4 µs | 73.3 µs | 34.0 µs | 35.9 µs | 70.5 µs | 0.94 | 15.9 |
| range100 | 1 | MySup on supdb's main | 224.5 µs | 79.9 µs | 75.7 µs | 33.3 µs | 35.6 µs | 97.3 µs | 1.60 | 16.0 |
| sum100 | 4 | InnoDB | 351.8 µs | 93.4 µs | 79.8 µs | 32.1 µs | 146.6 µs | 134.0 µs | 1.96 | 31.4 |
| sum100 | 4 | MySup | 273.8 µs | 71.8 µs | 75.7 µs | 34.7 µs | 91.6 µs | 77.9 µs | 0.99 | 16.7 |
| sum100 | 4 | MySup on supdb's main | 281.2 µs | 70.1 µs | 80.5 µs | 34.1 µs | 96.5 µs | 116.4 µs | 1.68 | 16.7 |
| range100 | 4 | InnoDB | 365.7 µs | 96.5 µs | 81.6 µs | 39.1 µs | 148.4 µs | 131.7 µs | 1.95 | 31.2 |
| range100 | 4 | MySup | 286.2 µs | 74.8 µs | 75.7 µs | 39.8 µs | 95.9 µs | 77.8 µs | 1.00 | 16.8 |
| range100 | 4 | MySup on supdb's main | 292.2 µs | 73.0 µs | 79.5 µs | 39.1 µs | 100.6 µs | 126.9 µs | 1.69 | 17.9 |
| oltp_point_select | 4 | InnoDB | 187.2 µs | 38.5 µs | 47.1 µs | 28.7 µs | 72.9 µs | 59.4 µs | 0.83 | 13.4 |
| oltp_point_select | 4 | MySup | 168.6 µs | 31.4 µs | 48.4 µs | 26.0 µs | 62.7 µs | 50.8 µs | 0.77 | 3.1 |
| oltp_point_select | 4 | MySup on supdb's main | 167.8 µs | 30.8 µs | 47.9 µs | 25.9 µs | 63.1 µs | 50.9 µs | 0.77 | 3.1 |
| oltp_read_only | 1 | InnoDB | 187.4 µs | 62.3 µs | 60.4 µs | 25.9 µs | 38.8 µs | 64.0 µs | 1.00 | 16.1 |
| oltp_read_only | 1 | MySup | 164.2 µs | 53.6 µs | 57.6 µs | 26.4 µs | 26.5 µs | 67.9 µs | 0.80 | 7.3 |
| oltp_read_only | 1 | MySup on supdb's main | 160.0 µs | 51.2 µs | 57.2 µs | 26.6 µs | 25.0 µs | 60.4 µs | 0.94 | 6.0 |
| oltp_read_only | 4 | InnoDB | 232.3 µs | 57.0 µs | 54.6 µs | 31.4 µs | 89.3 µs | 68.6 µs | 1.00 | 15.9 |
| oltp_read_only | 4 | MySup | 200.0 µs | 46.4 µs | 53.7 µs | 30.1 µs | 69.9 µs | 58.5 µs | 0.80 | 6.4 |
| oltp_read_only | 4 | MySup on supdb's main | 201.7 µs | 46.2 µs | 55.2 µs | 29.8 µs | 70.6 µs | 62.5 µs | 0.95 | 6.1 |
| select_random_points | 1 | InnoDB | 1.05 ms | 252.3 µs | 349.7 µs | 48.5 µs | 403.3 µs | 621.0 µs | 11.79 | 188.6 |
| select_random_points | 1 | MySup | 875.8 µs | 184.7 µs | 341.6 µs | 46.7 µs | 302.7 µs | 485.8 µs | 9.70 | 38.8 |
| select_random_points | 1 | MySup on supdb's main | 857.8 µs | 183.9 µs | 328.3 µs | 46.0 µs | 299.6 µs | 477.9 µs | 9.66 | 38.7 |
| select_random_points | 4 | InnoDB | 1.18 ms | 241.7 µs | 231.7 µs | 45.7 µs | 658.3 µs | 687.9 µs | 9.38 | 150.1 |
| select_random_points | 4 | MySup | 1.06 ms | 175.9 µs | 298.7 µs | 46.3 µs | 538.5 µs | 580.7 µs | 8.90 | 35.6 |
| select_random_points | 4 | MySup on supdb's main | 1.08 ms | 178.5 µs | 302.8 µs | 47.0 µs | 552.8 µs | 593.2 µs | 8.91 | 35.6 |
| select_random_ranges | 1 | InnoDB | 189.7 µs | 145.4 µs | 26.0 µs | 26.9 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | MySup | 179.3 µs | 127.9 µs | 33.1 µs | 28.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | MySup on supdb's main | 178.2 µs | 124.7 µs | 35.5 µs | 28.6 µs | 0.0 µs | 0.1 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | InnoDB | 158.1 µs | 140.5 µs | 1.4 µs | 13.0 µs | 3.2 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | MySup | 134.3 µs | 116.5 µs | 2.9 µs | 12.5 µs | 2.4 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | MySup on supdb's main | 126.2 µs | 109.3 µs | 2.7 µs | 11.9 µs | 2.2 µs | 0.1 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 7792 | 0.74 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | sum100 | 1 | 5424 | 0.96 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | range100 | 1 | 4953 | 0.94 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | sum100 | 4 | 14863 | 0.99 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | range100 | 4 | 14257 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.8 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | oltp_point_select | 4 | 23365 | 0.78 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 52.1 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | oltp_read_only | 1 | 425 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 50.8 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | oltp_read_only | 4 | 1269 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 52.4 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | select_random_points | 1 | 1287 | 9.58 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 46.9 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | select_random_points | 4 | 3984 | 8.95 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 50.0 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | select_random_ranges | 1 | 5830 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.9 µs | 28.0 µs | 1.4 µs |
| MySup | 1 | select_random_ranges | 4 | 33322 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.7 µs | 28.0 µs | 1.4 µs |
| MySup | 2 | oltp_point_select | 1 | 6553 | 0.73 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 47.6 µs | 44.6 µs | 24.4 µs |
| MySup | 2 | sum100 | 1 | 3639 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 47.6 µs | 44.6 µs | 24.4 µs |
| MySup | 2 | range100 | 1 | 3913 | 0.94 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 47.6 µs | 44.6 µs | 24.4 µs |
| MySup | 2 | sum100 | 4 | 14358 | 0.99 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 47.7 µs | 44.6 µs | 24.4 µs |
| MySup | 2 | range100 | 4 | 13698 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 47.7 µs | 44.6 µs | 24.4 µs |
| MySup | 2 | oltp_point_select | 4 | 24090 | 0.77 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 57.4 µs | 44.6 µs | 19.6 µs |
| MySup | 2 | oltp_read_only | 1 | 336 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 57.2 µs | 44.6 µs | 19.6 µs |
| MySup | 2 | oltp_read_only | 4 | 1231 | 0.79 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 58.4 µs | 44.6 µs | 18.6 µs |
| MySup | 2 | select_random_points | 1 | 997 | 9.85 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 53.8 µs | 44.6 µs | 10.3 µs |
| MySup | 2 | select_random_points | 4 | 3567 | 8.85 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 58.4 µs | 44.6 µs | 7.1 µs |
| MySup | 2 | select_random_ranges | 1 | 5322 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 58.3 µs | 44.6 µs | 7.1 µs |
| MySup | 2 | select_random_ranges | 4 | 26261 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 58.1 µs | 44.6 µs | 7.1 µs |
| MySup on supdb's main | 1 | oltp_point_select | 1 | 7642 | 0.74 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 43.1 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | sum100 | 1 | 5089 | 1.62 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 47.0 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | range100 | 1 | 4723 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 49.3 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | sum100 | 4 | 14584 | 1.68 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 67.1 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | range100 | 4 | 13827 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 75.4 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | oltp_point_select | 4 | 23878 | 0.78 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 70.3 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | oltp_read_only | 1 | 430 | 0.95 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 68.3 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | oltp_read_only | 4 | 1293 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 67.8 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | select_random_points | 1 | 1285 | 9.56 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 62.1 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | select_random_points | 4 | 3955 | 8.95 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 60.0 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | select_random_ranges | 1 | 5875 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 59.9 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 1 | select_random_ranges | 4 | 34287 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 59.7 µs | 26.9 µs | 1.5 µs |
| MySup on supdb's main | 2 | oltp_point_select | 1 | 6942 | 0.73 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 44.6 µs | 44.9 µs | 23.7 µs |
| MySup on supdb's main | 2 | sum100 | 1 | 4073 | 1.64 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 52.2 µs | 44.9 µs | 23.7 µs |
| MySup on supdb's main | 2 | range100 | 1 | 4184 | 1.60 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 56.7 µs | 44.9 µs | 23.7 µs |
| MySup on supdb's main | 2 | sum100 | 4 | 13863 | 1.68 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 75.9 µs | 44.9 µs | 23.7 µs |
| MySup on supdb's main | 2 | range100 | 4 | 13556 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 83.4 µs | 44.9 µs | 23.7 µs |
| MySup on supdb's main | 2 | oltp_point_select | 4 | 23811 | 0.77 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 76.0 µs | 44.9 µs | 18.0 µs |
| MySup on supdb's main | 2 | oltp_read_only | 1 | 352 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 75.1 µs | 44.9 µs | 18.0 µs |
| MySup on supdb's main | 2 | oltp_read_only | 4 | 1186 | 0.95 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 74.7 µs | 44.9 µs | 15.8 µs |
| MySup on supdb's main | 2 | select_random_points | 1 | 1046 | 9.79 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 69.7 µs | 44.9 µs | 8.9 µs |
| MySup on supdb's main | 2 | select_random_points | 4 | 3446 | 8.87 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 68.4 µs | 44.9 µs | 6.0 µs |
| MySup on supdb's main | 2 | select_random_ranges | 1 | 5350 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 68.3 µs | 44.9 µs | 6.0 µs |
| MySup on supdb's main | 2 | select_random_ranges | 4 | 29117 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 68.1 µs | 44.9 µs | 6.0 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 7597 | 1 | 92.3 µs | 0.85 | 0.0 | 0.38 | 14.4% | 754 |
| oltp_point_select | 1 | MySup | 8181 | 1 | 86.3 µs | 0.74 | 0.0 | 0.34 | 17.6% | 1024 |
| oltp_point_select | 1 | MySup on supdb's main | 8109 | 1 | 86.4 µs | 0.74 | 0.0 | 0.32 | 4.3% | 1024 |
| oltp_point_select | 4 | InnoDB | 22423 | 1 | 82.7 µs | 0.83 | 0.0 | 0.42 | 0.9% | 777 |
| oltp_point_select | 4 | MySup | 25963 | 1 | 75.7 µs | 0.77 | 0.0 | 0.45 | 1.3% | 1024 |
| oltp_point_select | 4 | MySup on supdb's main | 25940 | 1 | 74.7 µs | 0.77 | 0.0 | 0.45 | 3.0% | 1024 |
| sum100 | 1 | InnoDB | 3949 | 1 | 174.7 µs | 1.97 | 0.0 | 0.68 | 33.9% | 754 |
| sum100 | 1 | MySup | 5715 | 1 | 137.0 µs | 0.97 | 0.0 | 0.41 | 24.9% | 1024 |
| sum100 | 1 | MySup on supdb's main | 5515 | 1 | 140.1 µs | 1.63 | 0.0 | 0.45 | 7.8% | 1024 |
| sum100 | 4 | InnoDB | 11844 | 1 | 168.8 µs | 1.96 | 0.0 | 0.74 | 3.9% | 777 |
| sum100 | 4 | MySup | 15126 | 1 | 143.6 µs | 0.99 | 0.0 | 0.61 | 1.5% | 1024 |
| sum100 | 4 | MySup on supdb's main | 14827 | 1 | 146.3 µs | 1.68 | 0.0 | 0.64 | 2.4% | 1024 |
| range100 | 1 | InnoDB | 3642 | 1 | 182.0 µs | 1.97 | 0.0 | 0.56 | 8.5% | 754 |
| range100 | 1 | MySup | 5303 | 1 | 141.3 µs | 0.94 | 0.0 | 0.39 | 6.8% | 1024 |
| range100 | 1 | MySup on supdb's main | 4997 | 1 | 145.9 µs | 1.60 | 0.0 | 0.40 | 2.2% | 1024 |
| range100 | 4 | InnoDB | 11449 | 1 | 174.1 µs | 1.95 | 0.0 | 0.75 | 1.3% | 777 |
| range100 | 4 | MySup | 14556 | 1 | 146.2 µs | 1.00 | 0.0 | 0.61 | 2.0% | 1024 |
| range100 | 4 | MySup on supdb's main | 14307 | 1 | 146.7 µs | 1.69 | 0.4 | 0.65 | 1.3% | 1024 |
| oltp_read_only | 1 | InnoDB | 389 | 16 | 1.81 ms | 16.05 | 0.0 | 4.54 | 15.1% | 776 |
| oltp_read_only | 1 | MySup | 445 | 16 | 1.64 ms | 12.83 | 6.6 | 3.70 | 10.7% | 1024 |
| oltp_read_only | 1 | MySup on supdb's main | 441 | 16 | 1.60 ms | 15.10 | 0.0 | 3.65 | 11.6% | 1024 |
| oltp_read_only | 4 | InnoDB | 1143 | 16 | 1.72 ms | 15.95 | 0.0 | 5.37 | 3.0% | 777 |
| oltp_read_only | 4 | MySup | 1327 | 16 | 1.55 ms | 12.74 | 2.0 | 4.87 | 0.7% | 1024 |
| oltp_read_only | 4 | MySup on supdb's main | 1345 | 16 | 1.53 ms | 15.25 | 0.0 | 4.82 | 8.4% | 1024 |
| select_random_points | 1 | InnoDB | 1092 | 1 | 545.5 µs | 11.79 | 0.0 | 1.90 | 11.0% | 777 |
| select_random_points | 1 | MySup | 1363 | 1 | 455.0 µs | 9.70 | 0.0 | 1.69 | 24.3% | 1024 |
| select_random_points | 1 | MySup on supdb's main | 1384 | 1 | 455.3 µs | 9.66 | 0.0 | 1.70 | 17.9% | 1024 |
| select_random_points | 4 | InnoDB | 3654 | 1 | 448.5 µs | 9.38 | 0.0 | 2.22 | 9.5% | 777 |
| select_random_points | 4 | MySup | 4068 | 1 | 447.4 µs | 8.90 | 0.0 | 2.11 | 5.6% | 1024 |
| select_random_points | 4 | MySup on supdb's main | 4042 | 1 | 449.7 µs | 8.91 | 0.0 | 2.22 | 10.2% | 1024 |
| select_random_ranges | 1 | InnoDB | 5650 | 1 | 161.4 µs | 0.00 | 0.0 | 0.29 | 3.9% | 777 |
| select_random_ranges | 1 | MySup | 5914 | 1 | 150.7 µs | 0.00 | 0.0 | 0.27 | 5.5% | 1024 |
| select_random_ranges | 1 | MySup on supdb's main | 5931 | 1 | 151.8 µs | 0.00 | 0.0 | 0.25 | 4.5% | 1024 |
| select_random_ranges | 4 | InnoDB | 29799 | 1 | 123.9 µs | 0.00 | 0.0 | 0.30 | 11.7% | 777 |
| select_random_ranges | 4 | MySup | 35291 | 1 | 103.4 µs | 0.00 | 0.0 | 0.27 | 5.7% | 1024 |
| select_random_ranges | 4 | MySup on supdb's main | 35459 | 1 | 102.7 µs | 0.00 | 0.0 | 0.23 | 3.7% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |
| MySup on supdb's main | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261225T145033Z-c0b7021.json | Intel(R) Xeon(R) Processor @ 2.60GHz | 8.51–9.00 | 68–73 |

