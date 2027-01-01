use std::collections::{BTreeMap, BTreeSet, HashMap};

use std::sync::atomic::Ordering;

use super::*;
use crate::cursor::Cursor;
use crate::testing::*;

const NOW: Duration = Duration::ZERO;

/// Rows changed: what is there now, or that nothing is.
type Own = BTreeMap<u32, Option<Small>>;
/// Rows committed, each with the number of its commit.
type State = BTreeMap<u32, (Small, u64)>;

/// What a transaction should be like.
#[derive(Default)]
struct Twin {
    repeatable: bool,
    undone: bool,
    view: Option<State>,
    own: Own,
    at_statement: Own,
    savepoints: Vec<(Savepoint, Own)>,
    locks: BTreeMap<u32, Mode>,
    /// By cursor: the row its last read locked, that nothing met since.
    loose: BTreeMap<usize, u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Took {
    New,
    Had,
    Refused,
}

/// The table and everybody's transactions, as simply as they can be said.
struct Model {
    state: State,
    number: u64,
    twins: Vec<Twin>,
}

fn over(state: &State, own: &Own) -> BTreeMap<u32, Small> {
    let mut rows: BTreeMap<u32, Small> = state.iter().map(|(id, r)| (*id, r.0)).collect();
    for (id, row) in own {
        match row {
            Some(row) => drop(rows.insert(*id, *row)),
            None => drop(rows.remove(id)),
        }
    }
    rows
}

impl Model {
    /// Lock a row for one of the transaction's cursors, or for none.
    fn take_by(&mut self, who: usize, by: Option<usize>, id: u32, mode: Mode) -> Took {
        let took = self.take(who, id, mode);
        let loose = &mut self.twins[who].loose;
        if let Some(by) = by {
            loose.remove(&by);
        }
        match took {
            Took::New if by.is_some() => drop(loose.insert(by.unwrap(), id)),
            Took::Had => loose.retain(|_, l| *l != id),
            _ => {}
        }
        took
    }

    fn take(&mut self, who: usize, id: u32, mode: Mode) -> Took {
        let others = |(i, twin): (usize, &Twin)| match twin.locks.get(&id) {
            Some(theirs) => i != who && (mode == Mode::Exclusive || *theirs == Mode::Exclusive),
            None => false,
        };
        let own = self.twins[who].locks.get(&id).copied();
        if own.is_some_and(|own| own >= mode) {
            return Took::Had;
        }
        if self.twins.iter().enumerate().any(others) {
            return Took::Refused;
        }
        self.twins[who].locks.insert(id, mode);
        if own.is_some() {
            Took::Had
        } else {
            Took::New
        }
    }

    /// What a plain read sees, and the view it takes.
    fn plain(&mut self, who: usize) -> BTreeMap<u32, Small> {
        let twin = &mut self.twins[who];
        let view = twin.view.get_or_insert_with(|| self.state.clone());
        over(view, &twin.own)
    }

    /// The rows a scan finds that is to lock them.
    fn found(&self, who: usize) -> BTreeMap<u32, Small> {
        let twin = &self.twins[who];
        over(twin.view.as_ref().unwrap_or(&self.state), &twin.own)
    }

    /// A row that is locked.
    fn locked(&self, who: usize, id: u32) -> Option<Small> {
        match self.twins[who].own.get(&id) {
            Some(own) => *own,
            None => self.state.get(&id).map(|r| r.0),
        }
    }

    /// A row that is locked now has to be the view's, or all is undone.
    fn unchanged(&mut self, who: usize, id: u32) -> Result<(), Stop> {
        let twin = &mut self.twins[who];
        let Some(view) = &twin.view else {
            return Ok(());
        };
        if twin.own.contains_key(&id) || view.get(&id) == self.state.get(&id) {
            return Ok(());
        }
        *twin = Twin { undone: true, repeatable: twin.repeatable, ..Twin::default() };
        Err(Stop::Changed)
    }

    fn change(&mut self, who: usize, id: u32, to: Option<Small>) {
        let own = &mut self.twins[who].own;
        if to.is_none() && !self.state.contains_key(&id) {
            own.remove(&id);
        } else {
            own.insert(id, to);
        }
    }

    fn end_statement(&mut self, who: usize, undo: bool) {
        let twin = &mut self.twins[who];
        if undo {
            twin.own = twin.at_statement.clone();
        }
        twin.at_statement = twin.own.clone();
        twin.loose.clear();
        if !twin.repeatable {
            twin.view = None;
        }
    }

    fn commit(&mut self, who: usize) {
        let twin = std::mem::take(&mut self.twins[who]);
        if !twin.own.is_empty() {
            self.number += 1;
        }
        for (id, row) in twin.own {
            match row {
                Some(row) => drop(self.state.insert(id, (row, self.number))),
                None => drop(self.state.remove(&id)),
            }
        }
    }
}

struct Range {
    from: Vec<u8>,
    to: Option<Vec<u8>>,
    keys: u64,
    rows: Vec<Small>,
}

struct Players {
    dice: Dice,
    ids: u32,
    home: Home,
    table: Arc<Table>,
    model: Model,
    trans: Vec<Trans>,
    cursors: Vec<[Cursor; 2]>,
    /// What came to pass, and how often.
    seen: HashMap<&'static str, u32>,
}

impl Players {
    fn new(seed: u64, players: usize) -> Players {
        let mut dice = Dice::new(seed);
        let home = Home::new(&format!("model-{seed}"));
        let table = home.small("t");
        let number = home.store.committed();
        Players {
            ids: [12, 60, 900][dice.roll(3) as usize],
            dice,
            model: Model {
                state: State::new(),
                number,
                twins: (0..players).map(|_| Twin::default()).collect(),
            },
            trans: (0..players).map(|_| home.trans()).collect(),
            cursors: (0..players).map(|_| [cursor(&table), cursor(&table)]).collect(),
            seen: HashMap::new(),
            home,
            table,
        }
    }

    fn note(&mut self, what: &'static str) {
        *self.seen.entry(what).or_default() += 1;
    }

    fn id(&mut self) -> u32 {
        self.dice.roll(u64::from(self.ids)) as u32
    }

    fn mode(&mut self) -> Mode {
        if self.dice.one_in(3) {
            Mode::Shared
        } else {
            Mode::Exclusive
        }
    }

    fn row(&mut self, id: u32) -> Small {
        Small {
            id,
            k: self.dice.roll(12) as u16,
            g: self.dice.roll(3) as u8,
            pay: self.dice.roll(1 << 30) as u32,
        }
    }

    fn step(&mut self) {
        let who = self.dice.roll(self.trans.len() as u64) as usize;
        if !self.trans[who].is_active() {
            let repeatable = self.dice.one_in(2);
            let isolation = if repeatable { Isolation::Repeatable } else { Isolation::Committed };
            self.trans[who].begin(isolation, false, usize::MAX);
            self.model.twins[who].repeatable = repeatable;
        }
        if self.model.twins[who].undone {
            self.after_undone(who);
            return;
        }
        match self.dice.roll(26) {
            0..=2 => self.get(who),
            3..=6 => self.insert(who),
            7..=11 => self.update(who),
            12..=13 => self.delete(who),
            14..=17 => self.scan(who),
            24 => self.last(who),
            25 => self.unlock(who),
            18 => self.savepoint(who),
            19 => self.back_to(who),
            20 | 21 => {
                let undo = self.dice.one_in(3);
                self.trans[who].end_statement(undo);
                self.model.end_statement(who, undo);
                self.note(if undo { "statement undone" } else { "statement" });
            }
            22 => {
                assert_eq!(self.trans[who].has_changes(), !self.model.twins[who].own.is_empty());
                self.trans[who].commit().unwrap();
                self.model.commit(who);
                self.note("commit");
            }
            _ => {
                if self.dice.one_in(3) {
                    self.trans[who].rollback();
                    self.model.twins[who] = Twin::default();
                    self.note("rollback");
                } else {
                    self.count(who);
                }
            }
        }
    }

    /// The transaction is no more, and the server has not said that it knows.
    fn after_undone(&mut self, who: usize) {
        let trans = &mut self.trans[who];
        assert_eq!((trans.locks(), trans.has_changes()), (0, false));
        let mut out = [0; IMAGE];
        let key = key(&self.table, 1);
        let got = self.cursors[who][0].get(trans, &key, &Want::PLAIN, &mut out);
        assert_eq!(got, Err(Stop::Undone));
        let row = Small { id: 1, k: 1, g: 1, pay: 1 };
        assert_eq!(row.insert(trans, &self.table, NOW), Err(Stop::Undone));
        assert_eq!(row.update(&row, trans, &self.table, NOW), Err(Stop::Undone));
        assert_eq!(row.delete(trans, &self.table), Err(Stop::Undone));
        trans.end_statement(self.dice.one_in(2));
        if self.dice.one_in(2) {
            assert_eq!(trans.commit(), Err(Stop::Undone));
        } else {
            trans.rollback();
        }
        self.model.twins[who] = Twin::default();
        self.note("undone, then over");
    }

    fn count(&mut self, who: usize) {
        let twin = &self.model.twins[who];
        let rows = over(&self.model.state, &twin.own).len() as u64;
        assert_eq!(self.trans[who].rows(&self.table), rows);
        let k = self.dice.roll(12) as u16;
        let run = Small { id: 0, k, g: 0, pay: 0 }.run(&self.table, 1);
        // A key alone is looked at, and with it what is not committed.
        let twin = &self.model.twins[who];
        let state = twin.view.as_ref().unwrap_or(&self.model.state);
        let expected = over(state, &twin.own).values().filter(|r| r.k == k).count() as u64;
        let said = self.trans[who].estimate(&self.table, 1, &run, past(&run).as_deref());
        if twin.own.is_empty() {
            assert_eq!(said, Ok(expected.max(1)));
        }
    }

    fn get(&mut self, who: usize) {
        let id = self.id();
        let key = key(&self.table, id);
        let mut out = [0; IMAGE];
        let by = self.dice.roll(2) as usize;
        let (cursor, trans) = (&mut self.cursors[who][by], &mut self.trans[who]);
        if self.dice.one_in(2) {
            let expected = self.model.plain(who).get(&id).copied();
            let got = cursor.get(trans, &key, &Want::PLAIN, &mut out).unwrap();
            assert_eq!(got.then(|| Small::read(&out)), expected);
            return;
        }
        let mode = [Mode::Shared, Mode::Exclusive, Mode::Exclusive][self.dice.roll(3) as usize];
        let want = Want { lock: Some(mode), most: NOW, skip: self.dice.one_in(4) };
        let expected = match self.model.take_by(who, Some(by), id, mode) {
            Took::Refused if want.skip => Ok(None),
            Took::Refused => Err(Stop::Timeout),
            took => self.model.unchanged(who, id).map(|()| {
                let row = self.model.locked(who, id);
                let twin = &mut self.model.twins[who];
                if row.is_none() && took == Took::New && !twin.repeatable {
                    twin.locks.remove(&id);
                    twin.loose.remove(&by);
                }
                row
            }),
        };
        let got = cursor.get(trans, &key, &want, &mut out);
        assert_eq!(got.map(|there| there.then(|| Small::read(&out))), expected);
        match expected {
            Err(Stop::Changed) => self.note("get: changed"),
            Err(_) => self.note("get: timeout"),
            Ok(_) => self.note("get"),
        }
    }

    /// The server has no use for the row a cursor read last.
    fn unlock(&mut self, who: usize) {
        let by = self.dice.roll(2) as usize;
        self.cursors[who][by].unlock(&mut self.trans[who]);
        let twin = &mut self.model.twins[who];
        if let Some(id) = twin.loose.remove(&by) {
            twin.locks.remove(&id);
            self.note("unlocked");
        }
    }

    /// Lock a key for a row that is to go there, and find it free. One that is
    /// there is locked as `found` says in the end.
    fn take_new(&mut self, who: usize, id: u32, found: Mode) -> Result<(), Stop> {
        let had = self.model.twins[who].locks.get(&id) == Some(&Mode::Exclusive);
        let beside = self.model.take_by(who, None, id, Mode::Exclusive) == Took::Refused;
        let mut took = Took::Had;
        if beside {
            if found == Mode::Shared {
                took = self.model.take_by(who, None, id, Mode::Shared);
            }
            if found == Mode::Exclusive || took == Took::Refused {
                return Err(Stop::Timeout);
            }
        }
        self.model.unchanged(who, id)?;
        let there = self.model.locked(who, id).is_some();
        let locks = &mut self.model.twins[who].locks;
        if there && found == Mode::Shared && !had {
            locks.insert(id, Mode::Shared);
        }
        if there {
            self.note(if beside { "a duplicate others keep" } else { "a duplicate" });
            return Err(Stop::Duplicate);
        }
        if beside {
            // A key with no row, that somebody else has locked.
            if took == Took::New {
                locks.remove(&id);
            }
            return Err(Stop::Timeout);
        }
        Ok(())
    }

    fn insert(&mut self, who: usize) {
        let id = self.id();
        let row = self.row(id);
        let found = self.mode();
        let expected = self.take_new(who, id, found);
        let got = row.insert_or(found, &mut self.trans[who], &self.table, NOW);
        assert_eq!(got, expected);
        match expected {
            Ok(()) => {
                self.model.change(who, id, Some(row));
                self.note("insert");
            }
            Err(Stop::Duplicate) => self.note("insert: duplicate"),
            Err(Stop::Changed) => self.note("insert: changed"),
            Err(_) => self.note("insert: timeout"),
        }
    }

    /// Read a row to change it.
    fn fetch(&mut self, who: usize) -> Option<Small> {
        let id = self.id();
        let by = self.dice.roll(2) as usize;
        let expected = match self.model.take_by(who, Some(by), id, Mode::Exclusive) {
            Took::Refused => Err(Stop::Timeout),
            took => self.model.unchanged(who, id).map(|()| {
                let row = self.model.locked(who, id);
                let twin = &mut self.model.twins[who];
                if row.is_none() && took == Took::New && !twin.repeatable {
                    twin.locks.remove(&id);
                    twin.loose.remove(&by);
                }
                row
            }),
        };
        let want = Want { lock: Some(Mode::Exclusive), most: NOW, skip: false };
        let mut out = [0; IMAGE];
        let key = key(&self.table, id);
        let got = self.cursors[who][by].get(&mut self.trans[who], &key, &want, &mut out);
        assert_eq!(got.map(|there| there.then(|| Small::read(&out))), expected);
        expected.ok().flatten()
    }

    fn update(&mut self, who: usize) {
        let Some(row) = self.fetch(who) else {
            return;
        };
        let id = if self.dice.one_in(5) { self.id() } else { row.id };
        let mut to = self.row(id);
        if self.dice.one_in(2) {
            // No index has to change.
            (to.k, to.g) = (row.k, row.g);
        }
        // To change a row is to meet its lock again.
        assert_eq!(self.model.take_by(who, None, row.id, Mode::Exclusive), Took::Had);
        let expected =
            if to.id == row.id { Ok(()) } else { self.take_new(who, to.id, Mode::Shared) };
        let got = row.update(&to, &mut self.trans[who], &self.table, NOW);
        assert_eq!(got, expected);
        match expected {
            Ok(()) => {
                if to.id != row.id {
                    self.model.change(who, row.id, None);
                    self.note("update: moved");
                }
                self.model.change(who, to.id, Some(to));
                self.note("update");
            }
            Err(Stop::Duplicate) => self.note("update: duplicate"),
            Err(_) => {}
        }
    }

    fn delete(&mut self, who: usize) {
        let Some(row) = self.fetch(who) else {
            return;
        };
        assert_eq!(self.model.take_by(who, None, row.id, Mode::Exclusive), Took::Had);
        assert_eq!(row.delete(&mut self.trans[who], &self.table), Ok(()));
        self.model.change(who, row.id, None);
        self.note("delete");
    }

    /// A part of an index, as bounds of its keys, and the rows of `rows` that
    /// lie in it, in its order. Also the most keys there can be, where the
    /// part has an end.
    fn range(&mut self, index: usize, rows: &BTreeMap<u32, Small>) -> Range {
        // Of ids, or of what the index is over.
        let span = [u64::from(self.ids), 14, 4][index];
        let a = self.dice.roll(span) as u32;
        let b = a + 1 + self.dice.roll(span) as u32;
        let to_end = self.dice.one_in(4);
        let at = |row: &Small| [row.id, u32::from(row.k), u32::from(row.g)][index];
        let bound = |at: u32| {
            let mut key = self.table.indexes[index].prefix.clone();
            match index {
                0 => key.extend_from_slice(&at.to_be_bytes()),
                1 => key.extend_from_slice(&(at as u16).to_be_bytes()),
                _ => key.push(at as u8),
            }
            key
        };
        let inside = |row: &&Small| at(row) >= a && (to_end || at(row) < b);
        let mut rows: Vec<Small> = rows.values().filter(inside).copied().collect();
        rows.sort_by_key(|r| (at(r), r.id));
        Range {
            from: bound(a),
            to: (!to_end).then(|| bound(b)),
            keys: if to_end { 0 } else { u64::from(b - a) },
            rows,
        }
    }

    fn scan(&mut self, who: usize) {
        let index = self.dice.roll(3) as usize;
        let locking = self.dice.one_in(2);
        let mode = self.mode();
        let want = Want { lock: locking.then_some(mode), most: NOW, skip: self.dice.one_in(3) };
        let rows = if locking { self.model.found(who) } else { self.model.plain(who) };
        let range = self.range(index, &rows);
        // The most keys there can be: a promise that has to hold.
        let known = if self.dice.one_in(3) { range.keys } else { 0 };
        // Now and then the walk is left in the middle, but after its first
        // row: before that no view is taken.
        let stop_after = match self.dice.roll(4) {
            0 => 1 + self.dice.roll(20) as usize,
            _ => usize::MAX,
        };
        let with_rows = self.dice.one_in(3) || index == 0;
        let mut out = [0; IMAGE];
        let by = self.dice.roll(2) as usize;
        let (cursor, trans) = (&mut self.cursors[who][by], &mut self.trans[who]);
        cursor.seek(index, &range.from, range.to.as_deref(), known, want);
        let mut handed = 0;
        for row in range.rows {
            if handed == stop_after {
                self.note("scan left in the middle");
                return;
            }
            if locking {
                match self.model.take_by(who, Some(by), row.id, mode) {
                    Took::Refused if want.skip => continue,
                    Took::Refused => {
                        let got = cursor.next(trans, Some(&mut out)).err();
                        assert_eq!(got, Some(Stop::Timeout));
                        self.note("scan: timeout");
                        return;
                    }
                    _ => {}
                }
                if self.model.unchanged(who, row.id).is_err() {
                    let got = cursor.next(trans, Some(&mut out)).err();
                    assert_eq!(got, Some(Stop::Changed));
                    self.note("scan: changed");
                    return;
                }
            }
            let found = cursor.next(trans, with_rows.then_some(&mut out[..])).unwrap();
            let found = found.unwrap_or_else(|| panic!("the walk ended before {row:?}"));
            assert_eq!(found.name, row.id.to_be_bytes());
            assert_eq!(found.key, row.at(&self.table, index));
            if with_rows {
                assert_eq!(Small::read(&out), row);
            }
            handed += 1;
        }
        let end = cursor.next(trans, Some(&mut out)).unwrap();
        let end = end.map(|f| (f.key.to_vec(), f.name.to_vec()));
        assert_eq!(end, None, "one more than there is");
        self.note(if locking { "scan, locking" } else { "scan" });
    }

    /// The last entry of a part of an index.
    fn last(&mut self, who: usize) {
        let index = self.dice.roll(3) as usize;
        let locking = self.dice.one_in(3);
        let mode = self.mode();
        let want = Want { lock: locking.then_some(mode), most: NOW, skip: self.dice.one_in(3) };
        let rows = if locking { self.model.found(who) } else { self.model.plain(who) };
        let mut range = self.range(index, &rows);
        let by = self.dice.roll(2) as usize;
        let mut expected = Ok(None);
        while let Some(row) = range.rows.pop() {
            if locking {
                match self.model.take_by(who, Some(by), row.id, mode) {
                    Took::Refused if want.skip => continue,
                    Took::Refused => {
                        expected = Err(Stop::Timeout);
                        break;
                    }
                    _ => {}
                }
                if let Err(stop) = self.model.unchanged(who, row.id) {
                    expected = Err(stop);
                    break;
                }
            }
            expected = Ok(Some(row));
            break;
        }
        let mut out = [0; IMAGE];
        let (cursor, trans) = (&mut self.cursors[who][by], &mut self.trans[who]);
        let to = range.to.as_deref();
        let got = cursor.last(trans, index, &range.from, to, want, Some(&mut out));
        let got = got.map(|found| found.map(|f| (f.key.to_vec(), f.name.to_vec())));
        match (&expected, got) {
            (Ok(Some(row)), Ok(Some((key, name)))) => {
                assert_eq!(Small::read(&out), *row);
                assert_eq!(
                    (key, name),
                    (row.at(&self.table, index), row.id.to_be_bytes().to_vec())
                );
                assert!(cursor.next(trans, None).unwrap().is_none(), "it stands nowhere after");
                self.note("last");
            }
            (Ok(None), Ok(None)) => self.note("last of nothing"),
            (Err(a), Err(b)) => assert_eq!(*a, b),
            (expected, got) => panic!("{expected:?}, and not {got:?}"),
        }
    }

    /// A client's: between two statements.
    fn savepoint(&mut self, who: usize) {
        self.trans[who].end_statement(false);
        self.model.end_statement(who, false);
        let savepoint = self.trans[who].savepoint();
        let twin = &mut self.model.twins[who];
        twin.savepoints.push((savepoint, twin.own.clone()));
        if twin.savepoints.len() > 3 {
            let (gone, _) = twin.savepoints.remove(self.dice.roll(3) as usize);
            self.trans[who].forget(gone);
        }
    }

    /// The changes go, the locks and the view stay.
    fn back_to(&mut self, who: usize) {
        self.trans[who].end_statement(false);
        self.model.end_statement(who, false);
        let twin = &mut self.model.twins[who];
        if twin.savepoints.is_empty() {
            return;
        }
        let i = self.dice.roll(twin.savepoints.len() as u64) as usize;
        twin.savepoints.truncate(i + 1);
        let (savepoint, own) = twin.savepoints[i].clone();
        twin.own = own.clone();
        twin.at_statement = own;
        self.trans[who].back_to(savepoint);
        self.trans[who].end_statement(false);
        self.note("back to a savepoint");
    }

    /// What the store has, and that the locks are those the model has.
    fn check(&mut self) {
        assert_eq!(self.home.store.committed(), self.model.number);
        assert_eq!(self.home.rows(&self.table), self.model.state);
        assert_eq!(self.table.rows(), self.model.state.len() as i64, "rows counted");
        for (trans, twin) in self.trans.iter().zip(&self.model.twins) {
            assert_eq!(trans.locks(), twin.locks.len());
        }
        let ids: BTreeSet<u32> =
            self.model.twins.iter().flat_map(|t| t.locks.keys().copied()).collect();
        assert_eq!(self.home.store.locks.held(), ids.len());
    }

    /// The server ends, by itself or not, and another comes.
    fn again(&mut self) {
        let crash = self.dice.one_in(2);
        if crash {
            self.home.store.crash();
        }
        let players = self.trans.len();
        self.trans.clear();
        self.home.again(crash);
        self.table = self.home.store.table("t").unwrap();
        self.trans = (0..players).map(|_| self.home.trans()).collect();
        self.cursors = (0..players).map(|_| [cursor(&self.table), cursor(&self.table)]).collect();
        self.model.twins = (0..players).map(|_| Twin::default()).collect();
        assert_eq!(self.table.rows(), self.model.state.len() as i64, "whatever way it ended");
        // Of itself it ends with what is known of the indexes saved.
        let number = self.home.store.committed();
        assert!(number - self.model.number <= u64::from(!crash));
        self.model.number = number;
        self.note("again");
        self.check();
    }
}

/// Several transactions, a step of one and then of another, and each step
/// answers what the model says: rows, conflicts, waits that are refused, what
/// is undone and what is there after the store was closed or died.
#[test]
fn transactions_are_as_the_model_has_them() {
    let mut seen: HashMap<&'static str, u32> = HashMap::new();
    let n = 4;
    std::thread::scope(|s| {
        let play = |part: u64| {
            move || {
                let mut all = Vec::new();
                for seed in (0..160 * longer()).filter(|s| s % n == part) {
                    let mut players = Players::new(seed, 2 + (seed % 3) as usize);
                    for i in 1..=1_500 {
                        players.step();
                        if i % 250 == 0 {
                            players.check();
                        }
                        if i % 700 == 0 {
                            players.again();
                        }
                    }
                    all.push(players.seen);
                }
                all
            }
        };
        let parts: Vec<_> = (0..n).map(|part| s.spawn(play(part))).collect();
        for (what, times) in parts.into_iter().flat_map(|p| p.join().unwrap()).flatten() {
            *seen.entry(what).or_default() += times;
        }
    });
    for what in [
        "get",
        "get: changed",
        "get: timeout",
        "unlocked",
        "insert",
        "insert: duplicate",
        "insert: changed",
        "insert: timeout",
        "update",
        "update: moved",
        "update: duplicate",
        "delete",
        "scan",
        "scan, locking",
        "scan: changed",
        "scan: timeout",
        "scan left in the middle",
        "last",
        "last of nothing",
        "back to a savepoint",
        "statement undone",
        "undone, then over",
        "commit",
        "rollback",
        "again",
        "a duplicate",
        "a duplicate others keep",
    ] {
        assert!(seen.get(what).is_some_and(|n| *n >= 10), "{what}: {:?}", seen.get(what));
    }
}

fn small(id: u32) -> Small {
    Small { id, k: (id % 100) as u16, g: (id % 3) as u8, pay: id }
}

/// Rows of the server's copy of a table are on the device in parts, take no
/// locks, and are seen by nobody before all of them are there.
#[test]
fn a_copy_is_committed_as_it_goes() {
    const N: u32 = COPIED as u32 * 2 + 777;
    let mut home = Home::new("copy");
    let old = home.small("old");
    let new = home.small("new");
    let mut before = trans_of(&home);
    before.take_view().unwrap();
    let mut trans = trans_of(&home);
    trans.take_view().unwrap();
    trans.begin_copy(&new, true);
    assert!(!trans.abort_copy(&old), "another table");
    assert_eq!(trans.end_copy(&old), Ok(()));
    let began = home.store.committed();
    for id in 0..N {
        small(id).insert(&mut trans, &new, NOW).unwrap();
        if id % 5_000 == 0 {
            // Of a part that is not committed, and of one that may be.
            assert_eq!(small(id).insert(&mut trans, &new, NOW), Err(Stop::Duplicate));
            assert_eq!(small(0).insert(&mut trans, &new, NOW), Err(Stop::Duplicate));
        }
    }
    assert_eq!((home.store.committed() - began, trans.locks()), (2, 0));
    assert_eq!(trans.rows(&new), u64::from(N));
    // It reads on in a newer view, once it reads again.
    assert_eq!(trans.seen, None);
    trans.take_view().unwrap();
    assert_eq!(trans.end_copy(&new), Ok(()));
    assert_eq!(home.store.committed() - began, 3);
    assert_eq!(home.rows(&new).len(), N as usize);
    assert_eq!(trans.end_copy(&new), Ok(()), "said again, it is nothing");
    trans.commit().unwrap();
    // To a view from before there is no such table.
    let mut out = [0; IMAGE];
    let got = before.get(1, &new, &key(&new, 1), &Want::PLAIN, &mut out);
    assert_eq!(got, Err(Stop::NewTable));
    let lock = Want { lock: Some(Mode::Shared), ..Want::PLAIN };
    assert_eq!(before.get(1, &new, &key(&new, 1), &lock, &mut out), Err(Stop::NewTable));
    assert_eq!(before.scans(&new, 0, true).err(), Some(Stop::NewTable));
    before.rollback();
    before.begin(Isolation::Repeatable, false, usize::MAX);
    assert_eq!(before.get(1, &new, &key(&new, 1), &Want::PLAIN, &mut out), Ok(true));
    drop((before, trans));
    // One that fails is dropped by the server: nothing says that it is whole.
    home.store.create("new", &ENDS, 1, true).unwrap();
    let new = home.store.table("new").unwrap();
    let mut trans = trans_of(&home);
    trans.begin_copy(&new, true);
    small(1).insert(&mut trans, &new, NOW).unwrap();
    assert!(trans.abort_copy(&new));
    trans.rollback();
    assert_eq!(home.rows(&new).len(), 0);
    // The plugin raises the next value behind each row, so once more when all
    // is committed.
    let mut trans = trans_of(&home);
    trans.begin_copy(&new, true);
    for id in 1..=COPIED as u32 {
        small(id).insert(&mut trans, &new, NOW).unwrap();
        new.raise(u64::from(id), 1, 1, u64::MAX);
    }
    assert_eq!((trans.has_changes(), trans.end_copy(&new)), (false, Ok(())));
    drop((new, trans));
    home.again(true);
    let new = home.store.table("new").unwrap();
    assert_eq!((new.rows(), new.next()), (COPIED as i64, COPIED as u64 + 1));
}

/// Every row of a table in one run, and then a row in or out of it at a time.
#[test]
fn a_long_run_is_folded_now_and_then() {
    const N: u32 = 20_000;
    let home = Home::new("long-run");
    let table = home.small("t");
    let row = |id: u32| Small { id, k: 0, g: (id % 2) as u8, pay: 1 };
    let mut trans = trans_of(&home);
    // Of a hundred one would have a run looked at too late for what is asked below.
    trans.dice = 1;
    for id in 0..N {
        row(id).insert(&mut trans, &table, NOW).unwrap();
    }
    trans.commit().unwrap();
    let folds = || home.store.folds.load(Ordering::Relaxed);
    // What one transaction has made that long it folds itself, and looks at once.
    assert_eq!((folds(), trans.read_whole), (3, 3));
    let run = row(0).run(&table, 1);
    let handle = Handle::default();
    let mut longest = 0;
    for id in 0..8_000 {
        trans.begin(Isolation::Committed, false, usize::MAX);
        let mut out = [0; IMAGE];
        let want = Want { lock: Some(Mode::Exclusive), most: NOW, skip: false };
        assert_eq!(trans.get(1, &table, &key(&table, id), &want, &mut out), Ok(true));
        row(id).delete(&mut trans, &table).unwrap();
        trans.commit().unwrap();
        longest = home.store.handle(&handle).unwrap().count(&run).unwrap().max(longest);
    }
    // It wants a fold at an eighth of its rows.
    assert!((2_500..4_500).contains(&longest), "{longest}");
    assert!((3 + 2..=3 + 10).contains(&folds()), "{}", folds());
    // One change in eight is followed by a look, and few of those read all of a run.
    assert!((4..600).contains(&trans.read_whole), "{} of 2000", trans.read_whole);
    assert_eq!(home.rows(&table).len(), N as usize - 8_000);
}

/// Where looks at runs go to the disk, runs that have only new rows are looked at
/// more seldom, as they have nothing to clear away. They are folded all the same.
#[test]
fn a_look_that_goes_to_the_disk_makes_looks_rarer() {
    const N: u32 = 6_400;
    let home = Home::new("far");
    let table = home.small("t");
    // A run of its own in the one index, all in one run in the other.
    let row = |id: u32| Small { id, k: id as u16, g: 0, pay: 1 };
    let handle = Handle::default();
    let longest = || home.store.handle(&handle).unwrap().count(&row(0).run(&table, 2)).unwrap();
    let mut trans = trans_of(&home);
    trans.dice = 1;
    let near = |looks: usize, expected: usize| {
        assert!((expected * 3 / 4..expected * 5 / 4).contains(&looks), "{looks} for {expected}");
    };
    let mut ids = 0..;
    for (far, seldom) in [(false, 1), (true, 8)] {
        trans.far = far;
        // One in eight of the 12,800 entries of rows that are committed one by one.
        let (looked, folds) = (trans.looked, home.store.folds.load(Ordering::Relaxed));
        for id in ids.by_ref().take(N as usize) {
            trans.begin(Isolation::Committed, false, usize::MAX);
            row(id).insert(&mut trans, &table, NOW).unwrap();
            trans.commit().unwrap();
        }
        near(trans.looked - looked, 1_600 / seldom);
        assert!(home.store.folds.load(Ordering::Relaxed) > folds + 2);
        assert!(longest() < u64::from(N) / 3, "{}", longest());

        // And of those of one transaction: every eighth run, and the long one once.
        let looked = trans.looked;
        trans.begin(Isolation::Committed, false, usize::MAX);
        for id in ids.by_ref().take(N as usize) {
            row(id).insert(&mut trans, &table, NOW).unwrap();
        }
        trans.commit().unwrap();
        near(trans.looked - looked, 800 / seldom);

        // A row that goes to and fro leaves records behind, wherever its runs are.
        let looked = trans.looked;
        let mut most = 0;
        for n in 0..3_200 {
            trans.begin(Isolation::Committed, false, usize::MAX);
            let mut out = [0; IMAGE];
            let want = Want { lock: Some(Mode::Exclusive), most: NOW, skip: false };
            assert_eq!(trans.get(1, &table, &key(&table, 0), &want, &mut out), Ok(true));
            let to = Small { k: 1 - (n % 2) as u16, ..row(0) };
            Small::read(&out).update(&to, &mut trans, &table, NOW).unwrap();
            trans.commit().unwrap();
            most = home.store.handle(&handle).unwrap().count(&to.run(&table, 1)).unwrap().max(most);
        }
        near(trans.looked - looked, 800);
        assert!(most < 100, "{most}");

        // And so does one that is deleted.
        let (looked, last) = (trans.looked, ids.start);
        for id in last - 3_200..last {
            trans.begin(Isolation::Committed, false, usize::MAX);
            let mut out = [0; IMAGE];
            let want = Want { lock: Some(Mode::Exclusive), most: NOW, skip: false };
            assert_eq!(trans.get(1, &table, &key(&table, id), &want, &mut out), Ok(true));
            row(id).delete(&mut trans, &table).unwrap();
            trans.commit().unwrap();
        }
        near(trans.looked - looked, 800);
    }
}

fn trans_of(home: &Home) -> Trans {
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    trans
}

/// The store takes back the readers that nobody used for a while, and of a
/// transaction that rests in the middle only the one that holds no view.
#[test]
fn a_transaction_that_has_rested_goes_on() {
    let home = Home::new("rested");
    let table = home.small("t");
    let insert = |ids: std::ops::Range<u32>| {
        let mut trans = trans_of(&home);
        for id in ids {
            small(id).insert(&mut trans, &table, NOW).unwrap();
        }
        trans.commit().unwrap();
    };
    let rest = || (0..2).for_each(|_| home.store.take_idle());
    let count = |trans: &Trans, by_view: bool| {
        let reader = trans.reader(by_view).unwrap();
        reader.scan_prefix(&table.primary().prefix, usize::MAX, |_, _| {}).unwrap()
    };
    insert(0..100);
    let mut trans = trans_of(&home);
    assert!(trans.scans(&table, 0, false).unwrap().0, "by its view");
    rest();
    insert(100..200);
    assert_eq!(count(&trans, true), 100);
    trans.rollback();
    trans.begin(Isolation::Committed, false, usize::MAX);
    assert!(!trans.scans(&table, 0, true).unwrap().0, "by the newest state");
    rest();
    assert!(trans.now.look().is_err(), "it was not taken back, so this shows nothing");
    assert_eq!(count(&trans, false), 200);
}

/// A statement that calls a function which writes elsewhere: the copy waits
/// for its end.
#[test]
fn a_copy_beside_other_changes_is_one_commit() {
    const N: u32 = COPIED as u32 + 50;
    let home = Home::new("copy-beside");
    let (old, new) = (home.small("old"), home.small("new"));
    let mut trans = trans_of(&home);
    trans.begin_copy(&new, false);
    let began = home.store.committed();
    for id in 0..N {
        small(id).insert(&mut trans, &new, NOW).unwrap();
        if id == 10 {
            small(id).insert(&mut trans, &old, NOW).unwrap();
        }
    }
    assert_eq!((home.store.committed(), trans.locks()), (began, 1));
    assert_eq!(trans.rows(&new), u64::from(N));
    trans.end_copy(&new).unwrap();
    assert_eq!(home.store.committed(), began, "the client has not committed yet");
    trans.commit().unwrap();
    assert_eq!((home.rows(&new).len(), home.rows(&old).len()), (N as usize, 1));
}

/// Several that all insert a row which somebody else has just put: each is told
/// once that one ends, and none of them waits for another. Where that one's row
/// is not to be, one of them has the key and the others wait for it.
#[test]
fn a_duplicate_is_waited_for_once() {
    const LONG: Duration = Duration::from_secs(20);
    let home = Home::new("duplicates");
    let table = home.small("t");
    for (id, stays) in [(1, true), (2, false)] {
        let mut first = trans_of(&home);
        small(id).insert(&mut first, &table, NOW).unwrap();
        let ended = std::sync::Barrier::new(4);
        let had: Vec<_> = std::thread::scope(|s| {
            let others: Vec<_> = (0..4)
                .map(|_| {
                    s.spawn(|| {
                        let mut trans = trans_of(&home);
                        let got = small(id).insert(&mut trans, &table, LONG);
                        if stays {
                            // With each other's locks still there.
                            ended.wait();
                        }
                        trans.commit().unwrap();
                        got
                    })
                })
                .collect();
            let waits = |n| home.store.locks.counts.waits.load(Ordering::Relaxed) >= n;
            while !waits(if stays { 4 } else { 8 }) {
                std::thread::yield_now();
            }
            if stays {
                first.commit().unwrap();
            } else {
                first.rollback();
            }
            others.into_iter().map(|o| o.join().unwrap()).collect()
        });
        let put = had.iter().filter(|h| h.is_ok()).count();
        assert_eq!(put, usize::from(!stays), "{had:?}");
        assert!(had.iter().all(|h| matches!(h, Ok(()) | Err(Stop::Duplicate))), "{had:?}");
        assert_eq!(home.store.locks.held(), 0);
    }
    assert_eq!(home.rows(&table).len(), 2);
}

#[test]
fn a_transaction_holds_as_much_as_it_may() {
    let home = Home::new("full");
    let table = home.small("t");
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, 40_000);
    let full = (0..).find(|id| small(*id).insert(&mut trans, &table, NOW).is_err()).unwrap();
    assert!((50..400).contains(&full), "{full} rows");
    assert_eq!(small(full).insert(&mut trans, &table, NOW), Err(Stop::Full));
    // What is there stays, and can be committed.
    trans.end_statement(false);
    trans.commit().unwrap();
    assert_eq!(home.rows(&table).len(), full as usize);
    // Locks are something held too.
    trans.begin(Isolation::Repeatable, false, 2_000);
    let want = Want { lock: Some(Mode::Exclusive), most: NOW, skip: false };
    let mut out = [0; IMAGE];
    let locks = (0..50).take_while(|id| {
        trans.get(1, &table, &key(&table, *id), &want, &mut out) != Err(Stop::Full)
    });
    let locks = locks.count();
    assert_eq!((locks, trans.locks()), (2_000 / LOCK, locks));
    trans.rollback();
    // And so is what a savepoint could go back to, of one row that is locked.
    trans.begin(Isolation::Repeatable, false, 40_000);
    assert_eq!(trans.get(1, &table, &key(&table, 1), &want, &mut out), Ok(true));
    trans.savepoint();
    let changes = (0..10_000u32).take_while(|n| {
        trans.end_statement(false);
        let (old, new) = (Small { pay: *n, ..small(1) }, Small { pay: n + 1, ..small(1) });
        let old = if *n == 0 { small(1) } else { old };
        old.update(&new, &mut trans, &table, NOW).is_ok()
    });
    let changes = changes.count();
    assert!((100..2_000).contains(&changes), "{changes}");
}

/// What a handler of another table would send, or a broken one.
#[test]
fn keys_that_are_not_the_tables_are_refused() {
    let home = Home::new("keys");
    let (t, u) = (home.small("t"), home.small("u"));
    let mut trans = trans_of(&home);
    let row = small(7);
    let wrong = Err(Stop::Failed("a row's keys are not of this table".to_string()));
    let mut insert =
        |key: &[u8], runs: &[u8]| trans.insert(&t, key, &row.image(), runs, Mode::Shared, NOW);
    assert_eq!(insert(&row.key(&u), &row.runs(&t)), wrong);
    assert_eq!(insert(&row.key(&t), &row.runs(&u)), wrong);
    assert_eq!(insert(&row.key(&t)[..4], &row.runs(&t)), wrong);
    assert_eq!(insert(&row.key(&t), &row.runs(&t)[..4]), wrong);
    assert_eq!(insert(&row.key(&t), &[&row.runs(&t)[..], &[1]].concat()), wrong);
    assert_eq!(insert(&row.key(&t), &row.runs(&t)), Ok(()));
    assert_eq!(row.delete(&mut trans, &u), {
        // Of the right table, and not locked there.
        Err(Stop::Failed("a change of a row that was not locked".to_string()))
    });
    assert_eq!(trans.locks(), 1, "and that took no lock");
    let moved = trans.update(&t, &row.key(&t), Some(&key(&t, 8)), &row.image(), 0, &[], NOW);
    assert!(matches!(moved, Err(Stop::Failed(_))));
}
