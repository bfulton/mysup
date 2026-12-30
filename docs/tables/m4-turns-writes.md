# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m4-turns-writes/` by `python3 -m mysupbench report --runs runs/m4-turns-writes --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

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

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup after M3 tps | against InnoDB |
|---|---|---|---|---|---|---|
| oltp_write_only | 1 | 2044 (2012) | 2215 (2259) | +8% | 2249 (2238) | +10% |
| oltp_write_only | 4 | 6363 (6452) | 6867 (7042) | +8% | 6976 (7059) | +10% |
| oltp_read_write | 1 | 608 (615) | 643 (650) | +6% | 652 (671) | +7% |
| oltp_read_write | 4 | 2095 (1946) | 2011 (1925) | -4% | 2087 (1983) | -0% |
| oltp_update_index | 1 | 6334 (6300) | 7321 (7332) | +16% | 7502 (7834) | +18% |
| oltp_update_index | 4 | 15030 (14265) | 16677 (17599) | +11% | 16579 (17202) | +10% |
| oltp_update_non_index | 1 | 7223 (7279) | 7407 (7301) | +3% | 7309 (7162) | +1% |
| oltp_update_non_index | 4 | 18527 (19101) | 17866 (18526) | -4% | 17715 (17200) | -4% |
| oltp_insert | 1 | 6526 (6759) | 6525 (6268) | -0% | 6749 (6869) | +3% |
| oltp_insert | 4 | 15803 (16008) | 14842 (14388) | -6% | 15209 (15343) | -4% |

### Against InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 |
|---|---|---|---|---|---|
| oltp_write_only | 1 | MySup | +8% | +8% | +8% |
| oltp_write_only | 1 | MySup after M3 | +10% | +10% | +10% |
| oltp_write_only | 4 | MySup | +8% | +8% | +8% |
| oltp_write_only | 4 | MySup after M3 | +10% | +12% | +7% |
| oltp_read_write | 1 | MySup | +6% | +6% | +6% |
| oltp_read_write | 1 | MySup after M3 | +7% | +5% | +9% |
| oltp_read_write | 4 | MySup | -4% | -6% | -1% |
| oltp_read_write | 4 | MySup after M3 | -0% | -4% | +4% |
| oltp_update_index | 1 | MySup | +16% | +19% | +12% |
| oltp_update_index | 1 | MySup after M3 | +18% | +22% | +14% |
| oltp_update_index | 4 | MySup | +11% | +15% | +5% |
| oltp_update_index | 4 | MySup after M3 | +10% | +7% | +14% |
| oltp_update_non_index | 1 | MySup | +3% | +2% | +3% |
| oltp_update_non_index | 1 | MySup after M3 | +1% | +0% | +2% |
| oltp_update_non_index | 4 | MySup | -4% | -4% | -3% |
| oltp_update_non_index | 4 | MySup after M3 | -4% | -5% | -4% |
| oltp_insert | 1 | MySup | -0% | -3% | +2% |
| oltp_insert | 1 | MySup after M3 | +3% | +9% | -1% |
| oltp_insert | 4 | MySup | -6% | -4% | -9% |
| oltp_insert | 4 | MySup after M3 | -4% | -2% | -5% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup after M3 tps | MySup against InnoDB | MySup against MySup after M3 |
|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | 20 | 2215 | 2044 | 2249 | +7.4% [-1.5%, +17.1%] | -2.1% [-11.5%, +8.3%] |
| oltp_write_only | 4 | 20 | 6867 | 6363 | 6976 | +7.9% [+5.4%, +10.4%] | -1.6% [-5.1%, +2.0%] |
| oltp_read_write | 1 | 20 | 643 | 608 | 652 | +5.7% [+2.3%, +9.1%] | -1.1% [-4.2%, +2.0%] |
| oltp_read_write | 4 | 20 | 2011 | 2095 | 2087 | -3.8% [-10.3%, +3.1%] | -3.7% [-9.7%, +2.6%] |
| oltp_update_index | 1 | 20 | 7321 | 6334 | 7502 | +15.4% [+9.1%, +22.1%] | -2.6% [-6.7%, +1.6%] |
| oltp_update_index | 4 | 20 | 16680 | 15030 | 16579 | +10.1% [+4.3%, +16.2%] | -0.8% [-6.0%, +4.8%] |
| oltp_update_non_index | 1 | 20 | 7407 | 7223 | 7309 | +2.6% [-4.1%, +9.8%] | +1.2% [-3.9%, +6.7%] |
| oltp_update_non_index | 4 | 20 | 17866 | 18527 | 17715 | -3.4% [-7.8%, +1.2%] | +0.9% [-3.2%, +5.2%] |
| oltp_insert | 1 | 20 | 6525 | 6526 | 6749 | +0.2% [-6.5%, +7.3%] | -4.0% [-9.5%, +1.8%] |
| oltp_insert | 4 | 20 | 14842 | 15803 | 15209 | -6.3% [-10.4%, -2.0%] | -2.2% [-7.1%, +2.9%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB | 81.5 µs | 28.6 µs | 24.0 µs | 17.8 µs | 11.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 1 | MySup after M3 | 74.1 µs | 20.2 µs | 26.3 µs | 17.6 µs | 10.0 µs | 3.2 µs | 0.00 | 0.7 |
| oltp_write_only | 1 | MySup | 75.2 µs | 19.6 µs | 23.6 µs | 17.5 µs | 14.6 µs | 4.4 µs | 0.00 | 0.8 |
| oltp_write_only | 4 | InnoDB | 104.8 µs | 26.7 µs | 22.3 µs | 20.5 µs | 35.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | MySup after M3 | 95.6 µs | 17.8 µs | 22.6 µs | 19.6 µs | 35.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_write_only | 4 | MySup | 97.1 µs | 18.7 µs | 21.9 µs | 19.8 µs | 36.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | InnoDB | 82.2 µs | 40.1 µs | 21.6 µs | 18.1 µs | 2.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | MySup after M3 | 76.7 µs | 34.4 µs | 23.4 µs | 18.0 µs | 1.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 1 | MySup | 77.7 µs | 34.5 µs | 21.6 µs | 18.0 µs | 3.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | InnoDB | 95.5 µs | 35.2 µs | 17.4 µs | 19.3 µs | 23.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | MySup after M3 | 95.8 µs | 32.6 µs | 18.4 µs | 19.5 µs | 25.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_write | 4 | MySup | 99.4 µs | 32.5 µs | 19.2 µs | 21.0 µs | 26.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | InnoDB | 157.9 µs | 66.9 µs | 39.5 µs | 18.7 µs | 32.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | MySup after M3 | 133.3 µs | 33.3 µs | 47.1 µs | 17.6 µs | 35.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 1 | MySup | 136.6 µs | 34.3 µs | 41.4 µs | 18.0 µs | 42.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | InnoDB | 266.1 µs | 77.7 µs | 43.6 µs | 24.0 µs | 120.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | MySup after M3 | 241.3 µs | 43.1 µs | 46.9 µs | 23.3 µs | 128.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_index | 4 | MySup | 239.9 µs | 44.1 µs | 44.4 µs | 23.0 µs | 128.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | InnoDB | 138.4 µs | 40.4 µs | 36.1 µs | 18.5 µs | 43.4 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | MySup after M3 | 136.8 µs | 35.8 µs | 45.7 µs | 18.7 µs | 36.6 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 1 | MySup | 135.0 µs | 33.8 µs | 39.4 µs | 18.6 µs | 43.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | InnoDB | 215.9 µs | 42.8 µs | 42.0 µs | 23.0 µs | 108.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | MySup after M3 | 225.8 µs | 37.6 µs | 46.6 µs | 23.3 µs | 118.3 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_update_non_index | 4 | MySup | 223.9 µs | 37.1 µs | 43.2 µs | 22.8 µs | 120.8 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | InnoDB | 153.2 µs | 39.9 µs | 42.0 µs | 23.1 µs | 48.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | MySup after M3 | 148.2 µs | 39.4 µs | 50.3 µs | 22.8 µs | 35.7 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 1 | MySup | 153.3 µs | 37.8 µs | 44.1 µs | 23.4 µs | 47.9 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | InnoDB | 253.1 µs | 50.4 µs | 48.1 µs | 28.5 µs | 126.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | MySup after M3 | 263.0 µs | 45.9 µs | 51.9 µs | 28.3 µs | 136.9 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_insert | 4 | MySup | 269.5 µs | 47.7 µs | 50.1 µs | 28.5 µs | 143.1 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MySup | 1 | oltp_write_only | 1 | 2269 | 0.01 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_write_only | 4 | 6938 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_read_write | 1 | 623 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_read_write | 4 | 2040 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_update_index | 1 | 8025 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_update_index | 4 | 20327 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_update_non_index | 1 | 7567 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_update_non_index | 4 | 18293 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_insert | 1 | 5656 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 1 | oltp_insert | 4 | 15153 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_write_only | 1 | 2161 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_write_only | 4 | 6795 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_read_write | 1 | 664 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_read_write | 4 | 1983 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_update_index | 1 | 6617 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_update_index | 4 | 13034 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_update_non_index | 1 | 7247 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_update_non_index | 4 | 17440 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_insert | 1 | 7394 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup | 2 | oltp_insert | 4 | 14532 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_write_only | 1 | 2302 | 0.01 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_write_only | 4 | 7183 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_read_write | 1 | 620 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_read_write | 4 | 2085 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_update_index | 1 | 8230 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_update_index | 4 | 18931 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_update_non_index | 1 | 7402 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_update_non_index | 4 | 18173 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_insert | 1 | 6357 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 1 | oltp_insert | 4 | 15353 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_write_only | 1 | 2195 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_write_only | 4 | 6769 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_read_write | 1 | 683 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_read_write | 4 | 2089 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_update_index | 1 | 6775 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_update_index | 4 | 14227 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_update_non_index | 1 | 7215 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_update_non_index | 4 | 17257 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_insert | 1 | 7141 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| MySup after M3 | 2 | oltp_insert | 4 | 15065 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |

### Where a write's time goes

Whole-run means per event.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB | 2044 | 489.2 µs | 315.6 µs | 106.7 µs | 67.0 µs | 0.00 | 7.1 | 0 |
| oltp_write_only | 1 | MySup | 2215 | 451.5 µs | 259.0 µs | 104.9 µs | 87.6 µs | 0.00 | 7.0 | 0 |
| oltp_write_only | 1 | MySup after M3 | 2249 | 444.7 µs | 278.7 µs | 105.8 µs | 60.3 µs | 0.00 | 6.9 | 0 |
| oltp_write_only | 4 | InnoDB | 6363 | 628.6 µs | 294.0 µs | 122.7 µs | 212.0 µs | 0.00 | 5.9 | 0 |
| oltp_write_only | 4 | MySup | 6867 | 582.5 µs | 243.1 µs | 118.9 µs | 220.4 µs | 0.00 | 5.9 | 0 |
| oltp_write_only | 4 | MySup after M3 | 6976 | 573.4 µs | 242.4 µs | 117.8 µs | 213.1 µs | 0.00 | 5.8 | 0 |
| oltp_read_write | 1 | InnoDB | 608 | 1.64 ms | 1.23 ms | 362.8 µs | 47.6 µs | 0.00 | 9.7 | 0 |
| oltp_read_write | 1 | MySup | 643 | 1.55 ms | 1.12 ms | 359.6 µs | 71.6 µs | 0.00 | 7.4 | 0 |
| oltp_read_write | 1 | MySup after M3 | 652 | 1.53 ms | 1.15 ms | 360.6 µs | 19.5 µs | 0.00 | 7.6 | 0 |
| oltp_read_write | 4 | InnoDB | 2095 | 1.91 ms | 1.05 ms | 386.2 µs | 470.6 µs | 0.00 | 7.0 | 3 |
| oltp_read_write | 4 | MySup | 2011 | 1.99 ms | 1.03 ms | 420.4 µs | 533.4 µs | 0.00 | 6.8 | 1 |
| oltp_read_write | 4 | MySup after M3 | 2087 | 1.92 ms | 1.02 ms | 390.3 µs | 505.7 µs | 0.00 | 6.9 | 6 |
| oltp_update_index | 1 | InnoDB | 6334 | 157.9 µs | 106.4 µs | 18.7 µs | 32.8 µs | 0.00 | 6.4 | 0 |
| oltp_update_index | 1 | MySup | 7321 | 136.6 µs | 75.8 µs | 18.0 µs | 42.8 µs | 0.00 | 5.0 | 0 |
| oltp_update_index | 1 | MySup after M3 | 7502 | 133.3 µs | 80.4 µs | 17.6 µs | 35.3 µs | 0.00 | 5.1 | 0 |
| oltp_update_index | 4 | InnoDB | 15030 | 266.1 µs | 121.4 µs | 24.0 µs | 120.8 µs | 0.00 | 4.8 | 0 |
| oltp_update_index | 4 | MySup | 16677 | 239.9 µs | 88.5 µs | 23.0 µs | 128.3 µs | 0.00 | 3.5 | 0 |
| oltp_update_index | 4 | MySup after M3 | 16579 | 241.3 µs | 89.9 µs | 23.3 µs | 128.1 µs | 0.00 | 3.9 | 0 |
| oltp_update_non_index | 1 | InnoDB | 7223 | 138.4 µs | 76.6 µs | 18.5 µs | 43.4 µs | 0.00 | 4.6 | 0 |
| oltp_update_non_index | 1 | MySup | 7407 | 135.0 µs | 73.3 µs | 18.6 µs | 43.1 µs | 0.00 | 4.8 | 0 |
| oltp_update_non_index | 1 | MySup after M3 | 7309 | 136.8 µs | 81.5 µs | 18.7 µs | 36.6 µs | 0.00 | 4.8 | 0 |
| oltp_update_non_index | 4 | InnoDB | 18527 | 215.9 µs | 84.8 µs | 23.0 µs | 108.0 µs | 0.00 | 3.0 | 0 |
| oltp_update_non_index | 4 | MySup | 17866 | 223.9 µs | 80.3 µs | 22.8 µs | 120.8 µs | 0.00 | 3.2 | 0 |
| oltp_update_non_index | 4 | MySup after M3 | 17715 | 225.8 µs | 84.3 µs | 23.3 µs | 118.3 µs | 0.00 | 3.2 | 0 |
| oltp_insert | 1 | InnoDB | 6526 | 153.2 µs | 81.9 µs | 23.1 µs | 48.2 µs | 0.00 | 4.5 | 0 |
| oltp_insert | 1 | MySup | 6525 | 153.3 µs | 81.9 µs | 23.4 µs | 47.9 µs | 0.00 | 5.1 | 0 |
| oltp_insert | 1 | MySup after M3 | 6749 | 148.2 µs | 89.7 µs | 22.8 µs | 35.7 µs | 0.00 | 4.9 | 0 |
| oltp_insert | 4 | InnoDB | 15803 | 253.1 µs | 98.5 µs | 28.5 µs | 126.1 µs | 0.00 | 3.0 | 0 |
| oltp_insert | 4 | MySup | 14842 | 269.5 µs | 97.8 µs | 28.5 µs | 143.1 µs | 0.00 | 3.5 | 0 |
| oltp_insert | 4 | MySup after M3 | 15209 | 263.0 µs | 97.8 µs | 28.3 µs | 136.9 µs | 0.00 | 3.3 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB | 2044 | 6 | 315.6 µs | 0.00 | 7.1 | 1.17 | 4.8% | 415 |
| oltp_write_only | 1 | MySup | 2215 | 6 | 259.0 µs | 0.02 | 7.0 | 1.08 | 4.9% | 547 |
| oltp_write_only | 1 | MySup after M3 | 2249 | 6 | 278.7 µs | 0.02 | 6.9 | 1.09 | 4.8% | 525 |
| oltp_write_only | 4 | InnoDB | 6363 | 6 | 294.0 µs | 0.00 | 5.9 | 1.30 | 2.0% | 445 |
| oltp_write_only | 4 | MySup | 6867 | 6 | 243.1 µs | 0.00 | 5.9 | 1.34 | 2.1% | 673 |
| oltp_write_only | 4 | MySup after M3 | 6976 | 6 | 242.4 µs | 0.00 | 5.8 | 1.10 | 5.9% | 688 |
| oltp_read_write | 1 | InnoDB | 608 | 20 | 1.23 ms | 0.00 | 9.7 | 2.59 | 6.6% | 408 |
| oltp_read_write | 1 | MySup | 643 | 20 | 1.12 ms | 0.00 | 7.4 | 2.54 | 6.3% | 416 |
| oltp_read_write | 1 | MySup after M3 | 652 | 20 | 1.15 ms | 0.00 | 7.6 | 2.37 | 9.6% | 407 |
| oltp_read_write | 4 | InnoDB | 2095 | 20 | 1.05 ms | 0.00 | 7.0 | 4.00 | 8.1% | 444 |
| oltp_read_write | 4 | MySup | 2011 | 20 | 1.03 ms | 0.00 | 6.8 | 3.62 | 2.8% | 570 |
| oltp_read_write | 4 | MySup after M3 | 2087 | 20 | 1.02 ms | 0.00 | 6.9 | 3.71 | 0.2% | 561 |
| oltp_update_index | 1 | InnoDB | 6334 | 1 | 106.4 µs | 0.00 | 6.4 | 0.49 | 12.8% | 426 |
| oltp_update_index | 1 | MySup | 7321 | 1 | 75.8 µs | 0.00 | 5.0 | 0.43 | 19.2% | 590 |
| oltp_update_index | 1 | MySup after M3 | 7502 | 1 | 80.4 µs | 0.00 | 5.1 | 0.38 | 19.4% | 572 |
| oltp_update_index | 4 | InnoDB | 15030 | 1 | 121.4 µs | 0.00 | 4.8 | 1.04 | 34.4% | 452 |
| oltp_update_index | 4 | MySup | 16677 | 1 | 88.5 µs | 0.00 | 3.5 | 0.72 | 43.7% | 699 |
| oltp_update_index | 4 | MySup after M3 | 16579 | 1 | 89.9 µs | 0.00 | 3.9 | 0.76 | 28.4% | 699 |
| oltp_update_non_index | 1 | InnoDB | 7223 | 1 | 76.6 µs | 0.00 | 4.6 | 0.46 | 4.6% | 401 |
| oltp_update_non_index | 1 | MySup | 7407 | 1 | 73.3 µs | 0.00 | 4.8 | 0.45 | 4.3% | 498 |
| oltp_update_non_index | 1 | MySup after M3 | 7309 | 1 | 81.5 µs | 0.00 | 4.8 | 0.46 | 2.6% | 492 |
| oltp_update_non_index | 4 | InnoDB | 18527 | 1 | 84.8 µs | 0.00 | 3.0 | 0.60 | 6.4% | 424 |
| oltp_update_non_index | 4 | MySup | 17866 | 1 | 80.3 µs | 0.00 | 3.2 | 0.67 | 4.8% | 614 |
| oltp_update_non_index | 4 | MySup after M3 | 17715 | 1 | 84.3 µs | 0.00 | 3.2 | 0.62 | 5.2% | 657 |
| oltp_insert | 1 | InnoDB | 6526 | 1 | 81.9 µs | 0.00 | 4.5 | 0.48 | 21.1% | 473 |
| oltp_insert | 1 | MySup | 6525 | 1 | 81.9 µs | 0.00 | 5.1 | 0.55 | 26.6% | 554 |
| oltp_insert | 1 | MySup after M3 | 6749 | 1 | 89.7 µs | 0.00 | 4.9 | 0.49 | 11.6% | 515 |
| oltp_insert | 4 | InnoDB | 15803 | 1 | 98.5 µs | 0.00 | 3.0 | 0.78 | 1.2% | 580 |
| oltp_insert | 4 | MySup | 14842 | 1 | 97.8 µs | 0.00 | 3.5 | 0.88 | 4.2% | 757 |
| oltp_insert | 4 | MySup after M3 | 15209 | 1 | 97.8 µs | 0.00 | 3.3 | 0.77 | 1.9% | 753 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| MySup | 301 | 315 | 1.68 |  | 9 | 1 | the C library's |
| MySup after M3 | 303 | 318 | 1.69 |  | 11 | 2 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261230T094306Z-54fb306.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.22–9.13 | 50–69 |

