# Tables: mariadb-12.3.4

Drawn from the rows under `bench/runs/m4-final/` by `python3 -m mysupbench report --runs runs/m4-final --server mariadb-12.3.4`. Not edited by hand. [`bench/README.md`](../../bench/README.md) says how a cell's samples become its number.

## In memory

1,000,000 rows, engine cache 2048 MiB, memory limit none, REPEATABLE-READ.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 37.3 (39.0) | 33.9 (36.2) | 0.91× |
| SUM over a 100-row range | 67.1 (71.1) | 56.5 (60.0) | 0.84× |
| Return a 100-row range | 73.4 (77.3) | 62.8 (64.3) | 0.86× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 51.4 µs | 20.8 µs | 18.8 µs | 16.9 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 390 |
| Point select by primary key | MySup | 47.9 µs | 17.8 µs | 18.7 µs | 16.5 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 377 |
| SUM over a 100-row range | InnoDB | 83.0 µs | 51.6 µs | 19.7 µs | 17.2 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 390 |
| SUM over a 100-row range | MySup | 71.2 µs | 40.1 µs | 19.6 µs | 17.0 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 377 |
| Return a 100-row range | InnoDB | 94.4 µs | 57.5 µs | 19.5 µs | 22.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 390 |
| Return a 100-row range | MySup | 82.5 µs | 44.8 µs | 20.6 µs | 22.8 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 | 377 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 22.7 µs | 10.8 µs | 4.5 µs | 6.1 µs | 1.2 µs | 0.0 µs | 0.00 | 0.0 | 411 |
| oltp_point_select | MySup | 21.5 µs | 8.8 µs | 4.7 µs | 6.5 µs | 1.5 µs | 0.0 µs | 0.00 | 0.0 | 402 |
| sum100 | InnoDB | 45.2 µs | 36.8 µs | 3.0 µs | 5.3 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 411 |
| sum100 | MySup | 36.8 µs | 27.5 µs | 3.2 µs | 5.5 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 402 |
| range100 | InnoDB | 54.0 µs | 40.9 µs | 4.0 µs | 8.9 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 | 411 |
| range100 | MySup | 43.9 µs | 30.3 µs | 4.0 µs | 9.0 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 402 |
| oltp_read_only | InnoDB | 32.5 µs | 23.2 µs | 3.7 µs | 5.6 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 | 412 |
| oltp_read_only | MySup | 28.2 µs | 18.9 µs | 3.5 µs | 5.6 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 402 |
| select_random_points | InnoDB | 103.3 µs | 90.5 µs | 3.8 µs | 8.7 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 | 412 |
| select_random_points | MySup | 50.0 µs | 37.2 µs | 4.0 µs | 8.3 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 402 |
| select_random_ranges | InnoDB | 100.5 µs | 89.8 µs | 3.6 µs | 7.0 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 | 412 |
| select_random_ranges | MySup | 58.5 µs | 47.4 µs | 3.8 µs | 6.9 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 | 402 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | MySup after M3 tps | against InnoDB | InnoDB, binary log tps | against InnoDB | InnoDB, binary log inside InnoDB tps | against InnoDB, binary log | MySup, binary log tps | against InnoDB, binary log | MySup, binary log inside MySup tps | against InnoDB, binary log inside InnoDB |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 20676 (19771) | 22449 (21027) | +9% | 22729 (21000) | +10% |  |  |  |  |  |  |  |  |
| oltp_point_select | 4 | 220656 (206472) | 248541 (217676) | +13% | 249786 (192741) | +13% |  |  |  |  |  |  |  |  |
| sum100 | 1 | 12787 (12063) | 14863 (14016) | +16% | 14825 (14298) | +16% |  |  |  |  |  |  |  |  |
| sum100 | 4 | 91696 (89245) | 117412 (112283) | +28% | 121077 (114813) | +32% |  |  |  |  |  |  |  |  |
| range100 | 1 | 11153 (10547) | 12560 (12279) | +13% | 13156 (12331) | +18% |  |  |  |  |  |  |  |  |
| range100 | 4 | 77187 (74681) | 96426 (92855) | +25% | 98460 (95294) | +28% |  |  |  |  |  |  |  |  |
| oltp_read_only | 1 | 1005 (980) | 1089 (1048) | +8% | 1124 (1057) | +12% |  |  |  |  |  |  |  |  |
| oltp_read_only | 4 | 7916 (7734) | 9201 (8987) | +16% | 9457 (9165) | +19% |  |  |  |  |  |  |  |  |
| select_random_points | 1 | 7827 (7170) | 11464 (11073) | +46% | 11602 (10983) | +48% |  |  |  |  |  |  |  |  |
| select_random_points | 4 | 41850 (40667) | 88221 (81504) | +111% | 88511 (85298) | +111% |  |  |  |  |  |  |  |  |
| select_random_ranges | 1 | 7880 (7476) | 10365 (9905) | +32% | 10247 (9830) | +30% |  |  |  |  |  |  |  |  |
| select_random_ranges | 4 | 41571 (40230) | 73736 (70104) | +77% | 74655 (70807) | +80% |  |  |  |  |  |  |  |  |
| oltp_write_only | 1 | 2347 (2393) | 2430 (2457) | +4% |  |  | 1481 (1500) | -37% | 2126 (2161) | +44% | 1557 (1590) | +5% | 2478 (2484) | +17% |
| oltp_write_only | 4 | 6633 (6804) | 7188 (7256) | +8% |  |  | 4525 (4629) | -32% | 6170 (6287) | +36% | 4701 (4796) | +4% | 6315 (6339) | +2% |
| oltp_read_write | 1 | 644 (649) | 672 (676) | +4% |  |  | 548 (553) | -15% | 618 (623) | +13% | 585 (583) | +7% | 648 (653) | +5% |
| oltp_read_write | 4 | 2530 (2307) | 2478 (2263) | -2% |  |  | 1753 (1694) | -31% | 2481 (2436) | +42% | 1727 (1701) | -1% | 2178 (2126) | -12% |
| oltp_update_index | 1 | 7913 (7914) | 8616 (8683) | +9% |  |  | 3395 (3433) | -57% | 6739 (6948) | +98% | 3850 (3910) | +13% | 7686 (7875) | +14% |
| oltp_update_index | 4 | 17361 (17576) | 19516 (20437) | +12% |  |  | 8948 (9339) | -48% | 16178 (16551) | +81% | 8846 (9158) | -1% | 17781 (17816) | +10% |
| oltp_update_non_index | 1 | 8685 (8654) | 8817 (8862) | +2% |  |  | 3701 (3748) | -57% | 7588 (7676) | +105% | 3375 (3438) | -9% | 7464 (7827) | -2% |
| oltp_update_non_index | 4 | 20937 (21289) | 21241 (21496) | +1% |  |  | 8532 (9427) | -59% | 19458 (20078) | +128% | 8675 (8997) | +2% | 18301 (18584) | -6% |
| oltp_insert | 1 | 8970 (8924) | 8899 (8870) | -1% |  |  | 4207 (4213) | -53% | 7836 (8017) | +86% | 4309 (4348) | +2% | 8037 (8083) | +3% |
| oltp_insert | 4 | 21063 (21141) | 20007 (20256) | -5% |  |  | 9201 (9635) | -56% | 19547 (19862) | +112% | 8987 (9265) | -2% | 18338 (18419) | -6% |

### Against InnoDB and InnoDB, binary log and InnoDB, binary log inside InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +9% | +8% | +6% |  |
| oltp_point_select | 1 | MySup after M3 | +10% | +10% | +7% |  |
| oltp_point_select | 4 | MySup | +13% | +13% | +14% |  |
| oltp_point_select | 4 | MySup after M3 | +13% | +15% | +13% |  |
| sum100 | 1 | MySup | +16% | +16% | +17% |  |
| sum100 | 1 | MySup after M3 | +16% | +15% | +18% |  |
| sum100 | 4 | MySup | +28% | +30% | +28% |  |
| sum100 | 4 | MySup after M3 | +32% | +35% | +31% |  |
| range100 | 1 | MySup | +13% | +13% | +17% |  |
| range100 | 1 | MySup after M3 | +18% | +19% | +17% |  |
| range100 | 4 | MySup | +25% | +27% | +21% |  |
| range100 | 4 | MySup after M3 | +28% | +30% | +23% |  |
| oltp_read_only | 1 | MySup | +8% | +10% | +5% |  |
| oltp_read_only | 1 | MySup after M3 | +12% | +10% | +6% |  |
| oltp_read_only | 4 | MySup | +16% | +16% | +16% |  |
| oltp_read_only | 4 | MySup after M3 | +19% | +18% | +21% |  |
| select_random_points | 1 | MySup | +46% | +52% | +47% |  |
| select_random_points | 1 | MySup after M3 | +48% | +50% | +49% |  |
| select_random_points | 4 | MySup | +111% | +109% | +111% |  |
| select_random_points | 4 | MySup after M3 | +111% | +109% | +111% |  |
| select_random_ranges | 1 | MySup | +32% | +31% | +30% |  |
| select_random_ranges | 1 | MySup after M3 | +30% | +30% | +32% |  |
| select_random_ranges | 4 | MySup | +77% | +75% | +76% |  |
| select_random_ranges | 4 | MySup after M3 | +80% | +73% | +79% |  |
| oltp_write_only | 1 | MySup | +4% | -2% | +6% | +5% |
| oltp_write_only | 1 | InnoDB, binary log | -37% | -41% | -33% | -37% |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | +44% | +55% | +37% | +41% |
| oltp_write_only | 1 | MySup, binary log | +5% | +7% | +3% | +6% |
| oltp_write_only | 1 | MySup, binary log inside MySup | +17% | +17% | +14% | +18% |
| oltp_write_only | 4 | MySup | +8% | +3% | +6% | +17% |
| oltp_write_only | 4 | InnoDB, binary log | -32% | -33% | -34% | -28% |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | +36% | +30% | +34% | +45% |
| oltp_write_only | 4 | MySup, binary log | +4% | +4% | -0% | +9% |
| oltp_write_only | 4 | MySup, binary log inside MySup | +2% | +4% | +6% | -2% |
| oltp_read_write | 1 | MySup | +4% | +3% | +5% | +5% |
| oltp_read_write | 1 | InnoDB, binary log | -15% | -15% | -15% | -15% |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | +13% | +15% | +15% | +8% |
| oltp_read_write | 1 | MySup, binary log | +7% | +8% | +2% | +11% |
| oltp_read_write | 1 | MySup, binary log inside MySup | +5% | +2% | +6% | +7% |
| oltp_read_write | 4 | MySup | -2% | -5% | -12% | +11% |
| oltp_read_write | 4 | InnoDB, binary log | -31% | -30% | -35% | -26% |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | +42% | +45% | +48% | +32% |
| oltp_read_write | 4 | MySup, binary log | -1% | -2% | +4% | -7% |
| oltp_read_write | 4 | MySup, binary log inside MySup | -12% | -19% | -13% | -5% |
| oltp_update_index | 1 | MySup | +9% | +16% | +10% | +2% |
| oltp_update_index | 1 | InnoDB, binary log | -57% | -60% | -55% | -57% |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | +98% | +136% | +66% | +100% |
| oltp_update_index | 1 | MySup, binary log | +13% | +17% | +7% | +16% |
| oltp_update_index | 1 | MySup, binary log inside MySup | +14% | +14% | +32% | -1% |
| oltp_update_index | 4 | MySup | +12% | +3% | +17% | +16% |
| oltp_update_index | 4 | InnoDB, binary log | -48% | -52% | -47% | -47% |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | +81% | +85% | +86% | +73% |
| oltp_update_index | 4 | MySup, binary log | -1% | -1% | -1% | -2% |
| oltp_update_index | 4 | MySup, binary log inside MySup | +10% | +15% | +7% | +9% |
| oltp_update_non_index | 1 | MySup | +2% | +1% | +6% | -2% |
| oltp_update_non_index | 1 | InnoDB, binary log | -57% | -58% | -58% | -57% |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | +105% | +109% | +101% | +105% |
| oltp_update_non_index | 1 | MySup, binary log | -9% | -8% | -18% | -2% |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | -2% | +5% | -4% | -5% |
| oltp_update_non_index | 4 | MySup | +1% | -1% | +5% | +1% |
| oltp_update_non_index | 4 | InnoDB, binary log | -59% | -58% | -69% | -52% |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | +128% | +126% | +199% | +89% |
| oltp_update_non_index | 4 | MySup, binary log | +2% | -3% | +33% | -12% |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | -6% | -7% | -8% | -3% |
| oltp_insert | 1 | MySup | -1% | -4% | +2% | -1% |
| oltp_insert | 1 | InnoDB, binary log | -53% | -53% | -50% | -56% |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | +86% | +94% | +87% | +77% |
| oltp_insert | 1 | MySup, binary log | +2% | +5% | -5% | +7% |
| oltp_insert | 1 | MySup, binary log inside MySup | +3% | +2% | -3% | +9% |
| oltp_insert | 4 | MySup | -5% | -5% | -8% | -2% |
| oltp_insert | 4 | InnoDB, binary log | -56% | -52% | -63% | -54% |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | +112% | +94% | +139% | +110% |
| oltp_insert | 4 | MySup, binary log | -2% | -7% | +4% | -3% |
| oltp_insert | 4 | MySup, binary log inside MySup | -6% | -6% | -7% | -6% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup after M3 tps | MySup against InnoDB | MySup against MySup after M3 |
|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 12 | 20874 | 19474 | 21005 | +7.2% [+5.6%, +8.7%] | -0.7% [-2.7%, +1.3%] |
| sum100 | 1 | 12 | 14049 | 12042 | 14189 | +16.7% [+14.6%, +18.7%] | -1.0% [-3.0%, +1.1%] |
| range100 | 1 | 12 | 12118 | 10589 | 12354 | +14.4% [+12.3%, +16.6%] | -1.9% [-4.1%, +0.4%] |
| sum100 | 4 | 12 | 108758 | 88400 | 111365 | +23.0% [+19.5%, +26.6%] | -2.3% [-4.1%, -0.6%] |
| range100 | 4 | 12 | 91145 | 74130 | 91815 | +23.0% [+19.9%, +26.2%] | -0.7% [-3.5%, +2.3%] |
| oltp_point_select | 4 | 12 | 185626 | 176291 | 173919 | +3.6% [-10.7%, +20.3%] | +7.2% [-12.0%, +30.7%] |
| oltp_read_only | 1 | 12 | 1057 | 977 | 1063 | +8.1% [+6.3%, +10.0%] | -0.6% [-2.1%, +1.0%] |
| oltp_read_only | 4 | 12 | 8854 | 7681 | 9072 | +15.3% [+12.1%, +18.6%] | -2.4% [-4.1%, -0.7%] |
| select_random_points | 1 | 12 | 10869 | 7156 | 10852 | +52.0% [+47.3%, +56.8%] | +0.2% [-1.4%, +1.8%] |
| select_random_points | 4 | 12 | 80044 | 38722 | 82169 | +107.1% [+99.4%, +115.0%] | -2.5% [-6.4%, +1.6%] |
| select_random_ranges | 1 | 12 | 9772 | 7391 | 9763 | +32.2% [+29.7%, +34.7%] | -0.0% [-2.9%, +2.9%] |
| select_random_ranges | 4 | 12 | 68350 | 39786 | 68769 | +71.6% [+66.4%, +76.9%] | -0.5% [-4.8%, +4.0%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 51.4 µs | 20.8 µs | 18.8 µs | 16.9 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_point_select | 1 | MySup after M3 | 47.6 µs | 17.8 µs | 18.3 µs | 16.5 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_point_select | 1 | MySup | 47.9 µs | 17.8 µs | 18.7 µs | 16.5 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| sum100 | 1 | InnoDB | 83.0 µs | 51.6 µs | 19.7 µs | 17.2 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| sum100 | 1 | MySup after M3 | 70.5 µs | 39.7 µs | 19.2 µs | 17.1 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| sum100 | 1 | MySup | 71.2 µs | 40.1 µs | 19.6 µs | 17.0 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| range100 | 1 | InnoDB | 94.4 µs | 57.5 µs | 19.5 µs | 22.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| range100 | 1 | MySup after M3 | 80.9 µs | 43.4 µs | 20.3 µs | 22.7 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| range100 | 1 | MySup | 82.5 µs | 44.8 µs | 20.6 µs | 22.8 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| sum100 | 4 | InnoDB | 45.2 µs | 36.8 µs | 3.0 µs | 5.3 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 |
| sum100 | 4 | MySup after M3 | 35.9 µs | 26.5 µs | 3.2 µs | 5.7 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |
| sum100 | 4 | MySup | 36.8 µs | 27.5 µs | 3.2 µs | 5.5 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |
| range100 | 4 | InnoDB | 54.0 µs | 40.9 µs | 4.0 µs | 8.9 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 |
| range100 | 4 | MySup after M3 | 43.6 µs | 29.4 µs | 4.3 µs | 9.3 µs | 0.7 µs | 0.0 µs | 0.00 | 0.0 |
| range100 | 4 | MySup | 43.9 µs | 30.3 µs | 4.0 µs | 9.0 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_point_select | 4 | InnoDB | 22.7 µs | 10.8 µs | 4.5 µs | 6.1 µs | 1.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_point_select | 4 | MySup after M3 | 23.0 µs | 8.8 µs | 5.2 µs | 7.0 µs | 2.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_point_select | 4 | MySup | 21.5 µs | 8.8 µs | 4.7 µs | 6.5 µs | 1.5 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_only | 1 | InnoDB | 63.9 µs | 33.3 µs | 17.7 µs | 17.3 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_only | 1 | MySup after M3 | 58.8 µs | 28.6 µs | 17.4 µs | 17.1 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_only | 1 | MySup | 59.1 µs | 29.1 µs | 17.3 µs | 17.2 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_only | 4 | InnoDB | 32.5 µs | 23.2 µs | 3.7 µs | 5.6 µs | 0.1 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_only | 4 | MySup after M3 | 27.6 µs | 18.4 µs | 3.5 µs | 5.5 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 |
| oltp_read_only | 4 | MySup | 28.2 µs | 18.9 µs | 3.5 µs | 5.6 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_points | 1 | InnoDB | 139.7 µs | 103.1 µs | 20.5 µs | 21.9 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_points | 1 | MySup after M3 | 92.1 µs | 57.1 µs | 19.4 µs | 21.6 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_points | 1 | MySup | 92.0 µs | 57.2 µs | 19.3 µs | 21.6 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_points | 4 | InnoDB | 103.3 µs | 90.5 µs | 3.8 µs | 8.7 µs | 0.3 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_points | 4 | MySup after M3 | 48.7 µs | 36.4 µs | 3.7 µs | 8.1 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_points | 4 | MySup | 50.0 µs | 37.2 µs | 4.0 µs | 8.3 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | InnoDB | 135.3 µs | 102.1 µs | 19.2 µs | 20.0 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | MySup after M3 | 102.4 µs | 70.3 µs | 19.0 µs | 19.6 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | MySup | 102.3 µs | 71.0 µs | 18.5 µs | 19.6 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | InnoDB | 100.5 µs | 89.8 µs | 3.6 µs | 7.0 µs | 0.2 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | MySup after M3 | 58.2 µs | 46.9 µs | 3.9 µs | 6.9 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | MySup | 58.5 µs | 47.4 µs | 3.8 µs | 6.9 µs | 0.5 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Run | Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_write_only | 1 | 2165 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_write_only | 4 | 6985 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_read_write | 1 | 664 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_read_write | 4 | 2252 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_update_index | 1 | 8592 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_update_index | 4 | 16878 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_update_non_index | 1 | 8649 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_update_non_index | 4 | 21262 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_insert | 1 | 8515 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 1 | oltp_insert | 4 | 19861 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_write_only | 1 | 2593 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_write_only | 4 | 7566 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_read_write | 1 | 688 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_read_write | 4 | 2406 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_update_index | 1 | 8729 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_update_index | 4 | 20156 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_update_non_index | 1 | 8461 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_update_non_index | 4 | 20666 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_insert | 1 | 8950 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 2 | oltp_insert | 4 | 19494 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_write_only | 1 | 2534 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_write_only | 4 | 7014 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_read_write | 1 | 665 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_read_write | 4 | 2775 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_update_index | 1 | 8528 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_update_index | 4 | 21514 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_update_non_index | 1 | 9341 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_update_non_index | 4 | 21796 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_insert | 1 | 9230 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup | 3 | oltp_insert | 4 | 20665 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_write_only | 1 | 1375 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_write_only | 4 | 4707 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_read_write | 1 | 589 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_read_write | 4 | 1620 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_update_index | 1 | 3505 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_update_index | 4 | 7770 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_update_non_index | 1 | 3335 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_update_non_index | 4 | 8791 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_insert | 1 | 4412 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 1 | oltp_insert | 4 | 9387 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_write_only | 1 | 1683 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_write_only | 4 | 4680 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_read_write | 1 | 568 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_read_write | 4 | 1847 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_update_index | 1 | 3816 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_update_index | 4 | 9111 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_update_non_index | 1 | 2749 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_update_non_index | 4 | 8006 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_insert | 1 | 4162 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 2 | oltp_insert | 4 | 8216 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_write_only | 1 | 1613 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_write_only | 4 | 4715 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_read_write | 1 | 599 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_read_write | 4 | 1713 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_update_index | 1 | 4228 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_update_index | 4 | 9656 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_update_non_index | 1 | 4040 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_update_non_index | 4 | 9229 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_insert | 1 | 4352 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log | 3 | oltp_insert | 4 | 9359 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_write_only | 1 | 2346 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_write_only | 4 | 6148 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_read_write | 1 | 643 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_read_write | 4 | 1944 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_update_index | 1 | 8048 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_update_index | 4 | 16575 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_update_non_index | 1 | 7895 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_update_non_index | 4 | 19192 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_insert | 1 | 8308 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 1 | oltp_insert | 4 | 18324 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_write_only | 1 | 2566 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_write_only | 4 | 6635 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_read_write | 1 | 680 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_read_write | 4 | 2276 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_update_index | 1 | 7822 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_update_index | 4 | 18347 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_update_non_index | 1 | 6498 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_update_non_index | 4 | 16629 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_insert | 1 | 7968 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 2 | oltp_insert | 4 | 17593 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_write_only | 1 | 2521 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_write_only | 4 | 6162 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_read_write | 1 | 621 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_read_write | 4 | 2316 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_update_index | 1 | 7188 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_update_index | 4 | 18421 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_update_non_index | 1 | 8000 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_update_non_index | 4 | 19084 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_insert | 1 | 7834 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T052809Z-cd77bac.json | MySup, binary log inside MySup | 3 | oltp_insert | 4 | 19097 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | oltp_point_select | 1 | 21916 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | sum100 | 1 | 14431 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | range100 | 1 | 12177 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | sum100 | 4 | 107080 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | range100 | 4 | 90438 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | oltp_point_select | 4 | 188221 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | oltp_read_only | 1 | 1080 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | oltp_read_only | 4 | 8737 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | select_random_points | 1 | 10392 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | select_random_points | 4 | 75479 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | select_random_ranges | 1 | 9439 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 1 | select_random_ranges | 4 | 65898 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | oltp_point_select | 1 | 19833 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | sum100 | 1 | 13666 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | range100 | 1 | 12060 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | sum100 | 4 | 110435 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | range100 | 4 | 91852 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | oltp_point_select | 4 | 183032 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | oltp_read_only | 1 | 1034 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | oltp_read_only | 4 | 8972 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | select_random_points | 1 | 11346 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | select_random_points | 4 | 84610 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | select_random_ranges | 1 | 10104 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup | 2 | select_random_ranges | 4 | 70801 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | oltp_point_select | 1 | 21732 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | sum100 | 1 | 14655 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | range100 | 1 | 12686 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | sum100 | 4 | 110797 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | range100 | 4 | 91618 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | oltp_point_select | 4 | 180862 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | oltp_read_only | 1 | 1086 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | oltp_read_only | 4 | 8975 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | select_random_points | 1 | 10341 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | select_random_points | 4 | 77822 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | select_random_ranges | 1 | 9496 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 1 | select_random_ranges | 4 | 64292 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | oltp_point_select | 1 | 20279 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | sum100 | 1 | 13724 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | range100 | 1 | 12021 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | sum100 | 4 | 111933 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | range100 | 4 | 92011 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | oltp_point_select | 4 | 166976 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | oltp_read_only | 1 | 1040 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | oltp_read_only | 4 | 9168 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | select_random_points | 1 | 11364 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | select_random_points | 4 | 86515 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | select_random_ranges | 1 | 10030 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |
| mem/20261230T073120Z-facdebc.json | MySup after M3 | 2 | select_random_ranges | 4 | 73246 | 0.00 | 0.00 | 0.00 | FITS: raw | 0, 0, 0 | none | none | none |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB | 2347 | 426.0 µs | 289.6 µs | 99.8 µs | 36.7 µs | 0.00 | 7.1 | 1.11 | 0.08, 0.08, 0.08 | 101, 99.7, 99 | 0 |
| oltp_write_only | 1 | MySup | 2430 | 411.5 µs | 249.7 µs | 104.9 µs | 56.8 µs | 0.00 | 6.6 | 1.11 | 0.09, 0.08, 0.09 | 116, 100, 99.9 | 0 |
| oltp_write_only | 1 | InnoDB, binary log | 1481 | 675.2 µs | 402.8 µs | 117.3 µs | 155.2 µs | 0.00 | 20.0 | 3.69 | 0.07, 0.06, 0.06 | 136, 106, 114 | 0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 2126 | 470.4 µs | 320.9 µs | 100.6 µs | 48.9 µs | 0.00 | 14.0 | 1.15 | 0.16, 0.13, 0.13 | 101, 98.9, 102 | 0 |
| oltp_write_only | 1 | MySup, binary log | 1557 | 642.4 µs | 332.9 µs | 115.0 µs | 194.4 µs | 0.00 | 20.0 | 3.69 | 0.07, 0.06, 0.06 | 135, 106, 108 | 0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 2478 | 403.6 µs | 263.8 µs | 99.0 µs | 40.7 µs | 0.00 | 12.8 | 1.12 | 0.09, 0.08, 0.07 | 102, 96.4, 98.8 | 0 |
| oltp_write_only | 4 | InnoDB | 6633 | 603.0 µs | 284.8 µs | 119.0 µs | 199.3 µs | 0.00 | 5.9 | 0.92 | 0.06, 0.06, 0.07 | 117, 113, 128 | 0 |
| oltp_write_only | 4 | MySup | 7188 | 556.5 µs | 237.7 µs | 115.2 µs | 203.6 µs | 0.00 | 7.9 | 0.90 | 0.07, 0.06, 0.07 | 118, 111, 117 | 0 |
| oltp_write_only | 4 | InnoDB, binary log | 4525 | 884.1 µs | 390.6 µs | 119.8 µs | 373.6 µs | 0.00 | 17.0 | 3.15 | 0.05, 0.05, 0.06 | 120, 119, 120 | 0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 6170 | 648.3 µs | 312.8 µs | 120.1 µs | 215.4 µs | 0.00 | 18.0 | 1.05 | 0.22, 0.22, 0.22 | 126, 118, 118 | 0 |
| oltp_write_only | 4 | MySup, binary log | 4701 | 850.9 µs | 355.6 µs | 116.6 µs | 378.7 µs | 0.00 | 21.4 | 3.18 | 0.06, 0.06, 0.06 | 116, 119, 115 | 0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 6315 | 633.4 µs | 281.5 µs | 118.7 µs | 233.2 µs | 0.00 | 16.3 | 0.91 | 0.08, 0.07, 0.09 | 122, 115, 120 | 0 |
| oltp_read_write | 1 | InnoDB | 644 | 1.55 ms | 1.18 ms | 366.0 µs | 4.9 µs | 0.00 | 9.7 | 1.39 | 0.11, 0.10, 0.12 | 372, 363, 363 | 0 |
| oltp_read_write | 1 | MySup | 672 | 1.49 ms | 1.09 ms | 369.8 µs | 23.0 µs | 0.00 | 7.3 | 1.37 | 0.09, 0.10, 0.10 | 382, 360, 368 | 0 |
| oltp_read_write | 1 | InnoDB, binary log | 548 | 1.83 ms | 1.31 ms | 375.8 µs | 140.3 µs | 0.00 | 22.7 | 3.98 | 0.07, 0.07, 0.08 | 383, 368, 377 | 0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 618 | 1.62 ms | 1.24 ms | 374.7 µs | 1.9 µs | 0.00 | 16.5 | 1.41 | 0.12, 0.11, 0.13 | 372, 364, 389 | 0 |
| oltp_read_write | 1 | MySup, binary log | 585 | 1.71 ms | 1.20 ms | 366.6 µs | 137.6 µs | 0.00 | 23.3 | 3.96 | 0.07, 0.08, 0.06 | 372, 372, 355 | 0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 648 | 1.54 ms | 1.15 ms | 369.9 µs | 24.9 µs | 0.00 | 14.3 | 1.40 | 0.10, 0.09, 0.12 | 378, 356, 376 | 0 |
| oltp_read_write | 4 | InnoDB | 2530 | 1.58 ms | 925.5 µs | 307.7 µs | 348.1 µs | 0.00 | 6.8 | 1.06 | 0.07, 0.08, 0.07 | 335, 273, 320 | 1 |
| oltp_read_write | 4 | MySup | 2478 | 1.61 ms | 909.2 µs | 321.2 µs | 383.9 µs | 0.00 | 6.4 | 1.06 | 0.08, 0.08, 0.07 | 361, 334, 278 | 0 |
| oltp_read_write | 4 | InnoDB, binary log | 1753 | 2.28 ms | 1.20 ms | 410.2 µs | 672.2 µs | 0.00 | 19.1 | 3.53 | 0.06, 0.06, 0.06 | 442, 407, 385 | 2 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 2481 | 1.61 ms | 959.5 µs | 302.1 µs | 350.4 µs | 0.00 | 13.4 | 1.06 | 0.14, 0.12, 0.12 | 304, 283, 321 | 5 |
| oltp_read_write | 4 | MySup, binary log | 1727 | 2.32 ms | 1.17 ms | 427.6 µs | 713.9 µs | 0.00 | 19.3 | 3.54 | 0.07, 0.06, 0.06 | 460, 389, 439 | 5 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 2178 | 1.84 ms | 1.01 ms | 363.4 µs | 467.6 µs | 0.00 | 12.6 | 1.08 | 0.10, 0.08, 0.08 | 404, 354, 338 | 4 |
| oltp_update_index | 1 | InnoDB | 7913 | 126.4 µs | 94.9 µs | 17.2 µs | 14.3 µs | 0.00 | 6.0 | 1.03 | 0.05, 0.04, 0.04 | 18.5, 17.1, 16.1 | 0 |
| oltp_update_index | 1 | MySup | 8616 | 116.1 µs | 69.8 µs | 17.2 µs | 29.0 µs | 0.00 | 4.7 | 1.03 | 0.05, 0.05, 0.05 | 17.9, 17.4, 16.4 | 0 |
| oltp_update_index | 1 | InnoDB, binary log | 3395 | 294.5 µs | 171.2 µs | 21.2 µs | 102.1 µs | 0.00 | 17.0 | 3.22 | 0.06, 0.05, 0.05 | 24.2, 20.4, 19.5 | 0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 6739 | 148.4 µs | 107.0 µs | 18.0 µs | 23.4 µs | 0.00 | 8.1 | 1.04 | 0.06, 0.07, 0.06 | 18.1, 19.1, 16.9 | 0 |
| oltp_update_index | 1 | MySup, binary log | 3850 | 259.8 µs | 132.4 µs | 20.4 µs | 106.9 µs | 0.00 | 14.7 | 3.22 | 0.05, 0.05, 0.04 | 23.7, 19.8, 18.3 | 0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 7686 | 130.1 µs | 84.7 µs | 17.6 µs | 27.8 µs | 0.00 | 8.1 | 1.04 | 0.05, 0.05, 0.06 | 17.8, 17.5, 17.5 | 0 |
| oltp_update_index | 4 | InnoDB | 17361 | 230.4 µs | 112.2 µs | 22.4 µs | 95.9 µs | 0.00 | 6.0 | 0.72 | 0.10, 0.10, 0.08 | 23.7, 22.3, 21.3 | 0 |
| oltp_update_index | 4 | MySup | 19516 | 205.0 µs | 80.0 µs | 21.5 µs | 103.4 µs | 0.00 | 4.1 | 0.62 | 0.06, 0.05, 0.05 | 23.5, 21.4, 20.2 | 0 |
| oltp_update_index | 4 | InnoDB, binary log | 8948 | 447.0 µs | 171.5 µs | 23.5 µs | 252.1 µs | 0.00 | 11.9 | 2.33 | 0.06, 0.05, 0.05 | 26.1, 22.7, 22.2 | 0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 16178 | 247.3 µs | 118.6 µs | 22.4 µs | 106.3 µs | 0.00 | 7.7 | 0.73 | 0.17, 0.11, 0.09 | 23.8, 21.5, 21.9 | 0 |
| oltp_update_index | 4 | MySup, binary log | 8846 | 452.2 µs | 153.7 µs | 23.3 µs | 275.1 µs | 0.00 | 12.1 | 2.44 | 0.06, 0.05, 0.05 | 26, 22.4, 22.1 | 0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 17781 | 225.0 µs | 92.3 µs | 21.7 µs | 111.0 µs | 0.00 | 6.3 | 0.63 | 0.06, 0.06, 0.06 | 22.6, 21.5, 21 | 0 |
| oltp_update_non_index | 1 | InnoDB | 8685 | 115.1 µs | 70.3 µs | 17.7 µs | 27.1 µs | 0.00 | 4.5 | 1.03 | 0.04, 0.05, 0.04 | 18.2, 18.9, 16.3 | 0 |
| oltp_update_non_index | 1 | MySup | 8817 | 113.4 µs | 65.8 µs | 17.3 µs | 30.3 µs | 0.00 | 4.7 | 1.03 | 0.05, 0.05, 0.04 | 17.9, 17.6, 16.5 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log | 3701 | 270.2 µs | 131.0 µs | 21.9 µs | 117.3 µs | 0.00 | 14.0 | 3.20 | 0.05, 0.05, 0.04 | 23.6, 23.6, 18.9 | 0 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 7588 | 131.8 µs | 82.2 µs | 18.5 µs | 31.1 µs | 0.00 | 6.8 | 1.03 | 0.06, 0.07, 0.07 | 18.9, 20.2, 16.7 | 0 |
| oltp_update_non_index | 1 | MySup, binary log | 3375 | 296.3 µs | 137.7 µs | 23.7 µs | 135.0 µs | 0.00 | 14.9 | 3.25 | 0.05, 0.06, 0.04 | 26.2, 26.8, 19.4 | 0 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 7464 | 134.0 µs | 82.8 µs | 18.6 µs | 32.6 µs | 0.00 | 7.4 | 1.04 | 0.05, 0.06, 0.05 | 18.3, 21.1, 16.9 | 0 |
| oltp_update_non_index | 4 | InnoDB | 20937 | 191.1 µs | 78.3 µs | 22.1 µs | 90.6 µs | 0.00 | 3.0 | 0.65 | 0.05, 0.05, 0.05 | 21.9, 23, 21.5 | 0 |
| oltp_update_non_index | 4 | MySup | 21241 | 188.3 µs | 71.8 µs | 21.5 µs | 95.0 µs | 0.00 | 3.5 | 0.62 | 0.05, 0.05, 0.05 | 21.9, 21.7, 21 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log | 8532 | 468.8 µs | 149.1 µs | 24.9 µs | 294.8 µs | 0.00 | 10.5 | 2.32 | 0.05, 0.08, 0.05 | 24.5, 29.9, 22.3 | 0 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 19458 | 205.6 µs | 88.7 µs | 22.5 µs | 94.4 µs | 0.00 | 5.7 | 0.69 | 0.11, 0.08, 0.10 | 22, 23.5, 22 | 0 |
| oltp_update_non_index | 4 | MySup, binary log | 8675 | 461.1 µs | 153.6 µs | 24.2 µs | 283.4 µs | 0.00 | 12.2 | 2.44 | 0.05, 0.05, 0.05 | 24, 25.8, 22.9 | 0 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 18301 | 218.6 µs | 87.0 µs | 22.4 µs | 109.2 µs | 0.00 | 5.2 | 0.63 | 0.05, 0.06, 0.05 | 21.7, 23.9, 21.7 | 0 |
| oltp_insert | 1 | InnoDB | 8970 | 111.5 µs | 68.6 µs | 17.9 µs | 25.0 µs | 0.00 | 4.5 | 1.03 | 0.04, 0.04, 0.04 | 18.4, 18.3, 17 | 0 |
| oltp_insert | 1 | MySup | 8899 | 112.4 µs | 68.4 µs | 18.0 µs | 26.0 µs | 0.00 | 4.9 | 1.03 | 0.05, 0.04, 0.04 | 18.7, 18.1, 17.4 | 0 |
| oltp_insert | 1 | InnoDB, binary log | 4207 | 237.7 µs | 120.0 µs | 20.4 µs | 97.2 µs | 0.00 | 13.9 | 3.21 | 0.04, 0.04, 0.04 | 21.3, 19.4, 20.6 | 0 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 7836 | 127.6 µs | 78.0 µs | 18.8 µs | 30.8 µs | 0.00 | 6.5 | 1.03 | 0.06, 0.06, 0.08 | 18.7, 18.7, 19 | 0 |
| oltp_insert | 1 | MySup, binary log | 4309 | 232.1 µs | 121.5 µs | 20.0 µs | 90.5 µs | 0.00 | 14.7 | 3.21 | 0.04, 0.04, 0.04 | 19.9, 21.3, 18.9 | 0 |
| oltp_insert | 1 | MySup, binary log inside MySup | 8037 | 124.4 µs | 78.6 µs | 18.4 µs | 27.4 µs | 0.00 | 6.6 | 1.03 | 0.04, 0.05, 0.05 | 18.3, 18.8, 17.9 | 0 |
| oltp_insert | 4 | InnoDB | 21063 | 189.9 µs | 78.0 µs | 23.5 µs | 88.4 µs | 0.00 | 3.0 | 0.67 | 0.05, 0.05, 0.05 | 23.8, 23.5, 23.1 | 0 |
| oltp_insert | 4 | MySup | 20007 | 199.9 µs | 76.4 µs | 23.7 µs | 99.9 µs | 0.00 | 3.6 | 0.62 | 0.05, 0.05, 0.05 | 24, 24.1, 22.9 | 0 |
| oltp_insert | 4 | InnoDB, binary log | 9201 | 434.7 µs | 140.9 µs | 27.1 µs | 266.7 µs | 0.00 | 10.3 | 2.30 | 0.05, 0.06, 0.05 | 25.9, 30.4, 25.7 | 0 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 19547 | 204.6 µs | 86.0 µs | 23.9 µs | 94.8 µs | 0.00 | 5.1 | 0.68 | 0.09, 0.10, 0.07 | 23.9, 24.3, 23.4 | 0 |
| oltp_insert | 4 | MySup, binary log | 8987 | 445.1 µs | 150.3 µs | 26.4 µs | 268.4 µs | 0.00 | 11.6 | 2.45 | 0.05, 0.05, 0.05 | 25.9, 28.3, 25.4 | 0 |
| oltp_insert | 4 | MySup, binary log inside MySup | 18338 | 218.1 µs | 86.7 µs | 23.8 µs | 107.7 µs | 0.00 | 5.3 | 0.63 | 0.05, 0.06, 0.05 | 24, 24.7, 22.7 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 20676 | 1 | 37.3 µs | 0.00 | 0.0 | 0.08 | 5.7% | 390 |
| oltp_point_select | 1 | MySup | 22449 | 1 | 33.9 µs | 0.00 | 0.0 | 0.07 | 6.8% | 377 |
| oltp_point_select | 1 | MySup after M3 | 22729 | 1 | 33.3 µs | 0.00 | 0.0 | 0.08 | 8.3% | 366 |
| oltp_point_select | 4 | InnoDB | 220656 | 1 | 13.4 µs | 0.00 | 0.0 | 0.09 | 4.6% | 411 |
| oltp_point_select | 4 | MySup | 248541 | 1 | 11.4 µs | 0.00 | 0.0 | 0.08 | 4.7% | 402 |
| oltp_point_select | 4 | MySup after M3 | 249786 | 1 | 11.1 µs | 0.00 | 0.0 | 0.10 | 2.5% | 391 |
| sum100 | 1 | InnoDB | 12787 | 1 | 67.1 µs | 0.00 | 0.0 | 0.12 | 7.2% | 390 |
| sum100 | 1 | MySup | 14863 | 1 | 56.5 µs | 0.00 | 0.0 | 0.11 | 6.4% | 377 |
| sum100 | 1 | MySup after M3 | 14825 | 1 | 56.5 µs | 0.00 | 0.0 | 0.10 | 4.7% | 366 |
| sum100 | 4 | InnoDB | 91696 | 1 | 38.5 µs | 0.00 | 0.0 | 0.08 | 2.1% | 411 |
| sum100 | 4 | MySup | 117412 | 1 | 29.1 µs | 0.00 | 0.0 | 0.08 | 0.1% | 402 |
| sum100 | 4 | MySup after M3 | 121077 | 1 | 28.0 µs | 0.00 | 0.0 | 0.09 | 1.0% | 390 |
| range100 | 1 | InnoDB | 11153 | 1 | 73.4 µs | 0.00 | 0.0 | 0.14 | 5.3% | 390 |
| range100 | 1 | MySup | 12560 | 1 | 62.8 µs | 0.00 | 0.0 | 0.12 | 1.3% | 377 |
| range100 | 1 | MySup after M3 | 13156 | 1 | 59.8 µs | 0.00 | 0.0 | 0.13 | 7.8% | 366 |
| range100 | 4 | InnoDB | 77187 | 1 | 43.2 µs | 0.00 | 0.0 | 0.09 | 5.3% | 411 |
| range100 | 4 | MySup | 96426 | 1 | 32.9 µs | 0.00 | 0.0 | 0.09 | 0.5% | 402 |
| range100 | 4 | MySup after M3 | 98460 | 1 | 32.1 µs | 0.00 | 0.0 | 0.11 | 0.3% | 391 |
| oltp_read_only | 1 | InnoDB | 1005 | 16 | 788.0 µs | 0.00 | 0.0 | 1.31 | 1.9% | 411 |
| oltp_read_only | 1 | MySup | 1089 | 16 | 715.7 µs | 0.00 | 0.0 | 1.25 | 6.3% | 402 |
| oltp_read_only | 1 | MySup after M3 | 1124 | 16 | 694.5 µs | 0.00 | 0.0 | 1.22 | 5.8% | 391 |
| oltp_read_only | 4 | InnoDB | 7916 | 16 | 418.5 µs | 0.00 | 0.0 | 0.75 | 0.2% | 412 |
| oltp_read_only | 4 | MySup | 9201 | 16 | 349.8 µs | 0.00 | 0.0 | 0.81 | 0.4% | 402 |
| oltp_read_only | 4 | MySup after M3 | 9457 | 16 | 336.1 µs | 0.00 | 0.0 | 0.73 | 2.4% | 391 |
| select_random_points | 1 | InnoDB | 7827 | 1 | 113.4 µs | 0.00 | 0.0 | 0.21 | 9.0% | 412 |
| select_random_points | 1 | MySup | 11464 | 1 | 73.0 µs | 0.00 | 0.0 | 0.14 | 5.9% | 402 |
| select_random_points | 1 | MySup after M3 | 11602 | 1 | 71.0 µs | 0.00 | 0.0 | 0.14 | 8.2% | 391 |
| select_random_points | 4 | InnoDB | 41850 | 1 | 87.6 µs | 0.00 | 0.0 | 0.17 | 3.4% | 412 |
| select_random_points | 4 | MySup | 88221 | 1 | 37.8 µs | 0.00 | 0.0 | 0.11 | 4.1% | 402 |
| select_random_points | 4 | MySup after M3 | 88511 | 1 | 37.5 µs | 0.00 | 0.0 | 0.10 | 4.0% | 391 |
| select_random_ranges | 1 | InnoDB | 7880 | 1 | 113.8 µs | 0.00 | 0.0 | 0.19 | 5.0% | 411 |
| select_random_ranges | 1 | MySup | 10365 | 1 | 84.7 µs | 0.00 | 0.0 | 0.14 | 3.7% | 402 |
| select_random_ranges | 1 | MySup after M3 | 10247 | 1 | 85.2 µs | 0.00 | 0.0 | 0.15 | 6.7% | 391 |
| select_random_ranges | 4 | InnoDB | 41571 | 1 | 89.6 µs | 0.00 | 0.0 | 0.15 | 2.6% | 412 |
| select_random_ranges | 4 | MySup | 73736 | 1 | 48.0 µs | 0.00 | 0.0 | 0.11 | 3.0% | 402 |
| select_random_ranges | 4 | MySup after M3 | 74655 | 1 | 47.2 µs | 0.00 | 0.0 | 0.11 | 6.0% | 391 |
| oltp_write_only | 1 | InnoDB | 2347 | 6 | 289.6 µs | 0.00 | 7.1 | 0.72 | 10.0% | 425 |
| oltp_write_only | 1 | MySup | 2430 | 6 | 249.7 µs | 0.00 | 6.6 | 0.75 | 16.9% | 574 |
| oltp_write_only | 1 | InnoDB, binary log | 1481 | 6 | 402.8 µs | 0.00 | 20.0 | 1.27 | 22.9% | 538 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 2126 | 6 | 320.9 µs | 0.00 | 14.0 | 0.89 | 11.5% | 583 |
| oltp_write_only | 1 | MySup, binary log | 1557 | 6 | 332.9 µs | 0.00 | 20.0 | 1.12 | 19.1% | 645 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 2478 | 6 | 263.8 µs | 0.00 | 12.8 | 0.80 | 8.7% | 768 |
| oltp_write_only | 4 | InnoDB | 6633 | 6 | 284.8 µs | 0.00 | 5.9 | 1.18 | 16.7% | 429 |
| oltp_write_only | 4 | MySup | 7188 | 6 | 237.7 µs | 0.00 | 7.9 | 1.50 | 8.3% | 699 |
| oltp_write_only | 4 | InnoDB, binary log | 4525 | 6 | 390.6 µs | 0.00 | 17.0 | 1.61 | 8.1% | 770 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 6170 | 6 | 312.8 µs | 0.00 | 18.0 | 1.39 | 5.9% | 898 |
| oltp_write_only | 4 | MySup, binary log | 4701 | 6 | 355.6 µs | 0.00 | 21.4 | 1.79 | 0.7% | 956 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 6315 | 6 | 281.5 µs | 0.00 | 16.3 | 1.89 | 7.9% | 1285 |
| oltp_read_write | 1 | InnoDB | 644 | 20 | 1.18 ms | 0.00 | 9.7 | 2.22 | 3.4% | 416 |
| oltp_read_write | 1 | MySup | 672 | 20 | 1.09 ms | 0.00 | 7.3 | 2.39 | 3.7% | 438 |
| oltp_read_write | 1 | InnoDB, binary log | 548 | 20 | 1.31 ms | 0.00 | 22.7 | 2.71 | 3.2% | 458 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 618 | 20 | 1.24 ms | 0.00 | 16.5 | 2.14 | 9.3% | 463 |
| oltp_read_write | 1 | MySup, binary log | 585 | 20 | 1.20 ms | 0.00 | 23.3 | 2.48 | 5.3% | 537 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 648 | 20 | 1.15 ms | 0.00 | 14.3 | 2.43 | 9.2% | 542 |
| oltp_read_write | 4 | InnoDB | 2530 | 20 | 925.5 µs | 0.00 | 6.8 | 3.13 | 14.7% | 428 |
| oltp_read_write | 4 | MySup | 2478 | 20 | 909.2 µs | 0.00 | 6.4 | 3.07 | 21.7% | 580 |
| oltp_read_write | 4 | InnoDB, binary log | 1753 | 20 | 1.20 ms | 0.00 | 19.1 | 4.03 | 10.9% | 560 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 2481 | 20 | 959.5 µs | 0.00 | 13.4 | 3.19 | 9.5% | 611 |
| oltp_read_write | 4 | MySup, binary log | 1727 | 20 | 1.17 ms | 0.00 | 19.3 | 3.62 | 13.3% | 657 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 2178 | 20 | 1.01 ms | 0.00 | 12.6 | 3.30 | 16.3% | 727 |
| oltp_update_index | 1 | InnoDB | 7913 | 1 | 94.9 µs | 0.00 | 6.0 | 0.31 | 11.9% | 428 |
| oltp_update_index | 1 | MySup | 8616 | 1 | 69.8 µs | 0.00 | 4.7 | 0.26 | 2.3% | 585 |
| oltp_update_index | 1 | InnoDB, binary log | 3395 | 1 | 171.2 µs | 0.00 | 17.0 | 0.65 | 18.1% | 499 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 6739 | 1 | 107.0 µs | 0.00 | 8.1 | 0.37 | 18.6% | 571 |
| oltp_update_index | 1 | MySup, binary log | 3850 | 1 | 132.4 µs | 0.00 | 14.7 | 0.59 | 18.9% | 605 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 7686 | 1 | 84.7 µs | 0.00 | 8.1 | 0.31 | 11.0% | 805 |
| oltp_update_index | 4 | InnoDB | 17361 | 1 | 112.2 µs | 0.00 | 6.0 | 0.73 | 12.7% | 433 |
| oltp_update_index | 4 | MySup | 19516 | 1 | 80.0 µs | 0.00 | 4.1 | 0.56 | 23.0% | 715 |
| oltp_update_index | 4 | InnoDB, binary log | 8948 | 1 | 171.5 µs | 0.00 | 11.9 | 1.04 | 21.8% | 629 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 16178 | 1 | 118.6 µs | 0.00 | 7.7 | 0.74 | 15.4% | 777 |
| oltp_update_index | 4 | MySup, binary log | 8846 | 1 | 153.7 µs | 0.00 | 12.1 | 1.04 | 20.7% | 791 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 17781 | 1 | 92.3 µs | 0.00 | 6.3 | 0.74 | 10.1% | 1028 |
| oltp_update_non_index | 1 | InnoDB | 8685 | 1 | 70.3 µs | 0.00 | 4.5 | 0.25 | 18.3% | 410 |
| oltp_update_non_index | 1 | MySup | 8817 | 1 | 65.8 µs | 0.00 | 4.7 | 0.23 | 10.2% | 524 |
| oltp_update_non_index | 1 | InnoDB, binary log | 3701 | 1 | 131.0 µs | 0.00 | 14.0 | 0.73 | 21.3% | 505 |
| oltp_update_non_index | 1 | InnoDB, binary log inside InnoDB | 7588 | 1 | 82.2 µs | 0.00 | 6.8 | 0.35 | 22.4% | 607 |
| oltp_update_non_index | 1 | MySup, binary log | 3375 | 1 | 137.7 µs | 0.00 | 14.9 | 0.84 | 38.7% | 560 |
| oltp_update_non_index | 1 | MySup, binary log inside MySup | 7464 | 1 | 82.8 µs | 0.00 | 7.4 | 0.32 | 19.0% | 803 |
| oltp_update_non_index | 4 | InnoDB | 20937 | 1 | 78.3 µs | 0.00 | 3.0 | 0.38 | 9.5% | 411 |
| oltp_update_non_index | 4 | MySup | 21241 | 1 | 71.8 µs | 0.00 | 3.5 | 0.40 | 5.3% | 618 |
| oltp_update_non_index | 4 | InnoDB, binary log | 8532 | 1 | 149.1 µs | 0.00 | 10.5 | 1.06 | 48.8% | 674 |
| oltp_update_non_index | 4 | InnoDB, binary log inside InnoDB | 19458 | 1 | 88.7 µs | 0.00 | 5.7 | 0.39 | 12.5% | 916 |
| oltp_update_non_index | 4 | MySup, binary log | 8675 | 1 | 153.6 µs | 0.00 | 12.2 | 1.23 | 13.9% | 775 |
| oltp_update_non_index | 4 | MySup, binary log inside MySup | 18301 | 1 | 87.0 µs | 0.00 | 5.2 | 0.60 | 13.4% | 1089 |
| oltp_insert | 1 | InnoDB | 8970 | 1 | 68.6 µs | 0.00 | 4.5 | 0.22 | 5.8% | 492 |
| oltp_insert | 1 | MySup | 8899 | 1 | 68.4 µs | 0.00 | 4.9 | 0.22 | 8.0% | 582 |
| oltp_insert | 1 | InnoDB, binary log | 4207 | 1 | 120.0 µs | 0.00 | 13.9 | 0.53 | 7.7% | 542 |
| oltp_insert | 1 | InnoDB, binary log inside InnoDB | 7836 | 1 | 78.0 µs | 0.00 | 6.5 | 0.26 | 12.2% | 657 |
| oltp_insert | 1 | MySup, binary log | 4309 | 1 | 121.5 µs | 0.00 | 14.7 | 0.49 | 5.8% | 586 |
| oltp_insert | 1 | MySup, binary log inside MySup | 8037 | 1 | 78.6 µs | 0.00 | 6.6 | 0.30 | 6.0% | 793 |
| oltp_insert | 4 | InnoDB | 21063 | 1 | 78.0 µs | 0.00 | 3.0 | 0.37 | 0.7% | 584 |
| oltp_insert | 4 | MySup | 20007 | 1 | 76.4 µs | 0.00 | 3.6 | 0.46 | 5.9% | 760 |
| oltp_insert | 4 | InnoDB, binary log | 9201 | 1 | 140.9 µs | 0.00 | 10.3 | 0.89 | 22.6% | 710 |
| oltp_insert | 4 | InnoDB, binary log inside InnoDB | 19547 | 1 | 86.0 µs | 0.00 | 5.1 | 0.39 | 7.0% | 998 |
| oltp_insert | 4 | MySup, binary log | 8987 | 1 | 150.3 µs | 0.00 | 11.6 | 0.87 | 12.5% | 742 |
| oltp_insert | 4 | MySup, binary log inside MySup | 18338 | 1 | 86.7 µs | 0.00 | 5.3 | 0.63 | 8.2% | 1228 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| MySup | 301 | 315 | 1.68 |  | 9 | 1 | the C library's |
| MySup after M3 | 303 | 318 | 1.69 |  | 11 | 2 | the C library's |
| InnoDB, binary log | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| InnoDB, binary log inside InnoDB | 232 | 243 | 1.29 |  | 10 | 0 | the C library's |
| MySup, binary log | 301 | 315 | 1.68 |  | 9 | 1 | the C library's |
| MySup, binary log inside MySup | 301 | 315 | 1.68 |  | 9 | 1 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| mem/20261230T052809Z-cd77bac.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 6.90–9.33 | 36–49 |
| mem/20261230T073120Z-facdebc.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.92–9.64 | 34–50 |

## Under the memory limit

16,000,000 rows, engine cache 640 MiB, memory limit 1 GiB, REPEATABLE-READ.

### Server CPU per query, one client thread

Microseconds: the best tenth of measured seconds, with the median in brackets.

| Query | InnoDB | MySup | MySup ÷ InnoDB |
|---|---|---|---|
| Point select by primary key | 53.3 (56.7) | 50.9 (54.8) | 0.95× |
| SUM over a 100-row range | 109.3 (122.1) | 87.9 (95.5) | 0.80× |
| Return a 100-row range | 119.8 (123.0) | 97.0 (100.9) | 0.81× |

### Where a query's time goes, one client thread

Whole-run means. The two CPU columns, the client's and Neither add up to the wall time. Neither is time no one was on a CPU: the wait for the device, or for a wake-up. The device's own time in reads is beside it and is longer, because a request is still open while its thread is on the CPU sending and collecting it.

| Query | Arm | Wall | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| Point select by primary key | InnoDB | 98.0 µs | 24.2 µs | 32.5 µs | 16.4 µs | 25.0 µs | 40.4 µs | 0.85 | 13.5 | 753 |
| Point select by primary key | MySup | 90.0 µs | 20.6 µs | 33.8 µs | 16.2 µs | 19.4 µs | 34.1 µs | 0.74 | 3.0 | 1024 |
| SUM over a 100-row range | InnoDB | 208.4 µs | 65.7 µs | 53.4 µs | 19.8 µs | 69.5 µs | 95.3 µs | 1.98 | 31.6 | 753 |
| SUM over a 100-row range | MySup | 144.7 µs | 50.9 µs | 44.6 µs | 16.9 µs | 32.3 µs | 57.1 µs | 1.01 | 16.3 | 1024 |
| Return a 100-row range | InnoDB | 220.5 µs | 66.8 µs | 57.1 µs | 25.4 µs | 71.2 µs | 97.3 µs | 1.98 | 31.6 | 753 |
| Return a 100-row range | MySup | 161.4 µs | 51.7 µs | 49.9 µs | 23.8 µs | 36.0 µs | 62.1 µs | 1.03 | 16.3 | 1024 |

### Where a query's time goes, 4 client threads

Per query, not per event. Thread time is the client threads' seconds over the queries they finished. Neither is the part of it no one was on a CPU for.

| Query | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | InnoDB | 126.2 µs | 25.4 µs | 26.5 µs | 16.6 µs | 57.7 µs | 54.0 µs | 0.84 | 13.4 | 776 |
| oltp_point_select | MySup | 116.0 µs | 21.2 µs | 30.8 µs | 16.8 µs | 47.3 µs | 42.2 µs | 0.75 | 3.0 | 1024 |
| sum100 | InnoDB | 282.0 µs | 73.2 µs | 52.9 µs | 23.4 µs | 132.5 µs | 124.4 µs | 1.97 | 31.5 | 776 |
| sum100 | MySup | 223.9 µs | 55.5 µs | 57.8 µs | 25.6 µs | 85.1 µs | 77.7 µs | 1.03 | 16.4 | 1024 |
| range100 | InnoDB | 275.5 µs | 72.7 µs | 50.5 µs | 27.3 µs | 124.9 µs | 117.8 µs | 1.97 | 31.5 | 776 |
| range100 | MySup | 225.8 µs | 54.7 µs | 56.3 µs | 29.4 µs | 85.4 µs | 75.9 µs | 1.03 | 16.4 | 1024 |
| oltp_read_only | InnoDB | 164.6 µs | 42.5 µs | 33.2 µs | 20.3 µs | 68.7 µs | 58.8 µs | 1.01 | 16.1 | 777 |
| oltp_read_only | MySup | 150.5 µs | 36.3 µs | 37.6 µs | 21.4 µs | 55.3 µs | 48.4 µs | 0.80 | 6.0 | 1024 |
| select_random_points | InnoDB | 1.15 ms | 241.0 µs | 165.4 µs | 37.0 µs | 703.3 µs | 725.5 µs | 10.31 | 165.0 | 777 |
| select_random_points | MySup | 897.8 µs | 177.1 µs | 213.0 µs | 37.0 µs | 470.7 µs | 491.4 µs | 8.59 | 34.4 | 1024 |
| select_random_ranges | InnoDB | 122.6 µs | 113.7 µs | 0.6 µs | 7.6 µs | 0.8 µs | 0.0 µs | 0.00 | 0.0 | 777 |
| select_random_ranges | MySup | 86.9 µs | 77.0 µs | 2.5 µs | 7.0 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 | 1024 |

### sysbench throughput

Transactions per second. Reads: the best tenth of measured seconds, median in brackets. Writes: the whole run's mean, median second in brackets.

| Test | Threads | InnoDB tps | MySup tps | against InnoDB | InnoDB, binary log tps | against InnoDB | InnoDB, binary log inside InnoDB tps | against InnoDB, binary log | MySup, binary log tps | against InnoDB, binary log | MySup, binary log inside MySup tps | against InnoDB, binary log inside InnoDB |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | 11405 (10360) | 12748 (11046) | +12% |  |  |  |  |  |  |  |  |
| oltp_point_select | 4 | 35128 (30676) | 39305 (32905) | +12% |  |  |  |  |  |  |  |  |
| sum100 | 1 | 5896 (4603) | 7936 (7052) | +35% |  |  |  |  |  |  |  |  |
| sum100 | 4 | 15247 (14588) | 19741 (18213) | +29% |  |  |  |  |  |  |  |  |
| range100 | 1 | 4965 (4619) | 6741 (6223) | +36% |  |  |  |  |  |  |  |  |
| range100 | 4 | 15340 (14538) | 18794 (17854) | +23% |  |  |  |  |  |  |  |  |
| oltp_read_only | 1 | 495 (465) | 579 (549) | +17% |  |  |  |  |  |  |  |  |
| oltp_read_only | 4 | 1621 (1501) | 1803 (1671) | +11% |  |  |  |  |  |  |  |  |
| select_random_points | 1 | 1185 (1076) | 1635 (1268) | +38% |  |  |  |  |  |  |  |  |
| select_random_points | 4 | 4043 (3625) | 5161 (4449) | +28% |  |  |  |  |  |  |  |  |
| select_random_ranges | 1 | 6484 (6331) | 7722 (7547) | +19% |  |  |  |  |  |  |  |  |
| select_random_ranges | 4 | 34669 (32454) | 47610 (46318) | +37% |  |  |  |  |  |  |  |  |
| oltp_write_only | 1 | 1303 (1297) | 1638 (1650) | +26% | 1017 (982) | -22% | 1218 (1191) | +20% | 1054 (1025) | +4% | 1559 (1507) | +28% |
| oltp_write_only | 4 | 2123 (1598) | 5132 (5178) | +142% | 2731 (2794) | +29% | 2840 (2943) | +4% | 3495 (3463) | +28% | 4253 (4425) | +50% |
| oltp_read_write | 1 | 295 (300) | 383 (384) | +30% | 253 (248) | -14% | 274 (279) | +8% | 311 (311) | +23% | 378 (396) | +38% |
| oltp_read_write | 4 | 814 (789) | 1153 (1153) | +42% | 804 (806) | -1% | 815 (789) | +1% | 1031 (995) | +28% | 1051 (1045) | +29% |
| oltp_update_index | 1 | 3029 (3033) | 5204 (5136) | +72% | 2079 (2043) | -31% | 3057 (2998) | +47% | 2590 (2530) | +25% | 4885 (4856) | +60% |
| oltp_update_index | 4 | 5190 (4275) | 14398 (14738) | +177% | 5393 (5455) | +4% | 5532 (5971) | +3% | 7403 (7636) | +37% | 11597 (12164) | +110% |

### Against InnoDB and InnoDB, binary log and InnoDB, binary log inside InnoDB, pass by pass

Throughput against the rival's in the same pass. A pass measures each arm once, one after the other.

| Test | Threads | Arm | All passes | Pass 1 | Pass 2 | Pass 3 |
|---|---|---|---|---|---|---|
| oltp_point_select | 1 | MySup | +12% | +13% | +7% |  |
| oltp_point_select | 4 | MySup | +12% | +12% | +8% |  |
| sum100 | 1 | MySup | +35% | +36% | +47% |  |
| sum100 | 4 | MySup | +29% | +23% | +30% |  |
| range100 | 1 | MySup | +36% | +30% | +42% |  |
| range100 | 4 | MySup | +23% | +25% | +21% |  |
| oltp_read_only | 1 | MySup | +17% | +16% | +22% |  |
| oltp_read_only | 4 | MySup | +11% | +11% | +8% |  |
| select_random_points | 1 | MySup | +38% | +21% | +48% |  |
| select_random_points | 4 | MySup | +28% | +25% | +28% |  |
| select_random_ranges | 1 | MySup | +19% | +20% | +18% |  |
| select_random_ranges | 4 | MySup | +37% | +46% | +36% |  |
| oltp_write_only | 1 | MySup | +26% | +29% | +27% | +23% |
| oltp_write_only | 1 | InnoDB, binary log | -22% | -18% | -27% | -21% |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | +20% | +24% | +11% | +23% |
| oltp_write_only | 1 | MySup, binary log | +4% | +14% | -14% | +10% |
| oltp_write_only | 1 | MySup, binary log inside MySup | +28% | +34% | +30% | +23% |
| oltp_write_only | 4 | MySup | +142% | +160% | +90% | +214% |
| oltp_write_only | 4 | InnoDB, binary log | +29% | +51% | -16% | +84% |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | +4% | +4% | -1% | +8% |
| oltp_write_only | 4 | MySup, binary log | +28% | +15% | +41% | +29% |
| oltp_write_only | 4 | MySup, binary log inside MySup | +50% | +39% | +76% | +40% |
| oltp_read_write | 1 | MySup | +30% | +25% | +36% | +28% |
| oltp_read_write | 1 | InnoDB, binary log | -14% | -25% | +0% | -18% |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | +8% | +47% | -4% | -10% |
| oltp_read_write | 1 | MySup, binary log | +23% | +38% | +13% | +22% |
| oltp_read_write | 1 | MySup, binary log inside MySup | +38% | +31% | +42% | +42% |
| oltp_read_write | 4 | MySup | +42% | +36% | +38% | +54% |
| oltp_read_write | 4 | InnoDB, binary log | -1% | -5% | -5% | +8% |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | +1% | -1% | +5% | -1% |
| oltp_read_write | 4 | MySup, binary log | +28% | +25% | +36% | +23% |
| oltp_read_write | 4 | MySup, binary log inside MySup | +29% | +30% | +29% | +28% |
| oltp_update_index | 1 | MySup | +72% | +48% | +89% | +80% |
| oltp_update_index | 1 | InnoDB, binary log | -31% | -40% | -31% | -23% |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | +47% | +51% | +52% | +39% |
| oltp_update_index | 1 | MySup, binary log | +25% | +36% | +13% | +24% |
| oltp_update_index | 1 | MySup, binary log inside MySup | +60% | +56% | +55% | +66% |
| oltp_update_index | 4 | MySup | +177% | +274% | +289% | +75% |
| oltp_update_index | 4 | InnoDB, binary log | +4% | +37% | +48% | -34% |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | +3% | +3% | -33% | +41% |
| oltp_update_index | 4 | MySup, binary log | +37% | +35% | +39% | +38% |
| oltp_update_index | 4 | MySup, binary log inside MySup | +110% | +102% | +194% | +72% |

### By turns

The arms' servers up together, a run of each arm a round, seconds apart. Transactions per second are the mean of the runs; the ratios are the geometric mean of the rounds' own, with its 95% interval.

| Test | Threads | Rounds | MySup tps | InnoDB tps | MySup against InnoDB |
|---|---|---|---|---|---|
| oltp_point_select | 1 | 12 | 11113 | 10204 | +8.7% [+6.1%, +11.4%] |
| sum100 | 1 | 12 | 6909 | 4799 | +44.9% [+38.3%, +51.8%] |
| range100 | 1 | 12 | 6195 | 4535 | +36.9% [+31.4%, +42.5%] |
| sum100 | 4 | 12 | 17863 | 14183 | +25.8% [+21.3%, +30.4%] |
| range100 | 4 | 12 | 17716 | 14520 | +21.9% [+18.6%, +25.3%] |
| oltp_point_select | 4 | 12 | 34485 | 31706 | +8.7% [+3.8%, +13.7%] |
| oltp_read_only | 1 | 12 | 547 | 462 | +18.5% [+14.8%, +22.3%] |
| oltp_read_only | 4 | 12 | 1661 | 1519 | +9.3% [+7.1%, +11.6%] |
| select_random_points | 1 | 12 | 1317 | 1048 | +25.0% [+17.8%, +32.7%] |
| select_random_points | 4 | 12 | 4455 | 3488 | +28.2% [+22.3%, +34.4%] |
| select_random_ranges | 1 | 12 | 7539 | 6303 | +19.6% [+17.8%, +21.5%] |
| select_random_ranges | 4 | 12 | 46019 | 32624 | +41.2% [+37.0%, +45.5%] |

Where a query's time goes in those runs, per query:

| Test | Threads | Arm | Thread time | Server user | Server kernel | Client CPU | Neither | Device time in reads | Disk reads | KiB read |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 98.0 µs | 24.2 µs | 32.5 µs | 16.4 µs | 25.0 µs | 40.4 µs | 0.85 | 13.5 |
| oltp_point_select | 1 | MySup | 90.0 µs | 20.6 µs | 33.8 µs | 16.2 µs | 19.4 µs | 34.1 µs | 0.74 | 3.0 |
| sum100 | 1 | InnoDB | 208.4 µs | 65.7 µs | 53.4 µs | 19.8 µs | 69.5 µs | 95.3 µs | 1.98 | 31.6 |
| sum100 | 1 | MySup | 144.7 µs | 50.9 µs | 44.6 µs | 16.9 µs | 32.3 µs | 57.1 µs | 1.01 | 16.3 |
| range100 | 1 | InnoDB | 220.5 µs | 66.8 µs | 57.1 µs | 25.4 µs | 71.2 µs | 97.3 µs | 1.98 | 31.6 |
| range100 | 1 | MySup | 161.4 µs | 51.7 µs | 49.9 µs | 23.8 µs | 36.0 µs | 62.1 µs | 1.03 | 16.3 |
| sum100 | 4 | InnoDB | 282.0 µs | 73.2 µs | 52.9 µs | 23.4 µs | 132.5 µs | 124.4 µs | 1.97 | 31.5 |
| sum100 | 4 | MySup | 223.9 µs | 55.5 µs | 57.8 µs | 25.6 µs | 85.1 µs | 77.7 µs | 1.03 | 16.4 |
| range100 | 4 | InnoDB | 275.5 µs | 72.7 µs | 50.5 µs | 27.3 µs | 124.9 µs | 117.8 µs | 1.97 | 31.5 |
| range100 | 4 | MySup | 225.8 µs | 54.7 µs | 56.3 µs | 29.4 µs | 85.4 µs | 75.9 µs | 1.03 | 16.4 |
| oltp_point_select | 4 | InnoDB | 126.2 µs | 25.4 µs | 26.5 µs | 16.6 µs | 57.7 µs | 54.0 µs | 0.84 | 13.4 |
| oltp_point_select | 4 | MySup | 116.0 µs | 21.2 µs | 30.8 µs | 16.8 µs | 47.3 µs | 42.2 µs | 0.75 | 3.0 |
| oltp_read_only | 1 | InnoDB | 135.4 µs | 41.0 µs | 37.9 µs | 19.3 µs | 37.2 µs | 52.7 µs | 1.01 | 16.1 |
| oltp_read_only | 1 | MySup | 114.2 µs | 34.6 µs | 38.2 µs | 18.1 µs | 23.4 µs | 46.0 µs | 0.81 | 5.9 |
| oltp_read_only | 4 | InnoDB | 164.6 µs | 42.5 µs | 33.2 µs | 20.3 µs | 68.7 µs | 58.8 µs | 1.01 | 16.1 |
| oltp_read_only | 4 | MySup | 150.5 µs | 36.3 µs | 37.6 µs | 21.4 µs | 55.3 µs | 48.4 µs | 0.80 | 6.0 |
| select_random_points | 1 | InnoDB | 953.9 µs | 213.9 µs | 246.0 µs | 45.4 µs | 448.7 µs | 594.5 µs | 12.49 | 199.8 |
| select_random_points | 1 | MySup | 759.3 µs | 164.0 µs | 229.9 µs | 41.3 µs | 324.1 µs | 436.9 µs | 9.09 | 36.4 |
| select_random_points | 4 | InnoDB | 1.15 ms | 241.0 µs | 165.4 µs | 37.0 µs | 703.3 µs | 725.5 µs | 10.31 | 165.0 |
| select_random_points | 4 | MySup | 897.8 µs | 177.1 µs | 213.0 µs | 37.0 µs | 470.7 µs | 491.4 µs | 8.59 | 34.4 |
| select_random_ranges | 1 | InnoDB | 158.7 µs | 126.1 µs | 18.4 µs | 20.1 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 1 | MySup | 132.7 µs | 99.4 µs | 21.8 µs | 19.5 µs | 0.0 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | InnoDB | 122.6 µs | 113.7 µs | 0.6 µs | 7.6 µs | 0.8 µs | 0.0 µs | 0.00 | 0.0 |
| select_random_ranges | 4 | MySup | 86.9 µs | 77.0 µs | 2.5 µs | 7.0 µs | 0.4 µs | 0.0 µs | 0.00 | 0.0 |

### What supdb's controller did, cell by cell

In the order the cells ran. The cells of a pass share one server start, so the controller comes to each with what the cells before it left. tps and the per-query counts are of the cell's measured runs together. The phase, the exits and the three costs are as they stood when its last run ended: E1 is the model saying the store fits, E2 a trial of the raw form that found it fits, E3 the form not repaying its CPU.

| Run | Arm | Pass | Test | Threads | tps | Disk reads per query | Point reads and counts the compact form answered, per query | Scans it served, per query | Phase and form at the end | Times it has left the compact form: E1, E2, E3 | A fault, as it prices one | A read that hits | A read through the compact form |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| limit/20261230T021410Z-33920b8.json | MySup | 1 | oltp_write_only | 1 | 1392 | 0.44 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 38.6 µs | 15.6 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 1 | oltp_write_only | 4 | 4838 | 0.47 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 28.5 µs | 14.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 1 | oltp_update_index | 1 | 4735 | 0.90 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 14.5 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 1 | oltp_update_index | 4 | 14837 | 0.96 | 1.45 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 25.3 µs | 13.4 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 1 | oltp_read_write | 1 | 363 | 0.77 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 21.9 µs | 15.5 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 1 | oltp_read_write | 4 | 1099 | 0.79 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 28.3 µs | 13.0 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 2 | oltp_write_only | 1 | 1621 | 0.44 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 35.0 µs | 15.4 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 2 | oltp_write_only | 4 | 5521 | 0.46 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 26.5 µs | 13.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 2 | oltp_update_index | 1 | 5256 | 0.91 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 25.5 µs | 12.3 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 2 | oltp_update_index | 4 | 14706 | 0.96 | 1.45 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 23.8 µs | 12.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 2 | oltp_read_write | 1 | 396 | 0.77 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 29.5 µs | 15.1 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 2 | oltp_read_write | 4 | 1266 | 0.79 | 0.68 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 33.6 µs | 12.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 3 | oltp_write_only | 1 | 1899 | 0.44 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 32.6 µs | 13.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 3 | oltp_write_only | 4 | 5038 | 0.46 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 26.2 µs | 13.4 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 3 | oltp_update_index | 1 | 5620 | 0.91 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 27.2 µs | 12.3 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 3 | oltp_update_index | 4 | 13651 | 0.96 | 1.45 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 23.6 µs | 13.0 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 3 | oltp_read_write | 1 | 388 | 0.77 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 24.8 µs | 15.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup | 3 | oltp_read_write | 4 | 1095 | 0.78 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 23.3 µs | 13.6 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 1 | oltp_write_only | 1 | 1010 | 0.46 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 16.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 1 | oltp_write_only | 4 | 3234 | 0.48 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 34.5 µs | 15.4 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 1 | oltp_update_index | 1 | 2602 | 0.95 | 1.48 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 30.6 µs | 15.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 1 | oltp_update_index | 4 | 7310 | 0.99 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 25.5 µs | 13.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 1 | oltp_read_write | 1 | 301 | 0.77 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 33.0 µs | 15.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 1 | oltp_read_write | 4 | 964 | 0.79 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | none | 14.4 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 2 | oltp_write_only | 1 | 803 | 0.46 | 0.66 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 29.7 µs | 17.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 2 | oltp_write_only | 4 | 3432 | 0.48 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 15.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 2 | oltp_update_index | 1 | 2174 | 0.95 | 1.48 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 27.7 µs | 16.3 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 2 | oltp_update_index | 4 | 7800 | 0.99 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 24.8 µs | 13.5 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 2 | oltp_read_write | 1 | 329 | 0.78 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 26.6 µs | 15.6 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 2 | oltp_read_write | 4 | 1189 | 0.80 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 24.4 µs | 13.0 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 3 | oltp_write_only | 1 | 1350 | 0.47 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 28.4 µs | 14.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 3 | oltp_write_only | 4 | 3821 | 0.49 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 28.1 µs | 14.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 3 | oltp_update_index | 1 | 2995 | 0.95 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 26.2 µs | 14.3 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 3 | oltp_update_index | 4 | 7099 | 1.00 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 28.9 µs | 13.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 3 | oltp_read_write | 1 | 303 | 0.78 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 27.8 µs | 14.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log | 3 | oltp_read_write | 4 | 941 | 0.79 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 22.0 µs | 13.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 1 | oltp_write_only | 1 | 1479 | 0.48 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 34.8 µs | 16.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 1 | oltp_write_only | 4 | 4072 | 0.52 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 26.6 µs | 15.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 1 | oltp_update_index | 1 | 4524 | 0.99 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 21.8 µs | 15.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 1 | oltp_update_index | 4 | 11264 | 1.07 | 1.46 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 25.5 µs | 14.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 1 | oltp_read_write | 1 | 421 | 0.78 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 27.9 µs | 15.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 1 | oltp_read_write | 4 | 991 | 0.82 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 25.7 µs | 14.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 2 | oltp_write_only | 1 | 1347 | 0.48 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 27.1 µs | 16.5 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 2 | oltp_write_only | 4 | 4255 | 0.52 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | none | 15.5 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 2 | oltp_update_index | 1 | 4532 | 1.00 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 29.6 µs | 14.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 2 | oltp_update_index | 4 | 11007 | 1.08 | 1.46 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 24.5 µs | 14.1 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 2 | oltp_read_write | 1 | 396 | 0.78 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 26.3 µs | 15.9 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 2 | oltp_read_write | 4 | 1189 | 0.82 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 23.7 µs | 13.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 3 | oltp_write_only | 1 | 1851 | 0.49 | 0.65 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 25.2 µs | 14.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 3 | oltp_write_only | 4 | 4431 | 0.52 | 0.64 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 30.0 µs | 15.8 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 3 | oltp_update_index | 1 | 5599 | 1.00 | 1.47 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 31.0 µs | 13.7 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 3 | oltp_update_index | 4 | 12521 | 1.07 | 1.45 | 0.00 | COMPACT: compact | 0, 0, 0 | none | 24.8 µs | 14.2 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 3 | oltp_read_write | 1 | 317 | 0.78 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 25.0 µs | 16.3 µs |
| limit/20261230T021410Z-33920b8.json | MySup, binary log inside MySup | 3 | oltp_read_write | 4 | 973 | 0.81 | 0.69 | 0.20 | COMPACT: compact | 0, 0, 0 | none | 30.2 µs | 15.0 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | oltp_point_select | 1 | 12246 | 0.74 | 0.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 27.4 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | sum100 | 1 | 7654 | 1.01 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 27.3 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | range100 | 1 | 6097 | 1.04 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 27.4 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | sum100 | 4 | 16530 | 1.04 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 29.3 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | range100 | 4 | 17016 | 1.03 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 30.8 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | oltp_point_select | 4 | 33752 | 0.75 | 0.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 45.5 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | oltp_read_only | 1 | 542 | 0.81 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 45.2 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | oltp_read_only | 4 | 1638 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 46.9 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | select_random_points | 1 | 1173 | 9.19 | 19.85 | 10.00 | COMPACT: compact | 0, 0, 0 | 45.5 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | select_random_points | 4 | 4302 | 8.55 | 19.85 | 10.00 | COMPACT: compact | 0, 0, 0 | 48.8 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | select_random_ranges | 1 | 7481 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 48.7 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 1 | select_random_ranges | 4 | 45644 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 48.6 µs | 2.0 µs | 1.1 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | oltp_point_select | 1 | 9979 | 0.74 | 0.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 44.2 µs | none | 13.5 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | sum100 | 1 | 6165 | 1.01 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 43.8 µs | none | 13.5 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | range100 | 1 | 6293 | 1.01 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 43.5 µs | none | 13.5 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | sum100 | 4 | 19197 | 1.03 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 44.2 µs | none | 13.5 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | range100 | 4 | 18416 | 1.03 | 0.00 | 0.99 | COMPACT: compact | 0, 0, 0 | 44.8 µs | none | 13.5 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | oltp_point_select | 4 | 35218 | 0.75 | 0.99 | 0.00 | COMPACT: compact | 0, 0, 0 | 48.8 µs | none | 10.8 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | oltp_read_only | 1 | 552 | 0.81 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 47.9 µs | none | 10.8 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | oltp_read_only | 4 | 1684 | 0.80 | 0.62 | 0.25 | COMPACT: compact | 0, 0, 0 | 48.7 µs | none | 10.8 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | select_random_points | 1 | 1461 | 9.01 | 19.89 | 10.00 | COMPACT: compact | 0, 0, 0 | 45.2 µs | none | 2.3 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | select_random_points | 4 | 4608 | 8.63 | 19.86 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.4 µs | none | 2.3 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | select_random_ranges | 1 | 7596 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.3 µs | none | 2.3 µs |
| limit/20261230T081612Z-952cfae.json | MySup | 2 | select_random_ranges | 4 | 46395 | 0.00 | 0.00 | 10.00 | COMPACT: compact | 0, 0, 0 | 49.2 µs | none | 2.3 µs |

### Where a write's time goes

Whole-run means per event. What sysbench does for an event is the same in every pass, so where its CPU time goes up from one pass of an arm to another, the machine was slower. Between arms, one that keeps it waiting longer costs it some 15% more.

| Test | Threads | Arm | tps | Thread time per event | Server CPU | Client CPU | Neither (waiting) | Device flushes per event | KiB written per event | Disk writes per event | Disk ms per write, by pass | Client CPU µs, by pass | Errors sysbench retried |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| oltp_write_only | 1 | InnoDB | 1303 | 767.3 µs | 518.2 µs | 108.6 µs | 140.5 µs | 0.00 | 118.5 | 4.43 | 0.85, 0.78, 0.80 | 125, 113, 92.8 | 0 |
| oltp_write_only | 1 | MySup | 1638 | 610.6 µs | 335.0 µs | 105.2 µs | 170.5 µs | 0.00 | 6.4 | 1.15 | 0.09, 0.07, 0.06 | 119, 107, 93.8 | 0 |
| oltp_write_only | 1 | InnoDB, binary log | 1017 | 983.4 µs | 614.8 µs | 111.5 µs | 257.1 µs | 0.00 | 129.6 | 6.92 | 0.57, 0.55, 0.52 | 125, 123, 92.6 | 0 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 1218 | 821.3 µs | 565.2 µs | 111.2 µs | 144.8 µs | 0.00 | 124.6 | 4.51 | 0.90, 0.85, 0.74 | 122, 127, 92.3 | 0 |
| oltp_write_only | 1 | MySup, binary log | 1054 | 948.3 µs | 468.2 µs | 117.2 µs | 363.0 µs | 0.00 | 20.7 | 3.76 | 0.07, 0.09, 0.05 | 124, 147, 94.3 | 0 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 1559 | 641.5 µs | 372.7 µs | 103.1 µs | 165.7 µs | 0.00 | 13.7 | 1.17 | 0.08, 0.09, 0.06 | 109, 115, 89.6 | 0 |
| oltp_write_only | 4 | InnoDB | 2123 | 1.88 ms | 535.1 µs | 118.7 µs | 1.23 ms | 0.00 | 122.3 | 4.44 | 3.62, 1.21, 4.25 | 118, 119, 118 | 0 |
| oltp_write_only | 4 | MySup | 5132 | 779.4 µs | 331.7 µs | 111.2 µs | 336.5 µs | 0.00 | 6.0 | 0.98 | 0.07, 0.06, 0.07 | 114, 105, 115 | 0 |
| oltp_write_only | 4 | InnoDB, binary log | 2731 | 1.46 ms | 600.4 µs | 120.9 µs | 743.2 µs | 0.00 | 132.6 | 6.74 | 0.57, 0.68, 0.55 | 123, 127, 114 | 0 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 2840 | 1.41 ms | 569.2 µs | 130.4 µs | 708.7 µs | 0.00 | 125.3 | 4.42 | 0.86, 1.77, 0.99 | 135, 137, 121 | 0 |
| oltp_write_only | 4 | MySup, binary log | 3495 | 1.14 ms | 465.4 µs | 121.7 µs | 557.3 µs | 0.00 | 19.3 | 3.35 | 0.07, 0.06, 0.06 | 128, 128, 111 | 0 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 4253 | 940.6 µs | 412.1 µs | 121.4 µs | 407.1 µs | 0.00 | 16.5 | 1.01 | 0.09, 0.08, 0.08 | 125, 118, 121 | 0 |
| oltp_read_write | 1 | InnoDB | 295 | 3.39 ms | 2.13 ms | 387.4 µs | 872.4 µs | 0.00 | 206.1 | 7.82 | 0.85, 0.75, 0.76 | 400, 394, 369 | 0 |
| oltp_read_write | 1 | MySup | 383 | 2.61 ms | 1.60 ms | 366.8 µs | 641.5 µs | 0.00 | 8.4 | 1.64 | 0.07, 0.09, 0.09 | 403, 348, 352 | 0 |
| oltp_read_write | 1 | InnoDB, binary log | 253 | 3.95 ms | 2.42 ms | 430.4 µs | 1.10 ms | 0.00 | 222.2 | 10.56 | 0.63, 0.62, 0.60 | 507, 366, 438 | 0 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 274 | 3.64 ms | 2.30 ms | 410.0 µs | 933.0 µs | 0.00 | 211.2 | 7.93 | 0.77, 0.76, 0.79 | 356, 400, 500 | 0 |
| oltp_read_write | 1 | MySup, binary log | 311 | 3.22 ms | 1.88 ms | 421.0 µs | 911.6 µs | 0.00 | 22.1 | 4.12 | 0.06, 0.08, 0.08 | 470, 378, 419 | 0 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 378 | 2.64 ms | 1.66 ms | 367.5 µs | 614.8 µs | 0.00 | 12.6 | 1.65 | 0.06, 0.09, 0.08 | 344, 344, 428 | 0 |
| oltp_read_write | 4 | InnoDB | 814 | 4.91 ms | 2.20 ms | 443.4 µs | 2.27 ms | 0.00 | 199.1 | 7.00 | 0.81, 0.82, 0.95 | 462, 388, 493 | 0 |
| oltp_read_write | 4 | MySup | 1153 | 3.47 ms | 1.73 ms | 437.6 µs | 1.31 ms | 0.00 | 6.6 | 1.21 | 0.08, 0.06, 0.09 | 451, 423, 441 | 0 |
| oltp_read_write | 4 | InnoDB, binary log | 804 | 4.97 ms | 2.26 ms | 434.6 µs | 2.28 ms | 0.00 | 214.9 | 9.61 | 0.61, 0.58, 0.68 | 457, 417, 432 | 0 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 815 | 4.91 ms | 2.27 ms | 452.8 µs | 2.19 ms | 0.00 | 189.0 | 6.67 | 0.82, 0.80, 0.83 | 471, 388, 512 | 0 |
| oltp_read_write | 4 | MySup, binary log | 1031 | 3.88 ms | 1.90 ms | 460.7 µs | 1.51 ms | 0.00 | 20.5 | 3.72 | 0.07, 0.06, 0.07 | 489, 394, 515 | 0 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 1051 | 3.81 ms | 1.87 ms | 464.3 µs | 1.47 ms | 0.00 | 15.5 | 1.24 | 0.11, 0.07, 0.10 | 488, 425, 488 | 0 |
| oltp_update_index | 1 | InnoDB | 3029 | 330.1 µs | 264.7 µs | 22.5 µs | 42.9 µs | 0.00 | 60.2 | 2.49 | 0.70, 0.64, 0.67 | 20.7, 25.5, 21.7 | 0 |
| oltp_update_index | 1 | MySup | 5204 | 192.2 µs | 104.2 µs | 18.6 µs | 69.4 µs | 0.00 | 5.4 | 1.05 | 0.06, 0.05, 0.05 | 21, 18.2, 16.9 | 0 |
| oltp_update_index | 1 | InnoDB, binary log | 2079 | 481.0 µs | 325.8 µs | 24.9 µs | 130.4 µs | 0.00 | 64.1 | 4.44 | 0.40, 0.35, 0.31 | 27.5, 26.1, 21.8 | 0 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 3057 | 327.1 µs | 266.7 µs | 21.6 µs | 38.8 µs | 0.00 | 55.1 | 2.28 | 0.59, 0.63, 0.63 | 24.1, 23.2, 18.2 | 0 |
| oltp_update_index | 1 | MySup, binary log | 2590 | 386.0 µs | 172.9 µs | 23.5 µs | 189.7 µs | 0.00 | 15.2 | 3.24 | 0.05, 0.06, 0.05 | 24.2, 26.7, 20.4 | 0 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 4885 | 204.7 µs | 117.9 µs | 18.8 µs | 67.9 µs | 0.00 | 7.4 | 1.06 | 0.06, 0.05, 0.04 | 20.1, 21.2, 15.9 | 0 |
| oltp_update_index | 4 | InnoDB | 5190 | 770.7 µs | 272.6 µs | 22.9 µs | 475.2 µs | 0.00 | 52.9 | 2.14 | 3.52, 3.97, 0.65 | 24.4, 23.5, 21.9 | 0 |
| oltp_update_index | 4 | MySup | 14398 | 277.8 µs | 107.8 µs | 21.7 µs | 148.3 µs | 0.00 | 3.8 | 0.73 | 0.05, 0.05, 0.06 | 21.6, 21.7, 21.9 | 0 |
| oltp_update_index | 4 | InnoDB, binary log | 5393 | 741.7 µs | 342.5 µs | 24.0 µs | 375.1 µs | 0.00 | 60.8 | 3.91 | 0.40, 0.38, 0.40 | 23.8, 23.5, 24.9 | 0 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 5532 | 723.1 µs | 301.9 µs | 24.7 µs | 396.5 µs | 0.00 | 55.9 | 2.22 | 1.37, 3.96, 0.68 | 24.7, 24.9, 24.6 | 0 |
| oltp_update_index | 4 | MySup, binary log | 7403 | 540.3 µs | 185.7 µs | 23.5 µs | 331.1 µs | 0.00 | 12.6 | 2.60 | 0.05, 0.05, 0.06 | 23.9, 22.8, 24 | 0 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 11597 | 344.9 µs | 137.7 µs | 22.5 µs | 184.7 µs | 0.00 | 7.1 | 0.76 | 0.07, 0.07, 0.06 | 23.1, 23.4, 21.1 | 0 |

### Every cell

| Test | Threads | Arm | tps | Queries per event | Server CPU per event | Disk reads per event | KiB written per event | p99 ms | Between passes | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| oltp_point_select | 1 | InnoDB | 11405 | 1 | 53.3 µs | 0.85 | 0.0 | 0.20 | 14.8% | 753 |
| oltp_point_select | 1 | MySup | 12748 | 1 | 50.9 µs | 0.74 | 0.0 | 0.21 | 20.7% | 1024 |
| oltp_point_select | 4 | InnoDB | 35128 | 1 | 47.3 µs | 0.84 | 0.0 | 0.30 | 2.8% | 776 |
| oltp_point_select | 4 | MySup | 39305 | 1 | 47.3 µs | 0.75 | 0.0 | 0.31 | 1.3% | 1024 |
| sum100 | 1 | InnoDB | 5896 | 1 | 109.3 µs | 1.98 | 0.0 | 0.53 | 26.6% | 753 |
| sum100 | 1 | MySup | 7936 | 1 | 87.9 µs | 1.01 | 0.0 | 0.36 | 19.3% | 1024 |
| sum100 | 4 | InnoDB | 15247 | 1 | 117.9 µs | 1.97 | 0.0 | 0.70 | 5.3% | 776 |
| sum100 | 4 | MySup | 19741 | 1 | 103.3 µs | 1.03 | 0.0 | 0.60 | 10.7% | 1024 |
| range100 | 1 | InnoDB | 4965 | 1 | 119.8 µs | 1.98 | 0.0 | 0.48 | 2.5% | 753 |
| range100 | 1 | MySup | 6741 | 1 | 97.0 µs | 1.03 | 0.0 | 0.40 | 6.4% | 1024 |
| range100 | 4 | InnoDB | 15340 | 1 | 118.2 µs | 1.97 | 0.0 | 0.60 | 7.3% | 776 |
| range100 | 4 | MySup | 18794 | 1 | 105.5 µs | 1.03 | 0.0 | 0.56 | 3.9% | 1024 |
| oltp_read_only | 1 | InnoDB | 495 | 16 | 1.22 ms | 16.10 | 0.0 | 3.62 | 0.4% | 776 |
| oltp_read_only | 1 | MySup | 579 | 16 | 1.11 ms | 12.93 | 0.0 | 3.04 | 4.2% | 1024 |
| oltp_read_only | 4 | InnoDB | 1621 | 16 | 1.15 ms | 16.09 | 0.0 | 3.89 | 3.5% | 777 |
| oltp_read_only | 4 | MySup | 1803 | 16 | 1.11 ms | 12.77 | 0.0 | 3.65 | 0.9% | 1024 |
| select_random_points | 1 | InnoDB | 1185 | 1 | 415.6 µs | 12.49 | 0.0 | 2.10 | 7.2% | 777 |
| select_random_points | 1 | MySup | 1635 | 1 | 328.0 µs | 9.09 | 0.0 | 1.88 | 27.3% | 1024 |
| select_random_points | 4 | InnoDB | 4043 | 1 | 354.1 µs | 10.31 | 0.0 | 2.43 | 9.0% | 777 |
| select_random_points | 4 | MySup | 5161 | 1 | 337.9 µs | 8.59 | 0.0 | 2.17 | 11.7% | 1024 |
| select_random_ranges | 1 | InnoDB | 6484 | 1 | 140.9 µs | 0.00 | 0.0 | 0.23 | 2.5% | 777 |
| select_random_ranges | 1 | MySup | 7722 | 1 | 117.9 µs | 0.00 | 0.0 | 0.18 | 1.2% | 1006 |
| select_random_ranges | 4 | InnoDB | 34669 | 1 | 107.6 µs | 0.00 | 0.0 | 0.19 | 8.4% | 777 |
| select_random_ranges | 4 | MySup | 47610 | 1 | 77.3 µs | 0.00 | 0.0 | 0.14 | 1.0% | 1024 |
| oltp_write_only | 1 | InnoDB | 1303 | 6 | 518.2 µs | 2.79 | 118.5 | 3.19 | 36.3% | 767 |
| oltp_write_only | 1 | MySup | 1638 | 6 | 335.0 µs | 2.64 | 6.4 | 1.58 | 31.2% | 1024 |
| oltp_write_only | 1 | InnoDB, binary log | 1017 | 6 | 614.8 µs | 2.79 | 129.6 | 4.10 | 35.8% | 914 |
| oltp_write_only | 1 | InnoDB, binary log inside InnoDB | 1218 | 6 | 565.2 µs | 2.79 | 124.6 | 3.68 | 42.2% | 939 |
| oltp_write_only | 1 | MySup, binary log | 1054 | 6 | 468.2 µs | 2.79 | 20.7 | 2.30 | 54.2% | 1024 |
| oltp_write_only | 1 | MySup, binary log inside MySup | 1559 | 6 | 372.7 µs | 2.89 | 13.7 | 1.79 | 34.1% | 1024 |
| oltp_write_only | 4 | InnoDB | 2123 | 6 | 535.1 µs | 2.83 | 122.3 | 30.81 | 70.0% | 770 |
| oltp_write_only | 4 | MySup | 5132 | 6 | 331.7 µs | 2.79 | 6.0 | 2.03 | 13.5% | 1024 |
| oltp_write_only | 4 | InnoDB, binary log | 2731 | 6 | 600.4 µs | 2.82 | 132.6 | 5.77 | 18.6% | 1024 |
| oltp_write_only | 4 | InnoDB, binary log inside InnoDB | 2840 | 6 | 569.2 µs | 2.84 | 125.3 | 5.88 | 26.0% | 1024 |
| oltp_write_only | 4 | MySup, binary log | 3495 | 6 | 465.4 µs | 2.90 | 19.3 | 2.66 | 17.1% | 1024 |
| oltp_write_only | 4 | MySup, binary log inside MySup | 4253 | 6 | 412.1 µs | 3.11 | 16.5 | 3.02 | 8.4% | 1024 |
| oltp_read_write | 1 | InnoDB | 295 | 20 | 2.13 ms | 22.20 | 206.1 | 8.43 | 4.7% | 767 |
| oltp_read_write | 1 | MySup | 383 | 20 | 1.60 ms | 15.46 | 8.4 | 5.09 | 8.5% | 1024 |
| oltp_read_write | 1 | InnoDB, binary log | 253 | 20 | 2.42 ms | 22.25 | 222.2 | 9.22 | 29.5% | 804 |
| oltp_read_write | 1 | InnoDB, binary log inside InnoDB | 274 | 20 | 2.30 ms | 22.22 | 211.2 | 8.58 | 35.2% | 805 |
| oltp_read_write | 1 | MySup, binary log | 311 | 20 | 1.88 ms | 15.53 | 22.1 | 6.21 | 9.1% | 1024 |
| oltp_read_write | 1 | MySup, binary log inside MySup | 378 | 20 | 1.66 ms | 15.60 | 12.6 | 4.25 | 26.2% | 1024 |
| oltp_read_write | 4 | InnoDB | 814 | 20 | 2.20 ms | 22.24 | 199.1 | 12.75 | 25.7% | 771 |
| oltp_read_write | 4 | MySup | 1153 | 20 | 1.73 ms | 15.71 | 6.6 | 6.91 | 15.6% | 1024 |
| oltp_read_write | 4 | InnoDB, binary log | 804 | 20 | 2.26 ms | 22.21 | 214.9 | 11.24 | 14.3% | 877 |
| oltp_read_write | 4 | InnoDB, binary log inside InnoDB | 815 | 20 | 2.27 ms | 22.16 | 189.0 | 11.87 | 20.5% | 884 |
| oltp_read_write | 4 | MySup, binary log | 1031 | 20 | 1.90 ms | 15.88 | 20.5 | 7.30 | 25.8% | 1024 |
| oltp_read_write | 4 | MySup, binary log inside MySup | 1051 | 20 | 1.87 ms | 16.34 | 15.5 | 9.06 | 21.8% | 1024 |
| oltp_update_index | 1 | InnoDB | 3029 | 1 | 264.7 µs | 0.91 | 60.2 | 1.67 | 13.1% | 769 |
| oltp_update_index | 1 | MySup | 5204 | 1 | 104.2 µs | 0.91 | 5.4 | 0.58 | 16.8% | 1024 |
| oltp_update_index | 1 | InnoDB, binary log | 2079 | 1 | 325.8 µs | 0.91 | 64.1 | 2.18 | 26.2% | 850 |
| oltp_update_index | 1 | InnoDB, binary log inside InnoDB | 3057 | 1 | 266.7 µs | 0.92 | 55.1 | 1.50 | 16.2% | 888 |
| oltp_update_index | 1 | MySup, binary log | 2590 | 1 | 172.9 µs | 0.95 | 15.2 | 1.10 | 31.5% | 1024 |
| oltp_update_index | 1 | MySup, binary log inside MySup | 4885 | 1 | 117.9 µs | 1.00 | 7.4 | 0.70 | 23.7% | 1024 |
| oltp_update_index | 4 | InnoDB | 5190 | 1 | 272.6 µs | 0.93 | 52.9 | 28.16 | 101.6% | 778 |
| oltp_update_index | 4 | MySup | 14398 | 1 | 107.8 µs | 0.96 | 3.8 | 0.65 | 8.1% | 1024 |
| oltp_update_index | 4 | InnoDB, binary log | 5393 | 1 | 342.5 µs | 0.92 | 60.8 | 3.89 | 8.4% | 966 |
| oltp_update_index | 4 | InnoDB, binary log inside InnoDB | 5532 | 1 | 301.9 µs | 0.93 | 55.9 | 8.58 | 63.0% | 1011 |
| oltp_update_index | 4 | MySup, binary log | 7403 | 1 | 185.7 µs | 0.99 | 12.6 | 1.34 | 9.6% | 1024 |
| oltp_update_index | 4 | MySup, binary log inside MySup | 11597 | 1 | 137.7 µs | 1.07 | 7.1 | 1.39 | 13.4% | 1024 |

### Bytes on disk after the load

| Arm | Table files, MiB | Bytes per row | Per byte stored | SST compression | Insert, s | Settle, s | Allocator |
|---|---|---|---|---|---|---|---|
| InnoDB | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| MySup | 7296 | 478 | 2.54 |  | 157 | 1 | the C library's |
| InnoDB, binary log | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| InnoDB, binary log inside InnoDB | 3654 | 239 | 1.27 |  | 144 | 0 | the C library's |
| MySup, binary log | 7296 | 478 | 2.54 |  | 157 | 1 | the C library's |
| MySup, binary log inside MySup | 7296 | 478 | 2.54 |  | 157 | 1 | the C library's |

### The host while it ran

| Run | CPU | CPU floor, M iterations/s | 16 KiB direct read, µs |
|---|---|---|---|
| limit/20261230T021410Z-33920b8.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 7.11–9.21 | 38–67 |
| limit/20261230T081612Z-952cfae.json | Intel(R) Xeon(R) Processor @ 2.10GHz | 8.90–9.43 | 38–43 |

