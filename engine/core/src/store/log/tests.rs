use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::thread;

use super::*;
use crate::store::tests::strays;
use crate::testing::*;
use crate::trans::Isolation;

const LONG: Duration = Duration::from_secs(20);

/// The state before a group is how many there were before it, since the log began.
fn state(n: usize) -> [u8; 8] {
    (n as u64).to_le_bytes()
}

/// Every byte of the group with this number, for whoever compares.
fn events(n: usize, len: usize) -> Vec<u8> {
    let mut bytes = state(n).to_vec();
    bytes.extend((0..len).map(|i| (n * 7 + i) as u8));
    bytes
}

fn all_of(reader: &mut Tailing, dice: &mut Dice) -> Vec<u8> {
    let mut all = Vec::new();
    loop {
        let mut buf = vec![0; 1 + dice.roll(5_000) as usize];
        let got = reader.read(&mut buf).unwrap();
        if got == 0 {
            assert!(!reader.available());
            return all;
        }
        all.extend_from_slice(&buf[..got]);
    }
}

struct Model {
    home: Home,
    dice: Dice,
    /// The place of each group since the log began, and its bytes.
    groups: Vec<(u64, u64, Vec<u8>)>,
    /// The first of a file, for those that are there.
    files: BTreeMap<u64, usize>,
    /// Transactions by name: their events, while they are prepared.
    prepared: BTreeMap<Vec<u8>, Vec<u8>>,
    decided: BTreeMap<Vec<u8>, Said>,
    rows: u32,
    names: u32,
    over: Vec<Vec<u8>>,
    /// Files that a group was to be in which was refused.
    holes: BTreeSet<u64>,
    fails: bool,
    reopened: u64,
    done: BTreeMap<&'static str, u64>,
}

impl Model {
    fn new(seed: u64) -> Model {
        let home = Home::new(&format!("log-{seed}"));
        home.small("t");
        assert!(!home.store.log_begun());
        home.store.log_flush(&state(0)).unwrap();
        home.store.log_most(20_000);
        let (groups, files) = (Vec::new(), BTreeMap::from([(0, 0)]));
        let (prepared, decided, done) = Default::default();
        let dice = Dice::new(seed + 1);
        Model {
            home,
            dice,
            groups,
            files,
            prepared,
            decided,
            rows: 0,
            names: 0,
            over: Vec::new(),
            holes: BTreeSet::new(),
            fails: seed.is_multiple_of(2),
            reopened: 0,
            done,
        }
    }

    fn did(&mut self, what: &'static str) {
        *self.done.entry(what).or_default() += 1;
    }

    /// Pieces, with some of them undone on the way.
    fn run(&mut self) -> (Running, Vec<u8>) {
        let before = self.home.store.undone();
        let mut running = Running::new(self.home.store.clone());
        let (mut bytes, mut points) = (Vec::new(), vec![(running.savepoint(), 0)]);
        for _ in 0..1 + self.dice.roll(6) {
            if self.dice.one_in(4) {
                let (savepoint, len) = points[self.dice.roll(points.len() as u64) as usize];
                running.back_to(savepoint);
                bytes.truncate(len);
                points.retain(|p| p.0 <= savepoint);
                self.did("undone");
            }
            let piece = events(self.groups.len(), self.dice.roll(2_000) as usize);
            if let Err(why) = running.write(&piece) {
                assert!(self.fails && self.home.store.undone() > before, "{why}");
                self.did("refused");
                drop(running);
                return self.run();
            }
            bytes.extend(piece);
            points.push((running.savepoint(), bytes.len()));
        }
        if self.dice.one_in(8) {
            running.back_to(0);
            bytes.clear();
        }
        if self.fails && self.dice.one_in(20) {
            self.home.store.fault(|db| db.fail_next_wal_sync());
        }
        (running, bytes)
    }

    /// A group, with whatever it may have. Pieces are lost when the store is opened
    /// again before the commit, and then the group is refused.
    fn group(&mut self, xid: Option<Vec<u8>>) {
        while !self.try_group(xid.clone()) {
            self.did("refused");
        }
    }

    /// Committed with a row or by itself.
    fn try_group(&mut self, xid: Option<Vec<u8>>) -> bool {
        let n = self.groups.len();
        let store = self.home.store.clone();
        let len = match self.dice.roll(8) {
            0 => 3_000,
            1 => 0,
            _ => 300,
        };
        let first = events(n, 20);
        let rest = events(n, self.dice.roll(len + 1) as usize);
        let mut bytes = [&first[..], &rest].concat();
        let (mut running, before) = (Vec::new(), store.undone());
        let of = xid.as_ref().and_then(|xid| self.prepared.remove(xid));
        if let Some(of) = of {
            bytes.extend(of);
        } else if self.dice.one_in(5) {
            for _ in 0..1 + self.dice.roll(2) {
                let (one, more) = self.run();
                bytes.extend(more);
                running.push(one);
            }
        }
        let at = store.log_at();
        let now = state(n);
        let group = Group {
            first: &first,
            rest: &rest,
            pieces: running.iter_mut().filter_map(|r| r.take()).collect(),
            state: if at.state { &now } else { &[] },
            xid: xid.as_deref(),
        };
        let entry = store.log_entry(group);
        if at.begins {
            self.files.insert(at.file, n);
        }
        let may_fail = || store.undone() > before && !running.is_empty();
        if xid.is_some() || self.dice.one_in(3) {
            let place = Place::default();
            store.log_write(&place, entry);
            if let Err(why) = store.log_written(&place) {
                assert!(may_fail(), "{why}");
                self.holes.insert(at.file);
                return false;
            }
            self.groups.push((at.file, at.offset, bytes));
            self.decided.extend(xid.map(|xid| (xid, Said::Committed)));
            self.did("by itself");
            return true;
        }
        let table = store.table("t").unwrap();
        let mut trans = self.home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        let row = !self.dice.one_in(10);
        if row {
            let row = Small { id: self.rows, k: 1, g: 0, pay: n as u32 };
            row.insert(&mut trans, &table, LONG).unwrap();
        }
        trans.commit_logged(entry);
        if let Err(why) = trans.commit() {
            assert!(may_fail(), "{why:?}");
            self.holes.insert(at.file);
            return false;
        }
        self.groups.push((at.file, at.offset, bytes));
        self.rows += u32::from(row);
        self.did("with a transaction");
        true
    }

    fn step(&mut self) {
        let store = self.home.store.clone();
        match self.dice.roll(100) {
            0..70 => self.group(None),
            70..75 => {
                drop(self.run());
                self.did("given up");
            }
            75..80 => {
                self.names += 1;
                let name = format!("x{}", self.names).into_bytes();
                // A client may use a name again, at once.
                let name = self.over.pop().unwrap_or(name);
                let (mut running, bytes) = self.run();
                if store.log_prepare(&name, 2, running.take()).is_err() {
                    assert!(store.undone() > 0);
                    self.did("refused");
                    return;
                }
                self.prepared.insert(name, bytes);
                self.did("prepared");
            }
            80..88 => {
                let Some(name) = self.prepared.keys().next().cloned() else {
                    return;
                };
                if self.dice.one_in(2) {
                    self.group(Some(name));
                } else {
                    self.prepared.remove(&name);
                    store.log_roll_back(&name).unwrap();
                    self.decided.insert(name, Said::RolledBack);
                }
                self.did("decided");
            }
            88..94 => {
                if let Some((name, _)) = self.decided.pop_first() {
                    // Some are forgotten one by one, and some many at once.
                    assert_eq!(store.log_over(&name), None);
                    if self.dice.one_in(3) {
                        self.over.push(name);
                    }
                    if self.dice.one_in(2) {
                        store.log_forget(store.log_all_over()).unwrap();
                    }
                }
            }
            94..96 => {
                store.log_flush(&state(self.groups.len())).unwrap();
                let file = self.files.last_key_value().unwrap().0 + 1;
                self.files.insert(file, self.groups.len());
                self.did("another file");
            }
            96..98 => {
                let files: Vec<u64> = self.files.keys().copied().collect();
                let to = files[self.dice.roll(files.len() as u64) as usize];
                store.log_purge(to).unwrap();
                self.files.retain(|file, _| *file >= to);
                self.did("purged");
            }
            _ if self.dice.one_in(20) => {
                store.log_reset(&state(0)).unwrap();
                self.groups.clear();
                self.holes.clear();
                self.files = BTreeMap::from([(0, 0)]);
                self.did("began anew");
            }
            _ => {}
        }
    }

    fn compare(&mut self) {
        let store = self.home.store.clone();
        let files = store.log_files();
        let known: Vec<u64> = self.files.keys().copied().collect();
        assert_eq!(files.iter().map(|f| f.number).collect::<Vec<_>>(), known);
        for file in &files {
            let of = self.groups.iter().filter(|g| g.0 == file.number);
            let size = of.map(|g| g.1 + g.2.len() as u64).max().unwrap_or(0);
            // One that was refused had its place, and that stays empty.
            let holes = self.holes.contains(&file.number);
            assert!(file.size == size || (holes && file.size > size), "{file:?} {size}");
        }
        let first = *self.files.values().next().unwrap();
        assert_eq!(store.log_first_state().unwrap(), state(first));
        let from = |n: usize| self.groups[n..].iter().flat_map(|g| g.2.clone()).collect::<Vec<_>>();
        // From the beginning, and one file alone.
        let mut reader = store.log_seek(None, 0).unwrap().unwrap();
        assert_eq!(all_of(&mut reader, &mut self.dice), from(first));
        let file = files[self.dice.roll(files.len() as u64) as usize].number;
        let mut reader = store.log_seek(Some(file), 0).unwrap().unwrap();
        reader.only_this_file();
        let of: Vec<u8> =
            self.groups.iter().filter(|g| g.0 == file).flat_map(|g| g.2.clone()).collect();
        let mut got = vec![0; of.len() + 1];
        assert_eq!(reader.read(&mut got).unwrap(), of.len());
        assert_eq!(got[..of.len()], of);
        // From a place, which may be inside a group.
        if self.groups.len() > first {
            let n = first + self.dice.roll((self.groups.len() - first) as u64) as usize;
            let (file, offset, bytes) = &self.groups[n];
            let inside = self.dice.roll(bytes.len() as u64);
            let at = if inside == 0 { n } else { n + 1 };
            let mut reader = store.log_seek(Some(*file), offset + inside).unwrap().unwrap();
            assert_eq!(all_of(&mut reader, &mut self.dice), from(at));
            assert!(store.log_seek(Some(file + 1_000), 0).unwrap().is_none());
        }
        // From a state.
        for _ in 0..4 {
            let to = self.dice.roll(self.groups.len() as u64 + 3) as usize;
            let mut last = None;
            let found = store.log_find(|state| {
                let n = dict::long(state).unwrap() as usize;
                if n <= to {
                    last = Some(n);
                }
                Ok(n <= to)
            });
            let Some(mut reader) = found.unwrap() else {
                assert!(to < first, "{to} was not found");
                continue;
            };
            let last = last.unwrap();
            assert!(last >= first && last <= to, "{first} {last} {to}");
            if let Some((file, offset, _)) = self.groups.get(last) {
                assert_eq!((reader.file, reader.offset), (*file, *offset));
            }
            let end = to.min(self.groups.len());
            let passed: usize = self.groups[last..end].iter().map(|g| g.2.len()).sum();
            let most = self.groups[last..end].iter().map(|g| g.2.len()).max().unwrap_or(0);
            assert!(passed as u64 <= MARK_EVERY + 2 * most as u64, "{passed} bytes for nothing");
            assert_eq!(all_of(&mut reader, &mut self.dice), from(last));
        }
        // What is known by name. Those forgotten may be there again.
        let xids: BTreeMap<_, _> = store.log_xids().into_iter().collect();
        for name in self.prepared.keys() {
            assert_eq!((xids[name].said, xids[name].engines), (Said::Prepared, 2));
        }
        for (name, said) in &self.decided {
            assert_eq!(xids[name].said, *said);
        }
        let table = store.table("t").unwrap();
        assert_eq!(self.home.rows(&table).len() as u32, self.rows);
        self.did("compared");
    }

    fn again(&mut self) {
        self.reopened += self.home.store.reopened();
        // A store that is to fail cannot be closed.
        let crash = self.fails || !self.dice.one_in(3);
        self.home.again(crash);
        self.home.store.log_most(20_000);
        assert!(self.home.store.log_begun());
        self.did("again");
    }

    fn end(mut self) -> BTreeMap<&'static str, u64> {
        self.compare();
        self.done.insert("reopened", self.reopened + self.home.store.reopened());
        self.fails = false;
        self.home.again(true);
        for (name, _) in self.home.store.log_xids() {
            self.home.store.log_roll_back(&name).unwrap();
            self.home.store.log_over(&name);
        }
        self.home.store.log_forget(self.home.store.log_all_over()).unwrap();
        self.home.store.log_reset(&state(0)).unwrap();
        self.home.store.drop_table("t").unwrap();
        for _ in 0..2 {
            nothing_left(&self.home);
            self.again();
        }
        self.done
    }
}

/// Of a log that has just begun nothing is there but that.
fn nothing_left(home: &Home) {
    let began = Instant::now();
    loop {
        let left = strays(home);
        if left == [dict::log_file_key(0), dict::LOG_GONE.to_vec()] {
            return;
        }
        assert!(began.elapsed() < LONG, "{} keys are left, as {:?}", left.len(), &left[..3]);
        thread::sleep(Duration::from_millis(5));
    }
}

/// The log is what was written to it, in that order, whatever happens to the store.
#[test]
fn the_log_is_what_was_written() {
    let done = Mutex::new(BTreeMap::<&'static str, u64>::new());
    thread::scope(|s| {
        for seed in 0..4 * longer() {
            let done = &done;
            s.spawn(move || {
                let mut model = Model::new(seed);
                for _ in 0..1_500 {
                    model.step();
                    if model.fails && model.dice.one_in(50) {
                        let what = model.dice.roll(4);
                        model.home.store.fault(|db| match what {
                            0 => db.fail_next_wal_write(0),
                            1 => db.fail_next_wal_write(40),
                            2 => db.fail_next_seal_sync(),
                            _ => db.fail_next_wal_sync(),
                        });
                    }
                    match model.dice.roll(60) {
                        0 => model.again(),
                        1 => model.compare(),
                        _ => {}
                    }
                }
                let mut done = done.lock().unwrap();
                for (what, n) in model.end() {
                    *done.entry(what).or_default() += n;
                }
            });
        }
    });
    let done = done.into_inner().unwrap();
    println!("{done:?}");
    for what in ["with a transaction", "by itself", "given up", "undone", "prepared", "decided"] {
        assert!(done.get(what).is_some_and(|n| *n > 50), "{what}: {done:?}");
    }
    for what in ["refused", "another file", "purged", "began anew", "again", "compared", "reopened"]
    {
        assert!(done.get(what).is_some_and(|n| *n > 3), "{what}: {done:?}");
    }
}

/// Sessions commit as a server's do, one after another getting a place and all of them
/// waiting at once, while others read on at the log's end. A reader gets every
/// group once and in order, with nothing that a crash then takes back.
#[test]
fn whoever_reads_on_gets_what_stays() {
    const SESSIONS: u32 = 4;
    const EACH: u32 = 400;
    let mut home = Home::new("log-crowd");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_most(30_000);
    let (order, over) = (Mutex::new(0usize), AtomicBool::new(false));
    let seen: Vec<Vec<u8>> = thread::scope(|s| {
        let write = |who: u32| {
            let (home, store, table, order) = (&home, &store, &table, &order);
            move || {
                with_pauses(u64::from(who));
                for i in 0..EACH {
                    let mut trans = home.trans();
                    trans.begin(Isolation::Repeatable, false, usize::MAX);
                    let id = who * EACH + i;
                    let row = Small { id, k: 1, g: 0, pay: id };
                    row.insert(&mut trans, table, LONG).unwrap();
                    {
                        let mut n = order.lock().unwrap();
                        let at = store.log_at();
                        let (events, now) = (events(*n, i as usize % 90), state(*n));
                        let state: &[u8] = if at.state { &now } else { &[] };
                        let group = Group { first: &events, state, ..Group::default() };
                        trans.commit_logged(store.log_entry(group));
                        *n += 1;
                    }
                    trans.commit().unwrap();
                }
            }
        };
        let writers: Vec<_> = (0..SESSIONS).map(|who| s.spawn(write(who))).collect();
        let read = |seed: u64| {
            let (store, over) = (&store, &over);
            move || {
                let mut dice = Dice::new(seed);
                let mut reader = store.log_seek(None, 0).unwrap().unwrap();
                let mut all = Vec::new();
                loop {
                    let last = over.load(Ordering::SeqCst);
                    all.extend(all_of_now(&mut reader, &mut dice));
                    if last {
                        return all;
                    }
                }
            }
        };
        let readers: Vec<_> = (0..2).map(|seed| s.spawn(read(seed))).collect();
        writers.into_iter().for_each(|w| w.join().unwrap());
        over.store(true, Ordering::SeqCst);
        readers.into_iter().map(|r| r.join().unwrap()).collect()
    });
    drop(store);
    home.again(true);
    let mut reader = home.store.log_seek(None, 0).unwrap().unwrap();
    let all = all_of(&mut reader, &mut Dice::new(3));
    assert!(seen.iter().all(|seen| *seen == all));
    let (mut at, mut n) = (0, 0);
    while at < all.len() {
        assert_eq!(all[at..at + 8], state(n), "group {n}");
        let more = all[at + 8..].iter().zip(0..).take_while(|(b, i)| **b == (n * 7 + i) as u8);
        // Where the next group's bytes would go on by chance, its number says so.
        let len = more.count();
        let next = (0..=len).rev().find(|l| {
            let end = at + 8 + l;
            end == all.len() || all[end..].starts_with(&state(n + 1))
        });
        at += 8 + next.unwrap();
        n += 1;
    }
    assert_eq!(n as u32, SESSIONS * EACH);
    assert_eq!(home.rows(&home.store.table("t").unwrap()).len() as u32, SESSIONS * EACH);
}

/// As much as there is now, while others write.
fn all_of_now(reader: &mut Tailing, dice: &mut Dice) -> Vec<u8> {
    let mut all = Vec::new();
    loop {
        let mut buf = vec![0; 1 + dice.roll(900) as usize];
        let got = reader.read(&mut buf).unwrap();
        all.extend_from_slice(&buf[..got]);
        if got == 0 {
            return all;
        }
    }
}

/// A commit that fails for good leaves nothing in the log: a gap in the file, and the
/// state that was to be written down with it goes with the next.
#[test]
fn a_commit_that_fails_leaves_nothing_in_the_log() {
    let mut home = Home::new("log-fails");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_most(1);
    let commit = |id: u32, n: usize| {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        Small { id, k: 1, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
        let mut running = Running::new(store.clone());
        running.write(&events(n, 50)).unwrap();
        let at = store.log_at();
        let (first, now) = (events(n, 10), state(n));
        let pieces = running.take().into_iter().collect();
        assert!(at.state || n == 0, "each group begins a file");
        let group = Group { first: &first, state: &now, pieces, ..Group::default() };
        let entry = store.log_entry(group);
        trans.commit_logged(entry);
        (trans.commit(), at)
    };
    commit(0, 0).0.unwrap();
    // The piece is there, and the group is not to be.
    let refuse: fn(&mut Db) = |db| db.fail_next_wal_write(0);
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    Small { id: 1, k: 1, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
    let mut running = Running::new(store.clone());
    running.write(&events(1, 50)).unwrap();
    let (first, now, at) = (events(1, 10), state(1), store.log_at());
    assert!(at.begins);
    let pieces = running.take().into_iter().collect();
    let group = Group { first: &first, state: &now, pieces, ..Group::default() };
    trans.commit_logged(store.log_entry(group));
    store.fault_always(Some(refuse));
    trans.commit().unwrap_err();
    store.fault_always(None);
    // Of one that was undone in the middle, neither.
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    trans.give_up();
    let (first, now) = (events(1, 10), state(1));
    let group = Group { first: &first, state: &now, ..Group::default() };
    trans.commit_logged(store.log_entry(group));
    assert_eq!(trans.commit(), Err(crate::trans::Stop::Undone));

    // And the log goes on where it was if it cannot be begun anew.
    let was = store.log_at();
    store.fault_always(Some(refuse));
    store.log_reset(&state(0)).unwrap_err();
    store.fault_always(None);
    assert_eq!(store.log_at(), was);

    let (done, at) = commit(2, 1);
    done.unwrap();
    assert_eq!(at.file, 3);
    let files: Vec<u64> = store.log_files().iter().map(|f| f.number).collect();
    assert_eq!(files, [0, 1, 2, 3]);
    let expected = [events(0, 10), events(0, 50), events(1, 10), events(1, 50)].concat();
    for crash in [false, true] {
        let mut reader = home.store.log_seek(None, 0).unwrap().unwrap();
        assert_eq!(all_of(&mut reader, &mut Dice::new(1)), expected);
        for file in [1, 2] {
            let mut reader = home.store.log_seek(Some(file), 0).unwrap().unwrap();
            reader.only_this_file();
            assert_eq!(reader.read(&mut [0; 9]).unwrap(), 0);
        }
        assert_eq!(home.rows(&home.store.table("t").unwrap()).len(), 2);
        home.again(crash);
    }
    home.store.log_reset(&state(0)).unwrap();
    home.store.drop_table("t").unwrap();
    nothing_left(&home);
}

/// What the log says of a name stays as long as somebody may ask for it: until every
/// engine has it, also where the name is used once more, and where a commit fails.
#[test]
fn a_name_stays_as_long_as_somebody_may_ask() {
    let home = Home::new("log-names");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let write = |n: usize, xid: &[u8]| {
        let first = events(n, 9);
        let group = Group { first: &first, xid: Some(xid), ..Group::default() };
        let place = Place::default();
        store.log_write(&place, store.log_entry(group));
        store.log_written(&place)
    };
    let known = || {
        let mut names: Vec<_> = store.log_xids().into_iter().map(|(name, _)| name).collect();
        names.sort();
        names
    };
    write(0, b"x").unwrap();
    write(1, b"y").unwrap();
    assert_eq!(store.log_over(b"x"), None);
    let all = store.log_all_over();
    // This one came behind what the engines were asked to write down.
    assert_eq!(store.log_over(b"y"), None);
    store.log_forget(all).unwrap();
    assert_eq!(known(), [b"y"]);
    write(2, b"y").unwrap();
    store.log_forget(store.log_all_over()).unwrap();
    assert_eq!(known(), [b"y"]);

    // Nothing becomes of this one yet, whatever the server says of it.
    let mut running = Running::new(store.clone());
    running.write(&events(3, 40)).unwrap();
    store.log_prepare(b"z", 2, running.take()).unwrap();
    assert!(store.log_waits(b"z") && !store.log_waits(b"y"));
    assert_eq!(store.log_over(b"z"), None);
    store.log_forget(store.log_all_over()).unwrap();
    assert_eq!(known(), [b"y", b"z"]);
    // And it cannot be refused any more, however often that fails.
    store.fault_always(Some(|db| db.fail_next_wal_write(0)));
    thread::scope(|s| {
        s.spawn(|| {
            thread::sleep(Duration::from_millis(700));
            store.fault_always(None);
        });
        write(3, b"z").unwrap();
    });
    assert!(!store.log_waits(b"z"));
    let expected = [events(0, 9), events(1, 9), events(2, 9), events(3, 9), events(3, 40)];
    for _ in 0..3 {
        let mut reader = store.log_seek(None, 0).unwrap().unwrap();
        assert_eq!(all_of(&mut reader, &mut Dice::new(1)), expected.concat());
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(store.log_over(b"z"), None);
    store.log_forget(store.log_all_over()).unwrap();
    assert_eq!(known(), [b"y"]);
}

fn count_of(state: &[u8]) -> usize {
    u64::from_le_bytes(state[..8].try_into().unwrap()) as usize
}

/// A state that was to be written down with a group that is refused goes to the next
/// one behind it: not to one before it, and again where that is lost once more.
#[test]
fn a_state_goes_where_it_belongs() {
    let mut home = Home::new("log-states");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_most(100);
    let put = |n: usize, pieces: Vec<Loose>| {
        let (at, first, now) = (store.log_at(), events(n, 50), state(n));
        let state: &[u8] = if at.state { &now } else { &[] };
        let place = Place::default();
        let group = Group { first: &first, state, pieces, ..Group::default() };
        store.log_write(&place, store.log_entry(group));
        (at, place)
    };
    store.log_written(&put(0, Vec::new()).1).unwrap();
    let mut running = Running::new(store.clone());
    running.write(&[1; 9]).unwrap();
    // Both are in one commit, whose sync fails. The one's piece is gone with that.
    let (one, two) = (put(1, Vec::new()), put(2, running.take().into_iter().collect()));
    assert!(!one.0.begins && two.0.begins);
    store.fault(|db| db.fail_next_wal_sync());
    store.log_written(&one.1).unwrap();
    store.log_written(&two.1).unwrap_err();
    assert_eq!(store.log_states(count_of).unwrap(), 1);
    let three = put(3, Vec::new());
    assert!(!three.0.begins && three.0.file == 1);
    store.fault(|db| db.fail_next_wal_sync());
    store.log_written(&three.1).unwrap();
    drop((one, two, three, running));
    drop(store);
    for _ in 0..2 {
        let store = &home.store;
        assert_eq!(store.log_states(count_of).unwrap(), 2);
        let mut reader = store.log_seek(Some(1), 0).unwrap().unwrap();
        assert_eq!(all_of(&mut reader, &mut Dice::new(1)), events(3, 50));
        assert_eq!(store.state_of(1).unwrap().unwrap(), state(2));
        home.again(true);
    }
}

/// Others go on once this has its place. It is not refused any more, or was by then.
#[test]
fn what_others_build_on_is_not_refused() {
    let home = Home::new("log-sure");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let mut n = 0;
    let mut place = |len: usize, pieces: Vec<Loose>| {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        let row = Small { id: n, k: 1, g: 0, pay: 0 };
        row.insert(&mut trans, &table, LONG).unwrap();
        let first = events(n as usize, len);
        n += 1;
        let entry = store.log_entry(Group { first: &first, pieces, ..Group::default() });
        let placed = trans.commit_surely(entry);
        (trans, placed)
    };
    let fails: Option<fn(&mut Db)> = Some(|db| db.fail_next_wal_write(0));
    let for_a_while = |millis: u64| {
        store.fault_always(fails);
        thread::sleep(Duration::from_millis(millis));
        store.fault_always(None);
    };
    let in_line = || store.log.sure.load(Ordering::Relaxed);

    let (mut trans, placed) = place(9, Vec::new());
    assert!(placed.is_ok() && trans.is_queued() && in_line() > 0);
    thread::scope(|s| {
        s.spawn(|| for_a_while(700));
        thread::sleep(Duration::from_millis(100));
        // Three tries would not have been enough.
        trans.commit().unwrap();
    });
    drop(trans);
    assert_eq!(in_line(), 0);
    // More than there is room kept for is waited for.
    let (trans, placed) = place(SURE as usize, Vec::new());
    assert!(placed.is_ok() && !trans.is_queued());
    drop(trans);
    assert_eq!(in_line(), 0);
    // So is one that was undone, and is refused.
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    trans.give_up();
    let first = events(2, 9);
    let entry = store.log_entry(Group { first: &first, ..Group::default() });
    assert_eq!(trans.commit_surely(entry), Err(crate::trans::Stop::Undone));
    drop(trans);
    // Or one whose store has failed since it wrote this.
    let mut running = Running::new(store.clone());
    running.write(&[7; 40]).unwrap();
    store.fault(|db| db.fail_next_wal_sync());
    store.log_flush(&state(0)).unwrap();
    let (trans, placed) = place(9, running.take().into_iter().collect());
    assert!(placed.is_err() && !trans.is_queued());
    drop(trans);
    // And with no room kept, all of them.
    store.reserve(|reserve| reserve.lose());
    store.log_flush(&state(0)).unwrap();
    store.fault_always(fails);
    let (trans, placed) = place(9, Vec::new());
    assert!(placed.is_err() && !trans.is_queued());
    let mut running = Running::new(store.clone());
    let first = events(9, 9);
    let entry = || store.log_entry(Group { first: &first, ..Group::default() });
    running.log(entry(), true).unwrap_err();
    running.logged().unwrap();
    // Whom nobody waits for hears of it later.
    running.log(entry(), false).unwrap();
    running.logged().unwrap_err();
    store.fault_always(None);
    drop(trans);
    assert_eq!(home.rows(&table).len(), 2);
}

/// supdb goes on only when it is opened again, and all is there: the pieces of a
/// transaction that runs, and what it has read.
#[test]
fn a_failure_that_loses_nothing_refuses_nobody() {
    let mut home = Home::new("log-seal");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let mut running = Running::new(store.clone());
    let (mut expected, mut last) = (Vec::new(), events(0, 30));
    for n in 0..3 {
        running.write(&events(n, 40)).unwrap();
        last.extend(events(n, 40));
    }
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    let row = Small { id: 1, k: 1, g: 0, pay: 0 };
    row.insert(&mut trans, &table, LONG).unwrap();
    // Nobody's, to be deleted.
    let mut other = Running::new(store.clone());
    other.write(&[1; 9]).unwrap();
    store.fault(|db| db.fail_next_seal_sync());
    let first = |n: usize| events(n, 1_000);
    let mut n = 1;
    let mut reader = store.log_seek(None, 0).unwrap().unwrap();
    while store.reopened() == 0 {
        assert!(n < 20_000, "nothing failed");
        let grew = home.told.1.load(Ordering::SeqCst);
        let first = first(n);
        let place = Place::default();
        store.log_write(&place, store.log_entry(Group { first: &first, ..Group::default() }));
        store.log_written(&place).unwrap();
        // Those who read the log are told of each.
        assert_eq!(home.told.1.load(Ordering::SeqCst), grew + 1);
        assert!(all_of(&mut reader, &mut Dice::new(1)) == first);
        expected.extend(first);
        n += 1;
    }
    assert_eq!((store.undone(), store.lost()), (0, 0));
    drop(other);
    let mine = events(0, 30);
    let pieces = running.take().into_iter().collect();
    trans
        .commit_surely(store.log_entry(Group { first: &mine, pieces, ..Group::default() }))
        .unwrap();
    assert!(trans.is_queued(), "it is waited for");
    trans.commit().unwrap();
    drop((trans, running));
    expected.extend(last);
    assert_eq!(store.log_files().len(), 1);
    drop(store);
    for _ in 0..2 {
        let mut reader = home.store.log_seek(None, 0).unwrap().unwrap();
        assert!(all_of(&mut reader, &mut Dice::new(1)) == expected);
        drop(reader);
        assert_eq!(home.rows(&table).len(), 1);
        home.again(true);
    }
}

/// What nobody could see is refused, and those who began before that go on.
#[test]
fn only_what_was_seen_is_missed() {
    let home = Home::new("log-seen");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let begin = |id: u32| {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        let row = Small { id, k: 1, g: 0, pay: 0 };
        row.insert(&mut trans, &table, LONG).unwrap();
        trans
    };
    let lose = |what: &mut dyn FnMut()| {
        // It is there each time, until it is to be on the device.
        store.fault_always(Some(|db| db.fail_next_wal_sync()));
        what();
        store.fault_always(None);
    };
    let mut before = begin(1);
    let xid: Option<&[u8]> = Some(b"other engines'");
    lose(&mut || {
        let place = Place::default();
        store.log_write(&place, store.log_entry(Group { first: &[1], xid, ..Group::default() }));
        store.log_written(&place).unwrap_err();
    });
    assert_eq!((store.undone(), store.lost()), (3, 0));
    assert!(store.log_xids().is_empty());
    before.commit().unwrap();
    let (mut seen, mut before) = (begin(2), begin(3));
    lose(&mut || {
        seen.commit().unwrap_err();
    });
    assert_eq!((store.undone(), store.lost()), (6, 1));
    let first = events(1, 9);
    let entry = store.log_entry(Group { first: &first, ..Group::default() });
    before.commit_surely(entry).unwrap_err();
    drop((seen, before));
    assert_eq!(home.rows(&table).len(), 1);
}

/// While one forgets old files another begins the log anew: its first file stays.
#[test]
fn a_purge_does_not_touch_a_log_begun_anew() {
    let mut home = Home::new("log-anew");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let over = AtomicBool::new(false);
    thread::scope(|s| {
        s.spawn(|| {
            with_pauses(1);
            while !over.load(Ordering::SeqCst) {
                store.log_purge(u64::MAX).unwrap();
            }
        });
        with_pauses(2);
        for _ in 0..150 * longer() {
            store.log_flush(&state(0)).unwrap();
            store.log_flush(&state(0)).unwrap();
            store.log_reset(&state(0)).unwrap();
            assert_eq!(store.log_files().len(), 1);
        }
        over.store(true, Ordering::SeqCst);
    });
    drop(store);
    home.again(true);
    assert_eq!(home.store.log_files().iter().map(|f| f.number).collect::<Vec<_>>(), [0]);
}

/// An event group without a transaction, in the line, with what it carries.
fn put(store: &Store, n: usize, pieces: Vec<Loose>) -> (Place, Vec<u8>) {
    let (at, first, now) = (store.log_at(), events(n, 50), state(n));
    let state: &[u8] = if at.state { &now } else { &[] };
    let place = Place::default();
    let group = Group { first: &first, state, pieces, ..Group::default() };
    store.log_write(&place, store.log_entry(group));
    (place, first)
}

/// The store is opened again without what was written last, but for this, which goes on.
fn undo(store: &Store) {
    let before = store.undone();
    store.fault(|db| db.fail_next_wal_sync());
    store.log_flush(&state(0)).unwrap();
    assert_eq!(store.undone(), before + 1);
}

fn files_of(store: &Store) -> Vec<u64> {
    store.log_files().iter().map(|f| f.number).collect()
}

/// A transaction that wrote events while it ran is refused if one of them was lost, and
/// none of anybody's stays that is in no entry.
#[test]
fn pieces_are_in_the_log_or_gone() {
    let home = Home::new("log-pieces");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_written(&put(&store, 0, Vec::new()).0).unwrap();
    let written = |n: u8| {
        let mut running = Running::new(store.clone());
        running.write(&[n; 9]).unwrap();
        running
    };
    let refuse: Option<fn(&mut Db)> = Some(|db| db.fail_next_wal_write(0));
    // What is deleted for good before the next, which is not to clean up after it.
    let clean = || {
        store.log_reset(&state(0)).unwrap();
        nothing_left(&home);
        store.log_written(&put(&store, 0, Vec::new()).0).unwrap();
    };
    clean();

    drop(written(1));
    clean();
    // The one before it is lost.
    let mut running = written(1);
    undo(&store);
    running.write(&[2; 9]).unwrap_err();
    drop(running);
    clean();
    // Of the server's two for one commit the older one is.
    for older in [0, 1] {
        let mut both = [written(1), written(2)];
        both[older] = {
            let lost = written(3);
            undo(&store);
            both[1 - older] = written(4);
            lost
        };
        let pieces = both.iter_mut().filter_map(Running::take).collect();
        store.log_written(&put(&store, 1, pieces).0).unwrap_err();
        clean();
    }
    // They are there, and the transaction is not to be.
    let mut running = written(1);
    store.fault_always(refuse);
    store.log_prepare(b"x", 2, running.take()).unwrap_err();
    store.fault_always(None);
    clean();
    // They cannot be deleted at first.
    let running = written(1);
    store.fault_always(refuse);
    drop(running);
    thread::sleep(Duration::from_millis(300));
    store.fault_always(None);
    clean();
    // They are deleted, and that is undone.
    let running = written(1);
    store.log_written(&put(&store, 1, Vec::new()).0).unwrap();
    let pieced = |key: &Vec<u8>| key.starts_with(dict::PIECED);
    assert!(strays(&home).iter().any(pieced));
    drop(running);
    let began = Instant::now();
    while strays(&home).iter().any(pieced) {
        assert!(began.elapsed() < LONG);
        thread::sleep(Duration::from_millis(1));
    }
    undo(&store);
    clean();
}

/// Nothing of the log before is in one that is begun anew: not a file that begins in the
/// same commit, nor a state that is still to be written down.
#[test]
fn a_log_begun_anew_has_nothing_of_the_old() {
    let mut home = Home::new("log-new");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_written(&put(&store, 0, Vec::new()).0).unwrap();
    let places = [(1, false), (0, true)].map(|(file, anew)| {
        let entry = store.log.end.lock().unwrap().begin(file, &state(1), anew);
        let place = Place::default();
        store.queue.put(&place, Job::Log(entry), 1);
        place
    });
    for place in &places {
        assert_eq!(store.finish(place).group, 2);
    }
    assert_eq!(files_of(&store), [0]);
    drop(store);
    home.again(true);
    let store = home.store.clone();
    assert_eq!(files_of(&store), [0]);

    store.log_most(1);
    store.log_written(&put(&store, 1, Vec::new()).0).unwrap();
    store.fault_always(Some(|db| db.fail_next_wal_write(0)));
    store.log_written(&put(&store, 2, Vec::new()).0).unwrap_err();
    store.fault_always(None);
    store.log_reset(&state(0)).unwrap();
    assert_eq!(files_of(&store), [0]);
    drop((store, places));
    home.again(true);
    assert_eq!(files_of(&home.store), [0]);
}

/// Files whose first groups are refused begin all the same, in their order, whichever is
/// refused first and however often what they are written with is lost.
#[test]
fn files_begin_in_their_order() {
    let mut home = Home::new("log-order");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_most(1);
    let (_, zero) = put(&store, 0, Vec::new());
    let mut running = Running::new(store.clone());
    running.write(&[1; 9]).unwrap();
    undo(&store);
    // Of two that begin a file the later one is refused before the other is tried.
    let (place, one) = put(&store, 1, Vec::new());
    store.log_written(&place).unwrap();
    let refuse: Option<fn(&mut Db)> = Some(|db| db.fail_next_wal_write(0));
    let pieces = running.take().into_iter().collect();
    let two = [put(&store, 2, Vec::new()).0, put(&store, 3, pieces).0];
    store.fault_always(refuse);
    for place in &two {
        store.log_written(place).unwrap_err();
    }
    // Their beginnings are written with this one, and lost with it.
    store.fault_always(Some(|db| db.fail_next_wal_sync()));
    store.log_written(&put(&store, 4, Vec::new()).0).unwrap_err();
    store.fault_always(None);
    // One that has nothing for the log does not make them good.
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    Small { id: 1, k: 1, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
    trans.commit().unwrap();
    let (place, last) = put(&store, 5, Vec::new());
    store.log_written(&place).unwrap();
    drop((trans, two, place, running, store));
    for _ in 0..2 {
        let files = files_of(&home.store);
        assert_eq!(files, (0..files.len() as u64).collect::<Vec<_>>());
        assert_eq!(files.len(), 6);
        let mut reader = home.store.log_seek(None, 0).unwrap().unwrap();
        assert_eq!(all_of(&mut reader, &mut Dice::new(1)), [&zero[..], &one, &last].concat());
        home.again(true);
    }
}

/// Who may be refused is, and what the server has done already goes on with the room and
/// the time that are kept for it.
#[test]
fn what_is_done_already_outlives_the_others() {
    static LEFT: AtomicU64 = AtomicU64::new(0);
    let home = Home::new("log-least");
    let table = home.small("t");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    Small { id: 1, k: 1, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
    let first = events(0, 9);
    trans.commit_logged(store.log_entry(Group { first: &first, ..Group::default() }));
    let (place, expected) = put(&store, 1, Vec::new());
    LEFT.store(TRIES as u64, Ordering::SeqCst);
    store.fault_always(Some(|db| {
        if LEFT.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
            db.fail_next_wal_write(0);
        }
    }));
    trans.commit().unwrap_err();
    store.log_written(&place).unwrap();
    assert_eq!(LEFT.load(Ordering::SeqCst), 0);
    let mut reader = store.log_seek(None, 0).unwrap().unwrap();
    assert_eq!(all_of(&mut reader, &mut Dice::new(1)), expected);
}

/// Where a transaction that others have built on is lost, the server is to begin again.
#[test]
fn who_was_promised_what_is_lost_does_not_go_on() {
    let home = Home::new("log-promised");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let mut running = Running::new(store.clone());
    running.write(&[1; 9]).unwrap();
    let first = events(0, 9);
    let pieces = running.take().into_iter().collect();
    let mut entry = store.log_entry(Group { first: &first, pieces, ..Group::default() });
    assert!(store.log_sure(&mut entry, 0));
    undo(&store);
    let place = Place::default();
    store.log_write(&place, entry);
    let over = thread::scope(|s| s.spawn(|| store.log_written(&place)).join());
    assert!(over.is_err());
    let told = home.told.0.lock().unwrap();
    assert!(told.iter().any(|(_, what)| what.contains("may have built on is lost")), "{told:?}");
}

/// A reader looks for its place while the files before it are forgotten.
#[test]
fn a_place_is_found_while_files_go() {
    let home = Home::new("log-find");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    store.log_most(1);
    let groups: Vec<Vec<u8>> = (0..8)
        .map(|n| {
            let (place, bytes) = put(&store, n, Vec::new());
            store.log_written(&place).unwrap();
            bytes
        })
        .collect();
    let mut looked = Vec::new();
    let found = store.log_find(|state| {
        looked.push(count_of(state));
        // Where it looks next is gone.
        store.log_purge(7).map(|()| true)
    });
    assert_eq!(looked, [4, 7, 7]);
    let mut reader = found.unwrap().expect("the last file is there");
    assert_eq!(all_of(&mut reader, &mut Dice::new(1)), groups[7]);
}

/// A log is begun anew, but that is undone while what it had is being deleted already:
/// nothing of it may be missing.
#[test]
fn a_log_that_comes_back_is_whole() {
    // Undone after so many looks. False where there are not so many.
    let undone = |home: &Home, undo_at: usize| {
        let store = home.store.clone();
        store.log_flush(&state(0)).unwrap();
        let mut expected = Vec::new();
        for n in 0..3 {
            let mut running = Running::new(store.clone());
            running.write(&events(n, 30)).unwrap();
            running.write(&events(n, 40)).unwrap();
            let (place, bytes) = put(&store, n, running.take().into_iter().collect());
            store.log_written(&place).unwrap();
            expected.extend([bytes, events(n, 30), events(n, 40)].concat());
        }
        // As the file is in memory when the group that begins the log anew is written, and
        // is not on the device yet.
        store.log.files()[0].first = 4;
        let (calls, place) = (std::cell::Cell::new(0), Place::default());
        let done = store.purge_log(|| {
            if calls.get() == undo_at {
                // Behind this look, and in a group before that of whatever is deleted next.
                store.fault(|db| db.fail_next_wal_sync());
                let writes = vec![Write::Put(b"~".to_vec(), Vec::new())];
                let job = Job::Aside { writes, sync: true, since: None };
                store.queue.put(&place, job, usize::MAX);
            }
            calls.set(calls.get() + 1);
            true
        });
        done.unwrap();
        if undo_at >= calls.get() {
            return false;
        }
        store.finish(&place).number.unwrap();
        assert_eq!(store.undone(), 1);
        for _ in 0..2 {
            let mut reader = store.log_seek(None, 0).unwrap().unwrap();
            assert_eq!(all_of(&mut reader, &mut Dice::new(1)), expected, "undone at {undo_at}");
            // Not by whoever comes next, either.
            store.purge_log(|| true).unwrap();
        }
        true
    };
    let looks = (0..).take_while(|at| undone(&Home::new(&format!("log-back-{at}")), *at));
    // Before each entry's pieces, the states and the entries, at least.
    assert!(looks.count() >= 5);
}

/// A commit says that it failed, and all of it is there when the store is opened again:
/// it is done, and those who read the log are told.
#[test]
fn what_is_there_after_all_is_read() {
    let home = Home::new("log-there");
    let store = home.store.clone();
    store.log_flush(&state(0)).unwrap();
    let mut reader = store.log_seek(None, 0).unwrap().unwrap();
    let grew = home.told.1.load(Ordering::SeqCst);
    store.fault(|db| {
        db.fail_next_wal_write(1 << 20);
        db.fail_next_wal_cut();
    });
    let (place, bytes) = put(&store, 0, Vec::new());
    store.log_written(&place).unwrap();
    assert_eq!((store.reopened(), store.undone()), (1, 0));
    assert_eq!(home.told.1.load(Ordering::SeqCst), grew + 1);
    assert_eq!(all_of(&mut reader, &mut Dice::new(1)), bytes);
}
