# The C interface M3 needs

A proposal, written against `docs/m3.md`, today's `mysup_core.h` (ABI 4) and the core's files as they stood in the working
tree on 2026-12-26 at 16:23 (`trans.rs`, `cursor.rs`, `store.rs`), which it only has to wrap. By 16:36 they had points 1, 2
and 8 below, and the view let go in a copy; the page had not. "Page" is `docs/m3.md`.
Server lines are of MariaDB 12.3.4.

Contents: 1 where the page does not fit through the line, 2 objects, threads and lending, 3 the header, 4 answers and
error codes, 5 which server call makes which core call, 6 what is given up of today's header.

## 1. Where the page does not fit through the line

The page says the core calls back for three things and otherwise answers calls. Eleven points need more than that, or
need saying. The first three give wrong results if guessed.

1. **`unlock_row()` belongs to a cursor.** The page: "it frees the lock only if the last read newly took it". Read as the
   transaction's last read, as `trans.rs` first had it, a join lets go the wrong lock:
   `join_read_key2` calls `unlock_row()` of the inner table for its *previous* row, after the outer table's next row was
   read and locked (`sql_select.cc:25563-25567`). So each cursor remembers the key its own last read newly locked. The
   lock is let go only if no other read of the transaction has met it since.
2. **A copy has a beginning, and only then an end.** `HA_EXTRA_END_COPY` arrives after every INSERT ... SELECT
   (`sql_insert.cc:4657`). The core must know whether a copy was begun, and do nothing at an end without one.
3. **Which reads make the view.** Only `mysup_next` and `mysup_get` with a plain want, and `mysup_view`. Never an
   estimate, a row count, an insert's look for a duplicate, a locking read, ANALYZE or a `clone()`. And wherever a view is
   held, a locked row newer than it is `MYSUP_CHANGED`, at READ COMMITTED too, where the view lives for one statement.
   That is InnoDB's rule (`lock0lock.cc:6656-6660`). It also keeps true that the buffer is a difference from the view.
4. **KILL is a call into the core**, from the killer's thread, while the owner may be asleep in another call. It is the
   only call allowed beside the owner's.
5. **A group's failure is found on the leader's thread.** `mysup_last_error` is per thread, so each follower has to set its
   own from the text in its answer.
6. **"Answers every further call with `HA_ERR_ROLLBACK`"** holds for calls that read or write rows and for COMMIT. It must
   not hold for the calls that end things: cursor stop, end of statement, savepoint undo, ROLLBACK, `info()`.
   `external_lock(F_UNLCK)` never fails.
7. **The core cannot derive an index key from a row**, so CHECK TABLE needs a function of the plugin's.
8. **A locking read by an index must not read the run again for each row.** The row's number says it: at or below the last
   commit published before the page was read, the entry still holds. The number stays inside the core.
9. **The last entry of a range.** The server calls `ha_index_last` and `HA_READ_PREFIX_LAST_OR_PREV` for MAX() from any
   engine with `HA_READ_ORDER` (`opt_sum.cc:119, 147, 163, 967`). Today that is error 1031.
10. **A table outlives its handlers.** A transaction that changed or locked a table holds it on its own account, since the
    server may close the handler before COMMIT (FLUSH TABLES, a full table cache).
11. **Stopping.** The page opens the store and never closes it. The plugin must call `mysup_stop` from
    `hton->panic(HA_PANIC_CLOSE)`: it ends the purge's thread before the library is unloaded, and writes the counters.

## 2. Objects, threads, lending

| Object | Made | Ends | Belongs to |
|---|---|---|---|
| the store | `mysup_start`, in the plugin's init | `mysup_stop` | the process. There is one, so no call names it |
| `mysup_table` | `mysup_table_open`, in `handler::open()` | `mysup_table_close`, and with the last transaction that used it | everybody. Its indexes never change. After TRUNCATE the name leads to another table, so the handler opens it again |
| `mysup_trx` | the first `external_lock`, `start_stmt` or consistent snapshot of a session | `mysup_trx_free`, in `hton->close_connection` | a session, in its `ha_data`. It serves one transaction after another. The server can give a session a second one for a while (`start_new_trans`) |
| `mysup_cursor` | `mysup_cursor_open`, in `handler::open()` | `mysup_cursor_close`, in `handler::close()` | a handler. It keeps nothing of a transaction: every call names both |
| a savepoint | `mysup_savepoint_set` | forgotten by the server without a word at COMMIT and ROLLBACK | the server's memory, `sizeof(mysup_savepoint)` bytes, plain numbers |

**Threads.** Calls with a transaction or a cursor come from whichever thread runs the session's statement: one at a time,
and with the thread pool not always the same one. `mysup_trx_kill`, the table calls, the AUTO_INCREMENT calls and the
counters may be called from any thread at any time.

`mysup_trx_free` must not meet a `mysup_trx_kill`. The server calls `kill_query` with `LOCK_thd_data` held and only where
`ha_data` is set (`sql_class.cc:2106-2147`, `handler.cc:1006-1015`), so `close_connection` first sets `ha_data` to null
(which takes that mutex) and then frees.

**Lending.** Everything handed to a call is the caller's and is not looked at after the call returns.

| Lent by the core | Until |
|---|---|
| `key` and `row_name` of `mysup_next` and `mysup_last` | the next `next`, `last`, `seek`, `stop` or `close` of the same cursor. Not ended by a write, a commit or another cursor: the server updates a row between two `next` |
| a name from `mysup_stat_name` | for ever |

Row images are copied into the server's record buffer, once. They do not have the commit number behind them.

**Commit is not interrupted.** A session killed while its group is on the way waits for the answer, since nobody can yet say
whether its commit is there.

**Callbacks** run on the session's own thread with no mutex of the core's held, except `log`, which may come from the
purge's thread. `wait_begins` for a row comes after the waiter is in the queue. In a debug build the plugin raises
InnoDB's two sync points there, `lock_wait_start` and `lock_wait_before_suspend` (`lock0lock.cc:2245, 2404`). Without
them `innodb.lock_delete_updated` and `innodb.avoid_deadlock_with_blocked` cannot run on MySup at all.

## 3. The header

```c
#ifndef MYSUP_CORE_H
#define MYSUP_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* -- answers ----------------------------------------------------------- */

#define MYSUP_OK 0           /* done. Of a read: there is no such row */
#define MYSUP_FOUND 1        /* of a read: here it is */
#define MYSUP_DUPLICATE 2    /* the key has a row. It is locked, and nothing was put */
#define MYSUP_EXISTS 3       /* there is a table of that name */
#define MYSUP_ABSENT 4       /* there is no table of that name */

#define MYSUP_ERR (-1)       /* mysup_last_error has why */
#define MYSUP_TIMEOUT (-2)   /* the lock was not free in time */
#define MYSUP_DEADLOCK (-3)  /* chosen to give way: the transaction is undone */
#define MYSUP_CHANGED (-4)   /* the row is newer than the view: the transaction is undone */
#define MYSUP_KILLED (-5)    /* the session was told to stop while it waited */
#define MYSUP_UNDONE (-6)    /* the transaction was undone before this call */
#define MYSUP_NEW_TABLE (-7) /* the table is newer than the view */
#define MYSUP_FULL (-8)      /* the transaction holds as much as it may */

#define MYSUP_ABI_VERSION 5u
uint32_t mysup_abi_version(void);
const char *mysup_supdb_rev(void);
size_t mysup_last_error(char *buf, size_t cap);

/* -- the store --------------------------------------------------------- */

enum { MYSUP_WAIT_ROW = 0, MYSUP_WAIT_COMMIT = 1 };
enum { MYSUP_LOG_NOTE = 0, MYSUP_LOG_WARNING = 1, MYSUP_LOG_ERROR = 2 };

/* The server, as far as the core has something to ask of it. `session` is
   what mysup_trx_new was given. */
typedef struct mysup_host {
  void (*wait_begins)(void *session, int what);
  void (*wait_ends)(void *session, int what);
  int (*killed)(void *session);
  void (*log)(int level, const char *message, size_t length);
  void (*die)(const char *message, size_t length); /* does not return */
} mysup_host;

/* Options come first (mysup_option, as today). dir is made where it is not
   there. */
int mysup_option(const char *name, const char *value);
int mysup_start(const char *dir, size_t dir_len, const mysup_host *host);
int mysup_stop(void);

size_t mysup_stat_count(void);
const char *mysup_stat_name(size_t i);
int mysup_stats(uint64_t *out, size_t n);

/* -- tables: each call is one commit, on the device when it answers ----- */

typedef struct mysup_table mysup_table;

/* An index for each of `widths`, the bytes its columns take, the primary
   key's first. `next` is the first AUTO_INCREMENT value, 1 where nothing was
   asked for. MYSUP_EXISTS, unless `replace`: then the table of that name goes
   and this one, empty, takes its place in the same commit (TRUNCATE). */
int mysup_table_create(const char *name, size_t name_len,
                       const uint16_t *widths, size_t n_indexes,
                       uint64_t next, int replace);
int mysup_table_drop(const char *name, size_t name_len);
int mysup_table_rename(const char *from, size_t from_len, const char *to,
                       size_t to_len);
int mysup_table_open(const char *name, size_t name_len, mysup_table **out);
void mysup_table_close(mysup_table *table);
/* The bytes every key of index i begins with: writes 1, 2 or 5 of them and
   answers how many. The plugin puts them in front of the columns, once a
   key, in its own buffer. */
size_t mysup_index_prefix(const mysup_table *table, size_t i, uint8_t out[5]);

/* -- transactions ------------------------------------------------------ */

typedef struct mysup_trx mysup_trx;

enum { MYSUP_READ_COMMITTED = 0, MYSUP_REPEATABLE_READ = 1 };

int mysup_trx_new(void *session, mysup_trx **out);
void mysup_trx_free(mysup_trx *trx); /* undoes what is open */
/* From any thread: a wait ends, or the next one does not begin. */
void mysup_trx_kill(mysup_trx *trx);

/* Before a statement's first use of a table. Begins a transaction where none
   is open and is nothing otherwise: not a mark, and not a new statement.
   `alone`: the statement is all of it (autocommit). `most`: bytes its changes
   and its locks may take. */
int mysup_trx_begin(mysup_trx *trx, int isolation, int alone, uint64_t most);
/* The statement is over and stays (0) or is undone (1); the transaction goes
   on. The one place where the statement's mark moves and where READ
   COMMITTED's view ends. */
void mysup_trx_statement(mysup_trx *trx, int undo);
/* Answers when it is on the device. After any other answer nothing of it is
   there and the transaction is over. */
int mysup_trx_commit(mysup_trx *trx);
void mysup_trx_rollback(mysup_trx *trx);
/* Take the view now: START TRANSACTION WITH CONSISTENT SNAPSHOT. */
int mysup_trx_view(mysup_trx *trx);
/* Locks held: for savepoint_rollback_can_release_mdl. */
uint64_t mysup_trx_locks(const mysup_trx *trx);

typedef struct mysup_savepoint {
  uint64_t at[3];
} mysup_savepoint;
void mysup_savepoint_set(mysup_trx *trx, mysup_savepoint *out);
void mysup_savepoint_undo(mysup_trx *trx, const mysup_savepoint *to);
void mysup_savepoint_release(mysup_trx *trx, const mysup_savepoint *which);

/* -- reading ----------------------------------------------------------- */

enum { MYSUP_PLAIN = 0, MYSUP_SHARED = 1, MYSUP_EXCLUSIVE = 2 };

/* How a read is meant. PLAIN is by the view, which it takes if there is
   none. The others lock each row and read it as it is now, and never take
   the view. */
typedef struct mysup_want {
  uint8_t lock;
  uint8_t skip;     /* pass over a row somebody else has */
  uint32_t wait_ms; /* or wait so long; 0: not at all */
} mysup_want;

typedef struct mysup_cursor mysup_cursor;

int mysup_cursor_open(mysup_table *table, mysup_cursor **out);
void mysup_cursor_close(mysup_cursor *cursor);
/* Forget the page and the place. */
void mysup_cursor_stop(mysup_cursor *cursor);

/* The row under a primary key, to `row`, which must be its exact length. */
int mysup_get(mysup_cursor *cursor, mysup_trx *trx, const mysup_want *want,
              const uint8_t *key, size_t key_len, uint8_t *row,
              size_t row_len);

/* Stand before the first entry of index `index` at or above `from` and below
   `to`; `to_len` 0: to the index's end. Reads nothing yet. `max_keys`, where
   not 0, promises that there are no more keys than that between the two. */
int mysup_seek(mysup_cursor *cursor, size_t index, const mysup_want *want,
               const uint8_t *from, size_t from_len, const uint8_t *to,
               size_t to_len, uint64_t max_keys);
/* The next entry: its key, the name of its row (the primary key without the
   index's prefix) and, unless `row` is null, the row. A null `row` with a
   lock still locks the row and looks whether it is there. */
int mysup_next(mysup_cursor *cursor, mysup_trx *trx, uint8_t *row,
               size_t row_len, const uint8_t **key, size_t *key_len,
               const uint8_t **row_name, size_t *row_name_len);
/* The last entry at or above `from` and below `to`, read and lent as by
   mysup_next. The cursor then stands nowhere. */
int mysup_last(mysup_cursor *cursor, mysup_trx *trx, size_t index,
               const mysup_want *want, const uint8_t *from, size_t from_len,
               const uint8_t *to, size_t to_len, uint8_t *row, size_t row_len,
               const uint8_t **key, size_t *key_len, const uint8_t **row_name,
               size_t *row_name_len);
/* This cursor's last row was not wanted. Its lock goes if that read took it
   and no other read or write of the transaction has met it since. */
void mysup_unlock(mysup_cursor *cursor, mysup_trx *trx);

/* -- writing ------------------------------------------------------------

   `runs` holds keys of secondary indexes, prefix and columns, one behind the
   other in the order of the indexes. Their lengths are fixed, so none is
   sent. A row to be changed or deleted has been read under an exclusive lock
   by this transaction; anything else is refused. */

/* `runs`: a key for each secondary index. */
int mysup_insert(mysup_table *table, mysup_trx *trx, const uint8_t *key,
                 size_t key_len, const uint8_t *row, size_t row_len,
                 const uint8_t *runs, size_t runs_len, uint32_t wait_ms);
/* `changed` has bit i set where the key of secondary index i+1 changes, and
   `runs` has the old and the new key of each of those. `new_key` is null
   where the primary key stays. Where it does not, every bit is set, since
   the row's name is in every run. MYSUP_DUPLICATE is of `new_key`. */
int mysup_update(mysup_table *table, mysup_trx *trx, const uint8_t *key,
                 size_t key_len, const uint8_t *new_key, const uint8_t *row,
                 size_t row_len, uint64_t changed, const uint8_t *runs,
                 size_t runs_len, uint32_t wait_ms);
int mysup_delete(mysup_table *table, mysup_trx *trx, const uint8_t *key,
                 size_t key_len, const uint8_t *runs, size_t runs_len);

/* A copy into a table nobody else can open. From begin to end or abort,
   mysup_insert into it takes no lock and the core commits every 10,000 rows.
   `source_is_still`: nobody can change what the statement reads (an ALTER),
   so the core lets go the view with each of those commits and the scan of the
   source goes on in a new one. An end without a beginning is nothing. */
int mysup_copy_begin(mysup_table *table, mysup_trx *trx, int source_is_still);
int mysup_copy_end(mysup_table *table, mysup_trx *trx);
void mysup_copy_abort(mysup_table *table, mysup_trx *trx);

/* -- AUTO_INCREMENT: see auto-increment.md ------------------------------ */

/* The next n values that fit offset + i * increment, taken from the counter
   for good. Answers the first; past `max` it answers a value above max. */
uint64_t mysup_auto_reserve(mysup_table *table, uint64_t offset,
                            uint64_t increment, uint64_t n, uint64_t max);
/* A row with this value was put. */
void mysup_auto_raise(mysup_table *table, uint64_t value, uint64_t offset,
                      uint64_t increment, uint64_t max);
uint64_t mysup_auto_next(const mysup_table *table);

/* -- what the optimizer asks, and upkeep --------------------------------- */

/* Rows committed, and with a transaction its own on top. Never below 0. */
uint64_t mysup_rows(const mysup_table *table, const mysup_trx *trx);
/* What ANALYZE last counted of an index. */
void mysup_counted(const mysup_table *table, size_t index, uint64_t *rows,
                   uint64_t *keys);
/* Rows under one key of an index, roughly: a fold's record counts by its
   length. Takes no view. */
int mysup_count_key(mysup_table *table, mysup_trx *trx, const uint8_t *run,
                    size_t run_len, uint64_t *rows);
int mysup_analyze(mysup_table *table);
/* Compare every row with every index in one state of the store. `runs_of`
   writes a row's index keys as mysup_insert takes them. MYSUP_FOUND where
   they differ, with what in `why`. */
typedef void (*mysup_runs_of)(void *arg, const uint8_t *row, uint8_t *key,
                              uint8_t *runs);
int mysup_check(mysup_table *table, mysup_runs_of runs_of, void *arg,
                char *why, size_t cap);
/* Everything sealed and merged. Every commit waits until it is done. */
int mysup_settle(void);

#ifdef __cplusplus
}
#endif

#endif
```

## 4. Answers and error codes

"Mark" is `thd->mark_transaction_to_rollback(all)` (`sql_class.cc:6735`). It is no plugin service: InnoDB and MyRocks
call the method through a wrapper of their own.

| Answer | Error to the server | Before returning it | Client sees |
|---|---|---|---|
| `TIMEOUT` | `HA_ERR_LOCK_WAIT_TIMEOUT` 146 | nothing. Do not mark with `false`: it is a plain assignment and takes back an earlier `true` | 1205 |
| `DEADLOCK` | `HA_ERR_LOCK_DEADLOCK` 149 | mark `true` | 1213 |
| `CHANGED` | `HA_ERR_RECORD_CHANGED` 123 | the same | 1020 |
| `KILLED` | `HA_ERR_ABORTED_BY_USER` 188 | nothing | the server's own answer for the KILL |
| `UNDONE` | `HA_ERR_ROLLBACK` 200 | mark `true` | 4060 |
| `NEW_TABLE` | `HA_ERR_TABLE_DEF_CHANGED` 159 | nothing | 1412 |
| `DUPLICATE` | `HA_ERR_FOUND_DUPP_KEY` 121 | `errkey= primary_key`, also from `update_row` | 1062 |
| `FULL` | a code of its own above `HA_ERR_LAST`, text by `get_error_message()` | nothing: the statement is undone, which gives its room back, and the client may commit the rest | 1296 with the text |
| `EXISTS` | `HA_ERR_TABLE_EXIST` 156 | | 1050 |
| `ABSENT` | `HA_ERR_NO_SUCH_TABLE` 155, and `ENOENT` from `delete_table` | | 1051 for a DROP |
| `ERR` | `HA_ERR_INTERNAL_ERROR` 122, text by `mysup_last_error` | | 1296 |

An answer of COMMIT other than `OK` leaves the core with nothing open. The server does not call `rollback` after a failed
one-engine commit (`handler.cc:2282-2300`).

## 5. Which server call makes which core call

"Real" is `all || !(OPTION_NOT_AUTOCOMMIT | OPTION_BEGIN)`.

| Server | Core | Notes |
|---|---|---|
| plugin init | `mysup_option`..., `mysup_start` | `ignore_db_dirs_append("#mysup")` first |
| `hton->panic(HA_PANIC_CLOSE)` | `mysup_stop` | |
| `handler::create` | `table_create` | refuse what cannot be kept (below). `replace` where the command is TRUNCATE |
| `open` / `close` | `table_open`, `cursor_open` / the reverse | set `ref_length` and **`key_used_on_scan= primary_key`**: with the default the server changes rows while it scans the primary key and meets them again (`sql_update.cc:615-637`) |
| `clone` | as `open` | the clone gets `external_lock(F_RDLCK)` whatever the statement wants, so copy the lock strength from the original |
| `store_lock(type)` | none | decides PLAIN, SHARED or EXCLUSIVE. A table that an UPDATE, DELETE or INSERT ... SELECT only reads is PLAIN, by the page. `lock_count()` answers 0. Do nothing for `TL_IGNORE` |
| `external_lock(F_RDLCK, F_WRLCK)`, `start_stmt` | `trx_new` once, `trx_begin` | `trans_register_ha` before anything is read or written. SERIALIZABLE is refused in both |
| `external_lock(F_UNLCK)` | `cursor_stop` | answers 0 |
| `reset` | `cursor_stop` | |
| `hton->commit(all)` | real: `trx_commit`; else `trx_statement(0)` | |
| `hton->rollback(all)` | real: `trx_rollback`; else `trx_statement(1)` | also sent with `all` at ROLLBACK TO where MySup joined after the savepoint (`handler.cc:3401-3434`) |
| `savepoint_set`, `_rollback`, `_release` | `savepoint_*` | `savepoint_offset= sizeof(mysup_savepoint)` |
| `savepoint_rollback_can_release_mdl` | `trx_locks() == 0` | as InnoDB (`ha_innodb.cc:4875-4895`) |
| `start_consistent_snapshot` | `trx_begin`, `trx_view` | only at REPEATABLE READ. Without the hook the server leaves MySup out and says nothing where InnoDB is there |
| `kill_query` | `trx_kill` | |
| `close_connection` | `trx_free` | null `ha_data` first |
| `write_row` | AUTO_INCREMENT, `insert` | |
| `update_row`, `delete_row` | `update`, `delete` | keys from the old image |
| `index_read_map`, `index_first`, `read_range_first`, `rnd_init` | `seek`, `next`, or `get` for a whole primary key | the end of the range is given at the seek |
| `index_last`, `HA_READ_PREFIX_LAST`, `..._OR_PREV`, `HA_READ_BEFORE_KEY` | `last` | |
| `rnd_pos` | `get` | |
| `unlock_row` | `unlock` | |
| `extra(BEGIN_COPY, BEGIN_ALTER_IGNORE_COPY)` | `copy_begin` | `source_is_still` for every command but CREATE TABLE. Under IGNORE duplicates are passed over and the copy goes on |
| `extra(END_COPY)`, `extra(ABORT_COPY)` | `copy_end`, `copy_abort` | an abort answers `HA_ERR_ROLLBACK` only where a copy was on (`ha_innodb.cc:16421-16434`) |
| `extra`, any other | none | answers 0 |
| `info` | `rows`, `counted`, `auto_next` | **`stats.records` is never 0**: with 0, UPDATE and DELETE read nothing (`sql_update.cc:522`, `sql_delete.cc:648`) |
| `records_in_range` | `count_key` | |
| `analyze`, `check`, `optimize` | `analyze`, `check`, `settle` | |

**To be refused in `create()`**, since the core takes them for what they are not: descending key parts (wrong rows today),
FOREIGN KEY (dropped without a word today), TEMPORARY tables (`HTON_TEMPORARY_NOT_SUPPORTED`: after a crash nobody drops
them, and in a container the names come back, since they are made of the process id), partitions (`HTON_NO_PARTITION`).
The query cache is to be refused in `register_query_cache_table`.

## 6. What goes, against today's header

`mysup_put`, `mysup_commit(table)`, `mysup_settle(table, ...)`, `mysup_counts`, `mysup_count`, the whole `mysup_reader`
with `mysup_begin` and `mysup_end`, and `mysup_seek_key` (a seek with `max_keys` 1). Tables go by name, not by directory.
DROP and RENAME no longer need the table closed.

The brief's rules hold: only bytes and numbers cross, one call an operation, pages inside the cursor so that a row costs
one call and one copy, and every call catches a panic. One thing the brief does not foresee: a panic while a group is
being committed cannot be answered as an error, since what is staged would go out with the next group. Either the group
is dropped (`Db::rollback`) and everyone in it told, or the server stops. The core in the tree stops it.