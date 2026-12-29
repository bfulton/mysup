/* The server's binary log, kept in MySup's store.

   With binlog_storage_engine=mysup the server hands its event groups over
   instead of writing files, and has them back through a reader. A
   transaction's group and its rows are then one commit and one sync: neither is
   ever there without the other, and nothing has to be prepared for that.

   This file turns the server's calls into the core's. How the log is kept is
   described in docs/binlog.md. To the server and its clients it is a row of
   files, binlog-000000.sup and so on, but there are no such files. */

#define MYSQL_SERVER 1
#include <my_global.h>
#include <mysql/plugin.h>
#include <mysqld_error.h>
#include <atomic>
#include <string>
#include <vector>
#include "sql_class.h"
#include "handler.h"
#include "log.h"
#include "mysqld.h"
#include "rpl_gtid.h"
#include "rpl_parallel.h"
#include "rpl_rli.h"

#include "mysup_core.h"
#include "binlog.h"

/* The server's, for engines that keep its log. It has them in no header. */
bool ha_binlog_purge_info(handler_binlog_purge_info *info);
extern "C" void binlog_get_cache(THD *thd, uint64_t file, uint64_t offset,
                                 IO_CACHE **cache,
                                 handler_binlog_event_group_info **info,
                                 const rpl_gtid **gtid);

namespace binlog {
namespace {

handlerton *hton;
mysup_store *store;

/* -- GTID states ------------------------------------------------------------ */

/* The last GTIDs of the log, of every domain and server: what the store writes
   down with a file's beginning. The server's own is ahead of it by those that are
   on their way here. Guarded by LOCK_commit_ordered. */
rpl_binlog_state_base state;

enum { GTID_BYTES= 4 + 4 + 8 };

/* Of each domain the most recent one last, as the server loads them. */
std::string state_bytes()
{
  std::string all;
  state.iterate([&all](const rpl_gtid *gtid) {
    uchar one[GTID_BYTES];
    int4store(one, gtid->domain_id);
    int4store(one + 4, gtid->server_id);
    int8store(one + 8, gtid->seq_no);
    all.append((const char *) one, sizeof one);
    return false;
  });
  return all;
}

/* False where that is no state, or there is no memory for it. */
bool load_state(rpl_binlog_state_base *to, const uint8_t *from, size_t length)
{
  to->reset_nolock();
  for (; length >= GTID_BYTES; from+= GTID_BYTES, length-= GTID_BYTES)
  {
    rpl_gtid gtid;
    gtid.domain_id= uint4korr(from);
    gtid.server_id= uint4korr(from + 4);
    gtid.seq_no= uint8korr(from + 8);
    if (to->update_nolock(&gtid))
      return false;
  }
  return length == 0;
}

/* -- names ------------------------------------------------------------------ */

const char BASE[]= "binlog-";
const char EXTENSION[]= ".sup";

void name_file(char *to, uint64_t file)
{
  my_snprintf(to, FN_REFLEN, "%s%06llu%s", BASE, (ulonglong) file, EXTENSION);
}

bool read_name(const char *name, uint64_t *file)
{
  const size_t base= sizeof BASE - 1;
  if (strncmp(name, BASE, base) || !my_isdigit(&my_charset_latin1, name[base]))
    return false;
  char *end;
  errno= 0;
  *file= strtoull(name + base, &end, 10);
  return !errno && !strcmp(end, EXTENSION);
}

/* -- errors ----------------------------------------------------------------- */

/* For the client and, since the server has words of its own for what then fails, for
   the server's log too. */
bool failed(const char *doing)
{
  char why[512];
  mysup_last_error(why, sizeof why);
  sql_print_error("MySup: the binary log: %s: %s", doing, why);
  if (current_thd)
    my_printf_error(ER_ERROR_ON_WRITE, "MySup: the binary log: %s: %s", MYF(0),
                    doing, why);
  return true;
}

/* -- writing ------------------------------------------------------------------ */

mysup_running *running_of(void **engine_ptr)
{
  if (!*engine_ptr)
    *engine_ptr= mysup_running_new(store);
  return static_cast<mysup_running *>(*engine_ptr);
}

/* The file that the last group went to, and the one that old files were last looked
   for at. */
std::atomic<uint64_t> file_now, file_looked;

/* A group, as the server has it. Its GTID event is the last thing in the
   server's cache and the first in the log. Before it is what of the group is not
   in the store as pieces yet: all of it, or nothing. */
struct Group
{
  mysup_log_group group;
  std::string own_state;
  StoredName name;

  Group(const mysup_log_at &at, const IO_CACHE *cache,
        const handler_binlog_event_group_info *info)
    : name(info->xa_xid ? *info->xa_xid : no_name())
  {
    /* The server spills into the store, so nothing of this is in a file. */
    DBUG_ASSERT(cache->type == WRITE_CACHE);
    DBUG_ASSERT(cache->pos_in_file <= info->out_of_band_offset ||
                info->out_of_band_offset == info->gtid_offset);
    DBUG_ASSERT(cache->pos_in_file <= info->gtid_offset);
    const uchar *begin= cache->write_buffer;
    const uchar *gtid= begin + (info->gtid_offset - cache->pos_in_file);
    group.first= gtid;
    group.first_len= cache->write_pos - gtid;
    group.rest_len= (size_t) (info->gtid_offset - info->out_of_band_offset);
    group.rest= gtid - group.rest_len;
    group.pieces[0]= static_cast<mysup_running *>(info->engine_ptr2);
    group.pieces[1]= static_cast<mysup_running *>(info->engine_ptr);
    if (at.state)
      own_state= state_bytes();
    group.state= (const uint8_t *) own_state.data();
    group.state_len= own_state.size();
    group.xid= info->xa_xid ? name.bytes : nullptr;
    group.xid_len= name.length;
    file_now.store(at.file, std::memory_order_relaxed);
  }

private:
  static const XID &no_name()
  {
    static const XID none= [] { XID xid; xid.null(); return xid; }();
    return none;
  }
};

/* After the group has its place, so that a state written with it is the one
   before it. */
void count_in(const rpl_gtid *gtid)
{
  if (gtid)
    state.update_nolock(gtid);
}

/* Who commits here with the group that the server writes next. It has every
   engine's commit_ordered() called first, and then this one's write for the same
   session, under one hold of LOCK_commit_ordered. */
struct
{
  THD *thd;
  mysup_trx *trx;
} committing;

/* A statement can write to two caches of the server's, one for the tables that are
   not transactional, or for a sequence. Then all of both are pieces, and `info` has
   those of the one. The other's it gets by a call that the server expects of an
   engine's commit_ordered(). */
void get_both(THD *thd, handler_binlog_event_group_info *info, uint64_t file,
              uint64_t offset)
{
  if (!thd || !info->out_of_band_offset)
    return;
  IO_CACHE *cache;
  handler_binlog_event_group_info *both;
  const rpl_gtid *gtid;
  binlog_get_cache(thd, file, offset, &cache, &both, &gtid);
  DBUG_ASSERT(!both || both == info);
}

/* A replica that applies several transactions at once lets the next one commit as
   soon as this one has its place. Its position is behind both then, and what became of
   this one it would never ask again. So such a transaction has its place for good,
   or has none.

   The last one that got none, of each of the primary's domains that are applied by
   themselves. No number comes twice while the server runs. Guarded by
   LOCK_commit_ordered. */
struct Refused
{
  const rpl_parallel_entry *domain;
  uint64 number;
};
std::vector<Refused> refused;

/* The server lets those that wait for a transaction know that it failed, but not
   those that commit in one group with it. Whether that one is over by now says
   nothing: it is as soon as its own thread has seen that it failed. */
bool follows_a_refused(const rpl_group_info *applied)
{
  const rpl_parallel_entry *domain= applied->parallel_entry;
  for (const Refused &one : refused)
    if (one.domain == domain)
      return domain && one.number && one.number == applied->wait_commit_sub_id;
  return false;
}

/* The server may have tried it once more. */
void not_refused(const rpl_group_info *applied)
{
  for (Refused &one : refused)
    if (one.number == applied->gtid_sub_id)
      one.number= 0;
}

void refuse(const rpl_group_info *applied)
{
  const rpl_parallel_entry *domain= applied->parallel_entry;
  for (Refused &one : refused)
    if (one.domain == domain)
    {
      one.number= applied->gtid_sub_id;
      return;
    }
  refused.push_back({domain, applied->gtid_sub_id});
}

/* A test's: every 40th finds no room, the first time that it comes. */
bool comes_in_vain(uint64 number)
{
  static uint64 last;
  if (number % 40 || number <= last)
    return false;
  last= number;
  return true;
}

/* A transaction of MySup's, or none: DDL, another engine's, XA COMMIT.

   The server would have an engine that keeps the log take the group in
   commit_ordered(). But then it asks nobody for the log until every engine has its
   commit(), in whatever order, and that is too late for one that is not this. So
   the group is left there, and the server hands it over here. */
bool write_direct_ordered(IO_CACHE *cache, handler_binlog_event_group_info *info,
                          const rpl_gtid *gtid)
{
  mysql_mutex_assert_owner(&LOCK_commit_ordered);
  THD *thd= current_thd;
  const rpl_group_info *applied= thd ? thd->rgi_slave : nullptr;
  if (applied && follows_a_refused(applied))
  {
    committing= {nullptr, nullptr};
    refuse(applied);
    my_error(ER_PRIOR_COMMIT_FAILED, MYF(0));
    return true;
  }
  if (applied && DBUG_IF("mysup_refuse_some") && gtid && comes_in_vain(gtid->seq_no))
  {
    committing= {nullptr, nullptr};
    refuse(applied);
    my_error(ER_ERROR_ON_WRITE, MYF(0), "the log", ENOSPC);
    return true;
  }
  mysup_log_at at;
  mysup_log_next(store, &at);
  info->out_file_no= at.file;
  info->out_offset= at.offset;
  get_both(thd, info, at.file, at.offset);
  const Group group(at, cache, info);
  mysup_trx *trx= thd && committing.thd == thd ? committing.trx : nullptr;
  committing= {nullptr, nullptr};
  const bool sure= applied && applied->is_parallel_exec;
  const int answer=
    trx ? mysup_trx_commit_logged(trx, &group.group, sure)
        : mysup_log_write(store, running_of(&info->engine_ptr), &group.group, sure);
  if (answer != MYSUP_OK)
  {
    failed("writing an event group");
    if (applied)
      refuse(applied);
    return true;
  }
  if (applied)
    not_refused(applied);
  count_in(gtid);
  return false;
}

/* The same session, without the lock: wait for it, unless that was done. A
   transaction of MySup's has ended then, one way or the other. */
bool write_direct(IO_CACHE *, handler_binlog_event_group_info *info,
                  const rpl_gtid *)
{
  /* None at the server's start. */
  THD *thd= current_thd;
  auto trx= thd ? static_cast<mysup_trx *>(thd_get_ha_data(thd, hton)) : nullptr;
  const int answer= trx && mysup_trx_in_line(trx)
                      ? mysup_trx_commit(trx, 0)
                      : mysup_log_written(store, running_of(&info->engine_ptr));
  return answer != MYSUP_OK && failed("writing an event group");
}

/* The points that the server comes back to are kept in its pointers: the pieces
   there were, and one, so that it is not null. */
void *point(const mysup_running *running)
{
  return (void *) (uintptr_t) (mysup_running_savepoint(running) + 1);
}

/* A part of a transaction that has not ended. It has no place in the log yet, so
   all there is to do in order is nothing. */
bool piece_ordered(THD *, const unsigned char *, size_t, void **engine_ptr,
                   void **statement, void **savepoint)
{
  const mysup_running *running= running_of(engine_ptr);
  if (statement)
    *statement= point(running);
  if (savepoint)
    *savepoint= point(running);
  return false;
}

bool piece(THD *, const unsigned char *data, size_t length, void **engine_ptr)
{
  if (length &&
      mysup_running_write(running_of(engine_ptr), data, length) != MYSUP_OK)
    return failed("writing events of a transaction");
  return false;
}

void piece_back_to(THD *, void **engine_ptr, void **statement, void **savepoint)
{
  void **to= statement ? statement : savepoint;
  DBUG_ASSERT(*engine_ptr && *to);
  if (*engine_ptr && *to)
    mysup_running_back_to(static_cast<mysup_running *>(*engine_ptr),
                          (size_t) (uintptr_t) *to - 1);
}

void pieces_reset(void **engine_ptr)
{
  if (*engine_ptr)
    mysup_running_reset(static_cast<mysup_running *>(*engine_ptr));
}

void pieces_free(void *engine_ptr)
{
  mysup_running_free(static_cast<mysup_running *>(engine_ptr));
}

/* -- transactions with a name ------------------------------------------------- */

bool xa_prepare_ordered(THD *, handler_binlog_event_group_info *, uchar)
{
  return false;
}

bool xa_prepare(THD *, handler_binlog_event_group_info *info, uchar engines)
{
  const StoredName name(*info->xa_xid);
  if (mysup_log_prepare(store, name.bytes, name.length, engines,
                        static_cast<mysup_running *>(info->engine_ptr)) !=
      MYSUP_OK)
    return failed("writing an XA PREPARE");
  return false;
}

bool xa_rollback_ordered(THD *, const XID *, void **) { return false; }

bool xa_rollback(THD *, const XID *xid, void **)
{
  const StoredName name(*xid);
  if (mysup_log_roll_back(store, name.bytes, name.length) != MYSUP_OK)
    return failed("writing an XA ROLLBACK");
  return false;
}

/* InnoDB's commit() may return before the commit is on the device, and only the
   client is kept waiting. After a crash the transaction is prepared there and nothing
   but the log says that it was committed. So the names of those that are over are
   kept until the engines have been told to write down what they have. Where this
   fails the engines are asked once more, after a crash or later on. */
void forget(uint64_t all)
{
  if (ha_flush_logs())
  {
    sql_print_warning("MySup: the binary log: an engine cannot flush its log");
    return;
  }
  if (mysup_log_forget(store, all) != MYSUP_OK)
  {
    char why[512];
    mysup_last_error(why, sizeof why);
    sql_print_warning("MySup: the binary log: forgetting transactions: %s", why);
  }
}

/* Every engine has done what the log says. */
void unlog(const XID *xid, void **)
{
  const StoredName name(*xid);
  if (const uint64_t all= mysup_log_over(store, name.bytes, name.length))
    forget(all);
}

/* -- reading -------------------------------------------------------------------- */

/* Whoever has read the log to its end waits here for more. */
mysql_mutex_t more_lock;
mysql_cond_t more;
std::atomic<uint> waiting;

/* It gets what is on the device and nothing else, whatever the server asks for. */
class Reader final : public handler_binlog_reader
{
  mysup_log_reader *reader= nullptr;

  void where()
  {
    mysup_log_at at;
    mysup_log_where(reader, &at);
    cur_file_no= at.file;
    cur_file_pos= at.offset;
  }

public:
  ~Reader() override { mysup_log_close(reader); }

  int read_binlog_data(uchar *to, uint32_t length) override
  {
    const int64_t got= mysup_log_read(reader, to, length);
    if (got < 0)
    {
      char why[512];
      mysup_last_error(why, sizeof why);
      sql_print_error("MySup: reading the binary log: %s", why);
      return -1;
    }
    where();
    return (int) got;
  }

  bool data_available() override { return mysup_log_available(reader); }

  bool wait_available(THD *thd, const struct timespec *until) override
  {
    if (data_available())
      return false;
    PSI_stage_info stage;
    bool late= false;
    mysql_mutex_lock(&more_lock);
    if (thd)
      THD_ENTER_COND(thd, &more, &more_lock,
                     &stage_master_has_sent_all_binlog_to_slave, &stage);
    /* First this and then the look: log_grew() does it the other way round. */
    waiting.fetch_add(1);
    while (!data_available() && !(thd && thd_kill_level(thd)) && !late)
    {
      if (!until)
        mysql_cond_wait(&more, &more_lock);
      else
        late= mysql_cond_timedwait(&more, &more_lock, until) == ETIMEDOUT;
    }
    waiting.fetch_sub(1);
    if (thd)
      THD_EXIT_COND(thd, &stage);
    else
      mysql_mutex_unlock(&more_lock);
    return late;
  }

  int init_gtid_pos(THD *, slave_connection_state *pos,
                    rpl_binlog_state_base *found) override
  {
    struct Test
    {
      slave_connection_state *pos;
      rpl_binlog_state_base *found;
    } test= {pos, found};
    auto passes= [](void *arg, const uint8_t *from, size_t length) {
      Test *test= static_cast<Test *>(arg);
      if (!load_state(test->found, from, length))
        return MYSUP_ERR;
      return test->found->is_before_pos(test->pos) ? MYSUP_FOUND : MYSUP_OK;
    };
    switch (mysup_log_find(store, passes, &test, &reader)) {
    case MYSUP_FOUND:
      where();
      return 1;
    case MYSUP_ABSENT:
      return 0;
    default:
      failed("looking for a GTID position");
      return -1;
    }
  }

  int init_legacy_pos(THD *, const char *name, ulonglong offset) override
  {
    uint64_t file= 0;
    if (name && !read_name(name, &file))
    {
      my_error(ER_UNKNOWN_TARGET_BINLOG, MYF(0));
      return -1;
    }
    switch (mysup_log_seek(store, !name, file, offset, &reader)) {
    case MYSUP_FOUND:
      where();
      return 0;
    case MYSUP_ABSENT:
      my_error(ER_ERROR_WHEN_EXECUTING_COMMAND, MYF(0), "SHOW BINLOG EVENTS",
               "Could not find target log");
      return -1;
    default:
      failed("looking for a position");
      return -1;
    }
  }

  /* From the last state that was written down, for the server's start. */
  bool init_last(rpl_binlog_state_base *found)
  {
    auto passes= [](void *to, const uint8_t *from, size_t length) {
      return load_state(static_cast<rpl_binlog_state_base *>(to), from, length)
               ? MYSUP_FOUND
               : MYSUP_ERR;
    };
    if (mysup_log_find(store, passes, found, &reader) != MYSUP_FOUND)
      return false;
    where();
    return true;
  }

  void enable_single_file() override { mysup_log_only_this_file(reader); }
};

handler_binlog_reader *get_reader(bool) { return new (std::nothrow) Reader; }

/* -- files ------------------------------------------------------------------------ */

std::vector<mysup_log_file> files()
{
  std::vector<mysup_log_file> all;
  mysup_log_files(store, [](void *to, const mysup_log_file *file) {
    static_cast<std::vector<mysup_log_file> *>(to)->push_back(*file);
  }, &all);
  return all;
}

/* Not between the two calls that give a group its place. */
void set_max_size(size_t bytes)
{
  mysql_mutex_lock(&LOCK_commit_ordered);
  mysup_log_most(store, bytes);
  mysql_mutex_unlock(&LOCK_commit_ordered);
}

void where_it_ends(uint64_t *file, uint64_t *offset)
{
  const std::vector<mysup_log_file> all= files();
  *file= all.empty() ? 0 : all.back().number;
  *offset= all.empty() ? 0 : all.back().size;
}

void get_filename(char name[FN_REFLEN], uint64_t file) { name_file(name, file); }

binlog_file_entry *get_file_list(MEM_ROOT *mem_root)
{
  binlog_file_entry *first= nullptr, **next= &first;
  for (const mysup_log_file &file : files())
  {
    char name[FN_REFLEN];
    name_file(name, file.number);
    auto entry= static_cast<binlog_file_entry *>(
      alloc_root(mem_root, sizeof(binlog_file_entry)));
    if (!entry || !(entry->name.str= strdup_root(mem_root, name)))
      return nullptr;
    entry->name.length= strlen(name);
    entry->size= file.size;
    entry->next= nullptr;
    *next= entry;
    next= &entry->next;
  }
  return first;
}

/* The server's state is what the log has now: no group is on its way, and FLUSH ...
   DELETE_DOMAIN_ID may just have changed it. */
bool flush()
{
  mysql_mutex_assert_owner(&LOCK_commit_ordered);
  if (load_global_binlog_state(&state))
    return true;
  const std::string now= state_bytes();
  if (mysup_log_flush(store, (const uint8_t *) now.data(), now.size()) !=
      MYSUP_OK)
    return failed("beginning another file");
  return false;
}

bool reset()
{
  mysql_mutex_assert_owner(&LOCK_commit_ordered);
  if (load_global_binlog_state(&state))
    return true;
  const std::string now= state_bytes();
  if (mysup_log_reset(store, (const uint8_t *) now.data(), now.size()) !=
      MYSUP_OK)
    return failed("beginning anew");
  return false;
}

bool get_first_state(rpl_binlog_state_base *to)
{
  auto each= [](void *to, const uint8_t *from, size_t length) {
    return load_state(static_cast<rpl_binlog_state_base *>(to), from, length)
             ? MYSUP_OK
             : MYSUP_ERR;
  };
  return mysup_log_first_state(store, each, to) != MYSUP_OK;
}

/* Forget files, oldest first, as long as one of the wishes asks for it. The file
   that is written to stays without a word. */
int purge(handler_binlog_purge_info *info)
{
  const std::vector<mysup_log_file> all= files();
  if (all.empty())
    return 0;
  uint64_t to= 0;
  if (info->purge_by_name &&
      (!read_name(info->limit_name, &to) || to > all.back().number))
    return LOG_INFO_EOF;
  ulonglong total= 0;
  for (const mysup_log_file &file : all)
    total+= file.size;
  int answer= 0;
  size_t i= 0;
  for (; i + 1 < all.size(); i++)
  {
    /* The last that was written to a file is as old as the next one. */
    if (!(info->purge_by_name && all[i].number < to) &&
        !(info->purge_by_date && (time_t) all[i + 1].made < info->limit_date) &&
        !(info->purge_by_size && total > info->limit_size))
      break;
    if (all[i].number >= info->limit_file_no)
    {
      if (!info->nonpurge_reason)
        info->nonpurge_reason= "it is in use by a binlog dump thread "
                               "(connected slave)";
      name_file(info->nonpurge_filename, all[i].number);
      answer= LOG_INFO_IN_USE;
      break;
    }
    total-= all[i].size;
  }
  if (i && mysup_log_purge(store, all[i].number) != MYSUP_OK)
  {
    failed("purging");
    return LOG_INFO_IO;
  }
  return answer;
}

/* As the server's variables have it, where a file has begun since this was last
   looked at. */
void purge_as_told()
{
  static bool told; /* by whoever has the word: see `looking` */
  static std::atomic<bool> looking;
  const uint64_t now= file_now.load(std::memory_order_relaxed);
  if (file_looked.load(std::memory_order_relaxed) == now ||
      looking.exchange(true, std::memory_order_acquire))
    return;
  file_looked.store(now, std::memory_order_relaxed);
  handler_binlog_purge_info info;
  if (!ha_binlog_purge_info(&info))
    info.limit_file_no= 0;
  if (!info.purge_by_date && !info.purge_by_size)
    told= false;
  else if (purge(&info) != LOG_INFO_IN_USE)
    told= false;
  else if (!told)
  {
    told= true;
    sql_print_information("MySup: Binlog file %s could not be purged because %s",
                          info.nonpurge_filename, info.nonpurge_reason);
  }
  looking.store(false, std::memory_order_release);
}

/* After a group of the server's, without its locks. */
void after_group(THD *, handler_binlog_event_group_info *) { purge_as_told(); }

/* -- the server's start -------------------------------------------------------------- */

/* The others commit when the log is on the device, in commit(), and not
   before, in commit_ordered(): a crash between the two would leave their part of a
   transaction, and nothing of it here or on a replica. And InnoDB's
   commit_ordered() writes the events into a log of its own, whichever engine has the
   log (12.3.4). An engine need not have that call. */
my_bool commit_after_log(THD *, plugin_ref plugin, void *)
{
  handlerton *other= plugin_hton(plugin);
  if (other && other != hton)
    other->commit_ordered= nullptr;
  return false;
}

/* The log as it is found: its GTID state, and the transactions that it knows by
   name. */
bool init(size_t most, const char *directory, HASH *known)
{
  if (directory && *directory)
  {
    sql_print_error("MySup keeps the binary log in its store, and not in a "
                    "directory: start without --binlog-directory");
    return true;
  }
  plugin_foreach(nullptr, commit_after_log, MYSQL_STORAGE_ENGINE_PLUGIN, nullptr);
  mysup_log_most(store, most);
  state.init();
  if (!mysup_log_begun(store))
  {
    if (mysup_log_flush(store, nullptr, 0) != MYSUP_OK)
      return failed("beginning it");
    if (binlog_recover_gtid_state(&state, nullptr))
      return true;
  }
  else
  {
    /* The server reads the GTIDs behind the last state by itself. */
    Reader reader;
    if (!reader.init_last(&state))
      return failed("reading its last GTID state");
    if (binlog_recover_gtid_state(&state, &reader))
    {
      sql_print_error("MySup: the binary log: its last GTIDs cannot be read");
      return true;
    }
  }
  struct Fill
  {
    HASH *known;
    bool failed;
  } fill= {known, false};
  mysup_log_xids(store, [](void *arg, const uint8_t *name, size_t length,
                           int said, uint32_t engines) {
    Fill *fill= static_cast<Fill *>(arg);
    auto what= said == MYSUP_LOG_PREPARED ? handler_binlog_xid_info::BINLOG_PREPARE
               : said == MYSUP_LOG_COMMITTED
                 ? handler_binlog_xid_info::BINLOG_COMMIT
                 : handler_binlog_xid_info::BINLOG_ROLLBACK;
    auto one= new (std::nothrow) handler_binlog_xid_info(what);
    if (!one)
    {
      fill->failed= true;
      return;
    }
    StoredName::read(name, length, &one->xid);
    one->engine_count= engines;
    if (my_hash_insert(fill->known, (const uchar *) one))
    {
      delete one;
      fill->failed= true;
    }
  }, &fill);
  if (fill.failed)
    sql_print_error("MySup: the binary log: no memory for the transactions that "
                    "are to be recovered");
  return fill.failed;
}

} // namespace

void commit_ordered(THD *thd, mysup_trx *trx)
{
  mysql_mutex_assert_owner(&LOCK_commit_ordered);
  committing= {thd, trx};
}

bool lacks(const StoredName &name)
{
  THD *thd= current_thd;
  return opt_binlog_engine_hton == hton && thd &&
         !thd->is_current_stmt_binlog_disabled() &&
         mysup_log_waits(store, name.bytes, name.length);
}

void recovered()
{
  if (opt_binlog_engine_hton != hton)
    return;
  std::vector<std::string> done;
  mysup_log_xids(store, [](void *to, const uint8_t *name, size_t length,
                           int said, uint32_t) {
    if (said != MYSUP_LOG_PREPARED)
      static_cast<std::vector<std::string> *>(to)->emplace_back(
        (const char *) name, length);
  }, &done);
  for (const std::string &name : done)
    mysup_log_over(store, (const uint8_t *) name.data(), name.size());
  /* The server's own names begin again with each start. So these are off the
     device before one of them can come again. */
  if (!done.empty())
  {
    forget(0);
    mysup_reach(store, 1);
  }
  purge_as_told();
}

extern "C" void log_grew()
{
  if (!waiting.load())
    return;
  mysql_mutex_lock(&more_lock);
  mysql_cond_broadcast(&more);
  mysql_mutex_unlock(&more_lock);
}

void begin(handlerton *of, mysup_store *in)
{
  hton= of;
  store= in;
  file_looked= ~0ULL;
  mysql_mutex_init(PSI_NOT_INSTRUMENTED, &more_lock, MY_MUTEX_INIT_FAST);
  mysql_cond_init(PSI_NOT_INSTRUMENTED, &more, nullptr);
  hton->binlog_init= init;
  hton->set_binlog_max_size= set_max_size;
  hton->binlog_write_direct_ordered= write_direct_ordered;
  hton->binlog_write_direct= write_direct;
  hton->binlog_group_commit_ordered= after_group;
  hton->binlog_oob_data_ordered= piece_ordered;
  hton->binlog_oob_data= piece;
  hton->binlog_savepoint_rollback= piece_back_to;
  hton->binlog_oob_reset= pieces_reset;
  hton->binlog_oob_free= pieces_free;
  hton->binlog_write_xa_prepare_ordered= xa_prepare_ordered;
  hton->binlog_write_xa_prepare= xa_prepare;
  hton->binlog_xa_rollback_ordered= xa_rollback_ordered;
  hton->binlog_xa_rollback= xa_rollback;
  hton->binlog_unlog= unlog;
  hton->get_binlog_reader= get_reader;
  hton->binlog_status= where_it_ends;
  hton->get_filename= get_filename;
  hton->get_binlog_file_list= get_file_list;
  hton->binlog_flush= flush;
  hton->binlog_get_init_state= get_first_state;
  hton->reset_binlogs= reset;
  hton->binlog_purge= purge;
}

void end()
{
  if (!store)
    return;
  store= nullptr;
  state.free();
  mysql_mutex_destroy(&more_lock);
  mysql_cond_destroy(&more);
}

} // namespace binlog
