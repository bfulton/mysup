# Roadmap

What is left to do. The milestones and why they stand in this order are in
[`docs/brief.md`](docs/brief.md#milestones); what is built is in the README.

## Milestones

- **M4.** Prepared transactions, the binary log's two phases, online schema
  changes, and statistics kept for the optimizer.
- **M5.** The full benchmark and the post.

## MySup

Neither is begun, and M5 does not need them. In the order of what they are worth:

1. **The binary log inside MySup's store** (`binlog_storage_engine=mysup`). With the
   log in files of the server's each commit is synced twice, once by the engine
   and once by the server, and at four clients that is most of what a transaction waits
   for ([`docs/m4.md`](docs/m4.md#writes-with-the-log-on)). MariaDB 12.3 lets an
   engine keep the log, and InnoDB does.
   - It is some thirty calls of the server's: writing events, reading them for
     replicas, savepoints, purge, GTID state.
   - Done when a transaction with the log on takes one sync, and the crash and replica
     tests of M4 pass with it.
2. **More schema changes with writes going on.** Four kinds still copy the table and
   hold writes up until it is copied: another primary key, a column that may be NULL no
   more, a new CHECK, and `FORCE`. InnoDB lets others write in all but the CHECK. The
   server's own online copy is not the way: it loses changes
   ([`docs/m4.md`](docs/m4.md#a-copy-and-why-not-the-servers-online-one)).

## supdb

MySup is built on a branch of supdb, `claude/reads-past-memory`, that is not in
supdb's main yet. It goes after supdb's pull request #167: main merged in,
supdb's performance gates run again, then a pull request of its own.

Three improvements to supdb came up while MySup was built. None is begun, and none
holds up M4. Each has to be on by default and faster for supdb's users at large, with
no option that only MySup would set. In the order to take them:

1. **Read a range in one go.** `scan_range` and `scan_prefix` are told where a
   range ends and not how many keys that is, so they walk 16 keys, then 32, 64 and
   up to 1,024 at a time, and each piece asks the disk for its own pages.
   - Seen: a range of a hundred rows cost three walks and 2.3 disk reads, and one of
     each when asked for by count. Past memory at four clients that took MySup from 8%
     behind InnoDB to 30% ahead ([`docs/m3.md`](docs/m3.md#the-write-buffer)).
   - To try: a piece that goes on with what the one before it asked for, or the end's
     place looked up first and everything asked for at once. The second costs a short
     range one more look into the index.
   - MySup gains little: it asks by count already.
   - Done when a range past memory is read as fast as a scan of as many keys, and a
     short one no slower than now. On supdb's roadmap, in the branch, as "A range's asks".
2. **Give memory back after a file is written.** Each file is written on a new
   thread, which holds the file's blocks until its keys are written. glibc then
   keeps what was freed, in an arena that the next such thread does not use.
   - Seen: under 512 MiB the kernel killed a server whose arenas held 252 MiB, 197
     of them free. MySup gets round it by taking blocks from 64 KiB on from the system
     ([`docs/m3.md`](docs/m3.md#memory)).
   - First: show it in supdb alone, which nobody has.
   - To try: threads that stay, or buffers that are used again.
   - Done when a store that writes for ten minutes holds no more freed memory at the
     end than after the first files, and MySup needs no allocator of its own for it.
     Not on supdb's roadmap yet.
3. **A cache of decoded blocks that finds its size.** Each reader keeps up to
   8 MiB of blocks decoded, less where many share a memory limit.
   - Seen, in supdb's own benchmark, 1 MiB against 8: 1.06 to 1.55 times the speed in
     the six scrambled mixes at ten million keys under 1 GiB, 1.10 to 1.19 times in
     reads in memory with the compressed form forced, and 0.55 to 0.79 times where
     reads come back to the same 2 to 6 MiB. The mixes were noisy: two of the six were
     ahead in all ten rounds.
   - A smaller fixed size is therefore out. A reader has to find out what its own reads
     are faster with.
   - Not measured: what it does for MySup.
   - Done when a reader takes the size its reads are faster at, and none reads slower.
     On supdb's roadmap, in the branch, as "A memo of the size its handle's reads want".
