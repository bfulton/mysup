# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m4-turns-log/` by `python3 -m mysupbench report --runs runs/m4-turns-log --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query |
|---|
| Point select by primary key |
| SUM over a 100-row range |
| Return a 100-row range |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | InnoDB, binary log tps | against InnoDB | InnoDB, binary log inside InnoDB tps | against InnoDB, binary log | MySup, binary log inside MySup tps | against InnoDB, binary log inside InnoDB |
|---|---|---|---|---|---|---|---|---|

### Against InnoDB and InnoDB, binary log and InnoDB, binary log inside InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | +42% | +43% | +42% |
| oltp_write_only | 1 | MySup, binary log inside MySup | +9% | +9% | +9% |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | +41% | +40% | +42% |
| oltp_write_only | 4 | MySup, binary log inside MySup | +4% | +4% | +3% |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | +14% | +15% | +13% |
| oltp_read_write | 1 | MySup, binary log inside MySup | +6% | +5% | +8% |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | +30% | +31% | +29% |
| oltp_read_write | 4 | MySup, binary log inside MySup | -1% | -4% | +3% |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | +97% | +107% | +89% |
| oltp_update_index | 1 | MySup, binary log inside MySup | +21% | +19% | +22% |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | +94% | +96% | +92% |
| oltp_update_index | 4 | MySup, binary log inside MySup | +4% | +3% | +6% |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | +97% | +101% | +94% |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | -1% | -1% | -1% |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | +117% | +117% | +117% |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | -6% | -6% | -7% |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | +109% | +104% | +115% |
| oltp_insert | 1 | MySup, binary log inside MySup | -4% | -5% | -2% |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | +101% | +101% | +101% |
| oltp_insert | 4 | MySup, binary log inside MySup | -9% | -5% | -12% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup, binary log inside MySup tps | InnoDB, binary log inside InnoDB tps | InnoDB, binary log tps | MySup, binary log inside MySup against InnoDB, binary log inside InnoDB | MySup, binary log inside MySup against InnoDB, binary log |
|---|---|---|---|---|---|---|---|
| oltp_read_write | 4 | 20 | 2005 | 2023 | 1559 | -0.7% [-7.5%, +6.7%] | +28.4% [+22.0%, +35.2%] |
| oltp_read_write | 1 | 20 | 616 | 581 | 510 | +6.2% [+3.8%, +8.7%] | +20.8% [+18.5%, +23.3%] |
| oltp_write_only | 4 | 20 | 6038 | 5828 | 4132 | +3.3% [-1.4%, +8.2%] | +45.8% [+39.9%, +52.0%] |
| oltp_write_only | 1 | 20 | 2363 | 2168 | 1525 | +9.0% [+6.9%, +11.2%] | +55.1% [+49.5%, +61.0%] |
| oltp_update_index | 4 | 20 | 14831 | 14206 | 7305 | +4.5% [-1.5%, +10.8%] | +103.7% [+90.8%, +117.5%] |
| oltp_update_index | 1 | 20 | 7127 | 5906 | 2992 | +21.3% [+14.3%, +28.8%] | +138.9% [+125.8%, +152.7%] |
| oltp_update_non_index | 4 | 20 | 16422 | 17526 | 8081 | -6.4% [-11.0%, -1.5%] | +103.3% [+90.2%, +117.4%] |
| oltp_update_non_index | 1 | 20 | 7378 | 7469 | 3782 | -1.5% [-4.8%, +2.0%] | +95.0% [+85.8%, +104.6%] |
| oltp_insert | 4 | 20 | 16210 | 17763 | 8824 | -8.9% [-13.5%, -4.0%] | +83.6% [+72.7%, +95.2%] |
| oltp_insert | 1 | 20 | 6831 | 7101 | 3393 | -3.6% [-8.1%, +1.1%] | +102.1% [+90.1%, +114.7%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_read_write | 4 | MySup, binary log inside MySup | 99.8 µs | 33.1 µs | 19.9 µs | 20.7 µs | 26.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 98.8 µs | 35.0 µs | 19.3 µs | 20.1 µs | 24.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | InnoDB, binary log | 128.3 µs | 38.8 µs | 25.9 µs | 23.5 µs | 40.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 81.2 µs | 37.1 µs | 22.4 µs | 18.6 µs | 3.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 86.1 µs | 42.3 µs | 22.0 µs | 18.8 µs | 3.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | InnoDB, binary log | 98.1 µs | 43.7 µs | 24.7 µs | 19.3 µs | 10.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 110.4 µs | 23.5 µs | 24.9 µs | 20.2 µs | 41.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 114.4 µs | 29.8 µs | 24.4 µs | 21.1 µs | 39.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | InnoDB, binary log | 161.4 µs | 35.4 µs | 33.7 µs | 21.2 µs | 71.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 70.5 µs | 22.2 µs | 23.5 µs | 16.3 µs | 8.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 76.9 µs | 29.5 µs | 22.4 µs | 16.4 µs | 8.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | InnoDB, binary log | 109.3 µs | 32.3 µs | 31.1 µs | 17.8 µs | 28.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 269.7 µs | 55.7 µs | 50.1 µs | 23.6 µs | 140.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 281.6 µs | 83.9 µs | 48.0 µs | 24.5 µs | 125.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | InnoDB, binary log | 547.6 µs | 111.7 µs | 91.8 µs | 26.9 µs | 317.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 140.3 µs | 44.7 µs | 43.7 µs | 17.5 µs | 34.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 169.3 µs | 74.2 µs | 40.6 µs | 19.0 µs | 35.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | InnoDB, binary log | 334.2 µs | 94.5 µs | 84.2 µs | 24.5 µs | 130.9 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 243.6 µs | 47.7 µs | 47.4 µs | 23.3 µs | 125.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 228.2 µs | 51.6 µs | 44.6 µs | 23.6 µs | 108.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | InnoDB, binary log | 495.0 µs | 74.6 µs | 88.0 µs | 26.7 µs | 305.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 135.5 µs | 39.5 µs | 42.8 µs | 17.6 µs | 35.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 133.9 µs | 41.8 µs | 39.4 µs | 17.5 µs | 35.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | InnoDB, binary log | 264.4 µs | 49.2 µs | 78.0 µs | 21.2 µs | 116.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | MySup, binary log inside MySup | 246.8 µs | 49.3 µs | 45.9 µs | 25.5 µs | 126.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 225.2 µs | 49.0 µs | 43.6 µs | 25.5 µs | 107.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | InnoDB, binary log | 453.3 µs | 63.9 µs | 81.3 µs | 28.2 µs | 279.9 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | MySup, binary log inside MySup | 146.4 µs | 43.3 µs | 43.2 µs | 20.2 µs | 39.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 140.8 µs | 44.4 µs | 37.6 µs | 19.9 µs | 38.9 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | InnoDB, binary log | 294.8 µs | 50.7 µs | 82.3 µs | 26.6 µs | 135.2 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup, binary log inside MySup | 1 | oltp_read_write | 4 | 2038 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_read_write | 1 | 644 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_write_only | 4 | 6423 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_write_only | 1 | 2432 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_index | 4 | 16624 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_index | 1 | 7030 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_non_index | 4 | 16144 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_update_non_index | 1 | 6744 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_insert | 4 | 16756 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 1 | oltp_insert | 1 | 6814 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_read_write | 4 | 1971 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_read_write | 1 | 587 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_write_only | 4 | 5652 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_write_only | 1 | 2295 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_index | 4 | 13037 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_index | 1 | 7223 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_non_index | 4 | 16700 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_update_non_index | 1 | 8011 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_insert | 4 | 15665 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup, binary log inside MySup | 2 | oltp_insert | 1 | 6849 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |

### Where a write's time goes

Whole-run means per event.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 1525 | 655.6 µs | 380.3 µs | 106.8 µs | 168.5 µs | 0.00 | 21.3 | 0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 2168 | 461.3 µs | 311.9 µs | 98.7 µs | 50.8 µs | 0.00 | 10.0 | 0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 2363 | 423.1 µs | 274.4 µs | 98.0 µs | 50.7 µs | 0.00 | 14.6 | 0 |
| oltp_write_only | 4 | InnoDB, binary log | 4132 | 968.1 µs | 414.3 µs | 127.0 µs | 426.9 µs | 0.00 | 20.2 | 0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 5828 | 686.4 µs | 325.1 µs | 126.7 µs | 234.5 µs | 0.00 | 9.4 | 0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 6038 | 662.5 µs | 290.2 µs | 121.4 µs | 250.9 µs | 0.00 | 18.4 | 0 |
| oltp_read_write | 1 | InnoDB, binary log | 510 | 1.96 ms | 1.37 ms | 386.7 µs | 207.1 µs | 0.00 | 25.0 | 0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 581 | 1.72 ms | 1.29 ms | 376.3 µs | 59.3 µs | 0.00 | 12.1 | 0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 616 | 1.62 ms | 1.19 ms | 371.1 µs | 62.6 µs | 0.00 | 15.4 | 0 |
| oltp_read_write | 4 | InnoDB, binary log | 1559 | 2.57 ms | 1.29 ms | 470.9 µs | 801.2 µs | 0.00 | 22.0 | 7 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 2023 | 1.98 ms | 1.09 ms | 401.6 µs | 488.1 µs | 0.00 | 9.1 | 4 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 2005 | 2.00 ms | 1.06 ms | 413.0 µs | 522.2 µs | 0.00 | 14.3 | 1 |
| oltp_update_index | 1 | InnoDB, binary log | 2992 | 334.2 µs | 178.8 µs | 24.5 µs | 130.9 µs | 0.00 | 20.7 | 0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 5906 | 169.3 µs | 114.8 µs | 19.0 µs | 35.5 µs | 0.00 | 8.7 | 0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 7127 | 140.3 µs | 88.4 µs | 17.5 µs | 34.4 µs | 0.00 | 8.6 | 0 |
| oltp_update_index | 4 | InnoDB, binary log | 7305 | 547.6 µs | 203.5 µs | 26.9 µs | 317.2 µs | 0.00 | 13.3 | 0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 14206 | 281.6 µs | 132.0 µs | 24.5 µs | 125.1 µs | 0.00 | 6.3 | 0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 14830 | 269.7 µs | 105.7 µs | 23.6 µs | 140.4 µs | 0.00 | 7.0 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log | 3782 | 264.4 µs | 127.2 µs | 21.2 µs | 116.0 µs | 0.00 | 15.3 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 7469 | 133.9 µs | 81.3 µs | 17.5 µs | 35.1 µs | 0.00 | 5.4 | 0 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 7378 | 135.5 µs | 82.4 µs | 17.6 µs | 35.5 µs | 0.00 | 7.6 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log | 8081 | 495.0 µs | 162.6 µs | 26.7 µs | 305.7 µs | 0.00 | 11.2 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 17526 | 228.2 µs | 96.2 µs | 23.6 µs | 108.4 µs | 0.00 | 5.0 | 0 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 16422 | 243.6 µs | 95.1 µs | 23.3 µs | 125.2 µs | 0.00 | 5.7 | 0 |
| oltp_insert | 1 | InnoDB, binary log | 3392 | 294.8 µs | 132.9 µs | 26.6 µs | 135.2 µs | 0.00 | 15.0 | 0 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 7101 | 140.8 µs | 82.0 µs | 19.9 µs | 38.9 µs | 0.00 | 5.1 | 0 |
| oltp_insert | 1 | MySup, binary log inside MySup | 6831 | 146.4 µs | 86.5 µs | 20.2 µs | 39.7 µs | 0.00 | 7.4 | 0 |
| oltp_insert | 4 | InnoDB, binary log | 8824 | 453.3 µs | 145.2 µs | 28.2 µs | 279.9 µs | 0.00 | 11.1 | 0 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 17763 | 225.2 µs | 92.7 µs | 25.5 µs | 107.0 µs | 0.00 | 4.0 | 0 |
| oltp_insert | 4 | MySup, binary log inside MySup | 16210 | 246.8 µs | 95.2 µs | 25.5 µs | 126.1 µs | 0.00 | 5.7 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB, binary log | 1525 | 6 | 380.3 µs | 0.00 | 21.3 | 1.25 | 4.5% | 525 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 2168 | 6 | 311.9 µs | 0.00 | 10.0 | 0.84 | 5.2% | 579 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 2363 | 6 | 274.4 µs | 0.00 | 14.6 | 0.90 | 5.8% | 781 |
| oltp_write_only | 4 | InnoDB, binary log | 4132 | 6 | 414.3 µs | 0.00 | 20.2 | 2.09 | 12.6% | 812 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 5828 | 6 | 325.1 µs | 0.00 | 9.4 | 1.43 | 11.4% | 953 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 6038 | 6 | 290.2 µs | 0.00 | 18.4 | 2.01 | 12.8% | 1232 |
| oltp_read_write | 1 | InnoDB, binary log | 510 | 20 | 1.37 ms | 0.00 | 25.0 | 3.00 | 10.0% | 436 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 581 | 20 | 1.29 ms | 0.00 | 12.1 | 2.48 | 12.3% | 436 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 616 | 20 | 1.19 ms | 0.00 | 15.4 | 2.69 | 9.3% | 532 |
| oltp_read_write | 4 | InnoDB, binary log | 1559 | 20 | 1.29 ms | 0.00 | 22.0 | 4.06 | 8.8% | 560 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 2023 | 20 | 1.09 ms | 0.00 | 9.1 | 3.52 | 10.5% | 607 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 2005 | 20 | 1.06 ms | 0.00 | 14.3 | 3.75 | 3.3% | 740 |
| oltp_update_index | 1 | InnoDB, binary log | 2992 | 1 | 178.8 µs | 0.00 | 20.7 | 0.85 | 10.0% | 474 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 5906 | 1 | 114.8 µs | 0.00 | 8.7 | 0.49 | 0.6% | 546 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 7127 | 1 | 88.4 µs | 0.00 | 8.6 | 0.41 | 2.7% | 871 |
| oltp_update_index | 4 | InnoDB, binary log | 7305 | 1 | 203.5 µs | 0.00 | 13.3 | 1.69 | 24.1% | 640 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 14206 | 1 | 132.0 µs | 0.00 | 6.3 | 0.94 | 26.2% | 820 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 14830 | 1 | 105.7 µs | 0.00 | 7.0 | 1.07 | 24.2% | 1073 |
| oltp_update_non_index | 1 | InnoDB, binary log | 3782 | 1 | 127.2 µs | 0.00 | 15.3 | 0.61 | 20.1% | 503 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 7469 | 1 | 81.3 µs | 0.00 | 5.4 | 0.30 | 16.7% | 611 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 7378 | 1 | 82.4 µs | 0.00 | 7.6 | 0.36 | 17.2% | 783 |
| oltp_update_non_index | 4 | InnoDB, binary log | 8081 | 1 | 162.6 µs | 0.00 | 11.2 | 1.38 | 4.0% | 650 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 17526 | 1 | 96.2 µs | 0.00 | 5.0 | 0.56 | 4.2% | 920 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 16422 | 1 | 95.1 µs | 0.00 | 5.7 | 0.85 | 3.4% | 1141 |
| oltp_insert | 1 | InnoDB, binary log | 3392 | 1 | 132.9 µs | 0.00 | 15.0 | 0.83 | 8.5% | 506 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 7101 | 1 | 82.0 µs | 0.00 | 5.1 | 0.42 | 3.0% | 624 |
| oltp_insert | 1 | MySup, binary log inside MySup | 6831 | 1 | 86.5 µs | 0.00 | 7.4 | 0.48 | 0.5% | 781 |
| oltp_insert | 4 | InnoDB, binary log | 8824 | 1 | 145.2 µs | 0.00 | 11.1 | 1.19 | 0.6% | 723 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 17763 | 1 | 92.7 µs | 0.00 | 4.0 | 0.53 | 0.7% | 1022 |
| oltp_insert | 4 | MySup, binary log inside MySup | 16210 | 1 | 95.2 µs | 0.00 | 5.7 | 0.85 | 6.7% | 1205 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB, binary log | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| InnoDB, binary log inside InnoDB | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| MySup, binary log inside MySup | 301 | 315 | 1.68 |  | 9 | 1 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261230T085202Z-20e701f.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 6.83–9.09 | 44–47 |

