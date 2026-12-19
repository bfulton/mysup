/* The line between MySup's two halves.

   On the server's side of it, C++: the handler, the plugin's registration,
   everything that touches a MySQL object. On the other, Rust: supdb and
   what is built on it. Only bytes cross: no MySQL type, no Rust type. No
   Rust panic crosses: one is caught and answered as MYSUP_ERR.

   A call answers MYSUP_ERR, a negative number, where it failed, and
   mysup_last_error then has the reason, for the calling thread. What a
   call answers otherwise is said with it.

   What the core knows of a table is keys and values. A key is a tag byte
   and then bytes that sort as the key's columns do: tag t+1 is the table's
   index number t. Under a primary key's bytes is the row. Under a
   secondary index's key are the keys of the rows that have it, one value
   each, tag and all. What the bytes of a key or of a row mean is the
   plugin's business. */
#ifndef MYSUP_CORE_H
#define MYSUP_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MYSUP_ERR (-1)
#define MYSUP_OK 0
#define MYSUP_FOUND 1
#define MYSUP_DUPLICATE 2

/* Changes whenever anything below changes its meaning. The plugin refuses
   to start against a core of another version. */
#define MYSUP_ABI_VERSION 4u
uint32_t mysup_abi_version(void);

/* The commit of supdb the core was built on: static, NUL-terminated. */
const char *mysup_supdb_rev(void);

/* The calling thread's last error, copied into buf, NUL-terminated and
   cut to fit. Answers the message's whole length. */
size_t mysup_last_error(char *buf, size_t cap);

/* -- settings and counters ---------------------------------------------

   An option of supdb's, for every store opened from now on: an error for
   a name or a value not listed here.

     read_advice  adaptive, random, normal, prefetch   (supdb's ReadAdvice)
     zpages       auto, off, always                    (supdb's ZPages)

   Until it is set, an option is supdb's default: the first of its list. */
int mysup_option(const char *name, const char *value);

/* What supdb counts about its compact form and the reads around it,
   summed over the tables open now. mysup_stat_name answers counter i's
   name, static and NUL-terminated, and null past the last;
   mysup_stats fills the first n. The names are supdb's own. */
size_t mysup_stat_count(void);
const char *mysup_stat_name(size_t i);
int mysup_stats(uint64_t *out, size_t n);

/* -- tables ------------------------------------------------------------

   A table is one supdb store, a directory, holding its rows and every
   index on them. An open table is shared by everyone who opens the same
   directory, and closes with the last of them. */
typedef struct mysup_table mysup_table;

int mysup_table_create(const char *dir, size_t dir_len);
int mysup_table_open(const char *dir, size_t dir_len, mysup_table **out);
void mysup_table_close(mysup_table *table);
/* Both refused while the table is open. To drop a directory that is not
   there is not an error. */
int mysup_table_drop(const char *dir, size_t dir_len);
int mysup_table_rename(const char *from, size_t from_len, const char *to,
                       size_t to_len);

/* -- writing: enough to load a table, and no more ----------------------

   Not transactional and not durable at a commit: what is put is read by
   others from the next mysup_commit, and is on the device from the next
   mysup_settle or the table's close. */

/* Put a row under its key, and its key under each of its index keys.
   index_keys is those keys one after another, each behind its length as
   two bytes, low byte first. MYSUP_DUPLICATE where the row's key holds a
   row already, and nothing is put. */
int mysup_put(mysup_table *table, const uint8_t *key, size_t key_len,
              const uint8_t *row, size_t row_len, const uint8_t *index_keys,
              size_t index_keys_len);
int mysup_commit(mysup_table *table);

/* Bring the store to rest, everything sealed and merged, and count what
   it holds: for each of the n tags, its keys and its values. */
int mysup_settle(mysup_table *table, const uint8_t *tags, size_t n);
/* The keys and the values under a tag. Values are counted as they are
   put, so under the tag of a table's rows both are its rows, always. The
   keys of an index's tag are as of the last settle, and zero before the
   first. The counts are kept in the store. */
int mysup_counts(mysup_table *table, uint8_t tag, uint64_t *keys,
                 uint64_t *values);

/* -- reading -----------------------------------------------------------

   A reader belongs to one thread at a time. It reads what is committed,
   and between mysup_begin and mysup_end one state of the store. */
typedef struct mysup_reader mysup_reader;

int mysup_reader_open(mysup_table *table, mysup_reader **out);
void mysup_reader_close(mysup_reader *reader);
void mysup_begin(mysup_reader *reader);
void mysup_end(mysup_reader *reader);

/* The first value under a key, copied to out: MYSUP_FOUND and its length,
   or MYSUP_OK where the key holds none. A value longer than cap is an
   error. */
int mysup_get(mysup_reader *reader, const uint8_t *key, size_t key_len,
              uint8_t *out, size_t cap, size_t *out_len);
/* How many values a key holds. */
int mysup_count(mysup_reader *reader, const uint8_t *key, size_t key_len,
                uint64_t *count);

/* A reader has one cursor. mysup_seek puts it before the first entry
   whose key is at or above `from` and has from's tag; mysup_seek_key
   before the entries of one key and no other. max_keys, where it is not
   zero, is a promise that the scan wants no more than that many keys: it
   is read in one piece, and the cursor ends after them. */
int mysup_seek(mysup_reader *reader, const uint8_t *from, size_t from_len,
               uint64_t max_keys);
int mysup_seek_key(mysup_reader *reader, const uint8_t *key, size_t key_len);
/* The next entry: MYSUP_FOUND with its key and value lent until the next
   mysup_next or seek of this reader, or MYSUP_OK at the end. A key's values
   come in the order they were put. */
int mysup_next(mysup_reader *reader, const uint8_t **key, size_t *key_len,
               const uint8_t **value, size_t *value_len);

#ifdef __cplusplus
}
#endif

#endif
