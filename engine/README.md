# The engine

MySup as a MariaDB storage engine. Two halves and a line between them:

| | |
|---|---|
| [`plugin/`](plugin/) | C++, the server's side: the handler class, the plugin's registration, and what turns the server's rows and keys into bytes. Everything that touches a MySQL object, and nothing else. |
| [`core/`](core/) | Rust: supdb, and everything that needs no MySQL header. Built as a static library and linked into the plugin. |
| [`core/include/mysup_core.h`](core/include/mysup_core.h) | The line. Only bytes cross it, a call answers ok or an error with its reason, and no Rust panic crosses. |

## What there is

The read path. A table is created with its keys, loaded through `INSERT`,
and then read by its primary key and by its secondary indexes, a row or a
range at a time. It answers sysbench's read tests as InnoDB does;
[`docs/m1.md`](../docs/m1.md) has how fast.

What it does not do yet:

- **Change a row.** `UPDATE` and `DELETE` are refused.
- **Transact.** A statement reads one state of the table from its start to
  its end. What it writes is committed at its end, and every 10,000 rows
  on the way, so that a statement that writes a whole table does not hold
  all of it in memory. `BEGIN` and `COMMIT` are accepted and mean nothing
  to it. `ROLLBACK` undoes nothing.
- **Keep a commit through a crash.** A commit is not synced. `ANALYZE TABLE`
  and a clean shutdown bring the store to rest on disk.
- **Read backward.** A descending order is read forward and sorted by the
  server, and `MAX(id)` is refused with an error.
- **Add an index in place.** `CREATE INDEX` is the server's copy of the
  whole table into a new one.
- **Take any key.** A key is made of integer columns declared `NOT NULL`,
  and the primary key is the only unique one. A table needs a primary key.
- **Take any row.** No `BLOB` or `TEXT` column, and no `AUTO_INCREMENT`:
  the row is given its id.

## How a table is kept

One supdb store per table, a directory `<table>.supdb` beside its `.frm`.

- **A row** is the server's own image of it (`record[0]`), whole, under its
  primary key. Reading one is a lookup and a copy. That is what a table
  whose columns have fixed places allows, and sysbench's is one.
- **A key** is a tag byte, the index's number plus one, then each column as
  bytes that compare the way the column does: an integer most significant
  byte first, its sign bit turned over where it has one.
- **A secondary index** keeps, under each of its keys, the primary keys of
  the rows that have it. supdb holds many values under one key, so the
  rows of one `k` are one lookup.
- **Counts** of keys and rows per index are kept as rows are written and
  saved with the store. The optimizer's row estimates come from them.

What the optimizer asks before it reads is answered without reading rows:

| It asks | MySup answers |
|---|---|
| How many rows have this key of an index? | supdb's count for the key: one lookup. |
| How many rows between two values of an integer column? | No more than the values between them, times the index's rows per key. Nothing is read. |
| Anything else | A tenth of the table. |

A range whose width is known that way is also read in one piece, since the
scan knows where it will end before it starts.

## What supdb is told, and what it tells

Three of supdb's options are the server's to set at its start. Everything
else is supdb's default.

| Variable | Values | |
|---|---|---|
| `mysup_read_advice` | `adaptive`, `random`, `normal`, `prefetch` | How supdb advises the kernel about a table's files (`supdb::ReadAdvice`). |
| `mysup_zpages` | `auto`, `off`, `always` | supdb's compact form of a table (`supdb::ZPages`): built and read when reads wait on the device, never, or built at `ANALYZE TABLE` and always read. |
| `mysup_scan_prefetch` | `off`, `on` | Whether a range read from the compact form asks the kernel for the pages it will cross before reading the first. Off, the default, leaves it to supdb: a handle asks while its looks at the page cache find two or more of a range's pages out of memory, and not otherwise. On asks at every range (`Options::zpages_scan_prefetch`, an experiment of supdb's). |

`SHOW GLOBAL STATUS LIKE 'Mysup_z%'` shows what supdb counts about that
compact form and the reads around it, summed over the tables open: which
form answered (`Mysup_z_reads`, `Mysup_z_counts` against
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
python3 engine/test.py /opt/servers/mariadb-12.3.4      # the plugin in a server
```

The package is in `archive.mariadb.org/mariadb-12.3.4/repo/ubuntu`, and
the server unpacked the same way is the one the bench harness runs
(`bench/README.md`, "Another server"). `build.sh` wants cargo, cmake, ninja
and a C++ compiler.

`test.py` starts a server of its own, as root. It loads the same rows into
a table of sysbench's shape in InnoDB and in MySup and asks both the same
44 queries: every statement sysbench's read tests send, the edges of each
(a missing key, an empty range, the first and last row), descending
orders, and other key shapes (signed, unsigned, two columns). Every answer
must be InnoDB's, and the optimizer's plan for sysbench's five statements
must be InnoDB's too. It asks again after `ANALYZE`, after an index added
to a loaded table, after 25,000 rows written by one statement, after a
rename and a restart, with `mysup_read_advice=prefetch` and
`mysup_zpages=always`, and with `mysup_scan_prefetch=on`. It checks that each thing in the list above is
refused with an error.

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
