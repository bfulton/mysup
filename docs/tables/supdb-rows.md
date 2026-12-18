# Tables: supdb on sysbench's rows

Drawn from the rows under `bench/runs/supdb/` by `python3 measure.py report` and `python3 compare.py` in `bench/supdbrows/`. Not edited by hand. [`docs/supdb-rows.md`](../supdb-rows.md) says what they show.

# supdb's calls against InnoDB's own code

## In memory

| Test | Threads | An event with InnoDB | InnoDB's own code | supdb's calls | InnoDB ÷ supdb | Gain if the glue cost nothing | MyRocks' glue | Gain with glue at that price |
|---|---|---|---|---|---|---|---|---|
| `oltp_point_select` | 1 | 64.2 µs | 4.7 µs | 0.5 µs | 8.6× | +7% | 2.6 µs | +2% |
|  | 4 | 26.0 µs | 2.7 µs | 0.5 µs | 5.3× | +9% | 1.3 µs | +4% |
| `sum100` | 1 | 105 µs | 21.7 µs | 3.7 µs | 5.9× | +21% | 12.4 µs | +6% |
|  | 4 | 56.7 µs | 14.6 µs | 2.4 µs | 6.0× | +27% | 7.5 µs | +9% |
| `range100` | 1 | 124 µs | 23.7 µs | 3.3 µs | 7.1× | +20% | 14.3 µs | +5% |
|  | 4 | 67.3 µs | 17.0 µs | 2.3 µs | 7.5× | +28% | 9.6 µs | +8% |
| `oltp_read_only` | 1 | 1,527 µs | 160 µs | 20.8 µs | 7.7× | +10% | 81.3 µs | +4% |
|  | 4 | 680 µs | 101 µs | 15.7 µs | 6.4× | +14% | 52.1 µs | +5% |
| `select_random_points` | 1 | 178 µs | 80.5 µs | 11.3 µs | 7.1× | +63% | 11.7 µs | +48% |
|  | 4 | 138 µs | 75.8 µs | 9.9 µs | 7.7× | +92% | 11.1 µs | +66% |
| `select_random_ranges` | 1 | 160 µs | 54.2 µs | 5.4 µs | 10.1× | +44% | 13.8 µs | +28% |
|  | 4 | 133 µs | 58.8 µs | 4.8 µs | 12.2× | +68% | 11.9 µs | +46% |

## Under the memory limit

| Test | Threads | An event with InnoDB | InnoDB's CPU and its wait on disk | its disk reads | supdb's calls | their disk reads | InnoDB ÷ supdb | Gain if the glue cost nothing |
|---|---|---|---|---|---|---|---|---|
| `oltp_point_select` | 1 | 112 µs | 50.1 µs | 0.84 | 46.8 µs | 0.82 | 1.07× | +3% |
|  | 4 | 155 µs | 77.9 µs | 0.84 | 58.3 µs | 0.83 | 1.34× | +14% |
| `sum100` | 1 | 236 µs | 141 µs | 1.98 | 234 µs | 4.69 | 0.61× | -28% |
| `range100` | 1 | 259 µs | 149 µs | 1.98 | 234 µs | 4.69 | 0.63× | -25% |
| `oltp_read_only` | 1 | 2,537 µs | 1,261 µs | 16.23 | 1,335 µs | 26.93 | 0.94× | -3% |
|  | 4 | 3,142 µs | 1,471 µs | 16.21 | 2,179 µs | 27.87 | 0.68× | -18% |
| `select_random_points` | 1 | 929 µs | 785 µs | 14.08 | 565 µs | 10.08 | 1.39× | +31% |
|  | 4 | 1,445 µs | 1,272 µs | 13.68 | 855 µs | 9.66 | 1.49× | +40% |
| `select_random_ranges` | 1 | 165 µs | 69.6 µs | 0.00 | 32.2 µs | 0.00 | 2.16× | +29% |
|  | 4 | 149 µs | 74.1 µs | 0.00 | 41.0 µs | 0.00 | 1.81× | +28% |

# supdb's rows

## mem: 1,000,000 rows, memory bound none

supdb at `bbe924f`, layout one, zpages auto, 2 passes of 10 s after 3 s of warm-up. From `20261218T075658Z-43e0f8c-dirty.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| point | 1 | no | 0.47 µs (0.51 µs) | 0% | 0.51 µs | 0.00 µs | 0.00 | 0.0 | 0.00 µs | 2086933 (1970845) |  |
| sum100 | 1 | no | 3.05 µs (3.90 µs) | 0% | 3.85 µs | 0.02 µs | 0.00 | 0.0 | 0.00 µs | 315192 (254893) |  |
| range100 | 1 | no | 3.12 µs (3.82 µs) | 0% | 3.79 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 301998 (262592) |  |
| readonly | 1 | no | 19.53 µs (20.74 µs) | 0% | 21.19 µs | 0.10 µs | 0.00 | 0.0 | 0.00 µs | 50580 (47787) |  |
| kpoints | 1 | no | 8.54 µs (9.03 µs) | 0% | 9.37 µs | 0.06 µs | 0.00 | 0.0 | 0.00 µs | 116944 (109879) |  |
| kcount | 1 | no | 2.54 µs (2.97 µs) | 0% | 2.93 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 385043 (337085) |  |
| kranges | 1 | no | 4.51 µs (5.36 µs) | 0% | 5.26 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 205851 (185262) |  |
| point | 4 | no | 0.43 µs (0.44 µs) | 0% | 0.45 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 9160686 (8895366) |  |
| sum100 | 4 | no | 2.22 µs (2.36 µs) | 0% | 2.46 µs | 0.02 µs | 0.00 | 0.0 | 0.00 µs | 1764057 (1673356) |  |
| range100 | 4 | no | 2.19 µs (2.42 µs) | 0% | 2.46 µs | 0.03 µs | 0.00 | 0.0 | 0.00 µs | 1765979 (1622462) |  |
| readonly | 4 | no | 15.05 µs (16.18 µs) | 0% | 16.72 µs | 0.21 µs | 0.00 | 0.0 | 0.00 µs | 256416 (243661) |  |
| kpoints | 4 | no | 7.66 µs (8.04 µs) | 0% | 8.17 µs | 0.08 µs | 0.00 | 0.0 | 0.00 µs | 517194 (493293) |  |
| kcount | 4 | no | 2.03 µs (2.11 µs) | 0% | 2.14 µs | 0.03 µs | 0.00 | 0.0 | 0.00 µs | 1934629 (1881506) |  |
| kranges | 4 | no | 4.27 µs (4.68 µs) | 0% | 4.68 µs | 0.05 µs | 0.00 | 0.0 | 0.00 µs | 913519 (850737) |  |
| point | 1 | yes | 0.52 µs (0.54 µs) | 0% | 0.54 µs | 0.00 µs | 0.00 | 0.0 | 0.00 µs | 1938589 (1834344) |  |
| sum100 | 1 | yes | 3.35 µs (3.64 µs) | 0% | 3.69 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 288067 (273546) |  |
| range100 | 1 | yes | 3.06 µs (3.31 µs) | 0% | 3.34 µs | 0.00 µs | 0.00 | 0.0 | 0.00 µs | 323193 (303056) |  |
| readonly | 1 | yes | 18.30 µs (20.93 µs) | 0% | 20.78 µs | 0.07 µs | 0.00 | 0.0 | 0.00 µs | 53783 (47454) |  |
| kpoints | 1 | yes | 7.78 µs (8.57 µs) | 0% | 8.51 µs | 0.00 µs | 0.00 | 0.0 | 0.00 µs | 125971 (117187) |  |
| kcount | 1 | yes | 2.61 µs (2.82 µs) | 0% | 2.83 µs | 0.00 µs | 0.00 | 0.0 | 0.00 µs | 369555 (354169) |  |
| kranges | 1 | yes | 4.45 µs (5.54 µs) | 0% | 5.38 µs | 0.04 µs | 0.00 | 0.0 | 0.00 µs | 210046 (178609) |  |
| point | 4 | yes | 0.48 µs (0.50 µs) | 0% | 0.50 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 8161928 (7932623) |  |
| sum100 | 4 | yes | 2.21 µs (2.37 µs) | 0% | 2.43 µs | 0.03 µs | 0.00 | 0.0 | 0.00 µs | 1775047 (1667659) |  |
| range100 | 4 | yes | 2.03 µs (2.25 µs) | 0% | 2.25 µs | 0.02 µs | 0.00 | 0.0 | 0.00 µs | 1935278 (1762199) |  |
| readonly | 4 | yes | 14.03 µs (15.52 µs) | 0% | 15.74 µs | 0.16 µs | 0.00 | 0.0 | 0.00 µs | 279871 (256229) |  |
| kpoints | 4 | yes | 7.56 µs (7.81 µs) | 0% | 7.87 µs | 0.08 µs | 0.00 | 0.0 | 0.00 µs | 520949 (507228) |  |
| kcount | 4 | yes | 1.85 µs (1.97 µs) | 0% | 2.01 µs | 0.02 µs | 0.00 | 0.0 | 0.00 µs | 2098922 (1999550) |  |
| kranges | 4 | yes | 4.50 µs (4.72 µs) | 0% | 4.81 µs | 0.07 µs | 0.00 | 0.0 | 0.00 µs | 873464 (835645) |  |

Bytes on disk: ordered index (.oidx) 12 MiB, records (.sup) 238 MiB; 251 MiB in all, 263 bytes a row, 1.40 per byte stored. Loaded in 0.4 s for the rows, 0.2 s for the index and 0.7 s to settle.

## limit: 16,000,000 rows, memory bound 655 MiB

supdb at `bbe924f`, layout one, zpages auto, 2 passes of 20 s after 45 s of warm-up. From `20261218T083016Z-8e68205.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| point | 1 | yes | 20.44 µs (22.30 µs) | 78% | 46.78 µs | 24.51 µs | 0.82 | 3.3 | 33.38 µs | 23039 (21274) | 655 |
| sum100 | 1 | yes | 97.27 µs (108 µs) | 79% | 234 µs | 126 µs | 4.69 | 18.8 | 174 µs | 4573 (4302) | 655 |
| range100 | 1 | yes | 95.84 µs (106 µs) | 79% | 234 µs | 127 µs | 4.69 | 18.8 | 175 µs | 4697 (4225) | 655 |
| readonly | 1 | yes | 582 µs (625 µs) | 78% | 1,335 µs | 692 µs | 26.93 | 107.7 | 972 µs | 825 (737) | 655 |
| kpoints | 1 | yes | 243 µs (278 µs) | 71% | 548 µs | 272 µs | 10.08 | 40.3 | 374 µs | 2126 (1801) | 655 |
| kcount | 1 | yes | 15.81 µs (17.46 µs) | 0% | 17.45 µs | 0.01 µs | 0.00 | 0.0 | 0.00 µs | 62430 (57134) | 655 |
| kranges | 1 | yes | 30.94 µs (32.15 µs) | 0% | 32.16 µs | 0.00 µs | 0.00 | 0.0 | 0.00 µs | 32126 (31243) | 655 |
| point | 4 | yes | 17.19 µs (18.72 µs) | 80% | 58.34 µs | 39.50 µs | 0.83 | 3.3 | 42.52 µs | 72813 (68755) | 655 |
| sum100 | 4 | yes | 96.20 µs (103 µs) | 80% | 329 µs | 224 µs | 4.84 | 19.4 | 243 µs | 13008 (12346) | 655 |
| range100 | 4 | yes | 104 µs (116 µs) | 81% | 353 µs | 238 µs | 4.84 | 19.4 | 260 µs | 12124 (11310) | 655 |
| readonly | 4 | yes | 647 µs (708 µs) | 80% | 2,179 µs | 1,459 µs | 27.87 | 111.5 | 1,588 µs | 2006 (1829) | 655 |
| kpoints | 4 | yes | 266 µs (299 µs) | 74% | 836 µs | 529 µs | 9.66 | 38.6 | 578 µs | 5276 (4811) | 655 |
| kcount | 4 | yes | 17.10 µs (19.37 µs) | 0% | 19.66 µs | 0.26 µs | 0.00 | 0.0 | 0.00 µs | 227913 (203386) | 655 |
| kranges | 4 | yes | 35.10 µs (41.78 µs) | 0% | 41.00 µs | 0.44 µs | 0.00 | 0.0 | 0.00 µs | 111759 (95006) | 655 |

Bytes on disk: .zpg 3175 MiB, ordered index (.oidx) 199 MiB, records (.sup) 3711 MiB; 7085 MiB in all, 464 bytes a row, 2.47 per byte stored. Loaded in 7.9 s for the rows, 8.0 s for the index and 7.9 s to settle.

## limit-875: 16,000,000 rows, memory bound 875 MiB

supdb at `bbe924f`, layout one, zpages auto, 1 passes of 20 s after 45 s of warm-up. From `20261218T091451Z-8e68205.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| point | 1 | yes | 18.42 µs (20.35 µs) | 77% | 42.41 µs | 22.02 µs | 0.74 | 3.0 | 29.99 µs | 25117 (23689) | 875 |
| readonly | 1 | yes | 560 µs (611 µs) | 77% | 1,273 µs | 663 µs | 24.49 | 98.0 | 925 µs | 841 (773) | 875 |
| kpoints | 1 | yes | 230 µs (271 µs) | 69% | 529 µs | 261 µs | 9.05 | 36.2 | 356 µs | 2048 (1886) | 875 |
| point | 4 | yes | 19.87 µs (22.04 µs) | 79% | 62.63 µs | 40.86 µs | 0.76 | 3.0 | 44.54 µs | 68690 (63273) | 875 |
| readonly | 4 | yes | 664 µs (731 µs) | 79% | 2,064 µs | 1,327 µs | 25.47 | 101.9 | 1,457 µs | 2058 (1943) | 875 |
| kpoints | 4 | yes | 229 µs (266 µs) | 72% | 706 µs | 441 µs | 8.67 | 34.7 | 481 µs | 6226 (5581) | 875 |

Bytes on disk: .zpg 3175 MiB, ordered index (.oidx) 199 MiB, records (.sup) 3711 MiB; 7085 MiB in all, 464 bytes a row, 2.47 per byte stored. Loaded in 7.9 s for the rows, 8.0 s for the index and 7.9 s to settle.

## limit-raw: 16,000,000 rows, memory bound 655 MiB

supdb at `bbe924f`, layout one, zpages off, 1 passes of 20 s after 45 s of warm-up. From `20261218T092137Z-8e68205.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| point | 1 | yes | 18.05 µs (20.33 µs) | 94% | 48.51 µs | 27.99 µs | 1.07 | 4.3 | 37.75 µs | 22199 (20542) | 655 |
| kpoints | 1 | yes | 306 µs (325 µs) | 93% | 749 µs | 421 µs | 16.40 | 65.6 | 573 µs | 1427 (1307) | 655 |
| point | 4 | yes | 18.93 µs (20.40 µs) | 93% | 72.05 µs | 51.57 µs | 1.03 | 4.1 | 55.27 µs | 59202 (55395) | 655 |
| kpoints | 4 | yes | 321 µs (351 µs) | 92% | 1,206 µs | 850 µs | 16.44 | 65.8 | 908 µs | 3558 (3320) | 655 |

Bytes on disk: .zpg 3175 MiB, ordered index (.oidx) 199 MiB, records (.sup) 3711 MiB; 7085 MiB in all, 464 bytes a row, 2.47 per byte stored. Loaded in 7.9 s for the rows, 8.0 s for the index and 7.9 s to settle.

## limit-ahead16k: 16,000,000 rows, memory bound 655 MiB

supdb at `bbe924f`, layout one, zpages auto, scan_readahead_bytes 16384, 1 passes of 20 s after 45 s of warm-up. From `20261218T093718Z-8e68205-dirty.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| point | 1 | yes | 18.74 µs (20.32 µs) | 81% | 42.46 µs | 22.09 µs | 0.81 | 3.3 | 30.51 µs | 24652 (23484) | 655 |
| sum100 | 1 | yes | 102 µs (111 µs) | 77% | 235 µs | 124 µs | 4.69 | 18.8 | 174 µs | 4726 (4245) | 655 |
| readonly | 1 | yes | 587 µs (614 µs) | 78% | 1,348 µs | 727 µs | 26.92 | 107.7 | 988 µs | 790 (738) | 655 |
| point | 4 | yes | 19.35 µs (20.87 µs) | 80% | 61.94 µs | 40.81 µs | 0.83 | 3.3 | 44.74 µs | 69500 (64818) | 655 |
| sum100 | 4 | yes | 98.15 µs (107 µs) | 82% | 327 µs | 220 µs | 4.84 | 19.4 | 241 µs | 12842 (12373) | 655 |
| readonly | 4 | yes | 599 µs (652 µs) | 79% | 1,956 µs | 1,299 µs | 27.90 | 111.6 | 1,423 µs | 2185 (2057) | 655 |

Bytes on disk: .zpg 3175 MiB, ordered index (.oidx) 199 MiB, records (.sup) 3711 MiB; 7085 MiB in all, 464 bytes a row, 2.47 per byte stored. Loaded in 7.9 s for the rows, 8.0 s for the index and 7.9 s to settle.

## limit-ahead4k: 16,000,000 rows, memory bound 655 MiB

supdb at `bbe924f`, layout one, zpages auto, scan_readahead_bytes 4096, 1 passes of 20 s after 45 s of warm-up. From `20261218T094410Z-8e68205-dirty.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| sum100 | 1 | yes | 101 µs (110 µs) | 78% | 229 µs | 121 µs | 4.69 | 18.8 | 169 µs | 4595 (4363) | 655 |

Bytes on disk: .zpg 3175 MiB, ordered index (.oidx) 199 MiB, records (.sup) 3711 MiB; 7085 MiB in all, 464 bytes a row, 2.47 per byte stored. Loaded in 7.9 s for the rows, 8.0 s for the index and 7.9 s to settle.

## limit-advice-normal: 16,000,000 rows, memory bound 655 MiB

supdb at `bbe924f`, layout one, zpages auto, read_advice normal, 1 passes of 20 s after 45 s of warm-up. From `20261218T094740Z-8e68205-dirty.json`.

| Query | Threads | Snapshot | CPU per query | of it in the kernel | Thread time per query | Off the CPU | Disk reads | KiB read | Device time in reads | Queries per second | Peak MiB |
|---|---|---|---|---|---|---|---|---|---|---|---|
| point | 1 | yes | 51.37 µs (56.49 µs) | 89% | 126 µs | 68.83 µs | 0.98 | 95.7 | 90.56 µs | 8654 (7999) | 655 |
| sum100 | 1 | yes | 66.25 µs (73.96 µs) | 78% | 152 µs | 78.37 µs | 1.09 | 102.8 | 106 µs | 7159 (6461) | 655 |
| readonly | 1 | yes | 786 µs (815 µs) | 85% | 1,798 µs | 975 µs | 14.06 | 1374.6 | 1,290 µs | 577 (544) | 655 |

Bytes on disk: .zpg 3175 MiB, ordered index (.oidx) 199 MiB, records (.sup) 3711 MiB; 7085 MiB in all, 464 bytes a row, 2.47 per byte stored. Loaded in 7.9 s for the rows, 8.0 s for the index and 7.9 s to settle.

