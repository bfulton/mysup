# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m5-binlog/` by `python3 -m mysupbench report --runs runs/m5-binlog --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit 3 GiB, REPEATABLE-READ.

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB, binary log tps | InnoDB, binary log inside InnoDB tps | against InnoDB, binary log | MySup, binary log tps | against InnoDB, binary log | MySup, binary log inside MySup tps | against InnoDB, binary log inside InnoDB |
|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | 1048 (1043) | 1567 (1605) | +49% | 1115 (1141) | +6% | 1632 (1639) | +4% |
| oltp_write_only | 4 | 3296 (3292) | 4812 (4864) | +46% | 3350 (3396) | +2% | 4861 (4946) | +1% |
| oltp_read_write | 1 | 469 (472) | 537 (540) | +15% | 480 (486) | +2% | 556 (559) | +3% |
| oltp_read_write | 4 | 1371 (1370) | 1790 (1698) | +31% | 1370 (1375) | -0% | 1743 (1714) | -3% |
| oltp_update_index | 1 | 2463 (2400) | 5001 (4963) | +103% | 2739 (2797) | +11% | 5662 (5796) | +13% |
| oltp_update_index | 4 | 5740 (5738) | 11136 (11295) | +94% | 5664 (5772) | -1% | 11140 (11099) | +0% |
| oltp_update_non_index | 1 | 2563 (2691) | 5578 (5711) | +118% | 2598 (2627) | +1% | 5309 (5632) | -5% |
| oltp_update_non_index | 4 | 6123 (6235) | 13656 (13873) | +123% | 5961 (6060) | -3% | 11901 (11851) | -13% |
| oltp_insert | 1 | 2800 (2842) | 6012 (6286) | +115% | 2617 (2540) | -7% | 5652 (5967) | -6% |
| oltp_insert | 4 | 6687 (6589) | 13825 (13868) | +107% | 6108 (5912) | -9% | 12296 (12050) | -11% |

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

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB, REPEATABLE-READ.

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB, binary log tps | InnoDB, binary log inside InnoDB tps | against InnoDB, binary log | MySup, binary log tps | against InnoDB, binary log | MySup, binary log inside MySup tps | against InnoDB, binary log inside InnoDB |
|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | 773 (774) | 1095 (1119) | +42% | 891 (893) | +15% | 1329 (1353) | +21% |
| oltp_write_only | 4 | 2048 (2055) | 2378 (2360) | +16% | 2840 (2894) | +39% | 3586 (3710) | +51% |
| oltp_read_write | 1 | 239 (237) | 251 (249) | +5% | 272 (268) | +14% | 287 (288) | +14% |
| oltp_read_write | 4 | 748 (760) | 791 (803) | +6% | 871 (888) | +16% | 938 (953) | +19% |
| oltp_update_index | 1 | 1913 (1996) | 2826 (2870) | +48% | 2247 (2243) | +17% | 4003 (4032) | +42% |
| oltp_update_index | 4 | 4336 (4466) | 5466 (5171) | +26% | 6176 (6291) | +42% | 9298 (9537) | +70% |
| oltp_update_non_index | 1 | 2349 (2372) | 3824 (3849) | +63% | 2295 (2290) | -2% | 4253 (4320) | +11% |
| oltp_update_non_index | 4 | 5263 (5297) | 7983 (8418) | +52% | 5853 (5924) | +11% | 10269 (10367) | +29% |
| oltp_insert | 1 | 3179 (3227) | 6166 (6263) | +94% | 3024 (3074) | -5% | 5771 (6004) | -6% |
| oltp_insert | 4 | 7415 (7460) | 14842 (15159) | +100% | 6876 (7006) | -7% | 13114 (13329) | -12% |

### Against InnoDB and InnoDB, binary log and InnoDB, binary log inside InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | +42% | +73% | +35% | +25% |
| oltp_write_only | 1 | MySup, binary log | +15% | +21% | +26% | +2% |
| oltp_write_only | 1 | MySup, binary log inside MySup | +21% | +16% | +30% | +19% |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | +16% | -6% | +49% | +6% |
| oltp_write_only | 4 | MySup, binary log | +39% | +41% | +38% | +37% |
| oltp_write_only | 4 | MySup, binary log inside MySup | +51% | +94% | +16% | +61% |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | +5% | +11% | +18% | -11% |
| oltp_read_write | 1 | MySup, binary log | +14% | +10% | +20% | +12% |
| oltp_read_write | 1 | MySup, binary log inside MySup | +14% | +7% | +14% | +23% |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | +6% | +7% | +7% | +4% |
| oltp_read_write | 4 | MySup, binary log | +16% | +7% | +21% | +21% |
| oltp_read_write | 4 | MySup, binary log inside MySup | +19% | +10% | +20% | +26% |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | +48% | +50% | +36% | +59% |
| oltp_update_index | 1 | MySup, binary log | +17% | +25% | +6% | +24% |
| oltp_update_index | 1 | MySup, binary log inside MySup | +42% | +45% | +32% | +48% |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | +26% | +30% | +6% | +42% |
| oltp_update_index | 4 | MySup, binary log | +42% | +55% | +39% | +35% |
| oltp_update_index | 4 | MySup, binary log inside MySup | +70% | +67% | +99% | +52% |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | +63% | +70% | +60% | +58% |
| oltp_update_non_index | 1 | MySup, binary log | -2% | -6% | +6% | -6% |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | +11% | +13% | +21% | +0% |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | +52% | +53% | +24% | +81% |
| oltp_update_non_index | 4 | MySup, binary log | +11% | +19% | +4% | +12% |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | +29% | +24% | +65% | +6% |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | +94% | +76% | +90% | +123% |
| oltp_insert | 1 | MySup, binary log | -5% | -17% | -2% | +6% |
| oltp_insert | 1 | MySup, binary log inside MySup | -6% | -3% | -1% | -16% |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | +100% | +102% | +118% | +80% |
| oltp_insert | 4 | MySup, binary log | -7% | -9% | -7% | -6% |
| oltp_insert | 4 | MySup, binary log inside MySup | -12% | -19% | -14% | -1% |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup, binary log | 1 | oltp_write_only | 1 | 771 | 0.47 | 0.63 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 40.6 µs | 17.0 µs |
| MySup, binary log | 1 | oltp_write_only | 4 | 2922 | 0.51 | 0.60 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 34.9 µs | 17.2 µs |
| MySup, binary log | 1 | oltp_read_write | 1 | 267 | 0.79 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 15.3 µs |
| MySup, binary log | 1 | oltp_read_write | 4 | 783 | 0.84 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 46.7 µs | 16.7 µs |
| MySup, binary log | 1 | oltp_update_index | 1 | 1913 | 0.99 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 16.3 µs |
| MySup, binary log | 1 | oltp_update_index | 4 | 5984 | 1.04 | 1.43 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 28.5 µs | 14.8 µs |
| MySup, binary log | 1 | oltp_update_non_index | 1 | 2186 | 0.85 | 0.97 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 18.5 µs |
| MySup, binary log | 1 | oltp_update_non_index | 4 | 6152 | 0.86 | 0.93 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 37.5 µs | 18.8 µs |
| MySup, binary log | 1 | oltp_insert | 1 | 2912 | 0.01 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 15.9 µs | 1.3 µs |
| MySup, binary log | 1 | oltp_insert | 4 | 6842 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 8.4 µs | 2.5 µs |
| MySup, binary log | 2 | oltp_write_only | 1 | 994 | 0.47 | 0.62 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 15.6 µs |
| MySup, binary log | 2 | oltp_write_only | 4 | 2784 | 0.51 | 0.60 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 40.8 µs | 18.8 µs |
| MySup, binary log | 2 | oltp_read_write | 1 | 241 | 0.79 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 15.3 µs |
| MySup, binary log | 2 | oltp_read_write | 4 | 893 | 0.84 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 36.5 µs | 15.7 µs |
| MySup, binary log | 2 | oltp_update_index | 1 | 2289 | 0.98 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 14.2 µs |
| MySup, binary log | 2 | oltp_update_index | 4 | 6233 | 1.04 | 1.43 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 27.9 µs | 16.2 µs |
| MySup, binary log | 2 | oltp_update_non_index | 1 | 2412 | 0.85 | 0.97 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 40.0 µs | 18.1 µs |
| MySup, binary log | 2 | oltp_update_non_index | 4 | 5705 | 0.86 | 0.94 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 43.2 µs | 20.4 µs |
| MySup, binary log | 2 | oltp_insert | 1 | 3370 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 9.4 µs | 1.4 µs |
| MySup, binary log | 2 | oltp_insert | 4 | 6993 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 10.0 µs | 2.1 µs |
| MySup, binary log | 3 | oltp_write_only | 1 | 909 | 0.47 | 0.62 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 34.5 µs | 16.3 µs |
| MySup, binary log | 3 | oltp_write_only | 4 | 2813 | 0.51 | 0.60 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 34.5 µs | 17.7 µs |
| MySup, binary log | 3 | oltp_read_write | 1 | 307 | 0.79 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 14.3 µs |
| MySup, binary log | 3 | oltp_read_write | 4 | 936 | 0.85 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 33.1 µs | 15.0 µs |
| MySup, binary log | 3 | oltp_update_index | 1 | 2539 | 0.99 | 1.46 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 29.1 µs | 15.0 µs |
| MySup, binary log | 3 | oltp_update_index | 4 | 6313 | 1.05 | 1.43 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 31.9 µs | 15.5 µs |
| MySup, binary log | 3 | oltp_update_non_index | 1 | 2286 | 0.85 | 0.96 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 17.1 µs |
| MySup, binary log | 3 | oltp_update_non_index | 4 | 5702 | 0.86 | 0.93 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 17.5 µs |
| MySup, binary log | 3 | oltp_insert | 1 | 2788 | 0.01 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 18.5 µs | 1.3 µs |
| MySup, binary log | 3 | oltp_insert | 4 | 6792 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 10.8 µs | 2.2 µs |
| MySup, binary log inside MySup | 1 | oltp_write_only | 1 | 1281 | 0.51 | 0.62 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 35.9 µs | 16.7 µs |
| MySup, binary log inside MySup | 1 | oltp_write_only | 4 | 3772 | 0.52 | 0.59 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 32.8 µs | 18.8 µs |
| MySup, binary log inside MySup | 1 | oltp_read_write | 1 | 290 | 0.81 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 30.4 µs | 15.1 µs |
| MySup, binary log inside MySup | 1 | oltp_read_write | 4 | 864 | 0.87 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 31.7 µs | 16.3 µs |
| MySup, binary log inside MySup | 1 | oltp_update_index | 1 | 3337 | 1.05 | 1.45 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 33.3 µs | 13.5 µs |
| MySup, binary log inside MySup | 1 | oltp_update_index | 4 | 8432 | 1.09 | 1.41 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 17.6 µs |
| MySup, binary log inside MySup | 1 | oltp_update_non_index | 1 | 4501 | 0.88 | 0.95 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 37.4 µs | 17.3 µs |
| MySup, binary log inside MySup | 1 | oltp_update_non_index | 4 | 9796 | 0.91 | 0.90 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 47.5 µs | 20.2 µs |
| MySup, binary log inside MySup | 1 | oltp_insert | 1 | 5942 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 12.8 µs | 1.3 µs |
| MySup, binary log inside MySup | 1 | oltp_insert | 4 | 12294 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 1.9 µs |
| MySup, binary log inside MySup | 2 | oltp_write_only | 1 | 1388 | 0.51 | 0.62 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 25.5 µs | 15.2 µs |
| MySup, binary log inside MySup | 2 | oltp_write_only | 4 | 3464 | 0.53 | 0.59 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 39.9 µs | 18.7 µs |
| MySup, binary log inside MySup | 2 | oltp_read_write | 1 | 271 | 0.80 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 39.9 µs | 14.9 µs |
| MySup, binary log inside MySup | 2 | oltp_read_write | 4 | 938 | 0.87 | 0.67 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 16.7 µs |
| MySup, binary log inside MySup | 2 | oltp_update_index | 1 | 3855 | 1.06 | 1.45 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 13.9 µs |
| MySup, binary log inside MySup | 2 | oltp_update_index | 4 | 9436 | 1.09 | 1.40 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 16.2 µs |
| MySup, binary log inside MySup | 2 | oltp_update_non_index | 1 | 4404 | 0.88 | 0.95 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 35.9 µs | 16.6 µs |
| MySup, binary log inside MySup | 2 | oltp_update_non_index | 4 | 11247 | 0.91 | 0.89 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 44.2 µs | 19.4 µs |
| MySup, binary log inside MySup | 2 | oltp_insert | 1 | 6428 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 11.5 µs | 1.3 µs |
| MySup, binary log inside MySup | 2 | oltp_insert | 4 | 14047 | 0.02 | 1.06 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 6.7 µs | 1.7 µs |
| MySup, binary log inside MySup | 3 | oltp_write_only | 1 | 1320 | 0.51 | 0.62 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 36.1 µs | 15.6 µs |
| MySup, binary log inside MySup | 3 | oltp_write_only | 4 | 3521 | 0.53 | 0.59 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 19.7 µs |
| MySup, binary log inside MySup | 3 | oltp_read_write | 1 | 300 | 0.81 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 14.7 µs |
| MySup, binary log inside MySup | 3 | oltp_read_write | 4 | 1013 | 0.88 | 0.66 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 14.9 µs |
| MySup, binary log inside MySup | 3 | oltp_update_index | 1 | 4818 | 1.07 | 1.44 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 13.6 µs |
| MySup, binary log inside MySup | 3 | oltp_update_index | 4 | 10027 | 1.10 | 1.40 | 0.01 | COMPACT: compact | 0, 0, 0 | none | 31.8 µs | 16.1 µs |
| MySup, binary log inside MySup | 3 | oltp_update_non_index | 1 | 3853 | 0.87 | 0.95 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 17.0 µs |
| MySup, binary log inside MySup | 3 | oltp_update_non_index | 4 | 9765 | 0.91 | 0.90 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 45.9 µs | 19.3 µs |
| MySup, binary log inside MySup | 3 | oltp_insert | 1 | 4943 | 0.03 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 13.7 µs | 1.5 µs |
| MySup, binary log inside MySup | 3 | oltp_insert | 4 | 13000 | 0.02 | 1.05 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 5.3 µs | 1.6 µs |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 773 | 1.29 ms | 723.3 µs | 147.0 µs | 423.6 µs | 0.00 | 113.6 | 6.56 | 0.58, 0.56, 0.53 | 172, 143, 133 | 0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 1095 | 912.9 µs | 579.0 µs | 126.1 µs | 207.8 µs | 0.00 | 104.2 | 3.97 | 0.86, 0.90, 0.85 | 124, 126, 128 | 0 |
| oltp_write_only | 1 | MySup, binary log | 891 | 1.12 ms | 569.0 µs | 141.8 µs | 411.2 µs | 0.00 | 21.5 | 3.81 | 0.08, 0.06, 0.07 | 158, 130, 141 | 0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 1329 | 752.2 µs | 444.0 µs | 120.3 µs | 187.9 µs | 0.00 | 16.6 | 1.21 | 0.09, 0.08, 0.08 | 123, 113, 126 | 0 |
| oltp_write_only | 4 | InnoDB, binary log | 2048 | 1.95 ms | 714.5 µs | 155.6 µs | 1.08 ms | 0.00 | 107.8 | 6.07 | 1.20, 1.00, 0.95 | 146, 159, 162 | 0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 2378 | 1.68 ms | 597.9 µs | 148.4 µs | 935.7 µs | 0.00 | 100.9 | 3.70 | 3.60, 0.84, 2.36 | 139, 150, 154 | 0 |
| oltp_write_only | 4 | MySup, binary log | 2840 | 1.41 ms | 605.5 µs | 149.3 µs | 653.6 µs | 0.00 | 21.6 | 3.37 | 0.07, 0.07, 0.07 | 140, 152, 156 | 0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 3586 | 1.12 ms | 508.5 µs | 146.0 µs | 461.0 µs | 0.00 | 16.6 | 1.01 | 0.09, 0.09, 0.09 | 142, 153, 144 | 0 |
| oltp_read_write | 1 | InnoDB, binary log | 239 | 4.18 ms | 2.51 ms | 476.2 µs | 1.19 ms | 0.00 | 188.6 | 9.44 | 0.56, 0.60, 0.55 | 482, 571, 402 | 0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 251 | 3.98 ms | 2.42 ms | 482.1 µs | 1.09 ms | 0.00 | 179.8 | 6.91 | 0.73, 0.75, 0.76 | 458, 516, 477 | 0 |
| oltp_read_write | 1 | MySup, binary log | 272 | 3.68 ms | 2.12 ms | 471.8 µs | 1.09 ms | 0.00 | 23.2 | 4.38 | 0.08, 0.08, 0.07 | 481, 540, 411 | 0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 287 | 3.49 ms | 2.06 ms | 477.7 µs | 951.1 µs | 0.00 | 17.8 | 1.83 | 0.10, 0.09, 0.09 | 480, 516, 441 | 0 |
| oltp_read_write | 4 | InnoDB, binary log | 748 | 5.35 ms | 2.42 ms | 511.1 µs | 2.42 ms | 0.00 | 157.3 | 7.98 | 0.63, 0.60, 0.60 | 483, 542, 509 | 0 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 791 | 5.05 ms | 2.35 ms | 510.4 µs | 2.19 ms | 0.00 | 148.7 | 5.49 | 0.85, 0.85, 0.80 | 498, 513, 520 | 0 |
| oltp_read_write | 4 | MySup, binary log | 871 | 4.59 ms | 2.28 ms | 545.4 µs | 1.77 ms | 0.00 | 21.5 | 3.77 | 0.08, 0.07, 0.07 | 599, 537, 509 | 1 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 938 | 4.26 ms | 2.16 ms | 527.8 µs | 1.57 ms | 0.00 | 18.3 | 1.28 | 0.10, 0.09, 0.08 | 571, 530, 489 | 0 |
| oltp_update_index | 1 | InnoDB, binary log | 1913 | 522.8 µs | 332.4 µs | 28.7 µs | 161.7 µs | 0.00 | 55.6 | 4.20 | 0.33, 0.30, 0.31 | 38.3, 25.4, 25 | 0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 2826 | 353.8 µs | 269.3 µs | 26.6 µs | 58.0 µs | 0.00 | 46.9 | 2.03 | 0.58, 0.55, 0.54 | 32.9, 26.6, 22.1 | 0 |
| oltp_update_index | 1 | MySup, binary log | 2247 | 445.0 µs | 216.4 µs | 30.5 µs | 198.1 µs | 0.00 | 15.3 | 3.26 | 0.06, 0.05, 0.05 | 35.5, 30.7, 26.6 | 0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 4003 | 249.8 µs | 144.2 µs | 23.4 µs | 82.2 µs | 0.00 | 8.3 | 1.07 | 0.07, 0.06, 0.05 | 29.5, 24.3, 18.3 | 0 |
| oltp_update_index | 4 | InnoDB, binary log | 4336 | 922.4 µs | 389.1 µs | 33.0 µs | 500.3 µs | 0.00 | 51.3 | 3.56 | 0.42, 0.38, 0.37 | 35.7, 32.8, 31 | 0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 5466 | 731.8 µs | 306.7 µs | 31.0 µs | 394.1 µs | 0.00 | 44.0 | 1.78 | 1.51, 2.62, 0.76 | 33.5, 29.1, 30.4 | 0 |
| oltp_update_index | 4 | MySup, binary log | 6176 | 647.6 µs | 244.4 µs | 30.0 µs | 373.2 µs | 0.00 | 13.4 | 2.65 | 0.06, 0.06, 0.06 | 31.1, 29.8, 29.2 | 0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 9298 | 430.2 µs | 185.7 µs | 29.0 µs | 215.5 µs | 0.00 | 7.0 | 0.77 | 0.08, 0.07, 0.07 | 31.1, 28.8, 27.6 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log | 2349 | 425.6 µs | 204.1 µs | 28.8 µs | 192.8 µs | 0.00 | 41.9 | 4.09 | 0.28, 0.28, 0.27 | 30.3, 29.8, 26.4 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 3824 | 261.5 µs | 148.9 µs | 24.5 µs | 88.1 µs | 0.00 | 33.8 | 1.88 | 0.53, 0.57, 0.53 | 24, 26.1, 23.5 | 0 |
| oltp_update_non_index | 1 | MySup, binary log | 2295 | 435.8 µs | 205.5 µs | 32.1 µs | 198.2 µs | 0.00 | 15.5 | 3.29 | 0.06, 0.05, 0.05 | 34.6, 30.7, 31.1 | 0 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 4253 | 235.1 µs | 131.9 µs | 23.3 µs | 79.9 µs | 0.00 | 7.6 | 1.07 | 0.06, 0.06, 0.07 | 22.7, 22.5, 25.1 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log | 5263 | 760.0 µs | 263.8 µs | 34.0 µs | 462.3 µs | 0.00 | 39.6 | 3.47 | 0.37, 0.32, 0.32 | 32.8, 33, 36.2 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 7983 | 501.0 µs | 167.7 µs | 28.7 µs | 304.7 µs | 0.00 | 32.8 | 1.60 | 1.38, 1.65, 0.60 | 26.9, 29.5, 29.7 | 0 |
| oltp_update_non_index | 4 | MySup, binary log | 5853 | 683.4 µs | 249.7 µs | 32.1 µs | 401.6 µs | 0.00 | 12.9 | 2.62 | 0.06, 0.06, 0.06 | 30.5, 32.9, 33 | 0 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 10269 | 389.5 µs | 163.9 µs | 29.9 µs | 195.7 µs | 0.00 | 6.3 | 0.75 | 0.07, 0.06, 0.07 | 30.2, 28.5, 31.4 | 0 |
| oltp_insert | 1 | InnoDB, binary log | 3179 | 314.5 µs | 150.1 µs | 26.9 µs | 137.5 µs | 0.00 | 13.9 | 3.21 | 0.05, 0.05, 0.06 | 23.2, 25.5, 33.7 | 0 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 6166 | 162.2 µs | 93.1 µs | 22.6 µs | 46.6 µs | 0.00 | 5.7 | 1.05 | 0.07, 0.07, 0.07 | 21.4, 21.8, 24.6 | 0 |
| oltp_insert | 1 | MySup, binary log | 3024 | 330.7 µs | 157.4 µs | 27.8 µs | 145.5 µs | 0.00 | 15.8 | 3.24 | 0.06, 0.05, 0.06 | 27.3, 24.9, 31.8 | 0 |
| oltp_insert | 1 | MySup, binary log inside MySup | 5771 | 173.3 µs | 101.1 µs | 23.3 µs | 48.8 µs | 0.00 | 7.7 | 1.05 | 0.07, 0.06, 0.08 | 22.3, 22, 26.3 | 0 |
| oltp_insert | 4 | InnoDB, binary log | 7415 | 539.4 µs | 187.1 µs | 33.5 µs | 318.8 µs | 0.00 | 10.7 | 2.43 | 0.06, 0.06, 0.06 | 33.4, 33.1, 34.1 | 0 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 14842 | 269.5 µs | 113.0 µs | 29.7 µs | 126.9 µs | 0.00 | 5.0 | 0.70 | 0.08, 0.08, 0.09 | 29.2, 28.7, 31.6 | 0 |
| oltp_insert | 4 | MySup, binary log | 6876 | 581.7 µs | 205.0 µs | 32.8 µs | 343.9 µs | 0.00 | 13.1 | 2.48 | 0.06, 0.06, 0.06 | 32.8, 32.7, 32.8 | 0 |
| oltp_insert | 4 | MySup, binary log inside MySup | 13114 | 305.0 µs | 122.3 µs | 30.1 µs | 152.6 µs | 0.00 | 5.9 | 0.64 | 0.07, 0.07, 0.07 | 31.4, 29, 30.1 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 773 | 6 | 723.3 µs | 2.59 | 113.6 | 4.25 | 32.0% | 1024 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 1095 | 6 | 579.0 µs | 2.59 | 104.2 | 3.55 | 4.2% | 1024 |
| oltp_write_only | 1 | MySup, binary log | 891 | 6 | 569.0 µs | 2.84 | 21.5 | 2.61 | 24.5% | 1024 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 1329 | 6 | 444.0 µs | 3.04 | 16.6 | 1.86 | 8.1% | 1024 |
| oltp_write_only | 4 | InnoDB, binary log | 2048 | 6 | 714.5 µs | 2.59 | 107.8 | 13.46 | 3.0% | 1024 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 2378 | 6 | 597.9 µs | 2.60 | 100.9 | 24.83 | 47.5% | 1024 |
| oltp_write_only | 4 | MySup, binary log | 2840 | 6 | 605.5 µs | 3.05 | 21.6 | 3.30 | 4.9% | 1024 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 3586 | 6 | 508.5 µs | 3.19 | 16.6 | 3.36 | 8.7% | 1024 |
| oltp_read_write | 1 | InnoDB, binary log | 239 | 20 | 2.51 ms | 20.03 | 188.6 | 9.06 | 30.1% | 1024 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 251 | 20 | 2.42 ms | 20.02 | 179.8 | 9.56 | 13.7% | 1024 |
| oltp_read_write | 1 | MySup, binary log | 272 | 20 | 2.12 ms | 15.75 | 23.2 | 6.91 | 24.7% | 1024 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 287 | 20 | 2.06 ms | 16.14 | 17.8 | 6.55 | 10.1% | 1024 |
| oltp_read_write | 4 | InnoDB, binary log | 748 | 20 | 2.42 ms | 19.79 | 157.3 | 12.08 | 6.2% | 1024 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 791 | 20 | 2.35 ms | 19.80 | 148.7 | 11.65 | 2.9% | 1024 |
| oltp_read_write | 4 | MySup, binary log | 871 | 20 | 2.28 ms | 16.85 | 21.5 | 7.70 | 17.1% | 1024 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 938 | 20 | 2.16 ms | 17.46 | 18.3 | 8.58 | 15.9% | 1024 |
| oltp_update_index | 1 | InnoDB, binary log | 1913 | 1 | 332.4 µs | 0.85 | 55.6 | 1.70 | 30.6% | 1024 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 2826 | 1 | 269.3 µs | 0.85 | 46.9 | 1.44 | 33.0% | 1024 |
| oltp_update_index | 1 | MySup, binary log | 2247 | 1 | 216.4 µs | 0.99 | 15.3 | 1.21 | 27.4% | 1024 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 4003 | 1 | 144.2 µs | 1.06 | 8.3 | 0.83 | 38.4% | 1024 |
| oltp_update_index | 4 | InnoDB, binary log | 4336 | 1 | 389.1 µs | 0.86 | 51.3 | 3.96 | 17.8% | 1024 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 5466 | 1 | 306.7 µs | 0.86 | 44.0 | 6.09 | 37.0% | 1024 |
| oltp_update_index | 4 | MySup, binary log | 6176 | 1 | 244.4 µs | 1.04 | 13.4 | 1.64 | 5.3% | 1024 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 9298 | 1 | 185.7 µs | 1.09 | 7.0 | 1.39 | 16.9% | 1024 |
| oltp_update_non_index | 1 | InnoDB, binary log | 2349 | 1 | 204.1 µs | 0.77 | 41.9 | 1.61 | 6.7% | 1024 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 3824 | 1 | 148.9 µs | 0.77 | 33.8 | 1.32 | 8.5% | 1024 |
| oltp_update_non_index | 1 | MySup, binary log | 2295 | 1 | 205.5 µs | 0.85 | 15.5 | 1.25 | 9.9% | 1024 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 4253 | 1 | 131.9 µs | 0.88 | 7.6 | 0.68 | 14.7% | 1024 |
| oltp_update_non_index | 4 | InnoDB, binary log | 5263 | 1 | 263.8 µs | 0.77 | 39.6 | 3.49 | 7.9% | 1024 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 7983 | 1 | 167.7 µs | 0.77 | 32.8 | 2.61 | 30.2% | 1024 |
| oltp_update_non_index | 4 | MySup, binary log | 5853 | 1 | 249.7 µs | 0.86 | 12.9 | 1.89 | 7.9% | 1024 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 10269 | 1 | 163.9 µs | 0.91 | 6.3 | 1.42 | 15.1% | 1024 |
| oltp_insert | 1 | InnoDB, binary log | 3179 | 1 | 150.1 µs | 0.00 | 13.9 | 0.72 | 25.1% | 1024 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 6166 | 1 | 93.1 µs | 0.00 | 5.7 | 0.52 | 10.4% | 1024 |
| oltp_insert | 1 | MySup, binary log | 3024 | 1 | 157.4 µs | 0.02 | 15.8 | 0.97 | 20.0% | 1024 |
| oltp_insert | 1 | MySup, binary log inside MySup | 5771 | 1 | 101.1 µs | 0.02 | 7.7 | 0.57 | 25.0% | 1024 |
| oltp_insert | 4 | InnoDB, binary log | 7415 | 1 | 187.1 µs | 0.00 | 10.7 | 1.42 | 3.3% | 1024 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 14842 | 1 | 113.0 µs | 0.00 | 5.0 | 0.72 | 21.5% | 1024 |
| oltp_insert | 4 | MySup, binary log | 6876 | 1 | 205.0 µs | 0.02 | 13.1 | 1.52 | 2.9% | 1024 |
| oltp_insert | 4 | MySup, binary log inside MySup | 13114 | 1 | 122.3 µs | 0.02 | 5.9 | 1.04 | 13.5% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB, binary log | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| InnoDB, binary log inside InnoDB | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| MySup, binary log | 7304 | 479 | 2.55 |  | 136 | 1 | the C library's |
| MySup, binary log inside MySup | 7304 | 479 | 2.55 |  | 136 | 1 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20270102T005422Z-961500d.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 9.18–11.65 | 83–130 |

