# Roadmap

What is left to do. The milestones and why they stand in this order are in
[`docs/brief.md`](docs/brief.md#milestones); what is built is in the README.

## Milestones

- **M4.** Prepared transactions, the binary log, in the server's files or in MySup's own
  store, schema changes with writes going on, and statistics kept for the optimizer. All of
  it is built ([`docs/m4.md`](docs/m4.md), [`docs/binlog.md`](docs/binlog.md)); the last
  measurements are being taken.
- **M5.** The full benchmark and the post.

## MySup

Not begun, and M5 does not need it:

- **More schema changes with writes going on.** Five kinds still copy the table and
  hold writes up until it is copied: another primary key, a column that may be NULL no
  more, another type that is not a wider one of the same kind, a new CHECK, and `FORCE`.
  InnoDB lets others write in all but the CHECK. The
  server's own online copy is not the way: it loses changes
  ([`docs/m4.md`](docs/m4.md#a-copy-and-why-not-the-servers-online-one)).

## supdb

MySup is built on a branch of supdb, `claude/reads-past-memory`, which is not in
supdb's main yet. Main is merged into it, with what was pull request #167. The branch
brings:

- **Reads that ask the disk for what a scan will need**, by how often its reads miss.
- **Small files merged with each other first.** Four small files over a range of keys had
  the range's table file written again, however little they held. Now they are merged with
  each other until they are a quarter of it. supdb's own bursts of writes past memory are
  1.3 to 2.5 times as fast where they write all of the keys or a tenth, and as fast as
  before where they write a hundredth. Its other timings are the same with it and
  without. Why MySup needs it is in
  [`docs/binlog.md`](docs/binlog.md#why-the-log-costs-more-past-memory).

Before a pull request: supdb's count of instructions for an encrypted store, its gates
that time the branch and main by turns, and the owner's word.

Four improvements to supdb came up while MySup was built. None is begun, and none
holds up M4. Each has to be on by default and faster for supdb's users at large, with
no option that only MySup would set. In the order to take them:

1. **One small scan must not hold back the compact form.** A store larger than memory is
   read fastest in a compact form, which supdb makes ahead, as each file lands. It stops
   making it from the first scan on until two stores' worth of writes have gone by, however
   little that scan read.
   - Seen: MySup's counting thread looks at 256 rows each time a table has doubled, to know
     how long its rows are. 16 million rows loaded under 1 GiB with that thread: no compact
     file at the end. Without it: 52, all of them, and the load took as long (158 s, 163
     with it). Reads then pay for the form instead, which took one client's
     `oltp_read_only` 173 s, and one client that reads single rows more than ten minutes
     ([`docs/m4.md`](docs/m4.md#the-read-tests-again)).
   - To try: scans hold the builds back by what they have read, so that one over the whole
     store counts as today and a look at 256 rows for nothing. supdb counts the blocks its
     scans walk already.
   - Done when a load with a few small scans in it ends in the compact form, and supdb's
     stores that are scanned and never read by key build no more files ahead than now.
     Not on supdb's roadmap yet.
2. **Read a range in one go.** `scan_range` and `scan_prefix` are told where a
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
3. **Give memory back after a file is written.** Each file is written on a new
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
4. **A cache of decoded blocks that finds its size.** Each reader keeps up to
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
