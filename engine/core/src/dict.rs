//! What the store says of itself: the format it is in, its tables and what is
//! left of the dropped ones. It lies under index number 0, below every table.
//!
//! ```text
//! 00 v          the format
//! 00 n          the next index number
//! 00 l          the last commit's number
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
        let index = |c: &[u8]| {
            Index::new(word(&c[..4]).unwrap(), u16::from_le_bytes(c[4..].try_into().unwrap()))
        };
        Some(Table::new(rest.chunks_exact(6).map(index).collect(), 1))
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