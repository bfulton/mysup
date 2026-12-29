//! The threads that work on the store.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::dict::Table;
use crate::journal::*;
use crate::layout::{Move, Recast};
use crate::locks::Mode;
use crate::logged::{self, Of};
use crate::store::{Alter, Part, Refusal, Source, Store};
use crate::testing::*;
use crate::trans::{Isolation, Stop, Trans, Want};

/// Longer than anybody holds a lock.
const LONG: Duration = Duration::from_secs(60);

fn begin(store: &Arc<Store>, isolation: Isolation) -> Trans {
    let mut trans = Trans::new(store.clone(), Box::new(Calm));
    trans.begin(isolation, false, usize::MAX);
    trans
}

fn pair(store: &Store) -> [Arc<Table>; 2] {
    ["A", "B"].map(|name| store.table(name).unwrap())
}

/// The tables that are always there.
pub fn make(store: &Arc<Store>) {
    for name in ["A", "B", "C"] {
        store.create(name, &ENDS, 1, false).unwrap();
    }
    let mut trans = begin(store, Isolation::Repeatable);
    for table in pair(store) {
        for id in HOT {
            Small { id, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG).unwrap();
        }
    }
    trans.commit().unwrap();
}

/// A thing that is to last once it is answered, and whether it is there.
pub type Lasts = (&'static str, fn(&Arc<Store>), fn(&Arc<Store>) -> bool);

/// Every kind of them. Each begins with what `make` makes.
pub const ANSWERS: &[Lasts] = &[
    ("a commit", |s| one_row(s).commit().unwrap(), |s| has_row(s)),
    (
        "a client's prepare",
        |s| one_row(s).prepare(b"one", true).unwrap(),
        |s| matches!(s.decide_alone(b"one", true), Some(Ok(()))) && has_row(s),
    ),
    (
        "a client's commit of what was prepared",
        |s| {
            let mut trans = one_row(s);
            trans.prepare(b"one", true).unwrap();
            trans.commit().unwrap();
        },
        |s| s.prepared_now() == 0 && has_row(s),
    ),
    (
        "a commit by name",
        |s| {
            let mut trans = one_row(s);
            trans.prepare(b"one", true).unwrap();
            drop(trans);
            s.decide_alone(b"one", true).unwrap().unwrap();
        },
        |s| s.prepared_now() == 0 && has_row(s),
    ),
    (
        "that the log may forget a commit",
        |s| {
            let mut trans = one_row(s);
            trans.prepare(b"one", false).unwrap();
            trans.commit_in_order();
            trans.commit_and(false).unwrap();
            s.reach(true).unwrap();
        },
        |s| s.prepared_now() == 0 && has_row(s),
    ),
    ("a new table", |s| s.create("D", &ENDS, 1, false).unwrap(), |s| s.table("D").is_some()),
    ("a drop", |s| s.drop_table("C").unwrap(), |s| s.table("C").is_none()),
    ("another name", |s| s.rename("C", "D").unwrap(), |s| s.table("D").is_some()),
    (
        "an ALTER of the rows",
        |s| mark(s, "A", 10_000, false).unwrap(),
        |s| s.table("A").unwrap().version == 1,
    ),
    (
        "an ALTER with an index",
        |s| mark(s, "A", 10_000, true).unwrap(),
        |s| s.table("A").unwrap().version == 1,
    ),
    (
        "an ALTER of the first number",
        |s| {
            let table = s.table("C").unwrap();
            let mut alter = Alter::begin(s, &table, None, IMAGE, Vec::new()).unwrap();
            alter.enter("C", &[0, 1, 2].map(Source::Old), Some(5_000)).unwrap();
        },
        |s| s.table("C").unwrap().next() == 5_000,
    ),
];

/// A row for `C`, not committed.
pub fn one_row(store: &Arc<Store>) -> Trans {
    let mut trans = begin(store, Isolation::Repeatable);
    let table = store.table("C").unwrap();
    Small { id: 1, k: 2, g: 3, pay: 4 }.insert(&mut trans, &table, LONG).unwrap();
    trans
}

pub fn has_row(store: &Arc<Store>) -> bool {
    let table = store.table("C").unwrap();
    let mut trans = begin(store, Isolation::Repeatable);
    let mut out = [0; IMAGE];
    let there = trans.get(7, &table, &key(&table, 1), &Want::PLAIN, &mut out).unwrap();
    trans.rollback();
    there && table.rows() == 1
}

/// Everybody at work, `until` it is enough.
pub fn work(store: &Arc<Store>, j: &Journal, seed: u64, until: impl FnOnce()) {
    thread::scope(|s| {
        let spawn = |n: u64, job: fn(&Arc<Store>, &Journal, u32, Dice), who: u32| {
            s.spawn(move || {
                with_pauses(seed * 100 + n);
                while !j.over() {
                    job(store, j, who, Dice::new(seed * 1000 + n));
                }
            });
        };
        (0..WRITERS).for_each(|who| spawn(u64::from(who), writer, who));
        (0..3).for_each(|n| spawn(10 + n, raiser, 0));
        (0..2).for_each(|n| spawn(20 + n, viewer, 0));
        spawn(30, numberer, 0);
        spawn(31, definer, 0);
        if j.inside.is_some() {
            spawn(32, logged::keeper, 0);
            (0..2).for_each(|n| spawn(40 + n, logged::follower, 0));
        } else {
            spawn(32, purger, 0);
        }
        spawn(33, alterer, 0);
        until();
        j.stop.store(true, SeqCst);
    });
}

/// Lock a row and read it.
fn locked(trans: &mut Trans, table: &Arc<Table>, id: u32) -> Result<Option<Small>, Stop> {
    let mut out = [0; IMAGE];
    let want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };
    let found = trans.get(7, table, &key(table, id), &want, &mut out)?;
    Ok(found.then(|| Small::read(&out)))
}

pub fn a_name(j: &Journal) -> Vec<u8> {
    static NAMES: AtomicU64 = AtomicU64::new(0);
    j.count("prepared");
    NAMES.fetch_add(1, SeqCst).to_be_bytes().to_vec()
}

/// Commit in one phase or in two, and in two as a server with a log of its own
/// does, or as a client that goes away in between.
fn commit(trans: &mut Trans, store: &Arc<Store>, j: &Journal, dice: &mut Dice, of: Of) -> Answer {
    if j.inside.is_some() {
        return logged::commit(trans, (store, j), dice, of);
    }
    let own = match dice.roll(8) {
        0..=3 => return j.answer(trans.commit()),
        4..=6 => false,
        _ => true,
    };
    let name = a_name(j);
    if let Err(why) = trans.prepare(&name, own) {
        let answer = j.answer(Err(why));
        trans.rollback();
        return answer;
    }
    if dice.one_in(20) {
        thread::sleep(Duration::from_millis(dice.roll(20)));
    }
    // From here on nothing may fail.
    let must = |what: &str, why: &dyn std::fmt::Debug| -> ! {
        wrong!("{what} of what was prepared: {why:?}");
    };
    let mut log = j.log.lock().unwrap();
    let before = j.before();
    log.insert(name.clone(), Logged { before, own });
    if own {
        drop(log);
        let leaves = dice.one_in(2);
        let done = if leaves {
            *trans = Trans::new(store.clone(), Box::new(Calm));
            match store.decide_alone(&name, true) {
                Some(done) => done.map_err(Stop::Failed),
                None => must("the name", &name),
            }
        } else {
            trans.commit()
        };
        if let Err(why) = &done {
            must("a commit by the client", why);
        }
        return j.answer(done);
    }
    trans.commit_in_order();
    drop(log);
    if dice.one_in(10) {
        // Its session is slow to come for the answer.
        thread::sleep(Duration::from_millis(dice.roll(10)));
    }
    if let Err(why) = trans.commit_and(dice.one_in(10)) {
        must("a commit", &why);
    }
    j.count("commits");
    // It is there from when it was in the log.
    Answer::Done(before)
}

/// Undo it, prepared or not.
fn give_up(trans: &mut Trans, store: &Arc<Store>, j: &Journal, dice: &mut Dice) {
    if j.inside.is_some() {
        return logged::give_up(trans, (store, j), dice);
    }
    if dice.one_in(2) {
        let (name, own) = (a_name(j), dice.one_in(2));
        match trans.prepare(&name, own) {
            Err(why) => j.failed("a prepare", &why),
            Ok(()) if own && dice.one_in(2) => {
                *trans = Trans::new(store.clone(), Box::new(Calm));
                if !matches!(store.decide_alone(&name, false), Some(Ok(()))) {
                    wrong!("what was prepared cannot be undone");
                }
            }
            Ok(()) => {}
        }
    }
    trans.rollback();
}

/// Has the store say that it has everything, and forgets what the log had until
/// then, as a server that begins a new file does.
fn purger(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    while !j.over() {
        thread::sleep(Duration::from_millis(dice.roll(40)));
        let of_log = |l: &Logged| !l.own;
        let names: Vec<Vec<u8>> = {
            let log = j.log.lock().unwrap();
            log.iter().filter(|(_, l)| of_log(l)).map(|(name, _)| name.clone()).collect()
        };
        match store.reach(true) {
            Ok(()) if j.before() => {
                let mut log = j.log.lock().unwrap();
                names.iter().for_each(|name| drop(log.remove(name)));
                j.count("purges_of_the_log");
            }
            Ok(()) => {}
            Err(why) => j.failed("a sync", &why),
        }
    }
}

/// Changes rows that are its own, in both tables. Row `who` of both says which
/// of its transactions was the last.
fn writer(store: &Arc<Store>, j: &Journal, who: u32, mut dice: Dice) {
    let mut has = Rows::new();
    while !j.over() {
        let _open = j.open.read().unwrap();
        let tables = pair(store);
        let isolation = if dice.one_in(3) { Isolation::Committed } else { Isolation::Repeatable };
        let mut trans = begin(store, isolation);
        let nth = j.tries[who as usize].lock().unwrap().len() as u32 + 1;
        let mut changed = BTreeMap::new();
        type Changes = BTreeMap<Place, Option<Small>>;
        let own_of = |changed: &Changes, place: Place| {
            changed.get(&place).copied().unwrap_or(has.get(&place).copied())
        };
        let mut one = |trans: &mut Trans, side: usize, id: u32, to: Option<Small>| {
            let place = (side, id);
            let own = own_of(&changed, place);
            let old = locked(trans, &tables[side], id)?;
            if old != own {
                wrong!("writer {who} at {nth}: row {place:?} is {old:?}, not {own:?}");
            }
            let put = match (old, to) {
                (None, None) => return Ok(()),
                (None, Some(to)) => to.insert(trans, &tables[side], LONG),
                (Some(old), None) => old.delete(trans, &tables[side]),
                (Some(old), Some(to)) => old.update(&to, trans, &tables[side], LONG),
            };
            if let (Some(to), Ok(()) | Err(Stop::Duplicate)) = (to.filter(|to| to.id != id), &put) {
                let taken = own_of(&changed, (side, to.id)).is_some();
                if taken != put.is_err() {
                    wrong!("writer {who} at {nth}: {to:?} was answered {put:?}");
                }
                if taken {
                    return Ok(());
                }
            }
            put?;
            changed.insert(place, None);
            if let Some(to) = to {
                changed.insert((side, to.id), Some(to));
            }
            Ok::<_, Stop>(())
        };
        let mut all = || {
            for side in 0..2 {
                let to = Small { id: who, k: 9_999, g: 9, pay: nth };
                one(&mut trans, side, who, Some(to))?;
                trans.end_statement(false);
            }
            for _ in 0..if dice.one_in(40) { 400 } else { 1 + dice.roll(6) } {
                let id = FIRST + who + WRITERS * dice.roll(300) as u32;
                let to = Small {
                    // One in four goes to another number.
                    id: if dice.one_in(4) {
                        FIRST + who + WRITERS * dice.roll(300) as u32
                    } else {
                        id
                    },
                    k: dice.roll(50) as u16,
                    g: dice.roll(3) as u8,
                    pay: dice.roll(1 << 30) as u32,
                };
                let to = (!dice.one_in(4)).then_some(to);
                one(&mut trans, dice.roll(2) as usize, id, to)?;
                if dice.one_in(3) {
                    trans.end_statement(false);
                }
            }
            Ok::<_, Stop>(())
        };
        if let Err(why) = all() {
            j.failed("a writer", &why);
            trans.rollback();
            continue;
        }
        if dice.one_in(15) {
            give_up(&mut trans, store, j, &mut dice);
            continue;
        }
        let tries = &j.tries[who as usize];
        tries.lock().unwrap().push(Try { rows: changed.clone(), answer: Answer::None });
        let answer = commit(&mut trans, store, j, &mut dice, Of::Writer(who, nth));
        tries.lock().unwrap().last_mut().unwrap().answer = answer;
        if let Answer::Done(_) = answer {
            for (place, row) in changed {
                match row {
                    Some(row) => drop(has.insert(place, row)),
                    None => drop(has.remove(&place)),
                }
            }
        }
    }
}

/// Raises one of a few rows by one, in both tables, with others behind it.
fn raiser(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    while !j.over() {
        let n = dice.roll(HOT.len() as u64) as usize;
        let _open = j.open.read().unwrap();
        let mut trans = begin(store, Isolation::Committed);
        let mut both = || {
            for table in pair(store) {
                let Some(old) = locked(&mut trans, &table, HOT.start + n as u32)? else {
                    wrong!("hot row {n} is gone");
                };
                if dice.one_in(5) {
                    thread::sleep(Duration::from_millis(dice.roll(30)));
                }
                let to = Small { pay: old.pay + 1, k: (old.pay % 7) as u16, ..old };
                old.update(&to, &mut trans, &table, LONG)?;
                trans.end_statement(false);
            }
            Ok::<_, Stop>(())
        };
        if let Err(why) = both() {
            j.failed("a raise", &why);
            trans.rollback();
            continue;
        }
        let raised = &j.raised[n];
        raised.tried.fetch_add(1, SeqCst);
        if let Answer::Done(before) = commit(&mut trans, store, j, &mut dice, Of::Hot(n as u32)) {
            raised.done.fetch_add(1, SeqCst);
            raised.sure.fetch_add(u64::from(before), SeqCst);
        }
    }
}

/// All rows of a table by one of its indexes.
fn all(trans: &mut Trans, table: &Arc<Table>, index: usize) -> Result<Vec<Small>, Stop> {
    let mut by = cursor(table);
    by.seek(index, &table.indexes[index].prefix, None, 0, Want::PLAIN);
    let mut out = [0; IMAGE];
    let mut rows = Vec::new();
    while by.next(trans, Some(&mut out))?.is_some() {
        rows.push(Small::read(&out));
    }
    Ok(rows)
}

/// Holds a view and reads it again and again: it must not move, whatever
/// becomes of the store beneath it, and has every transaction whole.
fn viewer(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    while !j.over() {
        let _open = j.open.read().unwrap();
        let tables = pair(store);
        let mut trans = begin(store, Isolation::Repeatable);
        let mut first: Option<[Vec<Small>; 2]> = None;
        let was = store.reopened();
        let mut look = || {
            for _ in 0..1 + dice.roll(6) {
                let now = [all(&mut trans, &tables[0], 0)?, all(&mut trans, &tables[1], 0)?];
                let first = first.get_or_insert_with(|| now.clone());
                if *first != now {
                    wrong!(
                        "a view moved; the store was reopened {was}, {} times",
                        store.reopened()
                    );
                }
                for who in (0..WRITERS).chain(HOT) {
                    let at = |rows: &Vec<Small>| rows.iter().find(|r| r.id == who).map(|r| r.pay);
                    if at(&now[0]) != at(&now[1]) {
                        wrong!("a view with half of a transaction: {who}");
                    }
                }
                let side = dice.roll(2) as usize;
                if let Some(why) = check(&mut trans, &tables[side])? {
                    wrong!("CHECK in a view: {why}");
                }
                let (side, index) = (dice.roll(2) as usize, 1 + dice.roll(2) as usize);
                let mut by = all(&mut trans, &tables[side], index)?;
                by.sort();
                if by != now[side] {
                    wrong!("index {index} of a view has other rows");
                }
                thread::sleep(Duration::from_millis(dice.roll(150)));
            }
            Ok::<_, Stop>(())
        };
        match look() {
            Ok(()) => j.count("views"),
            Err(why) => j.failed("a view", &why),
        }
        if store.reopened() != was {
            j.count("views_over_a_reopening");
        }
        trans.rollback();
    }
}

/// Inserts rows whose numbers the table gives.
fn numberer(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    let table = store.table("C").unwrap();
    while !j.over() {
        let n = 1 + dice.roll(4);
        let first = table.reserve(1, 1, n, u64::from(u32::MAX)) as u32;
        let mut ids: Vec<u32> = (first..first + n as u32).collect();
        if dice.one_in(6) {
            // And one that the client gives.
            ids.push(first + 40);
            table.raise(u64::from(first + 40), 1, 1, u64::from(u32::MAX));
        }
        let mut trans = begin(store, Isolation::Repeatable);
        let put = ids.iter().try_for_each(|id| {
            Small { id: *id, k: (id % 11) as u16, g: 0, pay: *id }.insert(&mut trans, &table, LONG)
        });
        match put {
            Err(Stop::Duplicate) => wrong!("a number was given twice, of {ids:?}"),
            Err(why) => j.failed("an insert", &why),
            Ok(()) if !dice.one_in(10) => {
                let mut commit = || commit(&mut trans, store, j, &mut dice, Of::Row(ids[0]));
                let note = |answer| {
                    ids.iter().for_each(|id| {
                        j.numbers.lock().unwrap().insert(*id, answer);
                    })
                };
                note(Answer::None);
                note(commit());
                continue;
            }
            Ok(()) => {}
        }
        trans.rollback();
    }
}

/// An index of small rows on `k`, and one on `g`.
fn swapped(n: usize) -> (Vec<Part>, [Source; 3]) {
    use Source::{New, Old};
    // Small rows have the highest byte of a number first, and a server's the lowest.
    let byte = |at| Part { at, width: 1, signed: false };
    if n == 1 {
        (vec![byte(4), byte(5)], [Old(0), New(0), Old(2)])
    } else {
        (vec![byte(6)], [Old(0), Old(1), New(0)])
    }
}

/// Makes an index of a table anew while everybody writes, and puts it in the place of
/// the one that was there. Or gives up.
fn alterer(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    let dir = std::env::temp_dir();
    while !j.over() {
        thread::sleep(Duration::from_millis(dice.roll(600)));
        let name = ["A", "B"][dice.roll(2) as usize];
        let (parts, indexes) = swapped(1 + dice.roll(2) as usize);
        let table = store.table(name).unwrap();
        let one = || {
            let mut alter = Alter::begin(store, &table, None, IMAGE, vec![parts])?;
            if !alter.fill(&dir, || j.over())? || dice.one_in(5) {
                j.count("alters_given_up");
                return Ok(());
            }
            let _alone = j.open.write().unwrap();
            match alter.enter(name, &indexes, None) {
                Ok(()) => j.count("alters_under_load"),
                Err(Refusal::Failed(why)) => return Err(why),
                Err(other) => wrong!("an ALTER of {name}: {other:?}"),
            }
            Ok(())
        };
        if let Err(why) = one() {
            j.failed("an ALTER", &why);
        }
    }
}

/// Alter a table so that all rows there are have `mark` for `pay`, and with an index
/// made anew also for `k`. Its rows stay as they are: whoever reads one that is of a
/// commit from before has those values, and of a later one its own.
fn mark(store: &Arc<Store>, name: &str, mark: u16, both: bool) -> Result<(), String> {
    let table = store.table(name).unwrap();
    let row = Small { id: 0, k: mark, g: 0, pay: mark.into() };
    let moves = if both {
        vec![Move { from: 0, to: 0, len: 4 }, Move { from: 6, to: 6, len: 1 }]
    } else {
        vec![Move { from: 0, to: 0, len: 7 }]
    };
    let recast = Recast {
        length: IMAGE as u32,
        base: row.image().to_vec(),
        moves,
        signs: Vec::new(),
        bits: Vec::new(),
    };
    let (parts, indexes) = swapped(1);
    let (fresh, indexes) = match both {
        true => (vec![parts], indexes),
        false => (Vec::new(), [0, 1, 2].map(Source::Old)),
    };
    let mut alter = Alter::begin(store, &table, Some(recast), IMAGE, fresh)?;
    alter.fill(&std::env::temp_dir(), || false)?;
    match alter.enter(name, &indexes, None) {
        Err(Refusal::Failed(why)) => Err(why),
        Err(other) => wrong!("an ALTER of {name}: {other:?}"),
        Ok(()) => Ok(()),
    }
}

/// Makes tables, fills, renames, alters, empties and drops them.
fn definer(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    while !j.over() {
        let now = j.defined.lock().unwrap().states.last().unwrap().clone();
        let fresh = format!("x{}", dice.roll(6));
        let is_new = !now.contains_key(&fresh);
        let old = now.keys().nth(dice.roll(now.len().max(1) as u64) as usize).cloned();
        let mut next = now.clone();
        let begins = |next: &Tables| j.defined.lock().unwrap().states.push(next.clone());
        let ddl = |result: Result<(), Refusal>| match result {
            Err(Refusal::Failed(why)) => Err(why),
            Err(other) => wrong!("a statement on tables: {other:?}, at {now:?}"),
            Ok(()) => Ok(()),
        };
        if let Some(old) = old.as_ref().filter(|_| dice.one_in(3)) {
            // What is known of its indexes is saved then.
            if let Err(why) = store.count(&store.table(old).unwrap(), || false) {
                j.failed("ANALYZE", &why);
            }
        }
        let result = match (dice.roll(8), old) {
            (0, _) if is_new => {
                next.insert(fresh.clone(), Arc::default());
                begins(&next);
                ddl(store.create(&fresh, &ENDS, 1, false))
            }
            (1, Some(old)) => {
                next.remove(&old);
                begins(&next);
                ddl(store.drop_table(&old))
            }
            (2, Some(old)) if is_new => {
                let rows = next.remove(&old).unwrap();
                next.insert(fresh.clone(), rows);
                begins(&next);
                ddl(store.rename(&old, &fresh))
            }
            (3, Some(old)) => {
                next.insert(old.clone(), Arc::default());
                begins(&next);
                ddl(store.create(&old, &ENDS, 1, true))
            }
            (4 | 5, Some(old)) if now[&old].len() < 3_000 => {
                let had = now[&old].len() as u32;
                let n = had + 1 + dice.roll(1500) as u32;
                let table = store.table(&old).unwrap();
                let mut trans = begin(store, Isolation::Repeatable);
                let mut rows = now[&old].to_vec();
                let filled = (had..n).try_for_each(|id| {
                    let row = Small { id, k: (id % 90) as u16, g: 1, pay: id };
                    rows.push((row.k, row.pay));
                    row.insert(&mut trans, &table, LONG)
                });
                if let Err(why) = filled {
                    j.failed("a fill", &why);
                    trans.rollback();
                    continue;
                }
                next.insert(old, Arc::new(rows));
                begins(&next);
                trans.commit().map_err(|why| format!("{why:?}"))
            }
            // After so many forms of its rows a server copies the table.
            (6 | 7, Some(old)) if store.table(&old).unwrap().layout.forms() < 60 => {
                let (to, both) = (10_000 + dice.roll(50_000) as u16, dice.one_in(2));
                let row = |(k, _): &(u16, u32)| (if both { to } else { *k }, u32::from(to));
                next.insert(old.clone(), Arc::new(now[&old].iter().map(row).collect()));
                begins(&next);
                j.count("alters_of_rows");
                mark(store, &old, to, both)
            }
            _ => continue,
        };
        let before = !j.cut.load(SeqCst);
        let mut defined = j.defined.lock().unwrap();
        j.count("table_changes");
        if let Err(why) = result {
            j.failed("a statement on tables", &why);
            // It did not happen. After the power went nobody can say which of
            // the two the disk has.
            if before {
                defined.states.pop();
            } else {
                defined.states.push(now);
                defined.unclear = true;
            }
        }
        if before {
            // Of what is before this nobody asks again.
            let last = defined.states.pop();
            defined.states.clear();
            defined.states.extend(last);
        }
    }
}
