//! Prepared transactions: those that have promised to commit if they are told
//! to, whatever happens meanwhile, and wait for the word.
//!
//! Each lies in the store whole, as one record that nobody reads as a row:
//!
//! ```text
//! 00 p <slot> <part>    1 <flags> <sequence> <length> <name> <tables> <changes>
//! ```
//!
//! in parts of a mebibyte or so. The word to commit makes its changes and
//! deletes the record in one batch, and the word to roll back deletes it. So
//! after a crash the record is there exactly if the changes are not.
//!
//! No two that lie there have changed the same row. The later one could only
//! have locked it after the earlier had let it go, which it does once its record
//! is gone; and the log has that before the later record, so it cannot be lost
//! without it. So they can be decided in any order.
//!
//! A slot is used again by the next one, so there are few keys, and a file gets
//! one deletion of each at most. In supdb's memory every record stays until that is
//! written out. The sequence is not used again, and tells one record under a slot
//! from the one after it.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::buffer::Batch;
use crate::dict;
use crate::key::Key;
use crate::locks::{Owner, Refused};
use crate::store::Work;

const PART: usize = 1 << 20;
const FORMAT: u8 = 1;
/// The client's own two-phase commit, and not one between the server and its
/// engines.
const OWN: u8 = 1;

/// Where a record lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Record {
    pub slot: u32,
    pub parts: u32,
    pub sequence: u64,
    /// What its commit takes of the disk, which is kept for it.
    pub room: u64,
}

impl Record {
    pub fn delete(&self, from: &mut impl Batch) {
        for part in 0..self.parts {
            from.delete(&dict::prepared_key(self.slot, part));
        }
    }
}

/// Write a transaction down. Answers in how many parts.
pub fn write(
    to: &mut impl Batch,
    slot: u32,
    sequence: u64,
    name: &[u8],
    own: bool,
    work: &Work,
) -> u32 {
    let mut bytes = vec![FORMAT, if own { OWN } else { 0 }];
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(&(work.tables.len() as u32).to_le_bytes());
    for table in &work.tables {
        bytes.extend_from_slice(&table.primary().id.to_le_bytes());
    }
    let mut parts = 0;
    let mut put = |bytes: &mut Vec<u8>| {
        to.put(&dict::prepared_key(slot, parts), bytes);
        bytes.clear();
        parts += 1;
    };
    work.buffer.write_down(&mut bytes, |bytes| {
        if bytes.len() >= PART {
            put(bytes);
        }
    });
    if !bytes.is_empty() {
        put(&mut bytes);
    }
    parts
}

/// A record as it was read: the tables by their numbers, for whoever knows
/// them, and the changes.
pub struct Read {
    pub record: Record,
    pub name: Vec<u8>,
    pub own: bool,
    pub tables: Vec<u32>,
    pub work: Work,
}

/// The sequence of the record that begins with these bytes.
pub fn sequence_of(first: &[u8]) -> Option<u64> {
    dict::long(first.get(2..10)?).filter(|_| first[0] == FORMAT)
}

/// Read a record, of all its parts in their order.
pub fn read(slot: u32, parts: &[Vec<u8>]) -> Option<Read> {
    fn split<'a>(from: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (one, rest) = from.split_at_checked(n)?;
        *from = rest;
        Some(one)
    }
    let mut from = &parts.first()?[..];
    let sequence = sequence_of(from)?;
    let own = split(&mut from, 10)?[1] & OWN != 0;
    let long = dict::word(split(&mut from, 4)?)? as usize;
    let name = split(&mut from, long)?.to_vec();
    let count = dict::word(split(&mut from, 4)?)? as usize;
    let tables = split(&mut from, count.checked_mul(4)?)?;
    let tables = tables.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
    let mut work = Work::default();
    work.buffer.read_down(from)?;
    for part in &parts[1..] {
        work.buffer.read_down(part)?;
    }
    let room = work.buffer.to_write();
    let record = Record { slot, parts: parts.len() as u32, sequence, room };
    Some(Read { record, name, own, tables, work })
}

/// The records of what was read under `dict::PREPARED`, by their slots.
pub fn sort_out(found: Vec<(Vec<u8>, Vec<u8>)>) -> Option<Vec<(u32, Vec<Vec<u8>>)>> {
    let mut all: Vec<(u32, Vec<Vec<u8>>)> = Vec::new();
    for (key, value) in found {
        let (slot, part) = dict::prepared_of(&key)?;
        if part == 0 {
            all.push((slot, Vec::new()));
        }
        let (last, parts) = all.last_mut()?;
        if *last != slot || parts.len() != part as usize {
            return None;
        }
        parts.push(value);
    }
    Some(all)
}

/// Slots nobody uses, and the next sequence.
pub struct Slots(Mutex<Free>);

struct Free {
    free: BTreeSet<u32>,
    /// None from here on was ever used.
    next: u32,
    sequence: u64,
}

impl Slots {
    /// `used` are those with a record, and `sequence` is above all of theirs.
    pub fn new(used: &BTreeSet<u32>, sequence: u64) -> Slots {
        let next = used.last().map_or(0, |s| s + 1);
        let free = (0..next).filter(|s| !used.contains(s)).collect();
        Slots(Mutex::new(Free { free, next, sequence }))
    }

    /// A slot and a sequence for a record. The lowest slot, so that as few keys
    /// as can be are written again and again.
    pub fn take(&self) -> (u32, u64) {
        let mut free = self.0.lock().unwrap();
        let slot = free.free.pop_first().unwrap_or_else(|| {
            free.next += 1;
            free.next - 1
        });
        free.sequence += 1;
        (slot, free.sequence)
    }

    /// Its record is gone, or was never written.
    pub fn give_back(&self, slot: u32) {
        self.0.lock().unwrap().free.insert(slot);
    }

    pub fn used(&self) -> usize {
        let free = self.0.lock().unwrap();
        free.next as usize - free.free.len()
    }
}

/// A prepared transaction without a session.
pub struct Alone {
    pub record: Record,
    pub work: Box<Work>,
    pub owner: Arc<Owner>,
    pub locked: Vec<Key>,
}

enum Standing {
    /// A session has it, or is about to decide it.
    Held,
    Alone(Alone),
}

struct Known {
    own: bool,
    /// The tables it has changed, by the numbers of their primary keys.
    tables: Vec<u32>,
    standing: Standing,
    /// `tell` has answered it.
    told: bool,
}

/// Every prepared transaction that can outlive its session, by its name.
#[derive(Default)]
pub struct Registry {
    known: Mutex<HashMap<Vec<u8>, Known>>,
    changed: Condvar,
}

/// How long whoever decides a transaction waits for the session that is just
/// about to leave it behind.
const LEAVING: Duration = Duration::from_secs(10);

fn have_changed(known: &HashMap<Vec<u8>, Known>, table: u32) -> bool {
    known.values().any(|k| k.tables.contains(&table))
}

impl Registry {
    fn known(&self) -> MutexGuard<'_, HashMap<Vec<u8>, Known>> {
        self.known.lock().unwrap()
    }

    /// The session of the caller has prepared it.
    pub fn hold(&self, name: &[u8], own: bool, tables: Vec<u32>) {
        let known = Known { own, tables, standing: Standing::Held, told: false };
        self.known().insert(name.to_vec(), known);
    }

    /// Its session leaves it, or there never was one: it was found in the store.
    pub fn leave(&self, name: Vec<u8>, own: bool, tables: Vec<u32>, alone: Alone) {
        let known = Known { own, tables, standing: Standing::Alone(alone), told: false };
        self.known().insert(name, known);
        self.changed.notify_all();
    }

    /// It is decided.
    pub fn forget(&self, name: &[u8]) {
        self.known().remove(name);
        self.changed.notify_all();
    }

    /// Take one that has no session, to decide it. Until `forget` or `leave` is
    /// called it counts as held.
    pub fn claim(&self, name: &[u8]) -> Option<(Alone, bool, Vec<u32>)> {
        let until = Instant::now() + LEAVING;
        let mut known = self.known();
        loop {
            let one = known.get_mut(name)?;
            if let Standing::Alone(alone) = std::mem::replace(&mut one.standing, Standing::Held) {
                return Some((alone, one.own, one.tables.clone()));
            }
            let left = until.checked_duration_since(Instant::now())?;
            known = self.changed.wait_timeout(known, left).unwrap().0;
        }
    }

    /// The names of up to `most` that have no session, and of those no call has
    /// answered. Once one answers with fewer than were asked for, all are told
    /// again: the server asks until then, and begins anew later.
    pub fn tell(&self, most: usize) -> Vec<Vec<u8>> {
        let mut names = Vec::new();
        let mut known = self.known();
        for (name, one) in known.iter_mut() {
            if names.len() < most && !one.told && matches!(one.standing, Standing::Alone(_)) {
                one.told = true;
                names.push(name.clone());
            }
        }
        if names.len() < most {
            known.values_mut().for_each(|one| one.told = false);
        }
        names
    }

    /// Whether one of them has changed a table.
    pub fn have_changed(&self, table: u32) -> bool {
        have_changed(&self.known(), table)
    }

    /// Wait until none of them has changed a table, but no longer than `most`.
    /// `stop` is asked now and then.
    pub fn wait_for(
        &self,
        table: u32,
        most: Duration,
        stop: impl Fn() -> bool,
    ) -> Result<(), Refused> {
        const ASK: Duration = Duration::from_millis(100);
        let began = Instant::now();
        let mut known = self.known();
        while have_changed(&known, table) {
            let left = most.saturating_sub(began.elapsed());
            if left.is_zero() {
                return Err(Refused::Timeout);
            }
            known = self.changed.wait_timeout(known, left.min(ASK)).unwrap().0;
            if stop() {
                return Err(Refused::Killed);
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.known().len()
    }

    pub fn poisoned(&self) -> bool {
        self.known.is_poisoned()
    }

    /// The room that is kept for those without a session.
    #[cfg(test)]
    pub fn rooms(&self) -> u64 {
        let known = self.known();
        let room = |one: &Known| match &one.standing {
            Standing::Alone(alone) => alone.record.room,
            Standing::Held => 0,
        };
        known.values().map(room).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Parts(Vec<(Vec<u8>, Vec<u8>)>);

    impl Batch for Parts {
        fn put(&mut self, key: &[u8], value: &[u8]) {
            self.0.push((key.to_vec(), value.to_vec()));
        }
        fn append(&mut self, _: &[u8], _: &[u8]) {
            unreachable!("a record's parts have one value each");
        }
        fn delete(&mut self, key: &[u8]) {
            self.0.retain(|(k, _)| k != key);
        }
    }

    /// Of a record with a part that is missing, or that is cut or of another form,
    /// nothing is made up.
    #[test]
    fn a_record_is_read_whole_or_not_at_all() {
        let mut work = Work::default();
        for i in 0..5u8 {
            work.buffer.put_row(&[0, 0, 0, 1, i], &vec![i; 600 << 10], i % 2 == 0);
        }
        work.buffer.delete_row(&[0, 0, 0, 1, 9]);
        let mut parts = Parts::default();
        for (slot, name) in [(3, "one"), (4, "other")] {
            assert_eq!(write(&mut parts, slot, 70, name.as_bytes(), slot == 3, &work), 3);
        }
        let Parts(all) = &parts;
        let sorted = sort_out(all.clone()).unwrap();
        assert_eq!(
            sorted.iter().map(|(slot, p)| (*slot, p.len())).collect::<Vec<_>>(),
            [(3, 3), (4, 3)]
        );
        for ((slot, parts), name) in sorted.iter().zip(["one", "other"]) {
            let read = read(*slot, parts).unwrap();
            assert_eq!((&read.name[..], read.own), (name.as_bytes(), *slot == 3));
            let record = Record { slot: *slot, parts: 3, sequence: 70, room: read.record.room };
            assert_eq!((read.record, read.record.room), (record, work.buffer.to_write()));
            assert!(read.work.buffer.changed().eq(work.buffer.changed()));
        }
        // One missing in the middle, or the first.
        for gone in [0, 1, 3, 4] {
            let mut some = all.clone();
            some.remove(gone);
            assert!(sort_out(some).is_none(), "without {gone}");
        }
        let one = &sorted[0].1;
        for cut in [0, 1, 9, 13, 17, 20, one[0].len() - 1] {
            assert!(read(3, &[one[0][..cut].to_vec()]).is_none(), "{cut}");
        }
        let mut other = one.clone();
        other[0][0] = FORMAT + 1;
        assert!(read(3, &other).is_none());
        let mut left = Parts(all.clone());
        Record { slot: 3, parts: 3, sequence: 70, room: 0 }.delete(&mut left);
        assert_eq!(left.0, all[3..]);
    }

    /// Somebody who is to decide a transaction and comes before its session has left it
    /// is told as soon as it has, and as soon as it is decided.
    #[test]
    fn who_waits_for_a_session_is_told() {
        let known = Registry::default();
        for leaves in [true, false] {
            known.hold(b"x", true, vec![7]);
            std::thread::scope(|s| {
                let began = Instant::now();
                let claims = s.spawn(|| known.claim(b"x").map(|(alone, ..)| alone.record.slot));
                std::thread::sleep(Duration::from_millis(30));
                let record = Record { slot: 5, ..Record::default() };
                let owner = Arc::new(Owner::new(1));
                let alone = Alone { record, work: Box::default(), owner, locked: Vec::new() };
                if leaves {
                    known.leave(b"x".to_vec(), true, vec![7], alone);
                } else {
                    known.forget(b"x");
                }
                assert_eq!(claims.join().unwrap(), leaves.then_some(5));
                assert!(began.elapsed() < LEAVING / 2);
            });
            assert_eq!(known.have_changed(7), leaves);
        }
        assert_eq!(known.claim(b"y").map(|_| ()), None);
    }
}
