//! What the store says of itself: the format it is in, its tables and what is
//! left of the dropped ones. It lies under index number 0, below every table.
//!
//! ```text
//! 00 v          the format
//! 00 n          the next index number
//! 00 l          the last commit's number, and the last group's
//! 00 p <slot>   a prepared transaction, in parts (prepared.rs)
//! 00 t <name>   a table's indexes, the primary key's first
//! 00 r <id>     a table's rows and its next AUTO_INCREMENT value
//! 00 c <id>     rows and keys of a table's indexes when last counted
//! 00 d <id>     a dropped index whose keys are still to be deleted
//! ```
//!
//! What is under `l` is written with every commit, and what is under `r` with
//! every one that moves it. So at any point a crash falls on, the store says
//! which commit was its last, the count is of the rows that are there, and the
//! next value is above every one in use.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

use crate::key::push_index;

pub const FORMAT: u32 = 1;

pub const VERSION: &[u8] = b"\0v";
pub const NEXT_ID: &[u8] = b"\0n";
pub const LAST: &[u8] = b"\0l";
pub const TABLES: &[u8] = b"\0t";
pub const TALLY: &[u8] = b"\0r";
pub const COUNTS: &[u8] = b"\0c";
pub const DROPPED: &[u8] = b"\0d";
pub const PREPARED: &[u8] = b"\0p";

pub fn table_key(name: &str) -> Vec<u8> {
    [TABLES, name.as_bytes()].concat()
}

pub fn tally_key(id: u32) -> Vec<u8> {
    [TALLY, &id.to_be_bytes()].concat()
}

pub fn counts_key(id: u32) -> Vec<u8> {
    [COUNTS, &id.to_be_bytes()].concat()
}

pub fn dropped_key(id: u32) -> Vec<u8> {
    [DROPPED, &id.to_be_bytes()].concat()
}

/// The number at the end of such a key.
pub fn id_of(key: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(key.get(2..)?.try_into().ok()?))
}

pub fn prepared_key(slot: u32, part: u32) -> [u8; 10] {
    let mut key = [0; 10];
    key[..2].copy_from_slice(PREPARED);
    key[2..6].copy_from_slice(&slot.to_be_bytes());
    key[6..].copy_from_slice(&part.to_be_bytes());
    key
}

/// What the keys of every part of a slot begin with.
pub fn slot_prefix(slot: u32) -> [u8; 6] {
    *prepared_key(slot, 0).first_chunk().unwrap()
}

/// The slot and the part of such a key.
pub fn prepared_of(key: &[u8]) -> Option<(u32, u32)> {
    let (slot, part) = key.get(2..)?.split_at_checked(4)?;
    Some((u32::from_be_bytes(slot.try_into().ok()?), u32::from_be_bytes(part.try_into().ok()?)))
}

/// What lies under `LAST`: the number of the last commit that changed what
/// others see, and that of the last group, which may have changed nothing of
/// the kind.
pub fn encode_last(number: u64, group: u64) -> [u8; 16] {
    let mut value = [0; 16];
    value[..8].copy_from_slice(&number.to_le_bytes());
    value[8..].copy_from_slice(&group.to_le_bytes());
    value
}

pub fn last(value: &[u8]) -> Option<(u64, u64)> {
    let (number, group) = value.split_at_checked(8)?;
    // Before there were prepared transactions a group was a commit.
    let group = if group.is_empty() { 0 } else { long(group)? };
    Some((long(number)?, group))
}

pub fn word(value: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(value.try_into().ok()?))
}

pub fn long(value: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(value.try_into().ok()?))
}

/// An index of a table: its number, which its keys begin with, and how many
/// bytes the columns of a key take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub id: u32,
    pub width: u16,
    /// The number as keys have it.
    pub prefix: Vec<u8>,
}

impl Index {
    pub fn new(id: u32, width: u16) -> Index {
        let mut prefix = Vec::new();
        push_index(id, &mut prefix);
        Index { id, width, prefix }
    }

    /// Bytes of a key of this index.
    pub fn key_len(&self) -> usize {
        self.prefix.len() + usize::from(self.width)
    }
}

/// The least value at or above `from` that is `offset` and a multiple of
/// `increment`, with an `offset` above `increment` taken for none, as the
/// server does.
fn fitting(from: u64, offset: u64, increment: u64) -> u64 {
    let increment = increment.max(1);
    let offset = if offset > increment { 0 } else { offset };
    if from <= offset {
        return offset;
    }
    let steps = (from - offset).div_ceil(increment);
    steps.saturating_mul(increment).saturating_add(offset)
}

pub fn encode_counted(counted: &[Counted]) -> Vec<u8> {
    counted.iter().flat_map(|c| [c.rows.to_le_bytes(), c.keys.to_le_bytes()].concat()).collect()
}

/// What an index held when it was last counted.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Counted {
    pub rows: u64,
    pub keys: u64,
}

/// A table's AUTO_INCREMENT values.
struct Ids {
    /// The next to be given, one at least. It may stand past the greatest the
    /// column can hold: so its end is known.
    next: u64,
    /// What the store has.
    saved: u64,
}

/// No value to be given is this: it stands for not knowing what the store has.
const UNKNOWN: u64 = 0;

/// A table, for as long as anybody uses it: under one name today and perhaps
/// under another tomorrow, so the name is not here.
pub struct Table {
    /// The primary key's first.
    pub indexes: Vec<Index>,
    /// Rows committed.
    rows: AtomicI64,
    ids: Mutex<Ids>,
    counted: RwLock<Vec<Counted>>,
    /// The commit after which the table is as others may see it. A view from
    /// before has none of it, or a part.
    born: AtomicU64,
}

impl Table {
    /// A table whose first AUTO_INCREMENT value is `next`.
    pub fn new(indexes: Vec<Index>, next: u64) -> Table {
        let n = indexes.len();
        Table {
            indexes,
            rows: AtomicI64::new(0),
            ids: Mutex::new(Ids { next: next.max(1), saved: next.max(1) }),
            counted: RwLock::new(vec![Counted::default(); n]),
            born: AtomicU64::new(0),
        }
    }

    pub fn primary(&self) -> &Index {
        &self.indexes[0]
    }

    /// The indexes as the dictionary keeps them.
    pub fn encode(&self) -> Vec<u8> {
        let mut value = vec![1, self.indexes.len() as u8];
        for index in &self.indexes {
            value.extend_from_slice(&index.id.to_le_bytes());
            value.extend_from_slice(&index.width.to_le_bytes());
        }
        value
    }

    pub fn decode(value: &[u8]) -> Option<Table> {
        let [1, n, rest @ ..] = value else {
            return None;
        };
        if *n == 0 || rest.len() != usize::from(*n) * 6 {
            return None;
        }
        let index =
            |c: &[u8; 6]| Index::new(word(&c[..4]).unwrap(), u16::from_le_bytes([c[4], c[5]]));
        Some(Table::new(rest.as_chunks().0.iter().map(index).collect(), 1))
    }

    pub fn rows(&self) -> i64 {
        self.rows.load(Ordering::Relaxed)
    }

    /// What is to be written with a commit after which the table has `by` rows
    /// more: nothing where the store has it already. Also the next value it
    /// says, for `tallied`.
    pub fn tally(&self, by: i64) -> Option<(Vec<u8>, u64)> {
        // Read here, by whoever writes the commit: every row of it took its
        // value from the counter, or raised it, before.
        let ids = self.ids.lock().unwrap();
        if by == 0 && ids.next == ids.saved {
            return None;
        }
        let rows = (self.rows() + by).to_le_bytes();
        Some(([rows, ids.next.to_le_bytes()].concat(), ids.next))
    }

    /// That commit is made.
    pub fn tallied(&self, by: i64, next: u64) {
        self.rows.fetch_add(by, Ordering::Relaxed);
        self.ids.lock().unwrap().saved = next;
    }

    /// That commit is lost, and `by` rows with it.
    pub fn untallied(&self, by: i64) {
        self.rows.fetch_sub(by, Ordering::Relaxed);
    }

    /// The store may not have what it had: the next commit is to write it.
    pub fn forget_saved(&self) {
        self.ids.lock().unwrap().saved = UNKNOWN;
    }

    pub fn load_tally(&self, value: &[u8]) -> bool {
        let Some((rows, next)) = value.split_at_checked(8) else {
            return false;
        };
        let (Some(rows), Some(next)) = (long(rows), long(next)) else {
            return false;
        };
        self.rows.store(rows as i64, Ordering::Relaxed);
        *self.ids.lock().unwrap() = Ids { next, saved: next };
        true
    }

    /// Take the next `n` values that are `offset` and a multiple of
    /// `increment`: answers the first, and nobody else gets any of them. Where
    /// it is above `max`, there is none left and nothing is taken.
    pub fn reserve(&self, offset: u64, increment: u64, n: u64, max: u64) -> u64 {
        let mut ids = self.ids.lock().unwrap();
        let first = fitting(ids.next, offset, increment);
        if first <= max {
            ids.next = first.saturating_add(n.max(1).saturating_mul(increment.max(1)));
        }
        first
    }

    /// A row with this value was put: what is given from now on is above it.
    pub fn raise(&self, value: u64, offset: u64, increment: u64, max: u64) {
        if value > max {
            return;
        }
        let mut ids = self.ids.lock().unwrap();
        ids.next = ids.next.max(fitting(value.saturating_add(1), offset, increment));
    }

    /// The next AUTO_INCREMENT value.
    pub fn next(&self) -> u64 {
        self.ids.lock().unwrap().next
    }

    pub fn counted(&self) -> Vec<Counted> {
        self.counted.read().unwrap().clone()
    }

    pub fn set_counted(&self, counted: Vec<Counted>) {
        *self.counted.write().unwrap() = counted;
    }

    pub fn load_counted(&self, value: &[u8]) -> bool {
        if value.len() != self.indexes.len() * 16 {
            return false;
        }
        let counted =
            |c: &[u8; 16]| Counted { rows: long(&c[..8]).unwrap(), keys: long(&c[8..]).unwrap() };
        self.set_counted(value.as_chunks().0.iter().map(counted).collect());
        true
    }

    /// The commit that made the table, in this run of the server. A view from
    /// before it does not have the table.
    pub fn born(&self) -> u64 {
        self.born.load(Ordering::Relaxed)
    }

    pub fn set_born(&self, number: u64) {
        self.born.store(number, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_reads_as_it_was_written() {
        let table = Table::new(vec![Index::new(7, 4), Index::new(300, 12), Index::new(9999, 8)], 5);
        table.set_born(77);
        let value = table.encode();
        let again = Table::decode(&value).unwrap();
        assert_eq!(again.indexes, table.indexes);
        assert_eq!(again.born(), 0, "older than every view of this run of the server");
        assert_eq!(again.indexes[1].prefix, [0xf0, 60]);
        assert_eq!(again.indexes[2].key_len(), 5 + 8);
        for bad in [&value[..0], &value[..1], &value[..value.len() - 1], &[1, 0], &[2, 1]] {
            assert!(Table::decode(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_tally_is_written_when_it_has_moved() {
        let table = Table::new(vec![Index::new(1, 4), Index::new(2, 4)], 0);
        assert_eq!((table.next(), table.tally(0)), (1, None), "there is no value 0");
        let (value, next) = table.tally(10).unwrap();
        assert_eq!(table.rows(), 0, "the commit is not made yet");
        table.tallied(10, next);
        assert_eq!((table.rows(), table.tally(0)), (10, None));
        assert_eq!(table.reserve(1, 1, 5, 127), 1);
        let (value2, next2) = table.tally(0).unwrap();
        // Between the write and its commit another takes one more: it is for
        // the next commit to write.
        assert_eq!(table.reserve(1, 1, 1, 127), 6);
        table.tallied(0, next2);
        assert!(table.tally(0).is_some());
        for (value, rows, next) in [(value, 10, 1), (value2, 10, 6)] {
            let again = Table::decode(&table.encode()).unwrap();
            assert!(again.load_tally(&value));
            assert_eq!((again.rows(), again.next(), again.tally(0)), (rows, next, None));
            assert!(!again.load_tally(&value[1..]) && !again.load_tally(&[]));
        }
    }

    #[test]
    fn values_are_given_once_and_fit() {
        let table = || Table::new(vec![Index::new(1, 4)], 1);
        let t = table();
        assert_eq!([t.reserve(5, 10, 2, 999), t.reserve(5, 10, 1, 999), t.next()], [5, 25, 35]);
        // As the server: an offset above the increment is none.
        let t = table();
        assert_eq!([t.reserve(7, 5, 1, 999), t.next()], [5, 10]);
        // The end of a column: the last value is given, and then no more.
        let t = table();
        t.raise(126, 1, 1, 127);
        assert_eq!([t.reserve(1, 1, 1, 127), t.next()], [127, 128]);
        assert_eq!([t.reserve(1, 1, 1, 127), t.next()], [128, 128]);
        // One beyond it leaves the counter, as a negative one does, read as
        // it is without its sign.
        t.raise(200, 1, 1, 127);
        t.raise(-3i64 as u64, 1, 1, 127);
        assert_eq!(t.next(), 128);
        // The end of all numbers.
        let t = table();
        t.raise(u64::MAX - 1, 1, 1, u64::MAX);
        assert_eq!([t.reserve(1, 1, 3, u64::MAX), t.next()], [u64::MAX, u64::MAX]);
        t.raise(u64::MAX, 3, 7, u64::MAX);
        assert_eq!(t.next(), u64::MAX);
        // Between what is given there is what was put.
        let t = table();
        t.raise(26, 5, 10, 999);
        assert_eq!([t.next(), t.reserve(5, 10, 1, 999), t.next()], [35, 35, 45]);
        t.raise(3, 5, 10, 999);
        assert_eq!(t.next(), 45, "never lower");
    }

    #[test]
    fn many_who_take_values_get_different_ones() {
        let table = Table::new(vec![Index::new(1, 4)], 1);
        let mut all: Vec<u64> = std::thread::scope(|s| {
            let take = |who: u64| {
                let table = &table;
                move || {
                    let mut got = Vec::new();
                    for i in 0..2_000 {
                        let n = 1 + (who + i) % 4;
                        let first = table.reserve(2, 3, n, u64::MAX);
                        got.extend((0..n).map(|k| first + k * 3));
                        if i % 50 == 0 {
                            table.raise(first + 100, 2, 3, u64::MAX);
                        }
                    }
                    got
                }
            };
            let threads: Vec<_> = (0..4).map(|who| s.spawn(take(who))).collect();
            threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        let n = all.len();
        assert!(all.iter().all(|v| v % 3 == 2));
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "given twice");
    }

    #[test]
    fn counts_read_as_they_were_written() {
        let table = Table::new(vec![Index::new(1, 4), Index::new(2, 4)], 1);
        let counted = vec![Counted { rows: 9, keys: 9 }, Counted { rows: 9, keys: 2 }];
        assert!(table.load_counted(&encode_counted(&counted)));
        assert_eq!(table.counted(), counted);
        assert!(!table.load_counted(&[0; 31]) && !table.load_counted(&[]));
    }

    #[test]
    fn a_dictionary_key_says_its_number() {
        for id in [0, 1, 300, u32::MAX] {
            for key in [tally_key(id), counts_key(id), dropped_key(id)] {
                assert_eq!(id_of(&key), Some(id));
                assert_eq!(id_of(&key[..5]), None);
            }
        }
        // What stands alone lies below every table and is not taken for one.
        let alone = [VERSION, NEXT_ID, LAST];
        assert!(alone.iter().all(|key| !key.starts_with(TABLES)));
        assert!(table_key("a") > LAST.to_vec());
        assert_eq!(table_key("d/t")[TABLES.len()..], *b"d/t");
        assert_eq!((word(&7u32.to_le_bytes()), word(&[1; 3])), (Some(7), None));
        assert_eq!((long(&7u64.to_le_bytes()), long(&[1; 9])), (Some(7), None));
    }
}
