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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use supdb::{Db, ErrorKind, Isolation, Options, Reader, SyncPolicy, Upkeep};

use crate::buffer::{Batch, Buffer};
use crate::dict::{self, Index, Last, Table};
use crate::key::{past, Key};
use crate::locks::{Client, Locks, Mode, Owner, Patience};
use crate::prepared::{self, Alone, Record, Registry, Slots};
use crate::queue::{Answers, Queue, Seat};
use crate::reserve::Reserve;
use crate::run::Run;

// With its path, for `power`, which has this file from elsewhere.
#[path = "store/alter.rs"]
mod alter;
#[path = "store/commit.rs"]
mod commit;
#[path = "store/counts.rs"]
mod counts;
#[path = "store/log.rs"]
pub mod log;

pub use alter::{Alter, Part, Source};
pub use commit::Answer;
use commit::{Job, Step, Write, Writer};
use counts::count_all;
pub use counts::{estimate, own};
use log::{Entry, Log};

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
    /// There is more to read of the server's log, for whoever waits for that. In
    /// the thread that commits, which is not to be held up.
    fn log_grew(&self) {}
}

/// Times a group's commit, or its sync, is made before it is given up. supdb
/// answers a failure of its background work once, on whatever comes next, and two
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
    /// What the server's log says of it, where the store keeps that.
    pub log: Option<Box<Entry>>,
    /// How often something that others could see had been lost when the
    /// transaction began (`Store::lost`).
    pub began: u64,
}

impl Work {
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.folds.clear();
        self.tables.clear();
        self.log = None;
    }
}

/// How supdb is opened, whatever the server says.
pub fn fixed_options() -> Options {
    Options {
        // Whoever leads a group says when it is to be on the device.
        sync: SyncPolicy::EveryN(u32::MAX),
        // What supdb would keep for scans of what was just written: merged copies
        // of the blocks, and the order of the keys in memory kept current by every
        // commit. To a server's small commits that costs more than its scans gain
        // by it, and it is memory beside the budget (docs/m3.md). A thread to see to
        // them would find nothing to do, and look for it after every commit.
        scan_block_cache: false,
        upkeep: Upkeep::Inline,
        // A flush writes out what is in memory and leaves the merging to the
        // background.
        partition_on_flush: false,
        ..Options::default()
    }
}

pub type Place = Arc<Seat<Answer>>;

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
    /// How often something that had been committed was not there any more then.
    undone: AtomicU64,
    /// How often a commit that others could see was given up.
    lost: AtomicU64,
    /// Prepared transactions, and where their records lie.
    pub prepared: Registry,
    slots: Slots,
    log: Log,
    names: Mutex<Names>,
    /// Held by whoever changes `names`, from before its commit to after it. That
    /// can wait long, behind an OPTIMIZE, and tables are opened meanwhile.
    defining: Mutex<()>,
    purge: Arc<Purge>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    /// Commits made, and transactions in them.
    pub groups: AtomicU64,
    pub grouped: AtomicU64,
    pub syncs: AtomicU64,
    pub folds: AtomicU64,
    /// What supdb is asked before each try of a commit.
    #[cfg(test)]
    faults: Mutex<Option<fn(&mut Db)>>,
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
    /// The server's log has something, too.
    log: bool,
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

fn last_of(db: &Db) -> Res<Option<Last>> {
    Ok(one(db, dict::LAST)?.as_deref().and_then(Last::decode))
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
        // it took would be killed at every start. So it goes to the files at once.
        // Not by `flush`, which has every part of the store merged anew that
        // anything was written to since its last merge: after a crash, all of it.
        if let Err(e) = db.seal() {
            // It stays in memory and in the log. Where supdb cannot go on, the next
            // commit hears that again, and opens the store anew.
            let what = format!("what the log held could not be written out: {e}");
            host.log(Level::Warning, &what);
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
                db.put(dict::LAST, &Last::default().encode());
                db.commit().map_err(text)?;
                db.sync().map_err(text)?;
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
            for index in &table.indexes {
                // For the optimizer. Where there is nothing, or nothing that can be
                // read, it is counted.
                if let Some(saved) = one(&db, &dict::counts_key(index.id))? {
                    let _ = index.stats.load(&saved, &index.ends);
                }
            }
            tables.insert(name, Arc::new(table));
        }
        let dropped: VecDeque<u32> =
            under(&db, dict::DROPPED)?.iter().filter_map(|(key, _)| dict::id_of(key)).collect();
        let unread = || damaged("a prepared transaction");
        let mut found = Vec::new();
        for (slot, parts) in prepared::sort_out(under(&db, dict::PREPARED)?).ok_or_else(unread)? {
            found.push(prepared::read(slot, &parts).ok_or_else(unread)?);
        }
        let used = found.iter().map(|p| p.record.slot).collect();
        let sequence = found.iter().map(|p| p.record.sequence).max().unwrap_or(0);
        let log = Log::open(&db, last.group, last.log);
        let log = log.ok_or_else(|| damaged("the binary log's"))?;
        let template = db.reader().map_err(text)?;
        let store = Arc::new(Store {
            dir: dir.to_path_buf(),
            options,
            host,
            locks: Locks::new(256),
            writer: Mutex::new(Writer::new(db, &last, Reserve::open(dir))),
            queue: Queue::default(),
            committed: AtomicU64::new(last.number),
            readers: Readers::new(template),
            reopened: AtomicU64::new(0),
            undone: AtomicU64::new(0),
            lost: AtomicU64::new(0),
            prepared: Registry::default(),
            slots: Slots::new(&used, sequence),
            log,
            names: Mutex::new(Names { tables, next_id }),
            defining: Mutex::new(()),
            purge: Arc::new(Purge {
                state: Mutex::new(Dropped { ids: dropped, log: true, stop: false }),
                wake: Condvar::new(),
            }),
            threads: Mutex::new(Vec::new()),
            groups: AtomicU64::new(0),
            grouped: AtomicU64::new(0),
            syncs: AtomicU64::new(0),
            folds: AtomicU64::new(0),
            #[cfg(test)]
            faults: Mutex::default(),
        });
        for one in found {
            store.found(one)?;
        }
        for (name, run) in
            [("mysup-purge", purge_all as fn(&Weak<Store>, &Purge)), ("mysup-count", count_all)]
        {
            let (weak, purge) = (Arc::downgrade(&store), store.purge.clone());
            let thread = std::thread::Builder::new().name(name.to_string());
            let thread = thread.spawn(move || run(&weak, &purge)).map_err(text)?;
            store.threads.lock().unwrap().push(thread);
        }
        Ok(store)
    }

    /// Everything on the device and at rest. No call after this one may write.
    pub fn close(&self) -> Res<()> {
        self.stop_threads();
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
        if written.is_ok() {
            // Without it they are as they were a minute ago.
            let _ = self.save_counts(true);
        }
        // What was answered and not synced, while it can be made again where that
        // fails: the server has closed its log and will not say it once more.
        let reached = self.reach(true);
        written.and(reached).and(self.call(Job::Close).number.map(|_| ()))
    }

    fn stop_threads(&self) {
        self.purge.stop();
        for thread in self.threads.lock().unwrap().drain(..) {
            let _ = thread.join();
        }
    }

    /// As if the process had died: nothing more is written.
    #[doc(hidden)]
    pub fn crash(&self) {
        self.stop_threads();
        if let Some(db) = self.writer.lock().unwrap().db.take() {
            db.crash();
        }
    }

    /// Have supdb fail as it is asked to.
    #[cfg(test)]
    pub fn fault(&self, ask: impl FnOnce(&mut Db)) {
        ask(self.writer.lock().unwrap().db.as_mut().unwrap());
    }

    /// The same before each try of a commit from here on.
    #[cfg(test)]
    pub fn fault_always(&self, ask: Option<fn(&mut Db)>) {
        *self.faults.lock().unwrap() = ask;
    }

    /// The room for what it has promised, to be looked at or changed.
    #[cfg(test)]
    pub fn reserve<R>(&self, look: impl FnOnce(&mut Reserve) -> R) -> R {
        look(&mut self.writer.lock().unwrap().reserve)
    }

    /// Whether a thread died while it held something of everybody's.
    pub fn poisoned(&self) -> bool {
        self.writer.is_poisoned()
            || self.readers.is_poisoned()
            || self.names.is_poisoned()
            || self.defining.is_poisoned()
            || self.queue.poisoned()
            || self.prepared.poisoned()
            || self.locks.poisoned()
            || self.log.poisoned()
    }

    // -- reading ----------------------------------------------------------

    /// A reader of the newest state, made where `handle` has none, or has it no
    /// more. It has every commit published before this is called, but for one
    /// that nobody was answered yet and that a sync has just lost: that is made
    /// again under another number, or given up.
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
        self.put_commit(place, work);
        self.commit_done(place)
    }

    /// The same in two halves: a place in the line, for which nothing is waited for,
    /// and the answer.
    pub fn put_commit(&self, place: &Place, work: Box<Work>) {
        let job = Job::Commit(work);
        let size = job.size();
        self.queue.put(place, job, size);
    }

    pub fn commit_done(&self, place: &Place) -> Answer {
        let answer = self.finish(place);
        if let (Ok(_), Some(work)) = (&answer.number, &answer.work) {
            work.tell();
        }
        answer
    }

    /// Write a transaction down, to be decided later whatever happens until then.
    /// When this answers the record is on the device, or not there.
    pub fn prepare(
        &self,
        place: &Place,
        name: &[u8],
        own: bool,
        work: Box<Work>,
    ) -> (Res<Record>, Option<Box<Work>>) {
        let (slot, sequence) = self.slots.take();
        let (name, room) = (name.to_vec(), work.buffer.to_write());
        let answer = self.run(place, Job::Prepare { slot, sequence, name, own, room, work });
        let record = answer.number.map(|_| Record { slot, parts: answer.parts, sequence, room });
        if record.is_err() {
            self.slots.give_back(slot);
        }
        (record, answer.work)
    }

    /// Give the word on a prepared transaction: a place in the line, behind
    /// everybody who has one. Nothing is waited for. `decided` has to be called
    /// with the same place, by any thread and at any time.
    pub fn decide(&self, place: &Place, record: Record, work: Box<Work>, commit: bool, sync: bool) {
        let job = Job::Decide { record, work, commit, sync };
        let size = job.size();
        self.queue.put(place, job, size);
    }

    /// Everything that is in the line now done and to be seen, and on the device
    /// if it is to `sync`.
    pub fn reach(&self, sync: bool) -> Res<()> {
        self.call(Job::Reach { sync }).number.map(|_| ())
    }

    /// Decide a prepared transaction that has no session. None where there is
    /// none of that name.
    pub fn decide_alone(&self, name: &[u8], commit: bool) -> Option<Res<()>> {
        let (alone, own, tables) = self.prepared.claim(name)?;
        let Alone { record, work, owner, locked } = alone;
        let place = Place::default();
        self.decide(&place, record, work, commit, true);
        let answer = self.decided(&place, commit);
        if let Err(why) = answer.number {
            let work = answer.work.unwrap_or_default();
            let alone = Alone { record, work, owner, locked };
            self.prepared.leave(name.to_vec(), own, tables, alone);
            return Some(Err(why));
        }
        for key in &locked {
            self.locks.release(&owner, key);
        }
        self.prepared.forget(name);
        Some(Ok(()))
    }

    /// A prepared transaction was in the store when it was opened.
    fn found(&self, one: prepared::Read) -> Res<()> {
        struct Nobody;
        impl Client for Nobody {}
        let prepared::Read { record, name, own, tables, mut work } = one;
        {
            let names = self.names();
            for id in &tables {
                let table = names.tables.values().find(|t| t.primary().id == *id);
                let absent =
                    || format!("a prepared transaction has changed table {id}, which is not there");
                work.tables.push(table.ok_or_else(absent)?.clone());
            }
        }
        let owner = Arc::new(Owner::another(0));
        let at_once = Patience { most: Duration::ZERO, weight: 0, client: &Nobody };
        let locked: Vec<Key> = work.buffer.changed().cloned().collect();
        for key in &locked {
            let taken = self.locks.take(&owner, key, Mode::Exclusive, &at_once);
            taken.map_err(|_| "two prepared transactions have changed the same row".to_string())?;
        }
        // Where there is less than it takes, it is as before the crash: its commit
        // may have to wait for room.
        self.writer.lock().unwrap().reserve.promised(record.room);
        let alone = Alone { record, work: Box::new(work), owner, locked };
        self.prepared.leave(name, own, tables, alone);
        Ok(())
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
        let size = job.size();
        self.queue.put(place, job, size);
        self.finish(place)
    }

    /// The answer to `decide`, whose word was to `commit` or not.
    pub fn decided(&self, place: &Place, commit: bool) -> Answer {
        let answer = self.finish(place);
        if let (true, Ok(_), Some(work)) = (commit, &answer.number, &answer.work) {
            work.tell();
        }
        answer
    }

    /// Wait until the job that has this place is done, or do it.
    fn finish(&self, place: &Place) -> Answer {
        self.queue.finish(place, |jobs, answers| {
            // Those who queue behind would wait for ever for a leader that
            // is gone, and nobody knows what it left in the store.
            catch_unwind(AssertUnwindSafe(|| self.lead(jobs, answers))).unwrap_or_else(|_| {
                self.host.die("the thread that commits died of a fault in MySup");
                std::process::abort()
            })
        })
    }

    // -- tables -----------------------------------------------------------

    fn names(&self) -> MutexGuard<'_, Names> {
        self.names.lock().unwrap()
    }

    pub fn table(&self, name: &str) -> Option<Arc<Table>> {
        self.names().tables.get(name).cloned()
    }

    /// Make a table with an index for each of `ends`, which say where each of its
    /// columns ends in a key: the primary key's first. `auto` is its first
    /// AUTO_INCREMENT value. Over a table of that name only to `replace` it, empty.
    pub fn create(
        &self,
        name: &str,
        ends: &[&[u16]],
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
        if let Some(old) = &old {
            self.may_go(old)?;
        }
        let next = number_indexes(first, ends.len())?;
        let indexes = (first..next).zip(ends).map(|(id, ends)| Index::new(id, ends)).collect();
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
            self.purge.add(old.ids());
        }
        Ok(())
    }

    pub fn drop_table(&self, name: &str) -> Result<(), Refusal> {
        let _defining = self.defining.lock().unwrap();
        let table = self.table(name).ok_or(Refusal::Absent)?;
        self.may_go(&table)?;
        let mut writes = vec![Write::Delete(dict::table_key(name))];
        drop_writes(&table, &mut writes);
        self.must_write(writes)?;
        self.names().tables.remove(name);
        self.purge.add(table.ids());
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
            self.may_go(table)?;
            writes.push(Write::Delete(dict::table_key(name)));
            drop_writes(table, &mut writes);
        }
        self.must_write(writes)?;
        self.names().tables.retain(|name, _| !gone.contains_key(name));
        for table in gone.values() {
            self.purge.add(table.ids());
        }
        Ok(())
    }

    /// Whether nobody was promised anything about the table.
    fn may_go(&self, table: &Table) -> Res<()> {
        if self.prepared.have_changed(table.primary().id) {
            return Err("a prepared XA transaction has changed the table".to_string());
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

    /// How often a commit was gone then. Whoever was waiting for it was not answered.
    pub(super) fn undone(&self) -> u64 {
        self.undone.load(Ordering::Relaxed)
    }

    /// Prepared transactions that are not decided.
    pub fn prepared_now(&self) -> usize {
        self.slots.used()
    }

    /// How often something that others could see was lost.
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }

    /// Dropped indexes whose keys are not all deleted. For tests, and for
    /// whoever wonders where the space is.
    pub fn purging(&self) -> usize {
        self.purge.state().ids.len()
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
        let to = past(&Index::new(id, &[]).prefix).ok_or("an index past the last")?;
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

/// The number after those of `n` new indexes.
fn number_indexes(first: u32, n: usize) -> Res<u32> {
    let next = first.checked_add(n as u32).filter(|next| *next <= log::RESERVED);
    next.ok_or("the store has no more numbers for new indexes".to_string())
}

fn drop_writes(table: &Table, writes: &mut Vec<Write>) {
    let id = table.primary().id;
    writes.push(Write::Delete(dict::tally_key(id)));
    for index in &table.indexes {
        writes.push(Write::Delete(dict::counts_key(index.id)));
        writes.push(Write::Put(dict::dropped_key(index.id), vec![1]));
    }
}

impl Purge {
    fn state(&self) -> MutexGuard<'_, Dropped> {
        self.state.lock().unwrap()
    }

    fn add(&self, ids: impl IntoIterator<Item = u32>) {
        self.state().ids.extend(ids);
        self.wake.notify_all();
    }

    /// The server's log has something to delete.
    fn log(&self) {
        self.state().log = true;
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
            if std::mem::take(&mut state.log) {
                return Next::Log;
            }
            let (now, waited) = self.wake.wait_timeout(state, QUIET).unwrap();
            if waited.timed_out() {
                return Next::Nothing;
            }
            state = now;
        }
    }

    /// Wait. False where it is told to stop.
    fn pause(&self, long: Duration) -> bool {
        let until = Instant::now() + long;
        let mut state = self.state();
        while !state.stop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            state = self.wake.wait_timeout(state, left).unwrap().0;
        }
        false
    }

    fn stops(&self) -> bool {
        self.state().stop
    }
}

enum Next {
    Index(u32),
    Log,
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
            Next::Log => {
                let Some(store) = store.upgrade() else {
                    return;
                };
                match store.purge_log(|| !purge.stops()) {
                    Ok(deleted) => held += deleted,
                    Err(why) => {
                        let what =
                            format!("purging the binary log failed, and is tried again: {why}");
                        store.host.log(Level::Warning, &what);
                        drop(store);
                        purge.pause(Duration::from_secs(10));
                        purge.log();
                    }
                }
            }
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
    let mut from = Index::new(id, &[]).prefix;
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
pub mod tests;
