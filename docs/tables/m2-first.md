# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-first/` by `python3 -m mysupbench report --runs runs/m2-first --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 47.0 (52.4) | 52.8 (56.1) | 1.12× |
| SUM over a 100-row range | 99.2 (105.7) | 138.2 (156.9) | 1.39× |
| Return a 100-row range | 98.5 (109.8) | 150.9 (162.0) | 1.53× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 86.6 µs | 23.3 µs | 28.8 µs | 15.7 µs | 18.8 µs | 30.0 µs | 0.85 | 13.6 | 763 |
| Point select by primary key | MySup | 85.9 µs | 22.7 µs | 33.3 µs | 15.3 µs | 14.6 µs | 25.3 µs | 0.75 | 3.0 | 1024 |
| SUM over a 100-row range | InnoDB | 171.4 µs | 58.4 µs | 47.8 µs | 17.3 µs | 48.0 µs | 70.3 µs | 1.98 | 31.7 | 763 |
| SUM over a 100-row range | MySup | 289.4 µs | 60.1 µs | 94.2 µs | 22.1 µs | 113.1 µs | 144.6 µs | 4.47 | 17.9 | 1024 |
| Return a 100-row range | InnoDB | 175.0 µs | 61.6 µs | 46.6 µs | 21.3 µs | 45.5 µs | 67.7 µs | 1.98 | 31.6 | 764 |
| Return a 100-row range | MySup | 317.2 µs | 63.9 µs | 98.1 µs | 29.9 µs | 125.3 µs | 154.6 µs | 4.45 | 17.8 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup, a range through the compact form asked for ahead tps | against InnoDB | MySup, the compact form always read and a range through it asked for ahead tps | against InnoDB |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 12507 (11554) | 12475 (11664) | -0% | 12769 (12011) | +2% | 13029 (12262) | +4% |
| sum100 | 1 | 6213 (5789) | 3733 (3424) | -40% | 7021 (6430) | +13% | 7114 (6445) | +15% |
| range100 | 1 | 6296 (5687) | 3464 (3116) | -45% | 6439 (5916) | +2% | 6740 (6150) | +7% |
| oltp_read_only | 1 | 573 (530) | 486 (443) | -15% | 600 (551) | +5% | 639 (598) | +12% |
| select_random_points | 1 | 1332 (1204) | 1955 (1845) | +47% | 2028 (1841) | +52% | 2222 (1975) | +67% |
| select_random_ranges | 1 | 7287 (6781) | 9222 (8604) | +27% | 9566 (8781) | +31% | 9822 (9019) | +35% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 11644 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 26.2 µs | 18.7 µs | 1.9 µs |
| MySup | 1 | sum100 | 1 | 3455 | 4.47 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 24.6 µs | 18.7 µs | 1.9 µs |
| MySup | 1 | range100 | 1 | 3152 | 4.45 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 24.9 µs | 18.7 µs | 1.9 µs |
| MySup | 1 | oltp_read_only | 1 | 447 | 1.58 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 24.9 µs | 18.7 µs | 1.9 µs |
| MySup | 1 | select_random_points | 1 | 1849 | 8.39 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 24.4 µs | 18.7 µs | 1.9 µs |
| MySup | 1 | select_random_ranges | 1 | 8658 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 24.1 µs | 18.7 µs | 1.9 µs |
| MySup, a range through the compact form asked for ahead | 1 | oltp_point_select | 1 | 12027 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 25.1 µs | 17.0 µs | 1.8 µs |
| MySup, a range through the compact form asked for ahead | 1 | sum100 | 1 | 6490 | 1.72 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.9 µs | 17.0 µs | 1.8 µs |
| MySup, a range through the compact form asked for ahead | 1 | range100 | 1 | 5907 | 1.71 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 39.6 µs | 17.0 µs | 1.8 µs |
| MySup, a range through the compact form asked for ahead | 1 | oltp_read_only | 1 | 555 | 0.94 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 39.6 µs | 17.0 µs | 1.8 µs |
| MySup, a range through the compact form asked for ahead | 1 | select_random_points | 1 | 1866 | 8.40 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 31.6 µs | 17.0 µs | 1.8 µs |
| MySup, a range through the compact form asked for ahead | 1 | select_random_ranges | 1 | 8906 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 31.3 µs | 17.0 µs | 1.8 µs |
| MySup, the compact form always read and a range through it asked for ahead | 1 | oltp_point_select | 1 | 12219 | 0.75 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range through it asked for ahead | 1 | sum100 | 1 | 6545 | 1.72 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range through it asked for ahead | 1 | range100 | 1 | 6239 | 1.70 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range through it asked for ahead | 1 | oltp_read_only | 1 | 600 | 0.94 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range through it asked for ahead | 1 | select_random_points | 1 | 1991 | 8.42 | 30.02 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range through it asked for ahead | 1 | select_random_ranges | 1 | 9188 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 12507 | 1 | 47.0 µs | 0.85 | 0.0 | 0.16 |  | 763 |
| oltp_point_select | 1 | MySup | 12475 | 1 | 52.8 µs | 0.75 | 0.0 | 0.18 |  | 1024 |
| oltp_point_select | 1 | MySup, a range through the compact form asked for ahead | 12769 | 1 | 51.5 µs | 0.75 | 0.0 | 0.17 |  | 1024 |
| oltp_point_select | 1 | MySup, the compact form always read and a range through it asked for ahead | 13029 | 1 | 51.2 µs | 0.75 | 0.0 | 0.15 |  | 1024 |
| sum100 | 1 | InnoDB | 6213 | 1 | 99.2 µs | 1.98 | 0.0 | 0.35 |  | 763 |
| sum100 | 1 | MySup | 3733 | 1 | 138.2 µs | 4.47 | 0.0 | 0.57 |  | 1024 |
| sum100 | 1 | MySup, a range through the compact form asked for ahead | 7021 | 1 | 97.5 µs | 1.72 | 0.0 | 0.27 |  | 1024 |
| sum100 | 1 | MySup, the compact form always read and a range through it asked for ahead | 7114 | 1 | 91.7 µs | 1.72 | 0.0 | 0.27 |  | 1024 |
| range100 | 1 | InnoDB | 6296 | 1 | 98.5 µs | 1.98 | 0.0 | 0.34 |  | 764 |
| range100 | 1 | MySup | 3464 | 1 | 150.9 µs | 4.45 | 0.0 | 0.64 |  | 1024 |
| range100 | 1 | MySup, a range through the compact form asked for ahead | 6439 | 1 | 99.0 µs | 1.71 | 0.0 | 0.33 |  | 1024 |
| range100 | 1 | MySup, the compact form always read and a range through it asked for ahead | 6740 | 1 | 95.0 µs | 1.70 | 0.0 | 0.28 |  | 1024 |
| oltp_read_only | 1 | InnoDB | 573 | 16 | 1.07 ms | 16.30 | 0.0 | 2.96 |  | 764 |
| oltp_read_only | 1 | MySup | 486 | 16 | 1.23 ms | 25.24 | 0.0 | 3.37 |  | 1024 |
| oltp_read_only | 1 | MySup, a range through the compact form asked for ahead | 600 | 16 | 1.10 ms | 15.02 | 0.0 | 2.64 |  | 1024 |
| oltp_read_only | 1 | MySup, the compact form always read and a range through it asked for ahead | 639 | 16 | 979.5 µs | 15.02 | 0.0 | 2.31 |  | 1024 |
| select_random_points | 1 | InnoDB | 1332 | 1 | 400.3 µs | 14.11 | 0.0 | 1.50 |  | 764 |
| select_random_points | 1 | MySup | 1955 | 1 | 282.4 µs | 8.39 | 0.0 | 1.00 |  | 1024 |
| select_random_points | 1 | MySup, a range through the compact form asked for ahead | 2028 | 1 | 266.7 µs | 8.40 | 0.0 | 0.99 |  | 1024 |
| select_random_points | 1 | MySup, the compact form always read and a range through it asked for ahead | 2222 | 1 | 244.2 µs | 8.42 | 0.0 | 0.92 |  | 1024 |
| select_random_ranges | 1 | InnoDB | 7287 | 1 | 122.1 µs | 0.00 | 0.0 | 0.23 |  | 763 |
| select_random_ranges | 1 | MySup | 9222 | 1 | 95.3 µs | 0.00 | 0.0 | 0.17 |  | 1024 |
| select_random_ranges | 1 | MySup, a range through the compact form asked for ahead | 9566 | 1 | 93.2 µs | 0.00 | 0.0 | 0.15 |  | 1024 |
| select_random_ranges | 1 | MySup, the compact form always read and a range through it asked for ahead | 9822 | 1 | 88.8 µs | 0.00 | 0.0 | 0.15 |  | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7480 | 490 | 2.61 |  | 125 | 2 | the C library's |
| MySup, a range through the compact form asked for ahead | 7480 | 490 | 2.61 |  | 125 | 2 | the C library's |
| MySup, the compact form always read and a range through it asked for ahead | 7480 | 490 | 2.61 |  | 125 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261220T113546Z-76d9bda.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 11.08–12.85 | 29–42 |

