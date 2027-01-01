# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m5-read-committed/` by `python3 -m mysupbench report --runs runs/m5-read-committed --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit 3 GiB, READ-COMMITTED.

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
| oltp_write_only | 4 | 5026 (5015) | 5311 (5321) | +6% |
| oltp_read_write | 4 | 1803 (1705) | 1731 (1658) | -4% |
| oltp_update_index | 4 | 13184 (13337) | 13466 (13742) | +2% |
| oltp_update_non_index | 4 | 14769 (14806) | 13750 (13732) | -7% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_write_only | 4 | MySup | +6% | +6% | +5% | +6% |
| oltp_read_write | 4 | MySup | -4% | -5% | -8% | +1% |
| oltp_update_index | 4 | MySup | +2% | +5% | +3% | -2% |
| oltp_update_non_index | 4 | MySup | -7% | -6% | -10% | -5% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup against InnoDB |
|---|---|---|---|---|---|
| oltp_write_only | 4 | 60 | 5311 | 5026 | +5.6% [+4.0%, +7.2%] |
| oltp_read_write | 4 | 60 | 1731 | 1803 | -3.7% [-7.4%, +0.2%] |
| oltp_update_index | 4 | 60 | 13466 | 13184 | +2.0% [-0.9%, +5.0%] |
| oltp_update_non_index | 4 | 60 | 13750 | 14769 | -7.0% [-9.2%, -4.8%] |

The 99th percentile of a transaction's time in each of those runs, in the same way; lower is better:

| Test | Threads | Rounds | MySup p99 ms | InnoDB p99 ms | MySup against InnoDB |
|---|---|---|---|---|---|
| oltp_write_only | 4 | 60 | 1.97 | 1.87 | +4.1% [-1.3%, +9.8%] |
| oltp_read_write | 4 | 60 | 4.57 | 4.70 | -2.7% [-7.0%, +1.9%] |
| oltp_update_index | 4 | 60 | 1.02 | 0.97 | +3.7% [-2.1%, +9.9%] |
| oltp_update_non_index | 4 | 60 | 0.93 | 0.83 | +12.0% [+7.2%, +17.0%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 132.6 µs | 31.7 µs | 29.3 µs | 25.5 µs | 46.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | MySup | 125.5 µs | 23.2 µs | 28.9 µs | 24.7 µs | 48.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | InnoDB | 110.9 µs | 36.9 µs | 22.5 µs | 22.7 µs | 28.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | MySup | 115.6 µs | 35.2 µs | 24.0 µs | 24.3 µs | 32.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | InnoDB | 303.4 µs | 81.8 µs | 56.3 µs | 28.9 µs | 136.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | MySup | 297.0 µs | 52.6 µs | 57.7 µs | 28.1 µs | 158.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | InnoDB | 270.8 µs | 54.5 µs | 54.2 µs | 29.0 µs | 133.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | MySup | 290.9 µs | 50.2 µs | 57.4 µs | 29.2 µs | 154.1 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_write_only | 4 | 5458 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_read_write | 4 | 1731 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_update_index | 4 | 13910 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_update_non_index | 4 | 14280 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_write_only | 4 | 5241 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_read_write | 4 | 1722 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_update_index | 4 | 13360 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_update_non_index | 4 | 12397 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 3 | oltp_write_only | 4 | 5234 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 3 | oltp_read_write | 4 | 1738 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 3 | oltp_update_index | 4 | 13129 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 3 | oltp_update_non_index | 4 | 14574 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 5026 | 795.9 µs | 365.9 µs | 152.7 µs | 277.2 µs | 0.00 | 6.0 | 0.92 | 0.09, 0.09, 0.10 | 150, 153, 156 | 0 |
| oltp_write_only | 4 | MySup | 5311 | 753.2 µs | 312.8 µs | 148.3 µs | 292.1 µs | 0.00 | 7.9 | 0.91 | 0.11, 0.12, 0.10 | 144, 150, 151 | 0 |
| oltp_read_write | 4 | InnoDB | 1803 | 2.22 ms | 1.19 ms | 454.9 µs | 575.1 µs | 0.00 | 6.9 | 1.09 | 0.11, 0.11, 0.11 | 455, 433, 479 | 0 |
| oltp_read_write | 4 | MySup | 1731 | 2.31 ms | 1.18 ms | 486.8 µs | 640.1 µs | 0.00 | 6.8 | 1.10 | 0.11, 0.11, 0.11 | 488, 487, 485 | 0 |
| oltp_update_index | 4 | InnoDB | 13184 | 303.4 µs | 138.1 µs | 28.9 µs | 136.4 µs | 0.00 | 4.6 | 0.68 | 0.08, 0.08, 0.08 | 29.2, 28.5, 29 | 0 |
| oltp_update_index | 4 | MySup | 13466 | 297.0 µs | 110.3 µs | 28.1 µs | 158.6 µs | 0.00 | 4.2 | 0.63 | 0.09, 0.09, 0.09 | 27.9, 27.8, 28.8 | 0 |
| oltp_update_non_index | 4 | InnoDB | 14769 | 270.8 µs | 108.7 µs | 29.0 µs | 133.1 µs | 0.00 | 3.0 | 0.65 | 0.06, 0.07, 0.06 | 28.6, 30, 28.5 | 0 |
| oltp_update_non_index | 4 | MySup | 13750 | 290.9 µs | 107.6 µs | 29.2 µs | 154.1 µs | 0.00 | 3.3 | 0.62 | 0.07, 0.08, 0.07 | 28.6, 30.9, 28.4 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 5026 | 6 | 365.9 µs | 0.00 | 6.0 | 1.82 | 3.5% | 450 |
| oltp_write_only | 4 | MySup | 5311 | 6 | 312.8 µs | 0.00 | 7.9 | 1.86 | 4.3% | 711 |
| oltp_read_write | 4 | InnoDB | 1803 | 20 | 1.19 ms | 0.00 | 6.9 | 4.49 | 8.6% | 444 |
| oltp_read_write | 4 | MySup | 1731 | 20 | 1.18 ms | 0.00 | 6.8 | 4.41 | 0.9% | 605 |
| oltp_update_index | 4 | InnoDB | 13184 | 1 | 138.1 µs | 0.00 | 4.6 | 0.95 | 2.8% | 454 |
| oltp_update_index | 4 | MySup | 13466 | 1 | 110.3 µs | 0.00 | 4.2 | 0.98 | 5.9% | 721 |
| oltp_update_non_index | 4 | InnoDB | 14769 | 1 | 108.7 µs | 0.00 | 3.0 | 0.79 | 10.0% | 426 |
| oltp_update_non_index | 4 | MySup | 13750 | 1 | 107.6 µs | 0.00 | 3.3 | 0.93 | 15.2% | 615 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| MySup | 301 | 315 | 1.68 |  | 8 | 0 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20270101T203438Z-0d36f00.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.22–12.17 | 57–97 |

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB, READ-COMMITTED.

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
| oltp_write_only | 4 | 3095 (3351) | 4273 (4298) | +38% |
| oltp_read_write | 4 | 836 (860) | 1057 (1072) | +26% |
| oltp_update_index | 4 | 6544 (6247) | 10796 (11161) | +65% |
| oltp_update_non_index | 4 | 7876 (7901) | 11249 (11415) | +43% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_write_only | 4 | MySup | +38% | +95% | +14% | +20% |
| oltp_read_write | 4 | MySup | +26% | +20% | +22% | +40% |
| oltp_update_index | 4 | MySup | +65% | +51% | +88% | +59% |
| oltp_update_non_index | 4 | MySup | +43% | +50% | +39% | +39% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_write_only | 4 | 4872 | 0.50 | 0.60 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 30.4 µs | 15.8 µs |
| MySup | 1 | oltp_read_write | 4 | 1110 | 0.84 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 29.6 µs | 15.1 µs |
| MySup | 1 | oltp_update_index | 4 | 11676 | 1.07 | 1.38 | 0.01 | COMPACT: compact | 0, 0, 0 | none | 29.6 µs | 14.9 µs |
| MySup | 1 | oltp_update_non_index | 4 | 11899 | 0.83 | 0.88 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 38.0 µs | 17.3 µs |
| MySup | 2 | oltp_write_only | 4 | 3881 | 0.50 | 0.60 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 33.3 µs | 16.1 µs |
| MySup | 2 | oltp_read_write | 4 | 1057 | 0.84 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 32.0 µs | 15.2 µs |
| MySup | 2 | oltp_update_index | 4 | 11324 | 1.02 | 1.38 | 0.01 | COMPACT: compact | 0, 0, 0 | none | 30.8 µs | 14.6 µs |
| MySup | 2 | oltp_update_non_index | 4 | 10841 | 0.83 | 0.89 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 44.9 µs | 18.3 µs |
| MySup | 3 | oltp_write_only | 4 | 4064 | 0.50 | 0.61 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 35.7 µs | 17.1 µs |
| MySup | 3 | oltp_read_write | 4 | 1003 | 0.83 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 33.3 µs | 15.3 µs |
| MySup | 3 | oltp_update_index | 4 | 9389 | 1.01 | 1.40 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 34.3 µs | 17.4 µs |
| MySup | 3 | oltp_update_non_index | 4 | 11008 | 0.83 | 0.90 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 50.7 µs | 18.3 µs |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 3095 | 1.29 ms | 507.4 µs | 131.4 µs | 653.5 µs | 0.00 | 96.1 | 3.66 | 2.18, 0.91, 0.86 | 137, 131, 128 | 0 |
| oltp_write_only | 4 | MySup | 4273 | 936.2 µs | 412.7 µs | 130.6 µs | 392.9 µs | 0.00 | 9.2 | 0.99 | 0.07, 0.08, 0.08 | 112, 149, 136 | 0 |
| oltp_read_write | 4 | InnoDB | 836 | 4.79 ms | 2.19 ms | 464.7 µs | 2.14 ms | 0.00 | 145.8 | 5.45 | 0.81, 0.87, 0.88 | 422, 430, 562 | 0 |
| oltp_read_write | 4 | MySup | 1057 | 3.79 ms | 1.87 ms | 480.1 µs | 1.43 ms | 0.00 | 7.5 | 1.23 | 0.08, 0.08, 0.09 | 454, 488, 501 | 0 |
| oltp_update_index | 4 | InnoDB | 6544 | 611.2 µs | 313.3 µs | 31.5 µs | 266.5 µs | 0.00 | 42.5 | 1.76 | 0.65, 0.66, 0.67 | 26.2, 34.4, 35.3 | 0 |
| oltp_update_index | 4 | MySup | 10796 | 370.5 µs | 151.6 µs | 27.7 µs | 191.2 µs | 0.00 | 4.8 | 0.74 | 0.07, 0.07, 0.07 | 25.8, 26.7, 31.2 | 0 |
| oltp_update_non_index | 4 | InnoDB | 7876 | 507.9 µs | 169.2 µs | 30.8 µs | 307.8 µs | 0.00 | 31.3 | 1.57 | 1.52, 0.84, 0.85 | 26.8, 33, 32.7 | 0 |
| oltp_update_non_index | 4 | MySup | 11249 | 355.6 µs | 139.1 µs | 29.1 µs | 187.4 µs | 0.00 | 3.9 | 0.71 | 0.06, 0.07, 0.07 | 28.1, 30, 29.3 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 4 | InnoDB | 3095 | 6 | 507.4 µs | 2.61 | 96.1 | 4.82 | 26.7% | 1008 |
| oltp_write_only | 4 | MySup | 4273 | 6 | 412.7 µs | 3.00 | 9.2 | 2.81 | 24.4% | 1024 |
| oltp_read_write | 4 | InnoDB | 836 | 20 | 2.19 ms | 19.82 | 145.8 | 11.04 | 24.0% | 998 |
| oltp_read_write | 4 | MySup | 1057 | 20 | 1.87 ms | 16.80 | 7.5 | 6.79 | 10.1% | 1024 |
| oltp_update_index | 4 | InnoDB | 6544 | 1 | 313.3 µs | 0.86 | 42.5 | 3.13 | 30.3% | 1000 |
| oltp_update_index | 4 | MySup | 10796 | 1 | 151.6 µs | 1.04 | 4.8 | 1.12 | 20.2% | 1024 |
| oltp_update_non_index | 4 | InnoDB | 7876 | 1 | 169.2 µs | 0.77 | 31.3 | 2.76 | 1.9% | 994 |
| oltp_update_non_index | 4 | MySup | 11249 | 1 | 139.1 µs | 0.83 | 3.9 | 1.18 | 9.6% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| MySup | 7307 | 479 | 2.55 |  | 121 | 1 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20270101T125141Z-34c2c3b.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 7.95–10.91 | 51–71 |

