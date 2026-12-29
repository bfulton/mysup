/* The line between MySup's two halves.

   On the server's side of it, C++: the handler, the plugin's registration,
   everything that touches a MySQL object. On the other, Rust: supdb, the
   transactions on top of it, and the ways through a table. Only bytes and
   numbers cross: no MySQL type, no Rust type. No Rust panic crosses: one is
   caught and answered as MYSUP_ERR, and the transaction it came in is undone.

   What the core knows of a table is its indexes, by number, and how many
   bytes the columns of each take. A key is the index's prefix
   (mysup_index_prefix) and then bytes that sort as the key's columns do.
   Under a primary key is the row, bytes that mean nothing to the core. An
   entry of a secondary index is a key and the name of its row: the row's
   primary key without the prefix.

   Everything handed to a call is the caller's, and is not looked at after the
   call returns. */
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
#define MYSUP_DUPLICATE 2    /* the key has a row. It is locked, and nothing
                                was put */
#define MYSUP_EXISTS 3       /* there is a table of that name */
#define MYSUP_ABSENT 4       /* there is nothing of that name */

#define MYSUP_ERR (-1)       /* mysup_last_error has why */
#define MYSUP_TIMEOUT (-2)   /* the lock was not free in time */
#define MYSUP_DEADLOCK (-3)  /* chosen to give way: the transaction is undone */
#define MYSUP_CHANGED (-4)   /* the row is newer than the view: the transaction
                                is undone */
#define MYSUP_KILLED (-5)    /* the session was told to stop */
#define MYSUP_UNDONE (-6)    /* the transaction was undone before this call */
#define MYSUP_NEW_TABLE (-7) /* the table is newer than the view */
#define MYSUP_FULL (-8)      /* the transaction holds as much as it may */
#define MYSUP_DAMAGED (-9)   /* the store holds what it should not:
                                mysup_last_error has what */

/* Changes whenever anything below changes its meaning. The plugin refuses
   to start against a core of another version. */
#define MYSUP_ABI_VERSION 11u
uint32_t mysup_abi_version(void);

/* The commit of supdb the core was built on: static, NUL-terminated. */
const char *mysup_supdb_rev(void);

/* The calling thread's last error, copied into buf, NUL-terminated and
   cut to fit. Answers the message's whole length. */
size_t mysup_last_error(char *buf, size_t cap);

/* -- the store ---------------------------------------------------------

   One store holds every table. It is opened when the plugin starts, before
   any other call here, and closed when the server ends. */
typedef struct mysup_store mysup_store;

enum { MYSUP_WAIT_ROW= 0, MYSUP_WAIT_COMMIT= 1 };
enum { MYSUP_LOG_NOTE= 0, MYSUP_LOG_WARNING= 1, MYSUP_LOG_ERROR= 2 };

/* The server, as far as the core has something to ask of it. `session` is
   what mysup_trx_new was given. Those that have one are called in the thread
   that has the session, the others in any. None is called with a lock of the
   core's held but waits_for, which must not come back to the core. */
typedef struct mysup_host
{
  void (*wait_begins)(void *session, int what);
  void (*wait_ends)(void *session, int what);
  int (*killed)(void *session);
  /* Whether waits_for is to be called. */
  int (*wants_to_know)(void *session);
  /* The session waits for a row that `other` has, or is to have before it.
     `other` does not end while this runs. Said of everybody who is before it,
     as the wait begins and whenever somebody goes in front. */
  void (*waits_for)(void *session, void *other);
  void (*log)(int level, const char *message, size_t length);
  void (*die)(const char *message, size_t length); /* does not return */
  /* There is more of the binary log to be read, if somebody waits for that. */
  void (*log_grew)(void);
} mysup_host;

/* An option of supdb's, for a store opened from now on: an error for a name
   or a value not listed here.

     read_advice    adaptive, random, normal, prefetch  (supdb's ReadAdvice)
     zpages         auto, off, always                   (supdb's ZPages)
     scan_prefetch  off, on
     memory_budget  bytes, from 16 MiB up: what the store may take of the
                    machine's memory (supdb's Options::memory_budget).
                    0: as supdb reads the machine, or the control group

   Until it is set, an option is supdb's default: the first of its list, and
   for memory_budget 0. */
int mysup_option(const char *name, const char *value);

/* The directory is made where it is not there. */
int mysup_start(const char *dir, size_t dir_len, const mysup_host *host,
                mysup_store **out);
/* Everything on the device and the store closed. Tables and sessions still
   held can be let go afterwards; whatever would write is refused. */
int mysup_stop(mysup_store *store);

/* What the core counts, and what supdb counts about its compact form and the
   reads around it. mysup_stat_name answers counter i's name, static and
   NUL-terminated, and null past the last; mysup_stats fills the first n. */
size_t mysup_stat_count(void);
const char *mysup_stat_name(size_t i);
int mysup_stats(const mysup_store *store, uint64_t *out, size_t n);

/* Everything sealed and merged. Every commit waits until it is done. */
int mysup_settle(const mysup_store *store);

/* -- tables ------------------------------------------------------------

   Each of these calls is one commit, on the device when it answers. */
typedef struct mysup_table mysup_table;

/* The primary key and the other indexes, in this order: how many columns each
   has, and, of one index behind the other, where each column ends in a key.
   `next` is the first AUTO_INCREMENT value, 0 or 1 where nothing else was asked
   for. MYSUP_EXISTS, unless `replace`: then the table of that name goes, and
   this one, empty, takes its place in the same commit. */
int mysup_table_create(const mysup_store *store, const char *name,
                       size_t name_len, const uint8_t *columns,
                       const uint16_t *ends, size_t n_indexes, uint64_t next,
                       int replace);
/* The space comes back later, from a thread of the core's own. */
int mysup_table_drop(const mysup_store *store, const char *name,
                     size_t name_len);
/* Every table whose name begins so. None is not an error. */
int mysup_tables_drop(const mysup_store *store, const char *prefix,
                      size_t prefix_len);
int mysup_table_rename(const mysup_store *store, const char *from,
                       size_t from_len, const char *to, size_t to_len);
/* The names of all tables, one call of `each` a name. */
int mysup_tables(const mysup_store *store,
                 void (*each)(void *arg, const char *name, size_t name_len),
                 void *arg);

/* A table held on to stays what it was: one replaced or dropped meanwhile
   goes when the last who holds it does. */
int mysup_table_open(const mysup_store *store, const char *name,
                     size_t name_len, const mysup_table **out);
void mysup_table_close(const mysup_table *table);
/* The bytes every key of index i begins with: writes 1, 2 or 5 of them and
   answers how many. */
size_t mysup_index_prefix(const mysup_table *table, size_t i, uint8_t out[5]);

/* -- altering a table ---------------------------------------------------

   What an ALTER can do without writing the table's rows anew: other columns, and
   indexes added, dropped and put into another order. Between begin and enter the
   table is read and written as before, by those who have it open as it was. */
typedef struct mysup_alter mysup_alter;

/* Bytes that a row brings along. */
typedef struct mysup_move
{
  uint32_t from, to, length;
} mysup_move;
/* And the bits that say which of its columns are NULL: for each the byte that has
   it, and a mask of it alone. No byte has bits and is moved. */
typedef struct mysup_bit
{
  uint16_t from, to;
  uint8_t from_mask, to_mask;
} mysup_bit;
/* How a row becomes one of the altered table. `length` is what it has now, and
   `row` is what it becomes, but for what it brings along. `signs` are for integers
   that get wider: `length` bytes full of the highest bit of the byte `from`. The
   rows stay as they are, and are made into those whenever they are read. */
typedef struct mysup_recast
{
  size_t length;
  const uint8_t *row;
  const mysup_move *moves;
  size_t n_moves;
  const mysup_move *signs;
  size_t n_signs;
  const mysup_bit *bits;
  size_t n_bits;
} mysup_recast;
/* A column of a new index's key: where in a row of the altered table there is an
   integer, least significant byte first. After the `last` one of a key the next
   index's begins. */
typedef struct mysup_part
{
  uint32_t at;
  uint8_t width, with_sign, last;
} mysup_part;

/* `recast`: null where the rows are what they were. `row_len`: of a row of the
   altered table. `parts`: the new indexes. From here on every commit writes to
   those, so this waits for nobody and nobody waits for it. */
int mysup_alter_begin(const mysup_store *store, const mysup_table *table,
                      const mysup_recast *recast, size_t row_len,
                      const mysup_part *parts, size_t n_parts,
                      mysup_alter **out);
/* Every row into the new indexes. `dir` is where to put what is sorted and does
   not fit into memory. MYSUP_KILLED where the session was. */
int mysup_alter_fill(const mysup_store *store, const mysup_alter *alter,
                     void *session, const char *dir, size_t dir_len);
/* Make the table of this name what it was altered to. Its indexes by number, the
   primary key's first: those it had, as they were, and behind them the new ones.
   Those that are not named are dropped. `next`: its next AUTO_INCREMENT value, or
   0 for the one it has. Nobody else has the table open, and no prepared
   transaction has changed it. Those who have it open have it as it was. */
int mysup_alter_enter(const mysup_store *store, mysup_alter *alter,
                      const char *name, size_t name_len, const uint32_t *indexes,
                      size_t n_indexes, uint64_t next);
/* The end of it, entered or not. Null is nothing. */
void mysup_alter_free(mysup_alter *alter);

/* Forms that the table's rows once had, each of them kept with the table. */
size_t mysup_table_forms(const mysup_table *table);
/* How often the table was altered. */
uint64_t mysup_table_version(const mysup_table *table);
/* MYSUP_FOUND where a table of this name was altered just so often. */
int mysup_table_is(const mysup_store *store, const char *name, size_t name_len,
                   uint64_t version);

/* -- transactions ------------------------------------------------------

   A mysup_trx is a session's, for one transaction after another. All calls
   with it but mysup_trx_kill, mysup_trx_commit_in_order and
   mysup_trx_commit_logged come from whichever thread has the session. */
typedef struct mysup_trx mysup_trx;

enum { MYSUP_READ_COMMITTED= 0, MYSUP_REPEATABLE_READ= 1 };

mysup_trx *mysup_trx_new(const mysup_store *store, void *session);
/* Undoes what is open. What is prepared for the client stays prepared, for
   mysup_decide. */
void mysup_trx_free(mysup_trx *trx);
/* From any thread: a wait looks whether the session was killed, now or as it
   begins. */
void mysup_trx_kill(const mysup_trx *trx);

/* Before a statement's first use of a table. Begins a transaction where none
   is open, and otherwise sets `most` alone. `alone`: the statement is all of
   the transaction. `most`: bytes its changes and its locks may take. */
void mysup_trx_begin(const mysup_trx *trx, int isolation, int alone,
                     uint64_t most);
/* The statement is over, and stays (0) or is undone (1); the transaction goes
   on. The view ends with it at READ COMMITTED. */
void mysup_trx_statement(const mysup_trx *trx, int undo);
/* Answers when it is on the device. After any other answer nothing of it is
   there. The transaction is over either way. Of one that is prepared, see
   below. */
int mysup_trx_commit(const mysup_trx *trx, int sync);
void mysup_trx_rollback(const mysup_trx *trx);

/* The transaction in two phases. After MYSUP_OK it is on the device under this
   name, and a commit of it cannot fail: the store does it, now or when it is
   next opened, or stops the server. After any other answer it is as it was.
   `own`: it is the client's own two-phase commit, and outlives the session. One
   that has changed nothing is not kept.

   Then either mysup_trx_rollback, or mysup_trx_commit. That answers when others
   can see the changes and, if it is to `sync` or the transaction is the client's
   own, when they are on the device. Otherwise a crash may leave the transaction
   prepared, and whoever wrote down that it commits says so again, by
   mysup_decide, until mysup_reach has answered. */
int mysup_trx_prepare(const mysup_trx *trx, const uint8_t *name,
                      size_t name_len, int own);
/* Commits are made in the order of these calls, and nothing is waited for:
   mysup_trx_commit has to follow, and then waits. From any thread, while the
   session waits for it. After this mysup_trx_rollback commits too. Nothing,
   for a transaction that is not prepared. */
void mysup_trx_commit_in_order(const mysup_trx *trx);
/* The same where the server's log is in the store (see there), for a transaction
   that is not prepared: `group` is what the log has of it, and that and its
   changes are one commit. With `sure`, for a caller that lets others go on before
   mysup_trx_commit has answered, that commit is not refused any more once this has
   answered MYSUP_OK; where it might be, it is waited for here. */
struct mysup_log_group;
int mysup_trx_commit_logged(const mysup_trx *trx,
                            const struct mysup_log_group *group, int sure);
/* Whether it was called, and nobody has waited for the commit yet. */
int mysup_trx_in_line(const mysup_trx *trx);
/* The session goes on without its transaction. One that the client has prepared
   stays, for mysup_decide, and any other is rolled back. */
void mysup_trx_leave(const mysup_trx *trx);
/* Take the view now, and not at the first plain read. */
int mysup_trx_view(const mysup_trx *trx);
/* Locks held. */
uint64_t mysup_trx_locks(const mysup_trx *trx);

int mysup_trx_is_prepared(const mysup_trx *trx);

/* Prepared transactions without a session: found when the store was opened, or
   left behind. The names of up to `most`, one call of `each` a name, and how
   many. They are told once each, until a call answers fewer than `most`; the
   next one begins anew. */
size_t mysup_prepared(const mysup_store *store, size_t most,
                      void (*each)(void *arg, const uint8_t *name,
                                   size_t name_len),
                      void *arg);
/* Commit one, or roll it back; on the device when this answers. MYSUP_ABSENT
   where there is none of that name. One whose session is just ending is waited
   for. */
int mysup_decide(const mysup_store *store, const uint8_t *name,
                 size_t name_len, int commit);
/* Every commit that was made or put in order before this call is to be seen when
   it answers, and on the device if it is to `sync`. */
int mysup_reach(const mysup_store *store, int sync);
/* Wait until no transaction that is prepared for a client has changed the table,
   but no longer than `most_ms`: MYSUP_TIMEOUT, or MYSUP_KILLED. Before that the
   table can be neither dropped nor replaced. `session` may be null. */
int mysup_table_wait(const mysup_store *store, const char *name,
                     size_t name_len, void *session, uint64_t most_ms);

/* Plain numbers, that can be forgotten without a word. */
typedef struct mysup_savepoint
{
  uint64_t at[3];
} mysup_savepoint;
void mysup_savepoint_set(const mysup_trx *trx, mysup_savepoint *out);
/* What was changed since is undone. The locks and the view stay, and so does
   the savepoint. */
void mysup_savepoint_undo(const mysup_trx *trx, const mysup_savepoint *to);
void mysup_savepoint_release(const mysup_trx *trx,
                             const mysup_savepoint *which);

/* -- reading ----------------------------------------------------------- */

enum { MYSUP_PLAIN= 0, MYSUP_SHARED= 1, MYSUP_EXCLUSIVE= 2 };

/* How a read is meant. MYSUP_PLAIN is by the view, which it takes if there is
   none. The others lock each row they answer and read it as it is now; they
   never take the view, but where one is held a row that is newer than it is
   MYSUP_CHANGED. */
typedef struct mysup_want
{
  uint8_t lock;
  uint8_t skip;     /* pass over a row that somebody else has */
  uint64_t wait_ms; /* or wait for it, so long at most */
} mysup_want;

/* An entry of an index, on loan from the cursor until it is sought, moved,
   stopped or closed. A write or a commit does not end the loan. */
typedef struct mysup_entry
{
  const uint8_t *key; /* with the index's prefix */
  size_t key_len;
  const uint8_t *name; /* the row's primary key, without its prefix */
  size_t name_len;
} mysup_entry;

/* A handler's way through a table. It keeps nothing of a transaction. */
typedef struct mysup_cursor mysup_cursor;

mysup_cursor *mysup_cursor_open(const mysup_table *table);
void mysup_cursor_close(mysup_cursor *cursor);
/* Forget where it stands. */
void mysup_cursor_stop(mysup_cursor *cursor);

/* The row under a primary key, to `row`, which has to be as long as it is. */
int mysup_get(mysup_cursor *cursor, const mysup_trx *trx,
              const mysup_want *want, const uint8_t *key, size_t key_len,
              uint8_t *row, size_t row_len);

/* Stand before the first entry of index `index` at or above `from` and below
   `to`, or before the index's end where `to_len` is 0. Reads nothing yet.
   `max_keys`, where it is not 0, promises that there are no more keys than
   that between the two. */
void mysup_seek(mysup_cursor *cursor, size_t index, const mysup_want *want,
                const uint8_t *from, size_t from_len, const uint8_t *to,
                size_t to_len, uint64_t max_keys);
/* The next entry and, unless `row` is null, its row. */
int mysup_next(mysup_cursor *cursor, const mysup_trx *trx, uint8_t *row,
               size_t row_len, mysup_entry *entry);
/* The last entry at or above `from` and below `to`. The cursor then stands
   nowhere. */
int mysup_last(mysup_cursor *cursor, const mysup_trx *trx, size_t index,
               const mysup_want *want, const uint8_t *from, size_t from_len,
               const uint8_t *to, size_t to_len, uint8_t *row, size_t row_len,
               mysup_entry *entry);
/* The row this cursor read last was not wanted. Its lock goes if that read
   took it and nothing of the transaction has met it since. */
void mysup_unlock(const mysup_cursor *cursor, const mysup_trx *trx);

/* -- writing -----------------------------------------------------------

   `runs` has keys of secondary indexes, whole, one behind the other in the
   order of the indexes. A row to be changed or deleted has been read under
   an exclusive lock by this transaction; anything else is refused. */

/* `runs`: a key for each secondary index. MYSUP_DUPLICATE where there is a row
   under the key. It stays locked: exclusively where the statement `replaces`
   such a row or changes it, shared where it does not. */
int mysup_insert(const mysup_table *table, const mysup_trx *trx,
                 const uint8_t *key, size_t key_len, const uint8_t *row,
                 size_t row_len, const uint8_t *runs, size_t runs_len,
                 int replaces, uint64_t wait_ms);
/* `changed` has bit i set where the key of index i + 1 changes, and `runs` has
   the old and the new key of each of those. `new_key` is null where the
   primary key stays. Where it does not, every bit is set: the row's name is in
   every index. MYSUP_DUPLICATE is of `new_key`, whose row stays locked,
   shared. */
int mysup_update(const mysup_table *table, const mysup_trx *trx,
                 const uint8_t *key, size_t key_len, const uint8_t *new_key,
                 const uint8_t *row, size_t row_len, uint64_t changed,
                 const uint8_t *runs, size_t runs_len, uint64_t wait_ms);
/* `runs`: as for mysup_insert, of the row as it was read. */
int mysup_delete(const mysup_table *table, const mysup_trx *trx,
                 const uint8_t *key, size_t key_len, const uint8_t *runs,
                 size_t runs_len);

/* A copy into a table that nobody else can open. From its beginning to its
   end, mysup_insert into the table takes no lock and the core commits now and
   then. `still`: nobody can change what the statement reads, so that it reads
   on in a new view after each of those commits. An end or an abort without a
   beginning is nothing; an abort answers MYSUP_FOUND where there was one. */
void mysup_copy_begin(const mysup_table *table, const mysup_trx *trx,
                      int still);
int mysup_copy_end(const mysup_table *table, const mysup_trx *trx);
int mysup_copy_abort(const mysup_table *table, const mysup_trx *trx);

/* -- AUTO_INCREMENT: from any thread ------------------------------------ */

/* Takes the next n values that are `offset` and a multiple of `increment`:
   answers the first. Above `max` it is none, and nothing was taken. */
uint64_t mysup_auto_reserve(const mysup_table *table, uint64_t offset,
                            uint64_t increment, uint64_t n, uint64_t max);
/* A row with this value was put. */
void mysup_auto_raise(const mysup_table *table, uint64_t value,
                      uint64_t offset, uint64_t increment, uint64_t max);
uint64_t mysup_auto_next(const mysup_table *table);

/* -- what the optimizer asks, and upkeep --------------------------------- */

/* Rows committed, and with a transaction its own on top. */
uint64_t mysup_rows(const mysup_table *table, const mysup_trx *trx);
/* Bytes of a row with its key on average: zero where it is not known. */
double mysup_row_bytes(const mysup_table *table);
/* Another number whenever what mysup_runs answers has changed. */
uint64_t mysup_stats_version(const mysup_table *table);
/* Rows that have the same values in the first column of an index, on average,
   in the first two, and so on: for as many as are known, `n` at most. Answers
   how many: 0 where nothing is known. */
size_t mysup_runs(const mysup_table *table, size_t index, double *runs,
                  size_t n);
/* About how many rows have keys from `from` on and below `to`, or to the end of
   the index where that is null: one at least. Takes no view. */
int mysup_estimate(const mysup_table *table, const mysup_trx *trx, size_t index,
                   const uint8_t *from, size_t from_len, const uint8_t *to,
                   size_t to_len, uint64_t *rows);
/* Count the keys of every index, and the rows under them. */
int mysup_analyze(const mysup_table *table, const mysup_trx *trx);
/* Compare every row with every index, in the transaction's view. `keys_of`
   writes a row's primary key and its keys in the secondary indexes, the latter
   as mysup_insert takes them. MYSUP_FOUND where something is wrong, with what
   in `why`. */
int mysup_check(mysup_cursor *cursor, const mysup_trx *trx, size_t row_len,
                void (*keys_of)(void *arg, const uint8_t *row, uint8_t *key,
                                uint8_t *runs),
                void *arg, char *why, size_t cap);

/* -- the server's binary log --------------------------------------------

   For a server whose log the store keeps. It is made of event groups, each with
   a place: a file and an offset in it, as the server names them, though there are
   no files. A place is counted in the bytes that a reader gets.

   A group gets its place when it is handed over, by mysup_trx_commit_logged or
   mysup_log_write. Those two, mysup_log_next, mysup_log_flush and mysup_log_reset
   are for one thread at a time, and the caller sees to that.

   A GTID state is the caller's own bytes. The store writes one down where a file
   begins, and every so often between. */

/* Pieces of a group that is too long to be kept until it commits, and what a
   group that is written by itself waits by. */
typedef struct mysup_running mysup_running;

typedef struct mysup_log_at
{
  uint64_t file;
  uint64_t offset;
  /* Of mysup_log_next: the state is to be handed over with the group. */
  int state;
} mysup_log_at;

/* A reader gets `first`, `rest`, the pieces of the one and those of the other. */
typedef struct mysup_log_group
{
  const uint8_t *first;
  size_t first_len;
  const uint8_t *rest;
  size_t rest_len;
  mysup_running *pieces[2]; /* or null. They are begun anew */
  const uint8_t *state;     /* the GTID state before the group */
  size_t state_len;
  /* Or null: the group commits a transaction of this name, which is to be known
     until mysup_log_forget. Where mysup_log_prepare had pieces for it, they are the
     group's. */
  const uint8_t *xid;
  size_t xid_len;
} mysup_log_group;

/* Where the next group goes. With `state`, that is a new file or it is time again. */
void mysup_log_next(const mysup_store *store, mysup_log_at *out);
/* How large a file becomes, about. */
void mysup_log_most(const mysup_store *store, uint64_t bytes);
/* Whether there is a log: mysup_log_flush makes one. */
int mysup_log_begun(const mysup_store *store);
/* Another file begins here. */
int mysup_log_flush(const mysup_store *store, const uint8_t *state, size_t len);
/* The log is forgotten, and begins anew with file 0. */
int mysup_log_reset(const mysup_store *store, const uint8_t *state, size_t len);
/* The files before `first` are forgotten, but never the last. Their space comes back
   later. */
int mysup_log_purge(const mysup_store *store, uint64_t first);

typedef struct mysup_log_file
{
  uint64_t number;
  uint64_t size;
  uint64_t made; /* seconds since 1970 */
} mysup_log_file;
/* Oldest first. */
void mysup_log_files(const mysup_store *store,
                     void (*each)(void *arg, const mysup_log_file *file),
                     void *arg);
/* The state where the first file begins, handed to `each`, whose answer this gives
   back. */
int mysup_log_first_state(const mysup_store *store,
                          int (*each)(void *arg, const uint8_t *state,
                                      size_t len),
                          void *arg);

mysup_running *mysup_running_new(const mysup_store *store);
void mysup_running_free(mysup_running *running);
/* Not on the device when it answers, but before a group that has it is. */
int mysup_running_write(mysup_running *running, const uint8_t *data, size_t len);
/* The pieces so far, and back to that. */
size_t mysup_running_savepoint(const mysup_running *running);
void mysup_running_back_to(mysup_running *running, size_t savepoint);
/* They are nobody's. */
void mysup_running_reset(mysup_running *running);

/* A group by itself. mysup_log_written has to follow, and answers when it is on the
   device. `running` may be among the group's pieces, and has no other group under
   way. `sure` as for mysup_trx_commit_logged. */
int mysup_log_write(const mysup_store *store, mysup_running *running,
                    const mysup_log_group *group, int sure);
int mysup_log_written(const mysup_store *store, mysup_running *running);

/* What the log says of a transaction with a name: all of its events are there
   and `engines` engines are to prepare it, or it is rolled back. On the device when
   these answer. */
enum { MYSUP_LOG_PREPARED= 0, MYSUP_LOG_COMMITTED= 1, MYSUP_LOG_ROLLED_BACK= 2 };
int mysup_log_prepare(const mysup_store *store, const uint8_t *xid, size_t len,
                      uint32_t engines, mysup_running *running);
int mysup_log_roll_back(const mysup_store *store, const uint8_t *xid, size_t len);
/* Whether the log has it as prepared, and not what became of it. */
int mysup_log_waits(const mysup_store *store, const uint8_t *xid, size_t len);
/* Every engine has done as the log says, though it need not be on the device there.
   Whoever gets another answer than 0 puts every engine's commits on the device and
   then has the log forget all that was over by then: that many, or with 0 all. */
uint64_t mysup_log_over(const mysup_store *store, const uint8_t *xid, size_t len);
int mysup_log_forget(const mysup_store *store, uint64_t all);
void mysup_log_xids(const mysup_store *store,
                    void (*each)(void *arg, const uint8_t *xid, size_t len,
                                 int said, uint32_t engines),
                    void *arg);

/* A reader reads on from its place through every file. It gets nothing that is not
   on the device. */
typedef struct mysup_log_reader mysup_log_reader;

/* From the last place whose state passes `test` (MYSUP_FOUND, or MYSUP_OK for one that
   does not). A state before one that passes has to pass too. The last call of
   `test` is with the state there. MYSUP_ABSENT where not even the first passes. */
int mysup_log_find(const mysup_store *store,
                   int (*test)(void *arg, const uint8_t *state, size_t len),
                   void *arg, mysup_log_reader **out);
/* From the first group that begins at this offset or behind it, in the `first` file or
   in this one. MYSUP_ABSENT where there is no such file. */
int mysup_log_seek(const mysup_store *store, int first, uint64_t file,
                   uint64_t offset, mysup_log_reader **out);
void mysup_log_close(mysup_log_reader *reader);
/* How many bytes: 0 where there is no more for now, less than that after an
   error. */
int64_t mysup_log_read(mysup_log_reader *reader, uint8_t *buf, size_t len);
/* Whether there may be something to read. */
int mysup_log_available(const mysup_log_reader *reader);
/* The place of the next byte. */
void mysup_log_where(const mysup_log_reader *reader, mysup_log_at *out);
/* The reader ends with the file it is in. */
void mysup_log_only_this_file(mysup_log_reader *reader);

#ifdef __cplusplus
}
#endif

#endif
