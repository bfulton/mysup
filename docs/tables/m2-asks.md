# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-asks/` by `python3 -m mysupbench report --runs runs/m2-asks --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 95.1 (101.9) | 85.2 (88.4) | 0.90× |
| SUM over a 100-row range | 179.1 (198.8) | 136.3 (146.1) | 0.76× |
| Return a 100-row range | 184.1 (192.4) | 140.5 (148.6) | 0.76× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 155.5 µs | 44.3 µs | 57.8 µs | 22.7 µs | 30.7 µs | 56.8 µs | 0.85 | 13.6 | 764 |
| Point select by primary key | MySup | 130.6 µs | 35.2 µs | 54.9 µs | 22.5 µs | 18.0 µs | 41.7 µs | 0.75 | 3.0 | 1024 |
| SUM over a 100-row range | InnoDB | 314.9 µs | 106.6 µs | 94.3 µs | 30.2 µs | 83.8 µs | 123.4 µs | 1.97 | 31.5 | 764 |
| SUM over a 100-row range | MySup | 210.3 µs | 77.9 µs | 73.1 µs | 24.2 µs | 35.2 µs | 72.9 µs | 0.98 | 16.0 | 1024 |
| Return a 100-row range | InnoDB | 311.0 µs | 107.0 µs | 93.1 µs | 36.6 µs | 74.4 µs | 116.1 µs | 1.97 | 31.5 | 764 |
| Return a 100-row range | MySup | 218.8 µs | 79.7 µs | 73.3 µs | 32.4 µs | 33.3 µs | 71.5 µs | 0.99 | 16.0 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 185.0 µs | 40.0 µs | 45.7 µs | 26.3 µs | 73.1 µs | 63.1 µs | 0.83 | 13.4 | 787 |
| oltp_point_select | MySup | 165.0 µs | 31.6 µs | 47.2 µs | 24.7 µs | 61.4 µs | 51.2 µs | 0.78 | 3.1 | 1024 |
| sum100 | InnoDB | 356.4 µs | 96.8 µs | 78.4 µs | 31.9 µs | 149.3 µs | 139.2 µs | 1.96 | 31.4 | 786 |
| sum100 | MySup | 288.1 µs | 74.9 µs | 79.2 µs | 35.3 µs | 98.8 µs | 85.0 µs | 1.00 | 16.7 | 1024 |
| range100 | InnoDB | 373.0 µs | 103.2 µs | 79.7 µs | 38.5 µs | 151.5 µs | 138.4 µs | 1.95 | 31.3 | 786 |
| range100 | MySup | 296.5 µs | 75.8 µs | 78.3 µs | 40.2 µs | 102.2 µs | 84.1 µs | 1.00 | 16.7 | 1024 |
| oltp_read_only | InnoDB | 231.6 µs | 60.1 µs | 52.5 µs | 30.2 µs | 88.8 µs | 71.6 µs | 1.00 | 16.0 | 787 |
| oltp_read_only | MySup | 190.3 µs | 46.1 µs | 51.5 µs | 28.0 µs | 64.7 µs | 53.8 µs | 0.80 | 6.2 | 1024 |
| select_random_points | InnoDB | 1.42 ms | 258.8 µs | 279.0 µs | 47.0 µs | 835.6 µs | 886.0 µs | 11.55 | 184.8 | 787 |
| select_random_points | MySup | 1.02 ms | 175.4 µs | 289.0 µs | 43.9 µs | 511.4 µs | 557.2 µs | 8.92 | 35.7 | 1024 |
| select_random_ranges | InnoDB | 143.2 µs | 131.8 µs | 0.8 µs | 10.2 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 787 |
| select_random_ranges | MySup | 123.1 µs | 108.5 µs | 3.5 µs | 10.6 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_point_select | 1 | 7119 (6456) | 8460 (7847) | +19% |
| oltp_point_select | 4 | 23561 (21672) | 26602 (24117) | +13% |
| sum100 | 1 | 3745 (3212) | 5734 (4945) | +53% |
| sum100 | 4 | 11883 (11455) | 15221 (14038) | +28% |
| range100 | 1 | 3684 (3315) | 5193 (4826) | +41% |
| range100 | 4 | 11476 (10733) | 15035 (13163) | +31% |
| oltp_read_only | 1 | 366 (331) | 427 (391) | +17% |
| oltp_read_only | 4 | 1138 (1082) | 1380 (1312) | +21% |
| select_random_points | 1 | 1022 (922) | 1480 (1340) | +45% |
| select_random_points | 4 | 3004 (2867) | 4139 (3978) | +38% |
| select_random_ranges | 1 | 5567 (5445) | 5964 (5702) | +7% |
| select_random_ranges | 4 | 30544 (28936) | 35698 (34284) | +17% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +19% | +15% | +19% | +18% |
| oltp_point_select | 4 | MySup | +13% | +10% | +3% | +19% |
| sum100 | 1 | MySup | +53% | +54% | +52% | +49% |
| sum100 | 4 | MySup | +28% | +21% | +22% | +30% |
| range100 | 1 | MySup | +41% | +46% | +38% | +41% |
| range100 | 4 | MySup | +31% | +24% | +22% | +40% |
| oltp_read_only | 1 | MySup | +17% | +30% | +18% | +12% |
| oltp_read_only | 4 | MySup | +21% | +25% | +26% | +18% |
| select_random_points | 1 | MySup | +45% | +30% | +41% | +57% |
| select_random_points | 4 | MySup | +38% | +34% | +29% | +50% |
| select_random_ranges | 1 | MySup | +7% | +6% | +4% | +8% |
| select_random_ranges | 4 | MySup | +17% | +20% | +6% | +23% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 6963 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 40.3 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | sum100 | 1 | 4009 | 0.97 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.3 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | range100 | 1 | 3916 | 0.99 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.3 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | sum100 | 4 | 12638 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.5 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | range100 | 4 | 12600 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.6 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | oltp_point_select | 4 | 23383 | 0.78 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 56.9 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | oltp_read_only | 1 | 391 | 0.81 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 55.3 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | oltp_read_only | 4 | 1314 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 56.2 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | select_random_points | 1 | 1275 | 8.71 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 50.2 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | select_random_points | 4 | 3992 | 8.90 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 52.7 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | select_random_ranges | 1 | 5577 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 52.6 µs | 1.7 µs | 1.7 µs |
| MySup | 1 | select_random_ranges | 4 | 34521 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 52.1 µs | 1.7 µs | 1.7 µs |
| MySup | 2 | oltp_point_select | 1 | 8011 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 33.4 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | sum100 | 1 | 5039 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.4 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | range100 | 1 | 4702 | 0.99 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.4 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | sum100 | 4 | 13894 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.6 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | range100 | 4 | 13040 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.7 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | oltp_point_select | 4 | 23295 | 0.78 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 56.6 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | oltp_read_only | 1 | 372 | 0.82 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 55.5 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | oltp_read_only | 4 | 1317 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 55.7 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | select_random_points | 1 | 1312 | 8.72 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 49.1 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | select_random_points | 4 | 3677 | 8.92 | 30.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 53.7 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | select_random_ranges | 1 | 5433 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 53.6 µs | 27.6 µs | 1.3 µs |
| MySup | 2 | select_random_ranges | 4 | 28023 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 53.2 µs | 27.6 µs | 1.3 µs |
| MySup | 3 | oltp_point_select | 1 | 7992 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | sum100 | 1 | 5217 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | range100 | 1 | 5096 | 0.99 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.7 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | sum100 | 4 | 15115 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 36.8 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | range100 | 4 | 14835 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 37.0 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | oltp_point_select | 4 | 26053 | 0.78 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 52.7 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | oltp_read_only | 1 | 357 | 0.82 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 52.4 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | oltp_read_only | 4 | 1310 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 53.9 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | select_random_points | 1 | 1445 | 8.75 | 29.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 47.3 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | select_random_points | 4 | 4101 | 8.92 | 30.01 | 0.00 | COMPACT: compact | 0, 0, 0 | 50.1 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | select_random_ranges | 1 | 5925 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.9 µs | 1.6 µs | 1.7 µs |
| MySup | 3 | select_random_ranges | 4 | 34941 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.5 µs | 1.6 µs | 1.7 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 7119 | 1 | 95.1 µs | 0.85 | 0.0 | 0.38 | 10.7% | 764 |
| oltp_point_select | 1 | MySup | 8460 | 1 | 85.2 µs | 0.75 | 0.0 | 0.28 | 12.9% | 1024 |
| oltp_point_select | 4 | InnoDB | 23561 | 1 | 81.6 µs | 0.83 | 0.0 | 0.46 | 6.1% | 787 |
| oltp_point_select | 4 | MySup | 26602 | 1 | 73.2 µs | 0.78 | 0.0 | 0.46 | 10.9% | 1024 |
| sum100 | 1 | InnoDB | 3745 | 1 | 179.1 µs | 1.97 | 0.0 | 0.57 | 18.1% | 764 |
| sum100 | 1 | MySup | 5734 | 1 | 136.3 µs | 0.98 | 0.0 | 0.39 | 14.9% | 1024 |
| sum100 | 4 | InnoDB | 11883 | 1 | 168.6 µs | 1.96 | 0.0 | 0.72 | 8.3% | 786 |
| sum100 | 4 | MySup | 15221 | 1 | 143.3 µs | 1.00 | 0.0 | 0.67 | 14.9% | 1024 |
| range100 | 1 | InnoDB | 3684 | 1 | 184.1 µs | 1.97 | 0.0 | 0.54 | 11.1% | 764 |
| range100 | 1 | MySup | 5193 | 1 | 140.5 µs | 0.99 | 0.0 | 0.39 | 8.1% | 1024 |
| range100 | 4 | InnoDB | 11476 | 1 | 175.5 µs | 1.95 | 0.0 | 0.84 | 7.8% | 786 |
| range100 | 4 | MySup | 15035 | 1 | 142.0 µs | 1.00 | 0.0 | 0.71 | 13.2% | 1024 |
| oltp_read_only | 1 | InnoDB | 366 | 16 | 1.86 ms | 16.13 | 0.0 | 4.53 | 14.7% | 787 |
| oltp_read_only | 1 | MySup | 427 | 16 | 1.65 ms | 13.11 | 0.0 | 4.22 | 0.7% | 1024 |
| oltp_read_only | 4 | InnoDB | 1138 | 16 | 1.72 ms | 15.97 | 0.0 | 5.38 | 6.7% | 787 |
| oltp_read_only | 4 | MySup | 1380 | 16 | 1.52 ms | 12.82 | 0.0 | 4.65 | 1.2% | 1024 |
| select_random_points | 1 | InnoDB | 1022 | 1 | 577.0 µs | 12.27 | 0.0 | 2.04 | 10.2% | 787 |
| select_random_points | 1 | MySup | 1480 | 1 | 427.1 µs | 8.73 | 0.4 | 1.39 | 10.7% | 1024 |
| select_random_points | 4 | InnoDB | 3004 | 1 | 518.7 µs | 11.55 | 0.0 | 2.71 | 8.1% | 787 |
| select_random_points | 4 | MySup | 4139 | 1 | 438.1 µs | 8.92 | 0.0 | 1.98 | 7.2% | 1024 |
| select_random_ranges | 1 | InnoDB | 5567 | 1 | 163.9 µs | 0.00 | 0.0 | 0.28 | 3.5% | 786 |
| select_random_ranges | 1 | MySup | 5964 | 1 | 150.6 µs | 0.00 | 0.0 | 0.26 | 5.5% | 1024 |
| select_random_ranges | 4 | InnoDB | 30544 | 1 | 121.7 µs | 0.00 | 0.0 | 0.21 | 5.4% | 787 |
| select_random_ranges | 4 | MySup | 35698 | 1 | 102.5 µs | 0.00 | 0.0 | 0.21 | 9.4% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261225T105236Z-20bb162.json | Intel(R) Xeon(R) Processor @ 2.60GHz | 7.95–8.67 | 71–922 |

