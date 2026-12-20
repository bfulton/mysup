# supdb on sysbench's rows

2026-12-18. The measurement [`baselines.md`](baselines.md) said the project
most needed next: supdb alone, on the table sysbench loads, with no MySQL
anywhere. It asks M1's gate question early, whether a double-digit gain over
InnoDB is in reach, at the price of one small program.

The program is [`bench/supdbrows/`](../bench/supdbrows/). It loads
sysbench's table into one supdb store and makes the calls a storage engine
would make for each of sysbench's read queries, in a loop, on reader
threads. InnoDB was measured again the same morning by the M0 harness, so
the two sides are of one day. Every table here is drawn from the rows in
[`tables/supdb-rows.md`](tables/supdb-rows.md), and InnoDB's of the day are
in [`tables/mariadb-12.3.4-2026-12-18.md`](tables/mariadb-12.3.4-2026-12-18.md).

**Noted 2026-12-19.** InnoDB's own code is costed here by the estimate
that [`baselines.md`](baselines.md) has since corrected: it is 7% to 10%
more at one thread than the figures below, and about 20% more at four, so
supdb's lead here is understated by that much. The figures are left as
measured that day. [M1](m1.md) has since measured the engine itself.

## In short

1. **In memory supdb's calls cost a fifth to a twelfth of InnoDB's own
   code**, on every query shape. A row by id is 0.5 µs against 2.7 to
   4.7 µs.
2. **That is worth double digits where InnoDB's code is much of the
   query.** On the two tests on the `k` index the ceiling is 44% to 92%, and
   28% to 66% if MySup's glue costs what MyRocks' does. On the ranges by id
   it is 20% to 28%, and 5% to 9% at that price. On `oltp_point_select` and
   `oltp_read_only` it is 7% to 14%, and 2% to 5%.
3. **Under the memory limit, at its defaults, supdb is level with InnoDB on
   a row by id, ahead on the `k` index, and behind on ranges by id.** A
   100-row range takes it 4.7 reads of 4 KiB where InnoDB takes 2 of
   16 KiB, and 234 µs where InnoDB's part is 141 µs.
4. **It is larger on disk than InnoDB.** 1.36 to 1.40 bytes per byte stored
   against 1.27 to 1.29, and 2.47 once it has built its compact form, which
   leaves these rows at 0.86 of their size.
5. **Three things supdb does not have that these queries want:** a scan
   that stops at a key, an estimate of the rows in a range, and a short
   scan's bytes read in one request when memory is short.
6. **M1 is worth building, for the in-memory tests on the `k` index
   first.** The memory-limit condition is supdb work before it is MySup
   work.

## How it was measured

- **The table:** sysbench's, built the way its `prepare` builds it. A row
  is its `k`, its `c` of 120 bytes and its `pad` of 60 under its 4-byte id.
  The index on `k` is a second set of keys in the same store, each `k`
  holding the ids of its rows as its values, which is the multivalue form
  the brief proposes for a secondary index.
- **The calls:** for a point select, `read_all` of one id with `c` copied
  out. For a range, `scan` of 100 keys. For `select_random_points`,
  `read_all` of each of ten values of `k` and then of each id it holds,
  with `count` of each value standing for the optimizer's estimate. For
  `select_random_ranges`, a `scan` of the index from each of ten values.
  For `oltp_read_only`, ten rows by id and four ranges.
- **A snapshot** is taken before each query and released after it, as a
  statement that reads consistently would. It adds about 0.05 µs.
- **supdb** at commit `bbe924f`, at its defaults (`Options::default()`),
  built under its own release profile and toolchain.
- **Two conditions**, as in M0: 1M rows in memory, and 16M rows with the
  process in a cgroup of 655 MiB, the page cache dropped before each cell.
  655 MiB is what InnoDB's engine took under the 1 GiB limit: the server's
  peak of 787 MiB less the 133 MiB the server takes with no engine.
- **The number** is the mean time a thread spends on a query, CPU and
  waiting. InnoDB's is its share of the server's CPU by the profile, plus
  its time off the CPU on disk reads, per event.

What the comparison does not hold equal is under "What this does not show".

## In memory

1M rows. "InnoDB's own code" is what M0 called InnoDB's part: all of it
that a different engine could replace.

| Test | Threads | An event with InnoDB | InnoDB's own code | supdb's calls | InnoDB ÷ supdb | Gain if the glue cost nothing | MyRocks' glue | Gain with glue at that price |
|---|---|---|---|---|---|---|---|---|
| `oltp_point_select` | 1 | 64.2 µs | 4.7 µs | 0.5 µs | 8.6× | +7% | 2.6 µs | +2% |
|  | 4 | 26.0 µs | 2.7 µs | 0.5 µs | 5.3× | +9% | 1.3 µs | +4% |
| SUM over 100 rows | 1 | 105 µs | 21.7 µs | 3.7 µs | 5.9× | +21% | 12.4 µs | +6% |
|  | 4 | 56.7 µs | 14.6 µs | 2.4 µs | 6.0× | +27% | 7.5 µs | +9% |
| Return 100 rows | 1 | 124 µs | 23.7 µs | 3.3 µs | 7.1× | +20% | 14.3 µs | +5% |
|  | 4 | 67.3 µs | 17.0 µs | 2.3 µs | 7.5× | +28% | 9.6 µs | +8% |
| `oltp_read_only` | 1 | 1,527 µs | 160 µs | 20.8 µs | 7.7× | +10% | 81.3 µs | +4% |
|  | 4 | 680 µs | 101 µs | 15.7 µs | 6.4× | +14% | 52.1 µs | +5% |
| `select_random_points` | 1 | 178 µs | 80.5 µs | 11.3 µs | 7.1× | +63% | 11.7 µs | +48% |
|  | 4 | 138 µs | 75.8 µs | 9.9 µs | 7.7× | +92% | 11.1 µs | +66% |
| `select_random_ranges` | 1 | 160 µs | 54.2 µs | 5.4 µs | 10.1× | +44% | 13.8 µs | +28% |
|  | 4 | 133 µs | 58.8 µs | 4.8 µs | 12.2× | +68% | 11.9 µs | +46% |

- **The two gain columns bracket what MySup could show.** The first puts
  supdb's calls in InnoDB's place and charges the engine around them
  nothing: a ceiling. The second adds what MyRocks' own glue cost for the
  same query in M0, the code between the server and RocksDB that turns
  records into the server's rows. The brief's design aims to cost less
  than that: fields decoded from the mapped record, values lent and not
  copied, scans handed over in batches.
- **The `k` index tests hold up either way.** The estimate is why. InnoDB
  spends 32 to 38 µs a query estimating rows for `select_random_points`;
  supdb's `count` of the same ten values is 2.0 to 2.8 µs.
- **The ranges by id depend on the glue.** At MyRocks' price a 100-row
  range gains 5% to 9%. A double-digit gain there needs glue at about half
  that price.
- **`oltp_point_select` and `oltp_read_only` stay under 10% and 15% at the
  ceiling.** M0 said so from InnoDB's side, and supdb's speed does not
  change it: the server is most of those queries.
- **For `select_random_ranges` the comparison flatters supdb.** InnoDB's
  54 to 59 µs includes 31 to 33 µs of estimates. supdb has no call that
  estimates a range, so its 5 µs is the scans alone.
- A snapshot around each query costs 0.05 µs on a point read. Without one
  the point read is 0.47 µs.

## Under the memory limit

16M rows, supdb in 655 MiB, InnoDB with a 640 MiB pool in a server held to
1 GiB. Time is CPU and the wait on disk together.

| Test | Threads | An event with InnoDB | InnoDB's CPU and its wait on disk | its disk reads | supdb's calls | their disk reads | InnoDB ÷ supdb | Gain if the glue cost nothing |
|---|---|---|---|---|---|---|---|---|
| `oltp_point_select` | 1 | 112 µs | 50.1 µs | 0.84 | 46.8 µs | 0.82 | 1.07× | +3% |
|  | 4 | 155 µs | 77.9 µs | 0.84 | 58.3 µs | 0.83 | 1.34× | +14% |
| SUM over 100 rows | 1 | 236 µs | 141 µs | 1.98 | 234 µs | 4.69 | 0.61× | -28% |
| Return 100 rows | 1 | 259 µs | 149 µs | 1.98 | 234 µs | 4.69 | 0.63× | -25% |
| `oltp_read_only` | 1 | 2,537 µs | 1,261 µs | 16.23 | 1,335 µs | 26.93 | 0.94× | -3% |
|  | 4 | 3,142 µs | 1,471 µs | 16.21 | 2,179 µs | 27.87 | 0.68× | -18% |
| `select_random_points` | 1 | 929 µs | 785 µs | 14.08 | 565 µs | 10.08 | 1.39× | +31% |
|  | 4 | 1,445 µs | 1,272 µs | 13.68 | 855 µs | 9.66 | 1.49× | +40% |
| `select_random_ranges` | 1 | 165 µs | 69.6 µs | 0.00 | 32.2 µs | 0.00 | 2.16× | +29% |
|  | 4 | 149 µs | 74.1 µs | 0.00 | 41.0 µs | 0.00 | 1.81× | +28% |

- **A row by id costs the two the same.** Both go to disk for four rows in
  five, 0.82 reads against 0.84, and both spend 22 to 25 µs of CPU and
  25 µs of waiting on it. M0 derived that from the rows not compressing.
  This is it measured.
- **A range by id costs supdb more reads.** supdb reads the 100 rows as
  4.7 page faults of 4 KiB each; InnoDB as 2 reads of a 16 KiB page. That is the whole of supdb's deficit on ranges and on
  `oltp_read_only`.
- **The `k` index is where supdb is ahead**, as in memory. Its index stays
  in memory, 10 reads a query against InnoDB's 14, and its scans of it are
  half InnoDB's CPU.
- With memory short, supdb's CPU per call rises well above its in-memory
  figure even where it reads nothing from disk: ten counts cost 17 µs
  against 2.8 µs, and the index scans 32 µs against 5 µs. I did not find
  out where that goes. *Added 2026-12-20, from M1:* with memory short
  supdb reads through its compact form, and a read through it costs about
  0.8 µs more CPU than one through the raw form with every page in memory
  ([`m1.md`](m1.md)). That is part of this; how much was not traced.

The same store under other settings, one thread:

| | A row by id | its reads | SUM over 100 rows | its reads | `select_random_points` | its reads |
|---|---|---|---|---|---|---|
| Defaults, 655 MiB | 46.8 µs | 0.82 | 234 µs | 4.69 | 548 µs | 10.08 |
| 875 MiB, all a 1 GiB server leaves | 42.4 µs | 0.74 | | | 529 µs | 9.05 |
| The raw form alone (`ZPages::Off`) | 48.5 µs | 1.07 | | | 749 µs | 16.40 |
| `scan_readahead_bytes` 16 KiB | 42.5 µs | 0.81 | 235 µs | 4.69 | | |
| `ReadAdvice::Normal` | 126 µs | 0.98 | 152 µs | 1.09 | | |

- **The compact form earns its reads.** Without it a row by id takes 1.07
  reads and not 0.82, and `select_random_points` 16 and not 10.
- **More memory helps a little:** 0.74 reads at 875 MiB.
- **The kernel's readahead is the wrong size both ways.** Asked for on
  every access it reads about 96 KiB a fault: a range takes one read and
  152 µs,
  near InnoDB's 141 µs, and a row by id then costs 126 µs. Lowering the
  threshold at which a scan asks for it, to 16 KiB and to 4 KiB, changed
  nothing. I did not find out why.

## Bytes on disk, and the load

| | 1M rows | 16M rows | Per byte stored |
|---|---|---|---|
| InnoDB | 232 MiB | 3,653 MiB | 1.27 to 1.29 |
| supdb, the raw form | 251 MiB | 3,910 MiB | 1.36 to 1.40 |
| supdb, with its compact form built | | 7,085 MiB | 2.47 |

- The raw form is 216 bytes a row for the rows, 31 bytes an entry for the
  index on `k`, and 13 bytes a row for the ordered index over both.
- The compact form of the 16M rows is 3,175 MiB, 0.86 of the records it
  copies. supdb built it by itself once its reads began to block. In memory
  it built none.
- So on this table supdb keeping both forms is nearly twice InnoDB's size,
  and a store of the compact form alone would be about 1.1 to 1.2 bytes per
  byte, a little under InnoDB. M0 derived "larger with both, smaller with
  one". This is it measured.
- The load is not a comparison: supdb took 24 s for 16M rows through its
  own calls, with one sync at the end, and InnoDB 185 s through sysbench's
  SQL.

## What supdb lacks for this

1. **A scan that stops at a key.** `scan` takes a count of keys. A query
   for a range of `k` knows its last key and not how many there are; here
   it asked for six keys and threw away what lay past the range.
2. **An estimate of the rows in a range.** `count` answers for one key in
   0.3 µs. Nothing answers for a range, and the optimizer asks for one
   before every range query. InnoDB's answer costs it 3 to 6 µs each.
3. **A short scan read in one request when memory is short.** See the
   4.7 reads above.

The first is item 1 of the brief's list of what supdb must grow. The second
is in the brief's design, as ranks. The third is new.

## What this does not show

- **No glue.** Nothing here turns a record into the server's row, takes a
  lock, or keeps a transaction. The MyRocks column prices one such layer.
- **A loop, not a server.** supdb's calls ran back to back with their code
  hot. InnoDB's ran between 20 to 60 µs of the server's other work per
  query.
- **Reads only.** No write was measured, in either condition.
- **One store for both indexes.** The brief's open question, one store or
  one per table, was not tried.
- **supdb's defaults, plus the four settings in the table above.** It has
  many more.
- **MyRocks' glue is from M0**, three weeks before the rest, on a day the
  host ran faster: InnoDB's own code cost 4% to 33% more this time. So the
  price is a little low for the day it is set against.
- Each side was measured once, on one day, on one virtual machine.
