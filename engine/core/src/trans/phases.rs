//! Transactions in two phases.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;

use super::*;
use crate::dict;
use crate::testing::*;

const LONG: Duration = Duration::from_secs(20);
const NOW: Want = Want { lock: Some(Mode::Exclusive), most: Duration::ZERO, skip: false };
const IDS: u64 = 40;

type Changes = BTreeMap<u32, Option<Small>>;

fn apply(rows: &mut BTreeMap<u32, Small>, changes: &Changes) {
    for (id, change) in changes {
        match change {
            Some(row) => rows.insert(*id, *row),
            None => rows.remove(id),
        };
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Idle,
    Open,
    Prepared,
    /// It has had the word to commit, and nobody has come for the answer.
    Given,
}

struct Session {
    trans: Trans,
    phase: Phase,
    name: Vec<u8>,
    own: bool,
    /// Whether the store has to know of it: it is the client's own, or has
    /// changed something.
    known: bool,
    changes: Changes,
}

/// What everybody has done, and what has to be there for it.
struct Model {
    home: Home,
    table: Arc<Table>,
    /// With what has had the word to commit.
    rows: BTreeMap<u32, Small>,
    /// Prepared, and without a session.
    alone: BTreeMap<Vec<u8>, Changes>,
    sessions: Vec<Session>,
    names: u64,
    dice: Dice,
    /// How often each thing was done.
    done: BTreeMap<&'static str, u64>,
}

impl Model {
    fn new(seed: u64) -> Model {
        let home = Home::new(&format!("phases-{seed}"));
        let table = home.small("t");
        let mut model = Model {
            home,
            table,
            rows: BTreeMap::new(),
            alone: BTreeMap::new(),
            sessions: Vec::new(),
            names: 0,
            dice: Dice::new(seed),
            done: BTreeMap::new(),
        };
        model.meet();
        model
    }

    fn meet(&mut self) {
        let session = || Session {
            trans: self.home.trans(),
            phase: Phase::Idle,
            name: Vec::new(),
            own: false,
            known: false,
            changes: Changes::new(),
        };
        self.sessions = (0..5).map(|_| session()).collect();
    }

    fn did(&mut self, what: &'static str) {
        *self.done.entry(what).or_default() += 1;
    }

    /// Whether somebody who is prepared has changed the row.
    fn promised(&self, id: u32) -> bool {
        let prepared = |s: &&Session| matches!(s.phase, Phase::Prepared | Phase::Given);
        self.alone.values().any(|c| c.contains_key(&id))
            || self.sessions.iter().filter(prepared).any(|s| s.changes.contains_key(&id))
    }

    fn change(&mut self, i: usize) {
        let id = self.dice.roll(IDS) as u32;
        let row = Small {
            id,
            k: self.dice.roll(4) as u16,
            g: self.dice.roll(3) as u8,
            pay: self.dice.roll(1 << 30) as u32,
        };
        let deletes = self.dice.one_in(3);
        let promised = self.promised(id);
        let Session { trans, changes, .. } = &mut self.sessions[i];
        let mut out = [0; IMAGE];
        let there = match trans.get(1, &self.table, &key(&self.table, id), &NOW, &mut out) {
            Ok(there) => there,
            Err(Stop::Timeout) => return self.did("refused a row"),
            Err(stop) => panic!("{stop:?}"),
        };
        assert!(!promised || changes.contains_key(&id), "row {id} is not locked");
        let was = there.then(|| Small::read(&out));
        let expected = changes.get(&id).copied().unwrap_or_else(|| self.rows.get(&id).copied());
        assert_eq!(was, expected, "row {id}");
        let after = (!deletes).then_some(row);
        match (was, after) {
            (Some(was), Some(row)) => was.update(&row, trans, &self.table, LONG).unwrap(),
            (Some(was), None) => was.delete(trans, &self.table).unwrap(),
            (None, Some(row)) => row.insert(trans, &self.table, LONG).unwrap(),
            (None, None) => return,
        }
        changes.insert(id, after);
    }

    fn step(&mut self) {
        let i = self.dice.roll(5) as usize;
        let what = self.dice.roll(10);
        match (self.sessions[i].phase, what) {
            (Phase::Idle, _) => {
                self.sessions[i].trans.begin(Isolation::Committed, false, usize::MAX);
                self.sessions[i].phase = Phase::Open;
                self.change(i);
            }
            (Phase::Open, 0..=5) => self.change(i),
            (Phase::Open, 6) => {
                let Session { trans, phase, changes, .. } = &mut self.sessions[i];
                trans.commit().unwrap();
                apply(&mut self.rows, &std::mem::take(changes));
                *phase = Phase::Idle;
            }
            (Phase::Open, 7) => self.undo(i),
            (Phase::Open, _) => {
                self.names += 1;
                let name = format!("{}", self.names).into_bytes();
                let own = self.dice.one_in(3);
                let session = &mut self.sessions[i];
                session.known = own || session.trans.has_changes();
                session.trans.prepare(&name, own).unwrap();
                (session.name, session.own, session.phase) = (name, own, Phase::Prepared);
                self.did("prepared");
            }
            (Phase::Prepared, 0..=3) => self.give(i),
            (Phase::Prepared, 4) => {
                self.did("rolled back what was prepared");
                self.undo(i);
            }
            (Phase::Prepared, 5) => {
                let sync = self.dice.one_in(2);
                self.sessions[i].trans.commit_and(sync).unwrap();
                self.settle(i);
            }
            (Phase::Prepared, 6) if self.sessions[i].own => {
                let gone = std::mem::replace(&mut self.sessions[i].trans, self.home.trans());
                drop(gone);
                let session = &mut self.sessions[i];
                let (name, changes) =
                    (std::mem::take(&mut session.name), std::mem::take(&mut session.changes));
                session.phase = Phase::Idle;
                self.alone.insert(name, changes);
                self.did("left");
            }
            (Phase::Given, 0..=3) => self.finish(i),
            // Everybody else goes on.
            (Phase::Prepared | Phase::Given, _) => {}
        }
        if self.dice.one_in(20) {
            let picked = self.dice.roll(self.alone.len().max(1) as u64) as usize;
            if let Some(name) = self.alone.keys().nth(picked).cloned() {
                self.decide(&name);
            }
            assert!(self.home.store.decide_alone(b"nobody", true).is_none());
        }
        if self.dice.one_in(40) {
            self.home.store.reach(self.dice.one_in(2)).unwrap();
        }
    }

    fn undo(&mut self, i: usize) {
        let session = &mut self.sessions[i];
        session.trans.rollback();
        session.changes.clear();
        session.phase = Phase::Idle;
    }

    /// As the server does while it writes its log.
    fn give(&mut self, i: usize) {
        if self.sessions[i].own {
            return;
        }
        let trans = &mut self.sessions[i].trans;
        thread::scope(|s| s.spawn(|| trans.commit_in_order()).join().unwrap());
        self.sessions[i].phase = Phase::Given;
        // Its rows stay locked until it has its answer.
        apply(&mut self.rows, &self.sessions[i].changes);
        self.did("given the word");
    }

    /// Its changes are the store's.
    fn settle(&mut self, i: usize) {
        let session = &mut self.sessions[i];
        apply(&mut self.rows, &std::mem::take(&mut session.changes));
        session.phase = Phase::Idle;
    }

    /// The session goes on after the word to commit, one way or another.
    fn finish(&mut self, i: usize) {
        match self.dice.roll(4) {
            0 | 1 => self.sessions[i].trans.commit_and(self.dice.one_in(2)).unwrap(),
            2 => self.sessions[i].trans.rollback(),
            _ => {
                self.sessions[i].trans.begin(Isolation::Committed, false, usize::MAX);
                self.sessions[i].trans.rollback();
            }
        }
        self.settle(i);
    }

    fn decide(&mut self, name: &[u8]) {
        let changes = self.alone.remove(name).unwrap();
        let commit = self.dice.one_in(2);
        self.home.store.decide_alone(name, commit).unwrap().unwrap();
        if commit {
            apply(&mut self.rows, &changes);
        }
        self.did("decided alone");
    }

    /// The process dies, and the server decides what its log knows of.
    fn die(&mut self) {
        *self.done.entry("reopened").or_default() += self.home.store.reopened();
        self.home.store.crash();
        let sessions = std::mem::take(&mut self.sessions);
        let mut given = Vec::new();
        for session in sessions {
            match session.phase {
                Phase::Prepared if session.known => {
                    self.alone.insert(session.name.clone(), session.changes.clone());
                }
                Phase::Given => given.push(session.name.clone()),
                _ => {}
            }
            // A session that ends after the store has died does not matter to it.
            drop(session);
        }
        // What a transaction left as it was is not in its record, and is not
        // locked again.
        for changes in self.alone.values_mut() {
            changes.retain(|id, change| self.rows.get(id) != change.as_ref());
        }
        self.home.again(true);
        self.table = self.home.store.table("t").unwrap();
        let told = |most: usize| -> BTreeSet<Vec<u8>> {
            let mut all = BTreeSet::new();
            loop {
                let some = self.home.store.prepared.tell(most);
                let last = some.len() < most;
                for name in some {
                    assert!(all.insert(name), "told twice");
                }
                if last {
                    return all;
                }
            }
        };
        let all = told(3);
        assert_eq!(told(100), all, "and again when asked anew");
        // One that had the word and has not made its changes is there still.
        let (mut left, mut expected) = (all.clone(), self.alone.keys().cloned().collect());
        left.retain(|name| !given.contains(name));
        assert_eq!(left, std::mem::take(&mut expected));
        for name in given.iter().filter(|name| all.contains(*name)) {
            self.home.store.decide_alone(name, true).unwrap().unwrap();
        }
        self.meet();
        self.did("died");
    }

    /// Everybody answered: the store has what the model has.
    fn compare(&mut self) {
        for i in 0..self.sessions.len() {
            if self.sessions[i].phase == Phase::Given {
                self.finish(i);
            }
        }
        let rows: BTreeMap<u32, Small> =
            self.home.rows(&self.table).into_iter().map(|(id, (row, _))| (id, row)).collect();
        assert_eq!(rows, self.rows);
        assert_eq!(self.table.rows(), self.rows.len() as i64);
        for id in 0..IDS as u32 {
            if self.alone.values().any(|c| c.contains_key(&id)) {
                let mut trans = self.home.trans();
                trans.begin(Isolation::Committed, true, usize::MAX);
                let read = trans.get(1, &self.table, &key(&self.table, id), &NOW, &mut [0; IMAGE]);
                assert_eq!(read, Err(Stop::Timeout), "row {id} is promised and not locked");
            }
        }
    }

    fn end(mut self) -> BTreeMap<&'static str, u64> {
        for i in 0..self.sessions.len() {
            match self.sessions[i].phase {
                Phase::Given => self.finish(i),
                _ => self.undo(i),
            }
        }
        while let Some(name) = self.alone.keys().next().cloned() {
            self.decide(&name);
        }
        self.compare();
        assert_eq!((self.home.store.locks.held(), self.home.store.prepared_now()), (0, 0));
        // It may meet a failure that was asked for and not had yet.
        let _ = self.home.store.close();
        self.home.again(true);
        self.table = self.home.store.table("t").unwrap();
        self.compare();
        let left = self.home.dump().into_iter().filter(|(k, _)| k.starts_with(dict::PREPARED));
        assert_eq!(left.count(), 0);
        self.done
    }
}

/// What several sessions prepare is decided as somebody says, by the session or
/// without it, at once or after the store has died, and with a disk that fails
/// now and then.
#[test]
fn what_is_prepared_is_decided_whatever_happens() {
    let done = Mutex::new(BTreeMap::<&'static str, u64>::new());
    thread::scope(|s| {
        for seed in 0..4 * longer() {
            let done = &done;
            s.spawn(move || {
                let mut model = Model::new(seed);
                for _ in 0..6_000 {
                    model.step();
                    if model.dice.one_in(60) {
                        let what = model.dice.roll(5);
                        model.home.store.fault(|db| match what {
                            0 => db.fail_next_wal_write(0),
                            1 => db.fail_next_wal_write(40),
                            2 => db.fail_next_seal_sync(),
                            _ => db.fail_next_wal_sync(),
                        });
                    }
                    match model.dice.roll(100) {
                        0 => model.die(),
                        1 => model.compare(),
                        _ => {}
                    }
                }
                *model.done.entry("reopened").or_default() += model.home.store.reopened();
                let mut done = done.lock().unwrap();
                for (what, n) in model.end() {
                    *done.entry(what).or_default() += n;
                }
            });
        }
    });
    let done = done.into_inner().unwrap();
    println!("{done:?}");
    for what in ["prepared", "given the word", "rolled back what was prepared", "left"] {
        assert!(done.get(what).is_some_and(|n| *n > 20), "{what}: {done:?}");
    }
    for what in ["decided alone", "died", "reopened", "refused a row"] {
        assert!(done.get(what).is_some_and(|n| *n > 5), "{what}: {done:?}");
    }
}

/// Sessions commit in the order of a log that they write themselves, as a server
/// does. Whoever stops that log and waits for the line has a view of just what is
/// in it.
#[test]
fn commits_are_made_in_the_order_of_the_log() {
    const SESSIONS: u32 = 6;
    let home = Home::new("in-order");
    let table = home.small("t");
    // One row a session, and the log: the last value each has written to it.
    let log = Mutex::new(vec![0u32; SESSIONS as usize]);
    let (ended, looks) = (AtomicU64::new(0), 400 * longer());
    thread::scope(|s| {
        for id in 0..SESSIONS {
            let (home, table, log, ended) = (&home, &table, &log, &ended);
            s.spawn(move || {
                with_pauses(u64::from(id));
                let mut trans = home.trans();
                let mut row = Small { id, k: 0, g: 0, pay: 0 };
                trans.begin(Isolation::Repeatable, true, usize::MAX);
                row.insert(&mut trans, table, LONG).unwrap();
                trans.commit().unwrap();
                let mut n = 0;
                while ended.load(Ordering::Relaxed) == 0 {
                    n += 1;
                    let after = Small { pay: n, k: (n % 5) as u16, ..row };
                    trans.begin(Isolation::Repeatable, false, usize::MAX);
                    let read = trans.get(1, table, &row.key(table), &NOW, &mut [0; IMAGE]);
                    assert!(read.unwrap());
                    row.update(&after, &mut trans, table, LONG).unwrap();
                    let name = [id.to_be_bytes(), n.to_be_bytes()].concat();
                    trans.prepare(&name, false).unwrap();
                    if n % 7 == 0 {
                        // Not in the log: some engine could not.
                        trans.rollback();
                        continue;
                    }
                    {
                        let mut log = log.lock().unwrap();
                        log[id as usize] = n;
                        trans.commit_in_order();
                    }
                    row = after;
                    trans.commit_and(n % 5 == 0).unwrap();
                }
            });
        }
        let mut view = home.trans();
        for look in 0..looks {
            if look % 50 == 49 {
                home.store.fault(|db| db.fail_next_wal_sync());
            }
            view.begin(Isolation::Repeatable, false, usize::MAX);
            let logged = {
                let log = log.lock().unwrap();
                home.store.reach(false).unwrap();
                view.take_view().unwrap();
                log.clone()
            };
            for (id, n) in logged.iter().enumerate() {
                let mut out = [0; IMAGE];
                match view.get(1, &table, &key(&table, id as u32), &Want::PLAIN, &mut out) {
                    Ok(there) => {
                        let pay = if there { Small::read(&out).pay } else { 0 };
                        assert_eq!(pay, *n, "look {look}: session {id}");
                    }
                    // The store was opened again under the view.
                    Err(Stop::Failed(why)) if why.contains("is gone") => {}
                    Err(stop) => panic!("{stop:?}"),
                }
            }
            view.commit().unwrap();
            // For the others to have the log.
            thread::sleep(Duration::from_micros(500));
        }
        ended.store(1, Ordering::Relaxed);
    });
    let store = &home.store;
    let (groups, syncs) =
        (store.groups.load(Ordering::Relaxed), store.syncs.load(Ordering::Relaxed));
    println!("{groups} groups, {syncs} syncs, {} reopened", store.reopened());
    assert!(groups > 300 && syncs < groups, "a commit in the log waits for no sync");
    assert_eq!(home.rows(&table).len(), SESSIONS as usize);
}
