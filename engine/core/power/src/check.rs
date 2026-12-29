//! What is in the store, held against what everybody was told.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::dict::{self, Table};
use crate::journal::*;
use crate::key;
use crate::logged;
use crate::store::{self, Handle, Store};
use crate::testing::{entries_of, Small};

/// All rows of a table, each with the number of its commit.
pub type Rows1 = BTreeMap<u32, (Small, u64)>;

pub fn dump(store: &Arc<Store>) -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
    let mut all: Vec<(Vec<u8>, Vec<Vec<u8>>)> = Vec::new();
    let handle = Handle::default();
    let reader = store.handle(&handle).unwrap();
    reader.snapshot();
    let read = reader.scan(&[], usize::MAX, |k, v| match all.last_mut() {
        Some((key, values)) if key == k => values.push(v.to_vec()),
        _ => all.push((k.to_vec(), vec![v.to_vec()])),
    });
    if let Err(why) = read {
        wrong!("a scan of everything: {why}");
    }
    all
}

/// Decide what is prepared, as a server does when it starts: by what its log has.
/// Of the log a power cut leaves what was in it before.
pub fn recover(store: &Arc<Store>, j: &Journal, cut: bool, what: &str) {
    if j.inside.is_some() {
        return logged::recover(store, j, cut, what);
    }
    let log = j.log.lock().unwrap();
    let mut names = Vec::new();
    loop {
        let some = store.prepared.tell(3);
        names.extend_from_slice(&some);
        if some.len() < 3 {
            break;
        }
    }
    for name in names {
        let commit = log.get(&name).is_some_and(|l| l.before || !cut);
        j.count(if commit { "committed_at_the_start" } else { "undone_at_the_start" });
        match store.decide_alone(&name, commit) {
            Some(Ok(())) => {}
            other => wrong!("{what}: {name:?} is told and cannot be decided: {other:?}"),
        }
    }
    if store.prepared_now() > 0 {
        wrong!("{what}: {} are prepared, and nobody was told", store.prepared_now());
    }
}

/// `cut` where the store is what a power cut left: of some moment before the
/// last answers, and with every answer that came before it.
pub fn check(store: &Arc<Store>, j: &Journal, cut: bool, what: &str) {
    let all = dump(store);
    let tables: BTreeMap<String, Arc<Table>> =
        store.all_tables().into_iter().map(|n| (n.clone(), store.table(&n).unwrap())).collect();
    let last = keys_belong(&all, &tables, what);
    let mut rows: BTreeMap<&str, Rows1> = BTreeMap::new();
    for (name, table) in &tables {
        let of = entries_of(&all, table).unwrap_or_else(|why| wrong!("{what}: {name}: {why}"));
        if table.rows() != of.len() as i64 {
            wrong!("{what}: {name} counts {} rows and has {}", table.rows(), of.len());
        }
        if let Some(row) = of.values().find(|(_, number)| *number == 0 || *number > last) {
            wrong!("{what}: {name}: {row:?}, and the last commit is {last}");
        }
        rows.insert(name, of);
    }
    let [Some(a), Some(b), Some(c)] = ["A", "B", "C"].map(|name| rows.get(name)) else {
        wrong!("{what}: a table is gone: {:?}", rows.keys());
    };
    (0..WRITERS).for_each(|who| written(j, who, [a, b], cut, what));
    raised(j, [a, b], cut, what);
    numbered(j, c, tables["C"].next(), cut, what);
    logged::check(store, j, [a, b, c], cut, what);
    let there = rows.iter().filter(|(name, _)| name.starts_with('x'));
    let there: Tables = there
        .map(|(name, rows)| {
            if rows.keys().ne(&(0..rows.len() as u32).collect::<Vec<_>>()) {
                wrong!("{what}: {name} has rows {:?}", rows.keys());
            }
            let rows = rows.values().map(|(row, _)| (row.k, row.pay)).collect();
            (name.to_string(), Arc::new(rows))
        })
        .collect();
    defined(j, &there, cut, what);
}

/// Every key belongs to the dictionary or to an index that is in it, in use or
/// dropped. The last commit's number.
fn keys_belong(
    all: &[(Vec<u8>, Vec<Vec<u8>>)],
    tables: &BTreeMap<String, Arc<Table>>,
    what: &str,
) -> u64 {
    let one = |key: &[u8]| all.iter().find(|(k, _)| k == key).map(|(_, values)| &values[0][..]);
    let last =
        one(dict::LAST).and_then(dict::Last::decode).expect("the last commit's number").number;
    let next = one(dict::NEXT_ID).and_then(dict::word).expect("the next index's number");
    let used: BTreeSet<u32> =
        tables.values().flat_map(|t| t.indexes.iter().map(|i| i.id)).collect();
    let mut known = used.clone();
    let primaries: BTreeSet<u32> = tables.values().map(|t| t.primary().id).collect();
    for (key, _) in all.iter().filter(|(key, _)| key.starts_with(dict::DROPPED)) {
        if !known.insert(dict::id_of(key).unwrap()) {
            wrong!("{what}: an index is dropped and in use: {key:?}");
        }
    }
    for (key, _) in all {
        let (id, _) = key::index_of(key).unwrap();
        let good = match id {
            // Everybody had an answer.
            0 if key.starts_with(dict::PREPARED) => false,
            0 if key.starts_with(dict::TALLY) => primaries.contains(&dict::id_of(key).unwrap()),
            0 if key.starts_with(dict::COUNTS) => used.contains(&dict::id_of(key).unwrap()),
            0 => true,
            // `logged::anew` looks at those.
            _ if id >= store::log::RESERVED => true,
            _ => known.contains(&id) && id < next,
        };
        if !good {
            wrong!("{what}: a key of nothing: {key:?}, next {next}");
        }
    }
    last
}

/// A writer's rows are what its transactions made them, up to one of them.
fn written(j: &Journal, who: u32, tables: [&Rows1; 2], cut: bool, what: &str) {
    let what = format!("{what}: writer {who}");
    let tries = j.tries[who as usize].lock().unwrap();
    let [upto, other] = tables.map(|rows| rows.get(&who).map_or(0, |(row, _)| row.pay as usize));
    if upto != other {
        wrong!("{what}: transaction {upto} in one table and {other} in the other");
    }
    let answered = |t: &Try| matches!(t.answer, Answer::Done(before) if before || !cut);
    let sure = tries.iter().rposition(answered).map_or(0, |i| i + 1);
    if upto < sure || (!cut && upto != sure) {
        wrong!("{what}: {sure} was answered, and {upto} is there");
    }
    if upto > 0 && matches!(tries[upto - 1].answer, Answer::Failed(before) if before || !cut) {
        wrong!("{what}: {upto} failed, and is there");
    }
    // It asks for one commit at a time.
    let failed = |t: &&Try| matches!(t.answer, Answer::Failed(_));
    if tries[sure..upto].iter().filter(|t| !failed(t)).count() > 1 {
        wrong!("{what}: {sure} was the last answered before the cut, and {upto} is there");
    }
    let mut expected = Rows::new();
    for (i, t) in tries[..upto].iter().enumerate() {
        if !failed(&t) || i + 1 == upto {
            for (place, row) in &t.rows {
                match row {
                    Some(row) => drop(expected.insert(*place, *row)),
                    None => drop(expected.remove(place)),
                }
            }
        }
    }
    let mut got = Rows::new();
    for (side, rows) in tables.iter().enumerate() {
        let own = rows.iter().filter(|(id, _)| **id < HOT.start && writer_of(**id) == who);
        got.extend(own.map(|(id, (row, _))| ((side, *id), *row)));
    }
    if got != expected {
        let of = |a: &Rows, b: &Rows| -> Vec<Small> {
            a.iter().filter(|(place, row)| b.get(place) != Some(row)).map(|(_, r)| *r).collect()
        };
        let (more, less) = (of(&got, &expected), of(&expected, &got));
        wrong!("{what} at {upto}: there is {more:?}, and should be {less:?}");
    }
}

fn raised(j: &Journal, tables: [&Rows1; 2], cut: bool, what: &str) {
    for (raised, id) in j.raised.iter().zip(HOT) {
        let [n, other] = tables.map(|rows| u64::from(rows[&id].0.pay));
        let [tried, done, sure] =
            [&raised.tried, &raised.done, &raised.sure].map(|n| n.load(SeqCst));
        if n != other || n < sure || n > tried || (!cut && n != done) {
            wrong!("{what}: hot row {id}: {n} and {other}; tried {tried}, done {done}, before the cut {sure}");
        }
    }
}

fn numbered(j: &Journal, rows: &Rows1, next: u64, cut: bool, what: &str) {
    let ids = j.numbers.lock().unwrap();
    for (id, answer) in ids.iter() {
        let good = match (answer, rows.contains_key(id)) {
            (Answer::Done(before), false) => cut && !before,
            (Answer::Failed(before), true) => cut && !before,
            _ => true,
        };
        if !good {
            wrong!("{what}: row {id} was answered {answer:?}, and it is not so");
        }
    }
    if let Some(id) = rows.keys().find(|id| !ids.contains_key(id)) {
        wrong!("{what}: row {id} is from nowhere");
    }
    if rows.keys().last().is_some_and(|last| next <= u64::from(*last)) {
        wrong!("{what}: the next number is {next}, and there is {:?}", rows.keys().last());
    }
}

fn defined(j: &Journal, there: &Tables, cut: bool, what: &str) {
    let defined = j.defined.lock().unwrap();
    let states = &defined.states;
    let good = match cut {
        // The last that was answered, or the one that was asked for then.
        true if defined.unclear => states.contains(there),
        true => states.iter().take(2).any(|state| state == there),
        false => states.last() == Some(there),
    };
    if !good {
        // Each with how many rows, and those where a value begins that goes on.
        let brief = |tables: &Tables| {
            let one = |(name, rows): (&String, &Arc<Vec<(u16, u32)>>)| {
                let new = |i: &usize| *i == 0 || rows[*i].1 != rows[*i - 1].1 + 1;
                let some: Vec<_> = (0..rows.len()).filter(new).map(|i| (i, rows[i])).collect();
                format!("{name}: {} {:?}", rows.len(), &some[..some.len().min(5)])
            };
            tables.iter().map(one).collect::<Vec<_>>().join(", ")
        };
        let states: Vec<_> = states.iter().map(brief).collect();
        wrong!("{what}: the tables are {}, and were to be one of {states:?}", brief(there));
    }
}

/// Wait until every key of what was dropped is gone.
pub fn purged(store: &Arc<Store>, what: &str) {
    let until = Instant::now() + Duration::from_secs(25);
    while store.purging() > 0 {
        if Instant::now() > until {
            wrong!("{what}: {} dropped indexes do not go", store.purging());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
