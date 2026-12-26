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
    grown: Grown,
}

/// How far a run has grown since it was folded last. To know this nobody has to
/// look at its rows.
#[derive(Default)]
pub struct Grown {
    /// Rows that came in a fold's record, and records that did not.
    pub folded: usize,
    pub loose: usize,
}

impl Grown {
    pub fn add(&mut self, record: &[u8], width: usize) {
        match record.first() {
            Some(&ROWS) => self.folded += record.len() / width,
            _ => self.loose += 1,
        }
    }

    /// Whether the records written since the last fold are enough to be
    /// worth another: as many as the rows it left, and an eighth of what is
    /// past 64. So a row is folded again a few times in its life, and a
    /// reader passes over no more than it finds.
    pub fn wants_fold(&self) -> bool {
        let most = self.folded.min(64) + self.folded.saturating_sub(64) / 8;
        self.loose >= most.max(4)
    }
}

impl Run {
    pub fn begin(&mut self, width: usize) {
        self.width = width;
        self.rows.clear();
        self.later.clear();
        self.grown = Grown::default();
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
            ROWS if self.grown.loose + self.grown.folded == 0 => {
                self.rows.extend_from_slice(names);
            }
            HAS | HAD if names.len() == self.width => self.note(*kind, names),
            _ => return false,
        }
        self.grown.add(record, self.width);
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

    pub fn wants_fold(&self) -> bool {
        self.grown.wants_fold()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{longer, Dice};
    use std::collections::BTreeSet;

    fn name(n: u64, width: usize) -> Vec<u8> {
        let mut name = vec![0; width];
        name[width - 1] = n as u8;
        name[0] ^= (n >> 8) as u8;
        name
    }

    fn read(records: &[Vec<u8>], width: usize) -> Run {
        let mut run = Run::default();
        run.begin(width);
        for record in records {
            assert!(run.push(record), "{record:?}");
        }
        run
    }

    #[test]
    fn a_run_holds_what_was_said_last() {
        for seed in 0..300 * longer() {
            let mut dice = Dice::new(seed);
            let width = [1, 2, 4, 13][dice.roll(4) as usize];
            let names = 1 + dice.roll(400);
            let mut records: Vec<Vec<u8>> = Vec::new();
            let mut rows: BTreeSet<Vec<u8>> = BTreeSet::new();
            for _ in 0..dice.roll(300) {
                // Mostly upwards, as rows are put.
                let n = if dice.one_in(3) { dice.roll(names) } else { rows.len() as u64 % names };
                let row = name(n, width);
                let kind = if dice.one_in(3) { HAD } else { HAS };
                if kind == HAS {
                    rows.insert(row.clone());
                } else {
                    rows.remove(&row);
                }
                records.push([&[kind], &row[..]].concat());
                if dice.one_in(40) {
                    let mut run = read(&records, width);
                    run.finish();
                    let mut record = Vec::new();
                    assert_eq!(run.folded(&mut record), !rows.is_empty());
                    records = if rows.is_empty() { Vec::new() } else { vec![record] };
                }
            }
            let expected: Vec<u8> = rows.iter().flatten().copied().collect();
            let mut run = read(&records, width);
            assert_eq!(run.finish(), expected, "seed {seed}");
            for n in 0..names {
                let row = name(n, width);
                let said = records.iter().rev().find_map(|r| says(r, &row));
                assert_eq!(said.unwrap_or(false), rows.contains(&row), "seed {seed}");
            }
            // The reader's own say comes last.
            let mut run = read(&records, width);
            for _ in 0..dice.roll(9) {
                let row = name(dice.roll(names), width);
                let has = dice.one_in(2);
                run.push_own(if has { HAS } else { HAD }, &row);
                if has {
                    rows.insert(row);
                } else {
                    rows.remove(&row);
                }
            }
            let expected: Vec<u8> = rows.iter().flatten().copied().collect();
            assert_eq!(run.finish(), expected, "seed {seed}");
        }
    }

    /// As changes of an index write them: a row that enters was not there, and
    /// one that leaves was.
    #[test]
    fn records_add_up_to_the_rows() {
        let mut dice = Dice::new(5);
        let (mut rows, mut count) = (BTreeSet::new(), 0);
        for _ in 0..2_000 {
            let row = name(dice.roll(500), 4);
            let kind = if rows.remove(&row) { HAD } else { HAS };
            if kind == HAS {
                rows.insert(row.clone());
            }
            count += weigh(&[&[kind], &row[..]].concat(), 4);
            assert_eq!(count, rows.len() as i64);
        }
        let fold = [&[ROWS][..], &rows.iter().flatten().copied().collect::<Vec<u8>>()].concat();
        assert_eq!(weigh(&fold, 4), rows.len() as i64);
        assert_eq!((weigh(&[], 4), weigh(&[9, 1, 2, 3, 4], 4)), (0, 0));
    }

    #[test]
    fn what_is_no_record_is_refused() {
        let mut run = Run::default();
        run.begin(2);
        let bad: [&[u8]; 8] = [
            &[],
            &[HAS],
            &[HAS, 1],
            &[HAS, 1, 2, 3, 4],
            &[ROWS],
            &[ROWS, 1],
            &[0, 1, 2],
            &[4, 1, 2],
        ];
        for bad in bad {
            assert!(!run.push(bad), "{bad:?}");
        }
        assert!(run.push(&[ROWS, 1, 2, 3, 4]));
        assert!(!run.push(&[ROWS, 5, 6]), "a fold is a run's first record");
        run.begin(2);
        assert!(run.push(&[HAD, 1, 2]) && !run.push(&[ROWS, 5, 6]));
        assert_eq!(says(&[], &[1, 2]), None);
    }

    /// A run that only grows: what folds cost is a few times each row, and
    /// what a reader passes over is bounded by what it finds.
    #[test]
    fn folds_come_seldom_and_soon_enough() {
        let mut records: Vec<Vec<u8>> = Vec::new();
        let (mut written, mut folds) = (0, 0);
        for n in 0..20_000u32 {
            records.push([&[HAS][..], &n.to_be_bytes()].concat());
            // Reading all of it each time would take too long here.
            if n % 64 != 0 && n > 256 {
                continue;
            }
            let mut run = read(&records, 4);
            let loose = records.len() - 1;
            assert!(loose <= 4 + n as usize / 2 + 65, "{loose} of {n}");
            if run.wants_fold() {
                run.finish();
                let mut record = Vec::new();
                run.folded(&mut record);
                written += record.len();
                folds += 1;
                records = vec![record];
            }
        }
        assert!(written < 12 * 20_000 * 4, "{written} bytes in {folds} folds");
        // A run of one row that comes and goes stays short.
        let mut run = Run::default();
        run.begin(1);
        for i in 0..4 {
            assert!(!run.wants_fold());
            run.push(&[if i % 2 == 0 { HAS } else { HAD }, 7]);
        }
        assert!(run.wants_fold());
    }
}
