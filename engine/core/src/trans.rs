//! A transaction: what it reads by, what it has locked, what it has changed.
//!
//! It has up to two reading handles. One holds its view, the state every plain
//! read sees; the other reads the newest state, which is what a row is locked
//! and changed in. What it has changed itself goes before either.
//!
//! One thread uses a transaction at a time. The one thing others may do to it
//! is wake it from a wait, and that they do by its `Owner`.

use std::ops::Bound;
use std::sync::Arc;
use std::time::{Duration, Instant};

use supdb::Reader;

use crate::buffer::{Change, Savepoint, NUMBER};
use crate::dict::Table;
use crate::key::{past, Key};
use crate::layout::{Layout, OWN};
use crate::locks::{Client, For, Mode, Owner, Patience, Refused, Taken};
use crate::prepared::{Alone, Record};
use crate::run::{says, weigh, Grown};
use crate::stats::possible;
use crate::store::log::Entry;
use crate::store::{estimate, own, text, Handle, Look, Place, Store, Work};

/// How long a view is held, once a plain read has taken one. While it is held,
/// a row that somebody changed since is not to be locked: that is a conflict.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Isolation {
    /// For a statement.
    Committed,
    /// To the transaction's end.
    Repeatable,
}

/// Why a call did not do what it was asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stop {
    /// Somebody else has the row, and the time to wait is up. The statement
    /// fails; the transaction goes on.
    Timeout,
    /// A cycle of waits. The transaction is undone, all of it.
    Deadlock,
    /// The row was changed since the view was taken. The transaction is
    /// undone, all of it.
    Changed,
    /// The session was told to stop while it waited.
    Killed,
    /// The transaction was undone before this call.
    Undone,
    /// The table is newer than the view.
    NewTable,
    /// The key has a row.
    Duplicate,
    /// The transaction holds as much as it may.
    Full,
    /// The store holds what it should not.
    Damaged(String),
    Failed(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Failed(why)
    }
}

/// How a read is meant.
#[derive(Clone, Copy)]
pub struct Want {
    /// Lock each row that is read, and read it as it is now.
    pub lock: Option<Mode>,
    /// How long to wait for one that somebody else has.
    pub most: Duration,
    /// Rather pass over it.
    pub skip: bool,
}

impl Want {
    pub const PLAIN: Want = Want { lock: None, most: Duration::ZERO, skip: false };
}

/// A row under a key that is locked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum There {
    Nothing,
    /// The transaction's own, not committed yet.
    Own,
    /// The store's, with the number of the commit that wrote it.
    Stored(u64),
}

/// Rows on their way into a table that nobody else can open yet.
struct Copying {
    table: Arc<Table>,
    /// Nobody can write to what the statement reads.
    still: bool,
    /// Rows since the last commit.
    rows: usize,
}

/// It is prepared: it waits to be told whether to commit.
struct Promise {
    /// What it is written down as. None where it has changed nothing.
    record: Option<Record>,
    name: Vec<u8>,
    /// It is the client's own two-phase commit, and can outlive the session.
    own: bool,
    /// The word to commit is in the line already.
    given: bool,
}

pub struct Trans {
    pub store: Arc<Store>,
    client: Box<dyn Client>,
    pub owner: Arc<Owner>,
    place: Place,
    pub work: Box<Work>,
    now: Handle,
    view: Handle,
    /// While a view is held: the last commit known to be in it.
    seen: Option<u64>,
    isolation: Isolation,
    /// It has begun, and has not ended.
    active: bool,
    /// It was undone in the middle, and the server has not said so yet.
    undone: bool,
    locked: Vec<Key>,
    /// Bytes of those keys that lie elsewhere.
    locked_heap: usize,
    /// For each cursor whose last read took a lock that nothing else has met
    /// since: the cursor, and where in `locked` that is. The server may say
    /// that it has no use for the row, and then the lock goes: not at once,
    /// but after other cursors have read on.
    loose: Vec<(u64, usize)>,
    copying: Option<Copying>,
    promise: Option<Promise>,
    /// It is not prepared, and its commit is in the line already.
    queued: bool,
    /// Runs that grew, to be looked at before the commit: the length of the names
    /// in them, and whether the row is a new one.
    grown: Vec<(Key, usize, bool)>,
    /// The last look at one went to the disk.
    waited: bool,
    /// How many runs were looked at, and how many of them were read whole to see
    /// whether they want a fold.
    #[cfg(test)]
    looked: usize,
    #[cfg(test)]
    read_whole: usize,
    /// Every look goes to the disk, as far as this transaction knows.
    #[cfg(test)]
    far: bool,
    dice: u32,
    /// Bytes the changes and the locks may take.
    most: usize,
    /// The number of the last commit, and the last conflict: its key, the
    /// view's number and the store's.
    #[cfg(test)]
    number: u64,
    #[cfg(test)]
    met: Option<(Vec<u8>, u64, u64)>,
}

/// What a lock takes, roughly: its key here, its key and its owner there.
const LOCK: usize = 128;
/// One change in so many is followed by a look at how the run has grown.
const LOOKS: u32 = 8;
/// Records of a run that is looked at each of those times.
const EACH_TIME: u64 = 64;
/// A look that takes this long has gone to the disk.
const WAITED: Duration = Duration::from_micros(30);
/// And then only one in so many of the runs is looked at that have new rows and no
/// other changes. Nothing else that an insert does has to read from the disk. And a
/// new row leaves no record that says nothing more, as one does that leaves a run.
const WAITING: u32 = 8;

fn roll(dice: &mut u32) -> u32 {
    *dice ^= *dice << 13;
    *dice ^= *dice >> 17;
    *dice ^= *dice << 5;
    *dice
}
/// Rows a copy puts between commits.
const COPIED: usize = 10_000;
/// For a lock that is no cursor's.
const NOBODY: u64 = 0;

/// The number behind a row's image.
pub fn number_of(value: &[u8]) -> Option<u64> {
    let (_, tail) = value.split_last_chunk::<NUMBER>()?;
    let mut word = [0; 8];
    word[..NUMBER].copy_from_slice(tail);
    Some(u64::from_le_bytes(word))
}

pub const SHORT: &str = "a row is cut short";

/// The number of the row under `key`, as `reader` sees it.
fn number_at(reader: &Reader, key: &[u8]) -> Result<Option<u64>, Stop> {
    let mut found = None;
    reader.read_all(key, |v| found = Some(number_of(v))).map_err(text)?;
    match found {
        Some(None) => Err(Stop::Damaged(SHORT.to_string())),
        Some(number) => Ok(number),
        None => Ok(None),
    }
}

/// The row under `key`, as `reader` sees it: its image to `out`, and its
/// number answered.
fn row_at(
    reader: &Reader,
    layout: &Layout,
    key: &[u8],
    out: &mut [u8],
) -> Result<Option<u64>, Stop> {
    let mut found = None;
    let mut wrong = None;
    reader
        .read_all(key, |v| match number_of(v) {
            Some(number) => {
                let image = &v[..v.len() - NUMBER];
                match layout.give(number, image, out) {
                    Ok(()) => found = Some(number),
                    Err(stop) => wrong = Some(stop),
                }
            }
            None => wrong = Some(Stop::Damaged(SHORT.to_string())),
        })
        .map_err(text)?;
    match wrong {
        Some(stop) => Err(stop),
        None => Ok(found),
    }
}

/// That a row's key, and its keys in the secondary indexes that `which` has
/// bits for, `each` of every one, are of this table and as long as its keys
/// are.
fn checked(table: &Table, key: &[u8], which: u64, runs: &[u8], each: usize) -> Result<(), Stop> {
    let primary = table.primary();
    let mut good = key.len() == primary.key_len() && key.starts_with(&primary.prefix);
    let mut runs = runs;
    for (i, index) in table.indexes[1..].iter().enumerate() {
        for _ in 0..if which >> i & 1 == 1 { each } else { 0 } {
            good = good && runs.len() >= index.key_len() && runs.starts_with(&index.prefix);
            if !good {
                break;
            }
            runs = &runs[index.key_len()..];
        }
    }
    if good && runs.is_empty() {
        return Ok(());
    }
    Err(Stop::Failed("a row's keys are not of this table".to_string()))
}

impl Trans {
    pub fn new(store: Arc<Store>, client: Box<dyn Client>) -> Trans {
        let owner = Arc::new(Owner::another(client.session()));
        let id = owner.id();
        Trans {
            store,
            client,
            owner,
            place: Place::default(),
            work: Box::default(),
            now: Handle::default(),
            view: Handle::default(),
            seen: None,
            isolation: Isolation::Repeatable,
            active: false,
            undone: false,
            locked: Vec::new(),
            locked_heap: 0,
            loose: Vec::new(),
            copying: None,
            promise: None,
            queued: false,
            grown: Vec::new(),
            waited: false,
            #[cfg(test)]
            read_whole: 0,
            #[cfg(test)]
            looked: 0,
            #[cfg(test)]
            far: false,
            dice: id as u32 | 1,
            most: usize::MAX,
            #[cfg(test)]
            number: 0,
            #[cfg(test)]
            met: None,
        }
    }

    // -- a transaction's life ---------------------------------------------

    /// A statement begins, and with it a transaction if none is open. `alone`
    /// says that the statement is all of it.
    pub fn begin(&mut self, isolation: Isolation, alone: bool, most: usize) {
        // The server had a failure of its own after it had given the word, and
        // did not come back for the answer.
        if self.committing() {
            let _ = self.decided(true, false);
        } else if self.queued {
            let _ = self.commit_and(false);
        }
        if !self.active {
            self.active = true;
            self.isolation = isolation;
            self.work.buffer.begin(alone);
            self.work.began = self.store.lost();
        }
        self.most = most;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Whether there is anything to commit.
    pub fn has_changes(&self) -> bool {
        !self.work.buffer.is_empty()
    }

    /// A statement has ended and stays, or is undone, and the transaction goes
    /// on. Its locks stay either way.
    pub fn end_statement(&mut self, undo: bool) {
        self.loose.clear();
        if undo {
            self.work.buffer.undo_statement();
        }
        self.work.buffer.statement();
        if self.isolation == Isolation::Committed {
            self.end_view();
        }
    }

    pub fn savepoint(&mut self) -> Savepoint {
        self.work.buffer.savepoint()
    }

    pub fn back_to(&mut self, savepoint: Savepoint) {
        if !self.undone {
            self.work.buffer.back_to(savepoint);
        }
    }

    pub fn forget(&mut self, savepoint: Savepoint) {
        self.work.buffer.forget(savepoint);
    }

    /// End the transaction: everything it changed on the device and to be
    /// seen, or, where that fails, nothing. Of a prepared one only to be seen, if
    /// it is not to `sync`: the server has it in a log of its own then, and keeps
    /// that until `Store::reach` has answered.
    pub fn commit_and(&mut self, sync: bool) -> Result<(), Stop> {
        if self.promise.is_some() {
            return self.decided(true, sync);
        }
        // The view first: the store keeps for it what others replace, and a
        // commit may take a while.
        self.end_view();
        let result = match std::mem::take(&mut self.queued) {
            true => self.write_done().map_err(|e| if self.undone { Stop::Undone } else { e }),
            false if self.undone => Err(Stop::Undone),
            false => self.write_out(),
        };
        race!();
        self.end();
        result
    }

    pub fn commit(&mut self) -> Result<(), Stop> {
        self.commit_and(false)
    }

    /// Undo the transaction. One that has had the word to commit is committed
    /// all the same: the server has it in its log.
    pub fn rollback(&mut self) {
        if self.promise.is_some() {
            let commit = self.committing();
            let _ = self.decided(commit, false);
            return;
        }
        if self.queued {
            let _ = self.commit_and(false);
            return;
        }
        self.end();
    }

    // -- in two phases -------------------------------------------------------

    /// Promise that a commit will succeed, whatever happens until then. `name` is
    /// what the store knows the transaction by after a crash, and, if it is the
    /// client's `own`, after its session has ended. One that has changed nothing
    /// is not written down, and nobody finds it then.
    pub fn prepare(&mut self, name: &[u8], own: bool) -> Result<(), Stop> {
        self.alive()?;
        if self.promise.is_some() {
            return Err(Stop::Failed("the transaction is prepared already".to_string()));
        }
        self.end_view();
        let mut record = None;
        if self.has_changes() {
            self.look_at_grown();
            let work = std::mem::take(&mut self.work);
            self.client.wait_begins(For::Commit);
            let (done, work) = self.store.prepare(&self.place, name, own, work);
            self.client.wait_ends(For::Commit);
            self.work = work.unwrap_or_default();
            record = Some(done.map_err(Stop::Failed)?);
            if own {
                let tables = self.work.tables.iter().map(|t| t.primary().id).collect();
                self.store.prepared.hold(name, own, tables);
            }
        }
        self.promise = Some(Promise { record, name: name.to_vec(), own, given: false });
        Ok(())
    }

    pub fn is_prepared(&self) -> bool {
        self.promise.is_some()
    }

    /// Whether it has had the word to commit, and nobody has come for the answer.
    fn committing(&self) -> bool {
        self.promise.as_ref().is_some_and(|p| p.given)
    }

    /// The word to commit, in the order of the server's log: it takes its place in
    /// the line, and nothing is waited for. From whatever thread writes that log,
    /// while the session waits for it. Of a transaction that is not prepared it is
    /// nothing.
    pub fn commit_in_order(&mut self) {
        if let Some(Promise { record: Some(record), given, .. }) = &mut self.promise {
            if !std::mem::replace(given, true) {
                let work = std::mem::take(&mut self.work);
                self.store.decide(&self.place, *record, work, true, false);
            }
        }
    }

    /// The same where the store keeps the server's log, and `entry` is what that has
    /// of this transaction: it and the changes are one commit. `commit` has to
    /// follow. The transaction is not prepared: the log of one that is the server
    /// writes by itself.
    pub fn commit_logged(&mut self, entry: Box<Entry>) {
        assert!(self.promise.is_none() && !self.queued, "its commit is in the line already");
        self.look_at_grown();
        let mut work = std::mem::take(&mut self.work);
        work.log = Some(entry);
        if self.undone {
            // So that it is refused, and with it what the log would have said.
            work.began = u64::MAX;
        }
        self.store.put_commit(&self.place, work);
        self.queued = true;
    }

    /// The same where others go on with what this has done, and do not wait for
    /// `commit`: when this has answered, the commit is not refused any more. It is
    /// waited for here where that cannot be known before.
    pub fn commit_surely(&mut self, mut entry: Box<Entry>) -> Result<(), Stop> {
        let sound = !self.undone && self.work.began == self.store.lost();
        let sure = sound && self.store.log_sure(&mut entry, self.work.buffer.to_write());
        self.commit_logged(entry);
        if sure {
            return Ok(());
        }
        self.commit()
    }

    /// Whether that was called, and `commit` has not followed yet.
    pub fn is_queued(&self) -> bool {
        self.queued
    }

    /// The word on a prepared transaction, unless it was given, and its end.
    fn decided(&mut self, commit: bool, sync: bool) -> Result<(), Stop> {
        let Promise { record, name, own, given } = self.promise.take().unwrap();
        let mut result = Ok(());
        let known = own && record.is_some();
        if let Some(record) = record {
            if !given {
                let work = std::mem::take(&mut self.work);
                self.store.decide(&self.place, record, work, commit, sync || own);
            }
            self.client.wait_begins(For::Commit);
            let answer = self.store.decided(&self.place, commit);
            self.client.wait_ends(For::Commit);
            self.work = answer.work.unwrap_or_default();
            #[cfg(test)]
            if let Ok(number) = answer.number {
                self.number = number;
            }
            result = answer.number.map(|_| ()).map_err(Stop::Failed);
            if given && sync && result.is_ok() {
                result = self.store.reach(true).map_err(Stop::Failed);
            }
        }
        race!();
        self.end();
        if known {
            self.store.prepared.forget(&name);
        }
        result
    }

    /// The session ends, or goes on without its transaction. If that is prepared, and
    /// the client's own, it stays, with its locks, for whoever names it.
    pub fn leave(&mut self) {
        match self.promise.take_if(|p| p.own && !p.given) {
            Some(Promise { record: Some(record), name, own, .. }) => {
                let work = std::mem::take(&mut self.work);
                let tables = work.tables.iter().map(|t| t.primary().id).collect();
                self.loose.clear();
                self.locked_heap = 0;
                let locked = std::mem::take(&mut self.locked);
                let owner = self.owner.clone();
                owner.leave();
                self.store.prepared.leave(name, own, tables, Alone { record, work, owner, locked });
                self.end();
            }
            _ => self.rollback(),
        }
    }

    // -- a copy into a new table ------------------------------------------

    /// From here on rows put into `table`, which nobody else can open yet, take
    /// no locks and are committed every so often: what all of them would take
    /// in memory is without bound. `still` says that nobody can write to what
    /// the statement reads. Then it reads on in a new view after each of those
    /// commits, and the store need not keep for the old one all that is
    /// written here.
    pub fn begin_copy(&mut self, table: &Arc<Table>, still: bool) {
        self.copying = Some(Copying { table: table.clone(), still, rows: 0 });
    }

    /// The table has all its rows, and they are to be on the device when this
    /// answers. Where no copy was begun this is nothing: the server says it
    /// after every INSERT ... SELECT.
    pub fn end_copy(&mut self, table: &Arc<Table>) -> Result<(), Stop> {
        if !self.copies_into(table) {
            return Ok(());
        }
        self.alive()?;
        self.commit_copied()?;
        if table.tally(0).is_some() {
            // The plugin raises the AUTO_INCREMENT value after each row, so after
            // the commit that the last one filled.
            self.touch(table);
            self.write_work()?;
        }
        self.copying = None;
        // A view from before has only some of the rows.
        table.set_born(self.store.committed());
        Ok(())
    }

    /// The copy has failed, and the server will drop the table. Whether one was
    /// begun.
    pub fn abort_copy(&mut self, table: &Arc<Table>) -> bool {
        let began = self.copies_into(table);
        if began {
            self.copying = None;
        }
        began
    }

    fn copies_into(&self, table: &Arc<Table>) -> bool {
        self.copying.as_ref().is_some_and(|c| Arc::ptr_eq(&c.table, table))
    }

    /// Commit the rows copied so far, unless the statement has changed another
    /// table too, by a function it calls: that is not to be seen before the
    /// statement has ended well.
    fn commit_copied(&mut self) -> Result<(), Stop> {
        let Some(copying) = &mut self.copying else {
            return Ok(());
        };
        copying.rows = 0;
        if !matches!(&self.work.tables[..], [one] if Arc::ptr_eq(one, &copying.table)) {
            return Ok(());
        }
        if copying.still {
            self.end_view();
        }
        self.write_out()
    }

    /// The changes to the store, and the buffer empty behind them.
    fn write_out(&mut self) -> Result<(), Stop> {
        if self.work.buffer.is_empty() {
            self.work.clear();
            self.grown.clear();
            return Ok(());
        }
        self.write_work()
    }

    fn write_work(&mut self) -> Result<(), Stop> {
        self.look_at_grown();
        let work = std::mem::take(&mut self.work);
        self.store.put_commit(&self.place, work);
        self.write_done()
    }

    /// The answer to a commit that is in the line.
    fn write_done(&mut self) -> Result<(), Stop> {
        self.client.wait_begins(For::Commit);
        let answer = self.store.commit_done(&self.place);
        self.client.wait_ends(For::Commit);
        let mut work = answer.work.unwrap_or_default();
        work.clear();
        self.work = work;
        #[cfg(test)]
        if let Ok(number) = answer.number {
            self.number = number;
        }
        answer.number.map(|_| ()).map_err(Stop::Failed)
    }

    /// Let go of everything the transaction has. Its locks last: until then
    /// nobody reads what it wrote as a row they may rely on.
    fn end(&mut self) {
        self.work.clear();
        self.grown.clear();
        self.end_view();
        self.unlock_all();
        self.copying = None;
        self.active = false;
        self.undone = false;
    }

    /// A call of this transaction has died of a fault: what it has is not to be
    /// relied on.
    pub fn give_up(&mut self) {
        assert!(self.promise.is_none(), "what was promised is not to be undone");
        self.undo_all();
    }

    /// Undo everything, in the middle of a statement. Until the server says
    /// that the transaction is over, every call of it is refused.
    fn undo_all(&mut self) {
        self.end();
        self.active = true;
        self.undone = true;
    }

    fn alive(&self) -> Result<(), Stop> {
        if self.undone {
            return Err(Stop::Undone);
        }
        Ok(())
    }

    // -- the two handles --------------------------------------------------

    /// Take the view, if it is not taken yet.
    pub fn take_view(&mut self) -> Result<(), Stop> {
        if self.seen.is_some() {
            return Ok(());
        }
        // The number first: the view has that commit, then, and at most a few
        // more. The other way round it could lack one it is said to have.
        let seen = self.store.committed();
        race!();
        self.store.handle(&self.view)?.snapshot();
        self.seen = Some(seen);
        Ok(())
    }

    fn end_view(&mut self) {
        if self.seen.take().is_some() {
            // Taken back, it holds nothing any more.
            if let Ok(view) = self.view.look() {
                view.release();
            }
        }
    }

    /// Whether a view, if there is one, is of a time when the table was there.
    fn seen_by_view(&self, table: &Table, index: usize) -> Result<(), Stop> {
        match self.seen {
            Some(seen) if !table.whole_in(seen, index) => Err(Stop::NewTable),
            _ => Ok(()),
        }
    }

    /// The handle that reads the newest state, for a row that is locked, or for
    /// a page of which only the commits published before this must be in it.
    fn newest(&self) -> Result<Look<'_>, Stop> {
        Ok(self.store.handle(&self.now)?)
    }

    fn view(&self) -> Result<Look<'_>, Stop> {
        Ok(self.view.look()?)
    }

    /// A scan of an index of `table` is about to read a page: whether by the view,
    /// and the last commit that is known to be in what it will read. Rows that are to
    /// be locked are found by the view too where one is held.
    pub fn scans(
        &mut self,
        table: &Table,
        index: usize,
        locking: bool,
    ) -> Result<(bool, u64), Stop> {
        self.alive()?;
        if !locking {
            self.take_view()?;
        }
        self.seen_by_view(table, index)?;
        if let Some(seen) = self.seen {
            return Ok((true, seen));
        }
        // The number first, as for a view.
        let as_of = self.store.committed();
        race!();
        self.newest()?;
        Ok((false, as_of))
    }

    /// The handle `scans` named.
    pub fn reader(&self, by_view: bool) -> Result<Look<'_>, Stop> {
        if by_view {
            self.view()
        } else {
            self.newest()
        }
    }

    // -- locks ------------------------------------------------------------

    /// Lock a key for the cursor `by`, or for `NOBODY`. False where somebody else
    /// has it and `want` is to pass over it then.
    pub fn lock(&mut self, by: u64, key: &[u8], mode: Mode, want: &Want) -> Result<bool, Stop> {
        Ok(self.take_lock(by, key, mode, want)?.is_some())
    }

    fn take_lock(
        &mut self,
        by: u64,
        key: &[u8],
        mode: Mode,
        want: &Want,
    ) -> Result<Option<Taken>, Stop> {
        // What the cursor's last read took is there to stay.
        self.loose.retain(|l| l.0 != by);
        let patience = Patience {
            most: if want.skip { Duration::ZERO } else { want.most },
            weight: (self.work.buffer.changed_rows() + self.locked.len()) as u64,
            client: &*self.client,
        };
        match self.store.locks.take(&self.owner, key, mode, &patience) {
            Ok(Taken::New) => {
                let key = Key::new(key);
                self.locked_heap += key.heap();
                self.loose.push((by, self.locked.len()));
                self.locked.push(key);
                if self.held() > self.most {
                    self.unlock(by);
                    return Err(Stop::Full);
                }
                Ok(Some(Taken::New))
            }
            Ok(taken) => {
                // Met again, whoever took it.
                let locked = &self.locked;
                self.loose.retain(|l| locked[l.1][..] != *key);
                Ok(Some(taken))
            }
            Err(Refused::Timeout) if want.skip => Ok(None),
            Err(Refused::Timeout) => Err(Stop::Timeout),
            Err(Refused::Killed) => Err(Stop::Killed),
            Err(Refused::Deadlock) => {
                self.undo_all();
                Err(Stop::Deadlock)
            }
        }
    }

    /// The row the cursor read last was not wanted after all: let its lock go,
    /// if that read took it and nothing has met it since.
    pub fn unlock(&mut self, by: u64) {
        let Some(i) = self.loose.iter().position(|l| l.0 == by) else {
            return;
        };
        let (_, at) = self.loose.swap_remove(i);
        let key = self.locked.swap_remove(at);
        let moved = self.locked.len();
        if let Some(l) = self.loose.iter_mut().find(|l| l.1 == moved) {
            l.1 = at;
        }
        self.locked_heap -= key.heap();
        self.store.locks.release(&self.owner, &key);
    }

    fn unlock_all(&mut self) {
        for key in &self.locked {
            self.store.locks.release(&self.owner, key);
        }
        self.locked.clear();
        self.loose.clear();
        self.locked_heap = 0;
        if self.locked.capacity() > 1 << 12 {
            self.locked = Vec::new();
        }
    }

    /// Whether the session was told to stop: for what takes long and does not
    /// wait for anybody.
    pub fn killed(&self) -> bool {
        self.client.killed()
    }

    /// Locks held.
    pub fn locks(&self) -> usize {
        self.locked.len()
    }

    /// Bytes the transaction holds, roughly.
    fn held(&self) -> usize {
        self.work.buffer.size() + self.locked.len() * LOCK + self.locked_heap * 2
    }

    /// Whether a locked row, whose number is `newest` now, is the row that the
    /// view has. If not the transaction is undone.
    fn unchanged(&mut self, key: &[u8], newest: Option<u64>) -> Result<(), Stop> {
        let Some(seen) = self.seen else {
            return Ok(());
        };
        race!();
        // Whoever wrote the row last held its lock until their commit was
        // published. So one that is not published yet is of other rows.
        if newest.is_some_and(|n| n <= seen) || self.store.committed() == seen {
            return Ok(());
        }
        if number_at(&*self.view()?, key)? == newest {
            return Ok(());
        }
        Err(self.conflict(key))
    }

    /// The row under `key` is not the one that the view has.
    fn conflict(&mut self, _key: &[u8]) -> Stop {
        #[cfg(test)]
        {
            let seen = self.seen.expect("no conflict without a view");
            self.met = Some((_key.to_vec(), seen, self.store.committed()));
        }
        self.undo_all();
        Stop::Changed
    }

    // -- rows -------------------------------------------------------------

    /// The row under a primary key, for the cursor `by`: its image to `out`.
    /// Whether there is one.
    pub fn get(
        &mut self,
        by: u64,
        table: &Table,
        key: &[u8],
        want: &Want,
        out: &mut [u8],
    ) -> Result<bool, Stop> {
        self.alive()?;
        if want.lock.is_none() {
            // The first plain read takes the view, whatever it finds.
            self.take_view()?;
        }
        self.seen_by_view(table, 0)?;
        let Some(mode) = want.lock else {
            return match self.work.buffer.get(key) {
                Some(change) => {
                    self.own(table, change, Some(out)).map(|there| there != There::Nothing)
                }
                None => Ok(row_at(&*self.view()?, &table.layout, key, out)?.is_some()),
            };
        };
        if !self.lock(by, key, mode, want)? {
            return Ok(false);
        }
        let there = self.get_locked(table, key, Some(out))? != There::Nothing;
        if !there && self.isolation == Isolation::Committed {
            // Nothing is there to be kept as it is.
            self.unlock(by);
        }
        Ok(there)
    }

    /// The row under a key that is locked, its image to `out` where that is
    /// asked for.
    pub fn get_locked(
        &mut self,
        table: &Table,
        key: &[u8],
        out: Option<&mut [u8]>,
    ) -> Result<There, Stop> {
        if let Some(change) = self.work.buffer.get(key) {
            return self.own(table, change, out);
        }
        race!();
        let now = self.newest()?;
        let newest = match out {
            Some(out) => row_at(&now, &table.layout, key, out)?,
            None => number_at(&now, key)?,
        };
        drop(now);
        self.unchanged(key, newest)?;
        Ok(newest.map_or(There::Nothing, There::Stored))
    }

    /// A row of a page that is locked now. The page had it with `number`, in
    /// the state of `as_of` or later, `by_view` or not: false where that may not
    /// be the row any more and it has to be read again.
    pub fn still(
        &mut self,
        key: &[u8],
        number: u64,
        by_view: bool,
        as_of: u64,
    ) -> Result<bool, Stop> {
        race!();
        if self.store.committed() == as_of {
            return Ok(true);
        }
        // A page from before there was a view says nothing of what that has.
        if !by_view {
            return Ok(false);
        }
        // The page is of the view: any other number is a conflict.
        let newest = number_at(&*self.newest()?, key)?;
        if newest == Some(number) {
            return Ok(true);
        }
        Err(self.conflict(key))
    }

    fn own(&self, table: &Table, change: Change, out: Option<&mut [u8]>) -> Result<There, Stop> {
        if !matches!(change, Change::Row { .. }) {
            return Ok(There::Nothing);
        }
        if let Some(out) = out {
            table.layout.give(OWN, self.work.buffer.image(change), out)?;
        }
        Ok(There::Own)
    }

    fn room_for(&self, more: usize) -> Result<(), Stop> {
        if self.held() + more > self.most {
            return Err(Stop::Full);
        }
        Ok(())
    }

    /// A new row. `runs` is its keys in the secondary indexes, one behind the
    /// other. Where its primary key has a row, that one stays locked as `found`
    /// says, and nothing is put.
    pub fn insert(
        &mut self,
        table: &Arc<Table>,
        key: &[u8],
        image: &[u8],
        runs: &[u8],
        found: Mode,
        most: Duration,
    ) -> Result<(), Stop> {
        self.alive()?;
        self.room_for(image.len())?;
        checked(table, key, u64::MAX, runs, 1)?;
        let copying = self.copies_into(table);
        let there = if !copying {
            self.lock_new(table, key, found, most)?
        } else if let Some(change) = self.work.buffer.get(key) {
            matches!(change, Change::Row { .. })
        } else {
            number_at(&*self.newest()?, key)?.is_some()
        };
        if there {
            return Err(Stop::Duplicate);
        }
        self.touch(table);
        self.work.buffer.put_row(key, image, false);
        let name = &key[table.primary().prefix.len()..];
        let mut runs = runs;
        for index in &table.indexes[1..] {
            let (run, rest) = runs.split_at(index.key_len());
            self.entry(run, name, true, true);
            runs = rest;
        }
        if copying {
            let copying = self.copying.as_mut().unwrap();
            copying.rows += 1;
            if copying.rows == COPIED {
                self.commit_copied()?;
            }
        }
        Ok(())
    }

    /// A row that this transaction has read under a lock, changed. `changed` has
    /// bit i set where its key in secondary index i + 1 is another, and `runs`
    /// has the old key and the new one of each of those. `new_key` where its
    /// primary key changes, and then every bit is set: the row's name is in
    /// every run.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        table: &Arc<Table>,
        key: &[u8],
        new_key: Option<&[u8]>,
        image: &[u8],
        changed: u64,
        runs: &[u8],
        most: Duration,
    ) -> Result<(), Stop> {
        self.alive()?;
        self.room_for(image.len())?;
        checked(table, key, changed, runs, 2)?;
        if let Some(new_key) = new_key {
            checked(table, new_key, changed, runs, 2)?;
            if changed.count_ones() as usize != table.indexes.len() - 1 {
                return Err(Stop::Failed("a row moves, and its index entries do not".to_string()));
            }
        }
        self.relied_on(key)?;
        if let Some(new_key) = new_key {
            if self.lock_new(table, new_key, Mode::Shared, most)? {
                return Err(Stop::Duplicate);
            }
        }
        self.touch(table);
        match new_key {
            None => self.work.buffer.put_row(key, image, true),
            Some(new_key) => {
                self.work.buffer.delete_row(key);
                self.work.buffer.put_row(new_key, image, false);
            }
        }
        let skip = table.primary().prefix.len();
        let mut runs = runs;
        for (i, index) in table.indexes[1..].iter().enumerate() {
            if changed >> i & 1 == 0 {
                continue;
            }
            let (old, rest) = runs.split_at(index.key_len());
            let (new, rest) = rest.split_at(index.key_len());
            self.entry(old, &key[skip..], false, false);
            self.entry(new, &new_key.unwrap_or(key)[skip..], true, false);
            runs = rest;
        }
        Ok(())
    }

    /// A row that this transaction has read under a lock, deleted. `runs` as for
    /// `insert`.
    pub fn delete(&mut self, table: &Arc<Table>, key: &[u8], runs: &[u8]) -> Result<(), Stop> {
        self.alive()?;
        self.room_for(0)?;
        checked(table, key, u64::MAX, runs, 1)?;
        self.relied_on(key)?;
        self.touch(table);
        self.work.buffer.delete_row(key);
        let name = &key[table.primary().prefix.len()..];
        let mut runs = runs;
        for index in &table.indexes[1..] {
            let (run, rest) = runs.split_at(index.key_len());
            self.entry(run, name, false, false);
            runs = rest;
        }
        Ok(())
    }

    /// Lock a key for a row that is to go there. Whether one is there already:
    /// that is locked as `found` says then. Whatever comes of it, the lock
    /// stays.
    ///
    /// A row that is there and to be locked shared is not waited for while
    /// others only keep it as it is.
    fn lock_new(
        &mut self,
        table: &Table,
        key: &[u8],
        found: Mode,
        most: Duration,
    ) -> Result<bool, Stop> {
        let wait = Want { lock: None, most, skip: false };
        let mut taken = None;
        if found == Mode::Shared {
            let at_once = Want { skip: true, ..wait };
            taken = self.take_lock(NOBODY, key, Mode::Exclusive, &at_once)?;
            if taken.is_none() {
                self.lock(NOBODY, key, Mode::Shared, &wait)?;
                if self.get_locked(table, key, None)? != There::Nothing {
                    return Ok(true);
                }
                // Not raised: two who both hold it would wait for each other.
                self.unlock(NOBODY);
            }
        }
        if taken.is_none() {
            taken = self.take_lock(NOBODY, key, Mode::Exclusive, &wait)?;
        }
        let there = self.get_locked(table, key, None)? != There::Nothing;
        if there && found == Mode::Shared && taken != Some(Taken::Had) {
            self.store.locks.lower(&self.owner, key);
        }
        Ok(there)
    }

    /// The row is locked, exclusively, since it was read. Changed without that
    /// it could be another by now, and somebody's change be lost.
    fn relied_on(&mut self, key: &[u8]) -> Result<(), Stop> {
        let at_once = Want { lock: None, most: Duration::ZERO, skip: true };
        let before = self.locked.len();
        if self.lock(NOBODY, key, Mode::Exclusive, &at_once)? && self.locked.len() == before {
            return Ok(());
        }
        self.unlock(NOBODY);
        Err(Stop::Failed("a change of a row that was not locked".to_string()))
    }

    fn touch(&mut self, table: &Arc<Table>) {
        if !self.work.tables.iter().any(|t| Arc::ptr_eq(t, table)) {
            self.work.tables.push(table.clone());
        }
    }

    /// A row comes to a run or leaves it. `new`: it was in none before.
    fn entry(&mut self, run: &[u8], name: &[u8], has: bool, new: bool) {
        self.work.buffer.set_entry(run, name, has);
        if roll(&mut self.dice).is_multiple_of(LOOKS) {
            self.grown.push((Key::new(run), name.len(), new));
        }
    }

    /// Ask for a fold of the runs that have grown enough: of those that are
    /// noted, each looked at once.
    ///
    /// A look at a run passes over the records since its last fold, and before
    /// a long run is folded again there may be a hundred thousand. So the longer
    /// it is the more seldom it is looked at, and that costs each change the
    /// same.
    fn look_at_grown(&mut self) {
        let mut grown = std::mem::take(&mut self.grown);
        grown.sort_unstable();
        for noted in grown.chunk_by(|a, b| a.0 == b.0) {
            let (key, width, _) = &noted[0];
            let seldom = self.waited && noted.iter().all(|(.., new)| *new);
            let each = if seldom { WAITING } else { 1 };
            if !roll(&mut self.dice).is_multiple_of(each) {
                continue;
            }
            let roll = u64::from(roll(&mut self.dice));
            let Ok(now) = self.store.handle(&self.now) else {
                break;
            };
            let began = Instant::now();
            let Ok(records) = now.count(key) else {
                continue;
            };
            self.waited = began.elapsed() > WAITED;
            #[cfg(test)]
            {
                self.waited = self.far;
                self.looked += 1;
            }
            if roll % records.max(1) >= noted.len() as u64 * u64::from(each) * EACH_TIME {
                continue;
            }
            #[cfg(test)]
            {
                self.read_whole += 1;
            }
            // What this transaction is about to write to it, roughly.
            let own = (noted.len() - 1) * LOOKS as usize + 1;
            let mut run = Grown { folded: 0, loose: own };
            if now.read_all(key, |record| run.add(record, *width)).is_ok() && run.wants_fold() {
                self.work.folds.push((key.clone(), *width));
            }
        }
    }

    // -- index entries ----------------------------------------------------

    /// Whether the row `name` is in the run, in the newest state, without
    /// this transaction's changes.
    pub fn in_run(&mut self, run: &[u8], name: &[u8]) -> Result<bool, Stop> {
        let mut has = false;
        let now = self.newest()?;
        now.read_all(run, |record| has = says(record, name).unwrap_or(has)).map_err(text)?;
        Ok(has)
    }

    /// Whether this transaction put the row into the run, or took it out.
    pub fn own_entry(&self, run: &[u8], name: &[u8]) -> Option<bool> {
        if self.work.buffer.is_empty() {
            return None;
        }
        match self.work.buffer.get(&Key::joined(run, name)) {
            Some(Change::Entry { has, .. }) => Some(has),
            _ => None,
        }
    }

    /// About how many rows have keys of an index from `from` on, and below `to` where
    /// it is given: one at least. As the view has them where there is one, and it takes
    /// none.
    pub fn estimate(
        &mut self,
        table: &Table,
        at: usize,
        from: &[u8],
        to: Option<&[u8]>,
    ) -> Result<u64, Stop> {
        let index = &table.indexes[at];
        let (n, width) = (index.prefix.len(), usize::from(table.primary().width));
        let end = past(&index.prefix);
        let to = to.or(end.as_deref()).ok_or("an index past the last").map_err(str::to_string)?;
        // What begins with the index's number, and not the end of the index.
        let within = to.strip_prefix(&index.prefix[..]);
        let reader = match self.seen {
            Some(_) => self.view()?,
            None => self.newest()?,
        };
        // One key, with not too many rows: it is looked up. That takes less than to begin a
        // scan, and less than to ask what is known of it.
        let key = |to| possible(&from[n..], Some(to), index.width.into()) == Some(1);
        let whole = at > 0 && from.len() == n + usize::from(index.width);
        if whole && !index.stats.heavy() && within.is_some_and(key) {
            let mut rows = 0;
            reader.read_all(from, |record| rows += weigh(record, width)).map_err(text)?;
            let own = own(&self.work.buffer, from, Bound::Excluded(to));
            return Ok((rows.max(0) as u64).saturating_add_signed(own).max(1));
        }
        let look = |most| {
            let mut rows = 0;
            let keys = reader.scan_range(from, to, most, |_, record| {
                rows += if at == 0 { 1 } else { weigh(record, width) };
            });
            Ok::<_, Stop>((keys.map_err(text)?, rows.max(0) as u64))
        };
        let rows = table.rows().max(0) as u64;
        let found = estimate((at, index), &from[n..], within, rows, look)?;
        let own = own(&self.work.buffer, from, Bound::Excluded(to));
        Ok(found.saturating_add_signed(own).max(1))
    }

    /// Rows of a table as this transaction would count them.
    pub fn rows(&self, table: &Table) -> u64 {
        (table.rows() + self.work.buffer.moved(table.primary().id)).max(0) as u64
    }
}

impl Drop for Trans {
    fn drop(&mut self) {
        self.leave();
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod crowd;

#[cfg(test)]
mod history;

#[cfg(test)]
mod phases;
