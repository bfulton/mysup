# Roadmap

What is left to do. The milestones and why they stand in this order are in
[`docs/brief.md`](docs/brief.md#milestones); what is built, M0 to M4, is in the README.

## Milestones

- **M5.** The full benchmark and the post. Begun 2026-12-31. What there was before is sysbench on
  one table, 30 seconds a run, on one kind of machine. Somebody who doubts it would ask for
  six more things, in the order to take them:

  1. **InnoDB set up as well as it can be, and MyRocks in the same runs.** The others are
     read against this one.
     - Now: InnoDB's best settings are found, and with them both engines are measured past
       memory ([`docs/m5.md`](docs/m5.md#past-memory-against-that-innodb)). MySup's leads at reads
       of single rows are gone, and three of its largest at writes are mostly the limit of this
       disk. At READ COMMITTED it is ahead in the same tests. In memory it is ahead at every
       read, and about level at the writes: 7% behind to 15% ahead, by turns. What it is behind
       by there and at inserts is
       [its log's way to the disk](docs/m5.md#why-inserts-are-behind); past memory inserts had
       one more cause, which is gone.
       READ COMMITTED gives the same there. With the binary log on and in the engines' own stores it
       is 13% behind to 13% ahead in memory ([there](docs/m5.md#with-the-binary-log)), and past it 12%
       behind at inserts to 70% ahead ([there](docs/m5.md#the-binary-log-past-memory)).
     - Back from a kill past memory, InnoDB with the large log it is best with answers after 16 s, and
       MySup after 5, at full speed a second later
       ([there](docs/m5.md#back-from-a-kill)).
     - Left, and running on 2027-01-02, past memory: MyRocks' writes, and InnoDB's and MySup's beside
       them once more, for passes by four clients in which neither the disk nor slower processors had
       a part.
     - **What both get has to be the same before any setting counts**: the machine and its
       processors, the memory, one sync before a commit is answered, the isolation level, what
       a crash may lose. Where that stands on 2027-01-01:
       - Memory: past memory both servers are held to 1 GiB. InnoDB's settings used at the most
         777 MiB of it until 2026-12-31, and MySup, which reads through the kernel's page cache,
         all of it. InnoDB's cache is as large as fits since, and it takes up to 1,007 MiB.
         In memory no limit was set; it is 3 GiB now, and neither comes near it.
       - Isolation: both run at REPEATABLE READ, but MySup takes no gap locks there, so InnoDB
         does more and promises more. Both run at READ COMMITTED as well, where InnoDB's searches
         take none either.
       - Damage on the disk: InnoDB checks a page each time it reads it from there. supdb
         checks once after it opens a file, and a page the disk returns wrong later is not
         caught. InnoDB's checks are 1% to 3% of its CPU in the read tests and 0.1% to 1.4%
         in the write tests, so they decide no result; the post has to say that they differ.
       - A commit is on the device before it is answered, in both, and InnoDB keeps its
         doublewrite buffer. That stays, whatever turning it off would gain.
       - A larger InnoDB log puts off writing pages. So a run has to go on until the log has
         filled, and how long each takes to start after a crash belongs beside it.
     - To do: tune the cache, the flushing and the size of the log for each condition, say what
       was tried, and take InnoDB's best. MyRocks compressed, as its users run it: the
       harness has it. It is there to compare with. The goal stays against InnoDB alone.
     - The harness writes down what each server was held to and what it used, and refuses a
       run where the first differs ([the terms](bench/README.md#the-same-terms)).
     - Done when every figure in the post is against that InnoDB.
  2. **The slowest answers beside the throughput.** The 99th percentile of every run is
     recorded, and nothing is said of it.
     - Now: in memory and without a log MySup's is 10% to 15% higher where four clients each write one
       row, and level or lower in the mixed tests, by turns
       ([`docs/m5.md`](docs/m5.md#in-memory-against-that-innodb)). Past memory it is lower in
       every write test and in all reads but the single row, where it is 3% to 5% higher, and in
       memory at four clients with both logs inside it is higher in three of the five write
       tests, by 36% to 62% ([`tables/m4-final.md`](docs/tables/m4-final.md)). Those two are three runs
       each, minutes apart.
     - To do: the rest by turns too, which the harness now shows; find what the waits are, and
       look at the worst seconds as well: supdb merges files while it is written to.
     - Done when each throughput in the post has its 99th percentile beside it, and a loss
       is explained or gone.
  3. **Hours, not seconds.** Merging, purging and a disk that slows down show late.
     - Now: ten minutes at the longest, with M3.
     - To do: writes and mixed tests for hours past memory, with the log on, drawn over time, with
       bytes on disk and bytes written.
     - Done when throughput has stopped falling for both engines, and the post says at what.
  4. **TPC-C.** Orders and payments over nine tables, with transactions of many statements and
     indexes of several columns: nearer to an application than sysbench's one table.
     - MySup has no foreign keys, so the tables go without them, for every engine.
     - Done when it runs in memory and past it, for InnoDB, MySup and MyRocks.
  5. **Keys that are not all as likely.** Every key is drawn evenly now, which few applications do:
     some rows are read and written far more than others.
     - To do: sysbench's own uneven draws first, which is one option. Then LinkBench, a social
       graph and what MyRocks was judged by, or its pattern if the program does not run on this
       server. MySup has no partitions, so neither do the tables.
     - Done when both conditions have been measured with a few rows taking most of the work.
  6. **Other machines.** What is ahead here could be this machine's doing.
     - Now: every figure is from rented Intel machines with 4 virtual CPUs, 16 GB and one kind of
       disk. Their neighbours make the speed halve and double within a run, which measuring by
       turns takes out of a comparison and not out of a figure.
     - To do: a machine of its own, where nobody else is; one with more CPUs, and with more
       than four clients; an ARM one, for which MySup has never been built; and a slower disk
       over the network beside a fast one inside. InnoDB is tuned anew on each.
     - Somebody has to provide them.
     - Done when the main tests have been run on each kind, and the post says where MySup is ahead
       and where it is not.

## MySup

Not begun, and M5 does not need it:

- **More schema changes with writes going on.** Five kinds still copy the table and
  hold writes up until it is copied: another primary key, a column that may be NULL no
  more, another type that is not a wider one of the same kind, a new CHECK, and `FORCE`.
  InnoDB lets others write in all but the CHECK. The
  server's own online copy is not the way: it loses changes
  ([`docs/m4.md`](docs/m4.md#a-copy-and-why-not-the-servers-online-one)).
- **Folds that readers ask for.** A commit looks at one in eight of the index runs it adds to, to
  see whether [a fold](docs/m3.md#keys-and-values) is due.
  - Seen, by turns in memory on 2027-01-01: rows inserted one by one, ten to a commit, take 8% to
    12% less of the server's CPU with no looks at all. But then nothing is folded, and a count
    over a run of 2,000 rows takes twice as long.
  - To try: a reader has the whole run in its hands. It could ask for the fold, and the next
    commit do it. Runs that nobody reads would then cost nothing.
  - Done when inserts gain that, and reads behind them are no slower than now.

## supdb

MySup is built on a branch of supdb, `claude/reads-past-memory`, which is not in
supdb's main yet. Main is merged into it, with what was pull request #167. The branch
brings:

- **Reads that ask the disk for what a scan will need**, by how often its reads miss.
- **Small files merged with each other first.** Four small files over a range of keys had
  the range's table file written again, however little they held. Now they are merged with
  each other until they are a quarter of it. supdb's own bursts of writes past memory are
  1.3 to 2.5 times as fast where they write all of the keys or a tenth, and as fast as
  before where they write a hundredth. Why MySup needs it is in
  [`docs/binlog.md`](docs/binlog.md#why-the-log-costs-more-past-memory).

The pull request waits for the review of supdb that is under way in another session (decided
2026-12-31). After it: merge main into the branch again, supdb's tests, its count of
instructions and its gate that times the branch and main at once on the result, and then
the owner's word. On 2026-12-31 the gate found short scans with a few inserts between them 7%
behind main (mix E, `supdb-ingest`, 300,000 keys): small files were merged with each
other in small stores too, where that saves little and leaves more files under each scan.
Since `fc41e2472` it is done only where the files are small for the store. That mix is now 7%
ahead, none of four such tests is slower, and the gains past memory are there as before.
Two of the four could not settle whether they are level. The tests are green. The count of
instructions and the whole gate have to run on it again.

Five improvements to supdb came up while MySup was built. None is begun, and none
holds up M5. Each has to be on by default and faster for supdb's users at large, with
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
5. **A log written past the page cache.** supdb writes its log into the cache, and the sync then
   sends the page to the disk.
   - Seen, on the disk alone, by turns, records of 350 and 1,200 bytes: whole pages written
     past the cache (`O_DIRECT`), each with its sync, take 1 to 7 µs less, and 2 to 3.5 µs
     less CPU. In MySup that was 2% more inserts a second with one client and 3% with four, which
     20 turns are too few to be sure of ([`docs/m5.md`](docs/m5.md#why-inserts-are-behind)).
   - First: supdb's own durable writes, and a file system that makes the disk flush at a sync. The
     one here does not, and where it does the gain may be lost beside the flush.
   - Done when small commits that wait for the disk are faster in supdb's own benchmark, and no
     others slower. Not on supdb's roadmap yet.
