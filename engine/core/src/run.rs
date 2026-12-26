//! An index key's run: which rows have the key.
//!
//! A run is what supdb holds under the key, a sequence of records in the
//! order they were written:
//!
//! ```text
//! 1 <row>          this row has the key
//! 2 <row>          this row no longer has it
//! 3 <row> <row>..  the rows that have it, in order: what a fold leaves
//! ```
//!
//! A row is named by its primary key, without the index number in front, and
//! the last record about a row is the one that holds. So a change of an index
//! is one append, which reads nothing, and a run grows with every change until
//! a fold writes it anew as one record.

/// The kinds. 4 is set aside, for a run cut into parts.
pub const HAS: u8 = 1;
pub const HAD: u8 = 2;
pub const ROWS: u8 = 3;

/// A run as it is read, and then the rows that are in it. Used again and
/// again: it keeps its room.
#[derive(Default)]
pub struct Run {
    /// Bytes of a row's name.
    width: usize,
    /// The rows, in order, each once. Complete after `finish`.
    rows: Vec<u8>,
    /// Records that do not simply add a row above all the others.
    later: Vec<u8>,
    order: Vec<u32>,
    merged: Vec<u8>,
    /// Rows that came in a fold's record, and records that did not.
    folded: usize,
    loose: usize,
}

impl Run {
    pub fn begin(&mut self, width: usize) {
        self.width = width;
        self.rows.clear();
        self.later.clear();
        self.folded = 0;
        self.loose = 0;
    }

    /// The next record of the run. False where it is none.
    pub fn push(&mut self, record: &[u8]) -> bool {
        let Some((kind, names)) = record.split_first() else {
            return false;
        };
        if self.width == 0 || names.is_empty() || names.len() % self.width != 0 {
            return false;
        }
        match *kind {
            ROWS if self.rows.is_empty() && self.later.is_empty() => {
                self.rows.extend_from_slice(names);
                self.folded += names.len() / self.width;
            }
            HAS | HAD if names.len() == self.width => {
                self.loose += 1;
                self.note(*kind, names);
            }
            _ => return false,
        }
        true
    }

    /// A record of the reader's own, which nobody has written yet.
    pub fn push_own(&mut self, kind: u8, name: &[u8]) {
        debug_assert_eq!(name.len(), self.width);
        self.note(kind, name);
    }

    fn note(&mut self, kind: u8, name: &[u8]) {
        let above = self.later.is_empty()
            && (self.rows.is_empty() || &self.rows[self.rows.len() - self.width..] < name);
        if above {
            if kind == HAS {
                self.rows.extend_from_slice(name);
            }
        } else {
            self.later.push(kind);
            self.later.extend_from_slice(name);
        }
    }

    /// The rows of the run, in order, one name after another.
    pub fn finish(&mut self) -> &[u8] {
        if !self.later.is_empty() {
            self.settle();
        }
        &self.rows
    }

    fn settle(&mut self) {
        let (width, step) = (self.width, self.width + 1);
        let later = &self.later;
        let name = |i: u32| &later[i as usize * step + 1..][..width];
        self.order.clear();
        self.order.extend(0..(later.len() / step) as u32);
        self.order.sort_unstable_by(|a, b| name(*a).cmp(name(*b)).then(a.cmp(b)));
        self.merged.clear();
        // Rows of `rows` that are in `merged`, or dropped for good.
        let mut taken = 0;
        let mut i = 0;
        while i < self.order.len() {
            let row = name(self.order[i]);
            while i + 1 < self.order.len() && name(self.order[i + 1]) == row {
                i += 1;
            }
            let holds = later[self.order[i] as usize * step] == HAS;
            let upto = taken + below(&self.rows[taken * width..], width, row);
            self.merged.extend_from_slice(&self.rows[taken * width..upto * width]);
            taken = upto;
            if self.rows[taken * width..].starts_with(row) {
                taken += 1;
            }
            if holds {
                self.merged.extend_from_slice(row);
            }
            i += 1;
        }
        self.merged.extend_from_slice(&self.rows[taken * width..]);
        std::mem::swap(&mut self.rows, &mut self.merged);
        self.later.clear();
    }

    /// Whether the records written since the last fold are enough to be
    /// worth another: as many as the rows it left, and an eighth of what is
    /// past 64. So a row is folded again a few times in its life, and a
    /// reader passes over no more than it finds.
    pub fn wants_fold(&self) -> bool {
        let most = self.folded.min(64) + self.folded.saturating_sub(64) / 8;
        self.loose >= most.max(4)
    }

    /// The run as one record, or nothing where no row is left. After
    /// `finish`.
    pub fn folded(&self, to: &mut Vec<u8>) -> bool {
        debug_assert!(self.later.is_empty());
        to.clear();
        to.push(ROWS);
        to.extend_from_slice(&self.rows);
        !self.rows.is_empty()
    }
}

/// What one record says of one row: that it is in the run, that it is not, or
/// nothing.
pub fn says(record: &[u8], name: &[u8]) -> Option<bool> {
    let (kind, rows) = record.split_first()?;
    match *kind {
        ROWS => {
            let at = below(rows, name.len(), name) * name.len();
            Some(rows[at..].starts_with(name))
        }
        HAS | HAD if rows == name => Some(*kind == HAS),
        _ => None,
    }
}

/// How many rows more a run has for one record.
pub fn weigh(record: &[u8], width: usize) -> i64 {
    match record.split_first() {
        Some((&ROWS, rows)) => (rows.len() / width) as i64,
        Some((&HAS, _)) => 1,
        Some((&HAD, _)) => -1,
        _ => 0,
    }
}

/// How many of the names in `rows`, which are in order, are below `name`.
fn below(rows: &[u8], width: usize, name: &[u8]) -> usize {
    let (mut low, mut high) = (0, rows.len() / width);
    while low < high {
        let mid = (low + high) / 2;
        if &rows[mid * width..][..width] < name {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    low
}
