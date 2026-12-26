use super::*;
use crate::key::push_index;
use crate::run::says;
use crate::testing::{longer, Dice};

/// What the store has: rows by key, and rows in runs.
#[derive(Clone, Default, PartialEq, Debug)]
struct State {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    runs: BTreeMap<Vec<u8>, Vec<Vec<u8>>>,
}

impl State {
    fn has(&self, run: &[u8], row: &[u8]) -> bool {
        let records = self.runs.get(run).into_iter().flatten().rev();
        records.into_iter().find_map(|r| says(r, row)).unwrap_or(false)
    }
}

/// A commit applied, that checks what each write is good for.
struct Apply<'a>(&'a mut State, u64);

impl Batch for Apply<'_> {
    fn put(&mut self, key: &[u8], value: &[u8]) {
        let (image, number) = value.split_at(value.len() - NUMBER);
        assert_eq!(number, &self.1.to_le_bytes()[..NUMBER]);
        assert!(self.0.rows.insert(key.to_vec(), image.to_vec()).is_some(), "nothing replaced");
    }
    fn append(&mut self, key: &[u8], value: &[u8]) {
        if key[0] != ROWS_ID as u8 {
            self.0.runs.entry(key.to_vec()).or_default().push(value.to_vec());
            return;
        }
        let (image, number) = value.split_at(value.len() - NUMBER);
        assert_eq!(number, &self.1.to_le_bytes()[..NUMBER]);
        assert!(self.0.rows.insert(key.to_vec(), image.to_vec()).is_none(), "two under one key");
    }
    fn delete(&mut self, key: &[u8]) {
        assert!(self.0.rows.remove(key).is_some(), "nothing deleted");
    }
}

const ROWS_ID: u32 = 1;
const RUNS_ID: u32 = 2;

fn key(id: u32, n: u64) -> Vec<u8> {
    let mut key = Vec::new();
    push_index(id, &mut key);
    key.extend_from_slice(&(n as u16).to_be_bytes());
    // Some keys are long enough to lie elsewhere.
    key.extend_from_slice(&vec![7; (n % 3 * 14) as usize]);
    key
}

/// The transaction's own state, as it should be.
#[derive(Clone, PartialEq, Debug)]
struct Own {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    entries: BTreeMap<(Vec<u8>, Vec<u8>), bool>,
}

struct Pair {
    dice: Dice,
    store: State,
    buffer: Buffer,
    own: Own,
    statement: Own,
    savepoints: Vec<(Savepoint, Own)>,
    alone: bool,
}

const NAMES: u64 = 30;

impl Pair {
    fn begin(&mut self) {
        self.alone = self.dice.one_in(4);
        self.buffer.begin(self.alone);
        let mut entries = BTreeMap::new();
        for run in 0..5 {
            for n in 0..NAMES {
                let (run, row) = (key(RUNS_ID, run), name(n));
                let has = self.store.has(&run, &row);
                entries.insert((run, row), has);
            }
        }
        self.own = Own { rows: self.store.rows.clone(), entries };
        self.statement = self.own.clone();
        self.savepoints.clear();
    }

    fn step(&mut self) {
        let n = self.dice.roll(NAMES);
        match self.dice.roll(40) {
            0..=15 => {
                let key = key(ROWS_ID, n);
                let len = [5, 5, 5, 40][self.dice.roll(4) as usize];
                let image = vec![self.dice.roll(250) as u8; len];
                self.buffer.put_row(&key, &image, self.store.rows.contains_key(&key));
                self.own.rows.insert(key, image);
            }
            16..=20 => {
                let key = key(ROWS_ID, n);
                if self.own.rows.remove(&key).is_some() {
                    self.buffer.delete_row(&key);
                }
            }
            21..=31 => {
                let run = key(RUNS_ID, self.dice.roll(5));
                let has = self.own.entries.get_mut(&(run.clone(), name(n))).unwrap();
                *has = !*has;
                self.buffer.set_entry(&run, &name(n), *has);
            }
            32..=34 => {
                self.buffer.statement();
                self.statement = self.own.clone();
            }
            35 => {
                self.buffer.undo_statement();
                if self.alone {
                    // All of it is gone, and the next one begins.
                    self.begin();
                    return;
                }
                self.own = self.statement.clone();
                // What a trigger of the statement made is gone with it.
                let began = self.buffer.statement.undo;
                self.savepoints.retain(|(s, _)| s.undo <= began);
            }
            36 | 37 => {
                let savepoint = self.buffer.savepoint();
                self.savepoints.push((savepoint, self.own.clone()));
            }
            38 if !self.savepoints.is_empty() => {
                let i = self.dice.roll(self.savepoints.len() as u64) as usize;
                self.savepoints.truncate(i + 1);
                let (savepoint, own) = self.savepoints[i].clone();
                self.buffer.back_to(savepoint);
                self.own = own;
                // The server goes back between statements, or in one where a
                // trigger does: a statement that began later is no more.
                self.buffer.statement();
                self.statement = self.own.clone();
            }
            39 if !self.savepoints.is_empty() => {
                let i = self.dice.roll(self.savepoints.len() as u64) as usize;
                let (savepoint, _) = self.savepoints.remove(i);
                self.buffer.forget(savepoint);
            }
            _ => {}
        }
        self.check();
    }

    fn check(&self) {
        let mut rows = self.store.rows.clone();
        let mut moved = 0;
        let mut entries = 0;
        for (key, change) in self.buffer.all() {
            match change {
                Change::Row { replaces, .. } => {
                    let there = rows.insert(key.to_vec(), self.buffer.image(*change).to_vec());
                    assert_eq!(there.is_some(), *replaces);
                    moved += i64::from(!replaces);
                }
                Change::Gone => {
                    assert!(rows.remove(&key[..]).is_some());
                    moved -= 1;
                }
                Change::Entry { run, has } => {
                    let (run, row) = key.split_at(usize::from(*run));
                    assert_eq!(self.own.entries[&(run.to_vec(), row.to_vec())], *has);
                    assert_ne!(self.store.has(run, row), *has, "a change that changes nothing");
                    entries += 1;
                }
            }
        }
        assert_eq!(rows, self.own.rows);
        let differ = |((run, row), has): (&(Vec<u8>, Vec<u8>), &bool)| {
            usize::from(self.store.has(run, row) != *has)
        };
        assert_eq!(entries, self.own.entries.iter().map(differ).sum::<usize>());
        assert_eq!(self.buffer.moved(ROWS_ID), moved);
        assert_eq!(self.buffer.changed_rows(), self.buffer.changes.len() - entries);
        let long: usize = self.buffer.changes.keys().map(Key::heap).sum();
        assert_eq!(self.buffer.long, long);
        let used = self.buffer.changes.values().map(|c| match c {
            Change::Row { len, .. } => *len as usize + NUMBER,
            _ => 0,
        });
        assert_eq!(self.buffer.used, used.sum::<usize>());
        assert!(self.buffer.used <= self.buffer.bytes.len());
    }
}

fn name(n: u64) -> Vec<u8> {
    (n as u16).to_be_bytes().to_vec()
}

#[test]
fn a_buffer_is_what_was_done_and_not_undone() {
    for seed in 0..12 * longer() {
        let own = Own { rows: BTreeMap::new(), entries: BTreeMap::new() };
        let mut pair = Pair {
            dice: Dice::new(seed),
            store: State::default(),
            buffer: Buffer::default(),
            own: own.clone(),
            statement: own,
            savepoints: Vec::new(),
            alone: false,
        };
        for number in 1..40 {
            pair.begin();
            for _ in 0..pair.dice.roll(60) {
                pair.step();
            }
            if pair.dice.one_in(5) {
                pair.buffer.clear();
                assert!(pair.buffer.is_empty() && pair.buffer.size() == 0);
                continue;
            }
            // Made twice, as where the first commit fails.
            let mut trial = pair.store.clone();
            pair.buffer.stage(number + 900, &mut Apply(&mut trial, number + 900));
            pair.buffer.stage(number, &mut Apply(&mut pair.store, number));
            assert_eq!(trial, pair.store);
            pair.buffer.clear();
            assert_eq!(pair.store.rows, pair.own.rows, "seed {seed}");
            for ((run, row), has) in &pair.own.entries {
                assert_eq!(pair.store.has(run, row), *has, "seed {seed}");
            }
        }
    }
}

#[test]
fn a_row_changed_again_and_again_takes_no_more_room() {
    let mut buffer = Buffer::default();
    buffer.begin(true);
    for i in 0..10_000u32 {
        buffer.put_row(&key(ROWS_ID, 1), &i.to_be_bytes(), true);
    }
    assert!(buffer.size() < 200, "in one statement");
    buffer.clear();
    buffer.begin(false);
    for i in 0..200_000u32 {
        buffer.put_row(&key(ROWS_ID, 1), &[i as u8; 90], true);
        buffer.statement();
    }
    assert!(buffer.size() < 2 * SLACK, "statement after statement: {}", buffer.size());
    assert_eq!(buffer.image(buffer.get(&key(ROWS_ID, 1)).unwrap()), [(199_999u32) as u8; 90]);
    buffer.clear();
    assert!(buffer.bytes.capacity() <= SLACK);
}

#[test]
fn a_range_ends_where_it_was_told() {
    let mut buffer = Buffer::default();
    buffer.begin(false);
    let k = |n| [1u8, n];
    for n in [2, 4, 6] {
        buffer.put_row(&k(n), &[n], false);
    }
    let of = |from: u8, to: Bound<&[u8]>| -> Vec<u8> {
        buffer.range(&k(from), to).map(|(key, _)| key[1]).collect()
    };
    assert_eq!(of(2, Bound::Excluded(&k(6))), [2, 4]);
    assert_eq!(of(3, Bound::Included(&k(6))), [4, 6]);
    assert_eq!(of(3, Bound::Unbounded), [4, 6]);
    assert_eq!(of(4, Bound::Included(&k(4))), [4]);
    assert_eq!(of(4, Bound::Excluded(&k(4))), []);
    assert_eq!(of(6, Bound::Included(&k(2))), []);
    let back: Vec<u8> = buffer.range(&k(0), Bound::Unbounded).rev().map(|(k, _)| k[1]).collect();
    assert_eq!(back, [6, 4, 2]);
}

/// What the server does of itself: the second of a name takes the first one's
/// place, and nothing is said of those between.
#[test]
fn savepoints_go_as_the_server_has_them_go() {
    let mut buffer = Buffer::default();
    buffer.begin(false);
    let put = |buffer: &mut Buffer, n: u8| buffer.put_row(&[1, n], &[n], false);
    let has = |buffer: &Buffer| -> Vec<u8> { buffer.all().map(|(key, _)| key[1]).collect() };
    let a = buffer.savepoint();
    put(&mut buffer, 1);
    let b = buffer.savepoint();
    put(&mut buffer, 2);
    buffer.forget(a);
    let a = buffer.savepoint();
    put(&mut buffer, 3);
    buffer.statement();
    buffer.back_to(a);
    assert_eq!(has(&buffer), [1, 2]);
    buffer.back_to(b);
    assert_eq!(has(&buffer), [1]);
    put(&mut buffer, 4);
    buffer.undo_statement();
    assert_eq!(has(&buffer), [1], "the last statement began behind what is undone");
    put(&mut buffer, 4);
    buffer.back_to(b);
    assert_eq!(has(&buffer), [1]);
    assert_eq!(buffer.savepoints.len(), 1, "what came after it is no more");
    assert_eq!(buffer.bytes.len(), 1 + NUMBER, "nor are its images");
    buffer.forget(b);
    buffer.statement();
    assert!(buffer.undo.is_empty(), "nothing needs a list any more");
    // A trigger's, in a statement that is a transaction by itself: what it
    // changed before is not listed, and the savepoint needs none of that.
    buffer.clear();
    buffer.begin(true);
    put(&mut buffer, 1);
    let inside = buffer.savepoint();
    put(&mut buffer, 1);
    put(&mut buffer, 2);
    buffer.back_to(inside);
    assert_eq!(has(&buffer), [1]);
    buffer.undo_statement();
    assert!(buffer.is_empty() && buffer.moved(1) == 0);
}
