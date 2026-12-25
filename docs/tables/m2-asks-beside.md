# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m2-asks-beside/` by `python3 -m mysupbench report --runs runs/m2-asks-beside --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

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
| SUM over a 100-row range | InnoDB | 276.3 µs | 96.6 µs | 84.7 µs | 24.2 µs | 70.9 µs | 112.2 µs | 2.00 | 32.2 | 764 |
| SUM over a 100-row range | MySup | 205.8 µs | 80.1 µs | 67.1 µs | 21.3 µs | 37.3 µs | 69.8 µs | 0.94 | 16.1 | 1024 |
| Return a 100-row range | InnoDB | 321.1 µs | 106.3 µs | 94.9 µs | 36.0 µs | 84.0 µs | 122.4 µs | 1.98 | 31.7 | 764 |
| Return a 100-row range | MySup | 237.1 µs | 85.1 µs | 73.9 µs | 33.1 µs | 45.0 µs | 79.3 µs | 0.97 | 16.0 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| sum100 | InnoDB | 356.8 µs | 93.2 µs | 80.7 µs | 30.8 µs | 152.1 µs | 145.3 µs | 2.11 | 33.8 | 772 |
| sum100 | MySup | 280.1 µs | 72.4 µs | 77.3 µs | 33.9 µs | 96.6 µs | 84.2 µs | 1.00 | 16.7 | 1024 |
| range100 | InnoDB | 364.7 µs | 96.6 µs | 81.5 µs | 35.8 µs | 150.8 µs | 143.9 µs | 2.11 | 33.7 | 779 |
| range100 | MySup | 276.3 µs | 69.6 µs | 75.6 µs | 37.5 µs | 93.7 µs | 86.4 µs | 1.00 | 17.8 | 1024 |
| oltp_read_only | InnoDB | 230.6 µs | 59.1 µs | 52.8 µs | 28.7 µs | 90.0 µs | 75.9 µs | 1.08 | 17.3 | 786 |
| oltp_read_only | MySup | 197.8 µs | 46.9 µs | 53.2 µs | 28.5 µs | 69.3 µs | 58.2 µs | 0.80 | 6.1 | 1024 |
| select_random_ranges | InnoDB | 147.0 µs | 135.9 µs | 0.5 µs | 10.2 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 786 |
| select_random_ranges | MySup | 115.1 µs | 101.7 µs | 3.3 µs | 9.8 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup on supdb's main tps | against InnoDB | MySup on supdb's review commit tps | against InnoDB |
|---|---|---|---|---|---|---|---|---|
| sum100 | 1 | 3957 (3684) | 5661 (5009) | +43% | 5543 (5274) | +40% | 5787 (5486) | +46% |
| sum100 | 4 | 11626 (11373) | 15160 (14516) | +30% | 15314 (14939) | +32% | 15348 (14900) | +32% |
| range100 | 1 | 3685 (3165) | 5047 (4271) | +37% | 5069 (4446) | +38% | 5216 (4923) | +42% |
| range100 | 4 | 11349 (11029) | 15272 (14520) | +35% | 15285 (14587) | +35% | 15339 (14792) | +35% |
| oltp_read_only | 1 | 362 (328) | 425 (377) | +17% | 448 (416) | +24% | 457 (425) | +26% |
| oltp_read_only | 4 | 1124 (1093) | 1374 (1267) | +22% | 1412 (1329) | +26% | 1369 (1302) | +22% |
| select_random_ranges | 1 | 5649 (5568) | 5971 (5824) | +6% | 6066 (5939) | +7% | 5976 (5897) | +6% |
| select_random_ranges | 4 | 29893 (26521) | 35707 (35103) | +19% | 36531 (35710) | +22% | 35602 (35045) | +19% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| sum100 | 1 | MySup | +43% | +43% | +32% | +35% |
| sum100 | 1 | MySup on supdb's main | +40% | +35% | +39% | +42% |
| sum100 | 1 | MySup on supdb's review commit | +46% | +43% | +49% | +39% |
| sum100 | 4 | MySup | +30% | +31% | +27% | +32% |
| sum100 | 4 | MySup on supdb's main | +32% | +30% | +30% | +36% |
| sum100 | 4 | MySup on supdb's review commit | +32% | +32% | +35% | +32% |
| range100 | 1 | MySup | +37% | +39% | +46% | +41% |
| range100 | 1 | MySup on supdb's main | +38% | +28% | +22% | +46% |
| range100 | 1 | MySup on supdb's review commit | +42% | +33% | +45% | +44% |
| range100 | 4 | MySup | +35% | +28% | +43% | +31% |
| range100 | 4 | MySup on supdb's main | +35% | +30% | +38% | +35% |
| range100 | 4 | MySup on supdb's review commit | +35% | +32% | +39% | +32% |
| oltp_read_only | 1 | MySup | +17% | +10% | +20% | +20% |
| oltp_read_only | 1 | MySup on supdb's main | +24% | +22% | +21% | +30% |
| oltp_read_only | 1 | MySup on supdb's review commit | +26% | -2% | +38% | +23% |
| oltp_read_only | 4 | MySup | +22% | +25% | +17% | +17% |
| oltp_read_only | 4 | MySup on supdb's main | +26% | +26% | +29% | +16% |
| oltp_read_only | 4 | MySup on supdb's review commit | +22% | +19% | +24% | +18% |
| select_random_ranges | 1 | MySup | +6% | +6% | +3% | +5% |
| select_random_ranges | 1 | MySup on supdb's main | +7% | +6% | +7% | +7% |
| select_random_ranges | 1 | MySup on supdb's review commit | +6% | +6% | +7% | +3% |
| select_random_ranges | 4 | MySup | +19% | +22% | +19% | +20% |
| select_random_ranges | 4 | MySup on supdb's main | +22% | +23% | +23% | +20% |
| select_random_ranges | 4 | MySup on supdb's review commit | +19% | +23% | +19% | +18% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | sum100 | 1 | 5583 | 0.94 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 31.8 µs | none | 1.7 µs |
| MySup | 1 | range100 | 1 | 4579 | 0.98 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 33.5 µs | none | 1.7 µs |
| MySup | 1 | oltp_read_only | 1 | 381 | 0.74 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 46.4 µs | none | 1.7 µs |
| MySup | 1 | select_random_ranges | 1 | 5923 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 40.6 µs | none | 1.7 µs |
| MySup | 1 | sum100 | 4 | 14964 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.8 µs | none | 1.7 µs |
| MySup | 1 | range100 | 4 | 14416 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 41.0 µs | none | 1.7 µs |
| MySup | 1 | oltp_read_only | 4 | 1316 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 53.1 µs | none | 1.7 µs |
| MySup | 1 | select_random_ranges | 4 | 34881 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 51.1 µs | none | 1.7 µs |
| MySup | 2 | sum100 | 1 | 4143 | 0.94 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 40.0 µs | none | 1.7 µs |
| MySup | 2 | range100 | 1 | 3957 | 0.96 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 41.9 µs | none | 1.7 µs |
| MySup | 2 | oltp_read_only | 1 | 374 | 0.75 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 56.0 µs | none | 1.7 µs |
| MySup | 2 | select_random_ranges | 1 | 5510 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 50.2 µs | none | 1.7 µs |
| MySup | 2 | sum100 | 4 | 13852 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 50.4 µs | none | 1.7 µs |
| MySup | 2 | range100 | 4 | 14875 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 50.6 µs | none | 1.7 µs |
| MySup | 2 | oltp_read_only | 4 | 1234 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 60.3 µs | none | 1.7 µs |
| MySup | 2 | select_random_ranges | 4 | 35013 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 58.2 µs | none | 1.7 µs |
| MySup | 3 | sum100 | 1 | 4852 | 0.94 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 44.3 µs | none | 1.9 µs |
| MySup | 3 | range100 | 1 | 4115 | 0.97 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 45.1 µs | none | 1.9 µs |
| MySup | 3 | oltp_read_only | 1 | 367 | 0.74 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 47.3 µs | none | 1.9 µs |
| MySup | 3 | select_random_ranges | 1 | 5741 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 44.6 µs | none | 1.9 µs |
| MySup | 3 | sum100 | 4 | 14024 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 44.8 µs | none | 1.9 µs |
| MySup | 3 | range100 | 4 | 14135 | 1.00 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 45.0 µs | none | 1.9 µs |
| MySup | 3 | oltp_read_only | 4 | 1241 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 58.2 µs | none | 1.9 µs |
| MySup | 3 | select_random_ranges | 4 | 34378 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 56.1 µs | none | 1.9 µs |
| MySup on supdb's main | 1 | sum100 | 1 | 5202 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 58.6 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | range100 | 1 | 4419 | 1.63 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 60.0 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | oltp_read_only | 1 | 423 | 0.89 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 54.6 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | select_random_ranges | 1 | 5909 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 52.6 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | sum100 | 4 | 14832 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 72.8 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | range100 | 4 | 14575 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 80.1 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | oltp_read_only | 4 | 1330 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 77.0 µs | none | 2.0 µs |
| MySup on supdb's main | 1 | select_random_ranges | 4 | 35155 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 76.1 µs | none | 2.0 µs |
| MySup on supdb's main | 2 | sum100 | 1 | 5040 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 59.0 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | range100 | 1 | 3931 | 1.62 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 66.0 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | oltp_read_only | 1 | 355 | 0.89 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 62.4 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | select_random_ranges | 1 | 5877 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 60.1 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | sum100 | 4 | 14855 | 1.68 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 78.0 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | range100 | 4 | 14572 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 84.9 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | oltp_read_only | 4 | 1383 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 79.1 µs | none | 1.9 µs |
| MySup on supdb's main | 2 | select_random_ranges | 4 | 36200 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 77.9 µs | none | 1.9 µs |
| MySup on supdb's main | 3 | sum100 | 1 | 5408 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 47.9 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | range100 | 1 | 4820 | 1.63 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 52.0 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | oltp_read_only | 1 | 430 | 0.89 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 47.6 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | select_random_ranges | 1 | 6026 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 45.9 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | sum100 | 4 | 15148 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 67.1 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | range100 | 4 | 14769 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 74.2 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | oltp_read_only | 4 | 1270 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 72.2 µs | none | 1.7 µs |
| MySup on supdb's main | 3 | select_random_ranges | 4 | 35588 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 71.2 µs | none | 1.7 µs |
| MySup on supdb's review commit | 1 | sum100 | 1 | 5428 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 57.2 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | range100 | 1 | 4581 | 1.64 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 55.3 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | oltp_read_only | 1 | 318 | 0.90 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 57.9 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | select_random_ranges | 1 | 5874 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 56.2 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | sum100 | 4 | 14734 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 79.6 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | range100 | 4 | 14787 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 85.2 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | oltp_read_only | 4 | 1300 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 80.0 µs | none | 2.0 µs |
| MySup on supdb's review commit | 1 | select_random_ranges | 4 | 35065 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 79.0 µs | none | 2.0 µs |
| MySup on supdb's review commit | 2 | sum100 | 1 | 5582 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 49.3 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | range100 | 1 | 5113 | 1.64 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 48.0 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | oltp_read_only | 1 | 443 | 0.90 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 44.4 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | select_random_ranges | 1 | 5910 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 43.1 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | sum100 | 4 | 15147 | 1.68 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 68.9 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | range100 | 4 | 14911 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 76.1 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | oltp_read_only | 4 | 1324 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 73.4 µs | none | 2.6 µs |
| MySup on supdb's review commit | 2 | select_random_ranges | 4 | 33887 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 72.6 µs | none | 2.6 µs |
| MySup on supdb's review commit | 3 | sum100 | 1 | 5239 | 1.61 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 51.5 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | range100 | 1 | 4719 | 1.63 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 54.5 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | oltp_read_only | 1 | 425 | 0.89 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 51.0 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | select_random_ranges | 1 | 5838 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.5 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | sum100 | 4 | 14822 | 1.68 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 75.0 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | range100 | 4 | 14561 | 1.69 | 0.00 | 1.00 | COMPACT: compact | 0, 0, 0 | 81.1 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | oltp_read_only | 4 | 1282 | 0.96 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 77.5 µs | none | 1.8 µs |
| MySup on supdb's review commit | 3 | select_random_ranges | 4 | 34926 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 76.4 µs | none | 1.8 µs |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| sum100 | 1 | InnoDB | 3957 | 1 | 171.9 µs | 2.00 | 0.0 | 0.53 | 2.6% | 764 |
| sum100 | 1 | MySup | 5661 | 1 | 137.2 µs | 0.94 | 0.0 | 0.39 | 10.3% | 1024 |
| sum100 | 1 | MySup on supdb's main | 5543 | 1 | 138.9 µs | 1.61 | 0.0 | 0.37 | 5.8% | 1024 |
| sum100 | 1 | MySup on supdb's review commit | 5787 | 1 | 136.6 µs | 1.61 | 0.0 | 0.34 | 3.9% | 1024 |
| sum100 | 4 | InnoDB | 11626 | 1 | 170.1 µs | 2.11 | 0.0 | 0.70 | 2.3% | 772 |
| sum100 | 4 | MySup | 15160 | 1 | 144.2 µs | 1.00 | 0.0 | 0.67 | 3.6% | 1024 |
| sum100 | 4 | MySup on supdb's main | 15314 | 1 | 144.0 µs | 1.68 | 0.0 | 0.61 | 3.1% | 1024 |
| sum100 | 4 | MySup on supdb's review commit | 15348 | 1 | 144.0 µs | 1.68 | 0.0 | 0.60 | 3.5% | 1024 |
| range100 | 1 | InnoDB | 3685 | 1 | 183.2 µs | 1.98 | 0.0 | 0.60 | 4.5% | 764 |
| range100 | 1 | MySup | 5047 | 1 | 142.7 µs | 0.97 | 0.0 | 0.45 | 4.4% | 1024 |
| range100 | 1 | MySup on supdb's main | 5069 | 1 | 144.9 µs | 1.63 | 0.0 | 0.46 | 17.0% | 1024 |
| range100 | 1 | MySup on supdb's review commit | 5216 | 1 | 143.6 µs | 1.63 | 0.0 | 0.41 | 5.3% | 1024 |
| range100 | 4 | InnoDB | 11349 | 1 | 175.0 µs | 2.11 | 0.0 | 0.74 | 4.3% | 779 |
| range100 | 4 | MySup | 15272 | 1 | 139.4 µs | 1.00 | 0.3 | 0.61 | 6.7% | 1024 |
| range100 | 4 | MySup on supdb's main | 15285 | 1 | 142.7 µs | 1.69 | 0.1 | 0.60 | 1.8% | 1024 |
| range100 | 4 | MySup on supdb's review commit | 15339 | 1 | 142.5 µs | 1.69 | 0.1 | 0.60 | 3.1% | 1024 |
| oltp_read_only | 1 | InnoDB | 362 | 16 | 1.85 ms | 16.16 | 0.0 | 4.82 | 9.4% | 764 |
| oltp_read_only | 1 | MySup | 425 | 16 | 1.66 ms | 11.91 | 0.0 | 4.10 | 9.0% | 1024 |
| oltp_read_only | 1 | MySup on supdb's main | 448 | 16 | 1.63 ms | 14.26 | 0.0 | 3.68 | 15.0% | 1024 |
| oltp_read_only | 1 | MySup on supdb's review commit | 457 | 16 | 1.61 ms | 14.33 | 0.0 | 3.19 | 22.5% | 1024 |
| oltp_read_only | 4 | InnoDB | 1124 | 16 | 1.75 ms | 17.27 | 0.0 | 5.37 | 1.5% | 786 |
| oltp_read_only | 4 | MySup | 1374 | 16 | 1.52 ms | 12.76 | 0.0 | 5.09 | 6.6% | 1024 |
| oltp_read_only | 4 | MySup on supdb's main | 1412 | 16 | 1.50 ms | 15.35 | 1.1 | 4.74 | 8.9% | 1024 |
| oltp_read_only | 4 | MySup on supdb's review commit | 1369 | 16 | 1.52 ms | 15.32 | 1.4 | 4.74 | 4.1% | 1024 |
| select_random_ranges | 1 | InnoDB | 5649 | 1 | 161.8 µs | 0.00 | 0.0 | 0.25 | 2.2% | 764 |
| select_random_ranges | 1 | MySup | 5971 | 1 | 151.9 µs | 0.00 | 0.0 | 0.26 | 3.8% | 1024 |
| select_random_ranges | 1 | MySup on supdb's main | 6066 | 1 | 148.6 µs | 0.00 | 0.0 | 0.22 | 2.7% | 1024 |
| select_random_ranges | 1 | MySup on supdb's review commit | 5976 | 1 | 150.9 µs | 0.00 | 0.0 | 0.23 | 1.6% | 1024 |
| select_random_ranges | 4 | InnoDB | 29893 | 1 | 124.0 µs | 0.00 | 0.0 | 0.23 | 2.8% | 786 |
| select_random_ranges | 4 | MySup | 35707 | 1 | 102.5 µs | 0.00 | 0.0 | 0.18 | 1.3% | 1024 |
| select_random_ranges | 4 | MySup on supdb's main | 36531 | 1 | 100.3 µs | 0.00 | 0.0 | 0.16 | 2.2% | 1024 |
| select_random_ranges | 4 | MySup on supdb's review commit | 35602 | 1 | 102.5 µs | 0.00 | 0.0 | 0.18 | 1.0% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |
| MySup on supdb's main | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |
| MySup on supdb's review commit | 7224 | 473 | 2.52 |  | 156 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261225T123754Z-1e07f8c.json | Intel(R) Xeon(R) Processor @ 2.60GHz | 8.00–8.98 | 68–78 |

