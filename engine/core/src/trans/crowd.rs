//! Transactions of many threads at once.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use super::*;
use crate::testing::*;

const LONG: Duration = Duration::from_secs(20);

fn locked(mode: Mode) -> Want {
    Want { lock: Some(mode), most: LONG, skip: false }
}

fn get(trans: &mut Trans, table: &Table, id: u32, want: &Want) -> Result<Option<Small>, Stop> {
    let mut out = [0; IMAGE];
    let found = trans.get(u64::MAX, table, &key(table, id), want, &mut out)?;
    Ok(found.then(|| Small::read(&out)))
}

fn filled(home: &Home, n: u32) -> Arc<Table> {
    let table = home.small("t");
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    for id in 0..n {
        let row = Small { id, k: (id % 7) as u16, g: (id % 2) as u8, pay: 1_000 };
        row.insert(&mut trans, &table, LONG).unwrap();
    }
    trans.commit().unwrap();
    table
}

/// Move something from one row to another, and their index entries with it.
/// Again until it is done.
fn transfer(trans: &mut Trans, table: &Arc<Table>, dice: &mut Dice, n: u32, plain: bool) -> u32 {
    let (from, to) = (dice.roll(u64::from(n)) as u32, dice.roll(u64::from(n)) as u32);
    let mut refused = 0;
    loop {
        let isolation = if dice.one_in(2) { Isolation::Repeatable } else { Isolation::Committed };
        trans.begin(isolation, false, usize::MAX);
        let mut once = || -> Result<(), Stop> {
            if plain {
                // A view, that the changes may conflict with.
                get(trans, table, to, &Want::PLAIN)?;
            }
            let Some(a) = get(trans, table, from, &locked(Mode::Exclusive))? else {
                return Ok(());
            };
            let sum = (dice.roll(9) as u32).min(a.pay);
            let k = dice.roll(9) as u16;
            a.update(&Small { pay: a.pay - sum, k, ..a }, trans, table, LONG)?;
            let mode = if dice.one_in(3) { Mode::Shared } else { Mode::Exclusive };
            let mut b = get(trans, table, to, &locked(mode))?.unwrap();
            if mode == Mode::Shared {
                b = get(trans, table, to, &locked(Mode::Exclusive))?.unwrap();
            }
            b.update(&Small { pay: b.pay + sum, g: b.g ^ 1, ..b }, trans, table, LONG)
        };
        match once() {
            Ok(()) => {
                trans.commit().unwrap();
                return refused;
            }
            Err(Stop::Deadlock | Stop::Changed) => {
                assert_eq!((trans.locks(), trans.has_changes()), (0, false));
                trans.rollback();
                refused += 1;
            }
            Err(other) => panic!("{other:?}"),
        }
    }
}

/// Whatever moves, the sum stays: in every view, by every index, and at the
/// end.
#[test]
fn a_sum_stays_what_it_is_in_every_view() {
    const N: u32 = 40;
    let home = Home::new("sum");
    let table = filled(&home, N);
    let refused = AtomicU32::new(0);
    let done = AtomicBool::new(false);
    thread::scope(|s| {
        let writers: Vec<_> = (0..5u64)
            .map(|who| {
                let (home, table, refused) = (&home, &table, &refused);
                s.spawn(move || {
                    let mut dice = Dice::new(who + 1);
                    let mut trans = home.trans();
                    for _ in 0..1_200 * longer() {
                        let times = transfer(&mut trans, table, &mut dice, N, who < 2);
                        refused.fetch_add(times, Ordering::Relaxed);
                    }
                })
            })
            .collect();
        for who in 0..3 {
            let (home, table, done) = (&home, &table, &done);
            s.spawn(move || {
                let mut trans = home.trans();
                let mut cursor = cursor(table);
                let mut out = [0; IMAGE];
                let mut read = 0;
                while !done.load(Ordering::Relaxed) || read < 3 {
                    let isolation =
                        if who == 0 { Isolation::Committed } else { Isolation::Repeatable };
                    trans.begin(isolation, false, usize::MAX);
                    for (index, of) in table.indexes.iter().enumerate() {
                        let mut rows = BTreeMap::new();
                        let from = of.prefix.clone();
                        cursor.seek(index, &from, None, 0, Want::PLAIN);
                        while cursor.next(&mut trans, Some(&mut out)).unwrap().is_some() {
                            let row = Small::read(&out);
                            assert!(rows.insert(row.id, row.pay).is_none(), "a row twice");
                        }
                        assert_eq!(rows.len() as u32, N, "index {index}");
                        assert_eq!(rows.values().sum::<u32>(), N * 1_000, "index {index}");
                        trans.end_statement(false);
                    }
                    trans.commit().unwrap();
                    read += 1;
                }
            });
        }
        for writer in writers {
            writer.join().unwrap();
        }
        done.store(true, Ordering::Relaxed);
    });
    assert!(refused.into_inner() > 20, "nobody was ever in another's way");
    assert_eq!(home.store.locks.held(), 0);
    let rows = home.rows(&table);
    assert_eq!(rows.values().map(|r| r.0.pay).sum::<u32>(), N * 1_000);
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    assert_eq!(check(&mut trans, &table), Ok(None));
}

/// Everybody adds one to the same few rows, found by a walk along an index
/// that the others are changing under it. None of it is lost.
#[test]
fn no_change_is_lost_under_a_locking_walk() {
    const N: u32 = 12;
    const EACH: u32 = 250;
    let home = Home::new("walk");
    let table = filled(&home, N);
    let counts: Vec<AtomicU32> = (0..N).map(|_| AtomicU32::new(0)).collect();
    let met = AtomicU32::new(0);
    thread::scope(|s| {
        for who in 0..6u64 {
            let (home, table, counts, met) = (&home, &table, &counts, &met);
            s.spawn(move || {
                let mut dice = Dice::new(who + 50);
                let mut trans = home.trans();
                let mut cursor = cursor(table);
                let mut out = [0; IMAGE];
                for _ in 0..EACH * longer() as u32 {
                    let isolation =
                        if dice.one_in(2) { Isolation::Repeatable } else { Isolation::Committed };
                    trans.begin(isolation, true, usize::MAX);
                    let index = dice.roll(3) as usize;
                    let from = table.indexes[index].prefix.clone();
                    let skip = dice.one_in(4);
                    let want = Want { skip, ..locked(Mode::Exclusive) };
                    cursor.seek(index, &from, None, 0, want);
                    let mut mine = Vec::new();
                    let result = loop {
                        match cursor.next(&mut trans, Some(&mut out)) {
                            Ok(None) => break Ok(()),
                            Err(stop) => break Err(stop),
                            Ok(Some(_)) => {}
                        }
                        let row = Small::read(&out);
                        if dice.one_in(2) {
                            cursor.unlock(&mut trans);
                            continue;
                        }
                        // Its key moves both ways, so a walk can meet it again.
                        let k = dice.roll(9) as u16;
                        let to = Small { pay: row.pay + 1, k, g: row.g ^ 1, ..row };
                        match row.update(&to, &mut trans, table, LONG) {
                            Ok(()) => mine.push(row.id),
                            Err(stop) => break Err(stop),
                        }
                        if mine.len() > 20 {
                            break Ok(());
                        }
                    };
                    match result {
                        Ok(()) => {
                            trans.commit().unwrap();
                            for id in mine {
                                counts[id as usize].fetch_add(1, Ordering::Relaxed);
                                met.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        Err(Stop::Deadlock) => trans.rollback(),
                        Err(other) => panic!("{other:?}"),
                    }
                }
            });
        }
    });
    let rows = home.rows(&table);
    for id in 0..N {
        let added = rows[&id].0.pay - 1_000;
        assert_eq!(added, counts[id as usize].load(Ordering::Relaxed), "row {id}");
    }
    assert!(met.into_inner() > 1_000);
    assert_eq!(home.store.locks.held(), 0);
}

/// A row that several want to put is put by one of them.
#[test]
fn one_of_many_puts_a_row() {
    let home = Home::new("one");
    let table = home.small("t");
    let put = AtomicU32::new(0);
    thread::scope(|s| {
        for who in 0..6 {
            let (home, table, put) = (&home, &table, &put);
            s.spawn(move || {
                let mut trans = home.trans();
                for id in 0..400 {
                    trans.begin(Isolation::Repeatable, true, usize::MAX);
                    let row = Small { id, k: who, g: 0, pay: u32::from(who) };
                    match row.insert(&mut trans, table, LONG) {
                        Ok(()) if (id + u32::from(who)) % 5 == 0 => trans.rollback(),
                        Ok(()) => {
                            trans.commit().unwrap();
                            put.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(Stop::Duplicate) => trans.rollback(),
                        Err(other) => panic!("{other:?}"),
                    }
                }
            });
        }
    });
    let rows = home.rows(&table);
    assert_eq!((rows.len() as u32, table.rows()), (put.into_inner(), rows.len() as i64));
    assert!(rows.len() > 390);
}

struct Told(Arc<AtomicBool>);

impl Client for Told {
    fn killed(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[test]
fn a_killed_statement_leaves_the_transaction() {
    let home = Home::new("killed");
    let table = filled(&home, 3);
    let mut holder = home.trans();
    holder.begin(Isolation::Repeatable, false, usize::MAX);
    get(&mut holder, &table, 0, &locked(Mode::Exclusive)).unwrap();
    let killed = Arc::new(AtomicBool::new(false));
    let mut trans = Trans::new(home.store.clone(), Box::new(Told(killed.clone())));
    let owner = trans.owner.clone();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    let row = get(&mut trans, &table, 1, &locked(Mode::Exclusive)).unwrap().unwrap();
    row.update(&Small { pay: 5, ..row }, &mut trans, &table, LONG).unwrap();
    let began = Instant::now();
    thread::scope(|s| {
        s.spawn(|| {
            while !owner.waits() {
                thread::yield_now();
            }
            killed.store(true, Ordering::Relaxed);
            owner.stir();
        });
        assert_eq!(get(&mut trans, &table, 0, &locked(Mode::Shared)), Err(Stop::Killed));
    });
    assert!(began.elapsed() < Duration::from_secs(5));
    // KILL QUERY ends the statement and leaves the transaction.
    killed.store(false, Ordering::Relaxed);
    trans.end_statement(false);
    trans.commit().unwrap();
    assert_eq!(home.rows(&table)[&1].0.pay, 5);
}

/// The process dies while many commit: whatever was answered is there, and
/// every transaction whole or not at all.
#[test]
fn a_crash_keeps_what_was_answered_and_nothing_by_halves() {
    const EACH: u32 = 5;
    for round in 0..6 * longer() {
        let mut home = Home::new(&format!("crash-{round}"));
        let table = home.small("t");
        // By thread: the last version tried and the last answered.
        let said: Mutex<BTreeMap<u32, (u32, u32)>> = Mutex::new(BTreeMap::new());
        let writer = |who: u32| {
            let mut trans = home.trans();
            let row = |i: u32, version: u32| Small {
                id: who * EACH + i,
                k: (version % 7) as u16,
                g: (version % 3) as u8,
                pay: version,
            };
            for version in 1.. {
                said.lock().unwrap().entry(who).or_default().0 = version;
                trans.begin(Isolation::Repeatable, false, usize::MAX);
                for i in 0..EACH {
                    let done = if version == 1 {
                        row(i, 1).insert(&mut trans, &table, LONG)
                    } else {
                        let old = get(&mut trans, &table, who * EACH + i, &locked(Mode::Exclusive));
                        let Ok(Some(old)) = old else {
                            // The store died under the read.
                            return;
                        };
                        assert_eq!(old, row(i, version - 1));
                        old.update(&row(i, version), &mut trans, &table, LONG)
                    };
                    if done.is_err() {
                        return;
                    }
                }
                if trans.commit().is_err() {
                    return;
                }
                said.lock().unwrap().entry(who).or_default().1 = version;
            }
        };
        thread::scope(|s| {
            for who in 0..6 {
                s.spawn(move || writer(who));
            }
            // Once the round has something to say.
            let began = Instant::now();
            let enough = || {
                let said = said.lock().unwrap();
                said.len() == 6 && said.values().all(|(_, answered)| *answered > 3)
            };
            while !enough() && began.elapsed() < LONG {
                thread::yield_now();
            }
            thread::sleep(Duration::from_millis(round * 13));
            home.store.crash();
        });
        home.again(true);
        let table = home.store.table("t").unwrap();
        let rows = home.rows(&table);
        for (who, (tried, answered)) in said.into_inner().unwrap() {
            let of: Vec<u32> =
                (0..EACH).filter_map(|i| rows.get(&(who * EACH + i)).map(|r| r.0.pay)).collect();
            let version = of.first().copied().unwrap_or(0);
            assert_eq!(of.len(), if version == 0 { 0 } else { EACH as usize }, "in part");
            assert!(of.iter().all(|v| *v == version), "of two transactions: {of:?}");
            assert!((answered..=tried).contains(&version), "{answered} answered, {version} there");
            assert!(answered > 3, "nobody came to commit");
        }
    }
}
