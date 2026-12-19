# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/supdb/innodb/` by `python3 -m mysupbench report --runs runs/supdb/innodb --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB |
|---|---|
| Point select by primary key | 39.8 (47.7) |
| SUM over a 100-row range | 77.7 (88.9) |
| Return a 100-row range | 85.9 (99.9) |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 64.2 µs | 24.8 µs | 23.1 µs | 19.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 399 |
| SUM over a 100-row range | InnoDB | 105.3 µs | 65.2 µs | 23.1 µs | 20.0 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 399 |
| Return a 100-row range | InnoDB | 124.1 µs | 70.8 µs | 28.1 µs | 27.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 400 |

### Share of server CPU by owner, InnoDB

|  | Point select by primary key | SUM over a 100-row range | Return a 100-row range |
|---|---|---|---|
| InnoDB | 9.7% | 24.5% | 23.9% |
| Server outside the engine | 90.3% | 75.5% | 76.1% |
| of which in the kernel | 55.4% | 32.0% | 33.4% |
| Samples | 29081 | 32922 | 31848 |

### Share of server CPU by owner, InnoDB, sysbench's tests

| Test | InnoDB | Engine, all of it | Server's kernel time | Samples |
|---|---|---|---|---|
| oltp_read_only | 13.6% | 13.6% | 42.7% | 30432 |
| select_random_points | 52.6% | 52.6% | 20.6% | 34582 |
| select_random_ranges | 38.1% | 38.1% | 20.6% | 34927 |

### What the server asked InnoDB for, one client thread

Share of server CPU, by the handler call InnoDB was entered through.

| Test | InnoDB, all | Estimating rows for the optimizer | Finding the first row of a lookup or range | Stepping to the next row | Changing a row | Committing: the log write and its sync | In its own threads | Everything else |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 9.7% | 0.0% | 7.2% | 0.0% | 0.0% | 0.4% | 0.0% | 2.1% |
| sum100 | 24.5% | 7.0% | 1.7% | 13.0% | 0.0% | 0.3% | 0.0% | 2.4% |
| range100 | 23.9% | 6.5% | 1.6% | 13.1% | 0.0% | 0.2% | 0.0% | 2.5% |
| oltp_read_only | 13.6% | 2.5% | 4.2% | 4.7% | 0.0% | 0.2% | 0.0% | 2.0% |
| select_random_points | 52.6% | 24.8% | 24.0% | 0.9% | 0.0% | 0.2% | 0.0% | 2.8% |
| select_random_ranges | 38.1% | 23.0% | 5.6% | 6.7% | 0.0% | 0.2% | 0.0% | 2.6% |

### Room against InnoDB, one client thread

InnoDB's share is of the server's CPU by the clock, the profile's user samples and kernel samples each scaled by its own; the times are whole-run means. Waiting on disk is the time off the CPU, and no more than the device's time in reads.

| Test | InnoDB's share of server CPU | Time per event | InnoDB CPU per event | Waiting on disk per event | InnoDB's part of it | Gain if that part were free | Gain if it were halved | What +10% takes away |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 11.3% | 64.2 µs | 5.4 µs | 0.0 µs | 8% | +9% | +4% | more than all of it |
| sum100 | 26.6% | 105.3 µs | 23.5 µs | 0.0 µs | 22% | +29% | +13% | 41% of it |
| range100 | 25.7% | 124.1 µs | 25.4 µs | 0.0 µs | 20% | +26% | +11% | 44% of it |
| oltp_read_only | 15.8% | 1.53 ms | 186.1 µs | 0.0 µs | 12% | +14% | +6% | 75% of it |
| select_random_points | 54.9% | 178.0 µs | 83.9 µs | 0.0 µs | 47% | +89% | +31% | 19% of it |
| select_random_ranges | 39.9% | 160.0 µs | 56.7 µs | 0.0 µs | 35% | +55% | +22% | 26% of it |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 26.0 µs | 14.2 µs | 4.8 µs | 5.9 µs | 1.0 µs | 0.0 µs | 0.00 | 0.0 | 421 |
| sum100 | InnoDB | 56.7 µs | 45.3 µs | 4.5 µs | 6.0 µs | 0.8 µs | 0.0 µs | 0.00 | 0.0 | 421 |
| range100 | InnoDB | 67.3 µs | 50.1 µs | 5.5 µs | 10.4 µs | 1.3 µs | 0.0 µs | 0.00 | 0.0 | 421 |
| oltp_read_only | InnoDB | 42.5 µs | 30.7 µs | 4.5 µs | 6.8 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 421 |
| select_random_points | InnoDB | 137.7 µs | 120.5 µs | 5.6 µs | 10.3 µs | 1.3 µs | 0.0 µs | 0.00 | 0.0 | 421 |
| select_random_ranges | InnoDB | 133.0 µs | 117.8 µs | 5.3 µs | 8.6 µs | 1.3 µs | 0.0 µs | 0.00 | 0.0 | 421 |

### Share of server CPU by owner, InnoDB, 4 client threads

| Test | InnoDB | Engine, all of it | Server's kernel time | Samples |
|---|---|---|---|---|
| oltp_point_select | 13.9% | 13.9% | 37.6% | 107042 |
| sum100 | 29.3% | 29.3% | 20.9% | 99823 |
| range100 | 30.5% | 30.5% | 19.4% | 123020 |
| oltp_read_only | 17.9% | 17.9% | 25.8% | 118168 |
| select_random_points | 60.1% | 60.1% | 10.9% | 135789 |
| select_random_ranges | 47.8% | 47.8% | 10.8% | 136434 |

### What the server asked InnoDB for, 4 client threads

| Test | InnoDB, all | Estimating rows for the optimizer | Finding the first row of a lookup or range | Stepping to the next row | Changing a row | Committing: the log write and its sync | In its own threads | Everything else |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 13.9% | 0.0% | 9.6% | 0.0% | 0.0% | 0.7% | 0.0% | 3.6% |
| sum100 | 29.3% | 8.4% | 2.1% | 15.3% | 0.0% | 0.4% | 0.0% | 3.0% |
| range100 | 30.5% | 8.2% | 2.1% | 16.7% | 0.0% | 0.4% | 0.0% | 3.1% |
| oltp_read_only | 17.9% | 3.0% | 5.3% | 6.1% | 0.0% | 0.4% | 0.0% | 3.1% |
| select_random_points | 60.1% | 25.4% | 30.2% | 1.1% | 0.0% | 0.3% | 0.0% | 3.1% |
| select_random_ranges | 47.8% | 25.2% | 10.5% | 8.9% | 0.0% | 0.3% | 0.0% | 2.8% |

### Room against InnoDB, 4 client threads

| Test | InnoDB's share of server CPU | Time per event | InnoDB CPU per event | Waiting on disk per event | InnoDB's part of it | Gain if that part were free | Gain if it were halved | What +10% takes away |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 16.6% | 26.0 µs | 3.2 µs | 0.0 µs | 12% | +14% | +6% | 75% of it |
| sum100 | 33.6% | 56.7 µs | 16.7 µs | 0.0 µs | 30% | +42% | +17% | 31% of it |
| range100 | 34.1% | 67.3 µs | 19.0 µs | 0.0 µs | 28% | +39% | +16% | 32% of it |
| oltp_read_only | 21.1% | 680.0 µs | 118.7 µs | 0.0 µs | 17% | +21% | +10% | 52% of it |
| select_random_points | 64.5% | 137.7 µs | 81.4 µs | 0.0 µs | 59% | +144% | +42% | 15% of it |
| select_random_ranges | 51.2% | 133.0 µs | 63.1 µs | 0.0 µs | 47% | +90% | +31% | 19% of it |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps |
|---|---|---|
| oltp_point_select | 1 | 18199 (15429) |
| oltp_point_select | 4 | 175868 (158386) |
| sum100 | 1 | 10568 (9587) |
| sum100 | 4 | 80451 (68444) |
| range100 | 1 | 9082 (7825) |
| range100 | 4 | 67989 (59400) |
| oltp_read_only | 1 | 772 (679) |
| oltp_read_only | 4 | 6575 (5842) |
| select_random_points | 1 | 6304 (5767) |
| select_random_points | 4 | 32416 (29015) |
| select_random_ranges | 1 | 7729 (6253) |
| select_random_ranges | 4 | 32808 (29941) |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 18199 | 1 | 39.8 µs | 0.00 | 0.0 | 0.14 |  | 399 |
| oltp_point_select | 4 | InnoDB | 175868 | 1 | 17.0 µs | 0.00 | 0.0 | 0.09 |  | 421 |
| sum100 | 1 | InnoDB | 10568 | 1 | 77.7 µs | 0.00 | 0.0 | 0.22 |  | 399 |
| sum100 | 4 | InnoDB | 80451 | 1 | 43.0 µs | 0.00 | 0.0 | 0.14 |  | 421 |
| range100 | 1 | InnoDB | 9082 | 1 | 85.9 µs | 0.00 | 0.0 | 0.30 |  | 400 |
| range100 | 4 | InnoDB | 67989 | 1 | 48.9 µs | 0.00 | 0.0 | 0.18 |  | 421 |
| oltp_read_only | 1 | InnoDB | 772 | 16 | 986.3 µs | 0.00 | 0.0 | 3.34 |  | 421 |
| oltp_read_only | 4 | InnoDB | 6575 | 16 | 498.0 µs | 0.00 | 0.0 | 1.48 |  | 421 |
| select_random_points | 1 | InnoDB | 6304 | 1 | 136.0 µs | 0.00 | 0.0 | 0.42 |  | 421 |
| select_random_points | 4 | InnoDB | 32416 | 1 | 111.3 µs | 0.00 | 0.0 | 0.32 |  | 421 |
| select_random_ranges | 1 | InnoDB | 7729 | 1 | 114.2 µs | 0.00 | 0.0 | 0.31 |  | 421 |
| select_random_ranges | 4 | InnoDB | 32808 | 1 | 110.8 µs | 0.00 | 0.0 | 0.27 |  | 421 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 9 | 0 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261218T090148Z-8e68205.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 6.59–8.12 | 46–63 |
| mem/20261218T093036Z-8e68205.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 7.12–7.30 | 42–61 |

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB |
|---|---|
| Point select by primary key | 58.1 (68.2) |
| SUM over a 100-row range | 117.2 (140.4) |
| Return a 100-row range | 131.9 (156.2) |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 112.2 µs | 29.7 µs | 38.1 µs | 19.3 µs | 25.1 µs | 39.6 µs | 0.84 | 13.5 | 763 |
| SUM over a 100-row range | InnoDB | 235.6 µs | 81.0 µs | 58.9 µs | 22.2 µs | 73.4 µs | 95.3 µs | 1.98 | 31.6 | 763 |
| Return a 100-row range | InnoDB | 259.0 µs | 88.2 µs | 64.3 µs | 30.0 µs | 76.4 µs | 98.0 µs | 1.98 | 31.6 | 763 |

### Share of server CPU by owner, InnoDB

|  | Point select by primary key | SUM over a 100-row range | Return a 100-row range |
|---|---|---|---|
| InnoDB | 36.9% | 48.6% | 47.3% |
| Server outside the engine | 63.1% | 51.4% | 52.7% |
| of which in the kernel | 35.0% | 18.5% | 20.2% |
| Samples | 23747 | 23810 | 22550 |

### Share of server CPU by owner, InnoDB, sysbench's tests

| Test | InnoDB | Engine, all of it | Server's kernel time | Samples |
|---|---|---|---|---|
| oltp_read_only | 37.4% | 37.4% | 26.8% | 23479 |
| select_random_points | 77.8% | 77.8% | 6.2% | 21284 |
| select_random_ranges | 47.2% | 47.2% | 17.7% | 35033 |

### What the server asked InnoDB for, one client thread

Share of server CPU, by the handler call InnoDB was entered through.

| Test | InnoDB, all | Estimating rows for the optimizer | Finding the first row of a lookup or range | Stepping to the next row | Changing a row | Committing: the log write and its sync | In its own threads | Everything else |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 36.9% | 0.0% | 34.3% | 0.0% | 0.0% | 0.3% | 0.6% | 1.7% |
| sum100 | 48.6% | 36.8% | 1.7% | 6.8% | 0.0% | 0.3% | 0.9% | 2.2% |
| range100 | 47.3% | 34.9% | 1.7% | 7.3% | 0.0% | 0.3% | 0.8% | 2.3% |
| oltp_read_only | 37.4% | 14.1% | 17.6% | 2.9% | 0.0% | 0.2% | 0.6% | 2.0% |
| select_random_points | 77.8% | 30.3% | 43.8% | 0.4% | 0.0% | 0.1% | 1.4% | 1.7% |
| select_random_ranges | 47.2% | 32.4% | 6.3% | 5.9% | 0.0% | 0.2% | 0.0% | 2.4% |

### Room against InnoDB, one client thread

InnoDB's share is of the server's CPU by the clock, the profile's user samples and kernel samples each scaled by its own; the times are whole-run means. Waiting on disk is the time off the CPU, and no more than the device's time in reads.

| Test | InnoDB's share of server CPU | Time per event | InnoDB CPU per event | Waiting on disk per event | InnoDB's part of it | Gain if that part were free | Gain if it were halved | What +10% takes away |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 36.5% | 112.2 µs | 24.7 µs | 25.1 µs | 44% | +80% | +29% | 20% of it |
| sum100 | 47.5% | 235.6 µs | 66.5 µs | 73.4 µs | 59% | +146% | +42% | 15% of it |
| range100 | 46.4% | 259.0 µs | 70.8 µs | 76.4 µs | 57% | +132% | +40% | 16% of it |
| oltp_read_only | 36.7% | 2.54 ms | 538.7 µs | 710.6 µs | 49% | +97% | +33% | 18% of it |
| select_random_points | 77.0% | 929.0 µs | 351.9 µs | 429.3 µs | 84% | +528% | +73% | 11% of it |
| select_random_ranges | 49.5% | 165.2 µs | 73.0 µs | 0.0 µs | 44% | +79% | +28% | 21% of it |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 155.3 µs | 32.1 µs | 37.1 µs | 22.1 µs | 63.9 µs | 52.2 µs | 0.84 | 13.4 | 778 |
| oltp_read_only | InnoDB | 196.3 µs | 50.5 µs | 42.7 µs | 25.2 µs | 77.9 µs | 57.7 µs | 1.01 | 16.2 | 785 |
| select_random_points | InnoDB | 1.45 ms | 314.6 µs | 248.7 µs | 45.5 µs | 836.6 µs | 856.6 µs | 13.68 | 218.8 | 785 |
| select_random_ranges | InnoDB | 149.4 µs | 136.9 µs | 2.5 µs | 7.8 µs | 2.2 µs | 0.0 µs | 0.00 | 0.0 | 785 |

### Share of server CPU by owner, InnoDB, 4 client threads

| Test | InnoDB | Engine, all of it | Server's kernel time | Samples |
|---|---|---|---|---|
| oltp_point_select | 37.2% | 37.2% | 33.1% | 77343 |
| oltp_read_only | 36.8% | 36.8% | 28.1% | 79165 |
| select_random_points | 77.3% | 77.3% | 7.8% | 54800 |
| select_random_ranges | 53.1% | 53.1% | 9.7% | 138415 |

### What the server asked InnoDB for, 4 client threads

| Test | InnoDB, all | Estimating rows for the optimizer | Finding the first row of a lookup or range | Stepping to the next row | Changing a row | Committing: the log write and its sync | In its own threads | Everything else |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 37.2% | 0.0% | 33.8% | 0.0% | 0.0% | 0.6% | 0.5% | 2.3% |
| oltp_read_only | 36.8% | 13.6% | 17.2% | 2.9% | 0.0% | 0.3% | 0.5% | 2.4% |
| select_random_points | 77.3% | 30.5% | 43.2% | 0.5% | 0.0% | 0.2% | 1.1% | 1.7% |
| select_random_ranges | 53.1% | 33.7% | 9.2% | 7.1% | 0.0% | 0.4% | 0.0% | 2.8% |

### Room against InnoDB, 4 client threads

| Test | InnoDB's share of server CPU | Time per event | InnoDB CPU per event | Waiting on disk per event | InnoDB's part of it | Gain if that part were free | Gain if it were halved | What +10% takes away |
|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 36.8% | 155.3 µs | 25.5 µs | 52.2 µs | 50% | +100% | +33% | 18% of it |
| oltp_read_only | 36.1% | 3.14 ms | 538.4 µs | 922.4 µs | 46% | +87% | +30% | 20% of it |
| select_random_points | 75.0% | 1.45 ms | 422.5 µs | 836.6 µs | 87% | +676% | +77% | 10% of it |
| select_random_ranges | 57.7% | 149.4 µs | 80.5 µs | 0.0 µs | 54% | +117% | +37% | 17% of it |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps |
|---|---|---|
| oltp_point_select | 1 | 10024 (8876) |
| oltp_point_select | 4 | 29782 (25312) |
| sum100 | 1 | 4994 (4179) |
| range100 | 1 | 4741 (3841) |
| oltp_read_only | 1 | 442 (391) |
| oltp_read_only | 4 | 1342 (1273) |
| select_random_points | 1 | 1178 (1076) |
| select_random_points | 4 | 2957 (2775) |
| select_random_ranges | 1 | 6649 (6072) |
| select_random_ranges | 4 | 29445 (26869) |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 10024 | 1 | 58.1 µs | 0.84 | 0.0 | 0.31 |  | 763 |
| oltp_point_select | 4 | InnoDB | 29782 | 1 | 60.9 µs | 0.84 | 0.0 | 0.51 |  | 778 |
| sum100 | 1 | InnoDB | 4994 | 1 | 117.2 µs | 1.98 | 0.0 | 0.66 |  | 763 |
| range100 | 1 | InnoDB | 4741 | 1 | 131.9 µs | 1.98 | 0.0 | 0.71 |  | 763 |
| oltp_read_only | 1 | InnoDB | 442 | 16 | 1.25 ms | 16.23 | 0.0 | 4.91 |  | 778 |
| oltp_read_only | 4 | InnoDB | 1342 | 16 | 1.37 ms | 16.21 | 0.0 | 5.67 |  | 785 |
| select_random_points | 1 | InnoDB | 1178 | 1 | 419.1 µs | 14.08 | 0.0 | 1.98 |  | 785 |
| select_random_points | 4 | InnoDB | 2957 | 1 | 514.8 µs | 13.68 | 0.0 | 3.16 |  | 785 |
| select_random_ranges | 1 | InnoDB | 6649 | 1 | 133.2 µs | 0.00 | 0.0 | 0.32 |  | 785 |
| select_random_ranges | 4 | InnoDB | 29445 | 1 | 127.4 µs | 0.00 | 0.0 | 0.29 |  | 785 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3653 | 239 | 1.27 |  | 185 | 0 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261218T081258Z-8e68205.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.54–9.88 | 60–25747 |
| limit/20261218T092607Z-8e68205.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.15–11.07 | 50–70 |

