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
    /// Whether the store has to know of it: it has changed something.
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
                session.known = session.trans.has_changes();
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
            (Phase::Prepared, 6) if self.sessions[i].own && self.sessions[i].known => {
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
        // There is room for the commits of all that are prepared, and once the
        // others are on the device for no more.
        if self.home.store.reach(true).is_ok() {
            let room = |s: &Session| s.trans.promise.as_ref()?.record.map(|r| r.room);
            let rooms = self.sessions.iter().filter_map(room).sum::<u64>();
            let kept = self.home.store.reserve(|r| r.in_all());
            assert_eq!(kept, rooms + self.home.store.prepared.rooms());
        }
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

/// A view from before a decision does not take what it did for something that it
/// has seen, also where nothing else is in the decision's commit.
#[test]
fn what_is_decided_alone_is_new_to_a_view() {
    let home = Home::new("decided-alone");
    let table = home.small("t");
    let row = Small { id: 1, k: 0, g: 0, pay: 1 };
    let mut other = home.trans();
    other.begin(Isolation::Repeatable, false, usize::MAX);
    row.insert(&mut other, &table, LONG).unwrap();
    other.commit().unwrap();
    for commits in [true, false] {
        let mut view = home.trans();
        view.begin(Isolation::Repeatable, false, usize::MAX);
        view.take_view().unwrap();
        other.begin(Isolation::Repeatable, false, usize::MAX);
        let key = row.key(&table);
        let mut out = [0; IMAGE];
        assert_eq!(other.get(1, &table, &key, &NOW, &mut out), Ok(true));
        let was = Small::read(&out);
        was.update(&Small { pay: was.pay + 1, ..was }, &mut other, &table, LONG).unwrap();
        other.prepare(b"x", false).unwrap();
        if commits {
            other.commit().unwrap();
        } else {
            other.rollback();
        }
        assert_eq!(view.get(1, &table, &key, &Want::PLAIN, &mut out), Ok(true));
        assert_eq!(Small::read(&out), was);
        let wants = if commits { Err(Stop::Changed) } else { Ok(true) };
        assert_eq!(view.get(1, &table, &key, &NOW, &mut out), wants);
        view.rollback();
    }
}

/// Without room for its commit nobody is promised one, and can go back.
#[test]
fn a_commit_that_has_no_room_is_not_promised() {
    let home = Home::new("no-room");
    let table = home.small("t");
    home.store.reserve(|r| r.lose());
    let insert = |trans: &mut Trans, ids: std::ops::Range<u32>| {
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        for id in ids {
            Small { id, k: 0, g: 0, pay: 0 }.insert(trans, &table, LONG).unwrap();
        }
    };
    let mut trans = home.trans();
    insert(&mut trans, 0..40_000);
    let refused = trans.prepare(b"large", true);
    assert!(matches!(&refused, Err(Stop::Failed(why)) if why.contains("no room")), "{refused:?}");
    trans.rollback();
    let left = (home.store.prepared_now(), home.store.reserve(|r| r.in_all()));
    assert_eq!(left, (0, 0));
    insert(&mut trans, 0..10);
    trans.prepare(b"small", true).unwrap();
    assert!(home.store.reserve(|r| r.in_all()) > 0);
    trans.commit().unwrap();
    assert_eq!((home.rows(&table).len(), home.store.reserve(|r| r.in_all())), (10, 0));
}

/// A commit that others could see and that is lost for good: whoever was at work
/// then may have read it, and neither commits nor prepares.
#[test]
fn nobody_goes_on_from_what_was_lost() {
    let home = Home::new("lost-for-good");
    let table = home.small("t");
    let insert = |trans: &mut Trans, id: u32| {
        trans.begin(Isolation::Committed, false, usize::MAX);
        Small { id, k: 0, g: 0, pay: 0 }.insert(trans, &table, LONG).unwrap();
    };
    let [mut lost, mut commits, mut prepares, mut later] = std::array::from_fn(|_| home.trans());
    insert(&mut commits, 1);
    insert(&mut prepares, 2);
    insert(&mut lost, 3);
    home.store.fault_always(Some(|db| db.fail_next_wal_sync()));
    assert!(lost.commit().is_err());
    assert_eq!(home.store.lost(), 1);
    // Nothing that others could see is lost with this one.
    insert(&mut lost, 4);
    home.store.fault_always(Some(|db| db.fail_next_wal_write(0)));
    assert!(lost.commit().is_err());
    assert_eq!(home.store.lost(), 1);
    home.store.fault_always(None);
    let was_lost = |got: Result<(), Stop>| {
        assert!(matches!(&got, Err(Stop::Failed(why)) if why.contains("was lost")), "{got:?}");
    };
    was_lost(commits.commit());
    was_lost(prepares.prepare(b"x", true));
    prepares.rollback();
    assert_eq!((home.store.prepared_now(), home.store.reserve(|r| r.in_all())), (0, 0));
    insert(&mut later, 5);
    later.prepare(b"y", true).unwrap();
    later.commit().unwrap();
    assert_eq!(home.rows(&table).into_keys().collect::<Vec<_>>(), [5]);
}

/// The AUTO_INCREMENT values of rows that are prepared are given, also for a server
/// that starts before they are decided.
#[test]
fn values_of_prepared_rows_are_not_given_again() {
    let mut home = Home::new("prepared-values");
    let mut table = home.small("t");
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    let first = table.reserve(1, 1, 50, u64::MAX);
    Small { id: first as u32, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
    trans.prepare(b"x", true).unwrap();
    home.store.crash();
    drop(trans);
    home.again(true);
    table = home.store.table("t").unwrap();
    assert_eq!((table.next(), table.rows()), (first + 50, 0));
    home.store.decide_alone(b"x", true).unwrap().unwrap();
    assert_eq!((table.next(), table.rows()), (first + 50, 1));
}

/// A decision is not answered with a failure that passes, however often it is tried.
/// Others are, who can be told that nothing came of theirs.
#[test]
fn a_decision_is_tried_until_it_is_made() {
    let home = Home::new("tried-on");
    let table = home.small("t");
    let insert = |id: u32| {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        Small { id, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
        trans
    };
    let [mut commits, mut goes_back, mut plain, mut late] = [1, 2, 3, 4].map(insert);
    commits.prepare(b"x", true).unwrap();
    goes_back.prepare(b"y", true).unwrap();
    home.store.fault_always(Some(|db| db.fail_next_wal_write(0)));
    assert!(plain.commit().is_err());
    let kept = home.store.reserve(|r| r.in_all());
    assert!(late.prepare(b"z", true).is_err());
    assert_eq!((home.store.prepared_now(), home.store.reserve(|r| r.in_all())), (2, kept));
    late.rollback();
    let decided = &AtomicU64::new(0);
    thread::scope(|s| {
        s.spawn(move || {
            commits.commit().unwrap();
            goes_back.rollback();
            decided.store(1, Ordering::SeqCst);
        });
        thread::sleep(Duration::from_millis(300));
        assert_eq!(decided.load(Ordering::SeqCst), 0);
        home.store.fault_always(None);
    });
    assert_eq!(home.rows(&table).into_keys().collect::<Vec<_>>(), [1]);
    assert_eq!((home.store.prepared_now(), home.store.reserve(|r| r.in_all())), (0, 0));
}

/// A commit that was answered and lost with a failing sync is made again as one of
/// its own: with a number that no other has, before a crash and after it, and with
/// what it did to the table's count.
#[test]
fn a_commit_made_again_is_like_any_other() {
    for crash in [false, true] {
        let mut home = Home::new("again-like-any");
        let mut table = home.small("t");
        let row = Small { id: 1, k: 0, g: 0, pay: 0 };
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        row.insert(&mut trans, &table, LONG).unwrap();
        trans.commit().unwrap();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        Small { id: 2, ..row }.insert(&mut trans, &table, LONG).unwrap();
        trans.prepare(b"x", false).unwrap();
        trans.commit_in_order();
        trans.commit_and(false).unwrap();
        let answered = home.store.committed();
        home.store.fault(|db| db.fail_next_wal_sync());
        home.store.reach(true).unwrap();
        assert_eq!((home.store.reopened(), home.store.lost()), (1, 0));
        if crash {
            drop(trans);
            home.again(true);
            table = home.store.table("t").unwrap();
        }
        assert_eq!((home.store.committed(), table.rows()), (answered + 1, 2));
        assert_eq!(home.rows(&table)[&2].1, answered + 1);
        let [mut view, mut other] = [(); 2].map(|_| home.trans());
        view.begin(Isolation::Repeatable, false, usize::MAX);
        view.take_view().unwrap();
        other.begin(Isolation::Repeatable, false, usize::MAX);
        let (key, mut out) = (key(&table, 2), [0; IMAGE]);
        assert_eq!(other.get(1, &table, &key, &NOW, &mut out), Ok(true));
        let was = Small::read(&out);
        was.update(&Small { pay: 7, ..was }, &mut other, &table, LONG).unwrap();
        other.commit().unwrap();
        assert_eq!(view.get(1, &table, &key, &NOW, &mut out), Err(Stop::Changed));
    }
}

/// A large transaction is written down in parts, and all of them are read again and
/// deleted.
#[test]
fn a_large_transaction_is_prepared_in_parts() {
    const ROWS: u32 = 60_000;
    let mut home = Home::new("in-parts");
    home.small("t");
    for commit in [false, true] {
        let mut trans = home.trans();
        let table = home.store.table("t").unwrap();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        for id in 0..ROWS {
            Small { id, k: id as u16, g: 0, pay: id }.insert(&mut trans, &table, LONG).unwrap();
        }
        trans.prepare(b"large", true).unwrap();
        home.store.crash();
        drop(trans);
        home.again(true);
        let long = |home: &Home| -> Vec<usize> {
            let all = home.dump().into_iter().filter(|(k, _)| k.starts_with(dict::PREPARED));
            all.map(|(_, values)| values[0].len()).collect()
        };
        let parts = long(&home);
        assert!(parts.len() > 2, "{parts:?}");
        assert!(parts.iter().all(|long| *long < (1 << 20) + 100), "{parts:?}");
        home.store.decide_alone(b"large", commit).unwrap().unwrap();
        assert_eq!(long(&home), []);
    }
    let rows = home.rows(&home.store.table("t").unwrap());
    assert!(rows.len() == ROWS as usize && rows.values().all(|(row, _)| row.pay == row.id));
}

/// A sync that fails may have written what it was for. So where the store is opened
/// again a word that was answered before it can find the record of a later transaction
/// in its slot, and is not for that one.
#[test]
fn a_word_is_for_the_transaction_it_was_given_to() {
    let home = Home::new("whose-word");
    let table = home.small("t");
    let prepared = |id: u32| {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        Small { id, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
        trans.prepare(&id.to_be_bytes(), false).unwrap();
        let record = trans.promise.as_ref().unwrap().record.unwrap();
        (trans, record)
    };
    let (mut first, early) = prepared(1);
    let (mut last, _) = prepared(2);
    first.commit().unwrap();
    let (mut later, record) = prepared(3);
    assert_eq!((early.slot, early.parts), (record.slot, record.parts));
    // As if nobody knew that the first one's commit is on the device.
    home.store.owe(early);
    last.commit_in_order();
    last.commit_and(false).unwrap();
    home.store.fault(|db| db.fail_next_wal_sync());
    home.store.reach(true).unwrap();
    assert_eq!(home.store.reopened(), 1);
    assert_eq!(home.rows(&table).into_keys().collect::<Vec<_>>(), [1, 2]);
    later.commit().unwrap();
    home.store.reach(true).unwrap();
    assert_eq!(home.rows(&table).into_keys().collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!((home.store.prepared_now(), home.store.reserve(|r| r.in_all())), (0, 0));
}

/// A decision is on the device when it is answered if the client has no other log of
/// it, or if whoever asks says so, and nothing is left of the transaction then.
#[test]
fn a_decision_is_synced_where_it_has_to_be() {
    let home = Home::new("synced-where");
    let table = home.small("t");
    let ways =
        [(true, false, false), (false, true, true), (false, false, true), (false, true, false)];
    for (id, (own, in_order, sync)) in (1..).zip(ways) {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        Small { id, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
        trans.prepare(b"x", own).unwrap();
        let number = table.primary().id;
        assert_eq!((home.store.prepared.len(), home.store.prepared.have_changed(number)), {
            (usize::from(own), own)
        });
        if in_order {
            trans.commit_in_order();
        }
        trans.commit_and(sync).unwrap();
        // Its room is kept until then.
        let synced = home.store.reserve(|r| r.in_all()) == 0;
        assert_eq!(synced, own || sync, "own {own}, in order {in_order}, sync {sync}");
        assert_eq!((home.store.prepared.len(), home.store.prepared_now()), (0, 0));
        assert!(!home.store.prepared.have_changed(number));
    }
}

/// The runs that a prepared transaction has made long are folded with its commit.
#[test]
fn a_decision_folds_what_has_grown() {
    let home = Home::new("decided-folds");
    let table = home.small("t");
    let mut trans = home.trans();
    trans.dice = 1;
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    for id in 0..5_000 {
        Small { id, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
    }
    trans.prepare(b"x", false).unwrap();
    let folds = || home.store.folds.load(Ordering::Relaxed);
    assert_eq!(folds(), 0);
    trans.commit().unwrap();
    assert_eq!((folds(), home.rows(&table).len()), (2, 5_000));
}
