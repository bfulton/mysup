# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m1-forms/` by `python3 -m mysupbench report --runs runs/m1-forms --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 35.0 (37.1) | 32.7 (34.5) | 0.93× |
| SUM over a 100-row range | 66.9 (68.8) | 54.3 (58.1) | 0.81× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 48.0 µs | 19.4 µs | 17.6 µs | 14.3 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 400 |
| Point select by primary key | MySup | 46.0 µs | 16.3 µs | 18.3 µs | 14.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 393 |
| SUM over a 100-row range | InnoDB | 80.2 µs | 50.8 µs | 18.0 µs | 14.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 399 |
| SUM over a 100-row range | MySup | 69.6 µs | 39.7 µs | 18.3 µs | 15.1 µs | 0.0 µs | 0.7 µs | 0.00 | 0.0 | 393 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| select_random_points | InnoDB | 96.3 µs | 83.9 µs | 3.8 µs | 8.2 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 414 |
| select_random_points | MySup | 39.7 µs | 27.3 µs | 3.9 µs | 7.9 µs | 0.6 µs | 0.0 µs | 0.00 | 0.0 | 417 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup, the compact form always read tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 22056 (20765) | 23132 (21896) | +5% | 21663 (20868) | -2% |
| sum100 | 1 | 12844 (12481) | 15354 (14339) | +20% | 14121 (13399) | +10% |
| select_random_points | 1 | 8275 (7836) | 13412 (12552) | +62% | 10233 (9509) | +24% |
| select_random_points | 4 | 43039 (41631) | 107057 (101436) | +149% | 68334 (64678) | +59% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +5% | -2% | +13% |
| oltp_point_select | 1 | MySup, the compact form always read | -2% | -4% | +5% |
| sum100 | 1 | MySup | +20% | +13% | +19% |
| sum100 | 1 | MySup, the compact form always read | +10% | +13% | +4% |
| select_random_points | 1 | MySup | +62% | +57% | +63% |
| select_random_points | 1 | MySup, the compact form always read | +24% | +30% | +14% |
| select_random_points | 4 | MySup | +149% | +143% | +151% |
| select_random_points | 4 | MySup, the compact form always read | +59% | +63% | +50% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_point_select | 1 | 20916 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | sum100 | 1 | 13707 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | select_random_points | 1 | 11794 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | select_random_points | 4 | 97766 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_point_select | 1 | 22526 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | sum100 | 1 | 15020 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | select_random_points | 1 | 13194 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | select_random_points | 4 | 103643 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | oltp_point_select | 1 | 20390 | 0.00 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | sum100 | 1 | 13874 | 0.00 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | select_random_points | 1 | 9939 | 0.00 | 29.99 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | select_random_points | 4 | 66381 | 0.00 | 30.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | oltp_point_select | 1 | 21092 | 0.00 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | sum100 | 1 | 12694 | 0.00 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | select_random_points | 1 | 9067 | 0.00 | 30.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | select_random_points | 4 | 62695 | 0.00 | 30.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 22056 | 1 | 35.0 µs | 0.00 | 0.0 | 0.08 | 7.0% | 400 |
| oltp_point_select | 1 | MySup | 23132 | 1 | 32.7 µs | 0.00 | 0.0 | 0.08 | 6.7% | 393 |
| oltp_point_select | 1 | MySup, the compact form always read | 21663 | 1 | 34.6 µs | 0.00 | 0.0 | 0.08 | 2.7% | 353 |
| sum100 | 1 | InnoDB | 12844 | 1 | 66.9 µs | 0.00 | 0.0 | 0.12 | 2.6% | 399 |
| sum100 | 1 | MySup | 15354 | 1 | 54.3 µs | 0.00 | 0.0 | 0.11 | 8.0% | 393 |
| sum100 | 1 | MySup, the compact form always read | 14121 | 1 | 59.1 µs | 0.00 | 0.0 | 0.13 | 5.2% | 353 |
| select_random_points | 1 | InnoDB | 8275 | 1 | 106.4 µs | 0.00 | 0.0 | 0.20 | 4.8% | 400 |
| select_random_points | 1 | MySup | 13412 | 1 | 60.3 µs | 0.00 | 0.0 | 0.12 | 8.5% | 394 |
| select_random_points | 1 | MySup, the compact form always read | 10233 | 1 | 83.0 µs | 0.00 | 0.0 | 0.17 | 8.3% | 353 |
| select_random_points | 4 | InnoDB | 43039 | 1 | 85.0 µs | 0.00 | 0.0 | 0.16 | 3.4% | 414 |
| select_random_points | 4 | MySup | 107057 | 1 | 29.5 µs | 0.00 | 0.0 | 0.10 | 6.5% | 417 |
| select_random_points | 4 | MySup, the compact form always read | 68334 | 1 | 50.9 µs | 0.00 | 0.0 | 0.11 | 4.7% | 422 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 9 | 0 | the C library's |
| MySup | 254 | 266 | 1.41 |  | 8 | 0 | the C library's |
| MySup, the compact form always read | 449 | 470 | 2.50 |  | 9 | 1 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261220T041541Z-a8d4d3d.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.82–10.11 | 30–50 |

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB |
|---|---|
| Point select by primary key | 48.0 (50.7) |
| SUM over a 100-row range | 103.6 (108.7) |
| Return a 100-row range | 103.6 (108.6) |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 80.6 µs | 22.9 µs | 27.7 µs | 14.1 µs | 16.0 µs | 27.5 µs | 0.85 | 13.7 | 764 |
| SUM over a 100-row range | InnoDB | 169.0 µs | 63.7 µs | 44.7 µs | 15.7 µs | 44.9 µs | 67.3 µs | 1.98 | 31.7 | 764 |
| Return a 100-row range | InnoDB | 174.7 µs | 63.9 µs | 45.8 µs | 20.7 µs | 44.4 µs | 66.1 µs | 1.98 | 31.6 | 764 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 111.3 µs | 24.4 µs | 25.1 µs | 15.1 µs | 46.7 µs | 41.6 µs | 0.84 | 13.5 | 786 |
| sum100 | InnoDB | 242.9 µs | 68.2 µs | 49.1 µs | 21.2 µs | 104.3 µs | 92.5 µs | 1.98 | 31.6 | 786 |
| range100 | InnoDB | 245.8 µs | 67.8 µs | 49.0 µs | 25.7 µs | 103.3 µs | 89.2 µs | 1.98 | 31.6 | 786 |
| oltp_read_only | InnoDB | 152.9 µs | 40.8 µs | 32.6 µs | 19.3 µs | 60.2 µs | 47.0 µs | 1.02 | 16.3 | 787 |
| select_random_points | InnoDB | 1.11 ms | 215.1 µs | 168.4 µs | 31.6 µs | 696.1 µs | 723.2 µs | 14.11 | 225.8 | 787 |
| select_random_ranges | InnoDB | 112.2 µs | 101.9 µs | 2.3 µs | 6.6 µs | 1.3 µs | 0.1 µs | 0.00 | 0.0 | 787 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup, the raw form alone tps | against InnoDB | MySup, the compact form always read tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 13042 (12424) | 12823 (12175) | -2% | 13110 (12001) | +1% |
| oltp_point_select | 4 | 40329 (36378) | 41702 (39066) | +3% | 39198 (36166) | -3% |
| sum100 | 1 | 6268 (5929) | 3879 (3665) | -38% | 3861 (3554) | -38% |
| sum100 | 4 | 17591 (16745) | 11230 (10793) | -36% | 10681 (10147) | -39% |
| range100 | 1 | 6123 (5796) | 3890 (3574) | -36% | 3741 (3532) | -39% |
| range100 | 4 | 17315 (16412) | 11288 (10781) | -35% | 10677 (10154) | -38% |
| oltp_read_only | 1 | 579 (547) | 443 (412) | -23% | 471 (440) | -19% |
| oltp_read_only | 4 | 1782 (1625) | 1255 (1197) | -30% | 1430 (1358) | -20% |
| select_random_points | 1 | 1418 (1330) | 1451 (1354) | +2% | 2049 (1932) | +45% |
| select_random_points | 4 | 3716 (3601) | 3824 (3592) | +3% | 5871 (5593) | +58% |
| select_random_ranges | 1 | 7111 (6884) | 10419 (9868) | +47% | 8557 (8068) | +20% |
| select_random_ranges | 4 | 37938 (35936) | 71036 (68103) | +87% | 54788 (49267) | +44% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup, the raw form alone | -2% | -1% | -2% |
| oltp_point_select | 1 | MySup, the compact form always read | +1% | -6% | -0% |
| oltp_point_select | 4 | MySup, the raw form alone | +3% | -1% | +17% |
| oltp_point_select | 4 | MySup, the compact form always read | -3% | -2% | +3% |
| sum100 | 1 | MySup, the raw form alone | -38% | -39% | -37% |
| sum100 | 1 | MySup, the compact form always read | -38% | -38% | -42% |
| sum100 | 4 | MySup, the raw form alone | -36% | -39% | -35% |
| sum100 | 4 | MySup, the compact form always read | -39% | -39% | -40% |
| range100 | 1 | MySup, the raw form alone | -36% | -42% | -33% |
| range100 | 1 | MySup, the compact form always read | -39% | -39% | -38% |
| range100 | 4 | MySup, the raw form alone | -35% | -38% | -30% |
| range100 | 4 | MySup, the compact form always read | -38% | -41% | -35% |
| oltp_read_only | 1 | MySup, the raw form alone | -23% | -31% | -20% |
| oltp_read_only | 1 | MySup, the compact form always read | -19% | -22% | -17% |
| oltp_read_only | 4 | MySup, the raw form alone | -30% | -31% | -23% |
| oltp_read_only | 4 | MySup, the compact form always read | -20% | -19% | -15% |
| select_random_points | 1 | MySup, the raw form alone | +2% | +1% | +1% |
| select_random_points | 1 | MySup, the compact form always read | +45% | +49% | +38% |
| select_random_points | 4 | MySup, the raw form alone | +3% | +2% | +5% |
| select_random_points | 4 | MySup, the compact form always read | +58% | +59% | +53% |
| select_random_ranges | 1 | MySup, the raw form alone | +47% | +42% | +46% |
| select_random_ranges | 1 | MySup, the compact form always read | +20% | +24% | +12% |
| select_random_ranges | 4 | MySup, the raw form alone | +87% | +101% | +83% |
| select_random_ranges | 4 | MySup, the compact form always read | +44% | +54% | +27% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup, the raw form alone | 1 | oltp_point_select | 1 | 12065 | 1.01 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | sum100 | 1 | 3618 | 5.11 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | range100 | 1 | 3381 | 5.07 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | sum100 | 4 | 10353 | 5.17 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | range100 | 4 | 10456 | 5.19 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | oltp_point_select | 4 | 37200 | 0.95 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | oltp_read_only | 1 | 391 | 2.22 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | oltp_read_only | 4 | 1173 | 2.22 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | select_random_points | 1 | 1328 | 15.75 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | select_random_points | 4 | 3519 | 15.89 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | select_random_ranges | 1 | 9551 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 1 | select_random_ranges | 4 | 69176 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | oltp_point_select | 1 | 12285 | 1.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | sum100 | 1 | 3722 | 5.11 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | range100 | 1 | 3773 | 5.06 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | sum100 | 4 | 11041 | 5.17 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | range100 | 4 | 11104 | 5.21 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | oltp_point_select | 4 | 39858 | 0.95 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | oltp_read_only | 1 | 429 | 2.21 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | oltp_read_only | 4 | 1211 | 2.21 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | select_random_points | 1 | 1399 | 15.76 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | select_random_points | 4 | 3659 | 15.88 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | select_random_ranges | 1 | 10116 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the raw form alone | 2 | select_random_ranges | 4 | 62680 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | oltp_point_select | 1 | 11365 | 0.75 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | sum100 | 1 | 3698 | 4.47 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | range100 | 1 | 3487 | 4.44 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | sum100 | 4 | 10219 | 4.62 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | range100 | 4 | 9906 | 4.64 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | oltp_point_select | 4 | 37088 | 0.78 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | oltp_read_only | 1 | 444 | 1.65 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | oltp_read_only | 4 | 1381 | 1.65 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | select_random_points | 1 | 1905 | 8.86 | 30.01 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | select_random_points | 4 | 5711 | 8.92 | 30.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | select_random_ranges | 1 | 8420 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 1 | select_random_ranges | 4 | 52955 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | oltp_point_select | 1 | 12526 | 0.75 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | sum100 | 1 | 3413 | 4.46 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | range100 | 1 | 3544 | 4.44 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | sum100 | 4 | 9958 | 4.62 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | range100 | 4 | 10341 | 4.64 | 0.00 | 1.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | oltp_point_select | 4 | 34578 | 0.78 | 1.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | oltp_read_only | 1 | 441 | 1.65 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | oltp_read_only | 4 | 1352 | 1.65 | 0.62 | 0.25 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | select_random_points | 1 | 1945 | 8.86 | 29.99 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | select_random_points | 4 | 5465 | 8.93 | 30.00 | 0.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | select_random_ranges | 1 | 7797 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |
| MySup, the compact form always read | 2 | select_random_ranges | 4 | 47250 | 0.00 | 0.00 | 10.00 | FITS: compact | 0, 0, 0 | none | none | none |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 13042 | 1 | 48.0 µs | 0.85 | 0.0 | 0.15 | 3.0% | 764 |
| oltp_point_select | 1 | MySup, the raw form alone | 12823 | 1 | 49.0 µs | 1.00 | 0.0 | 0.17 | 2.1% | 1024 |
| oltp_point_select | 1 | MySup, the compact form always read | 13110 | 1 | 50.8 µs | 0.75 | 0.0 | 0.17 | 8.7% | 1024 |
| oltp_point_select | 4 | InnoDB | 40329 | 1 | 44.3 µs | 0.84 | 0.0 | 0.29 | 11.5% | 786 |
| oltp_point_select | 4 | MySup, the raw form alone | 41702 | 1 | 44.7 µs | 0.95 | 0.0 | 0.29 | 4.7% | 1024 |
| oltp_point_select | 4 | MySup, the compact form always read | 39198 | 1 | 48.8 µs | 0.78 | 0.0 | 0.32 | 6.3% | 1024 |
| sum100 | 1 | InnoDB | 6268 | 1 | 103.6 µs | 1.98 | 0.0 | 0.34 | 0.3% | 764 |
| sum100 | 1 | MySup, the raw form alone | 3879 | 1 | 134.2 µs | 5.11 | 0.0 | 0.51 | 3.2% | 1024 |
| sum100 | 1 | MySup, the compact form always read | 3861 | 1 | 143.0 µs | 4.46 | 0.0 | 0.56 | 7.5% | 1024 |
| sum100 | 4 | InnoDB | 17591 | 1 | 109.6 µs | 1.98 | 0.0 | 0.57 | 1.0% | 786 |
| sum100 | 4 | MySup, the raw form alone | 11230 | 1 | 149.7 µs | 5.17 | 0.0 | 0.76 | 5.0% | 1024 |
| sum100 | 4 | MySup, the compact form always read | 10681 | 1 | 167.5 µs | 4.62 | 0.0 | 0.88 | 2.0% | 1024 |
| range100 | 1 | InnoDB | 6123 | 1 | 103.6 µs | 1.98 | 0.0 | 0.33 | 0.1% | 764 |
| range100 | 1 | MySup, the raw form alone | 3890 | 1 | 132.2 µs | 5.06 | 0.0 | 0.51 | 14.4% | 1024 |
| range100 | 1 | MySup, the compact form always read | 3741 | 1 | 146.1 µs | 4.44 | 0.0 | 0.55 | 1.9% | 1024 |
| range100 | 4 | InnoDB | 17315 | 1 | 109.9 µs | 1.98 | 0.0 | 0.54 | 6.6% | 786 |
| range100 | 4 | MySup, the raw form alone | 11288 | 1 | 147.7 µs | 5.20 | 0.0 | 0.76 | 6.0% | 1024 |
| range100 | 4 | MySup, the compact form always read | 10677 | 1 | 166.4 µs | 4.64 | 0.0 | 0.86 | 3.4% | 1024 |
| oltp_read_only | 1 | InnoDB | 579 | 16 | 1.10 ms | 16.32 | 0.0 | 2.79 | 7.3% | 787 |
| oltp_read_only | 1 | MySup, the raw form alone | 443 | 16 | 1.25 ms | 35.42 | 0.0 | 3.66 | 7.7% | 1024 |
| oltp_read_only | 1 | MySup, the compact form always read | 471 | 16 | 1.25 ms | 26.45 | 0.0 | 3.62 | 0.6% | 1024 |
| oltp_read_only | 4 | InnoDB | 1782 | 16 | 1.10 ms | 16.30 | 0.0 | 4.00 | 9.0% | 787 |
| oltp_read_only | 4 | MySup, the raw form alone | 1255 | 16 | 1.46 ms | 35.43 | 0.0 | 5.01 | 2.6% | 1024 |
| oltp_read_only | 4 | MySup, the compact form always read | 1430 | 16 | 1.35 ms | 26.45 | 0.0 | 4.33 | 4.0% | 1024 |
| select_random_points | 1 | InnoDB | 1418 | 1 | 360.8 µs | 14.13 | 0.0 | 1.36 | 7.8% | 787 |
| select_random_points | 1 | MySup, the raw form alone | 1451 | 1 | 328.6 µs | 15.76 | 0.0 | 1.35 | 7.4% | 1024 |
| select_random_points | 1 | MySup, the compact form always read | 2049 | 1 | 264.0 µs | 8.86 | 0.0 | 0.98 | 0.2% | 1024 |
| select_random_points | 4 | InnoDB | 3716 | 1 | 369.8 µs | 14.11 | 0.0 | 1.91 | 0.5% | 787 |
| select_random_points | 4 | MySup, the raw form alone | 3824 | 1 | 381.3 µs | 15.89 | 0.0 | 2.33 | 3.5% | 1024 |
| select_random_points | 4 | MySup, the compact form always read | 5871 | 1 | 311.1 µs | 8.92 | 0.0 | 1.44 | 3.0% | 1024 |
| select_random_ranges | 1 | InnoDB | 7111 | 1 | 128.6 µs | 0.00 | 0.0 | 0.21 | 2.3% | 787 |
| select_random_ranges | 1 | MySup, the raw form alone | 10419 | 1 | 83.6 µs | 0.00 | 0.0 | 0.17 | 5.2% | 1024 |
| select_random_ranges | 1 | MySup, the compact form always read | 8557 | 1 | 104.6 µs | 0.00 | 0.0 | 0.18 | 7.7% | 1024 |
| select_random_ranges | 4 | InnoDB | 37938 | 1 | 98.3 µs | 0.00 | 0.0 | 0.16 | 7.4% | 787 |
| select_random_ranges | 4 | MySup, the raw form alone | 71036 | 1 | 49.4 µs | 0.00 | 0.0 | 0.13 | 1.6% | 1024 |
| select_random_ranges | 4 | MySup, the compact form always read | 54788 | 1 | 66.9 µs | 0.00 | 0.0 | 0.13 | 12.2% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 154 | 0 | the C library's |
| MySup, the raw form alone | 7489 | 491 | 2.61 |  | 140 | 2 | the C library's |
| MySup, the compact form always read | 7489 | 491 | 2.61 |  | 140 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261220T023421Z-6df9d0b.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.79–10.88 | 29–49 |

