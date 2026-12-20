/* MySup: a MariaDB storage engine built on supdb.

   This file is the server's side of the line drawn in mysup_core.h: the
   handler class, the plugin's registration, and what turns the server's
   rows and keys into the bytes the core keeps. Nothing here could live on
   the other side.

   What it does: reads. A table is created with its keys, loaded through
   INSERT, analyzed, and then read by its primary key and by its secondary
   indexes, a row or a range at a time. What it does not do yet: update or
   delete a row, transact, or keep a commit through a crash.

   How a table is kept. A row is the server's own image of it, record[0],
   whole, under its primary key. Reading one is a copy and nothing else,
   which is what a table of columns of fixed place allows. A key is a tag
   byte, the index's number plus one, and then each column of the key as
   bytes that compare the way the column does: an integer most significant
   byte first, with its sign bit turned over where it has one. An entry of
   a secondary index holds the key of its row, so one key of the index
   holds a run of them. */

#define MYSQL_SERVER 1
#include <my_global.h>
#include <mysql/plugin.h>
#include <mysqld_error.h>
#include "handler.h"
#include "table.h"
#include "field.h"

#include "mysup_core.h"

namespace {

/* What the engine will take, said to the server so that it refuses the
   rest by itself. */
const uint KEYS_TAKEN= 16;
const uint KEY_PARTS_TAKEN= 8;
const uint KEY_LENGTH_TAKEN= KEY_PARTS_TAKEN * 8;
/* Rows a statement puts between commits: what bench/supdbrows loads
   supdb by. */
const uint COMMIT_EVERY= 10000;
/* A key as the core sees it: the tag and the columns. */
const size_t KEY_ROOM= 1 + KEY_LENGTH_TAKEN;

/* A table's store is a directory beside its .frm: the server's path for
   the table, which is relative to its data directory, and a suffix. */
struct Store_dir
{
  char path[FN_REFLEN + 8];
  size_t length;
  explicit Store_dir(const char *table_path)
  {
    length= my_snprintf(path, sizeof path, "%s.supdb", table_path);
  }
};

/* The core said no: tell the client why, in the core's own words. */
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

uchar tag_of(uint index) { return (uchar) (index + 1); }

/* The key of a row in an index, from the row. */
size_t key_of_row(uint index, const KEY &key, const uchar *row, uchar *to)
{
  uchar *at= to;
  *at++= tag_of(index);
  for (uint i= 0; i < key.user_defined_key_parts; i++)
  {
    const KEY_PART_INFO &part= key.key_part[i];
    order_part(part, row + part.offset, at);
    at+= part.length;
  }
  return at - to;
}

/* The same from a key as the server hands one over, its first `parts`
   columns one after another. */
size_t key_of_tuple(uint index, const KEY &key, const uchar *tuple, uint parts,
                    uchar *to)
{
  uchar *at= to;
  *at++= tag_of(index);
  for (uint i= 0; i < parts; i++)
  {
    const KEY_PART_INFO &part= key.key_part[i];
    order_part(part, tuple, at);
    tuple+= part.store_length;
    at+= part.length;
  }
  return at - to;
}

/* A key's columns put back into a row, for a read that wants the index's
   columns and no others. `from` is past the tag. */
void row_of_key(const KEY &key, const uchar *from, uchar *row)
{
  for (uint i= 0; i < key.user_defined_key_parts; i++)
  {
    const KEY_PART_INFO &part= key.key_part[i];
    restore_part(part, from, row + part.offset);
    from+= part.length;
  }
}

/* The least key above every key that begins with this one. False where
   there is none. */
bool step_past(uchar *key, size_t length)
{
  for (size_t i= length; i-- > 1;)
    if (++key[i] != 0)
      return true;
  return false;
}

/* An integer column of a key the server handed over. */
longlong tuple_value(const KEY_PART_INFO &part, const uchar *tuple)
{
  ulonglong v= 0;
  for (uint i= part.length; i-- > 0;)
    v= (v << 8) | tuple[i];
  if (is_signed(part) && part.length < 8 &&
      (v & (1ULL << (part.length * 8 - 1))))
    v|= ~0ULL << (part.length * 8);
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
  longlong lo= tuple_value(part, low->key);
  longlong hi= tuple_value(part, high->key);
  if (low->flag == HA_READ_AFTER_KEY)
    lo++;
  if (high->flag == HA_READ_BEFORE_KEY)
    hi--;
  if (hi < lo)
    return 1;
  ulonglong span= (ulonglong) hi - (ulonglong) lo;
  return span == ~0ULL ? 0 : span + 1;
}

class ha_mysup final : public handler
{
  mysup_table *m_table= nullptr;
  mysup_reader *m_reader= nullptr;
  uint m_pk= MAX_KEY;
  bool m_wrote= false;
  /* Rows put since the last commit. */
  uint m_uncommitted= 0;
  uint m_dup_key= MAX_KEY;

  /* Where the cursor is, for what a next means. */
  enum Place
  {
    NOWHERE,
    ON_ROW,   /* a row got by its whole primary key: nothing is open */
    IN_RUN,   /* the entries of one key of a secondary index */
    IN_SCAN   /* a scan onward through the index */
  };
  Place m_place= NOWHERE;
  uint m_index= MAX_KEY;
  /* The key last sought or read, to go on from. */
  uchar m_last[KEY_ROOM + 1];
  size_t m_last_length= 0;
  /* Keys the range being opened can hold, where it is known. */
  ulonglong m_promise= 0;

  const KEY &key(uint index) const { return table->key_info[index]; }

  int seek(const uchar *from, size_t length, ulonglong promise)
  {
    m_place= IN_SCAN;
    return mysup_seek(m_reader, from, length, promise) == MYSUP_OK
               ? 0 : core_failed("opening a scan");
  }

  /* The row an index entry stands for, into buf. */
  int row_of_entry(uchar *buf, const uint8_t *k, const uint8_t *v, size_t vl)
  {
    const size_t row_length= table->s->reclength;
    if (m_index == m_pk)
    {
      if (vl != row_length)
        return HA_ERR_CRASHED;
      memcpy(buf, v, row_length);
      return 0;
    }
    if (keyread_enabled())
    {
      row_of_key(key(m_index), k + 1, buf);
      row_of_key(key(m_pk), v + 1, buf);
      return 0;
    }
    size_t got= 0;
    int r= mysup_get(m_reader, v, vl, buf, row_length, &got);
    if (r == MYSUP_FOUND && got == row_length)
      return 0;
    return r < 0 ? core_failed("reading a row") : HA_ERR_CRASHED;
  }

  int next_entry(uchar *buf)
  {
    const uint8_t *k, *v;
    size_t kl, vl;
    int r= mysup_next(m_reader, &k, &kl, &v, &vl);
    if (r == MYSUP_OK)
      return HA_ERR_END_OF_FILE;
    if (r != MYSUP_FOUND)
      return core_failed("reading an index");
    if (kl > KEY_ROOM)
      return HA_ERR_CRASHED;
    memcpy(m_last, k, kl);
    m_last_length= kl;
    return row_of_entry(buf, k, v, vl);
  }

  /* Go on from past the key last read, in a scan. */
  int scan_on()
  {
    m_last[m_last_length]= 0;
    return seek(m_last, m_last_length + 1, 0);
  }

public:
  ha_mysup(handlerton *hton, TABLE_SHARE *share) : handler(hton, share) {}

  Table_flags table_flags() const override
  {
    return HA_REQUIRE_PRIMARY_KEY | HA_PRIMARY_KEY_IN_READ_INDEX |
           HA_PRIMARY_KEY_REQUIRED_FOR_POSITION | HA_TABLE_SCAN_ON_INDEX |
           HA_REC_NOT_IN_SEQ | HA_NO_TRANSACTIONS | HA_NO_AUTO_INCREMENT |
           HA_NO_BLOBS | HA_BINLOG_ROW_CAPABLE | HA_BINLOG_STMT_CAPABLE;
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

  /* -- the table ------------------------------------------------------ */

  int create(const char *name, TABLE *form, HA_CREATE_INFO *) override
  {
    for (uint i= 0; i < form->s->keys; i++)
    {
      const KEY &k= form->key_info[i];
      if (i != form->s->primary_key && (k.flags & HA_NOSAME))
        return unsupported("a unique key that is not the primary key");
      for (uint j= 0; j < k.user_defined_key_parts; j++)
        if (!orderable(k.key_part[j]))
          return unsupported("a key on a column that is not an integer "
                             "declared NOT NULL");
    }
    Store_dir dir(name);
    return mysup_table_create(dir.path, dir.length) == MYSUP_OK
               ? 0 : core_failed("creating the table's store");
  }

  int open(const char *name, int, uint) override
  {
    Store_dir dir(name);
    if (mysup_table_open(dir.path, dir.length, &m_table) != MYSUP_OK)
      return core_failed("opening the table's store");
    if (mysup_reader_open(m_table, &m_reader) != MYSUP_OK)
    {
      mysup_table_close(m_table);
      m_table= nullptr;
      return core_failed("opening a reader on the table");
    }
    m_pk= table->s->primary_key;
    ref_length= 1 + key(m_pk).key_length;
    return 0;
  }

  int close() override
  {
    mysup_reader_close(m_reader);
    mysup_table_close(m_table);
    m_reader= nullptr;
    m_table= nullptr;
    return 0;
  }

  int delete_table(const char *name) override
  {
    Store_dir dir(name);
    return mysup_table_drop(dir.path, dir.length) == MYSUP_OK
               ? 0 : core_failed("dropping the table's store");
  }

  int rename_table(const char *from, const char *to) override
  {
    Store_dir a(from), b(to);
    return mysup_table_rename(a.path, a.length, b.path, b.length) == MYSUP_OK
               ? 0 : core_failed("renaming the table's store");
  }

  /* A statement begins and ends here: it reads one state of the store
     from its beginning to its end, and what it wrote is committed at its
     end, and every COMMIT_EVERY rows on the way (write_row). */
  int external_lock(THD *, int lock_type) override
  {
    if (lock_type != F_UNLCK)
    {
      mysup_begin(m_reader);
      return 0;
    }
    mysup_end(m_reader);
    m_place= NOWHERE;
    if (!m_wrote)
      return 0;
    m_wrote= false;
    m_uncommitted= 0;
    return mysup_commit(m_table) == MYSUP_OK
               ? 0 : core_failed("committing");
  }

  /* Under LOCK TABLES there is one external_lock for many statements. */
  int start_stmt(THD *, thr_lock_type) override
  {
    mysup_end(m_reader);
    mysup_begin(m_reader);
    return 0;
  }

  /* No table locks of the server's: the engine answers for its own
     consistency. */
  THR_LOCK_DATA **store_lock(THD *, THR_LOCK_DATA **to,
                             enum thr_lock_type) override
  {
    return to;
  }

  /* -- what the optimizer asks ---------------------------------------- */

  /* Rows a key of an index holds on average: 1 where it is not known. */
  double rows_per_key(uint index) const
  {
    uint64_t keys= 0, values= 0;
    mysup_counts(m_table, tag_of(index), &keys, &values);
    return keys ? (double) values / (double) keys : 1.0;
  }

  int info(uint flag) override
  {
    if (flag & HA_STATUS_VARIABLE)
    {
      uint64_t keys= 0, rows= 0;
      mysup_counts(m_table, tag_of(m_pk), &keys, &rows);
      stats.records= rows;
      stats.deleted= 0;
      stats.mean_rec_length= table->s->reclength;
      stats.data_file_length= rows * (table->s->reclength + ref_length);
      ulonglong index_bytes= 0;
      for (uint i= 0; i < table->s->keys; i++)
        if (i != m_pk)
          index_bytes+= rows * (1 + key(i).key_length + ref_length);
      stats.index_file_length= index_bytes;
    }
    if (flag & HA_STATUS_CONST)
    {
      for (uint i= 0; i < table->s->keys; i++)
      {
        KEY &k= table->key_info[i];
        double per_key= i == m_pk ? 1.0 : rows_per_key(i);
        for (uint j= 0; j < k.user_defined_key_parts; j++)
          k.rec_per_key[j]= 0;
        k.rec_per_key[k.user_defined_key_parts - 1]=
            (ulong) (per_key < 1.0 ? 1.0 : per_key + 0.5);
      }
    }
    if (flag & HA_STATUS_ERRKEY)
      errkey= m_dup_key;
    return 0;
  }

  /* How many rows lie between two keys. One key of an index is counted,
     which costs a lookup and reads no row. A range of an integer is
     bounded by its width. Anything else is a guess. */
  ha_rows records_in_range(uint index, const key_range *low,
                           const key_range *high, page_range *) override
  {
    const KEY &k= key(index);
    const ha_rows all= stats.records ? stats.records : 1;
    if (low && high && low->length == k.key_length &&
        high->length == k.key_length && low->flag == HA_READ_KEY_EXACT &&
        high->flag == HA_READ_AFTER_KEY &&
        !memcmp(low->key, high->key, k.key_length))
    {
      if (index == m_pk)
        return 1;
      uchar at[KEY_ROOM];
      size_t length=
          key_of_tuple(index, k, low->key, k.user_defined_key_parts, at);
      uint64_t n= 0;
      if (mysup_count(m_reader, at, length, &n) != MYSUP_OK)
        return HA_POS_ERROR;
      return n ? (ha_rows) n : 1;
    }
    if (ulonglong keys= keys_between(k, low, high))
    {
      double rows= (double) keys * (index == m_pk ? 1.0 : rows_per_key(index));
      if (rows > (double) all)
        return all;
      return rows < 1.0 ? 1 : (ha_rows) (rows + 0.5);
    }
    return all / 10 ? all / 10 : 1;
  }

  /* -- reading by an index -------------------------------------------- */

  int index_read_map(uchar *buf, const uchar *tuple, key_part_map parts_map,
                     enum ha_rkey_function find) override
  {
    if (!tuple)
      return index_first(buf);
    m_index= active_index;
    const KEY &k= key(m_index);
    const uint parts= my_count_bits(parts_map);
    const bool whole= parts == k.user_defined_key_parts;
    const ulonglong promise= m_promise;
    m_promise= 0;
    m_last_length= key_of_tuple(m_index, k, tuple, parts, m_last);

    switch (find) {
    case HA_READ_KEY_EXACT:
      if (whole && m_index == m_pk)
      {
        m_place= ON_ROW;
        size_t got= 0;
        int r= mysup_get(m_reader, m_last, m_last_length, buf,
                         table->s->reclength, &got);
        if (r == MYSUP_OK)
          return HA_ERR_KEY_NOT_FOUND;
        if (r != MYSUP_FOUND)
          return core_failed("reading a row");
        return got == table->s->reclength ? 0 : HA_ERR_CRASHED;
      }
      if (whole)
      {
        m_place= IN_RUN;
        if (mysup_seek_key(m_reader, m_last, m_last_length) != MYSUP_OK)
          return core_failed("reading an index");
        int r= next_entry(buf);
        return r == HA_ERR_END_OF_FILE ? HA_ERR_KEY_NOT_FOUND : r;
      }
      /* The first columns of the key: the first entry at or above them,
         if it begins with them. */
      {
        uchar prefix[KEY_ROOM];
        const size_t length= m_last_length;
        memcpy(prefix, m_last, length);
        if (int r= seek(prefix, length, 0))
          return r;
        int r= next_entry(buf);
        if (r == HA_ERR_END_OF_FILE ||
            (!r && memcmp(m_last, prefix, length)))
          return HA_ERR_KEY_NOT_FOUND;
        return r;
      }
    case HA_READ_KEY_OR_NEXT:
      break;
    case HA_READ_AFTER_KEY:
      if (whole)
        m_last[m_last_length++]= 0;
      else if (!step_past(m_last, m_last_length))
        return HA_ERR_KEY_NOT_FOUND;
      break;
    default:
      /* Before a key, or the last of a prefix: the store has no way
         backward yet. */
      return HA_ERR_WRONG_COMMAND;
    }
    if (int r= seek(m_last, m_last_length, promise))
      return r;
    int r= next_entry(buf);
    return r == HA_ERR_END_OF_FILE ? HA_ERR_KEY_NOT_FOUND : r;
  }

  int index_first(uchar *buf) override
  {
    m_index= active_index;
    m_promise= 0;
    const uchar tag= tag_of(m_index);
    if (int r= seek(&tag, 1, 0))
      return r;
    return next_entry(buf);
  }

  int index_next(uchar *buf) override
  {
    if (m_place == IN_RUN)
    {
      int r= next_entry(buf);
      if (r != HA_ERR_END_OF_FILE)
        return r;
    }
    if (m_place == NOWHERE)
      return HA_ERR_END_OF_FILE;
    if (m_place != IN_SCAN)
      if (int r= scan_on())
        return r;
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

  /* A range is opened through here, and here its width is known. */
  int read_range_first(const key_range *start, const key_range *end,
                       bool eq_range, bool sorted) override
  {
    m_promise= keys_between(key(active_index), start, end);
    int r= handler::read_range_first(start, end, eq_range, sorted);
    m_promise= 0;
    return r;
  }

  /* -- reading the whole table, and a row by where it was -------------- */

  int rnd_init(bool scan) override
  {
    m_index= m_pk;
    m_promise= 0;
    m_place= NOWHERE;
    if (!scan)
      return 0;
    const uchar tag= tag_of(m_pk);
    return seek(&tag, 1, 0);
  }

  int rnd_next(uchar *buf) override
  {
    return m_place == IN_SCAN ? next_entry(buf) : HA_ERR_END_OF_FILE;
  }

  void position(const uchar *record) override
  {
    key_of_row(m_pk, key(m_pk), record, ref);
  }

  int rnd_pos(uchar *buf, uchar *pos) override
  {
    size_t got= 0;
    int r= mysup_get(m_reader, pos, ref_length, buf, table->s->reclength,
                     &got);
    if (r == MYSUP_OK)
      return HA_ERR_KEY_NOT_FOUND;
    if (r != MYSUP_FOUND)
      return core_failed("reading a row");
    return got == table->s->reclength ? 0 : HA_ERR_CRASHED;
  }

  int reset() override
  {
    m_place= NOWHERE;
    m_promise= 0;
    return 0;
  }

  /* -- loading --------------------------------------------------------- */

  int write_row(const uchar *buf) override
  {
    uchar row_key[KEY_ROOM];
    const size_t key_length= key_of_row(m_pk, key(m_pk), buf, row_key);
    uchar entries[KEYS_TAKEN * (2 + KEY_ROOM)];
    size_t used= 0;
    for (uint i= 0; i < table->s->keys; i++)
    {
      if (i == m_pk)
        continue;
      size_t n= key_of_row(i, key(i), buf, entries + used + 2);
      int2store(entries + used, (uint16) n);
      used+= 2 + n;
    }
    int r= mysup_put(m_table, row_key, key_length, buf, table->s->reclength,
                     entries, used);
    if (r == MYSUP_DUPLICATE)
    {
      m_dup_key= m_pk;
      return HA_ERR_FOUND_DUPP_KEY;
    }
    if (r != MYSUP_OK)
      return core_failed("writing a row");
    m_wrote= true;
    /* A statement that writes a whole table, as the copy behind CREATE
       INDEX does, would otherwise stage all of it in memory and hand
       supdb one commit the size of the table, which it keeps as one
       partition. The engine does not transact, so nothing is promised
       that a commit on the way breaks. */
    if (++m_uncommitted >= COMMIT_EVERY)
    {
      m_uncommitted= 0;
      if (mysup_commit(m_table) != MYSUP_OK)
        return core_failed("committing");
      /* The statement's view of the table moves on with it, where no
         cursor of this handler stands on the old one: a view held keeps
         everything the writer replaces after it, and a statement that
         writes a table would keep the whole of that. */
      if (m_place == NOWHERE)
      {
        mysup_end(m_reader);
        mysup_begin(m_reader);
      }
    }
    return 0;
  }

  /* ANALYZE TABLE brings the store to rest and counts it. */
  int analyze(THD *, HA_CHECK_OPT *) override
  {
    uchar tags[KEYS_TAKEN];
    for (uint i= 0; i < table->s->keys; i++)
      tags[i]= tag_of(i);
    if (mysup_settle(m_table, tags, table->s->keys) != MYSUP_OK)
    {
      core_failed("settling the table's store");
      return HA_ADMIN_FAILED;
    }
    return HA_ADMIN_OK;
  }
};

handler *create_handler(handlerton *hton, TABLE_SHARE *share, MEM_ROOT *root)
{
  return new (root) ha_mysup(hton, share);
}

const char *supdb_commit;
unsigned int core_abi;

/* supdb's options the server can set, at its start: the core takes each
   by name, for the stores opened after. The first value of each is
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

struct st_mysql_sys_var *mysup_variables[]= {
  MYSQL_SYSVAR(read_advice),
  MYSQL_SYSVAR(zpages),
  MYSQL_SYSVAR(scan_prefetch),
  nullptr
};

/* supdb's counters, under the core's names: Mysup_z_reads and the rest.
   The list is the core's, read once at the plugin's start. */
enum { STATS_MOST= 64 };
uint64_t stat_values[STATS_MOST];
struct st_mysql_show_var stat_vars[STATS_MOST + 1];
mysql_mutex_t stat_lock;

int show_stats(THD *, struct st_mysql_show_var *var, void *,
               struct system_status_var *, enum enum_var_type)
{
  /* One reading at a time: the values are shown from where they are
     read into. A reading that fails shows the one before. */
  mysql_mutex_lock(&stat_lock);
  mysup_stats(stat_values, std::min<size_t>(mysup_stat_count(), STATS_MOST));
  mysql_mutex_unlock(&stat_lock);
  var->type= SHOW_ARRAY;
  var->value= (char *) stat_vars;
  return 0;
}

int mysup_init(void *p)
{
  core_abi= mysup_abi_version();
  if (core_abi != MYSUP_ABI_VERSION)
  {
    my_printf_error(ER_UNKNOWN_ERROR,
                    "MySup: the plugin speaks ABI %u and its core %u", MYF(0),
                    MYSUP_ABI_VERSION, core_abi);
    return 1;
  }
  supdb_commit= mysup_supdb_rev();
  if (mysup_option("read_advice", read_advice_names[read_advice]) != MYSUP_OK ||
      mysup_option("zpages", zpages_names[zpages]) != MYSUP_OK ||
      mysup_option("scan_prefetch", scan_prefetch_names[scan_prefetch]) !=
          MYSUP_OK)
  {
    char why[256];
    mysup_last_error(why, sizeof why);
    my_printf_error(ER_UNKNOWN_ERROR, "MySup: %s", MYF(0), why);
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
  handlerton *hton= static_cast<handlerton *>(p);
  hton->create= create_handler;
  hton->flags= HTON_NO_FLAGS;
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
