//! What a transaction has changed and not committed: one ordered map from key
//! to change, for rows and index entries alike, and one block of bytes the
//! images of the rows lie in.
//!
//! It holds net changes. A row put and deleted again is nothing, and so is an
//! index entry taken out and put back, so a commit writes what differs from
//! the store and nothing else.
//!
//! To undo is to go back to a mark: a place in the list of what each change
//! replaced, and a place in the block of bytes.

use std::collections::btree_map;
use std::collections::BTreeMap;
use std::ops::Bound;

use crate::key::{index_of, Key};
use crate::run::{HAD, HAS};

/// Bytes behind a row's image, for the number of the commit that writes it.
pub const NUMBER: usize = 6;

/// How a key differs from what the store has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// A row put. Its image is `len` bytes at `at`, room for a number behind
    /// it. `replaces`: the store has a row under the key.
    Row { at: usize, len: u32, replaces: bool },
    /// A row of the store's, deleted.
    Gone,
    /// The key is a run's key, `run` bytes, and a row's name behind it: the
    /// row is in the run and not in the store's, or the other way round.
    Entry { run: u16, has: bool },
}

/// A point to go back to.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Mark {
    undo: u64,
    bytes: u64,
}

/// A point the client named. The server keeps it, as plain numbers, and may
/// forget it without a word.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Savepoint {
    undo: u64,
    bytes: u64,
    /// Two savepoints with no change between them are the same point and
    /// still two.
    serial: u64,
}

#[derive(Default)]
pub struct Buffer {
    changes: BTreeMap<Key, Change>,
    bytes: Vec<u8>,
    /// What each change replaced, newest last.
    undo: Vec<(Key, Option<Change>)>,
    /// The statement is the whole transaction: to undo it is to forget
    /// everything, and nothing needs listing until a trigger makes a
    /// savepoint.
    alone: bool,
    lists: bool,
    /// Where the statement began.
    statement: Mark,
    /// The newest mark of any kind. What was written behind it may be
    /// written over.
    newest: Mark,
    /// The savepoints that may still be gone back to, by their serials, the
    /// oldest first. The undo list is kept whole while there is one.
    savepoints: Vec<u64>,
    /// Savepoints made so far in this transaction.
    made: u64,
    /// Rows more, or fewer, than the store has, by the index they are under.
    moved: Vec<(u32, i64)>,
    /// Rows changed.
    rows: usize,
    /// Bytes of `bytes` the map still refers to.
    used: usize,
    /// Bytes of keys that lie outside the map's own nodes.
    long: usize,
}

/// A map's entry and its share of a node, roughly.
const ENTRY: usize = 64;
/// An entry of the undo list.
const UNDONE: usize = std::mem::size_of::<(Key, Option<Change>)>();
/// What supdb's log puts around a key and its value, and more than that.
const RECORD: usize = 32;
/// Bytes no longer referred to, before it is worth moving the others.
const SLACK: usize = 1 << 20;

impl Buffer {
    /// A transaction begins: of one statement, `alone`, or of as many as
    /// come.
    pub fn begin(&mut self, alone: bool) {
        debug_assert!(self.is_empty() && self.undo.is_empty() && self.savepoints.is_empty());
        self.alone = alone;
        self.lists = !alone;
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Bytes held, roughly.
    pub fn size(&self) -> usize {
        self.bytes.len() + self.changes.len() * ENTRY + self.undo.len() * UNDONE + self.long
    }

    /// The room that what `stage` writes takes on the disk, and no less.
    pub fn to_write(&self) -> u64 {
        // The keys of the rows stand once more in each index entry.
        let keys: usize = self.changes.keys().map(|key| key.len() + RECORD).sum();
        (self.used + keys) as u64
    }

    pub fn changed_rows(&self) -> usize {
        self.rows
    }

    /// Rows under `index` more than in the store.
    pub fn moved(&self, index: u32) -> i64 {
        self.moved.iter().find(|m| m.0 == index).map_or(0, |m| m.1)
    }

    pub fn all_moved(&self) -> impl Iterator<Item = (u32, i64)> + '_ {
        self.moved.iter().copied().filter(|m| m.1 != 0)
    }

    pub fn get(&self, key: &[u8]) -> Option<Change> {
        if self.changes.is_empty() {
            return None;
        }
        self.changes.get(key).copied()
    }

    /// The image of a row put.
    pub fn image(&self, change: Change) -> &[u8] {
        match change {
            Change::Row { at, len, .. } => &self.bytes[at..at + len as usize],
            _ => &[],
        }
    }

    /// The changes of the keys from `from` on and below `to`, in order.
    pub fn range(&self, from: &[u8], to: Bound<&[u8]>) -> Changes<'_> {
        let nothing = match to {
            Bound::Excluded(to) => to <= from,
            Bound::Included(to) => to < from,
            Bound::Unbounded => false,
        };
        if nothing {
            return Changes(None);
        }
        Changes(Some(self.changes.range::<[u8], _>((Bound::Included(from), to))))
    }

    pub fn all(&self) -> impl Iterator<Item = (&Key, &Change)> {
        self.changes.iter()
    }

    // -- changing ---------------------------------------------------------

    /// Put a row under `key`. `in_store` is what the store has there, and is
    /// not looked at where the buffer has something about the key already.
    pub fn put_row(&mut self, key: &[u8], image: &[u8], in_store: bool) {
        let replaces = match self.get(key) {
            Some(Change::Row { at, len, replaces }) => {
                // Written since the newest mark, so nothing goes back to it.
                if at as u64 >= self.newest.bytes && len as usize == image.len() {
                    self.bytes[at..at + image.len()].copy_from_slice(image);
                    return;
                }
                replaces
            }
            Some(Change::Gone) => true,
            Some(Change::Entry { .. }) => unreachable!("a row under an index entry's key"),
            None => in_store,
        };
        let at = self.bytes.len();
        self.bytes.extend_from_slice(image);
        self.bytes.extend_from_slice(&[0; NUMBER]);
        self.set(key, Some(Change::Row { at, len: image.len() as u32, replaces }));
    }

    /// Delete the row under `key`, which the transaction reads as there.
    pub fn delete_row(&mut self, key: &[u8]) {
        match self.get(key) {
            None | Some(Change::Row { replaces: true, .. }) => self.set(key, Some(Change::Gone)),
            Some(Change::Row { replaces: false, .. }) => self.set(key, None),
            Some(Change::Gone) => {}
            Some(Change::Entry { .. }) => unreachable!("a row under an index entry's key"),
        }
    }

    /// Put `row` into the run of `run`, or take it out.
    pub fn set_entry(&mut self, run: &[u8], row: &[u8], has: bool) {
        let key = Key::joined(run, row);
        match self.get(&key) {
            None => {
                let change = Change::Entry { run: run.len() as u16, has };
                self.set(&key, Some(change));
            }
            Some(Change::Entry { has: now, .. }) => {
                if now != has {
                    self.set(&key, None);
                }
            }
            Some(_) => unreachable!("an index entry under a row's key"),
        }
    }

    fn set(&mut self, key: &[u8], to: Option<Change>) {
        let before = self.replace(Key::new(key), to);
        if self.lists {
            self.undo.push((Key::new(key), before));
        }
    }

    fn replace(&mut self, key: Key, to: Option<Change>) -> Option<Change> {
        let index = index_of(&key).map_or(0, |(id, _)| id);
        let long = key.heap();
        let before = match to {
            Some(change) => self.changes.insert(key, change),
            None => self.changes.remove(&key[..]),
        };
        match (before.is_some(), to.is_some()) {
            (false, true) => self.long += long,
            (true, false) => self.long -= long,
            _ => {}
        }
        let (rows, held, more) = weigh(to);
        let (rows0, held0, more0) = weigh(before);
        self.rows = self.rows + rows - rows0;
        self.used = self.used + held - held0;
        if more != more0 {
            let by = more - more0;
            match self.moved.iter_mut().find(|m| m.0 == index) {
                Some(m) => m.1 += by,
                None => self.moved.push((index, by)),
            }
        }
        before
    }

    // -- going back -------------------------------------------------------

    fn here(&self) -> Mark {
        Mark { undo: self.undo.len() as u64, bytes: self.bytes.len() as u64 }
    }

    /// A statement begins, or has ended and stays: not one of a function's
    /// or a trigger's, which are part of the statement that called them.
    /// What was changed before can be undone only by going back to a
    /// savepoint, or whole.
    pub fn statement(&mut self) {
        if self.savepoints.is_empty() {
            self.undo.clear();
            if self.bytes.len() > self.used * 2 + SLACK {
                self.compact();
            }
        }
        self.statement = self.here();
        self.newest = self.statement;
    }

    /// Undo what the statement has changed.
    pub fn undo_statement(&mut self) {
        if self.alone {
            self.clear();
            return;
        }
        // Savepoints a trigger of the statement made are gone with it, and the
        // server says so of one of them at most. They cannot be told from the
        // client's, made since the last statement, which stay: so all do.
        self.rewind(self.statement);
        self.newest = self.statement;
    }

    /// A point to go back to later. Between statements, or in the middle of
    /// one where a trigger makes it.
    pub fn savepoint(&mut self) -> Savepoint {
        self.lists = true;
        self.newest = self.here();
        self.made += 1;
        self.savepoints.push(self.made);
        Savepoint { undo: self.newest.undo, bytes: self.newest.bytes, serial: self.made }
    }

    /// Undo what was changed since. The savepoint stays, those made after it
    /// do not.
    pub fn back_to(&mut self, to: Savepoint) {
        self.rewind(Mark { undo: to.undo, bytes: to.bytes });
        self.savepoints.retain(|s| *s <= to.serial);
        self.newest = self.here();
        if self.statement.undo > self.newest.undo {
            self.statement = self.newest;
        }
    }

    /// Nothing will go back to this one. The server says it both where the
    /// client releases a savepoint, and all made after it go with it, and
    /// where a new one takes an old one's name, and those between stay. The
    /// two cannot be told apart here, so the younger are taken to stay: what
    /// that costs is a list kept until the transaction ends.
    pub fn forget(&mut self, savepoint: Savepoint) {
        self.savepoints.retain(|s| *s != savepoint.serial);
    }

    fn rewind(&mut self, to: Mark) {
        while self.undo.len() as u64 > to.undo {
            let (key, before) = self.undo.pop().unwrap();
            self.replace(key, before);
        }
        self.bytes.truncate(to.bytes as usize);
    }

    /// Move the images still referred to together.
    fn compact(&mut self) {
        let mut bytes = Vec::with_capacity(self.used);
        for change in self.changes.values_mut() {
            if let Change::Row { at, len, .. } = change {
                let from = *at;
                *at = bytes.len();
                bytes.extend_from_slice(&self.bytes[from..from + *len as usize + NUMBER]);
            }
        }
        self.bytes = bytes;
    }

    /// Everything forgotten, and room kept for what comes next, but not for
    /// as much as a large transaction had.
    pub fn clear(&mut self) {
        self.changes.clear();
        self.undo.clear();
        self.bytes.clear();
        if self.bytes.capacity() > SLACK {
            self.bytes = Vec::new();
        }
        if self.undo.capacity() * UNDONE > SLACK {
            self.undo = Vec::new();
        }
        self.lists = !self.alone;
        self.statement = Mark::default();
        self.newest = Mark::default();
        self.savepoints.clear();
        self.made = 0;
        self.moved.clear();
        self.rows = 0;
        self.used = 0;
        self.long = 0;
    }

    /// Hand each change to `to` as the store is to have it, in the order of
    /// the keys: the rows with `number` behind their images.
    pub fn stage(&mut self, number: u64, to: &mut impl Batch) {
        let mut record = Vec::new();
        for (key, change) in &self.changes {
            match *change {
                Change::Row { at, len, replaces } => {
                    let end = at + len as usize;
                    let tail = &mut self.bytes[end..end + NUMBER];
                    tail.copy_from_slice(&number.to_le_bytes()[..NUMBER]);
                    let value = &self.bytes[at..end + NUMBER];
                    if replaces {
                        to.put(key, value);
                    } else {
                        to.append(key, value);
                    }
                }
                Change::Gone => to.delete(key),
                Change::Entry { run, has } => {
                    let (run, row) = key.split_at(usize::from(run));
                    record.clear();
                    record.push(if has { HAS } else { HAD });
                    record.extend_from_slice(row);
                    to.append(run, &record);
                }
            }
        }
    }

    // -- written down, for whoever may have to make the changes later ------

    /// Every change, one behind the other, to `to`, and `full` called with it
    /// after each: what `read_down` makes the same buffer of.
    pub fn write_down(&self, to: &mut Vec<u8>, mut full: impl FnMut(&mut Vec<u8>)) {
        for (key, change) in &self.changes {
            let (tag, more) = match *change {
                Change::Row { len, replaces: false, .. } => (mark::ROW, len),
                Change::Row { len, replaces: true, .. } => (mark::REPLACES, len),
                Change::Gone => (mark::GONE, 0),
                Change::Entry { run, has: false } => (mark::HAD, u32::from(run)),
                Change::Entry { run, has: true } => (mark::HAS, u32::from(run)),
            };
            to.push(tag);
            to.extend_from_slice(&(key.len() as u32).to_le_bytes());
            to.extend_from_slice(&more.to_le_bytes());
            to.extend_from_slice(key);
            to.extend_from_slice(self.image(*change));
            full(to);
        }
    }

    /// Take in what was written down: a buffer, or a part of one that ends with
    /// a change. None where the bytes are nothing of the kind.
    pub fn read_down(&mut self, mut from: &[u8]) -> Option<()> {
        while let Some((tag, rest)) = from.split_first() {
            let (long, rest) = rest.split_at_checked(4)?;
            let (more, rest) = rest.split_at_checked(4)?;
            let word = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
            let (key, rest) = rest.split_at_checked(word(long) as usize)?;
            let more = word(more);
            from = rest;
            let change = match *tag {
                mark::ROW | mark::REPLACES => {
                    let (image, rest) = rest.split_at_checked(more as usize)?;
                    from = rest;
                    let at = self.bytes.len();
                    self.bytes.extend_from_slice(image);
                    self.bytes.extend_from_slice(&[0; NUMBER]);
                    Change::Row { at, len: more, replaces: *tag == mark::REPLACES }
                }
                mark::GONE => Change::Gone,
                mark::HAD | mark::HAS if more as usize <= key.len() => {
                    Change::Entry { run: u16::try_from(more).ok()?, has: *tag == mark::HAS }
                }
                _ => return None,
            };
            if self.replace(Key::new(key), Some(change)).is_some() {
                return None;
            }
        }
        Some(())
    }

    /// The rows changed, by their keys.
    pub fn changed(&self) -> impl Iterator<Item = &Key> {
        let row = |c: &Change| !matches!(c, Change::Entry { .. });
        self.changes.iter().filter(move |(_, c)| row(c)).map(|(k, _)| k)
    }
}

/// How each change is marked where it is written down.
mod mark {
    pub const ROW: u8 = 1;
    pub const REPLACES: u8 = 2;
    pub const GONE: u8 = 3;
    pub const HAD: u8 = 4;
    pub const HAS: u8 = 5;
}

/// Rows changed, bytes of image and rows more than in the store: what one
/// change is.
fn weigh(change: Option<Change>) -> (usize, usize, i64) {
    match change {
        Some(Change::Row { len, replaces, .. }) => (1, len as usize + NUMBER, i64::from(!replaces)),
        Some(Change::Gone) => (1, 0, -1),
        Some(Change::Entry { .. }) | None => (0, 0, 0),
    }
}

/// Where a commit's writes go.
pub trait Batch {
    /// The one value of the key from now on.
    fn put(&mut self, key: &[u8], value: &[u8]);
    /// One more value of the key.
    fn append(&mut self, key: &[u8], value: &[u8]);
    fn delete(&mut self, key: &[u8]);
}

pub struct Changes<'a>(Option<btree_map::Range<'a, Key, Change>>);

impl<'a> Iterator for Changes<'a> {
    type Item = (&'a Key, &'a Change);
    fn next(&mut self) -> Option<Self::Item> {
        self.0.as_mut()?.next()
    }
}

impl DoubleEndedIterator for Changes<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.as_mut()?.next_back()
    }
}

#[cfg(test)]
mod tests;
