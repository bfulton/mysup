# The engine

MySup as a MariaDB storage engine. Two halves and a line between them:

| | |
|---|---|
| [`plugin/`](plugin/) | C++, the server's side: the handler class, the plugin's registration, and what turns the server's rows and keys into bytes. Everything that touches a MySQL object, and nothing else. |
| [`core/`](core/) | Rust: supdb, and everything that needs no MySQL header. Built as a static library and linked into the plugin. |
| [`core/include/mysup_core.h`](core/include/mysup_core.h) | The line. Only bytes cross it, a call answers ok or an error with its reason, and no Rust panic crosses. |

## What there is

Tables that are read and written in transactions as InnoDB's are: row locks,
READ COMMITTED and REPEATABLE READ, savepoints, deadlocks found, and a COMMIT
that is on the device when it answers. [`docs/m3.md`](../docs/m3.md) says what a
client gets, where that differs from InnoDB, and how it is done;
[`docs/m1.md`](../docs/m1.md) has the reads. It commits in two phases with the
server's binary log or another engine, and takes XA transactions
([`docs/m4.md`](../docs/m4.md)). It can keep the server's binary log in its store,
and then a transaction and its events are one commit
([`docs/binlog.md`](../docs/binlog.md)).

What it does not do yet:

- **SERIALIZABLE**, which is refused.
- **Read backward.** A descending order is read forward and sorted by the
  server. `MAX()` of an index finds the last key by halving the range.
- **Copy a table while others write to it.** Indexes come and go, and columns come,
  go and get wider without a copy. What needs one, another primary key for instance,
  holds up those who write.
- **Take any key.** A key is made of integer columns declared `NOT NULL`,
  eight bytes at most, and the primary key is the only unique one. A table
  needs a primary key. There are no foreign keys.
- **Take any row or table.** No `BLOB` or `TEXT` column, no generated column, no
  TEMPORARY table, no partitions.

## How a table is kept

One supdb store holds every table: the directory `#mysup` in the server's
data directory.

- **A row** is the server's own image of it (`record[0]`), whole, under its
  primary key, and behind it the number of the commit that wrote it, in six
  bytes. Reading one is a lookup and a copy.
- **A key** is its index's number, then each column as bytes that compare the
  way the column does: an integer most significant byte first, its sign bit
  turned over where it has one.
- **A secondary index** keeps, under each of its keys, the primary keys of
  the rows that have it. supdb holds many values under one key, so the
  rows of one `k` are one lookup. A change is a short record behind them, and
  now and then they are written anew as one.
- **Counts** of a table's rows, and its next `AUTO_INCREMENT` number, are kept in
  memory and written with every commit that moves them. `ANALYZE TABLE` counts
  the keys of each index. The optimizer's row estimates come from these.

What the optimizer asks before it reads is answered without reading rows:

| It asks | MySup answers |
|---|---|
| How many rows have this key of an index? | supdb's count for the key: one lookup. |
| How many rows between two values of an integer column? | No more than the values between them, times the index's rows per key. Nothing is read. |
| Anything else | A tenth of the table. |

A range whose width is known that way is also read in one piece, since the
scan knows where it will end before it starts.

## What supdb is told, and what it tells

Four of supdb's options are the server's to set at its start.

| Variable | Values | |
|---|---|---|
| `mysup_memory_budget` | bytes, 256 MiB by default | Memory for what is written and not yet in the tables' files, and what supdb reckons that the machine has for the files it reads (`Options::memory_budget`). A third of it is the most that one of supdb's tables in memory may take before it is written out. The files are read through the kernel's page cache, which this neither takes nor limits. 0 leaves it to supdb, which reads what the machine or the control group has and fills most of it. |
| `mysup_read_advice` | `adaptive`, `random`, `normal`, `prefetch` | How supdb advises the kernel about a table's files (`supdb::ReadAdvice`). |
| `mysup_zpages` | `auto`, `off`, `always` | supdb's compact form of a table (`supdb::ZPages`): built and read when reads wait on the device, never, or built at `OPTIMIZE TABLE` and always read. |
| `mysup_scan_prefetch` | `off`, `on` | Whether a range read from the compact form asks the kernel for the pages it will cross before reading the first. Off, the default, leaves it to supdb: a handle asks while its looks at the page cache find two or more of a range's pages out of memory, and not otherwise. On asks at every range (`Options::zpages_scan_prefetch`, an experiment of supdb's). |

The rest is fixed (`fixed_options` in [`core/src/store.rs`](core/src/store.rs)). The
log is synced at every commit. What supdb would keep for scans of what was just
written, copies of the blocks with the writes merged in, is off: every reader keeps
its own, and a server has many. Everything else is supdb's default.

Two more variables are the engine's own, and a session can set them:

| Variable | Default | |
|---|---|---|
| `mysup_lock_wait_timeout` | 50 | Seconds to wait for a row that another transaction has locked, before error 1205. |
| `mysup_max_transaction_bytes` | 1 GiB | Memory the changes and the locks of one transaction may take. |

`SHOW GLOBAL STATUS LIKE 'Mysup%'` shows commits and the groups they went to
the device in, rows locked, waits, timeouts and deadlocks. The names in
`Mysup_z` show what supdb counts about its compact form and the reads around
it: which form answered (`Mysup_z_reads`, `Mysup_z_counts` against
`Mysup_z_rawserves`), the files built and attached, and where its
controller stands (`Mysup_z_gate`, `Mysup_z_phase`, `Mysup_z_sel_exit_e3`
and the rest), and what the controller's census of the reads measured
(`Mysup_z_census_*`). The names are supdb's own, from a structure it keeps for its
tests. The bench harness keeps them with every measured row.

## Building and trying it

The server is MariaDB 12.3.4, the first of its series whose development
package builds a storage engine without the server's source.

```sh
mkdir -p /opt/servers/mariadb-12.3.4-dev
dpkg-deb -x libmariadb-dev_12.3.4+maria~ubu2404_amd64.deb /opt/servers/mariadb-12.3.4-dev
sh engine/build.sh /opt/servers/mariadb-12.3.4-dev      # ha_mysup.so in engine/build
(cd engine/core && cargo test --release)                # the core alone
(cd engine/core/power && cargo run --release)           # under power cuts and failing disks
python3 engine/test.py /opt/servers/mariadb-12.3.4      # the plugin in a server
python3 engine/tests/random_sql.py /opt/servers/mariadb-12.3.4   # random statements
python3 engine/tests/crowd.py /opt/servers/mariadb-12.3.4    # many sessions at once
python3 engine/tests/killed.py /opt/servers/mariadb-12.3.4   # killed under load
python3 engine/tests/phases.py /opt/servers/mariadb-12.3.4 engine/build xa   # and crash, replica, refused
python3 engine/tests/alter.py /opt/servers/mariadb-12.3.4    # tables altered under load
python3 engine/tests/plans.py /opt/servers/mariadb-12.3.4    # the optimizer's plans
python3 engine/tests/binlog.py /opt/servers/mariadb-12.3.4   # with the binary log in the store
python3 engine/tests/full.py /opt/servers/mariadb-12.3.4     # its disk full
python3 engine/tests/full.py /opt/servers/mariadb-12.3.4 engine/build log   # and with a log; and replica
python3 engine/tests/limited.py /opt/servers/mariadb-12.3.4  # little memory
python3 engine/tests/mtr.py SERVER                      # MariaDB's own suite for engines
```

The package is in `archive.mariadb.org/mariadb-12.3.4/repo/ubuntu`, and
the server unpacked the same way is the one the bench harness runs
(`bench/README.md`, "Another server"). `build.sh` wants cargo, cmake, ninja
and a C++ compiler.

`test.py` starts a server of its own, as root, and holds MySup against InnoDB
in it:

- The same rows go into a table of sysbench's shape in both, and both are asked
  the same queries: every statement sysbench's read tests send, the edges of
  each (a missing key, an empty range, the first and last row), descending
  orders, and other key shapes (signed, unsigned, two columns). Every answer
  must be InnoDB's, and the optimizer's plan for sysbench's five statements must
  be InnoDB's too. It asks again after `ANALYZE`, after an index added to a loaded
  table, after a rename and a restart, and under supdb's other settings.
- The same statements change both tables, and have to say the same and leave the
  same.
- [`tests/scripts.txt`](tests/scripts.txt) is played on both, step by step: up to
  four sessions beside one another. Every answer and every wait must be InnoDB's,
  or the script says what MySup answers instead, and which of the differences in
  `docs/m3.md` that is. `tests/beside_innodb.py SOCKET NAME` plays those with a
  name on a server that runs already.
- What the list above says is not there has to be refused with an error.
- The server is killed under an open transaction and started again.

`tests/random_sql.py` makes random tables, changes them and asks them, in
transactions and without, on InnoDB and on MySup: some thousand statements a
second, and each answer has to be the same.

`tests/crowd.py` has eleven sessions change, move and read the same two dozen rows
while their statements are killed at random. At the end nothing may be lost or
done twice, and every read has to have been of one moment. The core's own tests
do the same without a server, and compare all that was read and locked with
the states that the commits went through (`core/src/trans/history.rs`).

`tests/killed.py` kills a server under load, 25 times in a minute, and looks
after each start for everything its clients had been told. A killed process loses
nothing that it wrote: what only a sync keeps is `core/power`'s business. That runs
the core over the file layer of supdb's own tests, which cuts the power or has
calls fail at random moments of a workload, and compares what is then there with
what was answered. One round does each kind of thing that is to last, by itself, and
cuts the power as soon as it is answered. A minute is some forty rounds; `cargo run --release -- 600`
runs ten, and `-- fault 1009` one round alone.

`tests/phases.py` is for transactions in two phases. `crash` has a debug server crash
at each point of a commit that it has a name for, with its log in files, inside InnoDB, inside MySup,
and with none but both engines: afterwards the log and the tables must agree.
`xa` tells sessions the same about XA transactions of both engines, over disconnects and
kills. `count` kills a server whose sessions commit in both engines as fast as they can, and
every transaction in the log must be in the tables, and no other. `replica`
kills a primary under load and three replicas that apply in parallel, with their logs in
the three places, and in the end all four must hold the same rows. `refused DEBUG_SERVER
DEBUG_PLUGIN` has a replica find no room in its log for every 40th transaction, and in the
end that log must have all of the primary's, each once and in the same order.

`tests/binlog.py` runs the same statements on two servers, one with its binary log in
InnoDB and one with it in MySup, and the two logs must hold the same events. Then it kills,
purges, resets, and reads as a replica does. `binlog.py suite DEBUG_SERVER DEBUG_PLUGIN` runs
MariaDB's own tests of a log in an engine; [`tests/binlog_differs.txt`](tests/binlog_differs.txt)
names those that are left out or answer otherwise, and why.

`tests/alter.py` alters tables. `twins` does it in random ways to one table in both
engines, writes to them between, and compares. `load` alters a table while others move
amounts from row to row, and none may be lost. `killed` kills the server in the middle.
`points DEBUG_SERVER DEBUG_PLUGIN` stops a debug server dead at each step of an ALTER
that it has a name for, with and without a binary log.

`tests/plans.py` fills a shop's tables in both engines and asks random queries of one
to three of them. Where the server reads MySup's tables in another way than InnoDB's, it
has them read in both ways and takes the time.

`tests/full.py` gives the store a small filesystem, fills it to the last byte three
times and makes room again, under three writers, two sessions that copy, rename
and drop tables, and three that prepare transactions. What is prepared is decided on
the full disk, some of it by the next server. With `log` that server keeps its binary log in
the store, and a replica that reads all of it must have the same rows. With `replica` it is
a replica whose disk is full twelve times while it applies: it stops, is started again, and
must have every transaction in the end, in the primary's order.

`tests/limited.py` gives the server a memory group of 512 MiB and a table that does
not fit in it, loads it, has 64 sessions at work on it while 64 more stay connected
and rest, kills it at that and starts it again, copies the table and drops it. The
kernel may kill nothing of it for want of memory, and an eighth of the limit has to be
left at every moment. It takes three minutes, and wants cgroup v1. What it takes can
grow with the time it is at work, and has: `SERVER engine/build 512 64 180` works for
three minutes each time, and found a server that the kernel killed after six, where the
short run had passed.

`tests/mtr.py` needs a server with its test suite, best a debug build, whose
assertions check how an engine uses the server's interfaces. It runs MariaDB's
suite `storage_engine` on InnoDB and on MySup; [`tests/mtr_differs.txt`](tests/mtr_differs.txt)
names the tests that are to differ and why.

The bench harness checks the same on the table it measures: a run stops if
MySup's rows or its answers to sysbench's statements differ from InnoDB's
(`bench/README.md`, "What a run does").

## Things to know

- **The plugin is tied to one server version.** The server refuses an
  engine built for another, so a new server release is a rebuild.
- **It says it is experimental**, and a stable server loads nothing below
  gamma unless started with `plugin_maturity=experimental`.
- **supdb is pinned** to one commit in `core/Cargo.toml`, the one
  `bench/supdbrows` measured.
- **Both halves keep frame pointers**, as the server's own build does, so
  that a profile's stacks pass through them whole. The core is otherwise
  built as supdb's release profile says: `opt-level=3`, one codegen unit,
  link-time optimisation. The plugin's C++ is built `-O2`.
- **The plugin is under the GPL, version 2**, as anything built on the
  server's headers is, and declares so to the server. supdb is MIT, which
  may be linked into it. The repository carries no licence file yet.
