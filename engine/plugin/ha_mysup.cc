/* MySup: a MariaDB storage engine built on supdb.

   This file is the server's side of the line drawn in mysup_core.h: the
   handler class, the plugin's registration, and nothing that could live
   on the other side. It is the skeleton. A table is created, opened,
   scanned and dropped, and holds no rows: every scan ends at once. */

#define MYSQL_SERVER 1
#include <my_global.h>
#include <mysql/plugin.h>
#include <mysqld_error.h>
#include "handler.h"
#include "table.h"

#include "mysup_core.h"

namespace {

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

class ha_mysup final : public handler
{
  mysup_table *m_table= nullptr;

public:
  ha_mysup(handlerton *hton, TABLE_SHARE *share) : handler(hton, share) {}

  Table_flags table_flags() const override
  {
    return HA_NO_TRANSACTIONS | HA_NO_AUTO_INCREMENT | HA_NO_BLOBS;
  }
  ulong index_flags(uint, uint, bool) const override { return 0; }

  int create(const char *name, TABLE *, HA_CREATE_INFO *) override
  {
    Store_dir dir(name);
    return mysup_table_create(dir.path, dir.length) == MYSUP_OK
               ? 0 : core_failed("creating the table's store");
  }

  int open(const char *name, int, uint) override
  {
    Store_dir dir(name);
    return mysup_table_open(dir.path, dir.length, &m_table) == MYSUP_OK
               ? 0 : core_failed("opening the table's store");
  }

  int close() override
  {
    mysup_table_close(m_table);
    m_table= nullptr;
    return 0;
  }

  int delete_table(const char *name) override
  {
    Store_dir dir(name);
    return mysup_table_drop(dir.path, dir.length) == MYSUP_OK
               ? 0 : core_failed("dropping the table's store");
  }

  /* Not yet: the default would rename files by extension, find none, and
     call that success with the store left under its old name. */
  int rename_table(const char *, const char *) override
  {
    return HA_ERR_WRONG_COMMAND;
  }

  int rnd_init(bool) override { return 0; }
  int rnd_next(uchar *) override { return HA_ERR_END_OF_FILE; }
  int rnd_pos(uchar *, uchar *) override { return HA_ERR_WRONG_COMMAND; }
  void position(const uchar *) override {}

  int info(uint) override
  {
    stats.records= 0;
    return 0;
  }

  /* No table locks of the server's: the engine will answer for its own
     consistency. */
  THR_LOCK_DATA **store_lock(THD *, THR_LOCK_DATA **to,
                             enum thr_lock_type) override
  {
    return to;
  }
};

handler *create_handler(handlerton *hton, TABLE_SHARE *share, MEM_ROOT *root)
{
  return new (root) ha_mysup(hton, share);
}

const char *supdb_commit;
unsigned int core_abi;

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
  handlerton *hton= static_cast<handlerton *>(p);
  hton->create= create_handler;
  hton->flags= HTON_NO_FLAGS;
  return 0;
}

struct st_mysql_show_var status[]= {
  {"Mysup_supdb_commit", (char *) &supdb_commit, SHOW_CHAR_PTR},
  {"Mysup_core_abi", (char *) &core_abi, SHOW_UINT},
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
  nullptr,
  PLUGIN_HEX_VERSION,
  status,
  nullptr,
  PLUGIN_VERSION,
  MariaDB_PLUGIN_MATURITY_EXPERIMENTAL
}
maria_declare_plugin_end;
