use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::thread;

use super::*;
use crate::buffer::NUMBER;
use crate::layout::Move;
use crate::locks::Mode;
use crate::store::tests::{fill, purged, strays};
use crate::testing::*;
use crate::trans::{Isolation, Stop, Trans, Want};

const LONG: Duration = Duration::from_secs(20);
const NONE: Vec<Vec<u8>> = Vec::new();

/// Columns of a small row, as an index of integers takes them.
const K: Part = Part { at: 4, width: 2, signed: false };
const G: Part = Part { at: 6, width: 1, signed: true };
const PAY: Part = Part { at: 7, width: 4, signed: true };

/// The new indexes' entries, as the rows would have them, and as they are.
fn compare(home: &Home, table: &Table, length: usize, made: &[(usize, &[Part])]) -> usize {
    let all = home.dump();
    let mut rows = Vec::new();
    for (key, values) in &all {
        if let Some(name) = key.strip_prefix(&table.primary().prefix[..]) {
            let mut row = vec![0; length];
            let (image, number) = values[0].split_at(values[0].len() - NUMBER);
            let number = number_of(number).unwrap();
            table.layout.give(number, image, &mut row).unwrap();
            rows.push((name, row));
        }
    }
    for (i, parts) in made {
        let index = table.indexes[*i].clone();
        let fresh = Fresh { index: index.clone(), parts: parts.to_vec() };
        let key = |row: &[u8]| {
            let mut key = index.prefix.clone();
            fresh.columns(row, &mut key);
            key
        };
        let expected: BTreeSet<_> = rows.iter().map(|(name, row)| (key(row), *name)).collect();
        let mut there = BTreeSet::new();
        let mut run = Run::default();
        for (key, values) in all.iter().filter(|(key, _)| key.starts_with(&index.prefix)) {
            run.begin(4);
            assert!(values.iter().all(|v| run.push(v)), "index {i}: {key:?} has {values:?}");
            let rows: Vec<Vec<u8>> = run.finish().chunks(4).map(<[u8]>::to_vec).collect();
            there.extend(rows.into_iter().map(|name| (key.clone(), name)));
        }
        let expected: BTreeSet<_> = expected.into_iter().map(|(k, n)| (k, n.to_vec())).collect();
        let more: Vec<_> = there.difference(&expected).take(4).collect();
        let less: Vec<_> = expected.difference(&there).take(4).collect();
        assert!(more.is_empty() && less.is_empty(), "index {i}: more {more:?}, less {less:?}");
        // What was put while it was filled is counted soon.
        let (began, real) = (Instant::now(), rows.len() as u64);
        while index.stats.rows().abs_diff(real) > 16 + real / 10 {
            assert!(began.elapsed() < LONG, "index {i}: {} of {real}", index.stats.rows());
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    rows.len()
}

const EXCLUSIVE: Want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };

fn locked(trans: &mut Trans, table: &Table, id: u32) -> Result<Option<Small>, Stop> {
    let mut out = [0; IMAGE];
    let there = trans.get(9, table, &key(table, id), &EXCLUSIVE, &mut out)?;
    Ok(there.then(|| Small::read(&out)))
}

/// Transactions of any kind, until told to stop. Rows below `few` are changed
/// again and again.
fn write_on(
    home: &Home,
    table: &Arc<Table>,
    who: u64,
    few: u32,
    done: &AtomicBool,
    committed: &AtomicU32,
) {
    let mut dice = Dice::new(who);
    with_pauses(who);
    let mut trans = home.trans();
    let mut names = 0;
    while !done.load(Ordering::Relaxed) {
        trans.begin(Isolation::Committed, false, usize::MAX);
        for _ in 0..1 + dice.roll(5) {
            let below = if dice.one_in(2) { 20 } else { u64::from(few) };
            let id = dice.roll(below) as u32;
            let new = |id, dice: &mut Dice| Small {
                id,
                k: dice.roll(9) as u16 * 100,
                g: dice.roll(3) as u8 + 126,
                pay: dice.roll(500) as u32,
            };
            let one = match locked(&mut trans, table, id) {
                Ok(Some(row)) => match dice.roll(8) {
                    0 | 1 => row.delete(&mut trans, table),
                    2 => {
                        let other = dice.roll(u64::from(few)) as u32;
                        let to = Small { id: other, ..row };
                        let moved = row.update(&to, &mut trans, table, LONG);
                        if moved == Err(Stop::Duplicate) || other == id {
                            Ok(())
                        } else {
                            moved
                        }
                    }
                    3 => row.update(&Small { pay: row.pay ^ 1, ..row }, &mut trans, table, LONG),
                    _ => row.update(&new(id, &mut dice), &mut trans, table, LONG),
                },
                // Somebody else may have put one there since.
                Ok(None) => match new(id, &mut dice).insert(&mut trans, table, LONG) {
                    Err(Stop::Duplicate) => Ok(()),
                    other => other,
                },
                Err(stop) => Err(stop),
            };
            match one {
                Ok(()) => {}
                Err(Stop::Deadlock) => break,
                Err(other) => panic!("{other:?}"),
            }
        }
        if !trans.has_changes() || dice.one_in(6) {
            trans.rollback();
        } else if dice.one_in(3) {
            names += 1;
            trans.prepare(format!("{who} {names}").as_bytes(), false).unwrap();
            if dice.one_in(3) {
                trans.rollback();
            } else {
                trans.commit_in_order();
                trans.commit().unwrap();
                committed.fetch_add(1, Ordering::Relaxed);
            }
        } else {
            trans.commit().unwrap();
            committed.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Wait until there are so many commits more.
fn more(committed: &AtomicU32, n: u32) {
    let (from, began) = (committed.load(Ordering::Relaxed), Instant::now());
    while committed.load(Ordering::Relaxed) < from + n {
        assert!(began.elapsed() < LONG, "nobody writes");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Has the writers stop, however the test ends.
struct Done<'a>(&'a AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn never() -> bool {
    false
}

/// Whoever writes while it is made, and whatever they do.
#[test]
fn a_new_index_is_whole_whatever_is_written_beside_it() {
    const ROWS: u32 = 3_000;
    let mut merged = 0;
    for seed in 0..6 * longer() {
        let mut home = Home::new(&format!("made-{seed}"));
        let table = home.small("t");
        fill(&home, &table, 0..ROWS);
        let parts: [&[Part]; 3] = [&[G], &[K, PAY], &[PAY]];
        let done = AtomicBool::new(false);
        let writes = AtomicU32::new(0);
        let alter = thread::scope(|s| {
            for who in 0..3 {
                let (home, table, done, writes) = (&home, &table, &done, &writes);
                let seed = seed * 10 + who + 1;
                s.spawn(move || write_on(home, table, seed, ROWS + 100, done, writes));
            }
            let _done = Done(&done);
            more(&writes, 20);
            let fresh = parts.map(<[Part]>::to_vec).to_vec();
            let alter = Alter::begin(&home.store, &table, None, IMAGE, fresh).unwrap();
            assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
            merged += alter.build.as_ref().unwrap().merged.load(Ordering::Relaxed);
            more(&writes, 20);
            alter
        });
        let mut alter = alter;
        // One is dropped, one stays, and three are new, in any order.
        let indexes =
            [Source::Old(0), Source::New(1), Source::Old(2), Source::New(0), Source::New(2)];
        alter.enter("t", &indexes, None).unwrap();
        for crash in [None, Some(true), Some(false)] {
            if let Some(crash) = crash {
                home.again(crash);
            }
            let now = home.store.table("t").unwrap();
            assert_eq!((now.version, now.indexes.len()), (1, 5));
            assert_eq!(now.indexes[2].id, table.indexes[2].id);
            let made = [
                (1, parts[1]),
                (2, &[Part { signed: false, ..G }][..]),
                (3, parts[0]),
                (4, parts[2]),
            ];
            let rows = compare(&home, &now, IMAGE, &made);
            assert_eq!(rows as i64, now.rows(), "seed {seed}");
            purged(&home);
            assert_eq!(strays(&home), NONE, "seed {seed}, {crash:?}");
        }
    }
    assert!(merged > 100, "only {merged} runs had been fed before they were put");
}

/// What is given up, by whoever makes it or by a crash, leaves nothing, and the
/// table is what it was.
#[test]
fn an_index_given_up_leaves_nothing() {
    for (how, at) in [("stopped", 0), ("stopped", 6), ("dropped", 0), ("crash", 0), ("crash", 6)] {
        let mut home = Home::new("given-up");
        let table = home.small("t");
        fill(&home, &table, 0..2_500);
        let (done, writes) = (AtomicBool::new(false), AtomicU32::new(0));
        let next = thread::scope(|s| {
            let (h, t, d) = (&home, &table, &done);
            let writes = &writes;
            s.spawn(move || write_on(h, t, 7, 2_500, d, writes));
            let _done = Done(&done);
            more(writes, 5);
            let alter =
                Alter::begin(&home.store, &table, None, IMAGE, vec![vec![PAY], vec![K]]).unwrap();
            let next = home.store.names().next_id;
            assert_eq!(next, table.indexes[2].id + 3);
            let asked = Cell::new(0);
            let stop = || {
                asked.set(asked.get() + 1);
                how != "dropped" && asked.get() > at
            };
            assert_eq!(alter.fill(&std::env::temp_dir(), stop), Ok(how == "dropped"));
            if how == "crash" {
                std::mem::forget(alter);
            } else {
                drop(alter);
                purged(&home);
                // Nobody feeds it any more.
                more(writes, 20);
            }
            next
        });
        if how == "crash" {
            assert!(at == 0 || strays(&home).len() > 2, "nothing was there: this shows nothing");
            home.again(true);
            purged(&home);
        }
        assert_eq!(strays(&home), NONE, "{how} {at}");
        let now = home.store.table("t").unwrap();
        assert_eq!((now.version, now.indexes == table.indexes), (0, true));
        assert_eq!(home.rows(&now).len() as i64, now.rows());
        // And no number is used again.
        assert_eq!(home.small("u").primary().id, next);
    }
}

/// Everybody else's commits come first.
#[test]
fn an_index_is_given_up_where_a_commit_fails() {
    type Fault = fn(&mut Db);
    let faults: [(&str, Fault); 3] = [
        ("a write of the log", |db| db.fail_next_wal_write(0)),
        ("a sync of the log", |db| db.fail_next_wal_sync()),
        ("a sync of a seal", |db| db.fail_next_seal_sync()),
    ];
    for (what, fault) in faults {
        for while_filled in [true, false] {
            let mut home = Home::new("spoiled");
            let table = home.small("t");
            fill(&home, &table, 0..2_000);
            let mut alter =
                Alter::begin(&home.store, &table, None, IMAGE, vec![vec![K, PAY]]).unwrap();
            let fail = || {
                home.store.fault(fault);
                // Until it has failed.
                let mut id = 10_000;
                while home.told.0.lock().unwrap().is_empty() {
                    fill(&home, &table, id..id + 50);
                    id += 50;
                }
            };
            let failed = Cell::new(false);
            let filled = alter.fill(&std::env::temp_dir(), || {
                if while_filled && !failed.replace(true) {
                    fail();
                }
                false
            });
            let why = if while_filled {
                filled.unwrap_err()
            } else {
                assert_eq!(filled, Ok(true));
                fail();
                match alter.enter("t", &[Source::Old(0), Source::New(0)], None) {
                    Err(Refusal::Failed(why)) => why,
                    other => panic!("{what}: {other:?}"),
                }
            };
            assert!(why.contains("the index was given up"), "{what}: {why}");
            drop(alter);
            purged(&home);
            assert_eq!(strays(&home), NONE, "{what}");
            assert_eq!(home.store.table("t").unwrap().version, 0);
            // It can be made after that.
            let mut alter = Alter::begin(&home.store, &table, None, IMAGE, vec![vec![K]]).unwrap();
            assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
            alter.enter("t", &[Source::Old(0), Source::New(0)], None).unwrap();
            home.again(true);
            let now = home.store.table("t").unwrap();
            assert!(compare(&home, &now, IMAGE, &[(1, &[K])]) > 2_000);
        }
    }
}

/// A row with all columns any form of the table has.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Full {
    row: Small,
    more: [u8; 2],
    extra: [u8; 3],
}

/// The table's first form is that of small rows. The second has two bytes more
/// behind them. The third has no `g`, three bytes more in the middle, and what is
/// left in another order.
impl Full {
    const LENGTHS: [usize; 3] = [IMAGE, IMAGE + 2, IMAGE + 4];

    fn image(&self, form: usize) -> Vec<u8> {
        let image = self.row.image();
        match form {
            0 => image.to_vec(),
            1 => [&image[..], &self.more].concat(),
            _ => [&image[..4], &self.extra, &self.more, &image[7..], &image[4..6]].concat(),
        }
    }

    fn read(image: &[u8], form: usize) -> Full {
        let mut full =
            Full { row: Small { id: 0, k: 0, g: 0, pay: 0 }, more: [7, 1], extra: [9; 3] };
        let small = if form < 2 {
            image[..IMAGE].to_vec()
        } else {
            full.extra = image[4..7].try_into().unwrap();
            [&image[..4], &image[13..], &[0], &image[9..13]].concat()
        };
        if form > 0 {
            let at = if form == 1 { IMAGE } else { 7 };
            full.more = image[at..at + 2].try_into().unwrap();
        }
        full.row = Small::read(&small);
        full
    }

    fn recast(to: usize) -> Recast {
        let of = |moves: &[(u32, u32, u32)], base| Recast {
            length: Full::LENGTHS[to - 1] as u32,
            base,
            moves: moves.iter().map(|&(from, to, len)| Move { from, to, len }).collect(),
            signs: Vec::new(),
            bits: Vec::new(),
        };
        let nothing =
            Full { row: Small { id: 0, k: 0, g: 0, pay: 0 }, more: [7, 1], extra: [9; 3] };
        match to {
            1 => of(&[(0, 0, 11)], nothing.image(1)),
            _ => of(&[(0, 0, 4), (11, 7, 2), (7, 9, 4), (4, 13, 2)], nothing.image(2)),
        }
    }

    /// The keys of the indexes the table has in each form, but the first one's.
    fn parts(form: usize) -> Vec<Vec<Part>> {
        let part = |at, width, signed| Part { at, width, signed };
        let g = part(6, 1, false);
        match form {
            0 => vec![vec![K], vec![g]],
            1 => vec![vec![K], vec![g], vec![part(11, 2, false), K]],
            _ => vec![
                vec![part(5, 2, true), part(9, 4, false)],
                vec![part(13, 2, false)],
                vec![part(7, 2, false), part(13, 2, false)],
            ],
        }
    }
}

/// Rows from before the columns were others have the new ones, by every way they
/// are read, and in views from before too.
#[test]
fn columns_come_and_go_and_no_row_is_touched() {
    let mut home = Home::new("columns");
    let mut table = home.small("t");
    let mut rows: BTreeMap<u32, Full> = BTreeMap::new();
    let mut next = 0;
    let mut put = |home: &Home, table: &Arc<Table>, rows: &mut BTreeMap<u32, Full>, form: usize| {
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        for id in next..next + 100 {
            let row = Small { id, k: (id % 10) as u16, g: 0, pay: id };
            let given = Full { row, more: [id as u8, 2], extra: [3, id as u8, 4] };
            let image = given.image(form);
            let mut runs = Vec::new();
            for (index, parts) in table.indexes[1..].iter().zip(Full::parts(form)) {
                runs.extend_from_slice(&index.prefix);
                Fresh { index: index.clone(), parts }.columns(&image, &mut runs);
            }
            trans.insert(table, &row.key(table), &image, &runs, Mode::Shared, LONG).unwrap();
            // Its own, before it is committed.
            let mut out = vec![0; image.len()];
            assert!(trans.get(9, table, &row.key(table), &Want::PLAIN, &mut out).unwrap());
            assert_eq!(out, image);
            rows.insert(id, Full::read(&image, form));
        }
        next += 100;
        trans.commit().unwrap();
    };
    put(&home, &table, &mut rows, 0);
    let mut before = rows.clone();
    let mut view = home.trans();
    view.begin(Isolation::Repeatable, false, usize::MAX);
    view.take_view().unwrap();
    for form in 1..3 {
        let length = Full::LENGTHS[form];
        // The first adds an index of what is new. The second adds one before those that
        // stay, and drops the one of `g` with it.
        let all = Full::parts(form);
        let (fresh, indexes) = match form {
            1 => (&all[2], [Source::Old(0), Source::Old(1), Source::Old(2), Source::New(0)]),
            _ => (&all[0], [Source::Old(0), Source::New(0), Source::Old(1), Source::Old(3)]),
        };
        let recast = Some(Full::recast(form));
        let mut alter =
            Alter::begin(&home.store, &table, recast, length, vec![fresh.clone()]).unwrap();
        // Rows of the old form, while it is made.
        put(&home, &table, &mut rows, form - 1);
        assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
        put(&home, &table, &mut rows, form - 1);
        alter.enter("t", &indexes, None).unwrap();
        for rows in [&mut rows, &mut before] {
            for row in rows.values_mut() {
                if form == 1 {
                    (row.more, row.extra) = ([7, 1], [9; 3]);
                } else {
                    (row.row.g, row.extra) = (0, [9; 3]);
                }
            }
        }
        for turn in 0..3 {
            table = home.store.table("t").unwrap();
            assert_eq!((table.version, table.layout.forms()), (form as u64, form));
            if turn == 0 {
                put(&home, &table, &mut rows, form);
            }
            let made: Vec<_> = (1..).zip(all.iter().map(|p| &p[..])).collect();
            assert_eq!(compare(&home, &table, length, &made), rows.len());
            let mut now = home.trans();
            now.begin(Isolation::Repeatable, false, usize::MAX);
            let mut both = vec![(&mut now, &rows, true)];
            if turn == 0 {
                both.push((&mut view, &before, false));
            }
            for (trans, expected, new) in both {
                for want in if new { &[Want::PLAIN, EXCLUSIVE][..] } else { &[Want::PLAIN] } {
                    let mut out = vec![0; length];
                    for (id, row) in expected {
                        let key = key(&table, *id);
                        assert!(trans.get(9, &table, &key, want, &mut out).unwrap());
                        assert_eq!(Full::read(&out, form), *row, "form {form}");
                    }
                    for index in 0..table.indexes.len() {
                        // A view from before an index does not read by it.
                        if !new && !table.whole_in(0, index) {
                            continue;
                        }
                        let mut by = cursor(&table);
                        by.seek(index, &table.indexes[index].prefix, None, 0, *want);
                        let mut found = BTreeMap::new();
                        while by.next(trans, Some(&mut out)).unwrap().is_some() {
                            let row = Full::read(&out, form);
                            found.insert(row.row.id, row);
                        }
                        assert!(found == *expected, "form {form}, index {index}");
                    }
                }
                trans.rollback();
            }
            home.again(turn < 2);
        }
        table = home.store.table("t").unwrap();
        before = rows.clone();
        view = home.trans();
        view.begin(Isolation::Repeatable, false, usize::MAX);
        view.take_view().unwrap();
    }
    assert_eq!(rows.len(), 700);
    // What is none of its rows, and a key that is not in them.
    let length = Full::LENGTHS[2];
    let begin = |recast, parts| Alter::begin(&home.store, &table, recast, length, parts).err();
    assert!(begin(Some(Full::recast(1)), Vec::new()).unwrap().contains("cannot be made into"));
    let out = Part { at: length as u32 - 1, width: 2, signed: false };
    assert!(begin(None, vec![vec![out]]).unwrap().contains("not in the row"));
}

/// A view from before a new index has a part of it, and says so. By the other
/// ways the table is read on.
#[test]
fn a_view_from_before_an_index_does_not_read_by_it() {
    let home = Home::new("older");
    let table = home.small("t");
    fill(&home, &table, 0..500);
    let mut before = home.trans();
    before.begin(Isolation::Repeatable, false, usize::MAX);
    before.take_view().unwrap();
    let mut alter = Alter::begin(&home.store, &table, None, IMAGE, vec![vec![PAY]]).unwrap();
    assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
    alter.enter("t", &[Source::Old(0), Source::Old(1), Source::New(0)], Some(77)).unwrap();
    let now = home.store.table("t").unwrap();
    assert_eq!((now.next(), table.next()), (77, 77));
    let mut after = home.trans();
    after.begin(Isolation::Repeatable, false, usize::MAX);
    for (trans, old) in [(&mut before, true), (&mut after, false)] {
        for index in 0..3 {
            let mut by = cursor(&now);
            by.seek(index, &now.indexes[index].prefix, None, 0, Want::PLAIN);
            let mut n = 0;
            let end = loop {
                match by.next(trans, None) {
                    Ok(Some(_)) => n += 1,
                    Ok(None) => break Ok(n),
                    Err(stop) => break Err(stop),
                }
            };
            let expected = if old && index == 2 { Err(Stop::NewTable) } else { Ok(500) };
            assert_eq!(end, expected, "index {index}, old view {old}");
        }
        trans.rollback();
    }
    // From here on whoever writes knows of it, and nobody writes to it for them.
    let row = Small { id: 1_000, k: 0, g: 0, pay: 1_000_000 };
    let mut key = now.indexes[2].prefix.clone();
    let at = key.len();
    key.extend(row.image()[7..].iter().rev());
    key[at] ^= 0x80;
    let runs = [&row.run(&now, 1)[..], &key].concat();
    after.begin(Isolation::Repeatable, false, usize::MAX);
    after.insert(&now, &row.key(&now), &row.image(), &runs, Mode::Shared, LONG).unwrap();
    after.commit().unwrap();
    assert_eq!(compare(&home, &now, IMAGE, &[(2, &[PAY])]), 501);
    let all = home.dump();
    let records = all.iter().find(|(k, _)| *k == key).map(|(_, records)| records.len());
    assert_eq!(records, Some(1));
}

/// An ALTER is one of the table that is there, and has every index once.
#[test]
fn what_makes_no_table_is_refused() {
    let home = Home::new("refused");
    let table = home.small("t");
    fill(&home, &table, 0..10);
    let failed = |r: Result<(), Refusal>, what: &str| {
        let Err(Refusal::Failed(why)) = r else { panic!("{what}: {r:?}") };
        assert!(why.contains(what), "{why}");
    };
    let begin = |fresh| Alter::begin(&home.store, &table, None, IMAGE, fresh).unwrap();
    let mut alter = begin(vec![vec![K]]);
    failed(alter.enter("t", &[Source::Old(0), Source::New(0)], None), "not filled");
    assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
    for (indexes, what) in [
        (&[Source::Old(1), Source::New(0)][..], "primary key"),
        (&[Source::Old(0), Source::Old(1)], "left out"),
        (&[Source::Old(0), Source::New(0), Source::New(0)], "twice"),
        (&[Source::Old(0), Source::New(1)], "not there"),
        (&[], "primary key"),
    ] {
        failed(alter.enter("t", indexes, None), what);
    }
    assert_eq!(alter.enter("u", &[Source::Old(0), Source::New(0)], None), Err(Refusal::Absent));
    // A transaction that is prepared has nothing for the new index.
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    Small { id: 99, k: 1, g: 1, pay: 1 }.insert(&mut trans, &table, LONG).unwrap();
    trans.prepare(b"x", true).unwrap();
    failed(alter.enter("t", &[Source::Old(0), Source::New(0)], None), "prepared");
    drop(trans);
    home.store.decide_alone(b"x", true).unwrap().unwrap();
    alter.enter("t", &[Source::Old(0), Source::New(0)], None).unwrap();
    let now = home.store.table("t").unwrap();
    assert_eq!(compare(&home, &now, IMAGE, &[(1, &[K])]), 11);
    let mut alter = begin(Vec::new());
    failed(alter.enter("t", &[Source::Old(0)], None), "another by now");
}

/// A commit that was answered and that a failing sync has lost is made once more,
/// under a later number. Its rows are of the old form all the same.
#[test]
fn a_commit_made_again_has_rows_of_its_time() {
    type Fault = fn(&mut Db);
    let faults: [Fault; 2] = [|db| db.fail_next_wal_sync(), |db| db.fail_next_wal_write(0)];
    for (turn, fault) in faults.into_iter().enumerate() {
        let mut home = Home::new("made-again");
        let table = home.small("t");
        fill(&home, &table, 0..50);
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        let row = Small { id: 77, k: 1, g: 2, pay: 3 };
        row.insert(&mut trans, &table, LONG).unwrap();
        trans.prepare(b"x", false).unwrap();
        trans.commit_in_order();
        // Not synced.
        trans.commit().unwrap();
        let answered = home.store.committed();
        home.store.fault(fault);
        let recast = Some(Full::recast(1));
        let mut alter =
            Alter::begin(&home.store, &table, recast, Full::LENGTHS[1], Vec::new()).unwrap();
        alter.enter("t", &[Source::Old(0), Source::Old(1), Source::Old(2)], None).unwrap();
        assert_eq!(home.store.reopened(), u64::from(turn == 0));
        for crash in [None, Some(true)] {
            if let Some(crash) = crash {
                home.again(crash);
            }
            let table = home.store.table("t").unwrap();
            let mut out = [0; IMAGE + 2];
            let mut trans = home.trans();
            trans.begin(Isolation::Repeatable, false, usize::MAX);
            assert!(trans.get(1, &table, &row.key(&table), &Want::PLAIN, &mut out).unwrap());
            assert_eq!((Small::read(&out[..IMAGE]), &out[IMAGE..]), (row, &[7, 1][..]));
            assert_eq!(compare(&home, &table, IMAGE + 2, &[]), 51);
            let numbers = home.dump().into_iter().filter_map(|(k, v)| {
                k.starts_with(&table.primary().prefix).then(|| number_of(&v[0]).unwrap())
            });
            assert_eq!(numbers.max().unwrap() > answered, turn == 0, "made again");
        }
    }
}

/// Each row is read once, whatever page it is on, and of a new index is known at once
/// what a count would say.
#[test]
fn an_index_is_known_when_it_is_filled() {
    const ROWS: u32 = 5_000;
    let home = Home::new("filled-known");
    let table = home.small("t");
    fill(&home, &table, 0..ROWS);
    let fresh = vec![vec![K], vec![G], vec![G, K]];
    let alter = Alter::begin(&home.store, &table, None, IMAGE, fresh).unwrap();
    assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
    let all = home.dump();
    for one in &alter.build.as_ref().unwrap().fresh {
        let (mut keys, mut rows) = (0, 0);
        for (_, values) in all.iter().filter(|(key, _)| key.starts_with(&one.index.prefix)) {
            assert_eq!((values.len(), values[0][0], values[0].len() % 4), (1, crate::run::ROWS, 1));
            let mut names: Vec<&[u8]> = values[0][1..].chunks(4).collect();
            let long = names.len();
            names.dedup();
            assert_eq!(names.len(), long);
            (keys, rows) = (keys + 1, rows + long);
        }
        assert_eq!((rows, one.index.stats.rows()), (ROWS as usize, ROWS.into()));
        let run = f64::from(ROWS) / f64::from(keys);
        assert_eq!(one.index.stats.runs(false).last(), Some(&run));
    }
}

/// Of an index that an ALTER drops nothing is left: neither where it is deleted at
/// once, nor where the server dies before that.
#[test]
fn an_index_that_is_dropped_leaves_nothing() {
    for crash in [false, true] {
        let mut home = Home::new("dropped-index");
        let table = home.small("t");
        fill(&home, &table, 0..500);
        home.store.save_counts(true).unwrap();
        if crash {
            // Nobody deletes it in this life.
            home.store.stop_threads();
        }
        let mut alter = Alter::begin(&home.store, &table, None, IMAGE, Vec::new()).unwrap();
        alter.enter("t", &[Source::Old(0), Source::Old(2)], None).unwrap();
        assert!(!crash || strays(&home).len() > 10, "nothing was there: this shows nothing");
        if crash {
            home.again(true);
        }
        purged(&home);
        assert_eq!(strays(&home), NONE, "{crash}");
        let now = home.store.table("t").unwrap();
        assert_eq!(now.indexes, [table.indexes[0].clone(), table.indexes[2].clone()]);
        assert_eq!(compare(&home, &now, IMAGE, &[(1, &[Part { signed: false, ..G }])]), 500);
    }
}

/// The next value that an ALTER gives, and what it has counted of a new index, are in
/// its own commit. What others put while the index was filled is still to be counted.
#[test]
fn what_an_alter_says_lasts() {
    let mut home = Home::new("alter-lasts");
    let table = home.small("t");
    fill(&home, &table, 0..3_000);
    // Nobody else counts, or saves what was counted.
    home.store.stop_threads();
    let mut alter = Alter::begin(&home.store, &table, None, IMAGE, vec![vec![G]]).unwrap();
    assert!(alter.fill(&std::env::temp_dir(), never).unwrap());
    fill(&home, &table, 3_000..5_000);
    alter.enter("t", &[Source::Old(0), Source::New(0)], Some(9_000)).unwrap();
    let now = home.store.table("t").unwrap();
    let index = &now.indexes[1];
    assert_eq!((index.stats.rows(), now.rows()), (3_000, 5_000));
    assert!(index.stats.due(false).is_some());
    let saved = home.dump().into_iter().any(|(key, _)| key == dict::counts_key(index.id));
    assert!(saved);
    home.again(true);
    let now = home.store.table("t").unwrap();
    assert_eq!((now.next(), now.rows()), (9_000, 5_000));
}
