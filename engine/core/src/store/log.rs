//! The server's binary log, kept in the store.
//!
//! What the log says of a transaction and what the transaction does to the tables
//! are one commit, with one sync. An event group is an entry, under the entry's
//! number, and the numbers go up by one. They lie above every index, so what is
//! new comes behind all else, and whoever reads on asks for the next number and
//! scans nothing.
//!
//! ```text
//! ff ff ff ff ff <number>              an entry
//! ff ff ff ff fe <id> <part>           a piece of a large one, written while its
//!                                      transaction ran
//! 00 b <file>      where a file begins: the number of its first entry, when it was
//!                  made, how large the one before it became, the GTID state then
//! 00 m <number>    the GTID state before that entry
//! 00 o <id>        there are pieces with this id: of the entry with that number, or,
//!                  where it says none, of nobody yet
//! 00 x <xid>       a transaction the log has by its name, until every engine has it
//! 00 g             every entry below this number is deleted
//! ```
//!
//! There are no files. But the server speaks of the log by a file and a place in it,
//! and purges it by files, so each entry says which file it is of and where in that
//! it begins, counted in the bytes a reader gets. The numbers have no gaps. The
//! places can have some: whoever commits gets a place first, and may fail then.
//!
//! What a GTID state is, only the server's side knows. Here it is bytes.

use std::sync::atomic::AtomicU32;

use super::commit::stage;
use super::*;
use crate::key::push_index;

/// The number of the index the entries are of, and that of their pieces. No table's
/// gets there (`Store::number_indexes`).
const ENTRIES: u32 = u32::MAX;
const PIECES: u32 = u32::MAX - 1;
/// The first number no index of a table may have.
pub const RESERVED: u32 = PIECES;

/// A GTID state is written down after so many bytes of the log, or so many times its
/// own size where that is more. A reader that looks for its place reads that much
/// for nothing at most, and so does a server that starts.
const MARK_EVERY: u64 = if SMALL { 1 << 10 } else { 1 << 20 };
const MARK_TIMES: u64 = 16;
/// Events of an entry that lie in it. More are written as pieces.
const WHOLE: usize = if SMALL { 1 << 10 } else { 1 << 20 };
const PIECE: usize = if SMALL { 300 } else { 256 << 10 };
/// So that a short test sees all of it.
const SMALL: bool = cfg!(any(test, power));

fn entry_key(number: u64) -> [u8; 13] {
    let mut key = [0xff; 13];
    key[1..5].copy_from_slice(&ENTRIES.to_be_bytes());
    key[5..].copy_from_slice(&number.to_be_bytes());
    key
}

/// What an entry's pieces are found by: the number of the last group when the store
/// was opened, and a count from there. A piece makes a group. So whoever opens the
/// store after one was written gets another first half.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Id(u64, u32);

impl Id {
    const LEN: usize = 12;
    fn bytes(self) -> [u8; Id::LEN] {
        let mut bytes = [0; Id::LEN];
        bytes[..8].copy_from_slice(&self.0.to_be_bytes());
        bytes[8..].copy_from_slice(&self.1.to_be_bytes());
        bytes
    }
    fn read(bytes: &[u8]) -> Option<Id> {
        let (first, second) = bytes.split_at_checked(8)?;
        let second = second.try_into().ok()?;
        Some(Id(u64::from_be_bytes(first.try_into().ok()?), u32::from_be_bytes(second)))
    }
    fn piece(self, part: u32) -> Vec<u8> {
        [&self.prefix()[..], &part.to_be_bytes()].concat()
    }
    fn prefix(self) -> Vec<u8> {
        let mut key = Vec::with_capacity(21);
        push_index(PIECES, &mut key);
        key.extend_from_slice(&self.bytes());
        key
    }
    fn owner(self) -> Vec<u8> {
        [dict::PIECED, &self.bytes()].concat()
    }
}

/// Pieces that belong together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pieces {
    id: Id,
    count: u32,
    bytes: u64,
}

/// Pieces that nothing names yet, and how often the store had been opened again when
/// the first was written. Nobody waited until they were on the device, so if it has
/// been since, some may be gone.
#[derive(Clone, Copy, Debug)]
pub struct Loose {
    pieces: Pieces,
    since: u64,
}

impl Pieces {
    const LEN: usize = Id::LEN + 12;
    fn write(&self, to: &mut Vec<u8>) {
        to.extend_from_slice(&self.id.bytes());
        to.extend_from_slice(&self.count.to_le_bytes());
        to.extend_from_slice(&self.bytes.to_le_bytes());
    }
    fn read(bytes: &[u8]) -> Option<Pieces> {
        let (id, rest) = bytes.split_at_checked(Id::LEN)?;
        let (count, bytes) = rest.split_at_checked(4)?;
        Some(Pieces { id: Id::read(id)?, count: dict::word(count)?, bytes: dict::long(bytes)? })
    }
}

/// Where the log goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct At {
    pub file: u64,
    pub offset: u64,
    /// The file begins here.
    pub begins: bool,
    /// The GTID state is to be written down.
    pub state: bool,
}

/// A GTID state to be written down, and whether a file begins with it.
#[derive(Clone)]
struct Mark {
    begins: Option<Begins>,
    state: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Begins {
    file: u64,
    made: u64,
    /// How large the file before it is.
    before: u64,
}

/// What a group is to write to the log for one of its jobs.
#[derive(Default)]
pub struct Entry {
    /// None where only a file begins.
    value: Option<Vec<u8>>,
    file: u64,
    /// Where the next one begins.
    end: u64,
    mark: Option<Mark>,
    beside: Vec<Write>,
    pieces: Vec<Pieces>,
    /// `Loose::since`, where it has any of those.
    pub(super) since: Option<u64>,
    xid: Option<(Vec<u8>, Xid)>,
    /// The log begins anew.
    anew: bool,
}

impl Entry {
    pub fn size(&self) -> usize {
        let beside: usize = self.beside.iter().map(Write::size).sum();
        self.value.as_ref().map_or(0, Vec::len) + beside
    }
}

/// What an entry's value begins with.
struct Head {
    file: u64,
    offset: u64,
    pieces: Vec<Pieces>,
}

impl Head {
    const LEAST: usize = 13;
    fn write(&self, to: &mut Vec<u8>) {
        to.push(self.pieces.len() as u8);
        to.extend_from_slice(&(self.file as u32).to_le_bytes());
        to.extend_from_slice(&self.offset.to_le_bytes());
        self.pieces.iter().for_each(|p| p.write(to));
    }
    /// And how long it is.
    fn read(value: &[u8]) -> Option<(Head, usize)> {
        let (head, rest) = value.split_at_checked(Head::LEAST)?;
        let len = head[0] as usize * Pieces::LEN;
        let pieces =
            rest.get(..len)?.chunks(Pieces::LEN).map(Pieces::read).collect::<Option<_>>()?;
        let file = u64::from(dict::word(&head[1..5])?);
        let offset = dict::long(&head[5..])?;
        Some((Head { file, offset, pieces }, Head::LEAST + len))
    }
}

/// A file, as far as the server asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct File {
    pub number: u64,
    /// Its first entry's.
    first: u64,
    /// When it was made, in seconds since 1970.
    pub made: u64,
    /// How large the one before it is.
    before: u64,
    pub size: u64,
}

fn file_value(first: u64, begins: &Begins, state: &[u8]) -> Vec<u8> {
    let mut value = Vec::with_capacity(24 + state.len());
    for n in [first, begins.made, begins.before] {
        value.extend_from_slice(&n.to_le_bytes());
    }
    value.extend_from_slice(state);
    value
}

fn read_file(key: &[u8], value: &[u8]) -> Option<File> {
    let number = u64::from_be_bytes(key.get(2..)?.try_into().ok()?);
    let at = |i: usize| dict::long(value.get(i..i + 8)?);
    Some(File { number, first: at(0)?, made: at(8)?, before: at(16)?, size: 0 })
}

/// Bytes of a file's record before the state.
const STATE_AT: usize = 24;

/// What the log has of a transaction by its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Said {
    Prepared = 0,
    Committed = 1,
    RolledBack = 2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Xid {
    pub said: Said,
    /// Engines that prepare it, too.
    pub engines: u32,
    pieces: Option<Pieces>,
}

type Xids = HashMap<Vec<u8>, Xid>;

/// Names that nobody will ask for any more, once every engine's commits are on the
/// device: each with its number in the order they came in.
#[derive(Default)]
struct Over {
    names: HashMap<Vec<u8>, u64>,
    last: u64,
}

/// So many come together before they are forgotten.
pub const FORGET: usize = 1000;

impl Xid {
    fn encode(&self) -> Vec<u8> {
        let mut value = vec![self.said as u8];
        value.extend_from_slice(&self.engines.to_le_bytes());
        if let Some(pieces) = &self.pieces {
            pieces.write(&mut value);
        }
        value
    }
    fn decode(value: &[u8]) -> Option<Xid> {
        let (head, rest) = value.split_at_checked(5)?;
        let said = [Said::Prepared, Said::Committed, Said::RolledBack];
        let pieces = if rest.is_empty() { None } else { Some(Pieces::read(rest)?) };
        let engines = dict::word(&head[1..])?;
        Some(Xid { said: *said.get(head[0] as usize)?, engines, pieces })
    }
}

/// How far the log goes, as the store has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tail {
    /// The next entry's number.
    pub next: u64,
    pub file: u64,
    pub offset: u64,
}

impl Tail {
    pub fn encode(&self) -> [u8; 24] {
        let mut value = [0; 24];
        for (to, n) in value.chunks_mut(8).zip([self.next, self.file, self.offset]) {
            to.copy_from_slice(&n.to_le_bytes());
        }
        value
    }
    pub fn decode(value: &[u8]) -> Option<Tail> {
        let at = |i: usize| dict::long(value.get(i..i + 8)?);
        (value.len() == 24).then_some(Tail { next: at(0)?, file: at(8)?, offset: at(16)? })
    }
}

/// The leader's part of it.
#[derive(Default)]
pub(super) struct Writing {
    /// None as long as the store has no log.
    pub tail: Option<Tail>,
    /// Marks whose entries were not to be. They go with the next.
    owed: Vec<Mark>,
    staged: Option<Staged>,
}

struct Staged {
    tail: Tail,
    files: Vec<File>,
    xids: Vec<(Vec<u8>, Xid)>,
    anew: bool,
}

impl Writing {
    pub fn new(tail: Option<Tail>) -> Writing {
        Writing { tail, owed: Vec::new(), staged: None }
    }

    /// Put the entries of a group into its batch. Where the log is then.
    pub fn stage<'a>(
        &mut self,
        db: &mut Db,
        entries: impl Iterator<Item = &'a Entry>,
        log: &Log,
    ) -> Option<Tail> {
        self.staged = None;
        let mut staged: Option<Staged> = None;
        for entry in entries {
            let owed = if staged.is_none() { &self.owed[..] } else { &[] };
            let tail = self.tail.unwrap_or(Tail { next: 1, file: 0, offset: 0 });
            let none = (Vec::new(), Vec::new());
            let now = Staged { tail, files: none.0, xids: none.1, anew: false };
            let now = staged.get_or_insert(now);
            if entry.anew {
                for file in log.files().iter().chain(&now.files) {
                    db.delete(&dict::log_file_key(file.number));
                }
                now.files.clear();
                now.anew = true;
            }
            let owed = if entry.anew { &[] } else { owed };
            for mark in owed.iter().chain(&entry.mark) {
                let first = now.tail.next;
                match mark.begins {
                    Some(begins) => {
                        let value = file_value(first, &begins, &mark.state);
                        db.put(&dict::log_file_key(begins.file), &value);
                        let Begins { file: number, made, before } = begins;
                        now.files.push(File { number, first, made, before, size: 0 });
                    }
                    None => db.put(&dict::log_mark_key(first), &mark.state),
                }
            }
            if let Some(value) = &entry.value {
                db.append(&entry_key(now.tail.next), value);
                for pieces in &entry.pieces {
                    db.put(&pieces.id.owner(), &now.tail.next.to_le_bytes());
                }
                now.tail.next += 1;
            }
            if let Some((name, xid)) = &entry.xid {
                db.put(&dict::xid_key(name), &xid.encode());
                now.xids.push((name.clone(), xid.clone()));
            }
            stage(0, db, &entry.beside);
            now.tail.file = entry.file;
            now.tail.offset = entry.end;
        }
        self.staged = staged;
        self.staged.as_ref().map(|s| s.tail).or(self.tail)
    }

    /// The group is there.
    pub fn done(&mut self, log: &Log) {
        let Some(staged) = self.staged.take() else {
            return;
        };
        self.tail = Some(staged.tail);
        self.owed.clear();
        let mut files = log.files();
        if staged.anew {
            files.clear();
        }
        files.extend(staged.files);
        drop(files);
        log.xids.lock().unwrap().extend(staged.xids);
    }

    /// An entry that is not to be.
    pub fn failed(&mut self, entry: &Entry, log: &Log) {
        if entry.anew {
            return;
        }
        self.owed.extend(entry.mark.clone());
        // Those of a prepared transaction stay with it.
        let xids = log.xids.lock().unwrap();
        let kept = |id: Id| xids.values().any(|x| x.pieces.is_some_and(|p| p.id == id));
        log.orphans(entry.pieces.iter().map(|p| p.id).filter(|id| !kept(*id)));
    }
}

/// Where whoever commits next gets their place.
struct End {
    at: At,
    /// Bytes since a state was written down, and the size of that.
    since: u64,
    state: u64,
    /// How large a file becomes.
    most: u64,
}

/// What the store keeps in memory of the log.
pub struct Log {
    /// The first number that is not on the device. Readers stay below it: what
    /// they have read a replica may have, and it is not to be lost here.
    durable: AtomicU64,
    end: Mutex<End>,
    /// Oldest first. Empty as long as there is no log.
    files: Mutex<VecDeque<File>>,
    xids: Mutex<Xids>,
    over: Mutex<Over>,
    /// Pieces of nobody's, to be deleted.
    nobodys: Mutex<Vec<Id>>,
    /// The first half of every `Id` given from here on, and the next second one.
    epoch: u64,
    ids: AtomicU32,
    /// Every entry below it is deleted, and how often the store had been opened again
    /// when that was so.
    gone: Mutex<(u64, u64)>,
}

/// What of it is read when a store is opened.
struct There {
    files: VecDeque<File>,
    xids: Xids,
    nobodys: Vec<Id>,
    gone: u64,
}

impl Log {
    /// What there is of it in a store that is being opened, whose last group is
    /// `epoch`.
    pub(super) fn open(db: &Db, epoch: u64, tail: Option<Tail>) -> Option<Log> {
        let There { files, xids, nobodys, gone } = Log::read(db)?;
        let next = tail.map_or(1, |t| t.next);
        let at =
            tail.map_or(At::default(), |t| At { file: t.file, offset: t.offset, ..At::default() });
        // A state at once: whoever starts the server next has that much less to read.
        let end = End { at, since: u64::MAX / 2, state: 0, most: u64::MAX };
        Some(Log {
            durable: AtomicU64::new(next),
            end: Mutex::new(end),
            files: Mutex::new(files),
            xids: Mutex::new(xids),
            over: Mutex::default(),
            nobodys: Mutex::new(nobodys),
            epoch,
            ids: AtomicU32::new(0),
            gone: Mutex::new((gone, 0)),
        })
    }

    fn read(db: &Db) -> Option<There> {
        let mut files = VecDeque::new();
        for (key, value) in under(db, dict::LOG_FILES).ok()? {
            files.push_back(read_file(&key, &value)?);
        }
        let mut xids = HashMap::new();
        for (key, value) in under(db, dict::XIDS).ok()? {
            xids.insert(key[dict::XIDS.len()..].to_vec(), Xid::decode(&value)?);
        }
        // Those of transactions that did not get to their commit.
        let kept = |id: &Id| xids.values().any(|x| x.pieces.is_some_and(|p| p.id == *id));
        let mut nobodys = Vec::new();
        for (key, value) in under(db, dict::PIECED).ok()? {
            let id = Id::read(&key[dict::PIECED.len()..])?;
            if value.is_empty() && !kept(&id) {
                nobodys.push(id);
            }
        }
        let gone = one(db, dict::LOG_GONE).ok()?.as_deref().and_then(dict::long).unwrap_or(1);
        Some(There { files, xids, nobodys, gone })
    }

    /// The store was opened again, and what others could see may not be there. Nor may
    /// the deletions be, and nobody commits any more whose pieces were on their way.
    pub(super) fn read_again(&self, db: &Db, reopened: u64) -> Option<()> {
        let there = Log::read(db)?;
        *self.files() = there.files;
        *self.xids.lock().unwrap() = there.xids;
        *self.nobodys.lock().unwrap() = there.nobodys;
        *self.gone.lock().unwrap() = (there.gone, reopened);
        Some(())
    }

    fn files(&self) -> MutexGuard<'_, VecDeque<File>> {
        self.files.lock().unwrap()
    }

    /// A name of which something will be said.
    fn again(&self, xid: &[u8]) {
        self.over.lock().unwrap().names.remove(xid);
    }

    fn orphans(&self, ids: impl Iterator<Item = Id>) {
        self.nobodys.lock().unwrap().extend(ids);
    }

    fn new_id(&self) -> Id {
        Id(self.epoch, self.ids.fetch_add(1, Ordering::Relaxed))
    }

    pub(super) fn poisoned(&self) -> bool {
        self.end.is_poisoned()
            || self.files.is_poisoned()
            || self.xids.is_poisoned()
            || self.over.is_poisoned()
            || self.nobodys.is_poisoned()
            || self.gone.is_poisoned()
    }

    fn files_now(&self) -> Vec<File> {
        self.files().iter().copied().collect()
    }

    /// Everything below `next` is on the device. Whether that is news.
    pub(super) fn reached(&self, next: u64) -> bool {
        // In one order with a reader's saying that it waits.
        self.durable.swap(next, Ordering::SeqCst) != next
    }
}

/// An event group, as whoever commits hands it over. A reader gets its events in
/// this order: `first`, `rest`, and then the pieces.
#[derive(Default)]
pub struct Group<'a> {
    pub first: &'a [u8],
    pub rest: &'a [u8],
    /// Written while the transaction ran.
    pub pieces: Vec<Loose>,
    /// The GTID state before it, where it was asked for.
    pub state: &'a [u8],
    /// It commits a transaction of this name, for other engines too, which is to
    /// be known until they have done so.
    pub xid: Option<&'a [u8]>,
}

fn now_seconds() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |t| t.as_secs())
}

impl Store {
    /// Where the next event group goes. Nobody else may get a place until it has
    /// been handed over: the server has a lock for that.
    pub fn log_at(&self) -> At {
        self.log.end.lock().unwrap().next()
    }

    pub fn log_most(&self, bytes: u64) {
        self.log.end.lock().unwrap().most = bytes.max(1);
    }

    /// An event group with its place, to be written in one commit with whatever
    /// else its transaction does.
    pub fn log_entry(&self, group: Group) -> Box<Entry> {
        let mut end = self.log.end.lock().unwrap();
        let at = end.next();
        let mut entry = Entry { mark: end.mark(&at, group.state), ..Entry::default() };
        entry.since = group.pieces.iter().map(|loose| loose.since).min();
        let pieces = group.pieces.iter().map(|loose| loose.pieces).collect();
        let mut head = Head { file: at.file, offset: at.offset, pieces };
        if let Some(xid) = group.xid {
            // One that was prepared has all its events with that.
            let of = self.log.xids.lock().unwrap().get(xid).and_then(|x| x.pieces);
            head.pieces.extend(of);
            let now = Xid { said: Said::Committed, engines: 0, pieces: None };
            self.log.again(xid);
            entry.xid = Some((xid.to_vec(), now));
        }
        let long = group.rest.len() > WHOLE;
        if long {
            let id = self.log.new_id();
            let chunks = group.rest.chunks(PIECE);
            let (count, bytes) = (chunks.len() as u32, group.rest.len() as u64);
            for (part, chunk) in chunks.enumerate() {
                entry.beside.push(Write::Put(id.piece(part as u32), chunk.to_vec()));
            }
            head.pieces.insert(0, Pieces { id, count, bytes });
        }
        let rest = if long { &[] } else { group.rest };
        let mut value = Vec::with_capacity(Head::LEAST + group.first.len() + rest.len());
        head.write(&mut value);
        value.extend_from_slice(group.first);
        value.extend_from_slice(rest);
        let len = (group.first.len() + rest.len()) as u64;
        let len = len + head.pieces.iter().map(|p| p.bytes).sum::<u64>();
        end.at = At { file: at.file, offset: at.offset + len, ..At::default() };
        end.since = end.since.saturating_add(len);
        (entry.file, entry.end) = (at.file, end.at.offset);
        entry.pieces = head.pieces;
        entry.value = Some(value);
        Box::new(entry)
    }

    /// Write an event group by itself. `log_written` says how that went.
    pub fn log_write(&self, place: &Place, entry: Box<Entry>) {
        let job = Job::Log(entry);
        let size = job.size();
        self.queue.put(place, job, size);
    }

    pub fn log_written(&self, place: &Place) -> Res<()> {
        self.finish(place).number.map(|_| ())
    }

    /// Begin the log, where there is none, or another file of it. `state` is the
    /// GTID state now.
    pub fn log_flush(&self, state: &[u8]) -> Res<()> {
        let entry = {
            let mut end = self.log.end.lock().unwrap();
            let none = self.log.files().is_empty();
            let file = if none { 0 } else { end.at.file + 1 };
            end.begin(file, state, false)
        };
        self.call(Job::Log(entry)).number.map(|_| ())
    }

    /// Whether there is a log.
    pub fn log_begun(&self) -> bool {
        !self.log.files().is_empty()
    }

    /// Forget all of the log, and begin it anew with its first file.
    pub fn log_reset(&self, state: &[u8]) -> Res<()> {
        let (entry, was) = {
            let mut end = self.log.end.lock().unwrap();
            let was = (end.at, end.since, end.state);
            (end.begin(0, state, true), was)
        };
        if let Err(why) = self.call(Job::Log(entry)).number {
            let mut end = self.log.end.lock().unwrap();
            (end.at, end.since, end.state) = was;
            return Err(why);
        }
        self.purge.log();
        Ok(())
    }

    /// Forget the files before this one. The last stays in any case.
    pub fn log_purge(&self, first: u64) -> Res<()> {
        let gone: Vec<u64> = {
            let files = self.log.files();
            let last = files.back().map_or(0, |f| f.number);
            files.iter().map(|f| f.number).filter(|n| *n < first.min(last)).collect()
        };
        if gone.is_empty() {
            return Ok(());
        }
        self.must_write(gone.iter().map(|n| Write::Delete(dict::log_file_key(*n))).collect())?;
        self.log.files().retain(|f| !gone.contains(&f.number));
        self.purge.log();
        Ok(())
    }

    /// The files, oldest first.
    pub fn log_files(&self) -> Vec<File> {
        let end = self.log.end.lock().unwrap().at;
        let mut files = self.log.files_now();
        for i in 0..files.len() {
            let next = files.get(i + 1).map(|next| next.before);
            files[i].size =
                next.unwrap_or(if end.file == files[i].number { end.offset } else { 0 });
        }
        files
    }

    fn log_get(&self, key: &[u8]) -> Res<Option<Vec<u8>>> {
        let mut value = None;
        let handle = Handle::default();
        self.handle(&handle)?.read_all(key, |v| value = Some(v.to_vec())).map_err(text)?;
        Ok(value)
    }

    /// The GTID state at a file's beginning. None where the file is gone.
    fn state_of(&self, file: u64) -> Res<Option<Vec<u8>>> {
        let value = self.log_get(&dict::log_file_key(file))?;
        Ok(value.and_then(|mut v| (v.len() >= STATE_AT).then(|| v.split_off(STATE_AT))))
    }

    /// The GTID state at the beginning of the first file.
    pub fn log_first_state(&self) -> Res<Vec<u8>> {
        let first = self.log.files().front().map(|f| f.number);
        let state = self.state_of(first.ok_or("there is no binary log")?)?;
        state.ok_or("the binary log's first file is gone".to_string())
    }

    /// The states written down in a file, each with the number of the entry it is
    /// the state before.
    fn marks_of(&self, file: &File, end: u64) -> Res<Vec<(u64, Vec<u8>)>> {
        let handle = Handle::default();
        let mut marks = Vec::new();
        let (from, to) = (dict::log_mark_key(file.first), dict::log_mark_key(end));
        let mut keep = |key: &[u8], state: &[u8]| {
            marks.extend(dict::log_mark_of(key).map(|n| (n, state.to_vec())));
        };
        self.handle(&handle)?.scan_range(&from, &to, usize::MAX, &mut keep).map_err(text)?;
        Ok(marks)
    }

    /// The last place whose GTID state passes `test`, which every state before one
    /// that does passes too. None where not even the first does.
    pub fn log_find(
        self: &Arc<Store>,
        mut test: impl FnMut(&[u8]) -> Res<bool>,
    ) -> Res<Option<Tailing>> {
        let files = self.log.files_now();
        let (mut low, mut high) = (0, files.len());
        while low < high {
            let half = (low + high) / 2;
            // Purged just now: what lies behind it is not.
            let state = self.state_of(files[half].number)?;
            if state.map_or(Ok(true), |s| test(&s))? {
                low = half + 1;
            } else {
                high = half;
            }
        }
        let Some(i) = low.checked_sub(1) else {
            return Ok(None);
        };
        let file = files[i];
        let Some(state) = self.state_of(file.number)? else {
            return Ok(None);
        };
        let end = files.get(i + 1).map_or(u64::MAX, |f| f.first);
        let marks = self.marks_of(&file, end)?;
        let (mut low, mut high) = (0, marks.len());
        while low < high {
            let half = (low + high) / 2;
            if test(&marks[half].1)? {
                low = half + 1;
            } else {
                high = half;
            }
        }
        let (number, state) = match low.checked_sub(1) {
            Some(i) => marks[i].clone(),
            None => (file.first, state),
        };
        // The caller keeps what it has seen pass last.
        test(&state)?;
        let mut reader = Tailing::new(self.clone(), number);
        reader.place(file.number)?;
        Ok(Some(reader))
    }

    /// A reader from the first event group that begins at `offset` of a file or
    /// behind it. None where there is no such file.
    pub fn log_seek(self: &Arc<Store>, file: Option<u64>, offset: u64) -> Res<Option<Tailing>> {
        let files = self.log.files_now();
        let at = match file {
            Some(number) => files.iter().position(|f| f.number == number),
            None => (!files.is_empty()).then_some(0),
        };
        let Some(at) = at else {
            return Ok(None);
        };
        let durable = self.log.durable.load(Ordering::SeqCst);
        let end = files.get(at + 1).map_or(durable, |f| f.first.min(durable));
        let mut reader = Tailing::new(self.clone(), files[at].first);
        let (mut low, mut high) = (files[at].first, end);
        while offset > 0 && low < high {
            let half = low + (high - low) / 2;
            reader.number = half;
            if !reader.open()? {
                return Err(format!("entry {half} of the binary log is gone"));
            }
            if reader.offset < offset {
                low = half + 1;
            } else {
                high = half;
            }
        }
        reader = Tailing::new(self.clone(), low);
        reader.place(files[at].number)?;
        Ok(Some(reader))
    }

    // -- transactions by name ------------------------------------------------

    /// The log has all events of a transaction that `engines` engines prepare. On
    /// the device when this answers.
    pub fn log_prepare(&self, xid: &[u8], engines: u32, loose: Option<Loose>) -> Res<()> {
        let pieces = loose.map(|loose| loose.pieces);
        let now = Xid { said: Said::Prepared, engines, pieces };
        let done = self.log_say(xid, now, loose.map(|loose| loose.since));
        if done.is_err() {
            self.log.orphans(pieces.iter().map(|p| p.id));
        }
        done
    }

    /// It is rolled back.
    pub fn log_roll_back(&self, xid: &[u8]) -> Res<()> {
        let of = self.log.xids.lock().unwrap().get(xid).and_then(|x| x.pieces);
        self.log_say(xid, Xid { said: Said::RolledBack, engines: 0, pieces: None }, None)?;
        self.log.orphans(of.iter().map(|p| p.id));
        self.purge.log();
        Ok(())
    }

    fn log_say(&self, xid: &[u8], now: Xid, since: Option<u64>) -> Res<()> {
        self.log.again(xid);
        let writes = vec![Write::Put(dict::xid_key(xid), now.encode())];
        self.call(Job::Aside { writes, sync: true, since }).number?;
        self.log.xids.lock().unwrap().insert(xid.to_vec(), now);
        Ok(())
    }

    /// Every engine has done as the log says, though it may not be on the device
    /// there. Some number every now and then: whoever gets one puts every engine's
    /// commits on the device and calls `log_forget` with it.
    pub fn log_over(&self, xid: &[u8]) -> Option<u64> {
        let mut over = self.log.over.lock().unwrap();
        let Over { names, last } = &mut *over;
        *last += 1;
        names.insert(xid.to_vec(), *last);
        names.len().is_multiple_of(FORGET).then_some(*last)
    }

    /// The last number that `log_over` has given, to anybody or nobody.
    pub fn log_all_over(&self) -> u64 {
        self.log.over.lock().unwrap().last
    }

    /// Nobody will ask any more for those that were over up to that number. Not
    /// synced: what is there once more after a crash does no harm.
    pub fn log_forget(&self, all: u64) -> Res<()> {
        let place = Place::default();
        {
            // A name may come again. What is said of it then goes into the line
            // behind this.
            let mut over = self.log.over.lock().unwrap();
            let mut xids = self.log.xids.lock().unwrap();
            let mut writes = Vec::new();
            over.names.retain(|name, number| {
                let stays = *number > all;
                if !stays && xids.remove(name).is_some() {
                    writes.push(Write::Delete(dict::xid_key(name)));
                }
                stays
            });
            if writes.is_empty() {
                return Ok(());
            }
            let job = Job::Aside { writes, sync: false, since: None };
            let size = job.size();
            self.queue.put(&place, job, size);
        }
        self.finish(&place).number.map(|_| ())
    }

    pub fn log_xids(&self) -> Vec<(Vec<u8>, Xid)> {
        let xids = self.log.xids.lock().unwrap();
        xids.iter().map(|(name, xid)| (name.clone(), xid.clone())).collect()
    }

    // -- the purge -------------------------------------------------------------

    /// Delete what the log has no more use for, as long as `on`. How many keys.
    pub(super) fn purge_log(&self, on: impl Fn() -> bool) -> Res<usize> {
        let handle = Handle::default();
        let mut deleted = 0;
        // Where the store is opened again, what is deleted here may come back, and all
        // is begun anew. Nothing is to say then that it is gone.
        let (mut gone, now) = *self.log.gone.lock().unwrap();
        let on = || on() && self.reopened() == now;
        let aside = |writes| Job::Aside { writes, sync: false, since: Some(now) };
        let first = self.log.files().front().map_or(0, |f| f.first);
        if gone < first {
            // The entries last: where this is cut short, all of it is done again.
            let (mut ids, mut marks) = (Vec::new(), Vec::new());
            {
                let look = self.handle(&handle)?;
                let each = |key: &[u8], of: &[u8]| {
                    if dict::long(of).is_some_and(|n| n < first) {
                        ids.extend(Id::read(&key[dict::PIECED.len()..]));
                    }
                };
                look.scan_prefix(dict::PIECED, usize::MAX, each).map_err(text)?;
                let (from, to) = (dict::log_mark_key(0), dict::log_mark_key(first));
                let each = |key: &[u8], _: &[u8]| marks.push(Write::Delete(key.to_vec()));
                look.scan_range(&from, &to, usize::MAX, each).map_err(text)?;
            }
            for id in ids {
                if !on() {
                    return Ok(deleted);
                }
                deleted += self.purge_pieces(&handle, id)?;
            }
            deleted += marks.len();
            let done = self.call(aside(marks)).number;
            if !on() {
                return Ok(deleted);
            }
            done?;
            let mut ask = PURGE_BESIDE;
            while gone < first && on() {
                let to = first.min(gone + ask as u64);
                let writes = (gone..to).map(|n| Write::Delete(entry_key(n).to_vec()));
                let below = Write::Put(dict::LOG_GONE.to_vec(), to.to_le_bytes().to_vec());
                let writes = writes.chain([below]).collect();
                let answer = self.call(aside(writes));
                if self.reopened() != now {
                    return Ok(deleted);
                }
                answer.number?;
                deleted += (to - gone) as usize;
                gone = to;
                let mut kept = self.log.gone.lock().unwrap();
                if kept.1 == now {
                    kept.0 = gone;
                }
                ask = if answer.group > 1 { PURGE_BESIDE } else { (ask * 2).min(PURGE_ALONE) };
            }
        }
        while on() {
            let Some(id) = self.log.nobodys.lock().unwrap().pop() else {
                break;
            };
            match self.purge_pieces(&handle, id) {
                Ok(n) => deleted += n,
                Err(why) => {
                    self.log.orphans(std::iter::once(id));
                    return Err(why);
                }
            }
        }
        Ok(deleted)
    }

    fn purge_pieces(&self, handle: &Handle, id: Id) -> Res<usize> {
        let mut writes = Vec::new();
        self.handle(handle)?
            .scan_prefix(&id.prefix(), usize::MAX, |key, _| {
                writes.push(Write::Delete(key.to_vec()))
            })
            .map_err(text)?;
        writes.push(Write::Delete(id.owner()));
        let deleted = writes.len();
        self.call(Job::Aside { writes, sync: false, since: None }).number.map(|_| deleted)
    }
}

impl End {
    fn next(&self) -> At {
        let mut at = self.at;
        at.begins = at.offset >= self.most;
        if at.begins {
            (at.file, at.offset) = (at.file + 1, 0);
        }
        at.state = at.begins || self.since >= MARK_EVERY.max(self.state * MARK_TIMES);
        at
    }

    /// The mark that goes with whatever gets this place.
    fn mark(&mut self, at: &At, state: &[u8]) -> Option<Mark> {
        if !at.state {
            return None;
        }
        (self.since, self.state) = (0, state.len() as u64);
        let before = self.at.offset;
        let begins = at.begins.then(|| Begins { file: at.file, made: now_seconds(), before });
        Some(Mark { begins, state: state.to_vec() })
    }

    /// A file begins, with nothing in it yet.
    fn begin(&mut self, file: u64, state: &[u8], anew: bool) -> Box<Entry> {
        let at = At { file, offset: 0, begins: true, state: true };
        let mark = self.mark(&at, state);
        self.at = At { file, ..At::default() };
        Box::new(Entry { file, mark, anew, ..Entry::default() })
    }
}

/// The events of one transaction, or of one statement, that are written while it runs:
/// more of them than the server has room for. And the place of a group that is written by
/// itself.
pub struct Running {
    store: Arc<Store>,
    pub place: Place,
    id: Option<Id>,
    /// Where each piece ends, counted from the first one's beginning.
    ends: Vec<u64>,
    /// Pieces that were ever written with this id.
    written: u32,
    since: u64,
}

impl Running {
    pub fn new(store: Arc<Store>) -> Running {
        Running { store, place: Place::default(), id: None, ends: Vec::new(), written: 0, since: 0 }
    }

    /// Write a piece. It is on the device when the entry that names it is.
    pub fn write(&mut self, data: &[u8]) -> Res<()> {
        let mut writes = Vec::with_capacity(2);
        let id = *self.id.get_or_insert_with(|| self.store.log.new_id());
        // With the first of them lost, the others would be in nobody's way for good.
        let mut since = Some(self.since);
        if self.written == 0 {
            since = None;
            self.since = self.store.reopened();
            writes.push(Write::Put(id.owner(), Vec::new()));
        }
        let part = self.ends.len() as u32;
        self.written = self.written.max(part + 1);
        writes.push(Write::Put(id.piece(part), data.to_vec()));
        self.store.call(Job::Aside { writes, sync: false, since }).number?;
        self.ends.push(self.ends.last().unwrap_or(&0) + data.len() as u64);
        Ok(())
    }

    /// Pieces so far, to come back to.
    pub fn savepoint(&self) -> usize {
        self.ends.len()
    }

    pub fn back_to(&mut self, savepoint: usize) {
        self.ends.truncate(savepoint);
    }

    /// The pieces, for the entry or the record that is to name them. From here on they
    /// are its own.
    pub fn take(&mut self) -> Option<Loose> {
        let id = self.id?;
        let count = self.ends.len() as u32;
        if count == 0 {
            // All of it was undone.
            self.reset();
            return None;
        }
        let bytes = *self.ends.last().unwrap();
        self.id = None;
        self.ends.clear();
        self.written = 0;
        Some(Loose { pieces: Pieces { id, count, bytes }, since: self.since })
    }

    /// The transaction is over, and what is left here is nobody's.
    pub fn reset(&mut self) {
        self.ends.clear();
        self.written = 0;
        if let Some(id) = self.id.take() {
            self.store.log.orphans(std::iter::once(id));
            self.store.purge.log();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.reset();
    }
}

/// Whoever reads the log, an event group after another, and waits at its end for more.
pub struct Tailing {
    store: Arc<Store>,
    handle: Handle,
    /// The entry that is read, or the next one.
    number: u64,
    inside: bool,
    value: Vec<u8>,
    /// What of `value` was read.
    sofar: usize,
    /// Pieces that are still to be read, and the next of the first of them.
    pieces: VecDeque<Pieces>,
    part: u32,
    /// The place of the next byte.
    pub file: u64,
    pub offset: u64,
    /// Stay in this file.
    only: Option<u64>,
}

impl Tailing {
    fn new(store: Arc<Store>, number: u64) -> Tailing {
        Tailing {
            store,
            handle: Handle::default(),
            number,
            inside: false,
            value: Vec::new(),
            sofar: 0,
            pieces: VecDeque::new(),
            part: 0,
            file: 0,
            offset: 0,
            only: None,
        }
    }

    /// Say where in this file it is.
    fn place(&mut self, file: u64) -> Res<()> {
        if self.available() {
            // Read again when it is asked for.
            let there = self.open()?;
            self.inside = false;
            if !there {
                return Err(format!("entry {} of the binary log is gone", self.number));
            }
        }
        if self.file != file {
            // The file ends here.
            (self.file, self.offset) = (file, 0);
        }
        Ok(())
    }

    /// To end with the file it is in now.
    pub fn only_this_file(&mut self) {
        self.only = Some(self.file);
    }

    fn get(&mut self, key: &[u8]) -> Res<bool> {
        let Tailing { store, handle, value, .. } = self;
        value.clear();
        let mut there = false;
        let look = store.handle(handle)?;
        let read = look.read_all(key, |v| {
            there = true;
            value.extend_from_slice(v);
        });
        read.map_err(text)?;
        Ok(there)
    }

    /// Get the entry whose turn it is.
    fn open(&mut self) -> Res<bool> {
        if !self.get(&entry_key(self.number))? {
            return Ok(false);
        }
        let damaged = || format!("entry {} of the binary log is damaged", self.number);
        let (head, len) = Head::read(&self.value).ok_or_else(damaged)?;
        (self.file, self.offset, self.sofar) = (head.file, head.offset, len);
        (self.pieces, self.part) = (head.pieces.into(), 0);
        self.inside = true;
        Ok(true)
    }

    /// Whether there is something to read.
    pub fn available(&self) -> bool {
        self.inside || self.number < self.store.log.durable.load(Ordering::SeqCst)
    }

    /// Read on: how many bytes. Nothing where the log has no more, for now.
    pub fn read(&mut self, buf: &mut [u8]) -> Res<usize> {
        let mut got = 0;
        while got < buf.len() {
            if !self.inside {
                if !self.available() {
                    break;
                }
                if !self.open()? {
                    return Err(format!("entry {} of the binary log was purged", self.number));
                }
                if self.only.is_some_and(|only| self.file != only) {
                    self.inside = false;
                    break;
                }
            }
            let left = &self.value[self.sofar..];
            if left.is_empty() {
                self.next_piece()?;
                continue;
            }
            let n = left.len().min(buf.len() - got);
            buf[got..got + n].copy_from_slice(&left[..n]);
            self.sofar += n;
            self.offset += n as u64;
            got += n;
            if self.sofar == self.value.len() && self.pieces.is_empty() {
                self.pass();
            }
        }
        Ok(got)
    }

    fn pass(&mut self) {
        self.inside = false;
        self.number += 1;
    }

    fn next_piece(&mut self) -> Res<()> {
        let Some(pieces) = self.pieces.front().copied() else {
            self.pass();
            return Ok(());
        };
        if self.part == pieces.count {
            self.pieces.pop_front();
            self.part = 0;
            return Ok(());
        }
        let key = pieces.id.piece(self.part);
        if !self.get(&key)? {
            return Err(format!("a piece of entry {} of the binary log is gone", self.number));
        }
        self.sofar = 0;
        self.part += 1;
        Ok(())
    }
}

#[cfg(test)]
#[path = "log/tests.rs"]
mod tests;
