/* The line between MySup's two halves.

   On the server's side of it, C++: the handler, the plugin's registration,
   everything that touches a MySQL object. On the other, Rust: supdb and
   what is built on it. Only bytes cross: no MySQL type, no Rust type. A
   call answers MYSUP_OK or MYSUP_ERR, and after MYSUP_ERR
   mysup_last_error has the reason, for the calling thread. No Rust panic
   crosses: one is caught and answered as MYSUP_ERR.

   This is the skeleton's line. M1 grows it. */
#ifndef MYSUP_CORE_H
#define MYSUP_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MYSUP_OK 0
#define MYSUP_ERR (-1)

/* Changes whenever anything below changes its meaning. The plugin refuses
   to start against a core of another version. */
#define MYSUP_ABI_VERSION 1u
uint32_t mysup_abi_version(void);

/* The commit of supdb the core was built on: static, NUL-terminated. */
const char *mysup_supdb_rev(void);

/* A table is one supdb store, a directory, holding its rows and every
   index on them. An open table is shared by everyone who opens the same
   directory, and closes with the last of them. */
typedef struct mysup_table mysup_table;

int mysup_table_create(const char *dir, size_t dir_len);
int mysup_table_open(const char *dir, size_t dir_len, mysup_table **out);
void mysup_table_close(mysup_table *table);
/* Refused while the table is open. A directory that is not there is not
   an error. */
int mysup_table_drop(const char *dir, size_t dir_len);

/* The calling thread's last error, copied into buf, NUL-terminated and
   cut to fit. Answers the message's whole length. */
size_t mysup_last_error(char *buf, size_t cap);

#ifdef __cplusplus
}
#endif

#endif
