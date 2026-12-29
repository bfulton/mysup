/* MySup: a MariaDB storage engine built on supdb.

   This file is the server's side of the line drawn in mysup_core.h: the
   handler class, the plugin's registration, what ties a session's transaction
   to the server's, and what turns the server's rows and keys into the bytes the
   core keeps. Nothing here could live on the other side, and nothing here
   decides who waits for whom or what a crash leaves.

   How a table is kept. A row is the server's own image of it, record[0],
   whole, under its primary key. Reading one is a copy and nothing else,
   which is what a table of columns of fixed place allows. A key is the bytes
   the core has for the index and then each column of the key as bytes that
   compare the way the column does: an integer most significant byte first, with
   its sign bit turned over where it has one. An entry of a secondary index
   names its row by the columns of the row's primary key. */

#define MYSQL_SERVER 1
#include <my_global.h>
#include <mysql/plugin.h>
#include <mysql/service_thd_wait.h>
#include <mysqld_error.h>
#include <string>
#include <vector>
#include "sql_class.h"
#include "sql_show.h"
#include "set_var.h"
#include "handler.h"
#include "table.h"
#include "field.h"
#include "sql_alter.h"
#include "log.h"
#include "mysqld.h"

#include "mysup_core.h"
#include "binlog.h"

/* The server's, for engines: of replicas that apply in parallel. It has them in
   no header. */
extern "C" int thd_need_wait_reports(const MYSQL_THD thd);
extern "C" int thd_rpl_deadlock_check(MYSQL_THD thd, MYSQL_THD other);

namespace {

/* What the engine will take, said to the server so that it refuses the
   rest by itself. */
const uint KEYS_TAKEN= 16;
const uint KEY_PARTS_TAKEN= 8;
const uint KEY_LENGTH_TAKEN= KEY_PARTS_TAKEN * 8;
/* A key as the core sees it: the index's prefix and the columns. */
const size_t PREFIX_ROOM= 5;
const size_t KEY_ROOM= PREFIX_ROOM + KEY_LENGTH_TAKEN;

/* What the store reads of a file at least. */
const uint BLOCK= 4096;

/* Errors of MySup's own, whose words come from get_error_message(). */
const int MYSUP_HA_ERR_FULL= HA_ERR_LAST + 1;
const int MYSUP_HA_ERR_CORE= HA_ERR_LAST + 2;

handlerton *mysup_hton;
mysup_store *store;

/* The core said no outside of any row: tell the client why, in the core's own
   words. */
int core_failed(const char *doing)
{
  char reason[512];
  mysup_last_error(reason, sizeof reason);
  my_printf_error(ER_UNKNOWN_ERROR, "MySup: %s: %s", MYF(0), doing, reason);
  return HA_ERR_INTERNAL_ERROR;
}

int unsupported(const char *what)
{
  my_printf_error(ER_UNKNOWN_ERROR, "MySup: %s", MYF(0), what);
  return HA_ERR_UNSUPPORTED;
}

/* A column a key can be made of: an integer, never NULL. */
bool orderable(const KEY_PART_INFO &part)
{
  if (part.null_bit)
    return false;
  switch (part.field->real_type()) {
  case MYSQL_TYPE_TINY:
  case MYSQL_TYPE_SHORT:
  case MYSQL_TYPE_INT24:
  case MYSQL_TYPE_LONG:
  case MYSQL_TYPE_LONGLONG:
    return true;
  default:
    return false;
  }
}

bool is_signed(const KEY_PART_INFO &part)
{
  return !(part.field->flags & UNSIGNED_FLAG);
}

/* One column: the server keeps an integer least significant byte first,
   in a row and in a key it hands over alike. */
void order_part(const KEY_PART_INFO &part, const uchar *from, uchar *to)
{
  const uint n= part.length;
  for (uint i= 0; i < n; i++)
    to[i]= from[n - 1 - i];
  if (is_signed(part))
    to[0]^= 0x80;
}

void restore_part(const KEY_PART_INFO &part, const uchar *from, uchar *to)
{
  const uint n= part.length;
  for (uint i= 0; i < n; i++)
    to[n - 1 - i]= from[i];
  if (is_signed(part))
    to[n - 1]^= 0x80;
}

/* The columns of a key, from a row. Answers where it ended. */
uchar *order_row(const KEY &key, const uchar *row, uchar *to)
{
  for (uint i= 0; i < key.user_defined_key_parts; i++)
  {
    const KEY_PART_INFO &part= key.key_part[i];
    order_part(part, row + part.offset, to);
    to+= part.length;
  }
  return to;
}

/* The same from a key as the server hands one over, its first `parts`
   columns one after another. */
uchar *order_tuple(const KEY &key, const uchar *tuple, uint parts, uchar *to)
{
  for (uint i= 0; i < parts; i++)
  {
    const KEY_PART_INFO &part= key.key_part[i];
    order_part(part, tuple, to);
    tuple+= part.store_length;
    to+= part.length;
  }
  return to;
}

/* A key's columns put back into a row, for a read that wants the index's
   columns and no others. `from` is past the index's prefix. */
void row_of_key(const KEY &key, const uchar *from, uchar *row)
{
  for (uint i= 0; i < key.user_defined_key_parts; i++)
  {
    const KEY_PART_INFO &part= key.key_part[i];
    restore_part(part, from, row + part.offset);
    from+= part.length;
  }
}

/* A key of an index, or the first columns of one: a place in the index, before
   everything that begins so. */
struct Place
{
  uchar bytes[KEY_ROOM + 1];
  size_t length= 0;

  /* From before everything that begins so to behind it. False where nothing
     of the index is: `prefix` is the index's own part. */
  bool step_past(size_t prefix)
  {
    for (size_t i= length; i-- > prefix;)
      if (++bytes[i] != 0)
        return true;
    return false;
  }
};

/* An integer as the server keeps it. */
longlong integer_at(const uchar *from, uint length, bool with_sign)
{
  ulonglong v= 0;
  for (uint i= length; i-- > 0;)
    v= (v << 8) | from[i];
  if (with_sign && length < 8 && (v & (1ULL << (length * 8 - 1))))
    v|= ~0ULL << (length * 8);
  return (longlong) v;
}

/* How many keys an index of one integer column can hold between two
   bounds: an upper bound that costs nothing, since the keys are whole
   numbers. Zero where it cannot be said. */
ulonglong keys_between(const KEY &key, const key_range *low,
                       const key_range *high)
{
  if (!low || !high || key.user_defined_key_parts != 1)
    return 0;
  const KEY_PART_INFO &part= key.key_part[0];
  if (low->length != part.store_length || high->length != part.store_length)
    return 0;
  if (!is_signed(part) && part.length == 8)
    return 0;
  longlong lo= integer_at(low->key, part.length, is_signed(part));
  longlong hi= integer_at(high->key, part.length, is_signed(part));
  if (low->flag == HA_READ_AFTER_KEY)
    lo++;
  if (high->flag == HA_READ_BEFORE_KEY)
    hi--;
  if (hi < lo)
    return 1;
  ulonglong span= (ulonglong) hi - (ulonglong) lo;
  return span == ~0ULL ? 0 : span + 1;
}

/* -- a session's transaction ---------------------------------------------- */

MYSQL_THDVAR_ULONG(lock_wait_timeout, PLUGIN_VAR_RQCMDARG,
                   "Seconds a statement waits for a row that another "
                   "transaction has locked, before it fails with error 1205. A "
                   "statement's own WAIT, NOWAIT or lock_wait_timeout goes "
                   "before it",
                   nullptr, nullptr, 50, 0, 1024 * 1024 * 1024, 0);

MYSQL_THDVAR_ULONGLONG(max_transaction_bytes, PLUGIN_VAR_RQCMDARG,
                       "Memory that the changes and the locks of one "
                       "transaction may take. A statement that would go past "
                       "it fails. Committing takes about as much again",
                       nullptr, nullptr, 1ULL << 30, 1ULL << 16, ULONGLONG_MAX,
                       0);

mysup_trx *trx_of(THD *thd)
{
  return static_cast<mysup_trx *>(thd_get_ha_data(thd, mysup_hton));
}

/* Whether the server's word for a statement's end means the transaction's. */
bool ends_all(THD *thd, bool all)
{
  return all || !thd_test_options(thd, OPTION_NOT_AUTOCOMMIT | OPTION_BEGIN);
}

/* How long this statement waits for a row, in milliseconds. SELECT ... WAIT n
   and NOWAIT are, to the server, SET STATEMENT lock_wait_timeout. */
uint64_t patience(THD *thd)
{
  uint64_t seconds= THDVAR(thd, lock_wait_timeout);
  if (!thd->lex->stmt_var_list.is_empty())
  {
    List_iterator_fast<set_var_base> all(thd->lex->stmt_var_list);
    while (set_var_base *one= all++)
      if (one->is_system() &&
          !strcasecmp(static_cast<set_var *>(one)->var->name.str,
                      "lock_wait_timeout"))
        seconds= thd->variables.lock_wait_timeout;
  }
  return seconds * 1000;
}

/* Whether the server keeps its log inside an engine, and that is not this one. */
bool log_elsewhere()
{
  return opt_binlog_engine_hton && opt_binlog_engine_hton != mysup_hton;
}

/* The server names a transaction by the number of its query, and those begin at 1
   with each start. A log inside another engine goes on over a start. After a
   crash the server then takes a transaction that never came to the log for
   an older one that did, by the same name, and has us commit it (12.3.4). So where
   the log is kept that way the number is one that was never there: at the
   server's start, the time in microseconds. */
ulonglong first_number;
Atomic_counter<ulonglong> next_number;

void name_anew(THD *thd)
{
  XID &name= thd->transaction->implicit_xid;
  if (log_elsewhere() && name.get_my_xid() < first_number)
    name.set(next_number++);
}

/* A statement is about to use a table: the session's transaction, begun and
   known to the server, or null after an error the client has been told. */
mysup_trx *begin(THD *thd)
{
  auto isolation= thd_tx_isolation(thd);
  switch (thd_sql_command(thd)) {
  case SQLCOM_CHECK:
  case SQLCOM_ANALYZE:
  case SQLCOM_OPTIMIZE:
  case SQLCOM_CHECKSUM:
    /* They look at a table by itself, in one state of it. And the server
       takes a table that it cannot lock for them to be corrupt. */
    if (isolation == ISO_SERIALIZABLE)
      isolation= ISO_REPEATABLE_READ;
    break;
  default:
    break;
  }
  if (isolation == ISO_SERIALIZABLE)
  {
    my_printf_error(ER_ISOLATION_MODE_NOT_SUPPORTED,
                    "MySup supports READ COMMITTED and REPEATABLE READ, and "
                    "not SERIALIZABLE", MYF(0));
    return nullptr;
  }
  if (thd->transaction->xid_state.is_explicit_XA() && !mysup_hton->prepare)
  {
    unsupported("no XA transactions, as the server was running when the plugin "
                "was loaded: load it at the server's start");
    return nullptr;
  }
  mysup_trx *trx= trx_of(thd);
  if (!trx)
  {
    trx= mysup_trx_new(store, thd);
    thd_set_ha_data(thd, mysup_hton, trx);
  }
  /* After an XA COMMIT that failed the server has the session go on, without the
     transaction. It is to be decided by its name. */
  else if (mysup_trx_is_prepared(trx))
    mysup_trx_leave(trx);
  const bool alone= ends_all(thd, false);
  trans_register_ha(thd, false, mysup_hton, 0);
  if (!alone)
    trans_register_ha(thd, true, mysup_hton, 0);
  name_anew(thd);
  mysup_trx_begin(trx,
                  isolation == ISO_REPEATABLE_READ ? MYSUP_REPEATABLE_READ
                                                   : MYSUP_READ_COMMITTED,
                  alone, THDVAR(thd, max_transaction_bytes));
  return trx;
}

/* Where the server keeps its log inside another engine, that log is on the
   device only once that engine says so. What it has of a transaction must be
   there before the transaction is here: it can be repeated from the log, and
   the log not from it. */
void log_first()
{
  if (log_elsewhere() && opt_binlog_engine_hton->flush_logs)
    opt_binlog_engine_hton->flush_logs(opt_binlog_engine_hton);
}

int prepare(THD *thd, bool all)
{
  mysup_trx *trx= trx_of(thd);
  /* Of a statement inside a transaction there is nothing to promise. */
  if (!trx || !ends_all(thd, all))
    return 0;
  /* XA COMMIT ... ONE PHASE has the client's name and is not in the client's
     hands: the server's log has it by the server's. */
  const bool own= thd->transaction->xid_state.is_explicit_XA() &&
                  thd_sql_command(thd) == SQLCOM_XA_PREPARE;
  const StoredName name(own ? *thd->transaction->xid_state.get_xid()
                      : thd->transaction->implicit_xid);
  switch (mysup_trx_prepare(trx, name.bytes, name.length, own)) {
  case MYSUP_OK:
    return 0;
  case MYSUP_UNDONE:
    return HA_ERR_ROLLBACK;
  default:
    return core_failed("preparing a commit");
  }
}

/* In whatever thread writes the server's log, for one transaction of it after
   another. */
void commit_ordered(THD *thd, bool)
{
  mysup_trx *trx= trx_of(thd);
  if (!trx)
    return;
  if (!opt_binlog_engine_hton)
    mysup_trx_commit_in_order(trx);
  /* A log inside another engine gets the transaction only after this. Then
     commit() does it all. */
  else if (!log_elsewhere() && !mysup_trx_is_prepared(trx))
    binlog::commit_ordered(thd, trx);
}

/* The server would forget what its log has up to now. */
void commit_checkpoint_request(void *cookie)
{
  if (mysup_reach(store, 1) == MYSUP_OK)
    commit_checkpoint_notify_ha(cookie);
}

/* The prepared transactions nobody has in hand, for the server to decide or to
   show to its clients: as many as there is room for, and the others when it asks
   again. */
int recover(XID *list, uint room)
{
  auto each= [](void *to, const uint8_t *name, size_t length) {
    StoredName::read(name, length, (*static_cast<XID **>(to))++);
  };
  return (int) mysup_prepared(store, room, each, &list);
}

/* X/Open's answers. The server only looks whether it is the first. */
enum { X_DONE= 0, X_ERROR= -3, X_UNKNOWN= -4 };

int decide(const XID &xid, bool commit)
{
  log_first();
  const StoredName name(xid);
  /* The server goes on to here where its log could not have the commit. */
  if (commit && binlog::lacks(name))
  {
    my_printf_error(ER_ERROR_DURING_COMMIT,
                    "MySup: the binary log does not have the commit, and so the "
                    "transaction stays prepared", MYF(0));
    return X_ERROR;
  }
  switch (mysup_decide(store, name.bytes, name.length, commit)) {
  case MYSUP_OK:
    return X_DONE;
  case MYSUP_ABSENT:
    return X_UNKNOWN;
  default:
    /* The server goes by this, and not by the answer. */
    core_failed("deciding an XA transaction");
    return X_ERROR;
  }
}

int commit_by_xid(XID *xid) { return decide(*xid, true); }
int rollback_by_xid(XID *xid) { return decide(*xid, false); }

int commit(THD *thd, bool all)
{
  mysup_trx *trx= trx_of(thd);
  if (!trx)
    return 0;
  if (!ends_all(thd, all))
  {
    mysup_trx_statement(trx, 0);
    return 0;
  }
  /* A log in files has said that this commits, and is read again after a crash
     until commit_checkpoint_request has its answer. One inside another engine is
     done with the transaction as soon as this returns. And with no log the
     server keeps a file for two engines at once, but does not look into it
     after a crash, and rolls back whatever it finds prepared (12.3.4). With the
     log in this store nothing is prepared but for a client. */
  const bool sync= mysup_trx_is_prepared(trx) &&
                   (opt_binlog_engine_hton || !opt_bin_log);
  if (sync)
    log_first();
  switch (mysup_trx_commit(trx, sync)) {
  case MYSUP_OK:
    return 0;
  case MYSUP_UNDONE:
    return HA_ERR_ROLLBACK;
  default:
    char reason[512];
    mysup_last_error(reason, sizeof reason);
    my_printf_error(ER_ERROR_DURING_COMMIT, "MySup: committing: %s", MYF(0),
                    reason);
    return HA_ERR_INTERNAL_ERROR;
  }
}

int rollback(THD *thd, bool all)
{
  if (mysup_trx *trx= trx_of(thd))
  {
    if (ends_all(thd, all))
      mysup_trx_rollback(trx);
    else
      mysup_trx_statement(trx, 1);
  }
  return 0;
}

int savepoint_set(THD *thd, void *sv)
{
  mysup_savepoint_set(trx_of(thd), static_cast<mysup_savepoint *>(sv));
  return 0;
}

int savepoint_rollback(THD *thd, void *sv)
{
  mysup_savepoint_undo(trx_of(thd), static_cast<mysup_savepoint *>(sv));
  return 0;
}

int savepoint_release(THD *thd, void *sv)
{
  mysup_savepoint_release(trx_of(thd), static_cast<mysup_savepoint *>(sv));
  return 0;
}

/* The locks outlive the savepoint, and a table with a locked row must not be
   dropped or altered. */
bool savepoint_rollback_can_release_mdl(THD *thd)
{
  mysup_trx *trx= trx_of(thd);
  return !trx || mysup_trx_locks(trx) == 0;
}

int start_consistent_snapshot(THD *thd)
{
  if (thd_tx_isolation(thd) != ISO_REPEATABLE_READ)
  {
    push_warning(thd, Sql_condition::WARN_LEVEL_WARN, ER_UNKNOWN_ERROR,
                 "MySup: WITH CONSISTENT SNAPSHOT means nothing below "
                 "REPEATABLE READ");
    return 0;
  }
  mysup_trx *trx= begin(thd);
  if (!trx)
    return HA_ERR_UNSUPPORTED;
  return mysup_trx_view(trx) == MYSUP_OK ? 0 : core_failed("taking a view");
}

/* In the thread that kills, which holds the victim's LOCK_thd_data. */
void kill_query(handlerton *, THD *thd, enum thd_kill_levels)
{
  if (mysup_trx *trx= trx_of(thd))
    mysup_trx_kill(trx);
}

int close_connection(THD *thd)
{
  mysup_trx *trx= trx_of(thd);
  /* This takes LOCK_thd_data: from here on nobody can kill what is freed. */
  thd_set_ha_data(thd, mysup_hton, nullptr);
  if (trx)
    mysup_trx_free(trx);
  return 0;
}

/* -- tables by name -------------------------------------------------------- */

/* A transaction that is prepared for a client holds no metadata lock once its
   session is gone. So whoever would change or drop a table waits here for those
   that have changed it, as for a row. */
int wait_for_prepared(THD *thd, const char *name)
{
  switch (mysup_table_wait(store, name, strlen(name), thd,
                           thd ? patience(thd) : 0)) {
  case MYSUP_TIMEOUT:
    return HA_ERR_LOCK_WAIT_TIMEOUT;
  case MYSUP_KILLED:
    return HA_ERR_ABORTED_BY_USER;
  case MYSUP_ERR:
    return core_failed("waiting for prepared transactions");
  default:
    return 0;
  }
}

int drop_by_name(handlerton *, const char *name)
{
  if (int error= wait_for_prepared(current_thd, name))
    return error;
  switch (mysup_table_drop(store, name, strlen(name))) {
  case MYSUP_OK:
    return 0;
  case MYSUP_ABSENT:
    return ENOENT;
  default:
    return core_failed("dropping a table");
  }
}

/* What is left under a database's name that is about to go. The server has
   dropped the tables it knew of. */
void drop_database(handlerton *, char *path)
{
  if (mysup_tables_drop(store, path, strlen(path)) != MYSUP_OK)
  {
    char reason[512];
    mysup_last_error(reason, sizeof reason);
    sql_print_error("MySup: dropping what is left under %s: %s", path, reason);
  }
}

/* -- the server, as the core asks for it ----------------------------------- */

extern "C" void wait_begins(void *session, int what)
{
  thd_wait_begin(static_cast<THD *>(session),
                 what == MYSUP_WAIT_ROW ? THD_WAIT_ROW_LOCK
                                        : THD_WAIT_GROUP_COMMIT);
}

extern "C" void wait_ends(void *session, int)
{
  thd_wait_end(static_cast<THD *>(session));
}

extern "C" int is_killed(void *session)
{
  return thd_kill_level(static_cast<THD *>(session)) != THD_IS_NOT_KILLED;
}

extern "C" int wants_to_know(void *session)
{
  return thd_need_wait_reports(static_cast<THD *>(session));
}

/* On a replica one transaction can wait for another that is to be committed
   after it. The server then stops the other. */
extern "C" void waits_for(void *session, void *other)
{
  thd_rpl_deadlock_check(static_cast<THD *>(session),
                         static_cast<THD *>(other));
}

extern "C" void log_message(int level, const char *message, size_t length)
{
  const int n= (int) length;
  if (level == MYSUP_LOG_ERROR)
    sql_print_error("MySup: %.*s", n, message);
  else if (level == MYSUP_LOG_WARNING)
    sql_print_warning("MySup: %.*s", n, message);
  else
    sql_print_information("MySup: %.*s", n, message);
}

/* The server cannot go on. It ends here and not by an orderly shutdown, which
   would throw away the log its DDL is repaired from at the next start. */
extern "C" void die(const char *message, size_t length)
{
  sql_print_error("MySup: %.*s. The server stops here: a restart brings back "
                  "every transaction that was answered", (int) length, message);
  abort();
}

/* Whether an ALTER that a crash has cut short was done: 0 where it was. */
int check_version(handlerton *, const char *path, const LEX_CUSTRING *,
                  ulonglong version)
{
  return mysup_table_is(store, path, strlen(path), version) != MYSUP_FOUND;
}

const mysup_host host= {wait_begins, wait_ends,   is_killed, wants_to_know,
                        waits_for,   log_message, die,
                        binlog::log_grew};

/* -- altering a table without a copy ------------------------------------------ */

/* An ALTER TABLE, from what is to be done to its end. */
struct Altering final : public inplace_alter_handler_ctx
{
  /* A row of the altered table that has nothing from before, and what one from
     before brings along. Of no meaning where rows stay what they are. */
  bool recasts= false;
  std::vector<uchar> row;
  std::vector<mysup_move> moves, signs;
  std::vector<mysup_bit> bits;
  /* The new indexes, and all by the core's numbers. */
  std::vector<mysup_part> parts;
  std::vector<uint32_t> indexes;
  mysup_alter *alter= nullptr;

  ~Altering() override { mysup_alter_free(alter); }
};

/* What an ALTER may consist of. For the rest the server copies the table. */
const alter_table_operations ALTERS_IN_PLACE=
    ALTER_COLUMN_DEFAULT | ALTER_COLUMN_NAME | ALTER_RENAME_COLUMN |
    ALTER_COLUMN_ORDER | ALTER_STORED_COLUMN_ORDER | ALTER_COLUMN_NULLABLE |
    ALTER_COLUMN_TYPE_CHANGE_BY_ENGINE | ALTER_ADD_STORED_BASE_COLUMN |
    ALTER_DROP_STORED_COLUMN | ALTER_ADD_CHECK_CONSTRAINT |
    ALTER_DROP_CHECK_CONSTRAINT | ALTER_ADD_NON_UNIQUE_NON_PRIM_INDEX |
    ALTER_DROP_NON_UNIQUE_NON_PRIM_INDEX | ALTER_RENAME_INDEX |
    ALTER_CHANGE_INDEX_COMMENT | ALTER_INDEX_ORDER | ALTER_INDEX_IGNORABILITY |
    ALTER_RENAME | ALTER_OPTIONS | ALTER_CONVERT_TO;

/* The table keeps each form its rows once had. After so many it is time for a
   copy, which has one. */
const size_t FORMS_MOST= 64;

const char ROWS_ANEW[]= "MySup has to write every row anew";
const char ROWS_LOOKED_AT[]= "MySup has to look at every row";
const char KEYS_ANEW[]= "MySup makes no such index beside a table's use";

uint null_byte(const Field *field, const TABLE *of)
{
  return (uint) (field->null_ptr - of->record[0]);
}

bool is_integer(enum_field_types type)
{
  switch (type) {
  case MYSQL_TYPE_TINY:
  case MYSQL_TYPE_SHORT:
  case MYSQL_TYPE_INT24:
  case MYSQL_TYPE_LONG:
  case MYSQL_TYPE_LONGLONG:
    return true;
  default:
    return false;
  }
}

/* What becomes of a column's bytes, which are at `from` in a row and are to be at
   `at`. The server and ha_mysup::can_convert_nocopy have seen to it that both hold
   the same, or that the new one is wider and holds it as well. */
void bring_along(const Field *old, const Field *field, uint from, uint at,
                 Altering *to)
{
  const uint had= old->pack_length(), has= field->pack_length();
  if (old->real_type() == MYSQL_TYPE_VARCHAR)
  {
    /* How long the value is, in one byte or in two, and the value. */
    const uint was= static_cast<const Field_varstring *>(old)->length_bytes;
    const uint is= static_cast<const Field_varstring *>(field)->length_bytes;
    to->moves.push_back({from, at, was});
    to->moves.push_back({from + was, at + is, had - was});
    return;
  }
  to->moves.push_back({from, at, had});
  if (had < has && is_integer(old->real_type()) &&
      !(old->flags & UNSIGNED_FLAG))
    to->signs.push_back({from + had - 1, at + had, has - had});
}

/* Whether a column added has the same value in every row, and which: it is in the
   altered table's record[0]. The rule is the server's own, for a default that is an
   expression: the time is the statement's, and so are the session's functions. */
bool one_default(Field *field)
{
  if (field->default_value &&
      (field->default_value->flags & ~(VCOL_SESSION_FUNC | VCOL_TIME_FUNC)))
    return false;
  const int r= field->set_default();
  /* 3: a time of day was given as a date or the like. */
  return r == 0 || r == 3;
}

/* Whether rows would have to be looked at for a CHECK that is new. */
bool checks_more(THD *thd, const TABLE *table, const TABLE *altered,
                 bool renamed)
{
  if (!altered->check_constraints || !*altered->check_constraints ||
      (thd->variables.option_bits & OPTION_NO_CHECK_CONSTRAINT_CHECKS))
    return false;
  /* The same words can be about another column. */
  if (renamed)
    return true;
  for (Virtual_column_info **now= altered->check_constraints; *now; now++)
  {
    StringBuffer<256> wanted, had;
    (*now)->print(&wanted);
    bool found= false;
    for (Virtual_column_info **old= table->check_constraints;
         old && *old && !found; old++)
    {
      had.length(0);
      (*old)->print(&had);
      found= !stringcmp(&wanted, &had);
    }
    if (!found)
      return true;
  }
  return false;
}

/* What is to be done to make `altered` of a table whose rows and indexes stay
   where they are. Answers why it cannot be, or null. */
const char *plan(THD *thd, const TABLE *table, TABLE *altered,
                 const Alter_inplace_info *info, uint forms, Altering *to)
{
  if (info->handler_flags & ~ALTERS_IN_PLACE)
    return ROWS_ANEW;
  if (table->s->table_type == TABLE_TYPE_SEQUENCE || table->versioned() ||
      altered->versioned())
    return ROWS_ANEW;

  /* The columns, and which of the old ones each of them is. */
  std::vector<const Field *> was;
  bool renamed= false, same= table->s->reclength == altered->s->reclength &&
                             table->s->null_bytes == altered->s->null_bytes;
  uint kept= 0;
  List_iterator_fast<Create_field> all(info->alter_info->create_list);
  for (Field **f= altered->field; *f; f++)
  {
    Field *field= *f;
    const Create_field *given= all++;
    if (!given || field->vcol_info)
      return ROWS_ANEW;
    const Field *old= given->field;
    was.push_back(old);
    /* A column that begins to number the rows has to be looked at. */
    if (field == altered->found_next_number_field &&
        (!old || old != table->found_next_number_field))
      return ROWS_LOOKED_AT;
    if (!old)
    {
      if (info->error_if_not_empty)
        return ROWS_LOOKED_AT;
      if (!one_default(field))
        return ROWS_ANEW;
      same= false;
      continue;
    }
    kept++;
    renamed|= cmp(&old->field_name, &field->field_name) != 0;
    const uint from= old->offset(table->record[0]);
    const uint at= field->offset(altered->record[0]);
    bring_along(old, field, from, at, to);
    same&= from == at && old->pack_length() == field->pack_length() &&
           old->maybe_null() == field->maybe_null();
    if (!old->maybe_null())
      continue;
    if (!field->maybe_null())
      return ROWS_LOOKED_AT;
    const mysup_bit bit= {(uint16_t) null_byte(old, table),
                          (uint16_t) null_byte(field, altered), old->null_bit,
                          field->null_bit};
    to->bits.push_back(bit);
    same&= bit.from == bit.to && bit.from_mask == bit.to_mask;
  }
  if (checks_more(thd, table, altered, renamed))
    return ROWS_LOOKED_AT;
  to->recasts= !same || kept != table->s->fields;
  if (to->recasts)
  {
    if (forms >= FORMS_MOST)
      return ROWS_ANEW;
    to->row.assign(altered->record[0],
                   altered->record[0] + altered->s->reclength);
    for (Field **f= altered->field; *f; f++)
    {
      const Field *field= *f;
      if (!was[field->field_index])
        continue;
      /* A longer CHAR has more of what fills it up. */
      char *slot= (char *) to->row.data() + field->offset(altered->record[0]);
      if (field->real_type() == MYSQL_TYPE_STRING)
        field->charset()->fill(slot, field->pack_length(),
                               field->charset()->pad_char);
      else
        memset(slot, 0, field->pack_length());
      if (field->maybe_null())
        to->row[null_byte(field, altered)]&= (uchar) ~field->null_bit;
    }
  }

  /* An index is its columns, whatever it is called, as wide as they were. */
  const auto is= [&](const KEY &key, const KEY &old) {
    if (key.user_defined_key_parts != old.user_defined_key_parts)
      return false;
    for (uint i= 0; i < key.user_defined_key_parts; i++)
    {
      const Field *from= was[key.key_part[i].field->field_index];
      const Field *now= altered->field[key.key_part[i].field->field_index];
      if (!from || from->field_index != old.key_part[i].field->field_index ||
          from->pack_length() != now->pack_length() ||
          ((from->flags ^ now->flags) & UNSIGNED_FLAG))
        return false;
    }
    return true;
  };
  const uint pk= table->s->primary_key, n= table->s->keys;
  const uint altered_pk= altered->s->primary_key;
  if (altered_pk == MAX_KEY ||
      !is(altered->key_info[altered_pk], table->key_info[pk]))
    return ROWS_ANEW;
  to->indexes.push_back(0);
  std::vector<bool> taken(n);
  uint fresh= 0;
  for (uint i= 0; i < altered->s->keys; i++)
  {
    const KEY &key= altered->key_info[i];
    if (i == altered_pk)
      continue;
    if (key.flags & HA_NOSAME)
      return KEYS_ANEW;
    uint old= 0;
    while (old < n && (old == pk || taken[old] || !is(key, table->key_info[old])))
      old++;
    if (old < n)
    {
      taken[old]= true;
      to->indexes.push_back(old < pk ? old + 1 : old);
      continue;
    }
    to->indexes.push_back(n + fresh++);
    for (uint j= 0; j < key.user_defined_key_parts; j++)
    {
      const KEY_PART_INFO &part= key.key_part[j];
      if (!orderable(part) || (part.key_part_flag & HA_REVERSE_SORT))
        return KEYS_ANEW;
      to->parts.push_back({part.offset, (uint8_t) part.length, is_signed(part),
                           j + 1 == key.user_defined_key_parts});
    }
  }
  return nullptr;
}

/* -- the handler ------------------------------------------------------------ */

class ha_mysup final : public handler
{
  const mysup_table *m_table= nullptr;
  mysup_cursor *m_cursor= nullptr;
  /* The session's, from external_lock or start_stmt to the unlock. */
  mysup_trx *m_trx= nullptr;
  mysup_want m_want= {MYSUP_PLAIN, 0, 0};
  uint m_pk= MAX_KEY;
  uint m_dup_key= MAX_KEY;
  /* Of what `fill_rows_per_key` has told. */
  uint64_t m_stats_version= 0;
  struct
  {
    uchar bytes[PREFIX_ROOM];
    uint8 length;
  } m_prefix[KEYS_TAKEN];

  /* Where the cursor is, for what a next means. */
  enum
  {
    NOWHERE,
    ON_ROW,   /* a row got by its whole primary key, m_at: nothing is open */
    IN_RUN,   /* the entries that begin with one key, up to m_at */
    IN_SCAN   /* a scan onward through the index */
  } m_place= NOWHERE;
  uint m_index= MAX_KEY;
  Place m_at;
  /* An ALTER of the table is under way that copies nothing. */
  bool m_altering= false;
  /* AUTO_INCREMENT values this statement was promised and has not used. */
  ulonglong m_promised_ids= 0;
  /* The statement replaces a row that it finds under a new row's key, or
     changes it. */
  bool m_replaces= false;

  const KEY &key(uint index) const { return table->key_info[index]; }

  /* The core counts the primary key first. */
  uint core_index(uint index) const
  {
    return index == m_pk ? 0 : index < m_pk ? index + 1 : index;
  }

  uchar *put_prefix(uint index, uchar *to) const
  {
    memcpy(to, m_prefix[index].bytes, m_prefix[index].length);
    return to + m_prefix[index].length;
  }

  uchar *key_of_row(uint index, const uchar *row, uchar *to) const
  {
    return order_row(key(index), row, put_prefix(index, to));
  }

  size_t core_key_length(uint index) const
  {
    return m_prefix[index].length + key(index).key_length;
  }

  /* The keys of a row in every secondary index, as mysup_insert takes them. */
  size_t runs_of_row(const uchar *row, uchar *to) const
  {
    uchar *at= to;
    for (uint i= 0; i < table->s->keys; i++)
      if (i != m_pk)
        at= key_of_row(i, row, at);
    return at - to;
  }

  /* How many columns of an index the server hands over: HA_WHOLE_KEY has more
     bits than any key has. */
  uint columns(uint index, key_part_map map) const
  {
    return std::min<uint>(my_count_bits(map),
                          key(index).user_defined_key_parts);
  }

  /* The same of a range's end: zero where that is no bound. For a scan in
     groups the server makes ranges of an index whose first column has none.
     That column is in the map, and its value is not in the key: which is
     shorter then than the map says, and what it has is of other columns. */
  uint columns(uint index, const key_range *end) const
  {
    const uint parts= end ? columns(index, end->keypart_map) : 0;
    uint length= 0;
    for (uint i= 0; i < parts; i++)
      length+= key(index).key_part[i].store_length;
    return parts && end->length == length ? parts : 0;
  }

  /* The place before the first columns of a key. */
  void place_of(uint index, const uchar *tuple, uint parts, Place *to) const
  {
    to->length= order_tuple(key(index), tuple, parts,
                            put_prefix(index, to->bytes)) - to->bytes;
  }

  void first_place(uint index, Place *to) const
  {
    to->length= put_prefix(index, to->bytes) - to->bytes;
  }

  /* The places where a range begins and before which it ends: that only if it
     is `bounded`, and else it goes to the end of the index. False where
     nothing can be in it. */
  bool range_of(uint index, const key_range *start, const key_range *end,
                Place *from, Place *to, bool *bounded) const
  {
    const uint prefix= m_prefix[index].length;
    *bounded= false;
    if (uint parts= columns(index, start))
    {
      place_of(index, start->key, parts, from);
      if (start->flag == HA_READ_AFTER_KEY && !from->step_past(prefix))
        return false;
    }
    else
      first_place(index, from);
    if (uint parts= columns(index, end))
    {
      place_of(index, end->key, parts, to);
      *bounded= end->flag != HA_READ_AFTER_KEY || to->step_past(prefix);
    }
    return true;
  }

  /* What the core said, as an error of the server's. */
  int answer(int r)
  {
    switch (r) {
    case MYSUP_OK:
    case MYSUP_FOUND:
      return 0;
    case MYSUP_DUPLICATE:
      errkey= m_dup_key= m_pk;
      return HA_ERR_FOUND_DUPP_KEY;
    case MYSUP_TIMEOUT:
    {
      /* The transaction stays. In a function or a trigger the whole statement
         fails all the same, whatever handler there is for the error: what
         this call says beside its argument. */
      THD *thd= ha_thd();
      thd->mark_transaction_to_rollback(thd->transaction_rollback_request);
      return HA_ERR_LOCK_WAIT_TIMEOUT;
    }
    case MYSUP_DEADLOCK:
      ha_thd()->mark_transaction_to_rollback(true);
      return HA_ERR_LOCK_DEADLOCK;
    case MYSUP_CHANGED:
      ha_thd()->mark_transaction_to_rollback(true);
      return HA_ERR_RECORD_CHANGED;
    case MYSUP_UNDONE:
      ha_thd()->mark_transaction_to_rollback(true);
      return HA_ERR_ROLLBACK;
    case MYSUP_KILLED:
      return HA_ERR_ABORTED_BY_USER;
    case MYSUP_NEW_TABLE:
      return HA_ERR_TABLE_DEF_CHANGED;
    case MYSUP_FULL:
      return MYSUP_HA_ERR_FULL;
    case MYSUP_DAMAGED:
    {
      char what[512];
      mysup_last_error(what, sizeof what);
      sql_print_error("MySup: table %s.%s: %s", table->s->db.str,
                      table->s->table_name.str, what);
      return HA_ERR_CRASHED;
    }
    default:
      return MYSUP_HA_ERR_CORE;
    }
  }

  void set_lock(enum thr_lock_type type)
  {
    if (type == TL_IGNORE || type == TL_UNLOCK)
      return;
    m_want.lock= type >= TL_FIRST_WRITE ? MYSUP_EXCLUSIVE
                 : type == TL_READ_WITH_SHARED_LOCKS ||
                         type == TL_READ_SKIP_LOCKED
                     ? MYSUP_SHARED : MYSUP_PLAIN;
    m_want.skip= type == TL_READ_SKIP_LOCKED || type == TL_WRITE_SKIP_LOCKED;
  }

  int begin_statement(THD *thd)
  {
    m_trx= begin(thd);
    if (!m_trx)
      return HA_ERR_UNSUPPORTED;
    m_want.wait_ms= patience(thd);
    return 0;
  }

  /* Stand before `from`, and go no further than `to`, or than the index where
     there is none. `most`: see mysup_seek. */
  void seek(const Place &from, const Place *to, ulonglong most)
  {
    mysup_seek(m_cursor, core_index(m_index), &m_want, from.bytes, from.length,
               to ? to->bytes : nullptr, to ? to->length : 0, most);
  }

  /* An entry's columns, where the index has all that is asked for. */
  int row_of_entry(uchar *buf, const mysup_entry &entry) const
  {
    row_of_key(key(m_index), entry.key + m_prefix[m_index].length, buf);
    row_of_key(key(m_pk), entry.name, buf);
    return 0;
  }

  bool entries_do() { return m_index != m_pk && keyread_enabled(); }

  int next_entry(uchar *buf)
  {
    const bool entry_does= entries_do();
    mysup_entry entry;
    int r= mysup_next(m_cursor, m_trx, entry_does ? nullptr : buf,
                      table->s->reclength, &entry);
    if (r == MYSUP_FOUND)
      return entry_does ? row_of_entry(buf, entry) : 0;
    return r == MYSUP_OK ? HA_ERR_END_OF_FILE : answer(r);
  }

  int last_entry(uchar *buf, const Place &from, const Place *to)
  {
    const bool entry_does= entries_do();
    mysup_entry entry;
    m_place= NOWHERE;
    int r= mysup_last(m_cursor, m_trx, core_index(m_index), &m_want,
                      from.bytes, from.length, to ? to->bytes : nullptr,
                      to ? to->length : 0, entry_does ? nullptr : buf,
                      table->s->reclength, &entry);
    if (r == MYSUP_FOUND)
      return entry_does ? row_of_entry(buf, entry) : 0;
    return r == MYSUP_OK ? HA_ERR_KEY_NOT_FOUND : answer(r);
  }

  int get_row(uchar *buf, const uchar *row_key, size_t length)
  {
    int r= mysup_get(m_cursor, m_trx, &m_want, row_key, length, buf,
                     table->s->reclength);
    return r == MYSUP_OK ? HA_ERR_KEY_NOT_FOUND : answer(r);
  }

  /* A row's AUTO_INCREMENT value was given and not taken from the counter: the
     counter goes on behind it. */
  void raise_auto_increment(const uchar *row)
  {
    const Field *field= table->found_next_number_field;
    const system_variables &v= ha_thd()->variables;
    mysup_auto_raise(m_table,
                     integer_at(row + field->offset(table->record[0]),
                                field->pack_length(),
                                !(field->flags & UNSIGNED_FLAG)),
                     v.auto_increment_offset, v.auto_increment_increment,
                     field->get_max_int_value());
  }

  static void keys_of(void *self, const uint8_t *row, uint8_t *row_key,
                      uint8_t *runs)
  {
    const ha_mysup *h= static_cast<const ha_mysup *>(self);
    h->key_of_row(h->m_pk, row, row_key);
    h->runs_of_row(row, runs);
  }

public:
  ha_mysup(handlerton *hton, TABLE_SHARE *share) : handler(hton, share) {}

  /* No statement-based logging: without gap locks a statement run again on a
     replica could meet other rows. HA_NO_ONLINE_ALTER: a copy into MySup is
     made while nobody writes to its source. */
  Table_flags table_flags() const override
  {
    return HA_REQUIRE_PRIMARY_KEY | HA_PRIMARY_KEY_IN_READ_INDEX |
           HA_PRIMARY_KEY_REQUIRED_FOR_POSITION | HA_TABLE_SCAN_ON_INDEX |
           HA_REC_NOT_IN_SEQ | HA_NO_BLOBS | HA_BINLOG_ROW_CAPABLE |
           HA_CAN_SKIP_LOCKED | HA_NO_ONLINE_ALTER;
  }

  ulong index_flags(uint index, uint, bool) const override
  {
    ulong flags= HA_READ_NEXT | HA_READ_ORDER | HA_READ_RANGE;
    return flags | (index == table_share->primary_key ? HA_CLUSTERED_INDEX
                                                      : HA_KEYREAD_ONLY);
  }

  uint max_supported_keys() const override { return KEYS_TAKEN; }
  uint max_supported_key_parts() const override { return KEY_PARTS_TAKEN; }
  uint max_supported_key_length() const override { return KEY_LENGTH_TAKEN; }
  uint max_supported_key_part_length() const override { return 8; }

  bool get_error_message(int error, String *buf) override
  {
    if (error == MYSUP_HA_ERR_FULL)
      buf->append(STRING_WITH_LEN("the transaction needs more memory than "
                                  "mysup_max_transaction_bytes allows"));
    else if (error == MYSUP_HA_ERR_CORE)
    {
      char what[512];
      mysup_last_error(what, sizeof what);
      buf->append(what, strlen(what));
    }
    return false;
  }

  /* -- the table ------------------------------------------------------ */

  int create(const char *name, TABLE *form, HA_CREATE_INFO *info) override
  {
    if (info->alter_info)
    {
      List_iterator_fast<Key> keys(info->alter_info->key_list);
      while (const Key *k= keys++)
        if (k->type == Key::FOREIGN_KEY)
          return unsupported("no foreign keys");
    }
    uint8 columns[KEYS_TAKEN];
    uint16 ends[KEYS_TAKEN][KEY_PARTS_TAKEN], all[KEYS_TAKEN * KEY_PARTS_TAKEN];
    uint n= 1;
    for (uint i= 0; i < form->s->keys; i++)
    {
      const KEY &k= form->key_info[i];
      if (i != form->s->primary_key && (k.flags & HA_NOSAME))
        return unsupported("a unique key that is not the primary key");
      const uint to= i == form->s->primary_key ? 0 : n++;
      uint end= 0;
      for (uint j= 0; j < k.user_defined_key_parts; j++)
      {
        if (!orderable(k.key_part[j]))
          return unsupported("a key on a column that is not an integer "
                             "declared NOT NULL");
        if (k.key_part[j].key_part_flag & HA_REVERSE_SORT)
          return unsupported("a key in descending order");
        ends[to][j]= (uint16) (end+= k.key_part[j].length);
      }
      columns[to]= (uint8) k.user_defined_key_parts;
    }
    uint16 *next= all;
    for (uint i= 0; i < n; i++)
      next= std::copy_n(ends[i], columns[i], next);
    /* TRUNCATE makes the table again over the one that is there. */
    const bool again= thd_sql_command(ha_thd()) == SQLCOM_TRUNCATE;
    if (again)
      if (int error= wait_for_prepared(ha_thd(), name))
        return error;
    switch (mysup_table_create(store, name, strlen(name), columns, all, n,
                               info->auto_increment_value, again)) {
    case MYSUP_OK:
      return 0;
    case MYSUP_EXISTS:
      my_printf_error(ER_TABLE_EXISTS_ERROR,
                      "MySup already has a table %s: if the server does not "
                      "know it, DROP TABLE removes it", MYF(0), name);
      return HA_ERR_TABLE_EXIST;
    default:
      return core_failed("creating a table");
    }
  }

  int open(const char *name, int, uint) override
  {
    int r= mysup_table_open(store, name, strlen(name), &m_table);
    if (r == MYSUP_ABSENT)
      return HA_ERR_NO_SUCH_TABLE;
    if (r != MYSUP_OK)
      return core_failed("opening a table");
    m_cursor= mysup_cursor_open(m_table);
    m_pk= table->s->primary_key;
    for (uint i= 0; i < table->s->keys; i++)
      m_prefix[i].length=
          (uint8) mysup_index_prefix(m_table, core_index(i), m_prefix[i].bytes);
    ref_length= (uint) core_key_length(m_pk);
    /* An UPDATE that moves rows along this key must not scan along it. */
    key_used_on_scan= m_pk;
    return 0;
  }

  int close() override
  {
    mysup_cursor_close(m_cursor);
    mysup_table_close(m_table);
    m_cursor= nullptr;
    m_table= nullptr;
    return 0;
  }

  /* A second handler on the table within a statement reads as this one. */
  handler *clone(const char *name, MEM_ROOT *root) override
  {
    handler *other= handler::clone(name, root);
    if (other)
      static_cast<ha_mysup *>(other)->m_want= m_want;
    return other;
  }

  int delete_table(const char *name) override
  {
    return drop_by_name(ht, name);
  }

  int rename_table(const char *from, const char *to) override
  {
    switch (mysup_table_rename(store, from, strlen(from), to, strlen(to))) {
    case MYSUP_OK:
      return 0;
    case MYSUP_ABSENT:
      return HA_ERR_NO_SUCH_TABLE;
    case MYSUP_EXISTS:
      return HA_ERR_TABLE_EXIST;
    default:
      return core_failed("renaming a table");
    }
  }

  void update_create_info(HA_CREATE_INFO *info) override
  {
    if (table->found_next_number_field &&
        !(info->used_fields & HA_CREATE_USED_AUTO))
      info->auto_increment_value= mysup_auto_next(m_table);
  }

  /* -- altering it without a copy --------------------------------------- */

  /* The server's log of what it does to tables has the number that the table
     will have, and looks after a crash whether it does. */
  ulonglong table_version() const override
  {
    return mysup_table_version(m_table) + m_altering;
  }

  /* What a row can bring along into a column of another type, with nothing lost
     and nothing to look at: an integer into a wider one, a string into a longer
     one. But the primary key is where a row is. */
  bool can_convert_nocopy(const Field &old,
                          const Column_definition &wanted) const override
  {
    if (old.part_of_key.is_set(table->s->primary_key))
      return false;
    const enum_field_types type= old.real_type();
    const Type_handler *handler= wanted.type_handler();
    if (is_integer(type))
    {
      const bool was= old.flags & UNSIGNED_FLAG;
      return is_integer(handler->real_field_type()) &&
             wanted.pack_length > old.pack_length() &&
             (was || !(wanted.flags & UNSIGNED_FLAG));
    }
    return (type == MYSQL_TYPE_VARCHAR || type == MYSQL_TYPE_STRING) &&
           handler == old.type_handler() &&
           wanted.charset->eq_collation(old.charset()) &&
           !wanted.compression_method() && !old.compression_method() &&
           wanted.length >= old.field_length;
  }

  /* Nobody waits for a new index but at the end, when the table changes. Whoever
     asked for an ALTER at once is told that there is more to do. */
  enum_alter_inplace_result
  check_if_supported_inplace_alter(TABLE *altered,
                                   Alter_inplace_info *info) override
  {
    Altering what;
    if (const char *why= plan(ha_thd(), table, altered, info,
                              (uint) mysup_table_forms(m_table), &what))
    {
      info->unsupported_reason= why;
      return HA_ALTER_INPLACE_NOT_SUPPORTED;
    }
    if (what.parts.empty())
      return HA_ALTER_INPLACE_INSTANT;
    return info->alter_info->algorithm(ha_thd()) ==
                   Alter_info::ALTER_TABLE_ALGORITHM_INSTANT
               ? HA_ALTER_INPLACE_NOCOPY_NO_LOCK
               : HA_ALTER_INPLACE_NO_LOCK;
  }

  bool prepare_inplace_alter_table(TABLE *altered,
                                   Alter_inplace_info *info) override
  {
    Altering *to= new (ha_thd()->mem_root) Altering;
    info->handler_ctx= to;
    if (const char *why= plan(ha_thd(), table, altered, info,
                              (uint) mysup_table_forms(m_table), to))
    {
      my_error(ER_ALTER_OPERATION_NOT_SUPPORTED_REASON, MYF(0),
               "ALGORITHM=INPLACE", why, "ALGORITHM=COPY");
      return true;
    }
    const mysup_recast recast= {table->s->reclength, to->row.data(),
                                to->moves.data(),    to->moves.size(),
                                to->signs.data(),    to->signs.size(),
                                to->bits.data(),     to->bits.size()};
    if (mysup_alter_begin(store, m_table, to->recasts ? &recast : nullptr,
                          altered->s->reclength, to->parts.data(),
                          to->parts.size(), &to->alter) != MYSUP_OK)
    {
      core_failed("altering a table");
      return true;
    }
    m_altering= true;
    return false;
  }

  bool inplace_alter_table(TABLE *, Alter_inplace_info *info) override
  {
    const Altering *to= static_cast<Altering *>(info->handler_ctx);
    switch (mysup_alter_fill(store, to->alter, ha_thd(), mysql_tmpdir,
                             strlen(mysql_tmpdir))) {
    case MYSUP_OK:
      return false;
    case MYSUP_KILLED:
      print_error(HA_ERR_ABORTED_BY_USER, MYF(0));
      return true;
    default:
      core_failed("making an index");
      return true;
    }
  }

  /* Everybody else has closed the table, where there is anything to `commit`. */
  bool commit_inplace_alter_table(TABLE *altered, Alter_inplace_info *info,
                                  bool commit) override
  {
    Altering *to= static_cast<Altering *>(info->handler_ctx);
    if (!to || !to->alter)
      return false;
    if (commit)
    {
      const char *name= table->s->normalized_path.str;
      ulonglong next= 0;
      int error= wait_for_prepared(ha_thd(), name);
      if (!error && (info->create_info->used_fields & HA_CREATE_USED_AUTO) &&
          altered->found_next_number_field)
        error= first_free_id(info->create_info->auto_increment_value, &next);
      if (error)
      {
        print_error(error, MYF(0));
        return true;
      }
      if (mysup_alter_enter(store, to->alter, name, strlen(name),
                            to->indexes.data(), to->indexes.size(),
                            next) != MYSUP_OK)
      {
        core_failed("altering a table");
        return true;
      }
    }
    mysup_alter_free(to->alter);
    to->alter= nullptr;
    m_altering= false;
    return false;
  }

  /* `wish`, or what comes after the greatest value there is. 0: as it is. */
  int first_free_id(ulonglong wish, ulonglong *next)
  {
    const Field *field= table->found_next_number_field;
    uchar *row= table->record[0];
    Place first;
    m_index= table->s->next_number_index;
    first_place(m_index, &first);
    const int error= last_entry(row, first, nullptr);
    mysup_cursor_stop(m_cursor);
    m_place= NOWHERE;
    if (error && error != HA_ERR_END_OF_FILE && error != HA_ERR_KEY_NOT_FOUND)
      return error;
    ulonglong greatest= 0;
    if (!error)
    {
      const bool with_sign= !(field->flags & UNSIGNED_FLAG);
      const longlong value= integer_at(row + field->offset(row),
                                       field->pack_length(), with_sign);
      greatest= with_sign && value < 0 ? 0 : (ulonglong) value;
    }
    *next= greatest < field->get_max_int_value()
               ? std::max<ulonglong>(std::max(wish, greatest + 1), 1) : 0;
    return 0;
  }

  /* -- a statement's beginning and end ---------------------------------- */

  int external_lock(THD *thd, int type) override
  {
    if (type != F_UNLCK)
    {
      switch (thd_sql_command(thd)) {
      case SQLCOM_ALTER_TABLE:
      case SQLCOM_CREATE_INDEX:
      case SQLCOM_DROP_INDEX:
      case SQLCOM_OPTIMIZE:
        /* What they copy is to have everything that will be committed. */
        if (int error= wait_for_prepared(thd, table->s->normalized_path.str))
          return error;
        break;
      default:
        break;
      }
      /* The copy behind ALTER TABLE locks the new table without a word to
         store_lock. */
      if (type == F_WRLCK)
        m_want.lock= MYSUP_EXCLUSIVE;
      return begin_statement(thd);
    }
    mysup_cursor_stop(m_cursor);
    m_place= NOWHERE;
    m_trx= nullptr;
    m_want= {MYSUP_PLAIN, 0, 0};
    return 0;
  }

  /* Under LOCK TABLES, and in a stored function or a trigger, there is one
     external_lock for many statements. */
  int start_stmt(THD *thd, thr_lock_type type) override
  {
    set_lock(type);
    return begin_statement(thd);
  }

  /* No table locks of the server's: rows are locked, and metadata locks keep
     DDL away. */
  uint lock_count() const override { return 0; }

  THR_LOCK_DATA **store_lock(THD *, THR_LOCK_DATA **to,
                             enum thr_lock_type type) override
  {
    set_lock(type);
    return to;
  }

  int reset() override
  {
    mysup_cursor_stop(m_cursor);
    m_place= NOWHERE;
    m_promised_ids= 0;
    m_replaces= false;
    return 0;
  }

  int extra(enum ha_extra_function what) override
  {
    THD *thd= ha_thd();
    switch (what) {
    case HA_EXTRA_BEGIN_COPY:
    case HA_EXTRA_BEGIN_ALTER_IGNORE_COPY:
      if (!m_trx)
        if (int error= begin_statement(thd))
          return error;
      /* CREATE TABLE ... SELECT reads tables that others may write to. */
      mysup_copy_begin(m_table, m_trx,
                       thd_sql_command(thd) != SQLCOM_CREATE_TABLE);
      return 0;
    case HA_EXTRA_END_COPY:
      if (mysup_trx *trx= trx_of(thd))
        return answer(mysup_copy_end(m_table, trx));
      return 0;
    case HA_EXTRA_ABORT_COPY:
      if (mysup_trx *trx= trx_of(thd))
        if (mysup_copy_abort(m_table, trx) == MYSUP_FOUND)
          return HA_ERR_ROLLBACK;
      return 0;
    case HA_EXTRA_WRITE_CAN_REPLACE:
    case HA_EXTRA_INSERT_WITH_UPDATE:
      m_replaces= true;
      return 0;
    case HA_EXTRA_WRITE_CANNOT_REPLACE:
      m_replaces= false;
      return 0;
    default:
      return 0;
    }
  }

  /* The query cache does not know of views. */
  my_bool register_query_cache_table(THD *, const char *, uint,
                                     qc_engine_callback *call,
                                     ulonglong *) override
  {
    *call= nullptr;
    return FALSE;
  }

  /* -- what the optimizer asks ---------------------------------------- */

  /* Tell the optimizer how many rows have the same values in the first
     columns of each index. The primary key's columns come behind those of any
     other index, and with all of them it is one row. The numbers are the
     server's for all who have the table open, as InnoDB's are. */
  void fill_rows_per_key()
  {
    const uint64_t now= mysup_stats_version(m_table);
    if (now == m_stats_version)
      return;
    m_stats_version= now;
    for (uint i= 0; i < table->s->keys; i++)
    {
      KEY &k= table->key_info[i];
      const uint parts= k.user_defined_key_parts;
      double runs[KEY_PARTS_TAKEN];
      const size_t known= mysup_runs(m_table, core_index(i), runs, parts);
      for (uint j= 0; j < k.ext_key_parts; j++)
      {
        double rows= 1;
        if (j < parts && known == parts)
          rows= runs[j];
        else if (j < parts - 1)
          rows= 0;              /* not known */
        else if (j + 1 < k.ext_key_parts || j < parts)
          rows= known ? runs[known - 1] : 1;
        k.rec_per_key[j]= (ulong) (rows + 0.5);
      }
    }
  }

  int info(uint flag) override
  {
    if (flag & HA_STATUS_VARIABLE)
    {
      const ha_rows rows= mysup_rows(m_table, m_trx);
      stats.records= rows;
      stats.deleted= 0;
      stats.block_size= BLOCK;
      const double bytes= mysup_row_bytes(m_table);
      stats.mean_rec_length=
          bytes > 0 ? (ulong) (bytes + 0.5) : table->s->reclength + ref_length;
      stats.data_file_length= rows * stats.mean_rec_length;
      ulonglong entry= 0;
      for (uint i= 0; i < table->s->keys; i++)
        if (i != m_pk)
          entry+= key(i).key_length + key(m_pk).key_length;
      stats.index_file_length= rows * entry;
      /* To the server no rows means no rows: an UPDATE or a DELETE would not
         even look. Another transaction may have put some since. */
      if (!rows && !(flag & (HA_STATUS_TIME | HA_STATUS_OPEN)))
        stats.records= 1;
    }
    if (flag & (HA_STATUS_VARIABLE | HA_STATUS_CONST))
      fill_rows_per_key();
    if ((flag & HA_STATUS_AUTO) && table->found_next_number_field)
      stats.auto_increment_value= mysup_auto_next(m_table);
    if (flag & HA_STATUS_ERRKEY)
      errkey= m_dup_key;
    return 0;
  }

  /* About how many rows lie between two keys. */
  ha_rows records_in_range(uint index, const key_range *low,
                           const key_range *high, page_range *) override
  {
    Place from, to;
    bool bounded;
    if (!range_of(index, low, high, &from, &to, &bounded))
      return 1;
    uint64_t rows= 0;
    if (mysup_estimate(m_table, m_trx, core_index(index), from.bytes,
                       from.length, bounded ? to.bytes : nullptr, to.length,
                       &rows) != MYSUP_OK)
      return HA_POS_ERROR;
    return std::min<ha_rows>(rows, std::max<ha_rows>(stats.records, 1));
  }

  /* -- reading by an index -------------------------------------------- */

  int index_read_map(uchar *buf, const uchar *tuple, key_part_map parts_map,
                     enum ha_rkey_function find) override
  {
    if (!tuple)
      return index_first(buf);
    m_index= active_index;
    const KEY &k= key(m_index);
    const uint prefix= m_prefix[m_index].length;
    const uint parts= columns(m_index, parts_map);
    const bool whole= parts == k.user_defined_key_parts;
    Place from, first;
    place_of(m_index, tuple, parts, &from);

    int r;
    switch (find) {
    case HA_READ_KEY_EXACT:
      if (whole && m_index == m_pk)
      {
        m_place= ON_ROW;
        m_at= from;
        return get_row(buf, m_at.bytes, m_at.length);
      }
      /* The entries that begin so. Behind the index's last key there is
         nothing to go on to. */
      m_at= from;
      m_place= m_at.step_past(prefix) ? IN_RUN : IN_SCAN;
      seek(from, m_place == IN_RUN ? &m_at : nullptr, whole ? 1 : 0);
      r= next_entry(buf);
      break;
    case HA_READ_AFTER_KEY:
      if (!from.step_past(prefix))
        return HA_ERR_KEY_NOT_FOUND;
      /* fall through */
    case HA_READ_KEY_OR_NEXT:
      m_place= IN_SCAN;
      seek(from, nullptr, 0);
      r= next_entry(buf);
      break;
    case HA_READ_BEFORE_KEY:
      first_place(m_index, &first);
      return last_entry(buf, first, &from);
    case HA_READ_KEY_OR_PREV:
    case HA_READ_PREFIX_LAST_OR_PREV:
      first_place(m_index, &first);
      return last_entry(buf, first, from.step_past(prefix) ? &from : nullptr);
    case HA_READ_PREFIX_LAST:
      first= from;
      return last_entry(buf, first, from.step_past(prefix) ? &from : nullptr);
    default:
      return HA_ERR_WRONG_COMMAND;
    }
    return r == HA_ERR_END_OF_FILE ? HA_ERR_KEY_NOT_FOUND : r;
  }

  int index_first(uchar *buf) override
  {
    m_index= active_index;
    m_place= IN_SCAN;
    Place from;
    first_place(m_index, &from);
    seek(from, nullptr, 0);
    return next_entry(buf);
  }

  int index_last(uchar *buf) override
  {
    m_index= active_index;
    Place from;
    first_place(m_index, &from);
    int r= last_entry(buf, from, nullptr);
    return r == HA_ERR_KEY_NOT_FOUND ? HA_ERR_END_OF_FILE : r;
  }

  int index_next(uchar *buf) override
  {
    switch (m_place) {
    case NOWHERE:
      return HA_ERR_WRONG_COMMAND;
    case IN_RUN:
      if (int r= next_entry(buf))
      {
        if (r != HA_ERR_END_OF_FILE)
          return r;
        break;
      }
      return 0;
    case ON_ROW:
      if (!m_at.step_past(m_prefix[m_index].length))
        return HA_ERR_END_OF_FILE;
      break;
    case IN_SCAN:
      return next_entry(buf);
    }
    /* On from behind the key. */
    m_place= IN_SCAN;
    seek(m_at, nullptr, 0);
    return next_entry(buf);
  }

  /* More rows of the key last read. The default reads on and compares,
     which for a whole key would read the first entry of the next key to
     learn that this one has ended. */
  int index_next_same(uchar *buf, const uchar *tuple, uint length) override
  {
    if (m_place == ON_ROW)
      return HA_ERR_END_OF_FILE;
    if (m_place == IN_RUN)
      return next_entry(buf);
    return handler::index_next_same(buf, tuple, length);
  }

  /* A range. Both its ends go to the core, so that nothing behind it is read
     or locked. */
  int read_range_first(const key_range *start, const key_range *end,
                       bool eq_range_arg, bool sorted) override
  {
    if (eq_range_arg)
      return handler::read_range_first(start, end, eq_range_arg, sorted);
    eq_range= false;
    set_end_range(end, RANGE_SCAN_ASC);
    m_index= active_index;
    m_place= IN_SCAN;
    const KEY &k= key(m_index);
    Place from, to;
    bool bounded;
    if (!range_of(m_index, start, end, &from, &to, &bounded))
    {
      table->status= STATUS_NOT_FOUND;
      return HA_ERR_END_OF_FILE;
    }
    seek(from, bounded ? &to : nullptr, keys_between(k, start, end));
    return next_in_range(&SSV::ha_read_key_count);
  }

  int read_range_next() override
  {
    return eq_range ? handler::read_range_next()
                    : next_in_range(&SSV::ha_read_next_count);
  }

  /* The server calls the two above by no wrapper, as it does everything
     else that reads a row: so this does what the wrapper would. A statement
     that changes several tables marks the row it has changed in `status`, and
     passes by every later row that is not marked anew. ANALYZE FORMAT=JSON
     has its times from here, and the statistics of tables and indexes theirs.
     What the performance schema wants only the wrapper can tell it. */
  int next_in_range(ulong SSV::*counter)
  {
    if (m_psi)
      return ha_index_next(table->record[0]);
    Exec_time_tracker *const tracker= get_time_tracker();
    if (tracker)
      tracker->start_tracking(table->in_use);
    const int r= next_entry(table->record[0]);
    if (tracker)
      tracker->stop_tracking(table->in_use);
    increment_statistics(counter);
    if (!r)
      update_index_statistics();
    table->status= r ? STATUS_NOT_FOUND : 0;
    return r;
  }

  /* The server's index merges give up without a word where the first row of a
     part cannot be read, and the statement would go on as if there were none:
     whoever reads a range for them is to say what was wrong. */
  int multi_range_read_next(range_id_t *range) override
  {
    const int r= handler::multi_range_read_next(range);
    if (r && r != HA_ERR_END_OF_FILE && r != HA_ERR_KEY_NOT_FOUND)
      print_error(r, MYF(0));
    return r;
  }

  /* The row read last did not match. */
  void unlock_row() override
  {
    if (m_want.lock != MYSUP_PLAIN && m_trx)
      mysup_unlock(m_cursor, m_trx);
  }

  /* -- reading the whole table, and a row by where it was -------------- */

  int rnd_init(bool scan) override
  {
    m_index= m_pk;
    m_place= NOWHERE;
    if (scan)
    {
      Place from;
      first_place(m_pk, &from);
      m_place= IN_SCAN;
      seek(from, nullptr, 0);
    }
    return 0;
  }

  int rnd_next(uchar *buf) override
  {
    return m_place == IN_SCAN ? next_entry(buf) : HA_ERR_END_OF_FILE;
  }

  void position(const uchar *record) override
  {
    key_of_row(m_pk, record, ref);
  }

  int rnd_pos(uchar *buf, uchar *pos) override
  {
    return get_row(buf, pos, ref_length);
  }

  /* -- writing --------------------------------------------------------- */

  int write_row(const uchar *buf) override
  {
    const bool numbered= table->next_number_field && buf == table->record[0];
    /* The id is part of the key: it comes first. */
    if (numbered)
      if (int error= update_auto_increment())
        return error;
    uchar row_key[KEY_ROOM], runs[KEYS_TAKEN * KEY_ROOM];
    const size_t length= key_of_row(m_pk, buf, row_key) - row_key;
    int r= mysup_insert(m_table, m_trx, row_key, length, buf,
                        table->s->reclength, runs, runs_of_row(buf, runs),
                        m_replaces, m_want.wait_ms);
    if (numbered)
    {
      if (r == MYSUP_OK || (r == MYSUP_DUPLICATE && goes_on_after_duplicate()))
        raise_auto_increment(buf);
      if (m_promised_ids)
        m_promised_ids--;
    }
    return answer(r);
  }

  /* Statements that turn a duplicate into another change: the row's id counts
     as used, as it does with InnoDB. */
  bool goes_on_after_duplicate() const
  {
    THD *thd= ha_thd();
    switch (thd_sql_command(thd)) {
    case SQLCOM_REPLACE:
    case SQLCOM_REPLACE_SELECT:
    case SQLCOM_INSERT_SELECT:
      return true;
    case SQLCOM_LOAD:
      return thd->lex->duplicates == DUP_REPLACE;
    default:
      return false;
    }
  }

  int update_row(const uchar *old_row, const uchar *new_row) override
  {
    if (!memcmp(old_row, new_row, table->s->reclength))
      return HA_ERR_RECORD_IS_THE_SAME;
    uchar row_key[KEY_ROOM], new_key[KEY_ROOM];
    const size_t length= key_of_row(m_pk, old_row, row_key) - row_key;
    key_of_row(m_pk, new_row, new_key);
    const bool moves= memcmp(row_key, new_key, length) != 0;
    /* The old and the new key of each index whose key changes. */
    uchar runs[2 * KEYS_TAKEN * KEY_ROOM];
    uchar *at= runs;
    ulonglong changed= 0;
    for (uint i= 0; i < table->s->keys; i++)
    {
      if (i == m_pk)
        continue;
      uchar *next= key_of_row(i, old_row, at);
      uchar *end= key_of_row(i, new_row, next);
      if (moves || memcmp(at, next, next - at))
      {
        changed|= 1ULL << (core_index(i) - 1);
        at= end;
      }
    }
    int r= mysup_update(m_table, m_trx, row_key, length,
                        moves ? new_key : nullptr, new_row,
                        table->s->reclength, changed, runs, at - runs,
                        m_want.wait_ms);
    if (r == MYSUP_OK && table->found_next_number_field &&
        bitmap_is_set(table->write_set,
                      table->found_next_number_field->field_index))
      raise_auto_increment(new_row);
    return answer(r);
  }

  int delete_row(const uchar *buf) override
  {
    uchar row_key[KEY_ROOM], runs[KEYS_TAKEN * KEY_ROOM];
    const size_t length= key_of_row(m_pk, buf, row_key) - row_key;
    return answer(mysup_delete(m_table, m_trx, row_key, length, runs,
                               runs_of_row(buf, runs)));
  }

  /* The server's wish grows as a statement goes on. What a statement was
     promised is counted down row by row, as InnoDB does it, so that the ids of
     a statement are the ones InnoDB would have given. */
  void get_auto_increment(ulonglong offset, ulonglong increment,
                          ulonglong wish, ulonglong *first,
                          ulonglong *reserved) override
  {
    if (!m_promised_ids)
      m_promised_ids= wish ? wish : 1;
    *reserved= m_promised_ids;
    *first= mysup_auto_reserve(m_table, offset, increment, m_promised_ids,
                               table->next_number_field->get_max_int_value());
  }

  /* -- upkeep ------------------------------------------------------------ */

  int admin_failed(const char *doing, int r)
  {
    if (r == MYSUP_ERR)
      core_failed(doing);
    else
      print_error(answer(r), MYF(0));
    return HA_ADMIN_FAILED;
  }

  /* Counts every index's keys, for the optimizer. */
  int analyze(THD *, HA_CHECK_OPT *) override
  {
    int r= mysup_analyze(m_table, m_trx);
    return r == MYSUP_OK ? HA_ADMIN_OK : admin_failed("counting", r);
  }

  /* Brings the store to rest, with every table in it: commits wait. */
  int optimize(THD *thd, HA_CHECK_OPT *opt) override
  {
    int r= mysup_settle(store);
    return r == MYSUP_OK ? analyze(thd, opt)
                         : admin_failed("bringing the store to rest", r);
  }

  /* Compares every row with every index, both ways. */
  int check(THD *thd, HA_CHECK_OPT *) override
  {
    char why[512];
    int r= mysup_check(m_cursor, m_trx, table->s->reclength, keys_of, this, why,
                       sizeof why);
    if (r == MYSUP_OK)
      return HA_ADMIN_OK;
    if (r != MYSUP_FOUND)
      return admin_failed("checking a table", r);
    push_warning_printf(thd, Sql_condition::WARN_LEVEL_WARN, ER_NOT_KEYFILE,
                        "MySup: %s", why);
    return HA_ADMIN_CORRUPT;
  }
};

handler *create_handler(handlerton *hton, TABLE_SHARE *share, MEM_ROOT *root)
{
  return new (root) ha_mysup(hton, share);
}

const char *supdb_commit;
unsigned int core_abi;

/* supdb's options the server can set, at its start: the core takes each
   by name, for the store it opens after. The first value of each is
   supdb's default. */
const char *read_advice_names[]= {"adaptive", "random", "normal", "prefetch",
                                  NullS};
TYPELIB read_advice_typelib= CREATE_TYPELIB_FOR(read_advice_names);
ulong read_advice;
MYSQL_SYSVAR_ENUM(read_advice, read_advice,
                  PLUGIN_VAR_RQCMDARG | PLUGIN_VAR_READONLY,
                  "How supdb advises the kernel about a table's files: "
                  "adaptive, random, normal, or prefetch, which asks for a "
                  "range's bytes before reading them",
                  nullptr, nullptr, 0, &read_advice_typelib);

const char *zpages_names[]= {"auto", "off", "always", NullS};
TYPELIB zpages_typelib= CREATE_TYPELIB_FOR(zpages_names);
ulong zpages;
MYSQL_SYSVAR_ENUM(zpages, zpages, PLUGIN_VAR_RQCMDARG | PLUGIN_VAR_READONLY,
                  "supdb's compact form of a table: auto builds and reads "
                  "it where reads wait on the device, off never does, "
                  "always builds it at ANALYZE TABLE and reads it",
                  nullptr, nullptr, 0, &zpages_typelib);

const char *scan_prefetch_names[]= {"off", "on", NullS};
TYPELIB scan_prefetch_typelib= CREATE_TYPELIB_FOR(scan_prefetch_names);
ulong scan_prefetch;
MYSQL_SYSVAR_ENUM(scan_prefetch, scan_prefetch,
                  PLUGIN_VAR_RQCMDARG | PLUGIN_VAR_READONLY,
                  "whether a range read from the compact form asks the "
                  "kernel for the pages it will cross before reading "
                  "them: off leaves it to supdb, which asks while the "
                  "handle's ranges wait on the device, and on asks at "
                  "every range",
                  nullptr, nullptr, 0, &scan_prefetch_typelib);

const ulonglong MEMORY_LEAST= 16ULL << 20;
ulonglong memory_budget;
MYSQL_SYSVAR_ULONGLONG(memory_budget, memory_budget,
                       PLUGIN_VAR_RQCMDARG | PLUGIN_VAR_READONLY,
                       "Memory for what is written and not yet in the tables' "
                       "files, and what supdb reckons that the machine has for "
                       "the files it reads, which are in the kernel's page "
                       "cache. 0: what the machine or the control group has, as "
                       "supdb finds it, less what the server takes",
                       nullptr, nullptr, 256ULL << 20, 0, ULONGLONG_MAX, 0);

struct st_mysql_sys_var *mysup_variables[]= {
  MYSQL_SYSVAR(memory_budget),
  MYSQL_SYSVAR(read_advice),
  MYSQL_SYSVAR(zpages),
  MYSQL_SYSVAR(scan_prefetch),
  MYSQL_SYSVAR(lock_wait_timeout),
  MYSQL_SYSVAR(max_transaction_bytes),
  nullptr
};

/* The core's counters and supdb's: Mysup_commits, Mysup_z_reads and the rest.
   The list is the core's, read once at the plugin's start. */
enum { STATS_MOST= 128 };
uint64_t stat_values[STATS_MOST];
struct st_mysql_show_var stat_vars[STATS_MOST + 1];
mysql_mutex_t stat_lock;

int show_stats(THD *, struct st_mysql_show_var *var, void *,
               struct system_status_var *, enum enum_var_type)
{
  /* One reading at a time: the values are shown from where they are
     read into. A reading that fails shows the one before. */
  mysql_mutex_lock(&stat_lock);
  if (store)
    mysup_stats(store, stat_values,
                std::min<size_t>(mysup_stat_count(), STATS_MOST));
  mysql_mutex_unlock(&stat_lock);
  var->type= SHOW_ARRAY;
  var->value= (char *) stat_vars;
  return 0;
}

/* After the server has repaired its DDL: a table that is here and that the server
   has no definition of cannot be used, and its name cannot either. The copy that
   an ALTER was making is of a table that is still there, under its own name or
   as #sql-backup. */
int ddl_recovery_done(handlerton *)
{
  binlog::recovered();
  std::vector<std::string> lost;
  mysup_tables(store, [](void *to, const char *name, size_t length) {
    static_cast<std::vector<std::string> *>(to)->emplace_back(name, length);
  }, &lost);
  for (const std::string &name : lost)
  {
    const size_t slash= name.rfind('/');
    const char *own= name.c_str() + (slash == name.npos ? 0 : slash + 1);
    if (!my_access((name + ".frm").c_str(), F_OK))
      continue;
    if (!strncmp(own, "#sql-alter-", 11) &&
        mysup_table_drop(store, name.data(), name.size()) == MYSUP_OK)
      sql_print_information("MySup: dropped %s, which an ALTER TABLE had left",
                            name.c_str());
    else
      sql_print_warning("MySup: there is a table %s and no %s.frm: DROP TABLE "
                        "`%s%s` in its database removes it", name.c_str(),
                        name.c_str(), *own == '#' ? "#mysql50#" : "", own);
  }
  return 0;
}

int stop(handlerton *, enum ha_panic_function what)
{
  if (what != HA_PANIC_CLOSE || !store)
    return 0;
  mysql_mutex_lock(&stat_lock);
  mysup_store *last= store;
  store= nullptr;
  mysql_mutex_unlock(&stat_lock);
  binlog::end();
  if (mysup_stop(last) == MYSUP_OK)
    return 0;
  char why[512];
  mysup_last_error(why, sizeof why);
  sql_print_error("MySup: closing its store: %s", why);
  return 1;
}

/* What reads take from memory, in milliseconds. The server has such numbers
   of InnoDB from a computer of its makers': these are those, times what MySup
   takes of InnoDB's time for the same read on one computer (docs/m4.md). */
void costs(OPTIMIZER_COSTS *costs)
{
  costs->row_next_find_cost= 0.000019;
  costs->row_lookup_cost= 0.00017;
  costs->key_next_find_cost= 0.000083;
  costs->key_lookup_cost= 0.00042;
  costs->row_copy_cost= 0.000061;
}

const char STORE_DIR[]= "#mysup";

int mysup_init(void *p)
{
  core_abi= mysup_abi_version();
  if (core_abi != MYSUP_ABI_VERSION)
  {
    sql_print_error("MySup: the plugin speaks ABI %u and its core %u",
                    MYSUP_ABI_VERSION, core_abi);
    return 1;
  }
  supdb_commit= mysup_supdb_rev();
  /* Not a database. Only while the server starts can it be told so. */
  ignore_db_dirs_append(STORE_DIR);
  char dir[FN_REFLEN];
  my_snprintf(dir, sizeof dir, "./%s", STORE_DIR);
  const bool there= !my_access(dir, F_OK);
  if (memory_budget)
    set_if_bigger(memory_budget, MEMORY_LEAST);
  char budget[32];
  my_snprintf(budget, sizeof budget, "%llu", memory_budget);
  if (mysup_option("read_advice", read_advice_names[read_advice]) != MYSUP_OK ||
      mysup_option("zpages", zpages_names[zpages]) != MYSUP_OK ||
      mysup_option("scan_prefetch", scan_prefetch_names[scan_prefetch]) !=
          MYSUP_OK ||
      mysup_option("memory_budget", budget) != MYSUP_OK ||
      mysup_start(dir, strlen(dir), &host, &store) != MYSUP_OK)
  {
    char why[512];
    mysup_last_error(why, sizeof why);
    sql_print_error("MySup: opening its store: %s", why);
    if (there && !mysqld_server_started)
    {
      /* To go on without the engine, or to shut down in order, would throw
         away the log that unfinished DDL is repaired from, and with it the
         names of tables caught in an ALTER. */
      sql_print_error("MySup: the server does not start without it, so that "
                      "no table is lost: an ALTER, RENAME or DROP that a crash "
                      "has cut short is finished at the next start, and without "
                      "MySup it cannot be. Start without the plugin, or without "
                      "this directory, only to give up what is in it: %s", dir);
      fflush(stderr);
      _exit(1);
    }
    return 1;
  }
  mysql_mutex_init(PSI_NOT_INSTRUMENTED, &stat_lock, MY_MUTEX_INIT_FAST);
  size_t n= std::min<size_t>(mysup_stat_count(), STATS_MOST);
  for (size_t i= 0; i < n; i++)
  {
    stat_vars[i].name= mysup_stat_name(i);
    stat_vars[i].value= (char *) &stat_values[i];
    stat_vars[i].type= SHOW_ULONGLONG;
  }
  stat_vars[n].name= NullS;
  stat_vars[n].value= NullS;
  stat_vars[n].type= SHOW_LONG;

  next_number= first_number= my_hrtime().val;

  handlerton *hton= mysup_hton= static_cast<handlerton *>(p);
  hton->create= create_handler;
  hton->flags= HTON_CAN_RECREATE | HTON_TEMPORARY_NOT_SUPPORTED |
               HTON_NO_PARTITION;
  hton->prepare= prepare;
  hton->recover= recover;
  hton->commit_by_xid= commit_by_xid;
  hton->rollback_by_xid= rollback_by_xid;
  hton->commit_ordered= commit_ordered;
  hton->commit_checkpoint_request= commit_checkpoint_request;
  hton->commit= commit;
  hton->rollback= rollback;
  hton->savepoint_offset= sizeof(mysup_savepoint);
  hton->savepoint_set= savepoint_set;
  hton->savepoint_rollback= savepoint_rollback;
  hton->savepoint_rollback_can_release_mdl= savepoint_rollback_can_release_mdl;
  hton->savepoint_release= savepoint_release;
  hton->start_consistent_snapshot= start_consistent_snapshot;
  hton->kill_query= kill_query;
  hton->close_connection= close_connection;
  hton->drop_table= drop_by_name;
  hton->check_version= check_version;
  hton->drop_database= drop_database;
  hton->signal_ddl_recovery_done= ddl_recovery_done;
  hton->panic= stop;
  hton->update_optimizer_costs= costs;
  binlog::begin(hton, store);
  return 0;
}

int mysup_done(void *)
{
  mysql_mutex_destroy(&stat_lock);
  return 0;
}

struct st_mysql_show_var status[]= {
  {"Mysup_supdb_commit", (char *) &supdb_commit, SHOW_CHAR_PTR},
  {"Mysup_core_abi", (char *) &core_abi, SHOW_UINT},
  {"Mysup", (char *) &show_stats, SHOW_FUNC},
  {NullS, NullS, SHOW_LONG}
};

struct st_mysql_storage_engine storage_engine= {
  MYSQL_HANDLERTON_INTERFACE_VERSION
};

} // namespace

/* PLUGIN_AUTHOR, PLUGIN_DESCRIPTION, PLUGIN_VERSION and PLUGIN_HEX_VERSION
   come from MARIADB_ADD_PLUGIN in CMakeLists.txt. */
maria_declare_plugin(mysup)
{
  MYSQL_STORAGE_ENGINE_PLUGIN,
  &storage_engine,
  "MYSUP",
  PLUGIN_AUTHOR,
  PLUGIN_DESCRIPTION,
  PLUGIN_LICENSE_GPL,
  mysup_init,
  mysup_done,
  PLUGIN_HEX_VERSION,
  status,
  mysup_variables,
  PLUGIN_VERSION,
  MariaDB_PLUGIN_MATURITY_EXPERIMENTAL
}
maria_declare_plugin_end;
