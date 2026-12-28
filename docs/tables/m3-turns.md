# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m3-turns/` by `python3 -m mysupbench report --runs runs/m3-turns --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 34.2 (35.8) | 32.4 (33.5) | 0.95× |
| SUM over a 100-row range | 62.0 (63.7) | 51.8 (52.3) | 0.83× |
| Return a 100-row range | 66.9 (69.8) | 54.6 (57.7) | 0.82× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 46.3 µs | 19.1 µs | 16.9 µs | 14.9 µs | 0.0 µs | 0.1 µs | 0.00 | 0.0 | 389 |
| Point select by primary key | MySup | 43.9 µs | 15.9 µs | 17.8 µs | 14.8 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 385 |
| SUM over a 100-row range | InnoDB | 74.4 µs | 49.5 µs | 14.5 µs | 15.0 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 390 |
| SUM over a 100-row range | MySup | 62.6 µs | 34.6 µs | 18.0 µs | 14.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 385 |
| Return a 100-row range | InnoDB | 85.5 µs | 49.9 µs | 19.9 µs | 20.3 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 390 |
| Return a 100-row range | MySup | 72.5 µs | 38.1 µs | 19.1 µs | 20.1 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 385 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 23.3 µs | 10.4 µs | 4.7 µs | 6.5 µs | 1.8 µs | 0.0 µs | 0.00 | 0.0 | 411 |
| oltp_point_select | MySup | 23.5 µs | 8.7 µs | 5.2 µs | 7.2 µs | 2.5 µs | 0.0 µs | 0.00 | 0.0 | 410 |
| sum100 | InnoDB | 40.7 µs | 33.0 µs | 2.7 µs | 4.8 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 411 |
| sum100 | MySup | 33.0 µs | 23.9 µs | 3.2 µs | 5.2 µs | 0.7 µs | 0.0 µs | 0.00 | 0.0 | 410 |
| range100 | InnoDB | 50.7 µs | 38.0 µs | 4.0 µs | 8.4 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 411 |
| range100 | MySup | 40.7 µs | 26.9 µs | 4.3 µs | 8.7 µs | 0.8 µs | 0.0 µs | 0.00 | 0.0 | 410 |
| oltp_read_only | InnoDB | 28.7 µs | 20.8 µs | 2.9 µs | 4.9 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 | 412 |
| oltp_read_only | MySup | 24.6 µs | 16.5 µs | 3.0 µs | 4.9 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 410 |
| select_random_points | InnoDB | 88.3 µs | 77.6 µs | 3.3 µs | 7.2 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 | 412 |
| select_random_points | MySup | 42.6 µs | 31.9 µs | 3.3 µs | 7.0 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 410 |
| select_random_ranges | InnoDB | 91.7 µs | 82.0 µs | 3.3 µs | 6.3 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 | 412 |
| select_random_ranges | MySup | 52.8 µs | 42.3 µs | 3.7 µs | 6.3 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 410 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_point_select | 1 | 22565 (21593) | 23581 (22874) | +4% |
| oltp_point_select | 4 | 232496 (159691) | 266724 (146517) | +15% |
| sum100 | 1 | 13869 (13518) | 16215 (16021) | +17% |
| sum100 | 4 | 103378 (98269) | 135336 (125245) | +31% |
| range100 | 1 | 12183 (11742) | 14448 (13724) | +19% |
| range100 | 4 | 84617 (81298) | 109226 (99772) | +29% |
| oltp_read_only | 1 | 1104 (1085) | 1187 (1168) | +8% |
| oltp_read_only | 4 | 8947 (8717) | 10634 (10266) | +19% |
| select_random_points | 1 | 8664 (8276) | 12641 (12322) | +46% |
| select_random_points | 4 | 46752 (45230) | 98449 (95587) | +111% |
| select_random_ranges | 1 | 8738 (8572) | 11427 (11171) | +31% |
| select_random_ranges | 4 | 45461 (43551) | 80356 (77989) | +77% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +4% | +6% | +4% |
| oltp_point_select | 4 | MySup | +15% | +13% | +16% |
| sum100 | 1 | MySup | +17% | +16% | +18% |
| sum100 | 4 | MySup | +31% | +30% | +30% |
| range100 | 1 | MySup | +19% | +18% | +18% |
| range100 | 4 | MySup | +29% | +29% | +30% |
| oltp_read_only | 1 | MySup | +8% | +8% | +8% |
| oltp_read_only | 4 | MySup | +19% | +17% | +20% |
| select_random_points | 1 | MySup | +46% | +50% | +46% |
| select_random_points | 4 | MySup | +111% | +111% | +115% |
| select_random_ranges | 1 | MySup | +31% | +31% | +31% |
| select_random_ranges | 4 | MySup | +77% | +78% | +81% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup against InnoDB |
|---|---|---|---|---|---|
| oltp_point_select | 4 | 48 | 169919 | 171359 | -3.1% [-13.1%, +8.0%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 4 | InnoDB | 23.3 µs | 10.4 µs | 4.7 µs | 6.5 µs | 1.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_point_select | 4 | MySup | 23.5 µs | 8.7 µs | 5.2 µs | 7.2 µs | 2.5 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Run | Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | oltp_point_select | 1 | 22627 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | sum100 | 1 | 15861 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | range100 | 1 | 13347 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | sum100 | 4 | 115241 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | range100 | 4 | 95878 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | oltp_point_select | 4 | 175183 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | oltp_read_only | 1 | 1157 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | oltp_read_only | 4 | 9975 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | select_random_points | 1 | 12195 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | select_random_points | 4 | 94966 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | select_random_ranges | 1 | 11216 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 1 | select_random_ranges | 4 | 76776 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | oltp_point_select | 1 | 22922 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | sum100 | 1 | 16067 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | range100 | 1 | 14224 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | sum100 | 4 | 127395 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | range100 | 4 | 100526 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | oltp_point_select | 4 | 185508 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | oltp_read_only | 1 | 1176 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | oltp_read_only | 4 | 10339 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | select_random_points | 1 | 12369 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | select_random_points | 4 | 92774 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | select_random_ranges | 1 | 11162 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T005045Z-8eb3f9d.json | MySup | 2 | select_random_ranges | 4 | 74617 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T020544Z-3b8b86c.json | MySup | 1 | oltp_point_select | 4 | 164188 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261228T020544Z-3b8b86c.json | MySup | 2 | oltp_point_select | 4 | 175650 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 22565 | 1 | 34.2 µs | 0.00 | 0.0 | 0.07 | 3.2% | 389 |
| oltp_point_select | 1 | MySup | 23581 | 1 | 32.4 µs | 0.00 | 0.0 | 0.07 | 1.6% | 385 |
| oltp_point_select | 4 | InnoDB | 232496 | 1 | 12.7 µs | 0.00 | 0.0 | 0.09 | 0.3% | 411 |
| oltp_point_select | 4 | MySup | 266724 | 1 | 10.5 µs | 0.00 | 0.0 | 0.09 | 2.7% | 410 |
| sum100 | 1 | InnoDB | 13869 | 1 | 62.0 µs | 0.00 | 0.0 | 0.11 | 1.3% | 390 |
| sum100 | 1 | MySup | 16215 | 1 | 51.8 µs | 0.00 | 0.0 | 0.09 | 0.8% | 385 |
| sum100 | 4 | InnoDB | 103378 | 1 | 34.1 µs | 0.00 | 0.0 | 0.08 | 6.5% | 411 |
| sum100 | 4 | MySup | 135336 | 1 | 25.0 µs | 0.00 | 0.0 | 0.10 | 6.7% | 410 |
| range100 | 1 | InnoDB | 12183 | 1 | 66.9 µs | 0.00 | 0.0 | 0.12 | 5.1% | 390 |
| range100 | 1 | MySup | 14448 | 1 | 54.6 µs | 0.00 | 0.0 | 0.10 | 5.8% | 385 |
| range100 | 4 | InnoDB | 84617 | 1 | 39.3 µs | 0.00 | 0.0 | 0.10 | 6.9% | 411 |
| range100 | 4 | MySup | 109226 | 1 | 28.9 µs | 0.00 | 0.0 | 0.10 | 7.7% | 410 |
| oltp_read_only | 1 | InnoDB | 1104 | 16 | 722.2 µs | 0.00 | 0.0 | 1.18 | 1.5% | 411 |
| oltp_read_only | 1 | MySup | 1187 | 16 | 659.1 µs | 0.00 | 0.0 | 1.12 | 1.4% | 410 |
| oltp_read_only | 4 | InnoDB | 8947 | 16 | 370.0 µs | 0.00 | 0.0 | 0.57 | 0.2% | 412 |
| oltp_read_only | 4 | MySup | 10634 | 16 | 302.4 µs | 0.00 | 0.0 | 0.59 | 2.2% | 410 |
| select_random_points | 1 | InnoDB | 8664 | 1 | 102.1 µs | 0.00 | 0.0 | 0.17 | 4.3% | 412 |
| select_random_points | 1 | MySup | 12641 | 1 | 66.3 µs | 0.00 | 0.0 | 0.11 | 0.9% | 410 |
| select_random_points | 4 | InnoDB | 46752 | 1 | 78.4 µs | 0.00 | 0.0 | 0.12 | 4.0% | 412 |
| select_random_points | 4 | MySup | 98449 | 1 | 33.9 µs | 0.00 | 0.0 | 0.09 | 2.1% | 410 |
| select_random_ranges | 1 | InnoDB | 8738 | 1 | 103.0 µs | 0.00 | 0.0 | 0.15 | 0.3% | 411 |
| select_random_ranges | 1 | MySup | 11427 | 1 | 76.6 µs | 0.00 | 0.0 | 0.12 | 0.1% | 410 |
| select_random_ranges | 4 | InnoDB | 45461 | 1 | 81.9 µs | 0.00 | 0.0 | 0.14 | 4.0% | 412 |
| select_random_ranges | 4 | MySup | 80356 | 1 | 43.9 µs | 0.00 | 0.0 | 0.10 | 2.0% | 410 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 9 | 0 | the C library's |
| MySup | 303 | 318 | 1.69 |  | 9 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261228T005045Z-8eb3f9d.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.46–10.16 | 29–47 |
| mem/20261228T020544Z-3b8b86c.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 10.01–10.42 | 35–39 |

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 50.6 (52.7) | 47.6 (49.3) | 0.94× |
| SUM over a 100-row range | 101.9 (109.2) | 81.2 (88.0) | 0.80× |
| Return a 100-row range | 103.4 (107.9) | 81.7 (85.9) | 0.79× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 92.2 µs | 23.5 µs | 29.6 µs | 15.5 µs | 23.6 µs | 36.8 µs | 0.85 | 13.5 | 753 |
| Point select by primary key | MySup | 81.8 µs | 19.7 µs | 29.9 µs | 15.1 µs | 17.2 µs | 29.6 µs | 0.74 | 2.9 | 1024 |
| SUM over a 100-row range | InnoDB | 194.2 µs | 65.2 µs | 45.9 µs | 18.3 µs | 64.8 µs | 86.3 µs | 1.98 | 31.6 | 754 |
| SUM over a 100-row range | MySup | 136.0 µs | 50.2 µs | 39.4 µs | 16.4 µs | 30.0 µs | 51.0 µs | 0.96 | 16.3 | 1024 |
| Return a 100-row range | InnoDB | 186.4 µs | 60.8 µs | 46.5 µs | 21.7 µs | 57.4 µs | 79.4 µs | 1.98 | 31.6 | 754 |
| Return a 100-row range | MySup | 131.8 µs | 45.4 µs | 40.1 µs | 20.5 µs | 25.8 µs | 47.0 µs | 0.98 | 16.2 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 112.1 µs | 23.4 µs | 22.8 µs | 14.7 µs | 51.3 µs | 47.9 µs | 0.84 | 13.4 | 776 |
| oltp_point_select | MySup | 100.8 µs | 19.1 µs | 26.0 µs | 15.1 µs | 40.6 µs | 35.2 µs | 0.75 | 3.0 | 1024 |
| sum100 | InnoDB | 243.5 µs | 65.2 µs | 43.3 µs | 20.6 µs | 114.5 µs | 106.8 µs | 1.97 | 31.5 | 776 |
| sum100 | MySup | 187.5 µs | 48.7 µs | 46.0 µs | 22.0 µs | 70.8 µs | 64.0 µs | 0.98 | 16.4 | 1024 |
| range100 | InnoDB | 247.2 µs | 66.6 µs | 43.0 µs | 24.5 µs | 113.1 µs | 106.2 µs | 1.97 | 31.5 | 776 |
| range100 | MySup | 196.0 µs | 48.1 µs | 47.6 µs | 26.0 µs | 74.3 µs | 64.6 µs | 0.98 | 16.4 | 1024 |
| oltp_read_only | InnoDB | 158.6 µs | 41.5 µs | 30.8 µs | 19.3 µs | 67.0 µs | 55.9 µs | 1.01 | 16.1 | 776 |
| oltp_read_only | MySup | 143.1 µs | 34.9 µs | 34.4 µs | 20.0 µs | 53.7 µs | 46.1 µs | 0.79 | 6.0 | 1024 |
| select_random_points | InnoDB | 941.7 µs | 198.0 µs | 134.6 µs | 30.2 µs | 578.8 µs | 597.7 µs | 10.45 | 167.2 | 776 |
| select_random_points | MySup | 731.3 µs | 147.9 µs | 171.8 µs | 30.0 µs | 381.5 µs | 399.6 µs | 8.57 | 34.3 | 1024 |
| select_random_ranges | InnoDB | 119.3 µs | 111.0 µs | 0.0 µs | 7.4 µs | 0.9 µs | 0.0 µs | 0.00 | 0.0 | 776 |
| select_random_ranges | MySup | 89.4 µs | 80.0 µs | 1.5 µs | 7.2 µs | 0.7 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_point_select | 1 | 12019 (10885) | 13332 (12195) | +11% |
| oltp_point_select | 4 | 39950 (35052) | 45665 (39398) | +14% |
| sum100 | 1 | 5988 (5212) | 8437 (7332) | +41% |
| sum100 | 4 | 17007 (16586) | 21961 (21362) | +29% |
| range100 | 1 | 5895 (5369) | 8154 (7560) | +38% |
| range100 | 4 | 16846 (16153) | 21352 (20345) | +27% |
| oltp_read_only | 1 | 581 (530) | 673 (640) | +16% |
| oltp_read_only | 4 | 1709 (1583) | 1897 (1738) | +11% |
| select_random_points | 1 | 1448 (1274) | 1829 (1646) | +26% |
| select_random_points | 4 | 4515 (4277) | 5802 (5543) | +28% |
| select_random_ranges | 1 | 7090 (6896) | 8152 (7912) | +15% |
| select_random_ranges | 4 | 38017 (33676) | 49238 (46341) | +30% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +11% | +10% | +14% |
| oltp_point_select | 4 | MySup | +14% | +14% | +15% |
| sum100 | 1 | MySup | +41% | +37% | +42% |
| sum100 | 4 | MySup | +29% | +29% | +29% |
| range100 | 1 | MySup | +38% | +41% | +40% |
| range100 | 4 | MySup | +27% | +28% | +28% |
| oltp_read_only | 1 | MySup | +16% | +15% | +23% |
| oltp_read_only | 4 | MySup | +11% | +14% | +14% |
| select_random_points | 1 | MySup | +26% | +23% | +38% |
| select_random_points | 4 | MySup | +28% | +28% | +31% |
| select_random_ranges | 1 | MySup | +15% | +14% | +15% |
| select_random_ranges | 4 | MySup | +30% | +42% | +30% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup against InnoDB |
|---|---|---|---|---|---|
| oltp_point_select | 1 | 12 | 12219 | 10847 | +12.6% [+9.2%, +16.1%] |
| sum100 | 1 | 12 | 7355 | 5150 | +43.0% [+37.7%, +48.5%] |
| range100 | 1 | 12 | 7585 | 5365 | +41.5% [+38.4%, +44.6%] |
| sum100 | 4 | 12 | 21328 | 16427 | +29.9% [+27.6%, +32.2%] |
| range100 | 4 | 12 | 20407 | 16182 | +26.1% [+23.2%, +28.9%] |
| oltp_point_select | 4 | 12 | 39689 | 35686 | +11.1% [+7.5%, +14.8%] |
| oltp_read_only | 1 | 12 | 626 | 529 | +18.4% [+13.8%, +23.1%] |
| oltp_read_only | 4 | 12 | 1747 | 1576 | +10.8% [+8.0%, +13.7%] |
| select_random_points | 1 | 12 | 1627 | 1303 | +24.7% [+21.3%, +28.1%] |
| select_random_points | 4 | 12 | 5470 | 4248 | +28.8% [+25.7%, +31.9%] |
| select_random_ranges | 1 | 12 | 7879 | 6841 | +15.2% [+12.9%, +17.5%] |
| select_random_ranges | 4 | 12 | 44741 | 33543 | +34.1% [+27.8%, +40.7%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 92.2 µs | 23.5 µs | 29.6 µs | 15.5 µs | 23.6 µs | 36.8 µs | 0.85 | 13.5 |
| oltp_point_select | 1 | MySup | 81.8 µs | 19.7 µs | 29.9 µs | 15.1 µs | 17.2 µs | 29.6 µs | 0.74 | 2.9 |
| sum100 | 1 | InnoDB | 194.2 µs | 65.2 µs | 45.9 µs | 18.3 µs | 64.8 µs | 86.3 µs | 1.98 | 31.6 |
| sum100 | 1 | MySup | 136.0 µs | 50.2 µs | 39.4 µs | 16.4 µs | 30.0 µs | 51.0 µs | 0.96 | 16.3 |
| range100 | 1 | InnoDB | 186.4 µs | 60.8 µs | 46.5 µs | 21.7 µs | 57.4 µs | 79.4 µs | 1.98 | 31.6 |
| range100 | 1 | MySup | 131.8 µs | 45.4 µs | 40.1 µs | 20.5 µs | 25.8 µs | 47.0 µs | 0.98 | 16.2 |
| sum100 | 4 | InnoDB | 243.5 µs | 65.2 µs | 43.3 µs | 20.6 µs | 114.5 µs | 106.8 µs | 1.97 | 31.5 |
| sum100 | 4 | MySup | 187.5 µs | 48.7 µs | 46.0 µs | 22.0 µs | 70.8 µs | 64.0 µs | 0.98 | 16.4 |
| range100 | 4 | InnoDB | 247.2 µs | 66.6 µs | 43.0 µs | 24.5 µs | 113.1 µs | 106.2 µs | 1.97 | 31.5 |
| range100 | 4 | MySup | 196.0 µs | 48.1 µs | 47.6 µs | 26.0 µs | 74.3 µs | 64.6 µs | 0.98 | 16.4 |
| oltp_point_select | 4 | InnoDB | 112.1 µs | 23.4 µs | 22.8 µs | 14.7 µs | 51.3 µs | 47.9 µs | 0.84 | 13.4 |
| oltp_point_select | 4 | MySup | 100.8 µs | 19.1 µs | 26.0 µs | 15.1 µs | 40.6 µs | 35.2 µs | 0.75 | 3.0 |
| oltp_read_only | 1 | InnoDB | 118.2 µs | 37.8 µs | 31.4 µs | 16.9 µs | 32.2 µs | 44.8 µs | 1.01 | 16.2 |
| oltp_read_only | 1 | MySup | 99.9 µs | 30.7 µs | 32.2 µs | 16.1 µs | 21.0 µs | 39.3 µs | 0.80 | 5.9 |
| oltp_read_only | 4 | InnoDB | 158.6 µs | 41.5 µs | 30.8 µs | 19.3 µs | 67.0 µs | 55.9 µs | 1.01 | 16.1 |
| oltp_read_only | 4 | MySup | 143.1 µs | 34.9 µs | 34.4 µs | 20.0 µs | 53.7 µs | 46.1 µs | 0.79 | 6.0 |
| select_random_points | 1 | InnoDB | 767.3 µs | 184.8 µs | 185.8 µs | 33.8 µs | 362.8 µs | 476.1 µs | 12.51 | 200.2 |
| select_random_points | 1 | MySup | 614.7 µs | 140.0 µs | 181.2 µs | 32.4 µs | 261.2 µs | 346.7 µs | 9.06 | 36.3 |
| select_random_points | 4 | InnoDB | 941.7 µs | 198.0 µs | 134.6 µs | 30.2 µs | 578.8 µs | 597.7 µs | 10.45 | 167.2 |
| select_random_points | 4 | MySup | 731.3 µs | 147.9 µs | 171.8 µs | 30.0 µs | 381.5 µs | 399.6 µs | 8.57 | 34.3 |
| select_random_ranges | 1 | InnoDB | 146.2 µs | 116.7 µs | 16.9 µs | 18.1 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | MySup | 126.9 µs | 96.9 µs | 19.5 µs | 17.5 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | InnoDB | 119.3 µs | 111.0 µs | 0.0 µs | 7.4 µs | 0.9 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | MySup | 89.4 µs | 80.0 µs | 1.5 µs | 7.2 µs | 0.7 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 12341 | 0.74 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 30.5 µs | none | 1.1 µs |
| MySup | 1 | sum100 | 1 | 6803 | 0.96 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.5 µs | none | 1.1 µs |
| MySup | 1 | range100 | 1 | 7596 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.5 µs | none | 1.1 µs |
| MySup | 1 | sum100 | 4 | 21272 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.6 µs | none | 1.1 µs |
| MySup | 1 | range100 | 4 | 20862 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.7 µs | none | 1.1 µs |
| MySup | 1 | oltp_point_select | 4 | 40640 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 40.0 µs | none | 1.1 µs |
| MySup | 1 | oltp_read_only | 1 | 652 | 0.81 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 39.2 µs | none | 1.1 µs |
| MySup | 1 | oltp_read_only | 4 | 1772 | 0.79 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 41.3 µs | none | 1.1 µs |
| MySup | 1 | select_random_points | 1 | 1663 | 9.03 | 20.01 | 10.00 | COMPACT: compact | 0, 0, 0 | 38.9 µs | none | 1.1 µs |
| MySup | 1 | select_random_points | 4 | 5451 | 8.61 | 20.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 40.8 µs | none | 1.1 µs |
| MySup | 1 | select_random_ranges | 1 | 7831 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 40.8 µs | none | 1.1 µs |
| MySup | 1 | select_random_ranges | 4 | 41742 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 40.6 µs | none | 1.1 µs |
| MySup | 2 | oltp_point_select | 1 | 12096 | 0.74 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 30.4 µs | none | 10.8 µs |
| MySup | 2 | sum100 | 1 | 7906 | 0.96 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.4 µs | none | 10.8 µs |
| MySup | 2 | range100 | 1 | 7574 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.4 µs | none | 10.8 µs |
| MySup | 2 | sum100 | 4 | 21384 | 0.99 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.5 µs | none | 10.8 µs |
| MySup | 2 | range100 | 4 | 19951 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 30.6 µs | none | 10.8 µs |
| MySup | 2 | oltp_point_select | 4 | 38738 | 0.75 | 1.00 | 0.00 | COMPACT: compact | 0, 0, 0 | 40.9 µs | none | 9.4 µs |
| MySup | 2 | oltp_read_only | 1 | 600 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 40.6 µs | none | 9.4 µs |
| MySup | 2 | oltp_read_only | 4 | 1723 | 0.79 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 42.9 µs | none | 9.4 µs |
| MySup | 2 | select_random_points | 1 | 1591 | 9.09 | 20.02 | 10.00 | COMPACT: compact | 0, 0, 0 | 40.2 µs | none | 2.1 µs |
| MySup | 2 | select_random_points | 4 | 5488 | 8.53 | 20.01 | 10.00 | COMPACT: compact | 0, 0, 0 | 41.9 µs | none | 2.1 µs |
| MySup | 2 | select_random_ranges | 1 | 7927 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 41.9 µs | none | 2.1 µs |
| MySup | 2 | select_random_ranges | 4 | 47739 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 41.7 µs | none | 2.1 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 12019 | 1 | 50.6 µs | 0.85 | 0.0 | 0.21 | 3.3% | 753 |
| oltp_point_select | 1 | MySup | 13332 | 1 | 47.6 µs | 0.74 | 0.0 | 0.20 | 0.1% | 1024 |
| oltp_point_select | 4 | InnoDB | 39950 | 1 | 41.9 µs | 0.84 | 0.0 | 0.27 | 7.2% | 776 |
| oltp_point_select | 4 | MySup | 45665 | 1 | 40.3 µs | 0.75 | 0.0 | 0.28 | 6.4% | 1024 |
| sum100 | 1 | InnoDB | 5988 | 1 | 101.9 µs | 1.98 | 0.0 | 0.47 | 9.9% | 754 |
| sum100 | 1 | MySup | 8437 | 1 | 81.2 µs | 0.96 | 0.0 | 0.35 | 13.2% | 1024 |
| sum100 | 4 | InnoDB | 17007 | 1 | 105.4 µs | 1.97 | 0.0 | 0.55 | 0.1% | 776 |
| sum100 | 4 | MySup | 21961 | 1 | 92.2 µs | 0.98 | 0.0 | 0.41 | 0.1% | 1024 |
| range100 | 1 | InnoDB | 5895 | 1 | 103.4 µs | 1.98 | 0.0 | 0.40 | 1.7% | 754 |
| range100 | 1 | MySup | 8154 | 1 | 81.7 µs | 0.98 | 0.0 | 0.28 | 2.5% | 1024 |
| range100 | 4 | InnoDB | 16846 | 1 | 105.8 µs | 1.97 | 0.0 | 0.55 | 1.2% | 776 |
| range100 | 4 | MySup | 21352 | 1 | 92.2 µs | 0.98 | 0.0 | 0.42 | 1.2% | 1024 |
| oltp_read_only | 1 | InnoDB | 581 | 16 | 1.04 ms | 16.15 | 0.0 | 3.10 | 9.4% | 776 |
| oltp_read_only | 1 | MySup | 673 | 16 | 955.4 µs | 12.86 | 0.0 | 2.39 | 2.4% | 1024 |
| oltp_read_only | 4 | InnoDB | 1709 | 16 | 1.08 ms | 16.12 | 0.0 | 4.33 | 5.5% | 776 |
| oltp_read_only | 4 | MySup | 1897 | 16 | 1.04 ms | 12.57 | 0.0 | 4.00 | 4.9% | 1024 |
| select_random_points | 1 | InnoDB | 1448 | 1 | 344.7 µs | 12.51 | 0.0 | 1.42 | 8.9% | 776 |
| select_random_points | 1 | MySup | 1829 | 1 | 289.8 µs | 9.06 | 0.0 | 1.25 | 2.7% | 1024 |
| select_random_points | 4 | InnoDB | 4515 | 1 | 318.2 µs | 10.45 | 0.0 | 1.76 | 1.9% | 776 |
| select_random_points | 4 | MySup | 5802 | 1 | 302.1 µs | 8.57 | 0.0 | 1.47 | 1.1% | 1024 |
| select_random_ranges | 1 | InnoDB | 7090 | 1 | 129.4 µs | 0.00 | 0.0 | 0.21 | 2.5% | 776 |
| select_random_ranges | 1 | MySup | 8152 | 1 | 112.6 µs | 0.00 | 0.0 | 0.18 | 2.6% | 1024 |
| select_random_ranges | 4 | InnoDB | 38017 | 1 | 98.4 µs | 0.00 | 0.0 | 0.20 | 14.3% | 776 |
| select_random_ranges | 4 | MySup | 49238 | 1 | 75.1 µs | 0.00 | 0.0 | 0.17 | 5.7% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| MySup | 7317 | 480 | 2.55 |  | 169 | 29 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261228T001502Z-8eb3f9d.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.44–10.34 | 40–52 |

