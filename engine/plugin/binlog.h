/* The server's binary log, kept in MySup's store: what ha_mysup.cc has of
   binlog.cc. The log is there where the server runs with
   binlog_storage_engine=mysup. */
#ifndef MYSUP_BINLOG_H
#define MYSUP_BINLOG_H

/* A transaction's name in the store: what the server knows it by. */
struct StoredName
{
  uchar bytes[2 + 8 + XIDDATASIZE];
  size_t length;

  explicit StoredName(const XID &xid)
  {
    const size_t data= xid.gtrid_length + xid.bqual_length;
    bytes[0]= (uchar) xid.gtrid_length;
    bytes[1]= (uchar) xid.bqual_length;
    int8store(bytes + 2, (longlong) xid.formatID);
    memcpy(bytes + 10, xid.data, data);
    length= 10 + data;
  }

  static void read(const uint8_t *from, size_t length, XID *xid)
  {
    DBUG_ASSERT(length == size_t(10) + from[0] + from[1]);
    xid->set((long) sint8korr(from + 2), (const char *) from + 10, from[0],
             (const char *) from + 10 + from[0], from[1]);
  }
};

namespace binlog {

/* Tell the server of all this. The store is open, and is not to be used any
   more after `end`. */
void begin(handlerton *hton, mysup_store *store);
void end();

/* The session's transaction commits, in the order of the server's log: with what
   the server has next for the log. */
void commit_ordered(THD *thd, mysup_trx *trx);

/* Whether the log is here, and this session writes to it, and it has of the
   transaction only that it is prepared. */
bool lacks(const StoredName &name);

/* The server has decided every transaction that it found prepared. */
void recovered();

/* As mysup_host has it. */
extern "C" void log_grew();

} // namespace binlog

#endif /* MYSUP_BINLOG_H */
