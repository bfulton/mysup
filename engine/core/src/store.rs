//! The supdb store that holds every table, and whoever writes to it.
//!
//! supdb has one writer. Here it belongs to the leader of a queue: commits,
//! changes of the dictionary and the deletion of dropped tables all go through
//! `Queue`, and those that wait together are one commit of supdb's, with one
//! sync. Readers need no part of that: each has a handle of its own.
//!
//! Every commit has a number, one more than the last. It is published once
//! supdb has the commit on the device and shows it to readers, and before
//! anybody whose changes it holds is answered.
//!
//! After some failures supdb writes no more until its store is opened again: a
//! sync that failed, but also a disk that was full or too many open files when
//! it wrote a file of its own. The leader then opens it again on the spot, sees
//! whether its commit is there, and goes on. Whoever reads goes on too, by the
//! handle they have; `Store::handle` gives them a new one when they next ask.

use std::collections::{HashMap, VecDeque};
use std::ops::Deref;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use supdb::{Db, ErrorKind, Isolation, Options, Reader, SyncPolicy, Upkeep};

use crate::buffer::{Batch, Buffer};
use crate::dict::{self, Counted, Index, Table};
use crate::key::{past, Key};
use crate::locks::Locks;
use crate::queue::{Queue, Seat};
use crate::reserve::Reserve;
use crate::run::Run;

/// What went wrong, in words.
pub type Res<T> = Result<T, String>;

pub fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Note,
    Warning,
    Error,
}

/// The server, as far as the store has something to say to it.
pub trait Host: Send + Sync {
    fn log(&self, level: Level, message: &str);
    /// The server must not go on. Where there is one, this does not return.
    fn die(&self, message: &str);
}

/// Times a group's commit is made before it is given up. supdb answers a
/// failure of its background work once, on whatever commit comes next, and two
/// such can be waiting.
const TRIES: usize = 3;
/// How long to go on trying to open the store: another process may be about to
/// end and to let go of it, or files or room be short for a moment.
const OPENING: Duration = Duration::from_secs(10);
/// Between two tries of that.
const BREATH: Duration = Duration::from_millis(100);
/// How often failures are logged, at most, while commits go on failing.
const SAY_EVERY: Duration = Duration::from_secs(1);
/// Keys of a dropped index deleted in one commit: beside others, and alone.
const PURGE_BESIDE: usize = 32;
const PURGE_ALONE: usize = 1024;
/// How many of them are worth having supdb write its memory out for, once the
/// purge is done and there was no commit for `QUIET`. Their space on the disk is
/// free when they are merged with what they delete, and until they are written
/// out that waits for others to write as much.
const PURGE_HELD: usize = if cfg!(test) { 1 << 10 } else { 1 << 16 };
const QUIET: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 1000 });

/// A transaction's changes on their way to the store.
#[derive(Default)]
pub struct Work {
    pub buffer: Buffer,
    /// Runs to fold, and the length of the names in them.
    pub folds: Vec<(Key, usize)>,
    /// The tables changed.
    pub tables: Vec<Arc<Table>>,
}

impl Work {
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.folds.clear();
        self.tables.clear();
    }
}

/// How supdb is opened, whatever the server says.
pub fn fixed_options() -> Options {
    Options {
        // An answered commit is on the device.
        sync: SyncPolicy::Always,
        // What supdb would keep for scans of what was just written: merged copies
        // of the blocks, and the order of the keys in memory kept current by every
        // commit. To a server's small commits that costs more than its scans gain
        // by it, and it is memory beside the budget (docs/m3.md).
        scan_block_cache: false,
        upkeep: Upkeep::Background(0),
        // A flush writes out what is in memory and leaves the merging to the
        // background.
        partition_on_flush: false,
        ..Options::default()
    }
}

enum Write {
    Put(Vec<u8>, Vec<u8>),
    Delete(Vec<u8>),
}

enum Job {
    Commit(Box<Work>),
    Write(Vec<Write>),
    /// The same of what must not fail for want of room. By itself, so that no
    /// other job takes the room it is given.
    Must(Vec<Write>),
    /// What is in supdb's memory written out, to be merged in the background.
    Flush,
    /// Everything written out and merged.
    Settle,
    Close,
}

pub struct Answer {
    /// The commit's number.
    pub number: Res<u64>,
    /// A transaction's work, for its room.
    pub work: Option<Box<Work>>,
    /// Jobs that were in the group.
    group: usize,
}

pub type Place = Arc<Seat<Answer>>;

struct Writer {
    /// None once closed.
    db: Option<Db>,
    run: Run,
    record: Vec<u8>,
    /// When a failure was logged last.
    said: Option<Instant>,
    reserve: Reserve,
}

/// A reader of the store, which the store takes back when it fails and is
/// opened again. What a failed write has lost is still to be read as long as the
/// kernel keeps it in memory, and the opening has it forget that: a reader from
/// before would go on in files that are not what they were.
///
/// It takes back one that nobody uses, too, unless it holds a view. A reader
/// keeps what its last reads were served from, an order of the keys that supdb
/// had in memory then and the blocks it decoded, and of a server's connections
/// most are idle.
#[derive(Default)]
pub struct Handle(Arc<Mutex<Lent>>);

#[derive(Default)]
struct Lent {
    /// None where the store has taken it back, or has not lent one yet.
    reader: Option<Reader>,
    /// Whether it was used since the store last looked for idle ones.
    used: bool,
}

/// A handle's reader, for one read: as long as this lasts it is not taken back,
/// and whoever opens the store again waits for that. So never while waiting for
/// anything.
pub struct Look<'a>(MutexGuard<'a, Lent>);

impl<'a> Look<'a> {
    fn of(mut lent: MutexGuard<'a, Lent>) -> Look<'a> {
        lent.used = true;
        Look(lent)
    }
}

impl Deref for Look<'_> {
    type Target = Reader;
    fn deref(&self) -> &Reader {
        self.0.reader.as_ref().unwrap()
    }
}

/// A read that died of a fault has changed nothing in its reader.
fn have(lent: &Mutex<Lent>) -> MutexGuard<'_, Lent> {
    lent.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Handle {
    /// The reader, or an error where it was taken back. For a view, which it is
    /// only when the store has failed: any other is to be asked of the store.
    pub fn look(&self) -> Res<Look<'_>> {
        let lent = have(&self.0);
        if lent.reader.is_none() {
            return Err(GONE.to_string());
        }
        Ok(Look::of(lent))
    }
}

const GONE: &str = "the store failed and was opened again, and what this transaction \
                    was reading is gone: roll it back and begin anew";

struct Readers {
    /// The one the others are made from: that needs nothing of the writer. None
    /// while the store is being opened again.
    template: Option<Reader>,
    /// Every handle that has a reader, but for those that are gone.
    lent: Vec<Weak<Mutex<Lent>>>,
    /// Look for those that are gone when there are so many.
    sweep_at: usize,
}

impl Readers {
    fn new(template: Reader) -> Mutex<Readers> {
        Mutex::new(Readers { template: Some(template), lent: Vec::new(), sweep_at: 64 })
    }

    fn lend(&mut self, handle: &Handle) -> Res<Reader> {
        let reader = self.template.as_ref().ok_or(CLOSED)?.reader().map_err(text)?;
        if self.lent.len() >= self.sweep_at {
            self.lent.retain(|lent| lent.strong_count() > 0);
            self.sweep_at = (self.lent.len() * 2).max(64);
        }
        self.lent.push(Arc::downgrade(&handle.0));
        Ok(reader)
    }

    fn take_back(&mut self) {
        self.template = None;
        for lent in self.lent.drain(..).filter_map(|lent| lent.upgrade()) {
            have(&lent).reader = None;
        }
    }

    /// Those nobody used since this was last asked, taken back, but for the ones
    /// that hold a view. For the caller to let go of, which takes a while.
    fn idle(&mut self) -> Vec<Reader> {
        let mut idle = Vec::new();
        self.lent.retain(|lent| {
            let Some(lent) = lent.upgrade() else {
                return false;
            };
            let mut lent = match lent.try_lock() {
                Ok(lent) => lent,
                Err(TryLockError::Poisoned(e)) => e.into_inner(),
                Err(TryLockError::WouldBlock) => return true,
            };
            let holds = |r: &Reader| r.isolation() == Isolation::Snapshot;
            if std::mem::take(&mut lent.used) || lent.reader.as_ref().is_some_and(holds) {
                return true;
            }
            idle.extend(lent.reader.take());
            false
        });
        idle
    }
}

/// What a group does to the counts of one table.
struct Tally {
    table: Arc<Table>,
    by: i64,
    value: Vec<u8>,
    next: u64,
}

/// The counts to write with a group's rows.
fn tallies(jobs: &[Job]) -> Vec<Tally> {
    let mut all: Vec<Tally> = Vec::new();
    for job in jobs {
        let Job::Commit(work) = job else {
            continue;
        };
        for table in &work.tables {
            let by = work.buffer.moved(table.primary().id);
            match all.iter_mut().find(|t| Arc::ptr_eq(&t.table, table)) {
                Some(tally) => tally.by += by,
                None => all.push(Tally { table: table.clone(), by, value: Vec::new(), next: 0 }),
            }
        }
    }
    all.retain_mut(|t| match t.table.tally(t.by) {
        Some((value, next)) => {
            (t.value, t.next) = (value, next);
            true
        }
        None => false,
    });
    all
}

fn stage(db: &mut Db, writes: &[Write]) {
    for write in writes {
        match write {
            Write::Put(key, value) => db.put(key, value),
            Write::Delete(key) => db.delete(key),
        }
    }
}

/// Write a run anew as one record, where that is worth it. A run that cannot
/// be read stays as it is, for its readers to say so.
fn fold(db: &mut Db, run: &mut Run, record: &mut Vec<u8>, key: &[u8], width: usize) -> bool {
    run.begin(width);
    let mut good = true;
    if db.read_all(key, |r| good &= run.push(r)).is_err() || !good || !run.wants_fold() {
        return false;
    }
    run.finish();
    if run.folded(record) {
        db.put(key, record);
    } else {
        db.delete(key);
    }
    true
}

struct Names {
    tables: HashMap<String, Arc<Table>>,
    next_id: u32,
}

/// Why a table was not made, dropped or renamed.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Exists,
    Absent,
    Failed(String),
}

impl From<String> for Refusal {
    fn from(why: String) -> Refusal {
        Refusal::Failed(why)
    }
}

pub struct Store {
    dir: PathBuf,
    options: Options,
    pub host: Arc<dyn Host>,
    pub locks: Locks,
    writer: Mutex<Writer>,
    queue: Queue<Job, Answer>,
    /// The number of the last commit anybody may rely on.
    committed: AtomicU64,
    readers: Mutex<Readers>,
    /// How often the store was opened again.
    reopened: AtomicU64,
    names: Mutex<Names>,
    /// Held by whoever changes `names`, from before its commit to after it. That
    /// can wait long, behind an OPTIMIZE, and tables are opened meanwhile.
    defining: Mutex<()>,
    purge: Arc<Purge>,
    purger: Mutex<Option<JoinHandle<()>>>,
    /// Commits made, and transactions in them.
    pub groups: AtomicU64,
    pub grouped: AtomicU64,
    pub folds: AtomicU64,
}

/// What the purge has to do. Beside the store, so that its thread does not
/// keep the store.
#[derive(Default)]
struct Purge {
    state: Mutex<Dropped>,
    wake: Condvar,
}

#[derive(Default)]
struct Dropped {
    ids: VecDeque<u32>,
    stop: bool,
}

impl Batch for Db {
    fn put(&mut self, key: &[u8], value: &[u8]) {
        Db::put(self, key, value);
    }
    fn append(&mut self, key: &[u8], value: &[u8]) {
        Db::append(self, key, value);
    }
    fn delete(&mut self, key: &[u8]) {
        Db::delete(self, key);
    }
}

const CLOSED: &str = "the store is closed";

/// Try for a while to open a store that somebody else has, or that wants what
/// there is too little of just now.
fn patiently(mut open: impl FnMut() -> supdb::Result<Db>) -> supdb::Result<Db> {
    let until = Instant::now() + OPENING;
    loop {
        match open() {
            Err(e) if matches!(e.kind(), ErrorKind::Locked | ErrorKind::Io) => {
                if Instant::now() >= until {
                    return Err(e);
                }
            }
            other => return other,
        }
        std::thread::sleep(BREATH);
    }
}

/// The last commit's number, as the store has it.
fn last_of(db: &Db) -> Res<Option<u64>> {
    Ok(one(db, dict::LAST)?.as_deref().and_then(dict::long))
}

fn one(db: &Db, key: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut value = None;
    db.read_all(key, |v| value = Some(v.to_vec())).map_err(text)?;
    Ok(value)
}

fn under(db: &Db, prefix: &[u8]) -> Res<Vec<(Vec<u8>, Vec<u8>)>> {
    let mut all = Vec::new();
    db.scan_prefix(prefix, usize::MAX, |k, v| all.push((k.to_vec(), v.to_vec()))).map_err(text)?;
    Ok(all)
}

impl Store {
    /// Open the store in `dir`, or make it where there is none.
    pub fn open(dir: &Path, options: Options, host: Arc<dyn Host>) -> Res<Arc<Store>> {
        let open = || Db::open(dir, options.clone());
        let mut db = match patiently(open) {
            Err(e) if e.kind() == ErrorKind::NoStore => Db::create(dir, options.clone()),
            other => other,
        }
        .map_err(text)?;
        // All that the log held is in memory now, and would be again at the next
        // start, with what is written until then: a server killed for the memory
        // it took would be killed at every start.
        if let Err(e) = db.flush() {
            // For want of room on the disk, most likely. It goes on in memory.
            let what = format!("what the log held could not be written out: {e}");
            host.log(Level::Warning, &what);
            drop(db);
            db = patiently(open).map_err(text)?;
        }
        match one(&db, dict::VERSION)?.as_deref().map(dict::word) {
            Some(Some(dict::FORMAT)) => {}
            Some(other) => {
                return Err(format!("the store is in format {other:?}, not {}", dict::FORMAT))
            }
            // New, or made and not begun.
            None if db.scan(&[], 1, |_, _| {}).map_err(text)? == 0 => {
                db.put(dict::VERSION, &dict::FORMAT.to_le_bytes());
                db.put(dict::NEXT_ID, &1u32.to_le_bytes());
                db.put(dict::LAST, &0u64.to_le_bytes());
                db.commit().map_err(text)?;
            }
            None => return Err("the store is of something else".to_string()),
        }
        let damaged = |what: &str| format!("the store's dictionary is damaged: {what}");
        let next_id = one(&db, dict::NEXT_ID)?.as_deref().and_then(dict::word);
        let next_id = next_id.ok_or_else(|| damaged("no next index number"))?;
        let last = last_of(&db)?.ok_or_else(|| damaged("no commit number"))?;
        let mut tables = HashMap::new();
        for (key, value) in under(&db, dict::TABLES)? {
            let name = String::from_utf8(key[dict::TABLES.len()..].to_vec())
                .map_err(|_| damaged("a table's name"))?;
            let table = Table::decode(&value).ok_or_else(|| damaged(&name))?;
            let tally = one(&db, &dict::tally_key(table.primary().id))?;
            if !tally.is_some_and(|t| table.load_tally(&t)) {
                return Err(damaged(&name));
            }
            if let Some(counted) = one(&db, &dict::counts_key(table.primary().id))? {
                // For the optimizer: without them it goes on.
                table.load_counted(&counted);
            }
            tables.insert(name, Arc::new(table));
        }
        let dropped: VecDeque<u32> =
            under(&db, dict::DROPPED)?.iter().filter_map(|(key, _)| dict::id_of(key)).collect();
        let template = db.reader().map_err(text)?;
        let store = Arc::new(Store {
            dir: dir.to_path_buf(),
            options,
            host,
            locks: Locks::new(256),
            writer: Mutex::new(Writer {
                db: Some(db),
                run: Run::default(),
                record: Vec::new(),
                said: None,
                reserve: Reserve::open(dir),
            }),
            queue: Queue::default(),
            committed: AtomicU64::new(last),
            readers: Readers::new(template),
            reopened: AtomicU64::new(0),
            names: Mutex::new(Names { tables, next_id }),
            defining: Mutex::new(()),
            purge: Arc::new(Purge {
                state: Mutex::new(Dropped { ids: dropped, stop: false }),
                wake: Condvar::new(),
            }),
            purger: Mutex::new(None),
            groups: AtomicU64::new(0),
            grouped: AtomicU64::new(0),
            folds: AtomicU64::new(0),
        });
        let (weak, purge) = (Arc::downgrade(&store), store.purge.clone());
        let thread = std::thread::Builder::new()
            .name("mysup-purge".to_string())
            .spawn(move || purge_all(&weak, &purge))
            .map_err(text)?;
        *store.purger.lock().unwrap() = Some(thread);
        Ok(store)
    }

    /// Everything on the device and at rest. No call after this one may write.
    pub fn close(&self) -> Res<()> {
        self.stop_purge();
        // Values given and not used since the last commit of their table.
        let last: Vec<Write> = {
            let names = self.names();
            let tally = |t: &Arc<Table>| {
                let (value, _) = t.tally(0)?;
                Some(Write::Put(dict::tally_key(t.primary().id), value))
            };
            names.tables.values().filter_map(tally).collect()
        };
        let written = if last.is_empty() { Ok(()) } else { self.write(last).map(|_| ()) };
        written.and(self.call(Job::Close).number.map(|_| ()))
    }

    fn stop_purge(&self) {
        self.purge.stop();
        if let Some(thread) = self.purger.lock().unwrap().take() {
            let _ = thread.join();
        }
    }

    /// As if the process had died: nothing more is written.
    #[doc(hidden)]
    pub fn crash(&self) {
        self.stop_purge();
        if let Some(db) = self.writer.lock().unwrap().db.take() {
            db.crash();
        }
    }

    /// Whether a thread died while it held something of everybody's.
    pub fn poisoned(&self) -> bool {
        self.writer.is_poisoned()
            || self.readers.is_poisoned()
            || self.names.is_poisoned()
            || self.defining.is_poisoned()
            || self.queue.poisoned()
            || self.locks.poisoned()
    }

    // -- reading ----------------------------------------------------------

    /// A reader of the newest state, made where `handle` has none, or has it no
    /// more. It has every commit published before this is called.
    pub fn handle<'a>(&self, handle: &'a Handle) -> Res<Look<'a>> {
        let mut lent = have(&handle.0);
        if lent.reader.is_none() {
            // In the order of whoever takes readers back. Where the store is
            // being opened again this waits for that.
            drop(lent);
            let mut readers = self.readers.lock().unwrap();
            race!();
            lent = have(&handle.0);
            lent.reader = Some(readers.lend(handle)?);
        }
        Ok(Look::of(lent))
    }

    /// Take back the readers that nobody used since the last time.
    pub fn take_idle(&self) {
        let idle = self.readers.lock().unwrap().idle();
        drop(idle);
    }

    pub fn with_template<R>(&self, f: impl FnOnce(&Reader) -> R) -> Option<R> {
        self.readers.lock().unwrap().template.as_ref().map(f)
    }

    /// The last commit's number. A view taken after this answers holds that
    /// commit, and at most a few after it.
    pub fn committed(&self) -> u64 {
        self.committed.load(Ordering::Acquire)
    }

    // -- writing ----------------------------------------------------------

    /// Commit a transaction's work. When this answers it is on the device, or
    /// nothing of it is there.
    pub fn commit(&self, place: &Place, work: Box<Work>) -> Answer {
        self.run(place, Job::Commit(work))
    }

    fn call(&self, job: Job) -> Answer {
        self.run(&Place::default(), job)
    }

    fn write(&self, writes: Vec<Write>) -> Res<u64> {
        self.call(Job::Write(writes)).number
    }

    fn must_write(&self, writes: Vec<Write>) -> Res<u64> {
        self.call(Job::Must(writes)).number
    }

    /// Bring the store to rest. Commits wait until it is there.
    pub fn settle(&self) -> Res<()> {
        self.call(Job::Settle).number.map(|_| ())
    }

    fn run(&self, place: &Place, job: Job) -> Answer {
        let size = |job: &Job| match job {
            Job::Commit(work) => work.buffer.size(),
            Job::Write(writes) => writes.len() * 64,
            // Not in one group with commits, which would wait for it.
            Job::Must(_) | Job::Flush | Job::Settle | Job::Close => usize::MAX,
        };
        self.queue.run(place, job, size, |jobs| {
            // Those who queue behind would wait for ever for a leader that
            // is gone, and nobody knows what it left in the store.
            catch_unwind(AssertUnwindSafe(|| self.lead(jobs))).unwrap_or_else(|_| {
                self.host.die("the thread that commits died of a fault in MySup");
                std::process::abort()
            })
        })
    }

    /// Do a group's jobs. In one thread at a time.
    fn lead(&self, mut jobs: Vec<Job>) -> Vec<Answer> {
        let mut writer = self.writer.lock().unwrap();
        let writer = &mut *writer;
        let group = jobs.len();
        let number = self.committed.load(Ordering::Relaxed) + 1;
        let mut done = Ok(number);
        if writer.db.is_none() {
            done = Err(CLOSED.to_string());
        } else if matches!(jobs[0], Job::Commit(_) | Job::Write(_) | Job::Must(_)) {
            match self.write_group(writer, &mut jobs, number) {
                Ok(tallies) => {
                    race!();
                    // Before anybody lets a lock go.
                    self.committed.store(number, Ordering::Release);
                    race!();
                    self.groups.fetch_add(1, Ordering::Relaxed);
                    self.grouped.fetch_add(group as u64, Ordering::Relaxed);
                    for tally in tallies {
                        tally.table.tallied(tally.by, tally.next);
                    }
                }
                Err(why) => done = Err(why),
            }
        } else if let Err(why) = self.rest(writer, &jobs[0]) {
            done = Err(why);
        }
        if matches!(jobs[0], Job::Write(_) | Job::Must(_)) {
            writer.reserve.fill();
        }
        jobs.into_iter()
            .map(|job| Answer {
                number: done.clone(),
                work: match job {
                    Job::Commit(work) => Some(work),
                    _ => None,
                },
                group,
            })
            .collect()
    }

    /// One commit of supdb's for the whole group.
    fn write_group(&self, writer: &mut Writer, jobs: &mut [Job], number: u64) -> Res<Vec<Tally>> {
        let tallies = tallies(jobs);
        let mut tries = 0;
        loop {
            let db = writer.db.as_mut().ok_or(CLOSED)?;
            db.put(dict::LAST, &number.to_le_bytes());
            for tally in &tallies {
                db.put(&dict::tally_key(tally.table.primary().id), &tally.value);
            }
            for job in jobs.iter_mut() {
                match job {
                    Job::Commit(work) => work.buffer.stage(number, db),
                    Job::Write(writes) | Job::Must(writes) => stage(db, writes),
                    Job::Flush | Job::Settle | Job::Close => {}
                }
            }
            // After every change of the group: a fold is of the run as it is
            // then.
            let folds = jobs.iter().flat_map(|job| match job {
                Job::Commit(work) => &work.folds[..],
                _ => &[],
            });
            let mut folds: Vec<&(Key, usize)> = folds.collect();
            folds.sort_unstable();
            folds.dedup();
            for (run, width) in folds {
                if fold(db, &mut writer.run, &mut writer.record, run, *width) {
                    self.folds.fetch_add(1, Ordering::Relaxed);
                }
            }
            race!();
            let Err(e) = db.commit() else {
                return Ok(tallies);
            };
            tries += 1;
            self.say(writer, &format!("a commit failed, try {tries} of {TRIES}: {e}"));
            let given = matches!(jobs[0], Job::Must(_)) && writer.reserve.give(&e);
            // Of any other kind it is known: nothing of the group is there.
            if e.kind() == ErrorKind::Kept && self.reopen(writer)? == number {
                return Ok(tallies);
            }
            if tries >= TRIES && !given {
                return Err(format!("the commit failed: {e}"));
            }
        }
    }

    /// Open the store again under the running server. Answers its last commit's
    /// number: whether one in doubt is there, only this can tell. So where it
    /// fails, nobody may be told anything, and the server must not go on.
    fn reopen(&self, writer: &mut Writer) -> Res<u64> {
        // Until this is let go no handle gets a reader.
        let mut readers = self.readers.lock().unwrap();
        readers.take_back();
        self.reopened.fetch_add(1, Ordering::Relaxed);
        drop(writer.db.take());
        let open = || {
            Db::open(&self.dir, self.options.clone()).inspect_err(|e| {
                writer.reserve.give(e);
            })
        };
        let opened = patiently(open).map_err(text).and_then(|db| {
            Ok((last_of(&db)?.ok_or("no commit number")?, db.reader().map_err(text)?, db))
        });
        writer.reserve.fill();
        match opened {
            Ok((last, reader, db)) => {
                readers.template = Some(reader);
                writer.db = Some(db);
                Ok(last)
            }
            Err(why) => {
                self.host.die(&format!("the store failed and cannot be opened again: {why}"));
                Err(why)
            }
        }
    }

    /// Log a failure, unless one was logged just now.
    fn say(&self, writer: &mut Writer, message: &str) {
        if writer.said.is_none_or(|said| said.elapsed() >= SAY_EVERY) {
            writer.said = Some(Instant::now());
            self.host.log(Level::Warning, message);
        }
    }

    fn rest(&self, writer: &mut Writer, job: &Job) -> Res<()> {
        let db = writer.db.as_mut().ok_or(CLOSED)?;
        if let Job::Close = job {
            return writer.db.take().unwrap().close().map_err(text);
        }
        let mut settle = || {
            db.flush()?;
            if let Job::Flush = job {
                return Ok(());
            }
            db.settle()?;
            // Under `zpages=always` the compact form is built here; under the
            // other two this does nothing.
            db.zpages_settle()
        };
        let Err(e) = settle() else {
            return Ok(());
        };
        if e.kind() == ErrorKind::Kept {
            self.reopen(writer)?;
        }
        Err(text(e))
    }

    // -- tables -----------------------------------------------------------

    fn names(&self) -> MutexGuard<'_, Names> {
        self.names.lock().unwrap()
    }

    pub fn table(&self, name: &str) -> Option<Arc<Table>> {
        self.names().tables.get(name).cloned()
    }

    /// Make a table with an index for each of `widths`, the primary key's
    /// first, and `auto` for its first AUTO_INCREMENT value. Over a table of
    /// that name only to `replace` it, empty.
    pub fn create(
        &self,
        name: &str,
        widths: &[u16],
        auto: u64,
        replace: bool,
    ) -> Result<(), Refusal> {
        let _defining = self.defining.lock().unwrap();
        let (old, first) = {
            let names = self.names();
            (names.tables.get(name).cloned(), names.next_id)
        };
        if old.is_some() && !replace {
            return Err(Refusal::Exists);
        }
        let next = first + widths.len() as u32;
        let indexes = (first..next).zip(widths).map(|(id, w)| Index::new(id, *w)).collect();
        let table = Table::new(indexes, auto);
        let tally = [0u64, table.next()].map(u64::to_le_bytes).concat();
        let mut writes = vec![
            Write::Put(dict::NEXT_ID.to_vec(), next.to_le_bytes().to_vec()),
            Write::Put(dict::table_key(name), table.encode()),
            Write::Put(dict::tally_key(first), tally),
        ];
        if let Some(old) = &old {
            drop_writes(old, &mut writes);
        }
        table.set_born(self.write(writes)?);
        let mut names = self.names();
        names.next_id = next;
        names.tables.insert(name.to_string(), Arc::new(table));
        drop(names);
        if let Some(old) = old {
            self.purge.add(&old);
        }
        Ok(())
    }

    pub fn drop_table(&self, name: &str) -> Result<(), Refusal> {
        let _defining = self.defining.lock().unwrap();
        let table = self.table(name).ok_or(Refusal::Absent)?;
        let mut writes = vec![Write::Delete(dict::table_key(name))];
        drop_writes(&table, &mut writes);
        self.must_write(writes)?;
        self.names().tables.remove(name);
        self.purge.add(&table);
        Ok(())
    }

    /// Drop every table whose name begins with `prefix`: a database's.
    pub fn drop_all(&self, prefix: &str) -> Res<()> {
        let _defining = self.defining.lock().unwrap();
        let mut gone = self.names().tables.clone();
        gone.retain(|name, _| name.starts_with(prefix));
        if gone.is_empty() {
            return Ok(());
        }
        let mut writes = Vec::new();
        for (name, table) in &gone {
            writes.push(Write::Delete(dict::table_key(name)));
            drop_writes(table, &mut writes);
        }
        self.must_write(writes)?;
        self.names().tables.retain(|name, _| !gone.contains_key(name));
        for table in gone.values() {
            self.purge.add(table);
        }
        Ok(())
    }

    /// The names of all tables.
    pub fn all_tables(&self) -> Vec<String> {
        self.names().tables.keys().cloned().collect()
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), Refusal> {
        let _defining = self.defining.lock().unwrap();
        let table = self.table(from).ok_or(Refusal::Absent)?;
        if self.table(to).is_some() {
            return Err(Refusal::Exists);
        }
        self.must_write(vec![
            Write::Delete(dict::table_key(from)),
            Write::Put(dict::table_key(to), table.encode()),
        ])?;
        let mut names = self.names();
        names.tables.remove(from);
        names.tables.insert(to.to_string(), table);
        Ok(())
    }

    /// How often the store was opened again after a failure.
    pub fn reopened(&self) -> u64 {
        self.reopened.load(Ordering::Relaxed)
    }

    /// Dropped indexes whose keys are not all deleted. For tests, and for
    /// whoever wonders where the space is.
    pub fn purging(&self) -> usize {
        self.purge.state().ids.len()
    }

    /// Count a table's indexes: their keys, and the rows under them. An
    /// estimate, a page at a time and each page of the newest state: a view
    /// held through it would keep what everybody else replaces.
    /// `stop` is asked now and then: false where it said so.
    pub fn count(&self, table: &Arc<Table>, stop: impl Fn() -> bool) -> Res<bool> {
        const PAGE: usize = 1 << 12;
        let handle = Handle::default();
        let width = usize::from(table.primary().width);
        let mut run = Run::default();
        let mut counted = Vec::with_capacity(table.indexes.len());
        for (i, index) in table.indexes.iter().enumerate() {
            let mut c = Counted::default();
            let mut from = index.prefix.clone();
            let to = past(&index.prefix).ok_or("an index past the last")?;
            loop {
                if stop() {
                    return Ok(false);
                }
                let mut last: Vec<u8> = Vec::new();
                let mut names = 0;
                run.begin(width);
                let keys = self
                    .handle(&handle)?
                    .scan_range(&from, &to, PAGE, |k, v| {
                        if last != k {
                            last.clear();
                            last.extend_from_slice(k);
                            names += run.finish().len();
                            run.begin(width);
                        }
                        if i > 0 {
                            run.push(v);
                        }
                    })
                    .map_err(text)?;
                names += run.finish().len();
                c.keys += keys as u64;
                c.rows += if i == 0 { keys } else { names / width } as u64;
                if keys < PAGE {
                    break;
                }
                last.push(0);
                from = last;
            }
            counted.push(c);
        }
        let value = dict::encode_counted(&counted);
        self.write(vec![Write::Put(dict::counts_key(table.primary().id), value)])?;
        table.set_counted(counted);
        Ok(true)
    }

    /// Delete some of what is left of a dropped index, from `from` on: how many
    /// keys, and whether they were the last.
    fn purge_some(
        &self,
        handle: &Handle,
        id: u32,
        from: &mut Vec<u8>,
        ask: &mut usize,
    ) -> Res<(usize, bool)> {
        let to = past(&Index::new(id, 0).prefix).ok_or("an index past the last")?;
        let mut keys: Vec<Vec<u8>> = Vec::with_capacity(*ask + 1);
        let found = self
            .handle(handle)?
            .scan_range(from, &to, *ask, |k, _| {
                if keys.last().map(|l| &l[..]) != Some(k) {
                    keys.push(k.to_vec());
                }
            })
            .map_err(text)?;
        let done = found < *ask;
        // Deleted keys still have to be stepped over, so the next look
        // starts behind them.
        let next = keys.last().map(|last| [last, &[0][..]].concat());
        let deleted = keys.len();
        let mut writes: Vec<Write> = keys.into_iter().map(Write::Delete).collect();
        if done {
            writes.push(Write::Delete(dict::dropped_key(id)));
        }
        let answer = self.call(Job::Write(writes));
        answer.number?;
        *from = next.unwrap_or_default();
        *ask = if answer.group > 1 { PURGE_BESIDE } else { (*ask * 2).min(PURGE_ALONE) };
        Ok((deleted, done))
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        // Not joined: this may be the purge's own thread, which then has the
        // last hold on the store.
        self.purge.stop();
    }
}

fn drop_writes(table: &Table, writes: &mut Vec<Write>) {
    let id = table.primary().id;
    writes.push(Write::Delete(dict::tally_key(id)));
    writes.push(Write::Delete(dict::counts_key(id)));
    for index in &table.indexes {
        writes.push(Write::Put(dict::dropped_key(index.id), vec![1]));
    }
}

impl Purge {
    fn state(&self) -> MutexGuard<'_, Dropped> {
        self.state.lock().unwrap()
    }

    fn add(&self, table: &Table) {
        self.state().ids.extend(table.indexes.iter().map(|i| i.id));
        self.wake.notify_all();
    }

    fn stop(&self) {
        self.state().stop = true;
        self.wake.notify_all();
    }

    /// What to do next. Waits for it no longer than `QUIET`.
    fn next(&self) -> Next {
        let mut state = self.state();
        loop {
            if state.stop {
                return Next::Stop;
            }
            if let Some(id) = state.ids.front() {
                return Next::Index(*id);
            }
            let (now, waited) = self.wake.wait_timeout(state, QUIET).unwrap();
            if waited.timed_out() {
                return Next::Nothing;
            }
            state = now;
        }
    }

    /// Wait, unless told to stop.
    fn pause(&self, long: Duration) {
        let until = Instant::now() + long;
        let mut state = self.state();
        while !state.stop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            state = self.wake.wait_timeout(state, left).unwrap().0;
        }
    }
}

enum Next {
    Index(u32),
    Nothing,
    Stop,
}

/// The purge's thread: one dropped index after another, a commit at a time. And
/// what else is to be done every so often.
fn purge_all(store: &Weak<Store>, purge: &Purge) {
    // Keys deleted that supdb may have in memory only, and the commits there
    // were when that was last looked at.
    let (mut held, mut seen) = (0, 0);
    loop {
        match purge.next() {
            Next::Index(id) => held += purge_index(store, purge, id),
            Next::Nothing => {
                let Some(store) = store.upgrade() else {
                    return;
                };
                store.take_idle();
                let commits = store.groups.load(Ordering::Relaxed);
                if held >= PURGE_HELD && commits == seen {
                    held = 0;
                    if let Err(why) = store.call(Job::Flush).number {
                        let what = format!("writing out what a purge deleted failed: {why}");
                        store.host.log(Level::Warning, &what);
                    }
                }
                seen = commits;
            }
            Next::Stop => return,
        }
    }
}

/// Purge an index, unless told to stop. How many keys were deleted.
fn purge_index(store: &Weak<Store>, purge: &Purge, id: u32) -> usize {
    let mut from = Index::new(id, 0).prefix;
    let mut ask = PURGE_BESIDE;
    let handle = Handle::default();
    let mut all = 0;
    let mut looked = Instant::now();
    while !purge.state().stop {
        let Some(store) = store.upgrade() else {
            break;
        };
        if looked.elapsed() >= QUIET {
            store.take_idle();
            looked = Instant::now();
        }
        match store.purge_some(&handle, id, &mut from, &mut ask) {
            Ok((deleted, done)) => {
                all += deleted;
                if done {
                    purge.state().ids.pop_front();
                    break;
                }
            }
            Err(why) => {
                let what =
                    format!("deleting a dropped index ({id}) failed, and is tried again: {why}");
                store.host.log(Level::Warning, &what);
                drop(store);
                purge.pause(Duration::from_secs(10));
            }
        }
    }
    all
}

#[cfg(test)]
mod tests;
