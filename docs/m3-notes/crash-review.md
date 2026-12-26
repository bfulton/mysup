attack-crash 26699
### [blocker] row-count-zero — A row count of 0 makes UPDATE and DELETE answer OK without touching the engine, so the counts are not only "for the optimizer"
- **scenario**: (a) CREATE TABLE t; BEGIN; INSERT 3 rows; DELETE FROM t (or UPDATE t). Counts move only at commit, so info() says 0 and the server answers "0 rows" without calling the engine. After COMMIT the 3 rows are there.
(b) One commit fills a table and nobody writes to the store after it. The server is killed hours later. Counts are written "with a commit at most once a second", and no later commit came, so the count was never written. After the start it is 0, and every UPDATE and DELETE of the committed rows silently does nothing until somebody inserts. CREATE INDEX and ALTER are exposed the same way, since their copy ends in one commit.
- **evidence**: Server: sql/sql_update.cc:522 and sql/sql_delete.cc:648 test stat_records() == 0 and call set_impossible_where(); also sql/opt_range.cc:14752.

Run on the 12.3.4 debug server with a small engine that reports the design's count (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/dic/orphan.py zero):
- In one transaction, 'insert (1),(2),(3); delete from t; update t' gave row_count() 0 and 0; after COMMIT count(*) was 3. The engine was asked for one scan, the final count(*).
- With 3 committed rows and a count of 0, UPDATE and DELETE ... WHERE a>0 both gave 0, and EXPLAIN UPDATE said 'Impossible WHERE'.

Run on a copy of the core now being written, taken at 16:25 (.../crash/core/src/bin/count.rs): one commit of 1,000 rows, killed 3 s later, count after the start 0.

InnoDB (ha_innodb.cc:15251-15262) and MyRocks (ha_rocksdb.cc:11054-11057) add 1 for exactly this reason. Today's ha_mysup.cc:416-425 does not.
- **change**: info() must never report 0 rows unless HA_STATUS_TIME or HA_STATUS_OPEN is asked for, and must add the asking transaction's own change (rows() in trans.rs already adds it).

Replace "After a crash they can be a second old". As written, the count can be as old as the last commit that happened to carry one. Also write counts when a second passes with no commit (the purge's thread can do it), in the commit of END_COPY, and at a clean close.

Make both scenarios tests.

### [blocker] full-disk-stops-server — A full disk, or a single "too many open files", stops the whole server; after a DROP TABLE to make room it dies again at every start
- **scenario**: 1. The disk fills; a CREATE INDEX is the likely way (docs/m1.md:485-496 met it).
2. A background seal gets ENOSPC. supdb then answers every later commit `Kept`. By the design ("supdb takes no more commits until it is reopened ... the server is stopped") the server dies, and InnoDB's tables go down with it.
3. It starts again and reads work. The DBA drops a table to make room. DROP is answered OK, the purge's tombstones need room, the next seal fails and the server dies.
4. The purge "goes on after a restart", so each start dies again until somebody makes room outside the server.
One EMFILE while a seal creates its file leads to step 2 as well.
- **evidence**: store.rs:478-481 in the core under way does what the design says. Run of a copy of it on a 574 MiB ext4 (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/core/src/bin/fullcore.rs):
- Filling: 'THE SERVER DIES: ... a seal failed to make its segments durable: No space left on device'.
- Three starts with almost no writes stayed up. DROP TABLE of a 173 MiB table answered OK and the server died; the next 5 of 5 starts died too.
- With 62 MiB more room the purge got through.

.../crash/lab/src/bin/fail.rs: one EMFILE at one seal's create() gave `Kept` for all 285 later commits. A restart found exactly the 35 answered ones, so nothing on the device was in doubt. supdb says the same: docs/rust.md:330-336 and ROADMAP.md:562-567.

"Tried once more" is too few: two owed `Io` in a row were seen while a merge held the room. Shutdown gave up at the first owed error with 238 MiB free (store.rs:504).

InnoDB answers 1114, undoes the statement and lives (ha_innodb.cc:2155-2156).
- **change**: State that `Kept` is not only a failed sync. A refused seal or manifest slot gives it too, and then nothing of the present group was written.

1. On `Kept` the leader closes the store and opens it again in place while the queue stands. Tested in .../crash/lab/src/bin/again.rs: every answered commit is there, it takes new ones, and held views still read their state. Handles on the newest state do NOT follow, so give the store an epoch and have every transaction remake them.
2. Put the group's number under a key in every batch. After the reopen that key says whether the group is there, and it is answered accordingly.
3. If room is refused again, set a "full" flag that write_row and update_row answer with HA_ERR_RECORD_FILE_FULL (1114). Reads go on and the leader tries again later. Stop the server only for EIO or a failed reopen.
4. Refuse growth below a reserve of free space (or keep a reserve file), and let DROP through. The purge must wait while the disk is full and never stop the server.
5. Give close and DDL the same retries as a group.

supdb's ROADMAP item (a refused seal stays queued and is tried again) would remove most of this. Make it a prerequisite and widen it to ENOSPC.

### [major] start-without-the-store — A start at which the plugin cannot open the store throws the server's DDL log away; a table caught in an ALTER or RENAME is then gone under its name
- **scenario**: 1. The server crashes in ALTER TABLE t after t was renamed to #sql-backup-... (or in the middle of a RENAME).
2. At the next start the store cannot be opened: locked by a process still ending, too many open files, a damaged file, or the plugin missing. The init returns an error, the server goes on without the engine, every DDL log entry fails, and the log is replaced by an empty one.
3. At the next good start there is nothing left to repair. t does not exist and SHOW TABLES is empty.
- **evidence**: sql/ddl_log.cc: ddl_log_execute_recovery() continues after a failed entry, then always calls create_ddl_log() (2867-2872).

Run (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/dic/force.py, lost.py), crash at ddl_log_alter_after_rename_to_backup, then one failed engine start, then a good one:
- Init returns an error: 'DDL_LOG: Got error 1286', and later 'ERROR 1146 Table d.t doesn't exist'.
- With --dic=FORCE the result is the same. An orderly abort calls ddl_log_release() (sql/mysqld.cc:2092, sql/ddl_log.cc:2907-2926), which deletes ddl_recovery.log before it was ever run.
- With _exit(1) inside the init the log stays, and the next start repaired the ALTER with its 3 rows.

A user can get out by hand: RENAME TABLE d.`#mysql50##sql-backup-29f1-6` TO d.t worked.
- **change**: Where #mysup/ exists and cannot be opened, the plugin logs why and ends the process on the spot (_exit or abort). It must not return an error, and FORCE does not help.

Say the same of "the server is stopped with a message": on the spot, never an orderly shutdown, which would delete the DDL log in the middle of somebody's ALTER.

Document the RENAME that gets a caught table back.

### [major] dropped-space-stays — The space of a dropped table does not come back "as supdb merges"
- **scenario**: DROP, TRUNCATE, and every ALTER and CREATE INDEX leave a whole table under dropped ids. The purge deletes in key order, which lays one piece of tombstones over each partition. supdb merges a range only when 4 pieces lie over it, and nobody ever writes under a dropped id again, since ids are never reused. So rows and tombstones stay until something flushes the whole store.
- **evidence**: supdb docs/design.md:254-255 (l0_trigger = 4) and docs/rust.md:248-250 ("after the last deletes, `flush` gives their space back").

Measured with supdb's defaults (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/lab/src/bin/purge.rs), store size:
- loaded: 312 MiB
- all 1,000,000 keys of the table purged: 340 MiB
- after 2,000 commits elsewhere: 340 MiB
- after 200,000 random updates of another table: 285 MiB
- after `flush`: 112 MiB

On the copied core: a 562 MiB store, a 173 MiB table dropped and purged, then 582 MiB, and 523 MiB after the next start.
- **change**: Ask supdb for a range delete that drops the partitions wholly inside the range from the manifest and rewrites only the two at its ends. Its ROADMAP.md:878 lists "range deletes without a tombstone a key" as not built. DROP would then be one commit with no purge of millions of keys, and it would work on a full disk.

Until then, end the purge of an id with a merge of that range, done outside the queue. supdb has no call for that today either. Replace the sentence in the design with what really happens.

Test the directory's size after DROP, TRUNCATE and three ALTERs in a row.

### [major] copy-reads-through-a-view — ALTER TABLE reads its source through a view of the very store it writes to, and the view keeps everything the copy makes
- **scenario**: With one store for all tables, the scan of the old table holds a view for the length of the copy. supdb keeps every state retired after a view was taken, so each sealed write table, piece and partition the copy itself makes and replaces stays, in memory and in files already unlinked. On a large table that ends in the OOM killer or a full disk.
- **evidence**: Measured (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/lab/src/bin/copy.rs): 3,000,000 rows, a table of 830 MiB, 10,000 rows a commit.
- View held for the copy: 4,767 MiB of anonymous memory, 1,938 MiB in the directory, and 1,241 MiB in removed files still held.
- View taken anew at each commit: 491 MiB, 1,708 MiB and 0.

supdb ROADMAP.md:148-156: "a pin holds every state retired after it". docs/m1.md:485-496: a 16M-row CREATE INDEX ran a disk with 10.9 GB free out of space this way, when source and target were still two stores.
- **change**: Say in "A copy" that for ALTER the view is let go and taken anew at each 10,000-row commit, between two pages of the scan. That is safe because the source is under MDL_SHARED_NO_WRITE (sql/sql_table.cc:11961). commit_part(renew) in the trans.rs under way is that; the page does not mention it.

CREATE TABLE ... SELECT is different: its source may change, so the view must stay. Bound it or list its cost. The cure is in supdb: free what was both made and retired after the oldest view.

Test the peak memory of an ALTER.

### [major] optimize-in-the-queue — OPTIMIZE TABLE of one table stops every commit on every MySup table until the whole store is at rest
- **scenario**: 1. OPTIMIZE TABLE small runs flush and settle as a job of the queue. A flush rewrites every partition that new writes fell in; with scattered updates that is the whole store, all tables.
2. Meanwhile every COMMIT waits in the queue and keeps its row locks.
3. Whoever wants one of those rows gets 1205 after 50 s. mariadb-check --optimize does this once a table.
- **evidence**: The design: "Only the leader touches supdb's writer. Everything else that writes (DDL, the purge, a table's settle) goes through the same queue", and "OPTIMIZE TABLE brings the store to rest". supdb docs/rust.md:146-151: "a few writes scattered over the whole key range rewrite the whole store".

The core under way does it this way: store.rs:379 "Commits wait until it is there", and 507-511. The project's benchmark needed 30 s to 30 min to bring a store to rest (understand/writes-and-tests.md:377).
- **change**: OPTIMIZE must not be a job of the queue. Let the leader at most seal what is staged, which is one short job, with Options::partition_on_flush off. Let the merges run in supdb's background, and have OPTIMIZE wait outside the queue by polling, stoppable by KILL.

If supdb cannot do that yet, make bringing the store to rest an explicit administrative act that says it stops all writes, and have OPTIMIZE TABLE answer with a note.

### [major] end-copy-without-begin — HA_EXTRA_END_COPY comes at the end of every INSERT ... SELECT, so "at END_COPY the rest is committed" would break ROLLBACK
- **scenario**: BEGIN; INSERT INTO t VALUES (7); INSERT INTO t SELECT a FROM o; ROLLBACK. The server sends END_COPY after the second statement with no BEGIN_COPY before it. An engine that does as the design is worded commits the open transaction there, and the ROLLBACK undoes nothing.
- **evidence**: sql/sql_insert.cc:4657 sends END_COPY and :4815 sends ABORT_COPY for plain INSERT ... SELECT.

Run on the debug server (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/dic/orphan.py endcopy): the call log shows 'extra END_COPY ./d/u (no BEGIN before it)'. With an engine that commits at END_COPY as worded, 'insert values (7); insert ... select 1,2; rollback' left 7, 1 and 2. With a guard nothing was left. InnoDB has the guard (ha_innodb.cc:16376-16383).
- **change**: Write the rule: END_COPY commits, and ABORT_COPY throws away, only where the same handler had BEGIN_COPY or BEGIN_ALTER_IGNORE_COPY before. Otherwise both do nothing.

Add the statement above to the scripts run on InnoDB and MySup side by side.

### [major] temporary-tables — Temporary tables are not mentioned, and they do not fit the design
- **scenario**: (a) START TRANSACTION; SELECT ...; CREATE TEMPORARY TABLE x ENGINE=MySup AS SELECT ...; SELECT * FROM x. Creating a temporary table does not end the transaction, so its view is older than the commit that made x. By the rule under "Views and new tables" it gets 1412 for its own table.
(b) The server is killed while a temporary table is open. The server cleans its tmpdir and never tells the engine, so the dictionary entry and the rows stay in the store for ever.
(c) In a container the server is always process 1, and the name is made of process id, connection id and a counter. A later CREATE TEMPORARY TABLE can therefore meet the old entry.
- **evidence**: sql/sql_parse.cc:441-452: no implicit commit for temporary tables.

Run (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/dic/orphan.py temp): after kill -9 and a restart the dictionary still has '<tmpdir>/#sql-temptable-1-6-0' while the tmpdir is empty.

Today's plugin on the release server loses the rows silently: create temporary table ... engine=mysup, insert 2 rows, select count(*) gives 0; the same on a base table gives 2.

Case (a) follows from the design's text and from seen_by_view() in the trans.rs under way; I did not run it.
- **change**: Set HTON_TEMPORARY_NOT_SUPPORTED, as MyRocks does (storage/rocksdb/ha_rocksdb.cc:5345). The server then refuses the CREATE with a clear error (sql/sql_table.cc:13684-13690), and refuses MySup as default_tmp_storage_engine (sql/sys_vars.cc:818).

List it as a difference from InnoDB, with a test.

### [major] dictionary-answers — What the engine must answer when a dictionary entry is, or is not, there is not written down, and today's answer to DROP is wrong
- **scenario**: (a) Today, with the plugin loaded, DROP TABLE of any table that does not exist answers OK.
(b) For an InnoDB table that lost its .frm the server asks each engine in turn. MySup says "done" first, InnoDB is never asked, and the next CREATE fails.
(c) An entry without a .frm (lost file, partly copied datadir) makes CREATE TABLE, CREATE OR REPLACE and CREATE IF NOT EXISTS fail for ever.
(d) DROP DATABASE does not remove such an entry unless the engine implements drop_database, so a new database of that name inherits the problem.
(e) The DDL log's recovery calls rename blindly: source not there, target there.
- **evidence**: Release server 12.3.4 with today's ha_mysup.so: 'drop table d.nosuch' gave no error (1051 is right). After an InnoDB table's .frm was removed, 'drop table d.i' said OK and 'create table d.i' then said 1050. Causes: engine/core/src/lib.rs:220-230 maps NotFound to Ok; ha_delete_table_force() stops at the first engine that says OK (sql/handler.cc:6273-6299).

Entry without a .frm (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/dic/orphan.py orphan): the three CREATE forms gave 1005 errno 156, DROP TABLE t cured it, and DROP DATABASE left the entry in the dictionary.

ALTER's recovery called 'rename #sql-alter-... -> ./d/t' with no source while ./d/t was already the new table.
- **change**: Add these answers to "Tables: create, drop, copy":
- drop with no entry: ENOENT (or HA_ERR_NO_SUCH_TABLE), never 0
- rename with no source entry: an error and no change, also where the target exists
- rename onto an existing entry: refuse
- create over an entry: refuse, except for TRUNCATE (HTON_CAN_RECREATE), and log that DROP TABLE is the way out
- hton->drop_database: drop every entry under the path in one commit
- signal_ddl_recovery_done: log every entry that has no .frm

store.rs under way already has Exists and Absent; the plugin must map them this way.

### [major] test-plan-gaps — The test plan would have found none of the above
- **scenario**: The plan has power cuts under the core, kill -9 under a workload, a model, scripts, and MariaDB's suite. Nothing crashes inside a DDL statement, makes a call fail (ENOSPC, EMFILE, EIO), looks at disk space after DROP or at memory during ALTER, or starts the server once without the store. kill -9 also cannot see a missing sync, because the page cache survives the process.
- **evidence**: docs/m3.md "How it will be tested", items 1-8.

All of this proved cheap to do. supdb's cutfs works from a crate outside supdb, in a binary of its own, with small seal_bytes and partition_bytes. It ran on a copy of the core with its real queue, threads and purge (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/core/src/bin/ddlcut.rs, threads.rs), and its fault() found the `Kept` cases. .../crash/dic/crash.py drove 86 crash points of the server's own debug_crash_here through nine kinds of DDL.

MariaDB's mysql-test/suite/atomic takes the engine as a parameter; alter_table_rocksdb.test is five lines.
- **change**: Add:
1. cutfs under a history of DDL, commits and the purge. Check that no key exists that nobody will purge, and that no index id or commit number is used twice.
2. cutfs faults: a log write, the log's sync, a seal's create and write, and a manifest slot, each with ENOSPC, EIO and EMFILE.
3. suite/atomic with $engines='mysup', and after every restart the dictionary compared with the .frm files.
4. A small loop-mounted disk filled up, a DROP TABLE on it, and restarts.
5. The directory's size after DROP and three ALTERs; peak memory in ALTER.
6. A start with the store locked between a crash in ALTER and the good start.
7. UPDATE and DELETE after a kill, on a table filled by one commit.

### [minor] commit-memory — A transaction at the memory limit takes 2.2 times the limit at COMMIT
- **scenario**: Difference 6 says a transaction's changes are held in memory up to 1 GiB. At COMMIT the buffer stands while supdb has the same bytes staged, in its log write and in its write table. A transaction just under the default limit therefore needs about 2.2 GiB, and nothing bounds the sum over connections. An OOM kill takes the whole server.
- **evidence**: /tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/core/src/bin/big.rs on the copied core, rows of 190 bytes with one index, anonymous memory above the start:
- limit 128 MiB: 143 MiB before COMMIT, 288 at worst during it
- limit 256 MiB: 280, then 565
- limit 512 MiB: 560, then 1,128
- **change**: State the factor in difference 6 and in the variable's help text, and choose the default with it in mind. Consider one limit over all open transactions.

### [minor] m2-directories — A table left from M2 makes DROP DATABASE fail
- **scenario**: After the upgrade t.frm and the directory t.supdb/ are still there. SELECT says 1932. DROP TABLE t succeeds and removes the .frm, but not the directory. DROP DATABASE then fails, because the server cannot remove a directory that is not empty, and nothing in SQL can remove it.
- **evidence**: Run on the debug server (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/dic/orphan.py m2): 'drop table d.t' OK, t.supdb left, then 'drop database d' gave ERROR 1010 (can't rmdir './d', errno 39 "Directory not empty").
- **change**: When the engine is asked to drop a name that has no entry, it removes <path>.supdb if there is one and answers that the drop was done. One line on it in the notes for whoever comes from M2.

## held
[
 "\"One write to the log, one sync, and only then can readers see it\" is right for a batch of puts, appends, deletes and folds of several transactions, across seals, log rotations and merges. Read in supdb src/db/write.rs:2116-2291. Run with a power cut before every step: 1,698 cuts, 0 bad. The control without the log's fdatasync was bad in 121 of 132 cuts (/tmp/claude-0/-home-user-mysup/88d83d9f-e0a7-5d63-ae67-c9f94fb6f963/scratchpad/m3/design-review/crash/lab/src/bin/cut.rs). Nothing was applied twice, in part or out of order.",
 "An ordinary error (Io) leaves nothing of the group in the store and nothing staged. Retrying it, and giving its number to a later group after it failed for good, are both safe. The log's write was made to fail once or twice, with none, part or all of it already on the file, then cut at every step: 5,213 cuts, 0 bad (.../crash/lab/src/bin/logfail.rs; supdb src/db/wal.rs, put_back).",
 "After a failed sync of the log, the commit that met it is itself answered `Kept`, no reader ever sees the group, and the next start reads the files from the device and not the page cache (supdb src/db/write.rs:641-664). In .../crash/lab/src/bin/fail.rs the restart had exactly the answered commits. Nothing answered \"committed\" is missing, and the group in doubt gets no answer.",
 "The rule for commit numbers is right: the number set aside is written in the same batch as its first use, and the next start begins above it. No commit number and no index id was used twice in 578 power cuts over histories of CREATE, INSERT, UPDATE, DELETE, RENAME, DROP and TRUNCATE with the purge at work, on a copy of the core taken at 16:25 (.../crash/core/src/bin/ddlcut.rs).",
 "In the same 578 cuts every answered statement was there and the one in flight was whole or absent. No key was left that nobody would purge, every index agreed with its rows, and the purge finished its work after the restart.",
 "Commits through the real queue: four connections, each transaction one row in each of two tables. In 400 cuts with 33,415 answered transactions none was missing and none was there in part (.../crash/core/src/bin/threads.rs).",
 "One synced dictionary commit each for CREATE, DROP and RENAME is enough for the server's DDL log. At 86 crash points (CREATE, CREATE ... SELECT, both CREATE OR REPLACE forms, DROP, RENAME including a three-way swap, ALTER, ALTER with a rename, ALTER to and from InnoDB, DROP DATABASE) every table came out whole or gone, with no entry without a .frm and no .frm without an entry. This was with a stand-in engine that answers ENOENT for what is not there (.../crash/dic/crash.py).",
 "The store is opened before the server repairs its DDL: plugins start at sql/mysqld.cc:5554, the repair runs at 5970. The directory is hidden only when the plugin is loaded at the server's start (ignore_db_dirs_append returns early later, sql/sql_show.cc:793); my test engine, which did not register its directory, had it listed as #mysql50##dic.",
 "TRUNCATE as \"the table anew under new ids and the old ones dropped\" fits the server: with HTON_CAN_RECREATE the engine gets create() for a table that is still there, with no delete_table() before it (seen in the call log). One dictionary commit does both.",
 "The commit at END_COPY meets the server's rule that the rows are on the device before ALTER logs that the copy is done (sql/sql_table.cc:12278).",
 "The purge and readers do not meet: metadata locks keep every user of a table off until its DROP, new tables get new ids, and a crash in the purge only makes it start again.",
 "supdb's tests/cutfs/mod.rs can be used by MySup's core as the design says, in a test binary of its own and with seal_bytes and partition_bytes made small through the options.",
 "Creating the store survives a crash at any point, and a store made but not yet begun is taken as new (the store.rs under way checks for that). On a completely full disk the store still opened in a new process every time I tried."
]

## open
[
 "Reopening the store in place after a refused seal worked in a small program beside held views, but handles on the newest state stay on the old store. How the core swaps them under running transactions needs code and a test under threads.",
 "Where AUTO_INCREMENT's next value lives is not in the list of keys. Is it raised in the commit that uses it, and what does the server hand out after a crash or after the last rows were deleted? InnoDB keeps it across both.",
 "How long a start takes with a large store after a crash: supdb looks at every segment at open and the server serves nobody until then. I may not time anything, so this is unmeasured.",
 "supdb's docs/rust.md:335 says a merge that finds no room fails no commit, but a commit answered `Io ... compact finish: No space left on device` in one run, and the copied core logged such failures with some 200 MiB free. One of the two, text or code, is wrong.",
 "How much free space must be kept so that DROP and the purge always get through: 62 MiB of extra room was enough for a 173 MiB table on default options, while single commits still met ENOSPC with about 200 MiB free. Measure it as a function of the partition size and the merges in flight.",
 "Partitioned tables are not mentioned: one entry a partition, END_COPY sent to each of them, and the partition DDL's own log actions. suite/atomic/alter_partition would settle it.",
 "Whether every connection's handles and views are gone before the plugin closes the store at shutdown, and what a purge batch in flight does then.",
 "What the client and the binary log hold when commit() fails with 1180 while the binary log is on: the event may already be written. The design leaves this to M4; until then it should say so where it describes a failed group."
]