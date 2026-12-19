# The engine

MySup as a MariaDB storage engine. Two halves and a line between them:

| | |
|---|---|
| [`plugin/`](plugin/) | C++, the server's side: the handler class and the plugin's registration. Everything that touches a MySQL object, and nothing else. |
| [`core/`](core/) | Rust: supdb, and everything that needs no MySQL header. Built as a static library and linked into the plugin. |
| [`core/include/mysup_core.h`](core/include/mysup_core.h) | The line. Only bytes cross it, a call answers ok or an error with its reason, and no Rust panic crosses. |

## What there is

The skeleton. `CREATE TABLE ... ENGINE=MYSUP` makes a supdb store, a
directory beside the table's `.frm`. The table opens, scans and drops. It
holds no rows: a scan ends at once, and a write is refused. Keys, renames
and BLOB columns are refused too.

It exists to show the whole route works before the read path is built on
it: a plugin built outside the server's source tree, with supdb inside it,
loaded into a stock server.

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
and a C++ compiler. `test.py` starts a server of its own, as root, and
checks: the plugin loads, the core answers through it, a table is created
with its store, scanned, opened twice by one statement, there after a
restart and gone after a drop, and what the skeleton cannot do is refused
with an error.

## Things to know

- **The plugin is tied to one server version.** The server refuses an
  engine built for another, so a new server release is a rebuild.
- **It says it is experimental**, and a stable server loads nothing below
  gamma unless started with `plugin_maturity=experimental`.
- **supdb is pinned** to one commit in `core/Cargo.toml`, the one
  `bench/supdbrows` measured.
- **The plugin is under the GPL, version 2**, as anything built on the
  server's headers is, and declares so to the server. supdb is MIT, which
  may be linked into it. The repository carries no licence file yet.
