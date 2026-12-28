//! Many threads, and all that each of them read, locked and wrote noted down.
//! Then the states that the commits went through are built again from what was
//! written, and every note has to fit them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use super::*;
use crate::cursor::Cursor;
use crate::testing::*;

const NOW: Duration = Duration::ZERO;
/// Longer than any wait may take that comes to its end.
const LONG: Duration = Duration::from_secs(20);
/// Commits that a view may have beside the one it is said to have.
const LATER: u64 = 40;

type State = BTreeMap<u32, Small>;
/// Rows changed: what is there now, or that nothing is.
type Own = BTreeMap<u32, Option<Small>>;

/// Keys of an index, from `a` and below `b`.
#[derive(Debug, Clone)]
struct Range {
    index: usize,
    a: u32,
    b: u32,
}

impl Range {
    fn at(&self, row: &Small) -> u32 {
        [row.id, u32::from(row.k), u32::from(row.g)][self.index]
    }

    fn has(&self, row: &Small) -> bool {
        (self.a..self.b).contains(&self.at(row))
    }

    /// The rows it has in a state with own changes on top, in its order.
    fn of(&self, state: &State, own: &Own) -> Vec<Small> {
        let mut rows: Vec<Small> = state
            .iter()
            .filter(|(id, _)| !own.contains_key(id))
            .map(|(_, row)| *row)
            .chain(own.values().flatten().copied())
            .filter(|row| self.has(row))
            .collect();
        rows.sort_by_key(|row| (self.at(row), row.id));
        rows
    }
}

#[derive(Debug)]
enum Note {
    /// A plain read by the `nth` view of the transaction, which is said to be of
    /// commit `view`. `last` where only the last row was asked for.
    Plain { view: u64, nth: u64, own: Own, range: Range, rows: Vec<Small>, last: bool },
    /// A locking walk that waited for every row, between two commits, or in the
    /// state of a view.
    Walk { from: u64, to: u64, own: Own, range: Range, rows: Vec<Small> },
    /// A row read under a lock that was kept to the transaction's end.
    Kept { id: u32, row: Option<Small> },
    /// A row read under a lock that was let go, between two commits.
    Brief { row: Small, from: u64, to: u64 },
    /// The transaction was undone, for a row changed between two commits.
    Conflict { id: u32, from: u64, to: u64 },
}

/// A transaction that is over.
#[derive(Debug)]
struct Story {
    who: u64,
    nth: u32,
    notes: Vec<Note>,
    wrote: Own,
    /// Its commit's number, if it had anything to commit.
    commit: Option<u64>,
    /// The last commit published before its locks went.
    end: u64,
}

struct Told(Arc<AtomicBool>);

impl Client for Told {
    fn killed(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What the threads of one round share.
struct Round {
    home: Home,
    table: Arc<Table>,
    ids: u64,
    ks: u64,
    pay: AtomicU32,
}

struct Player<'a> {
    round: &'a Round,
    who: u64,
    dice: Dice,
    trans: Trans,
    cursors: [Cursor; 2],
    repeatable: bool,
    /// Views taken and given up before this one.
    views: u64,
    own: Own,
    at_statement: Own,
    kept: Own,
    notes: Vec<Note>,
    seen: HashMap<&'static str, u64>,
}

impl Player<'_> {
    fn new(round: &Round, who: u64, seed: u64, killed: Arc<AtomicBool>) -> Player<'_> {
        Player {
            round,
            who,
            dice: Dice::new(seed),
            trans: Trans::new(round.home.store.clone(), Box::new(Told(killed))),
            cursors: [cursor(&round.table), cursor(&round.table)],
            repeatable: false,
            views: 0,
            own: Own::new(),
            at_statement: Own::new(),
            kept: Own::new(),
            notes: Vec::new(),
            seen: HashMap::new(),
        }
    }

    fn count(&mut self, what: &'static str) {
        *self.seen.entry(what).or_default() += 1;
    }

    fn committed(&self) -> u64 {
        self.round.home.store.committed()
    }

    fn id(&mut self) -> u32 {
        self.dice.roll(self.round.ids) as u32
    }

    /// A row that never was: `pay` tells it from every other.
    fn fresh(&mut self, id: u32) -> Small {
        Small {
            id,
            k: self.dice.roll(self.round.ks) as u16,
            g: self.dice.roll(3) as u8,
            pay: self.round.pay.fetch_add(1, Ordering::Relaxed),
        }
    }

    fn want(&mut self) -> Want {
        let lock = Some(if self.dice.one_in(3) { Mode::Shared } else { Mode::Exclusive });
        let most = match self.dice.roll(8) {
            0 => NOW,
            1 => Duration::from_micros(200),
            _ => LONG,
        };
        Want { lock, most, skip: self.dice.one_in(6) }
    }

    /// A range, and its two ends as the cursor takes them.
    fn range(&mut self) -> (Range, Vec<u8>, Vec<u8>) {
        let index = self.dice.roll(3) as usize;
        let all = [self.round.ids, self.round.ks, 3][index];
        let (mut a, mut b) = (self.dice.roll(all) as u32, all as u32);
        match self.dice.roll(3) {
            0 => a = 0,
            1 => b = a + 1,
            _ => b = a + 1 + self.dice.roll(all) as u32,
        }
        let end = |at: u32| {
            let mut key = self.round.table.indexes[index].prefix.clone();
            match index {
                0 => key.extend_from_slice(&at.to_be_bytes()),
                1 => key.extend_from_slice(&(at as u16).to_be_bytes()),
                _ => key.push(at as u8),
            }
            key
        };
        (Range { index, a, b }, end(a), end(b))
    }

    /// Keys the range has at most, where the caller says so.
    fn known(&mut self, range: &Range) -> u64 {
        if range.index == 0 && self.dice.one_in(2) {
            u64::from(range.b - range.a)
        } else {
            0
        }
    }

    /// A row that is locked now, and stays so: nobody else can have changed it
    /// since it was first met.
    fn keep(&mut self, id: u32, row: Option<Small>) {
        if let Some(own) = self.own.get(&id) {
            assert_eq!(*own, row, "its own row {id}");
        } else if let Some(before) = self.kept.insert(id, row) {
            assert_eq!(before, row, "a locked row {id}");
        }
    }

    fn plain(&mut self) -> Result<(), Stop> {
        let (range, from, to) = self.range();
        let mut rows = Vec::new();
        let mut out = [0; IMAGE];
        let table = &self.round.table;
        let last = self.dice.one_in(5);
        if last {
            let found = self.cursors[0].last(
                &mut self.trans,
                range.index,
                &from,
                Some(&to),
                Want::PLAIN,
                Some(&mut out),
            )?;
            rows.extend(found.is_some().then(|| Small::read(&out)));
        } else if range.index == 0 && range.b == range.a + 1 {
            if self.trans.get(NOBODY, table, &from, &Want::PLAIN, &mut out)? {
                rows.push(Small::read(&out));
            }
        } else {
            let known = self.known(&range);
            self.cursors[0].seek(range.index, &from, Some(&to), known, Want::PLAIN);
            while let Some(found) = self.cursors[0].next(&mut self.trans, Some(&mut out))? {
                let row = Small::read(&out);
                assert_eq!(found.key, row.at(table, range.index));
                rows.push(row);
                pause();
            }
        }
        self.count("plain read");
        let (view, nth, own) = (self.trans.seen.unwrap(), self.views, self.own.clone());
        self.notes.push(Note::Plain { view, nth, own, range, rows, last });
        Ok(())
    }

    /// Have the cursor say that it has no use for the row it read last. Whether
    /// that lets its lock go, which there were `locks` before.
    fn unlock(&mut self, by: usize, row: Option<Small>, locks: usize, from: u64) -> bool {
        self.cursors[by].unlock(&mut self.trans);
        let gone = self.trans.locks() == locks
            && !row.is_some_and(|r| self.kept.contains_key(&r.id) || self.own.contains_key(&r.id));
        if let (true, Some(row)) = (gone, row) {
            self.notes.push(Note::Brief { row, from, to: self.committed() });
            self.count("let go");
        }
        gone
    }

    /// Read one row under a lock. The row, if it is to be changed.
    fn get(&mut self, id: u32, want: &Want) -> Result<Option<Small>, Stop> {
        let mut out = [0; IMAGE];
        let (locks, from) = (self.trans.locks(), self.committed());
        let by = self.dice.roll(2) as usize;
        let key = key(&self.round.table, id);
        let row =
            self.cursors[by].get(&mut self.trans, &key, want, &mut out)?.then(|| Small::read(&out));
        if row.is_none() && (want.skip || !self.repeatable) {
            // Passed over, or not locked.
            return Ok(None);
        }
        if row.is_some() && self.dice.one_in(5) && self.unlock(by, row, locks, from) {
            return Ok(None);
        }
        self.keep(id, row);
        self.count("row locked");
        Ok(row.filter(|_| want.lock == Some(Mode::Exclusive)))
    }

    /// The row that another was not to be put beside: it is locked.
    fn duplicate(&mut self, id: u32, mode: Mode) -> Result<(), Stop> {
        let want = Want { lock: Some(mode), most: NOW, skip: false };
        let mut out = [0; IMAGE];
        let found =
            self.trans.get(NOBODY, &self.round.table, &key(&self.round.table, id), &want, &mut out);
        assert_eq!(found, Ok(true), "a duplicate that is not there, or not locked");
        self.keep(id, Some(Small::read(&out)));
        self.count("duplicate");
        Ok(())
    }

    fn insert(&mut self) -> Result<(), Stop> {
        let id = self.id();
        let row = self.fresh(id);
        let found = if self.dice.one_in(2) { Mode::Shared } else { Mode::Exclusive };
        match row.insert_or(found, &mut self.trans, &self.round.table, LONG) {
            Err(Stop::Duplicate) => return self.duplicate(id, found),
            other => other?,
        }
        if !self.own.contains_key(&id) {
            self.keep(id, None);
        }
        self.own.insert(id, Some(row));
        self.count("insert");
        Ok(())
    }

    /// Change or delete a row that is locked for it.
    fn change(&mut self, row: Small) -> Result<(), Stop> {
        if self.dice.one_in(4) {
            row.delete(&mut self.trans, &self.round.table)?;
            self.own.insert(row.id, None);
            self.count("delete");
            return Ok(());
        }
        let id = if self.dice.one_in(5) { self.id() } else { row.id };
        let mut to = self.fresh(id);
        if self.dice.one_in(3) {
            (to.k, to.g) = (row.k, row.g);
        }
        self.update(row, to)
    }

    fn update(&mut self, row: Small, to: Small) -> Result<(), Stop> {
        match row.update(&to, &mut self.trans, &self.round.table, LONG) {
            Err(Stop::Duplicate) => return self.duplicate(to.id, Mode::Shared),
            other => other?,
        }
        if row.id != to.id {
            if !self.own.contains_key(&to.id) {
                self.keep(to.id, None);
            }
            self.own.insert(row.id, None);
            self.count("update that moves");
        }
        self.own.insert(to.id, Some(to));
        self.count("update");
        Ok(())
    }

    /// A walk that locks: as it goes on it lets some go, or changes them, or
    /// reads something else by a view, as a subquery does.
    fn walk(&mut self) -> Result<(), Stop> {
        let (range, low, high) = self.range();
        let mut want = self.want();
        let way = self.dice.roll(5);
        if way > 1 {
            want.lock = Some(Mode::Exclusive);
        }
        let (own, view, from) = (self.own.clone(), self.trans.seen, self.committed());
        let known = self.known(&range);
        self.cursors[1].seek(range.index, &low, Some(&high), known, want);
        let mut rows: Vec<Small> = Vec::new();
        let mut out = [0; IMAGE];
        loop {
            let (locks, before) = (self.trans.locks(), self.committed());
            let Some(found) = self.cursors[1].next(&mut self.trans, Some(&mut out))? else {
                break;
            };
            let row = Small::read(&out);
            assert_eq!(found.key, row.at(&self.round.table, range.index));
            let place = |row: &Small| (range.at(row), row.id);
            assert!(range.has(&row) && rows.last().is_none_or(|l| place(l) < place(&row)));
            rows.push(row);
            if way == 1 && self.dice.one_in(3) && self.unlock(1, Some(row), locks, before) {
                continue;
            }
            self.keep(row.id, Some(row));
            if way == 2 && self.dice.one_in(2) {
                // An UPDATE along an index does not change that one's key.
                let mut to = self.fresh(row.id);
                match range.index {
                    1 => to.k = row.k,
                    2 => to.g = row.g,
                    _ => {}
                }
                self.update(row, to)?;
            }
            if way == 3 && self.trans.seen.is_none() && self.dice.one_in(3) {
                self.plain()?;
                self.count("view in a walk");
            }
        }
        self.count("walk");
        if !want.skip {
            let (from, to) = match view {
                // The view may have some more.
                Some(view) => (view, view + LATER),
                // One that is not published yet can be read all the same.
                None => (from, self.committed() + 1),
            };
            self.notes.push(Note::Walk { from, to, own, range, rows: rows.clone() });
        }
        if way == 4 && !want.skip {
            // An UPDATE that lists its rows before it changes any.
            for row in rows {
                let now = self.own.get(&row.id).copied().unwrap_or(Some(row));
                if let (Some(now), true) = (now, self.dice.one_in(3)) {
                    self.change(now)?;
                }
            }
        }
        Ok(())
    }

    fn statement(&mut self) -> Result<(), Stop> {
        match self.dice.roll(10) {
            0..=2 => {
                self.plain()?;
                if self.dice.one_in(2) {
                    self.plain()?;
                }
            }
            3 | 4 => {
                let (id, want) = (self.id(), self.want());
                if let Some(row) = self.get(id, &want)? {
                    self.change(row)?;
                }
            }
            5 | 6 => {
                for _ in 0..1 + self.dice.roll(3) {
                    self.insert()?;
                }
            }
            7 | 8 => self.walk()?,
            _ => {
                // With a trigger that has a savepoint.
                self.insert()?;
                let (savepoint, own) = (self.trans.savepoint(), self.own.clone());
                self.insert()?;
                if self.dice.one_in(2) {
                    self.trans.back_to(savepoint);
                    self.own = own;
                    self.insert()?;
                }
                self.trans.forget(savepoint);
            }
        }
        Ok(())
    }

    fn end_statement(&mut self, undo: bool) {
        self.trans.end_statement(undo);
        self.cursors.iter_mut().for_each(Cursor::stop);
        if undo {
            self.own = self.at_statement.clone();
        }
        self.at_statement = self.own.clone();
        self.views += u64::from(!self.repeatable);
    }

    fn transaction(&mut self, nth: u32) -> Story {
        self.repeatable = self.dice.one_in(2);
        let alone = self.dice.one_in(4);
        let isolation = if self.repeatable { Isolation::Repeatable } else { Isolation::Committed };
        self.trans.begin(isolation, alone, usize::MAX);
        self.views = 0;
        let mut savepoints: Vec<(Savepoint, Own)> = Vec::new();
        let mut rolls_back = self.dice.one_in(10);
        for _ in 0..if alone { 1 } else { 1 + self.dice.roll(6) } {
            let began = Instant::now();
            let result = self.statement();
            assert!(began.elapsed() < LONG, "a wait without an end");
            match result {
                Ok(()) if alone => break,
                Ok(()) => {
                    let undo = self.dice.one_in(8);
                    self.end_statement(undo);
                }
                Err(stop @ (Stop::Timeout | Stop::Killed)) => {
                    self.count(if stop == Stop::Timeout { "timeout" } else { "killed" });
                    if alone {
                        rolls_back = true;
                        break;
                    }
                    self.end_statement(true);
                }
                Err(stop @ (Stop::Deadlock | Stop::Changed)) => {
                    self.count(if stop == Stop::Deadlock { "deadlock" } else { "conflict" });
                    if let Some((key, from, to)) = self.trans.met.take() {
                        let id = u32::from_be_bytes(*key.last_chunk().unwrap());
                        self.notes.push(Note::Conflict { id, from, to });
                    }
                    // Its locks went with it: nothing holds what they held.
                    assert_eq!((self.trans.locks(), self.trans.has_changes()), (0, false));
                    self.kept.clear();
                    rolls_back = true;
                    break;
                }
                Err(other) => panic!("{other:?}"),
            }
            if self.dice.one_in(4) {
                savepoints.push((self.trans.savepoint(), self.own.clone()));
            }
            if !savepoints.is_empty() && self.dice.one_in(4) {
                let i = self.dice.roll(savepoints.len() as u64) as usize;
                if self.dice.one_in(3) {
                    self.trans.forget(savepoints.remove(i).0);
                } else {
                    savepoints.truncate(i + 1);
                    self.trans.back_to(savepoints[i].0);
                    self.own = savepoints[i].1.clone();
                    self.end_statement(false);
                }
            }
        }
        let end = self.committed();
        let mut commit = None;
        let mut wrote = std::mem::take(&mut self.own);
        self.at_statement.clear();
        if rolls_back {
            self.trans.rollback();
            wrote.clear();
            self.count("rollback");
        } else {
            let writes = self.trans.has_changes();
            self.trans.commit().unwrap();
            commit = writes.then_some(self.trans.number);
            self.count("commit");
        }
        let kept = std::mem::take(&mut self.kept);
        self.notes.extend(kept.into_iter().map(|(id, row)| Note::Kept { id, row }));
        Story { who: self.who, nth, notes: std::mem::take(&mut self.notes), wrote, commit, end }
    }
}

/// The states that the commits went through, and who made each of them.
struct Past<'a> {
    base: u64,
    states: Vec<State>,
    by: BTreeMap<u64, Vec<&'a Story>>,
}

impl Past<'_> {
    fn new(stories: &[Story], base: u64, last: u64) -> Past<'_> {
        let mut by: BTreeMap<u64, Vec<&Story>> = BTreeMap::new();
        for story in stories {
            if let Some(n) = story.commit {
                by.entry(n).or_default().push(story);
            }
        }
        let mut states = vec![State::new()];
        for n in base + 1..=last {
            let mut state = states.last().unwrap().clone();
            let mut met = BTreeSet::new();
            for (id, row) in by.get(&n).into_iter().flatten().flat_map(|s| &s.wrote) {
                assert!(met.insert(*id), "two of one commit wrote row {id}");
                match row {
                    Some(row) => drop(state.insert(*id, *row)),
                    None => drop(state.remove(id)),
                }
            }
            states.push(state);
        }
        Past { base, states, by }
    }

    fn last(&self) -> u64 {
        self.base + self.states.len() as u64 - 1
    }

    fn state(&self, n: u64) -> &State {
        &self.states[(n - self.base) as usize]
    }

    /// Whether a transaction's notes fit.
    fn check(&self, story: &Story) {
        let mut views: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        for note in &story.notes {
            match note {
                // All that one view was asked fits one state, which is the one
                // it is said to be of or a little later.
                Note::Plain { view, nth, own, range, rows, last } => {
                    let states = *view..=(view + LATER).min(self.last());
                    let fits = |n: &u64| {
                        let there = range.of(self.state(*n), own);
                        let from = if *last { there.len().saturating_sub(1) } else { 0 };
                        there[from..] == *rows
                    };
                    let views = views.entry(*nth).or_insert_with(|| states.collect());
                    views.retain(fits);
                    assert!(!views.is_empty(), "a view of no state: {note:?}");
                }
                // What was there all the while under one key was met.
                Note::Walk { from, to, own, range, rows } => {
                    let met: BTreeSet<u32> = rows.iter().map(|r| r.id).collect();
                    for row in range.of(self.state(*from), own) {
                        let stays = |n: u64| {
                            let now = self.state(n).get(&row.id);
                            now.is_some_and(|now| range.at(now) == range.at(&row))
                        };
                        let stays = own.contains_key(&row.id)
                            || (*from..=(*to).min(self.last())).all(stays);
                        assert!(!stays || met.contains(&row.id), "missed {row:?}: {note:?}");
                    }
                }
                // Nobody changed it as long as it was locked.
                Note::Kept { id, row } => {
                    let until = story.commit.map_or(story.end, |n| n - 1);
                    assert_eq!(self.state(until).get(id), row.as_ref(), "a locked row");
                }
                Note::Brief { row, from, to } => {
                    let mut states = *from..=(to + 1).min(self.last());
                    let was = states.any(|n| self.state(n).get(&row.id) == Some(row));
                    assert!(was, "a row that never was: {note:?}");
                }
                Note::Conflict { id, from, to } => {
                    let mut writers = self.by.range(from + 1..=to + 1).flat_map(|(_, s)| s);
                    let real = writers.any(|s| s.wrote.contains_key(id));
                    assert!(real, "a conflict with nobody: {note:?}");
                }
            }
        }
    }
}

/// Play one round and check it. How often each thing was done.
fn play(seed: u64) -> HashMap<&'static str, u64> {
    let mut dice = Dice::new(seed);
    let threads = 2 + seed % 7;
    let home = Home::new(&format!("history-{seed}"));
    let table = home.small("t");
    let base = home.store.committed();
    let ids = [6, 14, 40, 700][dice.roll(4) as usize];
    let ks = [2, 5, 30][dice.roll(3) as usize];
    let round = Round { home, table, ids, ks, pay: AtomicU32::new(1) };
    let store = &round.home.store;
    let kills: Vec<Arc<AtomicBool>> = (0..threads).map(|_| Arc::default()).collect();
    let owners = Mutex::new(Vec::new());
    let done = AtomicBool::new(false);
    let mut seen: HashMap<&str, u64> = HashMap::new();
    let mut stories = Vec::new();
    thread::scope(|s| {
        let players: Vec<_> = (0..threads)
            .map(|who| {
                let (round, killed, owners) = (&round, kills[who as usize].clone(), &owners);
                s.spawn(move || {
                    if !seed.is_multiple_of(3) {
                        with_pauses(seed * 100 + who);
                    }
                    let mut player = Player::new(round, who, seed * 1000 + who, killed.clone());
                    owners.lock().unwrap().push((player.trans.owner.clone(), killed.clone()));
                    let mut told = Vec::new();
                    for nth in 0..300 {
                        told.push(player.transaction(nth));
                        killed.store(false, Ordering::Relaxed);
                    }
                    (told, player.seen)
                })
            })
            .collect();
        if seed.is_multiple_of(2) {
            s.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let owners = owners.lock().unwrap().clone();
                    if !owners.is_empty() {
                        let (owner, killed) = &owners[dice.roll(owners.len() as u64) as usize];
                        if owner.waits() || dice.one_in(50) {
                            killed.store(true, Ordering::Relaxed);
                            owner.stir();
                        }
                    }
                    thread::sleep(Duration::from_micros(dice.roll(400)));
                }
            });
        }
        // The one who kills has to end whatever became of the others.
        let ends: Vec<_> = players.into_iter().map(|p| p.join()).collect();
        done.store(true, Ordering::Relaxed);
        for end in ends {
            let (told, counts) = end.unwrap_or_else(|e| std::panic::resume_unwind(e));
            stories.extend(told);
            counts.into_iter().for_each(|(what, n)| *seen.entry(what).or_default() += n);
        }
    });
    assert_eq!(store.locks.held(), 0, "a lock left behind");
    let past = Past::new(&stories, base, store.committed());
    let rows: State =
        round.home.rows(&round.table).into_iter().map(|(id, (row, _))| (id, row)).collect();
    assert_eq!(rows, *past.state(past.last()), "what is there at the end");
    assert_eq!(round.table.rows(), rows.len() as i64);
    for story in &stories {
        let checked = std::panic::catch_unwind(|| past.check(story));
        assert!(checked.is_ok(), "seed {seed}, transaction {}.{}", story.who, story.nth);
    }
    seen
}

#[test]
fn every_note_fits_the_states_that_were() {
    let mut seen: HashMap<&str, u64> = HashMap::new();
    for seed in 1..=9 * longer() {
        play(seed).into_iter().for_each(|(what, n)| *seen.entry(what).or_default() += n);
    }
    for what in [
        "plain read",
        "row locked",
        "let go",
        "duplicate",
        "insert",
        "delete",
        "update",
        "update that moves",
        "walk",
        "view in a walk",
        "timeout",
        "killed",
        "deadlock",
        "conflict",
        "rollback",
        "commit",
    ] {
        assert!(seen.get(what).is_some_and(|n| *n >= 10), "{what}: {:?}", seen.get(what));
    }
}
