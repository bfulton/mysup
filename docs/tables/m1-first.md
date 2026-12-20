# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m1-first/` by `python3 -m mysupbench report --runs runs/m1-first --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 38.9 (40.6) | 34.2 (35.4) | 0.88× |
| SUM over a 100-row range | 71.5 (74.9) | 58.4 (61.0) | 0.82× |
| Return a 100-row range | 77.8 (81.5) | 63.8 (68.5) | 0.82× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 53.1 µs | 21.6 µs | 19.5 µs | 16.0 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 400 |
| Point select by primary key | MySup | 47.7 µs | 17.2 µs | 18.8 µs | 15.3 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 405 |
| SUM over a 100-row range | InnoDB | 88.0 µs | 56.4 µs | 19.2 µs | 16.3 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 399 |
| SUM over a 100-row range | MySup | 74.4 µs | 42.4 µs | 19.5 µs | 16.4 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 405 |
| Return a 100-row range | InnoDB | 101.8 µs | 61.0 µs | 21.9 µs | 22.6 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 400 |
| Return a 100-row range | MySup | 87.6 µs | 46.4 µs | 22.2 µs | 22.9 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 405 |

### Share of server CPU by owner, InnoDB

|  | Point select by primary key | SUM over a 100-row range | Return a 100-row range |
|---|---|---|---|
| InnoDB | 9.2% | 24.1% | 23.6% |
| Server outside the engine | 90.8% | 75.9% | 76.4% |
| of which in the kernel | 55.9% | 31.5% | 32.8% |
| Samples | 28872 | 32675 | 32820 |

### Share of server CPU by owner, MySup

|  | Point select by primary key | SUM over a 100-row range | Return a 100-row range |
|---|---|---|---|
| supdb | 2.4% | 8.1% | 7.9% |
| MySup's core | 0.8% | 1.8% | 1.7% |
| MySup's plugin | 0.4% | 1.7% | 1.5% |
| Engine, all of it | 3.5% | 11.5% | 11.0% |
| Server outside the engine | 96.5% | 88.5% | 89.0% |
| of which in the kernel | 59.6% | 38.7% | 39.4% |
| Samples | 27674 | 31214 | 31887 |

### Share of server CPU by owner, InnoDB, sysbench's tests

| Test | InnoDB | Engine, all of it | Server's kernel time | Samples |
|---|---|---|---|---|
| oltp_read_only | 13.7% | 13.7% | 42.6% | 30395 |
| select_random_points | 53.8% | 53.8% | 20.5% | 34826 |
| select_random_ranges | 39.7% | 39.7% | 20.7% | 35047 |

### Share of server CPU by owner, MySup, sysbench's tests

| Test | supdb | MySup's core | MySup's plugin | InnoDB | Engine, all of it | Server's kernel time | Samples |
|---|---|---|---|---|---|---|---|
| oltp_read_only | 4.0% | 1.0% | 0.7% | 0.0% | 5.7% | 47.1% | 29686 |
| select_random_points | 12.8% | 3.8% | 1.9% | 0.0% | 18.5% | 36.1% | 32135 |
| select_random_ranges | 10.0% | 2.2% | 3.1% | 0.0% | 15.3% | 28.3% | 33514 |

### What the server asked InnoDB for, one client thread

Share of server CPU, by the handler call InnoDB was entered through.

| Test | InnoDB, all | Estimating rows for the optimizer | Finding the first row of a lookup or range | Stepping to the next row | Changing a row | Committing: the log write and its sync | In its own threads | Everything else |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 9.2% | 0.0% | 6.5% | 0.0% | 0.0% | 0.4% | 0.0% | 2.2% |
| sum100 | 24.1% | 6.3% | 1.5% | 13.8% | 0.0% | 0.2% | 0.0% | 2.2% |
| range100 | 23.6% | 5.9% | 1.6% | 13.5% | 0.0% | 0.2% | 0.0% | 2.4% |
| oltp_read_only | 13.7% | 2.4% | 4.0% | 5.1% | 0.0% | 0.2% | 0.0% | 2.0% |
| select_random_points | 53.8% | 26.4% | 23.3% | 1.0% | 0.0% | 0.1% | 0.0% | 3.0% |
| select_random_ranges | 39.7% | 22.5% | 6.4% | 7.9% | 0.0% | 0.1% | 0.0% | 2.7% |

### Whose CPU a query takes, one client thread

Whole-run means per query. The engine's part is its own code and whatever it called, kernel included; the profile gives its share of the samples in user code and of those in the kernel, and each share is applied to that kind of CPU as the clock counted it with nothing sampling. The other two columns are what is left: the server's code with no engine below it, and the server's time in the kernel, which at one thread is mostly the socket and the wake-up.

| Test | Arm | Server CPU per query | The engine's | of it supdb | of it supdb's thread that works by the clock | The server's own user code | The server's time in the kernel | Thread time per query |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 41.1 µs | 4.5 µs |  |  | 17.1 µs | 19.5 µs | 53.1 µs |
| oltp_point_select | MySup | 36.0 µs | 1.5 µs | 0.9 µs | 0.3 µs | 15.9 µs | 18.6 µs | 47.7 µs |
| sum100 | InnoDB | 75.6 µs | 19.8 µs |  |  | 36.6 µs | 19.2 µs | 88.0 µs |
| sum100 | MySup | 61.9 µs | 8.0 µs | 5.6 µs | 0.4 µs | 34.7 µs | 19.3 µs | 74.4 µs |
| range100 | InnoDB | 82.9 µs | 21.5 µs |  |  | 39.6 µs | 21.8 µs | 101.8 µs |
| range100 | MySup | 68.6 µs | 8.5 µs | 6.1 µs | 0.5 µs | 38.2 µs | 21.9 µs | 87.6 µs |
| oltp_read_only | InnoDB | 55.7 µs | 8.6 µs |  |  | 27.7 µs | 19.3 µs | 69.7 µs |
| oltp_read_only | MySup | 49.0 µs | 3.1 µs | 2.2 µs | 0.3 µs | 26.6 µs | 19.2 µs | 62.8 µs |
| select_random_points | InnoDB | 124.8 µs | 71.3 µs |  |  | 34.1 µs | 19.4 µs | 141.7 µs |
| select_random_points | MySup | 67.3 µs | 13.8 µs | 9.5 µs | 0.5 µs | 34.0 µs | 19.5 µs | 83.9 µs |
| select_random_ranges | InnoDB | 130.0 µs | 54.9 µs |  |  | 54.9 µs | 20.3 µs | 145.4 µs |
| select_random_ranges | MySup | 87.8 µs | 14.5 µs | 9.5 µs | 0.6 µs | 53.9 µs | 19.4 µs | 101.7 µs |

### Room against InnoDB, one client thread

InnoDB's share is of the server's CPU by the clock, the profile's user samples and kernel samples each scaled by its own; the times are whole-run means. Waiting on disk is the time off the CPU, and no more than the device's time in reads.

| Test | InnoDB's share of server CPU | Time per event | InnoDB CPU per event | Waiting on disk per event | InnoDB's part of it | Gain if that part were free | Gain if it were halved | What +10% takes away |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 10.9% | 53.1 µs | 4.5 µs | 0.0 µs | 8% | +9% | +4% | more than all of it |
| sum100 | 26.2% | 88.0 µs | 19.8 µs | 0.0 µs | 23% | +29% | +13% | 40% of it |
| range100 | 25.9% | 101.8 µs | 21.5 µs | 0.0 µs | 21% | +27% | +12% | 43% of it |
| oltp_read_only | 15.5% | 1.11 ms | 138.2 µs | 0.0 µs | 12% | +14% | +7% | 73% of it |
| select_random_points | 57.2% | 141.7 µs | 71.3 µs | 0.0 µs | 50% | +101% | +34% | 18% of it |
| select_random_ranges | 42.2% | 145.4 µs | 54.9 µs | 0.0 µs | 38% | +61% | +23% | 24% of it |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 21.0 µs | 11.2 µs | 3.8 µs | 5.6 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 422 |
| oltp_point_select | MySup | 18.8 µs | 8.6 µs | 4.0 µs | 5.7 µs | 0.6 µs | 0.0 µs | 0.00 | 0.0 | 430 |
| sum100 | InnoDB | 47.6 µs | 38.1 µs | 3.6 µs | 5.7 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 415 |
| sum100 | MySup | 37.4 µs | 27.0 µs | 3.9 µs | 5.9 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 423 |
| range100 | InnoDB | 59.9 µs | 45.0 µs | 4.6 µs | 9.9 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 421 |
| range100 | MySup | 45.8 µs | 31.2 µs | 4.4 µs | 9.6 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 430 |
| oltp_read_only | InnoDB | 34.4 µs | 24.5 µs | 3.7 µs | 6.0 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 422 |
| oltp_read_only | MySup | 29.4 µs | 19.5 µs | 3.8 µs | 5.9 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 430 |
| select_random_points | InnoDB | 104.3 µs | 90.2 µs | 4.5 µs | 9.0 µs | 0.6 µs | 0.0 µs | 0.00 | 0.0 | 422 |
| select_random_points | MySup | 41.2 µs | 28.5 µs | 4.1 µs | 8.1 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 430 |
| select_random_ranges | InnoDB | 107.7 µs | 95.1 µs | 4.2 µs | 7.7 µs | 0.7 µs | 0.0 µs | 0.00 | 0.0 | 422 |
| select_random_ranges | MySup | 55.3 µs | 43.9 µs | 4.0 µs | 7.0 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 430 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB |
|---|---|---|---|---|
| oltp_point_select | 1 | 19677 (18906) | 22015 (21281) | +12% |
| oltp_point_select | 4 | 202882 (196140) | 236377 (228879) | +17% |
| sum100 | 1 | 11966 (11427) | 14205 (13532) | +19% |
| sum100 | 4 | 88148 (84949) | 114259 (109921) | +30% |
| range100 | 1 | 10485 (9912) | 12191 (11380) | +16% |
| range100 | 4 | 71498 (67819) | 91754 (88952) | +28% |
| oltp_read_only | 1 | 958 (904) | 1052 (1002) | +10% |
| oltp_read_only | 4 | 7630 (7351) | 8915 (8577) | +17% |
| select_random_points | 1 | 7601 (7161) | 12517 (12088) | +65% |
| select_random_points | 4 | 40251 (38663) | 102825 (98537) | +155% |
| select_random_ranges | 1 | 7340 (6949) | 10483 (9930) | +43% |
| select_random_ranges | 4 | 39485 (37490) | 77155 (73347) | +95% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +12% | +13% | +4% | +10% |
| oltp_point_select | 4 | MySup | +17% | +16% | +17% | +17% |
| sum100 | 1 | MySup | +19% | +22% | +15% | +20% |
| sum100 | 4 | MySup | +30% | +28% | +31% | +31% |
| range100 | 1 | MySup | +16% | +17% | +19% | +14% |
| range100 | 4 | MySup | +28% | +27% | +31% | +28% |
| oltp_read_only | 1 | MySup | +10% | +7% | +12% | +12% |
| oltp_read_only | 4 | MySup | +17% | +12% | +17% | +21% |
| select_random_points | 1 | MySup | +65% | +58% | +69% | +81% |
| select_random_points | 4 | MySup | +155% | +163% | +152% | +154% |
| select_random_ranges | 1 | MySup | +43% | +39% | +43% | +44% |
| select_random_ranges | 4 | MySup | +95% | +86% | +99% | +98% |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 19677 | 1 | 38.9 µs | 0.00 | 0.0 | 0.09 | 2.9% | 400 |
| oltp_point_select | 1 | MySup | 22015 | 1 | 34.2 µs | 0.00 | 0.0 | 0.08 | 7.5% | 405 |
| oltp_point_select | 4 | InnoDB | 202882 | 1 | 14.4 µs | 0.00 | 0.0 | 0.06 | 2.0% | 422 |
| oltp_point_select | 4 | MySup | 236377 | 1 | 11.7 µs | 0.00 | 0.0 | 0.07 | 1.0% | 430 |
| sum100 | 1 | InnoDB | 11966 | 1 | 71.5 µs | 0.00 | 0.0 | 0.15 | 2.5% | 399 |
| sum100 | 1 | MySup | 14205 | 1 | 58.4 µs | 0.00 | 0.0 | 0.12 | 3.2% | 405 |
| sum100 | 4 | InnoDB | 88148 | 1 | 39.7 µs | 0.00 | 0.0 | 0.10 | 2.6% | 415 |
| sum100 | 4 | MySup | 114259 | 1 | 29.5 µs | 0.00 | 0.0 | 0.09 | 1.4% | 423 |
| range100 | 1 | InnoDB | 10485 | 1 | 77.8 µs | 0.00 | 0.0 | 0.18 | 5.7% | 400 |
| range100 | 1 | MySup | 12191 | 1 | 63.8 µs | 0.00 | 0.0 | 0.15 | 3.2% | 405 |
| range100 | 4 | InnoDB | 71498 | 1 | 46.5 µs | 0.00 | 0.0 | 0.12 | 3.0% | 421 |
| range100 | 4 | MySup | 91754 | 1 | 34.3 µs | 0.00 | 0.0 | 0.10 | 0.7% | 430 |
| oltp_read_only | 1 | InnoDB | 958 | 16 | 836.1 µs | 0.00 | 0.0 | 1.69 | 2.4% | 422 |
| oltp_read_only | 1 | MySup | 1052 | 16 | 744.8 µs | 0.00 | 0.0 | 1.50 | 2.4% | 430 |
| oltp_read_only | 4 | InnoDB | 7630 | 16 | 429.7 µs | 0.00 | 0.0 | 0.95 | 5.1% | 422 |
| oltp_read_only | 4 | MySup | 8915 | 16 | 356.9 µs | 0.00 | 0.0 | 0.86 | 3.1% | 430 |
| select_random_points | 1 | InnoDB | 7601 | 1 | 116.3 µs | 0.00 | 0.0 | 0.24 | 9.5% | 422 |
| select_random_points | 1 | MySup | 12517 | 1 | 64.0 µs | 0.00 | 0.0 | 0.14 | 4.0% | 430 |
| select_random_points | 4 | InnoDB | 40251 | 1 | 90.6 µs | 0.00 | 0.0 | 0.20 | 3.8% | 422 |
| select_random_points | 4 | MySup | 102825 | 1 | 31.1 µs | 0.00 | 0.0 | 0.10 | 2.3% | 430 |
| select_random_ranges | 1 | InnoDB | 7340 | 1 | 121.7 µs | 0.00 | 0.0 | 0.26 | 1.1% | 421 |
| select_random_ranges | 1 | MySup | 10483 | 1 | 82.5 µs | 0.00 | 0.0 | 0.17 | 3.5% | 430 |
| select_random_ranges | 4 | InnoDB | 39485 | 1 | 93.8 µs | 0.00 | 0.0 | 0.20 | 2.8% | 422 |
| select_random_ranges | 4 | MySup | 77155 | 1 | 45.1 µs | 0.00 | 0.0 | 0.11 | 4.9% | 430 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 9 | 0 | the C library's |
| MySup | 265 | 278 | 1.48 |  | 9 | 0 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261219T201753Z-1de159f.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.81–9.11 | 32–43 |

