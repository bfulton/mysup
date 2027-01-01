# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m5-binlog/` by `python3 -m mysupbench report --runs runs/m5-binlog --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit 3 GiB, REPEATABLE-READ.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query |
|---|
| Point select by primary key |
| SUM over a 100-row range |
| Return a 100-row range |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | InnoDB, binary log tps | against InnoDB | InnoDB, binary log inside InnoDB tps | against InnoDB, binary log | MySup, binary log tps | against InnoDB, binary log | MySup, binary log inside MySup tps | against InnoDB, binary log inside InnoDB |
|---|---|---|---|---|---|---|---|---|---|---|

### Against InnoDB and InnoDB, binary log and InnoDB, binary log inside InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | +49% | +53% | +45% | +49% |
| oltp_write_only | 1 | MySup, binary log | +6% | +5% | +8% | +6% |
| oltp_write_only | 1 | MySup, binary log inside MySup | +4% | +4% | +5% | +4% |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | +46% | +49% | +44% | +45% |
| oltp_write_only | 4 | MySup, binary log | +2% | +3% | +0% | +2% |
| oltp_write_only | 4 | MySup, binary log inside MySup | +1% | +0% | +2% | +1% |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | +15% | +14% | +14% | +15% |
| oltp_read_write | 1 | MySup, binary log | +2% | +1% | +3% | +2% |
| oltp_read_write | 1 | MySup, binary log inside MySup | +3% | +2% | +4% | +5% |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | +31% | +33% | +29% | +29% |
| oltp_read_write | 4 | MySup, binary log | -0% | +1% | -1% | -0% |
| oltp_read_write | 4 | MySup, binary log inside MySup | -3% | -7% | +2% | -3% |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | +103% | +93% | +122% | +93% |
| oltp_update_index | 1 | MySup, binary log | +11% | +10% | +16% | +8% |
| oltp_update_index | 1 | MySup, binary log inside MySup | +13% | +12% | +9% | +19% |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | +94% | +96% | +96% | +89% |
| oltp_update_index | 4 | MySup, binary log | -1% | +1% | -3% | -1% |
| oltp_update_index | 4 | MySup, binary log inside MySup | +0% | +2% | -3% | +1% |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | +118% | +123% | +112% | +117% |
| oltp_update_non_index | 1 | MySup, binary log | +1% | +1% | -0% | +3% |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | -5% | -8% | -7% | +1% |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | +123% | +126% | +130% | +114% |
| oltp_update_non_index | 4 | MySup, binary log | -3% | -2% | -2% | -4% |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | -13% | -15% | -18% | -5% |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | +115% | +125% | +113% | +108% |
| oltp_insert | 1 | MySup, binary log | -7% | -11% | -7% | -3% |
| oltp_insert | 1 | MySup, binary log inside MySup | -6% | -9% | -6% | -3% |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | +107% | +109% | +100% | +112% |
| oltp_insert | 4 | MySup, binary log | -9% | -10% | -7% | -8% |
| oltp_insert | 4 | MySup, binary log inside MySup | -11% | -9% | -10% | -13% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup, binary log inside MySup tps | InnoDB, binary log tps | MySup, binary log tps | InnoDB, binary log inside InnoDB tps | MySup, binary log inside MySup against InnoDB, binary log | MySup, binary log inside MySup against MySup, binary log | MySup, binary log inside MySup against InnoDB, binary log inside InnoDB | MySup, binary log against InnoDB, binary log |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | 30 | 1632 | 1048 | 1115 | 1567 | +55.4% [+50.3%, +60.6%] | +46.2% [+39.7%, +52.9%] | +4.0% [+0.0%, +8.2%] | +6.3% [+2.7%, +10.1%] |
| oltp_write_only | 4 | 30 | 4861 | 3296 | 3350 | 4813 | +47.4% [+44.0%, +50.8%] | +45.1% [+41.7%, +48.6%] | +0.9% [-1.5%, +3.4%] | +1.6% [-0.7%, +4.0%] |
| oltp_read_write | 1 | 30 | 556 | 469 | 480 | 537 | +18.4% [+16.0%, +21.0%] | +15.9% [+13.5%, +18.3%] | +3.4% [+1.7%, +5.1%] | +2.2% [+0.5%, +4.0%] |
| oltp_read_write | 4 | 30 | 1743 | 1371 | 1370 | 1790 | +26.8% [+23.2%, +30.5%] | +27.0% [+23.2%, +30.8%] | -2.4% [-6.4%, +1.8%] | -0.1% [-1.4%, +1.2%] |
| oltp_update_index | 1 | 30 | 5662 | 2463 | 2739 | 5001 | +128.6% [+115.6%, +142.4%] | +105.8% [+94.7%, +117.5%] | +13.4% [+8.3%, +18.8%] | +11.1% [+5.4%, +17.1%] |
| oltp_update_index | 4 | 30 | 11141 | 5740 | 5664 | 11136 | +93.8% [+85.6%, +102.3%] | +96.1% [+85.6%, +107.2%] | -0.0% [-4.1%, +4.1%] | -1.2% [-4.5%, +2.2%] |
| oltp_update_non_index | 1 | 30 | 5309 | 2563 | 2598 | 5578 | +108.3% [+94.6%, +122.9%] | +103.9% [+92.9%, +115.6%] | -5.1% [-9.9%, -0.0%] | +2.1% [-3.7%, +8.3%] |
| oltp_update_non_index | 4 | 30 | 11901 | 6123 | 5960 | 13656 | +94.8% [+85.8%, +104.2%] | +99.9% [+92.1%, +108.0%] | -12.8% [-16.3%, -9.2%] | -2.6% [-7.7%, +2.8%] |
| oltp_insert | 1 | 30 | 5652 | 2800 | 2617 | 6012 | +101.3% [+92.3%, +110.8%] | +116.4% [+104.6%, +129.0%] | -6.4% [-10.7%, -1.9%] | -7.0% [-11.3%, -2.4%] |
| oltp_insert | 4 | 30 | 12296 | 6687 | 6108 | 13825 | +83.4% [+77.3%, +89.7%] | +101.2% [+92.8%, +109.9%] | -11.2% [-14.6%, -7.7%] | -8.9% [-11.8%, -5.8%] |

The 99th percentile of a transaction's time in each of those runs, in the same way; lower is better:

| Test | Threads | Rounds | MySup, binary log inside MySup p99 ms | InnoDB, binary log p99 ms | MySup, binary log p99 ms | InnoDB, binary log inside InnoDB p99 ms | MySup, binary log inside MySup against InnoDB, binary log | MySup, binary log inside MySup against MySup, binary log | MySup, binary log inside MySup against InnoDB, binary log inside InnoDB | MySup, binary log against InnoDB, binary log |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | 30 | 1.48 | 2.17 | 2.03 | 1.54 | -32.1% [-36.1%, -27.9%] | -27.6% [-32.2%, -22.8%] | -4.1% [-10.4%, +2.6%] | -6.2% [-11.4%, -0.6%] |
| oltp_write_only | 4 | 30 | 2.17 | 2.72 | 2.75 | 1.77 | -21.1% [-26.6%, -15.2%] | -21.0% [-26.0%, -15.6%] | +20.6% [+12.4%, +29.4%] | -0.2% [-8.3%, +8.5%] |
| oltp_read_write | 1 | 30 | 2.89 | 3.20 | 3.32 | 2.87 | -10.2% [-14.2%, -6.1%] | -13.5% [-17.9%, -8.7%] | +0.9% [-4.5%, +6.5%] | +3.7% [-0.6%, +8.2%] |
| oltp_read_write | 4 | 30 | 4.29 | 4.87 | 4.85 | 4.28 | -12.8% [-18.3%, -6.8%] | -12.4% [-17.4%, -7.1%] | -0.7% [-6.7%, +5.7%] | -0.4% [-3.9%, +3.2%] |
| oltp_update_index | 1 | 30 | 0.61 | 1.12 | 1.08 | 0.63 | -46.8% [-52.2%, -40.7%] | -44.6% [-49.7%, -38.9%] | -5.5% [-12.4%, +2.0%] | -4.0% [-11.5%, +4.0%] |
| oltp_update_index | 4 | 30 | 1.35 | 2.08 | 2.16 | 1.18 | -36.0% [-41.5%, -30.1%] | -38.6% [-45.0%, -31.5%] | +12.3% [+3.9%, +21.3%] | +4.2% [-3.1%, +12.1%] |
| oltp_update_non_index | 1 | 30 | 0.67 | 1.20 | 1.16 | 0.60 | -42.7% [-48.5%, -36.4%] | -41.8% [-47.1%, -36.0%] | +11.4% [+1.9%, +21.7%] | -1.6% [-9.0%, +6.5%] |
| oltp_update_non_index | 4 | 30 | 1.13 | 1.81 | 1.81 | 0.83 | -36.9% [-41.6%, -31.7%] | -37.0% [-41.0%, -32.8%] | +37.7% [+28.2%, +47.9%] | +0.3% [-8.9%, +10.3%] |
| oltp_insert | 1 | 30 | 0.61 | 1.03 | 1.14 | 0.54 | -41.6% [-46.4%, -36.4%] | -46.8% [-52.0%, -41.0%] | +11.6% [+3.5%, +20.3%] | +9.7% [+3.4%, +16.4%] |
| oltp_insert | 4 | 30 | 1.06 | 1.58 | 1.79 | 0.80 | -32.8% [-37.3%, -28.1%] | -39.7% [-45.0%, -33.9%] | +34.0% [+23.6%, +45.4%] | +11.4% [+3.6%, +19.8%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 159.0 µs | 45.6 µs | 42.7 µs | 26.0 µs | 44.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | MySup, binary log | 149.5 µs | 33.9 µs | 43.1 µs | 26.2 µs | 46.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 106.4 µs | 38.5 µs | 31.1 µs | 22.8 µs | 13.9 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 102.2 µs | 30.6 µs | 32.2 µs | 23.5 µs | 15.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | InnoDB, binary log | 202.3 µs | 44.3 µs | 42.7 µs | 26.6 µs | 88.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | MySup, binary log | 199.0 µs | 36.5 µs | 43.7 µs | 26.4 µs | 92.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 138.5 µs | 35.8 µs | 30.3 µs | 25.6 µs | 46.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 137.2 µs | 28.5 µs | 31.3 µs | 25.1 µs | 52.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | InnoDB, binary log | 106.5 µs | 42.7 µs | 30.8 µs | 22.5 µs | 10.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | MySup, binary log | 104.2 µs | 38.7 µs | 31.0 µs | 22.5 µs | 12.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 93.0 µs | 42.3 µs | 26.6 µs | 22.0 µs | 2.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 89.9 µs | 37.8 µs | 26.9 µs | 22.0 µs | 3.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | InnoDB, binary log | 145.8 µs | 41.9 µs | 30.8 µs | 27.4 µs | 45.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | MySup, binary log | 146.0 µs | 40.0 µs | 30.9 µs | 27.4 µs | 47.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 111.7 µs | 37.9 µs | 23.0 µs | 22.9 µs | 28.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 114.7 µs | 34.8 µs | 24.4 µs | 24.3 µs | 31.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | InnoDB, binary log | 406.0 µs | 110.6 µs | 105.2 µs | 32.4 µs | 157.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | MySup, binary log | 365.0 µs | 62.9 µs | 105.1 µs | 31.1 µs | 166.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 200.0 µs | 80.8 µs | 50.1 µs | 24.4 µs | 44.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 176.6 µs | 49.6 µs | 54.5 µs | 23.5 µs | 49.0 µs | 0.1 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | InnoDB, binary log | 696.8 µs | 147.8 µs | 119.7 µs | 36.1 µs | 393.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | MySup, binary log | 706.3 µs | 115.0 µs | 129.6 µs | 35.3 µs | 426.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 359.2 µs | 103.0 µs | 65.0 µs | 31.7 µs | 159.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 359.1 µs | 74.0 µs | 67.4 µs | 30.7 µs | 187.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | InnoDB, binary log | 390.2 µs | 69.1 µs | 105.3 µs | 32.9 µs | 182.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | MySup, binary log | 384.8 µs | 62.1 µs | 109.1 µs | 33.1 µs | 180.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 179.3 µs | 49.2 µs | 50.5 µs | 24.1 µs | 55.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 188.4 µs | 50.4 µs | 56.0 µs | 24.9 µs | 57.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | InnoDB, binary log | 653.3 µs | 108.7 µs | 114.7 µs | 35.7 µs | 394.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | MySup, binary log | 671.1 µs | 105.5 µs | 123.8 µs | 35.2 µs | 406.6 µs | 0.6 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 292.9 µs | 66.9 µs | 58.5 µs | 30.1 µs | 137.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 336.1 µs | 69.0 µs | 64.3 µs | 30.7 µs | 172.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | InnoDB, binary log | 357.1 µs | 59.6 µs | 101.7 µs | 34.2 µs | 161.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | MySup, binary log | 382.1 µs | 64.8 µs | 108.0 µs | 36.1 µs | 173.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 166.3 µs | 46.7 µs | 47.6 µs | 25.1 µs | 47.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | MySup, binary log inside MySup | 176.9 µs | 47.2 µs | 53.5 µs | 25.9 µs | 50.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | InnoDB, binary log | 598.2 µs | 93.0 µs | 108.4 µs | 37.3 µs | 359.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | MySup, binary log | 654.9 µs | 98.0 µs | 122.8 µs | 37.6 µs | 396.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 289.3 µs | 63.1 µs | 57.1 µs | 31.9 µs | 137.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | MySup, binary log inside MySup | 325.3 µs | 64.9 µs | 62.2 µs | 32.3 µs | 165.9 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup, binary log | 1 | oltp_write_only | 1 | 1167 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_write_only | 4 | 3383 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_read_write | 1 | 456 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_read_write | 4 | 1350 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_update_index | 1 | 2804 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_update_index | 4 | 5709 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_update_non_index | 1 | 2827 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_update_non_index | 4 | 6358 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_insert | 1 | 2143 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 1 | oltp_insert | 4 | 5379 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_write_only | 1 | 1112 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_write_only | 4 | 3227 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_read_write | 1 | 488 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_read_write | 4 | 1362 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_update_index | 1 | 2947 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_update_index | 4 | 6133 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_update_non_index | 1 | 2637 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_update_non_index | 4 | 5848 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_insert | 1 | 2763 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 2 | oltp_insert | 4 | 6596 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_write_only | 1 | 1065 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_write_only | 4 | 3439 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_read_write | 1 | 496 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_read_write | 4 | 1397 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_update_index | 1 | 2467 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_update_index | 4 | 5149 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_update_non_index | 1 | 2331 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_update_non_index | 4 | 5673 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_insert | 1 | 2946 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log | 3 | oltp_insert | 4 | 6348 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_write_only | 1 | 1775 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_write_only | 4 | 4888 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_read_write | 1 | 524 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_read_write | 4 | 1649 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_index | 1 | 5528 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_index | 4 | 11382 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_non_index | 1 | 5751 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_non_index | 4 | 12450 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_insert | 1 | 4953 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_insert | 4 | 11378 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_write_only | 1 | 1568 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_write_only | 4 | 4705 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_read_write | 1 | 561 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_read_write | 4 | 1821 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_index | 1 | 6176 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_index | 4 | 12111 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_non_index | 1 | 5220 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_non_index | 4 | 11270 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_insert | 1 | 5937 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_insert | 4 | 12789 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_write_only | 1 | 1551 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_write_only | 4 | 4989 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_read_write | 1 | 583 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_read_write | 4 | 1760 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_update_index | 1 | 5281 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_update_index | 4 | 9929 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_update_non_index | 1 | 4955 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_update_non_index | 4 | 11984 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_insert | 1 | 6067 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 3 | oltp_insert | 4 | 12721 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 1048 | 953.9 µs | 529.9 µs | 156.1 µs | 267.9 µs | 0.00 | 20.6 | 3.77 | 0.08, 0.09, 0.09 | 147, 159, 163 | 0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 1567 | 638.3 µs | 417.8 µs | 137.1 µs | 83.4 µs | 0.00 | 9.9 | 1.16 | 0.11, 0.13, 0.12 | 127, 141, 144 | 0 |
| oltp_write_only | 1 | MySup, binary log | 1115 | 896.9 µs | 461.9 µs | 157.0 µs | 278.0 µs | 0.00 | 22.5 | 3.76 | 0.09, 0.08, 0.09 | 147, 160, 165 | 0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 1632 | 612.9 µs | 376.7 µs | 141.2 µs | 94.9 µs | 0.00 | 16.9 | 1.17 | 0.13, 0.14, 0.14 | 130, 146, 150 | 0 |
| oltp_write_only | 4 | InnoDB, binary log | 3296 | 1.21 ms | 522.3 µs | 159.7 µs | 531.8 µs | 0.00 | 18.8 | 3.16 | 0.09, 0.09, 0.08 | 158, 163, 159 | 0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 4812 | 831.2 µs | 396.8 µs | 153.5 µs | 280.8 µs | 0.00 | 9.3 | 0.94 | 0.10, 0.11, 0.10 | 151, 158, 152 | 0 |
| oltp_write_only | 4 | MySup, binary log | 3350 | 1.19 ms | 480.7 µs | 158.6 µs | 554.8 µs | 0.00 | 21.8 | 3.15 | 0.09, 0.09, 0.08 | 155, 163, 158 | 0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 4861 | 822.9 µs | 359.2 µs | 150.6 µs | 313.1 µs | 0.00 | 16.7 | 0.92 | 0.13, 0.11, 0.13 | 150, 153, 149 | 0 |
| oltp_read_write | 1 | InnoDB, binary log | 469 | 2.13 ms | 1.47 ms | 450.5 µs | 211.4 µs | 0.00 | 23.0 | 4.06 | 0.09, 0.09, 0.09 | 467, 443, 442 | 0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 537 | 1.86 ms | 1.38 ms | 439.4 µs | 42.2 µs | 0.00 | 12.8 | 1.47 | 0.14, 0.13, 0.12 | 447, 437, 434 | 0 |
| oltp_read_write | 1 | MySup, binary log | 480 | 2.08 ms | 1.39 ms | 450.8 µs | 240.3 µs | 0.00 | 24.1 | 4.06 | 0.10, 0.09, 0.09 | 469, 445, 440 | 0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 556 | 1.80 ms | 1.29 ms | 439.7 µs | 63.7 µs | 0.00 | 16.4 | 1.47 | 0.15, 0.14, 0.12 | 457, 436, 428 | 0 |
| oltp_read_write | 4 | InnoDB, binary log | 1371 | 2.92 ms | 1.45 ms | 547.2 µs | 916.4 µs | 0.00 | 19.6 | 3.56 | 0.08, 0.08, 0.08 | 556, 547, 540 | 6 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 1790 | 2.23 ms | 1.22 ms | 457.9 µs | 559.5 µs | 0.00 | 9.3 | 1.10 | 0.10, 0.11, 0.10 | 455, 461, 458 | 6 |
| oltp_read_write | 4 | MySup, binary log | 1370 | 2.92 ms | 1.42 ms | 548.3 µs | 953.8 µs | 0.00 | 21.8 | 3.56 | 0.09, 0.08, 0.08 | 554, 550, 541 | 7 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 1743 | 2.29 ms | 1.19 ms | 485.8 µs | 623.7 µs | 0.00 | 16.7 | 1.11 | 0.12, 0.11, 0.12 | 515, 465, 480 | 5 |
| oltp_update_index | 1 | InnoDB, binary log | 2463 | 406.0 µs | 215.8 µs | 32.4 µs | 157.8 µs | 0.00 | 17.8 | 3.25 | 0.06, 0.06, 0.07 | 30.8, 31.2, 35.5 | 0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 5001 | 200.0 µs | 130.9 µs | 24.4 µs | 44.7 µs | 0.00 | 7.6 | 1.05 | 0.08, 0.06, 0.09 | 24.2, 22.4, 27.1 | 0 |
| oltp_update_index | 1 | MySup, binary log | 2739 | 365.0 µs | 168.0 µs | 31.1 µs | 166.0 µs | 0.00 | 15.7 | 3.24 | 0.06, 0.06, 0.07 | 29.7, 29.5, 34.5 | 0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 5662 | 176.6 µs | 104.1 µs | 23.5 µs | 49.0 µs | 0.00 | 8.7 | 1.05 | 0.08, 0.07, 0.08 | 23.3, 22.2, 25.3 | 0 |
| oltp_update_index | 4 | InnoDB, binary log | 5740 | 696.8 µs | 267.6 µs | 36.1 µs | 393.2 µs | 0.00 | 13.0 | 2.40 | 0.07, 0.07, 0.09 | 36.3, 33.4, 39.1 | 0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 11136 | 359.2 µs | 168.0 µs | 31.7 µs | 159.5 µs | 0.00 | 5.5 | 0.70 | 0.08, 0.08, 0.10 | 31.5, 29.7, 34.4 | 0 |
| oltp_update_index | 4 | MySup, binary log | 5664 | 706.3 µs | 244.6 µs | 35.3 µs | 426.4 µs | 0.00 | 13.8 | 2.49 | 0.08, 0.07, 0.08 | 35.3, 33.1, 38 | 0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 11140 | 359.1 µs | 141.4 µs | 30.7 µs | 187.0 µs | 0.00 | 7.5 | 0.65 | 0.11, 0.10, 0.11 | 30.4, 29, 33 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log | 2563 | 390.2 µs | 174.4 µs | 32.9 µs | 182.8 µs | 0.00 | 14.3 | 3.27 | 0.06, 0.06, 0.07 | 29.5, 33.1, 36.9 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 5578 | 179.3 µs | 99.7 µs | 24.1 µs | 55.4 µs | 0.00 | 5.6 | 1.05 | 0.06, 0.07, 0.08 | 22.1, 23.8, 27.1 | 0 |
| oltp_update_non_index | 1 | MySup, binary log | 2598 | 384.8 µs | 171.2 µs | 33.1 µs | 180.6 µs | 0.00 | 15.7 | 3.28 | 0.06, 0.06, 0.07 | 30.1, 33.3, 36.4 | 0 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 5309 | 188.4 µs | 106.4 µs | 24.9 µs | 57.0 µs | 0.00 | 8.9 | 1.05 | 0.07, 0.08, 0.09 | 23.4, 24.8, 26.8 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log | 6123 | 653.3 µs | 223.4 µs | 35.7 µs | 394.2 µs | 0.00 | 10.6 | 2.36 | 0.07, 0.07, 0.07 | 34, 36.2, 37.1 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 13656 | 292.9 µs | 125.3 µs | 30.1 µs | 137.5 µs | 0.00 | 4.0 | 0.68 | 0.06, 0.07, 0.07 | 29, 30, 31.4 | 0 |
| oltp_update_non_index | 4 | MySup, binary log | 5961 | 671.1 µs | 229.3 µs | 35.2 µs | 406.6 µs | 0.00 | 12.3 | 2.46 | 0.07, 0.07, 0.07 | 33.5, 35.4, 37 | 0 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 11901 | 336.1 µs | 133.3 µs | 30.7 µs | 172.1 µs | 0.00 | 6.8 | 0.64 | 0.08, 0.09, 0.08 | 29.5, 31.5, 31 | 0 |
| oltp_insert | 1 | InnoDB, binary log | 2800 | 357.1 µs | 161.3 µs | 34.2 µs | 161.7 µs | 0.00 | 14.0 | 3.24 | 0.07, 0.06, 0.06 | 38.7, 32.8, 31.8 | 0 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 6012 | 166.3 µs | 94.2 µs | 25.1 µs | 47.0 µs | 0.00 | 5.2 | 1.04 | 0.07, 0.06, 0.06 | 27.2, 24, 24.3 | 0 |
| oltp_insert | 1 | MySup, binary log | 2617 | 382.1 µs | 172.8 µs | 36.1 µs | 173.1 µs | 0.00 | 15.7 | 3.25 | 0.08, 0.06, 0.06 | 42.1, 35.4, 32.5 | 0 |
| oltp_insert | 1 | MySup, binary log inside MySup | 5652 | 176.9 µs | 100.7 µs | 25.9 µs | 50.3 µs | 0.00 | 8.0 | 1.05 | 0.08, 0.07, 0.07 | 28.8, 24.7, 24.7 | 0 |
| oltp_insert | 4 | InnoDB, binary log | 6687 | 598.2 µs | 201.4 µs | 37.3 µs | 359.5 µs | 0.00 | 10.4 | 2.33 | 0.07, 0.06, 0.07 | 41.1, 35.9, 35.4 | 0 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 13825 | 289.3 µs | 120.3 µs | 31.9 µs | 137.2 µs | 0.00 | 4.1 | 0.67 | 0.08, 0.07, 0.07 | 34.5, 31.2, 30.2 | 0 |
| oltp_insert | 4 | MySup, binary log | 6108 | 654.9 µs | 220.8 µs | 37.6 µs | 396.5 µs | 0.00 | 13.1 | 2.46 | 0.07, 0.07, 0.07 | 41.9, 35.9, 35.7 | 0 |
| oltp_insert | 4 | MySup, binary log inside MySup | 12296 | 325.3 µs | 127.1 µs | 32.3 µs | 165.9 µs | 0.00 | 6.0 | 0.63 | 0.08, 0.07, 0.08 | 34.1, 31.8, 31.2 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 1048 | 6 | 529.9 µs | 0.00 | 20.6 | 2.11 | 10.3% | 514 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 1567 | 6 | 417.8 µs | 0.00 | 9.9 | 1.50 | 13.6% | 535 |
| oltp_write_only | 1 | MySup, binary log | 1115 | 6 | 461.9 µs | 0.00 | 22.5 | 1.96 | 9.2% | 555 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 1632 | 6 | 376.7 µs | 0.00 | 16.9 | 1.46 | 14.3% | 715 |
| oltp_write_only | 4 | InnoDB, binary log | 3296 | 6 | 522.3 µs | 0.00 | 18.8 | 2.71 | 5.1% | 744 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 4812 | 6 | 396.8 µs | 0.00 | 9.3 | 1.75 | 5.9% | 851 |
| oltp_write_only | 4 | MySup, binary log | 3350 | 6 | 480.7 µs | 0.00 | 21.8 | 2.63 | 6.3% | 855 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 4861 | 6 | 359.2 µs | 0.00 | 16.7 | 2.03 | 5.8% | 997 |
| oltp_read_write | 1 | InnoDB, binary log | 469 | 20 | 1.47 ms | 0.00 | 23.0 | 3.10 | 7.3% | 452 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 537 | 20 | 1.38 ms | 0.00 | 12.8 | 2.69 | 8.2% | 433 |
| oltp_read_write | 1 | MySup, binary log | 480 | 20 | 1.39 ms | 0.00 | 24.1 | 3.19 | 8.2% | 501 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 556 | 20 | 1.29 ms | 0.00 | 16.4 | 2.73 | 10.5% | 509 |
| oltp_read_write | 4 | InnoDB, binary log | 1371 | 20 | 1.45 ms | 0.00 | 19.6 | 4.82 | 4.3% | 562 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 1790 | 20 | 1.22 ms | 0.00 | 9.3 | 4.29 | 2.0% | 584 |
| oltp_read_write | 4 | MySup, binary log | 1370 | 20 | 1.42 ms | 0.00 | 21.8 | 4.82 | 3.4% | 642 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 1743 | 20 | 1.19 ms | 0.00 | 16.7 | 4.10 | 9.8% | 695 |
| oltp_update_index | 1 | InnoDB, binary log | 2463 | 1 | 215.8 µs | 0.00 | 17.8 | 1.08 | 10.4% | 481 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 5001 | 1 | 130.9 µs | 0.00 | 7.6 | 0.62 | 25.0% | 528 |
| oltp_update_index | 1 | MySup, binary log | 2739 | 1 | 168.0 µs | 0.00 | 15.7 | 1.05 | 17.1% | 524 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 5662 | 1 | 104.1 µs | 0.00 | 8.7 | 0.59 | 16.2% | 684 |
| oltp_update_index | 4 | InnoDB, binary log | 5740 | 1 | 267.6 µs | 0.00 | 13.0 | 2.00 | 20.1% | 610 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 11136 | 1 | 168.0 µs | 0.00 | 5.5 | 1.05 | 23.2% | 737 |
| oltp_update_index | 4 | MySup, binary log | 5664 | 1 | 244.6 µs | 0.00 | 13.8 | 2.01 | 17.2% | 748 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 11140 | 1 | 141.4 µs | 0.00 | 7.5 | 1.21 | 19.2% | 969 |
| oltp_update_non_index | 1 | InnoDB, binary log | 2563 | 1 | 174.4 µs | 0.00 | 14.3 | 1.11 | 20.2% | 481 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 5578 | 1 | 99.7 µs | 0.00 | 5.6 | 0.60 | 23.8% | 557 |
| oltp_update_non_index | 1 | MySup, binary log | 2598 | 1 | 171.2 µs | 0.00 | 15.7 | 1.08 | 18.8% | 522 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 5309 | 1 | 106.4 µs | 0.00 | 8.9 | 0.64 | 15.3% | 849 |
| oltp_update_non_index | 4 | InnoDB, binary log | 6123 | 1 | 223.4 µs | 0.00 | 10.6 | 1.69 | 9.2% | 625 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 13656 | 1 | 125.3 µs | 0.00 | 4.0 | 0.80 | 14.3% | 838 |
| oltp_update_non_index | 4 | MySup, binary log | 5961 | 1 | 229.3 µs | 0.00 | 12.3 | 1.83 | 11.7% | 718 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 11901 | 1 | 133.3 µs | 0.00 | 6.8 | 1.12 | 9.8% | 961 |
| oltp_insert | 1 | InnoDB, binary log | 2800 | 1 | 161.3 µs | 0.00 | 14.0 | 0.94 | 20.4% | 510 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 6012 | 1 | 94.2 µs | 0.00 | 5.2 | 0.53 | 13.7% | 596 |
| oltp_insert | 1 | MySup, binary log | 2617 | 1 | 172.8 µs | 0.00 | 15.7 | 1.08 | 29.0% | 515 |
| oltp_insert | 1 | MySup, binary log inside MySup | 5652 | 1 | 100.7 µs | 0.00 | 8.0 | 0.56 | 18.8% | 764 |
| oltp_insert | 4 | InnoDB, binary log | 6687 | 1 | 201.4 µs | 0.00 | 10.4 | 1.59 | 16.2% | 687 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 13825 | 1 | 120.3 µs | 0.00 | 4.1 | 0.80 | 15.1% | 898 |
| oltp_insert | 4 | MySup, binary log | 6108 | 1 | 220.8 µs | 0.00 | 13.1 | 1.81 | 19.2% | 756 |
| oltp_insert | 4 | MySup, binary log inside MySup | 12296 | 1 | 127.1 µs | 0.00 | 6.0 | 1.09 | 11.1% | 1010 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB, binary log | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| InnoDB, binary log inside InnoDB | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| MySup, binary log | 301 | 315 | 1.68 |  | 8 | 0 | the C library's |
| MySup, binary log inside MySup | 301 | 315 | 1.68 |  | 8 | 0 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20270101T210838Z-913648a.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 10.25–11.87 | 73–93 |

