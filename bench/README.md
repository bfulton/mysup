# The baseline harness

Loads sysbench's table into each engine on one server, measures the engines
under the same conditions, and writes one file of raw rows per run under
`runs/`. `python3 -m mysupbench report` draws the tables under
[`docs/tables/`](../docs/tables/) from those files, and
[`docs/baselines.md`](../docs/baselines.md) says what they show.

The definition of what is measured is [`mysupbench/plan.py`](mysupbench/plan.py):
the arms and every setting they change from the server's default, the two
conditions, the workloads. A change there is a change to the benchmark.

## Running it

```sh
sh bench/setup.sh                      # MariaDB, the MyRocks plugin, jemalloc, sysbench, perf
cd bench
python3 -m unittest discover tests     # the harness's own arithmetic, no server
python3 -m mysupbench run --condition mem   --arms blackhole,innodb \
        --suite micro --passes 3 --profile oltp_point_select,sum100,range100
python3 -m mysupbench run --condition mem   --arms innodb --suite read --passes 3 --reps 2
python3 -m mysupbench run --condition mem   --arms innodb --suite micro4 --reps 2
python3 -m mysupbench run --condition mem   --arms innodb --suite write --reps 2
python3 -m mysupbench run --condition limit --arms innodb --suite micro,read --reps 2 --warmup 30
python3 -m mysupbench run --condition limit --arms innodb --suite write --passes 1 --reps 3
python3 -m mysupbench report --server mariadb-10.11.14 > ../docs/tables/mariadb-10.11.14.md
```

The arm `mysup` is the engine under [`engine/`](../engine/), loaded from
`engine/build`: build it first with `sh engine/build.sh`. A table loaded by
another build of it is loaded again. M1's rows, under `runs/m1*/`, are
from:

```sh
S=/opt/mysup-servers/mariadb-12.3.4
P=oltp_point_select,sum100,range100,oltp_read_only,select_random_points,select_random_ranges
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup \
        --suite micro,read --passes 3 --reps 2 --profile $P --out runs/m1
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup \
        --suite micro4 --passes 3 --reps 2 --out runs/m1
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup \
        --suite none --profile $P --profile-threads 4 --out runs/m1
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --passes 3 --reps 2 --warmup 30 --profile $P --out runs/m1
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m1 > ../docs/tables/m1.md

# InnoDB without its index dives (runs/m1-nodive; its run predates
# --cells and measured these two cells)
python3 -m mysupbench run --server $S --condition mem --arms innodb,innodb-nodive,mysup \
        --cells select_random_points:1,select_random_points:4 --passes 3 --reps 2 --out runs/m1-nodive
# supdb's forms pinned, under the limit and in memory (runs/m1-forms)
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup-off,mysup-always \
        --suite micro,micro4,read --passes 2 --reps 2 --warmup 30 --out runs/m1-forms
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup,mysup-always \
        --cells oltp_point_select:1,sum100:1,select_random_points:1,select_random_points:4 \
        --passes 2 --reps 2 --out runs/m1-forms
# supdb's prefetch advice under the limit (runs/m1-prefetch)
python3 -m mysupbench run --server $S --condition limit \
        --arms innodb,mysup-prefetch,mysup-always-prefetch \
        --cells oltp_point_select:1,sum100:1,range100:1,oltp_read_only:1,select_random_points:1,select_random_ranges:1 \
        --passes 2 --reps 2 --warmup 30 --out runs/m1-prefetch
```

M2's first rows, on supdb's branch with its first two fixes
(`runs/m2-first`, [`docs/m2.md`](../docs/m2.md)):

```sh
python3 -m mysupbench run --server $S --condition limit \
        --arms innodb,mysup,mysup-scanahead,mysup-always-scanahead \
        --cells oltp_point_select:1,sum100:1,range100:1,oltp_read_only:1,select_random_points:1,select_random_ranges:1 \
        --passes 1 --reps 2 --warmup 30 --out runs/m2-first
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-first > ../docs/tables/m2-first.md
```

M2 with a range through the compact form asked for ahead by supdb's own
count (`runs/m2-ahead`):

```sh
python3 -m mysupbench run --server $S --condition limit \
        --arms innodb,mysup,mysup-scanahead \
        --cells oltp_point_select:1,sum100:1,range100:1,oltp_read_only:1,select_random_points:1,select_random_ranges:1 \
        --passes 3 --reps 2 --warmup 30 --out runs/m2-ahead
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-ahead > ../docs/tables/m2-ahead.md
```

M2's twelve read cells under the limit at supdb's defaults (`runs/m2`),
and `oltp_read_only` at four threads as the first cell after a server
start (`runs/m2-cold`):

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --passes 3 --reps 2 --warmup 30 --out runs/m2
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2 > ../docs/tables/m2.md
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup,mysup-scanahead \
        --cells oltp_read_only:4 --passes 3 --reps 2 --warmup 30 --out runs/m2-cold
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-cold > ../docs/tables/m2-cold.md
```

The same cold cell with supdb reading each operation's own faults
(`runs/m2-op-cold`), and the twelve cells with it (`runs/m2-op`):

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup,mysup-scanahead \
        --cells oltp_read_only:4 --passes 3 --reps 2 --warmup 30 --out runs/m2-op-cold
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-op-cold > ../docs/tables/m2-op-cold.md
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --passes 3 --reps 2 --warmup 30 --out runs/m2-op
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-op > ../docs/tables/m2-op.md
```

The twelve cells again with the engine at supdb's review commit
`da58b00c` (`runs/m2-review`), the same command:

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --passes 3 --reps 2 --warmup 30 --out runs/m2-review
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-review > ../docs/tables/m2-review.md
```

The twelve cells with supdb's scans asking for their pages, on its branch at
`0b5f9c7f` (`runs/m2-asks`), and the cells the asks bear on read through three
commits of supdb over one table in one run (`runs/m2-asks-beside`):

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --passes 3 --reps 2 --warmup 30 --out runs/m2-asks
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-asks > ../docs/tables/m2-asks.md
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup,mysup-main,mysup-review \
        --cells sum100:1,range100:1,oltp_read_only:1,select_random_ranges:1,sum100:4,range100:4,oltp_read_only:4,select_random_ranges:4 \
        --passes 3 --reps 1 --warmup 30 --out runs/m2-asks-beside
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-asks-beside > ../docs/tables/m2-asks-beside.md
```

`mysup-main` and `mysup-review` read the table `mysup` loaded through a
plugin over another commit of supdb: its main at `60ed0fcf`, which the branch
is on and whose scans ask for the pages after their first, and `da58b00c`. Each is `engine/` in a directory
of its own with that commit in `core/Cargo.toml`, `core/Cargo.lock` and
`SUPDB_REV`, built by its own `build.sh` into `engine/build-main` or
`engine/build-review` here.

The twelve cells again by turns (`runs/m2-turns`): the three servers up
together, five seconds of each a round:

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup,mysup-main \
        --suite micro,micro4,read --turns 6 --passes 2 --time 5 --warmup 10 --out runs/m2-turns
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-turns > ../docs/tables/m2-turns.md
python3 -m mysupbench run --server $S --condition limit --arms mysup,mysup-main \
        --cells sum100:4,range100:4,sum100:1,range100:1 --turns 16 --passes 2 --time 3 --warmup 10 --out runs/m2-turns-ranges
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m2-turns-ranges > ../docs/tables/m2-turns-ranges.md
```

M3's write tests, past memory and in it (`runs/m3`). In a cell that writes the engines
follow each other, since each starts from the loaded table anyway. Loading MySup's
table of 16 million rows takes 23 GB of disk for a moment, and 7.7 at rest:

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup --suite write \
        --passes 4 --reps 1 --warmup 30 --time 30 --out runs/m3
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup --suite write \
        --passes 4 --reps 1 --warmup 10 --time 30 --out runs/m3
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m3 > ../docs/tables/m3.md
```

`oltp_read_write` is there twice, since the engine was mended in between: again with
`--cells oltp_read_write:1,oltp_read_write:4`, and the report takes the later. The read
tests by turns (`runs/m3-turns`), and ten minutes of writes on end (`runs/m3-long`):

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --turns 6 --passes 2 --time 5 --warmup 10 --out runs/m3-turns
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup \
        --suite micro,micro4,read --turns 6 --passes 2 --time 5 --warmup 5 --out runs/m3-turns
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup \
        --cells oltp_point_select:4 --turns 24 --passes 2 --time 3 --warmup 5 --out runs/m3-turns
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m3-turns > ../docs/tables/m3-turns.md
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --cells oltp_write_only:4,oltp_update_non_index:4 \
        --passes 1 --reps 1 --warmup 30 --time 600 --out runs/m3-long
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m3-long > ../docs/tables/m3-long.md
```

M4: writes without a binary log, with it in the server's files, and with it inside the
engine, then the read tests by turns, beside the engine as M3 left it (`runs/m4-final`):

```sh
A=innodb,mysup,innodb-binlog,mysup-binlog,innodb-binlog-inside,mysup-binlog-inside
W=oltp_write_only:1,oltp_write_only:4,oltp_update_index:1,oltp_update_index:4,oltp_read_write:1,oltp_read_write:4
python3 -m mysupbench run --server $S --condition limit --arms $A --cells $W \
        --passes 3 --reps 1 --warmup 30 --time 30 --out runs/m4-final
python3 -m mysupbench run --server $S --condition mem --arms $A --suite write \
        --passes 3 --reps 1 --warmup 20 --time 15 --out runs/m4-final
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup-m3,mysup \
        --suite micro,micro4,read --turns 6 --passes 2 --time 5 --warmup 5 --out runs/m4-final
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup \
        --suite micro,micro4,read --turns 6 --passes 2 --time 5 --warmup 10 --out runs/m4-final
python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/m4-final > ../docs/tables/m4-final.md
```

In memory the arms of a pass are minutes apart and the host's speed doubles and halves within a run,
so the writes there are measured by turns too: without a log beside M3's engine
(`runs/m4-turns-writes`), and with it (`runs/m4-turns-log`). A cell that writes is the last its
servers see; the next one has them started again from the table as it was loaded.

```sh
python3 -m mysupbench run --server $S --condition mem --suite write --turns 10 --passes 2 --time 3 --warmup 3 \
        --arms mysup-binlog-inside,innodb-binlog-inside,innodb-binlog --out runs/m4-turns-log
python3 -m mysupbench run --server $S --condition mem --suite write --turns 10 --passes 2 --time 3 --warmup 3 \
        --arms innodb,mysup-m3,mysup --out runs/m4-turns-writes
for r in m4-turns-log m4-turns-writes; do
        python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/$r > ../docs/tables/$r.md
done
```

`mysup-m3` is commit `3753503` built into `engine/build-m3`.

M5's runs against InnoDB at its best, which the harness now gives it
([`docs/m5.md`](../docs/m5.md)): past memory, the writes and then the reads with MyRocks beside them
(`runs/m5`), and the writes by four clients at READ COMMITTED (`runs/m5-read-committed`). The writes
go on until InnoDB's log has filled. Then everything in memory, and the writes there again by turns,
at both levels.

```sh
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup --suite write \
        --passes 3 --reps 1 --warmup 90 --time 120 --out runs/m5
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup,myrocks \
        --suite micro,micro4,read --passes 3 --reps 1 --time 30 --out runs/m5
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup --isolation READ-COMMITTED \
        --cells oltp_write_only:4,oltp_read_write:4,oltp_update_index:4,oltp_update_non_index:4 \
        --passes 3 --reps 1 --warmup 90 --time 120 --out runs/m5-read-committed
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup \
        --suite micro,micro4,read,write --passes 3 --reps 1 --time 30 --out runs/m5
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup --suite write \
        --turns 20 --passes 3 --time 3 --warmup 3 --out runs/m5
python3 -m mysupbench run --server $S --condition mem --arms innodb,mysup --isolation READ-COMMITTED \
        --cells oltp_write_only:4,oltp_read_write:4,oltp_update_index:4,oltp_update_non_index:4 \
        --turns 20 --passes 3 --time 3 --warmup 3 --out runs/m5-read-committed
python3 -m mysupbench run --server $S --condition mem --suite write --turns 10 --passes 3 --time 3 --warmup 3 \
        --arms innodb-binlog,mysup-binlog,innodb-binlog-inside,mysup-binlog-inside --out runs/m5-binlog
python3 -m mysupbench run --server $S --condition limit --suite write --passes 3 --reps 1 --warmup 90 --time 120 \
        --arms innodb-binlog,mysup-binlog,innodb-binlog-inside,mysup-binlog-inside --out runs/m5-binlog
python3 -m mysupbench run --server $S --condition limit --arms innodb,mysup,myrocks --suite write \
        --passes 3 --reps 1 --warmup 90 --time 120 --out runs/m5
for r in m5 m5-read-committed m5-binlog; do
        python3 -m mysupbench report --server mariadb-12.3.4 --runs runs/$r > ../docs/tables/$r.md
done
```

**A table larger than memory is read to rest before it is measured.** supdb builds a more
compact form of such a table once reads have paid for it, which took 173 s of
`oltp_read_only` by one client here, and a server that runs for a day has it. The harness
reads the loaded table under the limit, from the disk, until supdb has decided, and every
cell begins there. **The rows past memory in `runs/m4-turns` and `runs/m4-inside` are not
to be used**: up to commit `71b112c` it read for 30 s and with the load's page cache. That
was enough while supdb built the form during the load, as up to M3, and from M4 on it was
not: some cells ran without the form, some built it on the way.

**Quote a difference of a few percent from turns and from nothing else.** In
`runs/m2-asks-beside` the arms of a pass are ten minutes apart, and the host
moved by more than they differ: it has the build with the asks at -5% to +2%
of the one on supdb's main, and turns find no loss. Arms over one table have a copy of it each, so a second such arm needs the table's size
again on the disk (`limit-mysup-copy1`, 7 GB).

`runs/m1-first` is the engine before it committed every 10,000 rows of a
write (commit `1de159f`): one run of the twelve read cells in memory,
`--suite micro,micro4,read --passes 3 --reps 2 --profile $P`.

`mysup-off`, `mysup-always`, `mysup-prefetch` and `mysup-always-prefetch`
are MySup with supdb's options moved off their defaults, and
`innodb-nodive` is InnoDB with
`eq_range_index_dive_limit=5`. Their rows go to a directory of their own
with `--out`, because the report sets side by side only arms measured in
one run.

`--cells workload:threads,...` measures exactly those cells in that order
in place of a suite's, and a cell may come twice.

The goal is against InnoDB, and `BASELINE_ARMS` in `plan.py` says so. The
arms `myrocks` and `myrocks-default` remain from when MyRocks was a second
rival, and the rows under `runs/` were taken with them beside InnoDB. Add
them to `--arms` to measure them again.

`--suite none --profile <workloads> --profile-threads 4` profiles without
measuring, at a thread count of its own.
`--profile-keep DIR` keeps each profile's `perf.data` in DIR, named by
condition, arm, workload and threads, for `perf report -i` to read its
call chains; without it the data is deleted once attributed.

It needs root: it drops the page cache, makes a cgroup, and attaches perf
to the server. It needs the cgroup v1 memory controller, which is where the
limit is set and the peak is read; on a cgroup v2 host it stops and says so.
Nothing else may be running. `--condition smoke` runs the whole path on
50,000 rows in a minute and proves only that the harness works.

Data directories go under `--workdir` (default `/var/tmp/mysup-bench`), about
15 GB for both conditions of one server. The block device under it is the
one whose reads are counted.

### Another server

MariaDB's and MySQL's server packages cannot both be installed. A second
server is its packages unpacked into a directory, and `--server` names it:

```sh
mkdir -p /opt/servers/percona-8.4.11
for deb in percona-server-server percona-server-rocksdb percona-server-common percona-server-client; do
    dpkg-deb -x ${deb}_8.4.11-12-1.noble_amd64.deb /opt/servers/percona-8.4.11
done
python3 -m mysupbench run --server /opt/servers/percona-8.4.11 --condition mem --arms blackhole,innodb,myrocks
python3 -m mysupbench report --server percona-8.4.11
```

Run this way so far: Percona Server 8.4.11-12 from `repo.percona.com/ps-84-lts`
and MariaDB 12.3.4 from `archive.mariadb.org/mariadb-12.3.4/repo/ubuntu`
(`mariadb-server`, `mariadb-server-core`, `mariadb-client`,
`mariadb-client-core`, `mariadb-plugin-rocksdb`). `plan.py` holds the few
settings the MySQL family names or ships differently.

### Debug symbols, for InnoDB's share

A profile knows MyRocks by the namespaces its plugin exports. InnoDB is
linked into the server, and MariaDB's server binary hides its names, so
InnoDB's share reads as zero until the debug file for that exact build is
where perf looks, `/usr/lib/debug/.build-id/`:

- Ubuntu's MariaDB: `mariadb-server-core-dbgsym`. The `ddebs.ubuntu.com`
  archive did not carry the 10.11.14 security build; its Launchpad build
  page did, as a `.ddeb` to install with `dpkg -i`.
- MariaDB's own packages: the `.ddeb` under `pool/main/debug/` of the same
  repository, unpacked and linked by build id.
- Percona's `mysqld` exports the names; nothing to install.

## What a run does

**Load, once per arm and condition.** A fresh data directory. sysbench's own
`prepare` with one thread, run through
[`lua/seeded_prepare.lua`](lua/seeded_prepare.lua), which applies the seed
that stock `prepare` ignores. Every arm then holds the same rows, and a run
stops if a sum over the rows of two of its arms differs. The rows under
`runs/` dated before 2026-12-19 were loaded by stock `prepare`: each arm
held its own draw of the same distribution.
Then the engine's deferred work is brought to rest: RocksDB's memtable is
flushed and the column family compacted into one level, InnoDB is shut down
with `innodb_fast_shutdown=0`. `ANALYZE TABLE`. The stopped data directory is
kept as the arm's snapshot.

Under a memory limit MySup's table is first brought to rest under that
limit. supdb builds its compact form of a table when it sees reads wait on
the device, and a load sees none. So the loaded table is opened under the
limit and read by id until its files have not changed for 15 seconds, and
the snapshot is taken after that. Without the step every start of the
server spent its first half minute building 3.5 GB, in the warm-up and the
first cells. The arms that differ from `mysup` by one option open that
same rested table under a limit, so the option is the only difference.

One level is the best shape a RocksDB tree has for reads, and it puts every
row under the last level's compression. Both favour MyRocks; a baseline
should.

**Measure.** The snapshot is copied back, the page cache dropped, and the
server started inside a memory cgroup of its own, under the condition's
limit. Where the table fits in the cache it is read through once on each
index. Then, per workload: a warm-up run of the workload itself, and `--reps`
measured runs of `--time` seconds. The cell after one that writes starts from
the snapshot again, so each test sees the table as loaded. The copy is removed
when its arm is done, so the disk holds every arm's snapshot and one copy;
by turns it holds a copy of each.

**What was written.** After a write cell the table has to hold as many rows as
sysbench's own count of transactions says, and the same ids and values of `k`
by its rows as by its index, or the run stops.

**By turns** (`--turns`) the servers of all arms are up together and measured for a
few seconds each, in an order that changes from round to round. Before each turn
the harness waits, for 5 s at the most, until none of them is at work: what an engine
has put off is not to be done in the other's turn. It is in no turn at all then, and
only the long runs show it. A test that writes is the last its servers see; the next
one starts them again from the snapshot.

The read cells of a pass share one server start, in the suite's order. A
cell is measured on the cache the cells before it left, and on whatever
else the engine learned from them: supdb's controller chooses the form it
reads from by what it has measured so far. Each row says where its cell
came in the pass (`seq`).

**Answers.** Before an arm is measured, sysbench runs 300 events of each
read workload at one thread from one seed with the server's statement log
on. The logged statements are sent again through one client and what comes
back is hashed, each statement's rows as a set. sysbench reads no answers
itself. An arm that answers otherwise than another arm of the run stops the
run; the same rows in another order are noted and allowed.

**Passes.** The arms are gone round `--passes` times, one server running at
a time. The host's speed drifts, and a pass apart is how the rows show it.

**Profile.** After the last pass, `perf record -e cpu-clock -g` on the server
for 20 seconds of the workload, and every sample given to one owner by the
rule at the top of [`mysupbench/profile.py`](mysupbench/profile.py). The
rule finds an engine by the calls that enter it from a query's thread, and
by the names of the threads it runs for itself. A server that has not yet
run the workload runs it for the condition's warm-up first.

**Allocator.** An arm runs under the C library's allocator unless the
condition names another for it in `plan.py`. Under the memory limit MyRocks
runs with jemalloc; `docs/baselines.md` has why. The run checks the library
is mapped in the server it started and records it with the arm.

## The same terms

What the engines are given and what they promise is not a setting to tune. A run
reads it from the started servers and from the kernel, writes it down with each arm
(`held`), and stops if two arms differ or one may lose an answered commit:

| | Both |
|---|---|
| Machine | the same processors, disk and files; the arms take turns |
| Memory | the condition's limit on the server's cgroup, what the kernel caches for it included, and as much for memory and swap together. What each used of it is in every row (`cgroup`) |
| Isolation | one level for every client: REPEATABLE READ, or `--isolation READ-COMMITTED` |
| A commit | on the device before it is answered, and whole after a power cut. InnoDB keeps its doublewrite buffer and page checksums; a server's binary log beside the engine is synced too. The file system of this machine is mounted without barriers: for every engine a sync is a write to the virtual disk, which is not asked to flush what it holds |

A cache's size, a log's, or how much is written in the background is a setting: each
engine is to have its best within these terms.

InnoDB's best past memory is not what its table is loaded with. `INNODB_RUNNING` in
`plan.py` has what it is given when it runs, by condition, and
[`docs/m5.md`](../docs/m5.md) what else was tried. Where that is another size of log, the
first start makes the log, and the harness then stops the server, writes the new file
through once and starts again: a file system has more to do at the sync after the first
write to a block, which a server pays once in its life and a short run would pay throughout.

**What still differs**, and no setting here makes alike:

- At REPEATABLE READ InnoDB locks the gaps between rows for a locking read or a write
  by a range, and MySup does not. sysbench's writes are by whole primary keys, where
  InnoDB locks no gap but for a row that is not there. At READ COMMITTED neither does.
- InnoDB checks a page each time it reads it from the disk. supdb checks a block the
  first time after it opens the file: what the disk returns wrong later is not caught.
  In the read tests that go to the disk the checksum (`crc32_avx512`) is 1.0% to 3.1% of
  the CPU samples of InnoDB's server, by the profiles in `runs/m1`, `runs/m2-kernel` and
  `runs/supdb/innodb`. In the write tests past memory it is less of a transaction: 1.1% in
  `oltp_update_index` and 1.4% in `oltp_write_only` by four clients, 3.6 of 336 µs and 8.7 of
  633 µs, and below 0.2% in `oltp_insert` (profiles of 2027-01-01, by the addresses of the
  checksum's instructions: this server comes without names). So it decides none of them.
- InnoDB takes what its buffer pool and the rest of the server need, up to 1,007 MiB of
  the 1 GiB with the pool it is given past memory, and 780 MiB in runs before 2027-01-01.
  MySup reads through the kernel's page cache and always takes all.

Runs before 2026-12-31 have no `held`, and in memory they had no limit: the arms used
what they did. In the last of them, `runs/m4-final`, that was at the most 584 MiB for
InnoDB and 760 MiB for MySup without a binary log.

## What a row holds

One row per measured run. sysbench's own figures (transactions, queries,
latency, its per-second throughput), and beside them, read as counters
before and after:

| | from |
|---|---|
| server CPU, exact | the process's CPU-time clock, `clock_gettime` |
| server CPU by second | the same clock, read as each of sysbench's one-second reports arrives |
| user and kernel split | `utime`, `stime` in `/proc/<pid>/stat` |
| server CPU by thread name | `/proc/<pid>/task/*/stat`, over the threads that lived through the run |
| client CPU | sysbench's own `rusage` |
| disk reads, sectors, time in reads | `/sys/block/<dev>/stat` |
| bytes the server read and wrote | `/proc/<pid>/io` |
| memory peak, OOM kills | the cgroup's `memory.max_usage_in_bytes`, `memory.oom_control` |
| engine counters | `SHOW GLOBAL STATUS`, the difference across the run |
| supdb's counters as they stood at the end | `SHOW GLOBAL STATUS LIKE 'Mysup_z%'`: the form its controller reads from, the costs it holds, the times it has left the compact form |

The file also holds each arm's `my.cnf` as written, its InnoDB and RocksDB
variables as the server reports them, the plan `EXPLAIN` gives for each
query shape, what the load left on disk, and two floors taken before each
arm: a fixed single-thread loop timed, and 2,000 random 16 KiB direct reads
of a file on the same device.

A server that dies in a run, the cgroup's kill included, is a row saying so
with the cgroup's counters, and the run goes on from the snapshot.

## How samples become a number

The host is a virtual machine among others. A fixed loop on one idle vCPU ran
between 7.1 and 10.8 million iterations a second over 75 seconds, changing
from one second to the next; over an afternoon it also slowed for minutes at
a time. It has no hardware counters to count instructions instead. So:

- **Reads:** throughput and CPU per query are taken over every measured
  second of a cell, all runs and passes together, and the number is the edge
  of the best tenth, with the median beside it. A read-only workload on a
  warm cache does the same work every second, so what varies is the host,
  and the host only takes time away. Between passes ten minutes apart the
  median moved by up to 12% and the best tenth by half that or less.
- **Writes:** the cell's transactions over its seconds. An engine that
  stalls to flush or compact has spent that time.
- **Counts** (disk reads, their duration) are totals over the cell divided
  by its queries.
- **An engine's part of a query's CPU** is not its share of a profile's
  samples. Sampling adds kernel time of its own: at four threads 41% of a
  point select's samples are in the kernel, and 26% of its CPU by the
  clock. So the engine's share of the samples in user code is applied to
  the user CPU the clock counted with nothing sampling, its share of the
  kernel samples to the kernel CPU, and the two are added (`owned_us` in
  `report.py`). A table that shows shares of samples says so.
- **A thread that works by the clock** is set apart before that. supdb's
  maintenance thread wakes ten times a second and does the same work
  whatever the queries do, and a profile slows the queries to about half
  their speed without slowing it; and how much it does depends on the
  state of the store, which where the profiles are taken, after a pass's
  last cell, is not the state every cell ran in. So its CPU is the cell's
  own measurement, the server's CPU by thread read at both ends of every
  run (`by_clock_us`). It comes off the two clocks, and its samples out of
  the profile, before the rest is shared out, and it is shown in a column
  of its own beside its engine's part. The profile says only how much of
  it is kernel time. A profile written before 2026-12-20 02:45 UTC has
  that thread's samples by name alone: as many of them are taken to be in
  the kernel as of supdb's samples altogether (`clock_counts`).
- Arms set side by side come from one run file. Rows from different files
  are never pooled, and two servers, each measured in its own run, are
  compared only to within a few percent.

That is why the goal is a ratio taken in one run and not a number to beat:
see [`docs/baselines.md`](../docs/baselines.md).

## Pitfalls

Beyond those in the brief:

- sysbench's `select_random_points` and `select_random_ranges` refuse more
  than one table, so every test here runs on one table, 16M rows under the
  limit where the brief had four of 4M.
- sysbench 1.0.20 applies `--rand-seed` on `run` only. On `prepare` its
  worker seeds itself from the C library's generator, which Ubuntu's LuaJIT
  has seeded from a value that changes with every process, so two loads
  from one seed hold different rows. On `run` the seed holds: one thread
  sends the same statements each time, and at four threads each connection
  sends one of the same four streams.
- perf 6.8 prints Rust's symbols as the linker has them. `profile.py` passes
  its text through `c++filt`, which reads them.
- A stack is walked by frame pointers. The server is built with them; Rust
  and CMake's own flags leave them out, and a sample taken below such code
  stops there. `engine/` builds both halves of MySup with them.
- `/usr/bin/perf` on Ubuntu is a wrapper that refuses a kernel its package
  does not match. The binary under `/usr/lib/linux-tools/` runs anyway.
- In this VM `cpu-clock` samples taken with interrupts off land where they
  come back on: `_raw_spin_unlock_irqrestore` and `finish_task_switch` hold
  40% of a point select's samples. They are the socket and the scheduler.
- Percona Server will not start without a `secure-file-priv` directory; its
  default is one only its package creates.
- MyRocks under glibc's allocator is killed at the 1 GiB limit when four
  client threads follow one, whatever its cache size down to 448 MiB. The
  memory is in glibc's per-thread arenas, not in RocksDB's cache.
  `tools/rocksmem.py` shows it.
- A cgroup's peak includes page cache, so a peak at the limit is not a
  server in trouble. A kill is, and so is throughput falling to tens of
  transactions a second.
- The filesystem here is ext4 without a journal. An `fdatasync` after an
  append that grew the file still costs one more device write than one
  after an overwrite. `tools/logsync.py` measures it.
- This machine's disk takes random writes at full speed for a few seconds
  after a rest and at a tenth of that from then on, in swings of about 50 s,
  and a log's writes wait behind them. A test past memory that writes has to
  run until that is spent, and then for whole swings. The tables have what
  the disk took for a write in each pass: above 2 ms it held the engine back.
  `tools/diskwrites.c`
  measures it, and `docs/m5.md` has the figures.
- `strace -p` stops the server at every system call, traced or not. Times
  it reports are longer than the same calls untraced.
- A prepared statement is optimized again at each execution, so the
  optimizer's calls into the engine (`records_in_range`) are part of every
  range query, not a one-time cost.

## Tools

Small programs behind single claims in `docs/baselines.md` and, where said,
elsewhere, kept so the claims can be checked:

| | |
|---|---|
| `tools/rowcompress.py` | how sysbench's rows compress under LZ4, Snappy and ZSTD |
| `tools/logsync.py` | what a durable log write costs by how the log file is laid out |
| `tools/tracesync.py` | each engine's write and sync calls per commit, under `strace` |
| `tools/rocksmem.py` | MyRocks' memory under the limit, by allocator and cache size |
| `tools/recovery.py` | how long a server takes to come back from a kill, past memory (`docs/m5.md`) |
| `tools/diskwrites.c` | how many writes a second the disk takes, and for how long (`docs/m5.md`) |
| `tools/divelimit.py` | what InnoDB's row estimates cost it in `select_random_points`, by switching them off |

## supdb with no MySQL

[`supdbrows/`](supdbrows/) is a Rust program and its wrapper, apart from
the harness above: it loads sysbench's table into a supdb store and makes
the calls an engine would make for each read query. supdb is a git
dependency at a pinned commit.

```sh
cd bench/supdbrows && cargo build --release
python3 measure.py load --dir /var/tmp/mysup-bench/supdb/mem --rows 1000000
python3 measure.py run  --dir /var/tmp/mysup-bench/supdb/mem --rows 1000000 --name mem --snapshot 0,1
python3 measure.py load --dir /var/tmp/mysup-bench/supdb/limit --rows 16000000
python3 measure.py run  --dir /var/tmp/mysup-bench/supdb/limit --rows 16000000 --name limit \
        --bound 686817280 --warm 45 --seconds 20
python3 measure.py report ../runs/supdb/limit/*.json   # one run's table
python3 compare.py                                     # against InnoDB's own code
```

`compare.py` reads InnoDB's rows of the same day from `runs/supdb/innodb/`,
which the harness writes with `--out runs/supdb/innodb`. They are kept
apart from `runs/mem` and `runs/limit` so that M0's tables stay M0's.
[`docs/supdb-rows.md`](../docs/supdb-rows.md) says what came of it.

## Not done

- cgroup v2.
- A client on another host. With the client on the server's host, a quarter
  of a point select's wall time is the client's own CPU.
