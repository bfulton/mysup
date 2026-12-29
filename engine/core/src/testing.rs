//! What the core's tests share: a host that remembers what it was told, a
//! store in a directory of its own, and a table of small rows.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use supdb::Options;

use crate::buffer::NUMBER;
use crate::cursor::{Cursor, Shape};
use crate::dict::Table;
use crate::locks::{Client, Mode};
use crate::run::Run;
use crate::store::{Handle, Host, Level, Store};
use crate::trans::{number_of, Stop, Trans};

/// Numbers from a seed.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    /// Below `n`.
    pub fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
    /// Once in `n` times.
    pub fn one_in(&mut self, n: u64) -> bool {
        self.roll(n) == 0
    }
}

/// How many times as long as usual the random tests run.
pub fn longer() -> u64 {
    std::env::var("MYSUP_TEST_LONGER").ok().and_then(|n| n.parse().ok()).unwrap_or(1)
}

/// What the host was told, and how often that the server's log has grown.
#[derive(Default)]
pub struct Told(pub Mutex<Vec<(Level, String)>>, pub AtomicU64);

impl Host for Told {
    fn log(&self, level: Level, message: &str) {
        self.0.lock().unwrap().push((level, message.to_string()));
    }
    fn log_grew(&self) {
        self.1.fetch_add(1, Ordering::SeqCst);
    }
    fn die(&self, message: &str) {
        self.log(Level::Error, message);
        panic!("the store would have the server die: {message}");
    }
}

thread_local!(static PAUSES: RefCell<Option<Dice>> = const { RefCell::new(None) });

/// Have this thread pause at a `race!` now and then.
pub fn with_pauses(seed: u64) {
    PAUSES.set(Some(Dice::new(seed)));
}

pub fn pause() {
    PAUSES.with_borrow_mut(|dice| match dice.as_mut().map(|dice| (dice.roll(24), dice)) {
        Some((0, dice)) => std::thread::sleep(Duration::from_micros(dice.roll(300))),
        Some((1..=3, _)) => std::thread::yield_now(),
        _ => {}
    });
}

/// A client nobody kills.
pub struct Calm;
impl Client for Calm {}

pub fn options() -> Options {
    Options {
        // Small, so that a short test sees seals, merges and partitions.
        seal_bytes: 64 << 10,
        partition_bytes: Some(256 << 10),
        ..crate::store::fixed_options()
    }
}

/// A store in a directory that goes with it.
pub struct Home {
    pub dir: PathBuf,
    pub store: Arc<Store>,
    pub told: Arc<Told>,
}

impl Home {
    pub fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("mysup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let told = Arc::new(Told::default());
        let store = Store::open(&dir, options(), told.clone()).unwrap();
        Home { dir, store, told }
    }

    /// Close the store, or let it die, and open it again.
    pub fn again(&mut self, crash: bool) {
        if crash {
            self.store.crash();
        } else {
            self.store.close().unwrap();
        }
        self.store = Store::open(&self.dir, options(), self.told.clone()).unwrap();
    }

    /// A table of `Small` rows.
    pub fn small(&self, name: &str) -> Arc<Table> {
        self.store.create(name, &ENDS, 1, false).unwrap();
        self.store.table(name).unwrap()
    }

    pub fn trans(&self) -> Trans {
        Trans::new(self.store.clone(), Box::new(Calm))
    }

    /// The whole store, as it is.
    pub fn dump(&self) -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
        let mut all: Vec<(Vec<u8>, Vec<Vec<u8>>)> = Vec::new();
        let handle = Handle::default();
        let reader = self.store.handle(&handle).unwrap();
        reader
            .scan(&[], usize::MAX, |k, v| match all.last_mut() {
                Some((key, values)) if key == k => values.push(v.to_vec()),
                _ => all.push((k.to_vec(), vec![v.to_vec()])),
            })
            .unwrap();
        all
    }

    /// The rows of a table as the store has them, each with its number.
    pub fn rows(&self, table: &Table) -> BTreeMap<u32, (Small, u64)> {
        entries_of(&self.dump(), table).unwrap()
    }
}

/// The rows of a table in a dump of the whole store, each with its number, or
/// where an index does not hold the entries of those rows and no others.
pub fn entries_of(
    all: &[(Vec<u8>, Vec<Vec<u8>>)],
    table: &Table,
) -> Result<BTreeMap<u32, (Small, u64)>, String> {
    let mut rows = BTreeMap::new();
    let mut entries: Vec<BTreeSet<(&[u8], [u8; 4])>> = vec![BTreeSet::new(); 3];
    let mut run = Run::default();
    for (key, values) in all {
        let Some(i) = table.indexes.iter().position(|i| key.starts_with(&i.prefix)) else {
            continue;
        };
        if key.len() != table.indexes[i].key_len() || (i == 0 && values.len() != 1) {
            return Err(format!("index {i}: key {key:?} with {} values", values.len()));
        }
        if i == 0 {
            let number = number_of(&values[0]).unwrap();
            let mut row = [0; IMAGE];
            let given = table.layout.give(number, &values[0][..values[0].len() - NUMBER], &mut row);
            given.map_err(|why| format!("a row of commit {number}: {why:?}"))?;
            let row = Small::read(&row);
            if *key != row.key(table) {
                return Err(format!("{row:?} is under {key:?}"));
            }
            rows.insert(row.id, (row, number));
            continue;
        }
        run.begin(4);
        if let Some(value) = values.iter().find(|value| !run.push(value)) {
            return Err(format!("index {i}: no record of a run: {value:?}"));
        }
        for name in run.finish().as_chunks::<4>().0 {
            if !entries[i].insert((key, *name)) {
                return Err(format!("index {i}: {name:?} is twice in {key:?}"));
            }
        }
    }
    for (i, entries) in entries.iter().enumerate().take(table.indexes.len()).skip(1) {
        let expected: Vec<_> =
            rows.values().map(|(row, _)| (row.run(table, i), row.id.to_be_bytes())).collect();
        let expected: BTreeSet<_> = expected.iter().map(|(run, id)| (&run[..], *id)).collect();
        if *entries != expected {
            let more: Vec<_> = entries.difference(&expected).take(4).collect();
            let less: Vec<_> = expected.difference(entries).take(4).collect();
            return Err(format!("index {i}: entries without a row {more:?}, missing {less:?}"));
        }
    }
    Ok(rows)
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Where the columns end in the keys of a table of small rows: the primary key and
/// two indexes, of one column each.
pub const ENDS: [&[u16]; 3] = [&[4], &[2], &[1]];
pub const IMAGE: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Small {
    pub id: u32,
    /// Index 1.
    pub k: u16,
    /// Index 2.
    pub g: u8,
    pub pay: u32,
}

impl Small {
    pub fn image(&self) -> [u8; IMAGE] {
        let mut to = [0; IMAGE];
        to[..4].copy_from_slice(&self.id.to_be_bytes());
        to[4..6].copy_from_slice(&self.k.to_be_bytes());
        to[6] = self.g;
        to[7..].copy_from_slice(&self.pay.to_be_bytes());
        to
    }

    pub fn read(image: &[u8]) -> Small {
        assert_eq!(image.len(), IMAGE);
        Small {
            id: u32::from_be_bytes(image[..4].try_into().unwrap()),
            k: u16::from_be_bytes(image[4..6].try_into().unwrap()),
            g: image[6],
            pay: u32::from_be_bytes(image[7..].try_into().unwrap()),
        }
    }

    pub fn key(&self, table: &Table) -> Vec<u8> {
        key(table, self.id)
    }

    /// Its run in index `i`.
    pub fn run(&self, table: &Table, i: usize) -> Vec<u8> {
        let mut key = table.indexes[i].prefix.clone();
        match i {
            1 => key.extend_from_slice(&self.k.to_be_bytes()),
            _ => key.push(self.g),
        }
        key
    }

    /// Its key in index `i`, the primary key's included.
    pub fn at(&self, table: &Table, i: usize) -> Vec<u8> {
        match i {
            0 => self.key(table),
            _ => self.run(table, i),
        }
    }

    /// Its keys in both indexes, as a write takes them.
    pub fn runs(&self, table: &Table) -> Vec<u8> {
        [self.run(table, 1), self.run(table, 2)].concat()
    }

    pub fn insert(
        &self,
        trans: &mut Trans,
        table: &Arc<Table>,
        most: Duration,
    ) -> Result<(), Stop> {
        self.insert_or(Mode::Shared, trans, table, most)
    }

    /// Insert it. A row that is there already is to be locked as `found` says.
    pub fn insert_or(
        &self,
        found: Mode,
        trans: &mut Trans,
        table: &Arc<Table>,
        most: Duration,
    ) -> Result<(), Stop> {
        trans.insert(table, &self.key(table), &self.image(), &self.runs(table), found, most)
    }

    /// Change this row, as it was read, to `to`.
    pub fn update(
        &self,
        to: &Small,
        trans: &mut Trans,
        table: &Arc<Table>,
        most: Duration,
    ) -> Result<(), Stop> {
        let moves = self.id != to.id;
        let (mut changed, mut runs) = (0, Vec::new());
        for i in 1..=2 {
            let (old, new) = (self.run(table, i), to.run(table, i));
            if moves || old != new {
                changed |= 1 << (i - 1);
                runs.extend([old, new].concat());
            }
        }
        let new_key = moves.then(|| to.key(table));
        let new_key = new_key.as_deref();
        trans.update(table, &self.key(table), new_key, &to.image(), changed, &runs, most)
    }

    pub fn delete(&self, trans: &mut Trans, table: &Arc<Table>) -> Result<(), Stop> {
        trans.delete(table, &self.key(table), &self.runs(table))
    }
}

/// How the core learns a small row's keys.
pub struct Keys(pub Arc<Table>);

impl Shape for Keys {
    fn keys(&self, image: &[u8], key: &mut [u8], runs: &mut [u8]) {
        let row = Small::read(image);
        key.copy_from_slice(&row.key(&self.0));
        runs.copy_from_slice(&row.runs(&self.0));
    }
}

/// Compare a table with its indexes.
pub fn check(trans: &mut Trans, table: &Arc<Table>) -> Result<Option<String>, Stop> {
    cursor(table).check(trans, &Keys(table.clone()), IMAGE)
}

pub fn cursor(table: &Arc<Table>) -> Cursor {
    Cursor::new(table.clone())
}

pub fn key(table: &Table, id: u32) -> Vec<u8> {
    [&table.primary().prefix[..], &id.to_be_bytes()].concat()
}
