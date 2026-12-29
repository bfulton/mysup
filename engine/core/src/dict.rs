//! What the store says of itself: the format it is in, its tables and what is
//! left of the dropped ones. It lies under index number 0, below every table.
//!
//! ```text
//! 00 v          the format
//! 00 n          the next index number
//! 00 l          the last commit's number, and the last group's; and where the
//!               binary log goes on, if there is one
//! 00 p <slot>   a prepared transaction, in parts (prepared.rs)
//! 00 t <name>   a table's indexes, the primary key's first; how often it was
//!               altered; and its layout
//! 00 r <id>     a table's rows and its next AUTO_INCREMENT value
//! 00 c <id>     what is known of an index for the optimizer (`stats`)
//! 00 d <id>     a dropped index whose keys are still to be deleted, or one that
//!               is being made
//! 00 b, 00 m, 00 o, 00 x, 00 g   what goes with the binary log (store/log.rs)
//! ```
//!
//! What is under `l` is written with every commit, and what is under `r` with
//! every one that moves it. So at any point a crash falls on, the store says
//! which commit was its last, the count is of the rows that are there, and the
//! next value is above every one in use.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::key::push_index;
use crate::layout::Layout;
use crate::stats::Stats;
use crate::store::log::Tail;

pub const FORMAT: u32 = 1;

pub const VERSION: &[u8] = b"\0v";
pub const NEXT_ID: &[u8] = b"\0n";
pub const LAST: &[u8] = b"\0l";
pub const TABLES: &[u8] = b"\0t";
pub const TALLY: &[u8] = b"\0r";
pub const COUNTS: &[u8] = b"\0c";
pub const DROPPED: &[u8] = b"\0d";
pub const PREPARED: &[u8] = b"\0p";
pub const LOG_FILES: &[u8] = b"\0b";
pub const LOG_MARKS: &[u8] = b"\0m";
pub const LOG_GONE: &[u8] = b"\0g";
pub const PIECED: &[u8] = b"\0o";
pub const XIDS: &[u8] = b"\0x";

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

pub fn log_file_key(file: u64) -> Vec<u8> {
    [LOG_FILES, &file.to_be_bytes()].concat()
}

pub fn log_mark_key(number: u64) -> Vec<u8> {
    [LOG_MARKS, &number.to_be_bytes()].concat()
}

pub fn log_mark_of(key: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(key.get(2..)?.try_into().ok()?))
}

pub fn xid_key(xid: &[u8]) -> Vec<u8> {
    [XIDS, xid].concat()
}

/// What lies under `LAST`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Last {
    /// Of the last commit that changed what others see.
    pub number: u64,
    /// Of the last group, which may have changed nothing of the kind.
    pub group: u64,
    pub log: Option<Tail>,
}

impl Last {
    pub fn encode(&self) -> Vec<u8> {
        let mut value = Vec::with_capacity(40);
        value.extend_from_slice(&self.number.to_le_bytes());
        value.extend_from_slice(&self.group.to_le_bytes());
        if let Some(log) = &self.log {
            value.extend_from_slice(&log.encode());
        }
        value
    }

    pub fn decode(value: &[u8]) -> Option<Last> {
        let (number, rest) = value.split_at_checked(8)?;
        let number = long(number)?;
        if rest.is_empty() {
            // Before there were prepared transactions a group was a commit.
            return Some(Last { number, ..Last::default() });
        }
        let (group, rest) = rest.split_at_checked(8)?;
        let log = if rest.is_empty() { None } else { Some(Tail::decode(rest)?) };
        Some(Last { number, group: long(group)?, log })
    }
}

pub fn word(value: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(value.try_into().ok()?))
}

pub fn long(value: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(value.try_into().ok()?))
}

/// An index of a table: its number, which its keys begin with, and how many
/// bytes the columns of a key take.
#[derive(Clone)]
pub struct Index {
    pub id: u32,
    /// Where each column of a key ends, counted from the first one's beginning.
    pub ends: Vec<u16>,
    pub width: u16,
    /// The number as keys have it.
    pub prefix: Vec<u8>,
    /// The commit that made it, where that was in this run of the server and
    /// after the table was made. A view from before has a part of it.
    pub born: u64,
    /// One for the index, whatever is altered.
    pub stats: Arc<Stats>,
}

impl std::fmt::Debug for Index {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "index {} of {:?}", self.id, self.ends)
    }
}

impl PartialEq for Index {
    fn eq(&self, other: &Index) -> bool {
        self.id == other.id && self.ends == other.ends
    }
}

impl Index {
    pub fn new(id: u32, ends: &[u16]) -> Index {
        let mut prefix = Vec::new();
        push_index(id, &mut prefix);
        let width = ends.last().copied().unwrap_or(0);
        Index { id, ends: ends.to_vec(), width, prefix, born: 0, stats: Arc::default() }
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
///
/// An ALTER makes another of these, for whoever opens the table after it.
pub struct Table {
    /// The primary key's first.
    pub indexes: Vec<Index>,
    /// How often it was altered: the server asks after a crash whether an ALTER
    /// was done.
    pub version: u64,
    pub layout: Layout,
    sums: Arc<Sums>,
    /// The commit after which the table is as others may see it. A view from
    /// before has none of it, or a part.
    born: AtomicU64,
}

/// What a table has whatever is altered. A commit counts in it, and may do so
/// after its transaction has been answered and the table been altered.
struct Sums {
    /// Rows committed.
    rows: AtomicI64,
    ids: Mutex<Ids>,
    /// Bytes of a row with its key on average, and the table's rows when some were
    /// looked at for it. Read for every statement: nobody may wait here.
    long: (AtomicU64, AtomicU64),
}

impl Table {
    /// A table whose first AUTO_INCREMENT value is `next`.
    pub fn new(indexes: Vec<Index>, next: u64) -> Table {
        let ids = Mutex::new(Ids { next: next.max(1), saved: next.max(1) });
        Table {
            indexes,
            version: 0,
            layout: Layout::default(),
            sums: Arc::new(Sums { rows: AtomicI64::new(0), ids, long: Default::default() }),
            born: AtomicU64::new(0),
        }
    }

    /// The table with other indexes, or with more columns.
    pub fn altered(&self, indexes: Vec<Index>, layout: Layout) -> Table {
        debug_assert!(indexes[0] == self.indexes[0]);
        Table {
            indexes,
            version: self.version + 1,
            layout,
            sums: self.sums.clone(),
            born: AtomicU64::new(self.born()),
        }
    }

    pub fn primary(&self) -> &Index {
        &self.indexes[0]
    }

    /// The numbers of its indexes.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.indexes.iter().map(|i| i.id)
    }

    /// The table as the dictionary keeps it.
    pub fn encode(&self) -> Vec<u8> {
        let mut value = vec![3, self.indexes.len() as u8];
        for index in &self.indexes {
            value.extend_from_slice(&index.id.to_le_bytes());
            value.push(index.ends.len() as u8);
            value.extend(index.ends.iter().flat_map(|end| end.to_le_bytes()));
        }
        value.extend_from_slice(&self.version.to_le_bytes());
        self.layout.encode(&mut value);
        value
    }

    pub fn decode(value: &[u8]) -> Option<Table> {
        let [form, n, rest @ ..] = value else {
            return None;
        };
        let mut rest = rest;
        let mut indexes = Vec::new();
        for _ in 0..*n {
            let (id, more) = rest.split_at_checked(4)?;
            // From before it was known what the columns are.
            let (columns, more) = if *form < 3 {
                (1, more)
            } else {
                more.split_first().map(|(n, more)| (*n, more))?
            };
            let (ends, more) = more.split_at_checked(usize::from(columns) * 2)?;
            let ends: Vec<u16> =
                ends.as_chunks().0.iter().map(|e| u16::from_le_bytes(*e)).collect();
            if ends.is_empty() || !ends.is_sorted_by(|a, b| a < b) {
                return None;
            }
            indexes.push(Index::new(word(id)?, &ends));
            rest = more;
        }
        if indexes.is_empty() {
            return None;
        }
        let mut table = Table::new(indexes, 1);
        match form {
            // From before tables could be altered.
            1 if rest.is_empty() => {}
            2 | 3 => {
                let (version, layout) = rest.split_at_checked(8)?;
                table.version = long(version)?;
                table.layout = Layout::decode(layout)?;
            }
            _ => return None,
        }
        Some(table)
    }

    pub fn rows(&self) -> i64 {
        self.sums.rows.load(Ordering::Relaxed)
    }

    /// Bytes of a row with its key, on average: zero where it is not known.
    pub fn row_bytes(&self) -> f64 {
        f64::from_bits(self.sums.long.0.load(Ordering::Relaxed))
    }

    /// Whether the table has become so much larger or smaller since rows were looked
    /// at for that, that the others may be longer or shorter.
    pub fn row_bytes_due(&self) -> bool {
        let (rows, then) = (self.rows().max(0) as u64, self.sums.long.1.load(Ordering::Relaxed));
        rows > then.saturating_mul(2) || rows < then / 2
    }

    pub fn set_row_bytes(&self, bytes: f64) {
        self.sums.long.0.store(bytes.to_bits(), Ordering::Relaxed);
        self.sums.long.1.store(self.rows().max(0) as u64, Ordering::Relaxed);
    }

    /// What is to be written with a commit after which the table has `by` rows
    /// more: nothing where the store has it already. Also the next value it
    /// says, for `tallied`.
    pub fn tally(&self, by: i64) -> Option<(Vec<u8>, u64)> {
        // Read here, by whoever writes the commit: every row of it took its
        // value from the counter, or raised it, before.
        let ids = self.sums.ids.lock().unwrap();
        if by == 0 && ids.next == ids.saved {
            return None;
        }
        let rows = (self.rows() + by).to_le_bytes();
        Some(([rows, ids.next.to_le_bytes()].concat(), ids.next))
    }

    /// What is to be written of a table that nobody else has, for its next value to
    /// be `next`.
    pub fn tally_from(&self, next: u64) -> Vec<u8> {
        [self.rows().to_le_bytes(), next.max(1).to_le_bytes()].concat()
    }

    /// That is written.
    pub fn go_on_from(&self, next: u64) {
        *self.sums.ids.lock().unwrap() = Ids { next: next.max(1), saved: next.max(1) };
    }

    /// That commit is made.
    pub fn tallied(&self, by: i64, next: u64) {
        self.sums.rows.fetch_add(by, Ordering::Relaxed);
        self.sums.ids.lock().unwrap().saved = next;
    }

    /// That commit is lost, and `by` rows with it.
    pub fn untallied(&self, by: i64) {
        self.sums.rows.fetch_sub(by, Ordering::Relaxed);
    }

    /// The store may not have what it had: the next commit is to write it.
    pub fn forget_saved(&self) {
        self.sums.ids.lock().unwrap().saved = UNKNOWN;
    }

    pub fn load_tally(&self, value: &[u8]) -> bool {
        let Some((rows, next)) = value.split_at_checked(8) else {
            return false;
        };
        let (Some(rows), Some(next)) = (long(rows), long(next)) else {
            return false;
        };
        self.sums.rows.store(rows as i64, Ordering::Relaxed);
        *self.sums.ids.lock().unwrap() = Ids { next, saved: next };
        true
    }

    /// Take the next `n` values that are `offset` and a multiple of
    /// `increment`: answers the first, and nobody else gets any of them. Where
    /// it is above `max`, there is none left and nothing is taken.
    pub fn reserve(&self, offset: u64, increment: u64, n: u64, max: u64) -> u64 {
        let mut ids = self.sums.ids.lock().unwrap();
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
        let mut ids = self.sums.ids.lock().unwrap();
        ids.next = ids.next.max(fitting(value.saturating_add(1), offset, increment));
    }

    /// The next AUTO_INCREMENT value.
    pub fn next(&self) -> u64 {
        self.sums.ids.lock().unwrap().next
    }

    /// The commit that made the table, in this run of the server. A view from
    /// before it does not have the table.
    pub fn born(&self) -> u64 {
        self.born.load(Ordering::Relaxed)
    }

    pub fn set_born(&self, number: u64) {
        self.born.store(number, Ordering::Relaxed);
    }

    /// Whether a view that has all commits up to `seen`, and none after it, has
    /// the whole of an index.
    pub fn whole_in(&self, seen: u64, index: usize) -> bool {
        self.born() <= seen && self.indexes[index].born <= seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Move, Recast};

    #[test]
    fn a_table_reads_as_it_was_written() {
        let table = Table::new(
            vec![Index::new(7, &[4]), Index::new(300, &[12]), Index::new(9999, &[8])],
            5,
        );
        table.set_born(77);
        let value = table.encode();
        let mut layout = Vec::new();
        table.layout.encode(&mut layout);
        let again = Table::decode(&value).unwrap();
        assert_eq!(again.indexes, table.indexes);
        assert_eq!(again.born(), 0, "older than every view of this run of the server");
        assert_eq!(again.indexes[1].prefix, [0xf0, 60]);
        assert_eq!(again.indexes[2].key_len(), 5 + 8);
        for bad in [&value[..0], &value[..1], &value[..value.len() - 1], &[1, 0], &[3, 1]] {
            assert!(Table::decode(bad).is_none(), "{bad:?}");
        }
        // As it was written before it was known what the columns are, and before there
        // were versions.
        let ids = [[7, 0, 0, 0, 4, 0], [44, 1, 0, 0, 12, 0], [15, 39, 0, 0, 8, 0]].concat();
        let older = [&[2, 3][..], &ids, &value[value.len() - 8 - layout.len()..]].concat();
        for old in [older, [&[1, 3][..], &ids].concat()] {
            assert_eq!(Table::decode(&old).unwrap().indexes, table.indexes);
            assert!(Table::decode(&old[..old.len() - 1]).is_none());
        }
    }

    #[test]
    fn an_altered_table_counts_with_the_one_before() {
        let table = Table::new(vec![Index::new(7, &[4]), Index::new(8, &[4])], 5);
        table.set_born(77);
        let moves = vec![Move { from: 0, to: 2, len: 9 }];
        let more =
            Recast { length: 9, base: vec![7; 11], moves, signs: Vec::new(), bits: Vec::new() };
        let layout = table.layout.with(more, 78).unwrap();
        let indexes = vec![table.indexes[0].clone(), Index::new(300, &[12])];
        let other = table.altered(indexes, layout.clone());
        assert_eq!((other.version, other.born(), other.next()), (1, 77, 5));
        table.tallied(3, 5);
        assert_eq!((other.rows(), other.reserve(1, 1, 1, 99), table.next()), (3, 5, 6));
        let again = Table::decode(&other.encode()).unwrap();
        assert_eq!((again.version, &again.layout), (1, &layout));
        assert_eq!(again.indexes, other.indexes);
    }

    #[test]
    fn a_tally_is_written_when_it_has_moved() {
        let table = Table::new(vec![Index::new(1, &[4]), Index::new(2, &[4])], 0);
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
        let table = || Table::new(vec![Index::new(1, &[4])], 1);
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
        let table = Table::new(vec![Index::new(1, &[4])], 1);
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
