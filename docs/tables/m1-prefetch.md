# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m1-prefetch/` by `python3 -m mysupbench report --runs runs/m1-prefetch --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB |
|---|---|
| Point select by primary key | 53.8 (55.8) |
| SUM over a 100-row range | 110.2 (120.9) |
| Return a 100-row range | 112.3 (122.8) |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 92.7 µs | 24.9 µs | 32.3 µs | 15.9 µs | 19.7 µs | 32.2 µs | 0.85 | 13.6 | 763 |
| SUM over a 100-row range | InnoDB | 199.4 µs | 71.2 µs | 51.3 µs | 18.9 µs | 58.0 µs | 80.2 µs | 1.98 | 31.7 | 764 |
| Return a 100-row range | InnoDB | 207.5 µs | 72.1 µs | 52.7 µs | 24.9 µs | 57.8 µs | 79.7 µs | 1.98 | 31.7 | 764 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup, a range's bytes asked for ahead tps | against InnoDB | MySup, the compact form always read and a range asked for ahead tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 11626 (10882) | 11435 (10806) | -2% | 11939 (11128) | +3% |
| sum100 | 1 | 5873 (4975) | 2137 (1909) | -64% | 1396 (1276) | -76% |
| range100 | 1 | 5549 (4886) | 1338 (1223) | -76% | 1436 (1299) | -74% |
| oltp_read_only | 1 | 532 (496) | 246 (223) | -54% | 252 (226) | -53% |
| select_random_points | 1 | 1257 (1090) | 1924 (1782) | +53% | 1915 (1739) | +52% |
| select_random_ranges | 1 | 6327 (5872) | 4032 (3751) | -36% | 3923 (3551) | -38% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup, a range's bytes asked for ahead | -2% | -3% | +1% |
| oltp_point_select | 1 | MySup, the compact form always read and a range asked for ahead | +3% | -2% | +7% |
| sum100 | 1 | MySup, a range's bytes asked for ahead | -64% | -65% | -61% |
| sum100 | 1 | MySup, the compact form always read and a range asked for ahead | -76% | -78% | -74% |
| range100 | 1 | MySup, a range's bytes asked for ahead | -76% | -77% | -74% |
| range100 | 1 | MySup, the compact form always read and a range asked for ahead | -74% | -78% | -72% |
| oltp_read_only | 1 | MySup, a range's bytes asked for ahead | -54% | -57% | -50% |
| oltp_read_only | 1 | MySup, the compact form always read and a range asked for ahead | -53% | -57% | -51% |
| select_random_points | 1 | MySup, a range's bytes asked for ahead | +53% | +57% | +51% |
| select_random_points | 1 | MySup, the compact form always read and a range asked for ahead | +52% | +52% | +53% |
| select_random_ranges | 1 | MySup, a range's bytes asked for ahead | -36% | -38% | -36% |
| select_random_ranges | 1 | MySup, the compact form always read and a range asked for ahead | -38% | -42% | -37% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup, a range's bytes asked for ahead | 1 | oltp_point_select | 1 | 10478 | 0.82 | 0.94 | 0.00 | SUSPECT: raw, counted | 0, 0, 1 | 14 ns | 63.0 µs | 6.2 µs |
| MySup, a range's bytes asked for ahead | 1 | sum100 | 1 | 1883 | 5.87 | 0.00 | 0.00 | SUSPECT: raw, counted | 0, 0, 1 | 1.0 µs | 63.0 µs | 6.2 µs |
| MySup, a range's bytes asked for ahead | 1 | range100 | 1 | 1195 | 11.46 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 1 | 7.8 µs | 63.0 µs | 6.2 µs |
| MySup, a range's bytes asked for ahead | 1 | oltp_read_only | 1 | 208 | 3.35 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 1 | 7.8 µs | 63.0 µs | 6.2 µs |
| MySup, a range's bytes asked for ahead | 1 | select_random_points | 1 | 1722 | 8.58 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 1 | 10.5 µs | 63.0 µs | 6.2 µs |
| MySup, a range's bytes asked for ahead | 1 | select_random_ranges | 1 | 3666 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 1 | 5.1 µs | 63.0 µs | 6.2 µs |
| MySup, a range's bytes asked for ahead | 2 | oltp_point_select | 1 | 10479 | 0.81 | 0.95 | 0.00 | SUSPECT: raw, counted | 0, 0, 1 | 50 ns | 67.1 µs | 5.0 µs |
| MySup, a range's bytes asked for ahead | 2 | sum100 | 1 | 1952 | 5.65 | 0.00 | 0.00 | SUSPECT: raw, counted | 0, 0, 1 | 776 ns | 67.1 µs | 5.0 µs |
| MySup, a range's bytes asked for ahead | 2 | range100 | 1 | 1231 | 11.43 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 1 | 7.2 µs | 67.1 µs | 5.0 µs |
| MySup, a range's bytes asked for ahead | 2 | oltp_read_only | 1 | 231 | 3.36 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 1 | 7.2 µs | 67.1 µs | 5.0 µs |
| MySup, a range's bytes asked for ahead | 2 | select_random_points | 1 | 1821 | 8.63 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 1 | 9.7 µs | 67.1 µs | 5.0 µs |
| MySup, a range's bytes asked for ahead | 2 | select_random_ranges | 1 | 3818 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 1 | 4.0 µs | 67.1 µs | 5.0 µs |
| MySup, the compact form always read and a range asked for ahead | 1 | oltp_point_select | 1 | 10544 | 0.75 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 1 | sum100 | 1 | 1171 | 11.29 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 1 | range100 | 1 | 1220 | 11.12 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 1 | oltp_read_only | 1 | 212 | 3.28 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 1 | select_random_points | 1 | 1672 | 8.37 | 30.01 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 1 | select_random_ranges | 1 | 3177 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 2 | oltp_point_select | 1 | 11511 | 0.75 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 2 | sum100 | 1 | 1333 | 11.27 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 2 | range100 | 1 | 1379 | 11.07 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 2 | oltp_read_only | 1 | 240 | 3.30 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 2 | select_random_points | 1 | 1822 | 8.42 | 29.99 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read and a range asked for ahead | 2 | select_random_ranges | 1 | 3747 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 11626 | 1 | 53.8 µs | 0.85 | 0.0 | 0.19 | 4.6% | 763 |
| oltp_point_select | 1 | MySup, a range's bytes asked for ahead | 11435 | 1 | 56.4 µs | 0.81 | 0.0 | 0.21 | 0.9% | 1024 |
| oltp_point_select | 1 | MySup, the compact form always read and a range asked for ahead | 11939 | 1 | 54.3 µs | 0.75 | 0.0 | 0.20 | 4.8% | 1024 |
| sum100 | 1 | InnoDB | 5873 | 1 | 110.2 µs | 1.98 | 0.0 | 0.48 | 12.0% | 764 |
| sum100 | 1 | MySup, a range's bytes asked for ahead | 2137 | 1 | 282.0 µs | 5.76 | 0.0 | 0.99 | 0.7% | 1024 |
| sum100 | 1 | MySup, the compact form always read and a range asked for ahead | 1396 | 1 | 403.0 µs | 11.28 | 0.0 | 1.64 | 6.0% | 1024 |
| range100 | 1 | InnoDB | 5549 | 1 | 112.3 µs | 1.98 | 0.0 | 0.49 | 12.1% | 764 |
| range100 | 1 | MySup, a range's bytes asked for ahead | 1338 | 1 | 419.4 µs | 11.44 | 0.0 | 1.54 | 0.7% | 1024 |
| range100 | 1 | MySup, the compact form always read and a range asked for ahead | 1436 | 1 | 391.0 µs | 11.09 | 0.0 | 1.35 | 11.8% | 1024 |
| oltp_read_only | 1 | InnoDB | 532 | 16 | 1.17 ms | 16.28 | 0.0 | 3.56 | 2.6% | 764 |
| oltp_read_only | 1 | MySup, a range's bytes asked for ahead | 246 | 16 | 2.43 ms | 53.72 | 0.0 | 7.45 | 10.9% | 1024 |
| oltp_read_only | 1 | MySup, the compact form always read and a range asked for ahead | 252 | 16 | 2.32 ms | 52.60 | 0.0 | 7.37 | 9.8% | 1024 |
| select_random_points | 1 | InnoDB | 1257 | 1 | 408.1 µs | 14.06 | 0.0 | 1.81 | 4.3% | 764 |
| select_random_points | 1 | MySup, a range's bytes asked for ahead | 1924 | 1 | 289.2 µs | 8.61 | 0.0 | 1.12 | 0.0% | 1024 |
| select_random_points | 1 | MySup, the compact form always read and a range asked for ahead | 1915 | 1 | 283.3 µs | 8.39 | 0.0 | 1.17 | 4.9% | 1024 |
| select_random_ranges | 1 | InnoDB | 6327 | 1 | 142.5 µs | 0.00 | 0.0 | 0.31 | 0.4% | 764 |
| select_random_ranges | 1 | MySup, a range's bytes asked for ahead | 4032 | 1 | 227.2 µs | 0.00 | 0.0 | 0.48 | 2.6% | 1024 |
| select_random_ranges | 1 | MySup, the compact form always read and a range asked for ahead | 3923 | 1 | 226.8 µs | 0.00 | 0.0 | 0.51 | 7.3% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup, a range's bytes asked for ahead | 7489 | 491 | 2.61 |  | 140 | 2 | the C library's |
| MySup, the compact form always read and a range asked for ahead | 7489 | 491 | 2.61 |  | 140 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261220T043726Z-fb36b13.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.81–9.29 | 38–53 |

