use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::locks::{Client, Mode};
use crate::store::Store;
use crate::testing::*;
use crate::trans::Isolation;
use std::time::Duration;

const NOW: Duration = Duration::ZERO;

fn filled(home: &Home, n: u32, of: impl Fn(u32) -> Small) -> Arc<Table> {
    let table = home.small("t");
    let mut trans = begun(home);
    for id in 0..n {
        of(id).insert(&mut trans, &table, NOW).unwrap();
    }
    trans.commit().unwrap();
    table
}

fn begun(home: &Home) -> Trans {
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    trans
}

fn walk(cursor: &mut Cursor, trans: &mut Trans) -> Vec<u32> {
    let mut all = Vec::new();
    while let Some(found) = cursor.next(trans, None).unwrap() {
        all.push(u32::from_be_bytes(found.name.try_into().unwrap()));
    }
    all
}

/// Of a table larger than any page, with own rows at the pages' borders, put
/// and deleted while the walk is on.
#[test]
fn pages_meet_without_a_gap() {
    const N: u32 = 3_000;
    let home = Home::new("pages");
    let table = filled(&home, N, |id| Small { id: id * 2, k: (id / 40) as u16, g: 0, pay: id });
    let borders = [8u32, 8 + 32, 8 + 32 + 128, 8 + 32 + 128 + 256, 8 + 32 + 128 + 512];
    for known in [0, 1, 7, 8, 100, 5_000, 1 << 40] {
        let mut trans = begun(&home);
        let mut expected: Vec<u32> = (0..N).map(|id| id * 2).collect();
        for border in borders {
            // The last of a page goes, and there are new ones on both sides.
            let row = Small { id: (border - 1) * 2, k: ((border - 1) / 40) as u16, g: 0, pay: 0 };
            let want = Want { lock: Some(Mode::Exclusive), ..Want::PLAIN };
            let mut out = [0; IMAGE];
            assert!(trans.get(1, &table, &row.key(&table), &want, &mut out).unwrap());
            row.delete(&mut trans, &table).unwrap();
            expected.retain(|id| *id != row.id);
            for id in [row.id - 1, row.id + 1] {
                let row = Small { id, k: (border / 40) as u16, g: 1, pay: 0 };
                row.insert(&mut trans, &table, NOW).unwrap();
                expected.push(id);
            }
        }
        expected.sort();
        let mut cursor = cursor(&table);
        let from = table.primary().prefix.clone();
        // A promise that would be broken is not one.
        let known = if known >= 5_000 || known == 0 { known } else { u64::from(N) + known };
        cursor.seek(0, &from, None, known, Want::PLAIN);
        assert_eq!(walk(&mut cursor, &mut trans), expected, "known {known}");
        assert!(walk(&mut cursor, &mut trans).is_empty(), "the end stays the end");
        cursor.seek(1, &table.indexes[1].prefix, None, 0, Want::PLAIN);
        let mut by_index = walk(&mut cursor, &mut trans);
        assert_eq!(by_index.len(), expected.len());
        by_index.sort();
        assert_eq!(by_index, expected);
        // Rows this transaction deletes ahead of the walk are not met, though
        // the page was read with them.
        cursor.seek(1, &table.indexes[1].prefix, None, 0, Want::PLAIN);
        let mut out = [0; IMAGE];
        cursor.next(&mut trans, Some(&mut out)).unwrap().unwrap();
        let first = Small::read(&out);
        let next = Small { id: first.id + 2, k: first.k, g: 0, pay: first.pay + 1 };
        let want = Want { lock: Some(Mode::Exclusive), ..Want::PLAIN };
        assert!(trans.get(1, &table, &next.key(&table), &want, &mut out).unwrap());
        next.delete(&mut trans, &table).unwrap();
        cursor.next(&mut trans, Some(&mut out)).unwrap().unwrap();
        assert_eq!(Small::read(&out).id, first.id + 4);
        trans.rollback();
    }
}

#[test]
fn the_middle_of_two_keys() {
    assert_eq!(between(&[0, 0], &[0, 4]), Some(vec![0, 2]));
    assert_eq!(between(&[0, 255], &[1, 1]), Some(vec![1, 0]));
    assert_eq!(between(&[255, 0], &[255, 255]), Some(vec![255, 127]));
    assert_eq!(between(&[5, 5], &[5, 6]), None);
    assert_eq!(between(&[5, 5], &[5, 5]), None);
    let mut dice = Dice::new(3);
    for _ in 0..2_000 {
        let (a, b) = (dice.roll(1 << 40), dice.roll(1 << 40));
        let (a, b) = (a.min(b), a.max(b));
        let middle = between(&a.to_be_bytes(), &b.to_be_bytes());
        let middle = middle.map(|m| u64::from_be_bytes(m.try_into().unwrap()));
        assert_eq!(middle, (b - a > 1).then_some((a + b) / 2));
    }
}

/// A page that is full may be the last all the same, where the caller knows how
/// many keys there are at most: then there is no look for another.
#[test]
fn a_page_is_the_last_where_no_key_is_left() {
    for (known, walked, met, on) in [
        (0, Some(8), 8, true),
        (0, Some(7), 7, false),
        (0, None, 7, false),
        (9, Some(9), 9, false),
        (9_000, Some(4_096), 4_096, true),
        (9_000, Some(4_095), 4_095, false),
        (9_000, None, 4_095, false),
    ] {
        let mut pace = Pace { ask: 1, left: None, room: 0, dense: true };
        pace.start(known);
        assert_eq!(pace.more(met, walked), on, "{known}, {walked:?} read");
        assert_eq!(pace.left, (known > 0).then(|| known - met as u64));
    }
}

/// A range whose length is known is read in one piece, by the rows and by an
/// index. Where it turned out to be mostly gaps the next one is read with care,
/// until one is full again.
#[test]
fn a_known_range_is_one_page() {
    let home = Home::new("one-page");
    // Rows 0 to 999, and behind them one in ten.
    let id_of = |n: u32| if n < 1_000 { n } else { 1_000 + (n - 1_000) * 10 };
    let table = filled(&home, 2_000, |n| Small { id: id_of(n), k: id_of(n) as u16, g: 0, pay: n });
    let mut trans = begun(&home);
    let key = |index: usize, id: u32| {
        let row = Small { id, k: id as u16, g: 0, pay: 0 };
        match index {
            0 => row.key(&table),
            _ => row.run(&table, 1),
        }
    };
    for index in [0, 1] {
        let mut cursor = cursor(&table);
        let mut range = |low: u32, high: u32| {
            let (from, to) = (key(index, low), key(index, high));
            cursor.seek(index, &from, Some(&to), u64::from(high - low), Want::PLAIN);
            cursor.next(&mut trans, None).unwrap().unwrap();
            let page = cursor.entries.len();
            assert!(cursor.pace.ask <= (high - low) as usize, "{} asked for", cursor.pace.ask);
            (page, 1 + walk(&mut cursor, &mut trans).len())
        };
        assert_eq!(range(100, 200), (100, 100));
        assert_eq!(range(100, 700), (600, 600));
        // Over the edge, more than half there: nothing learned.
        assert_eq!(range(900, 1_050), (105, 105));
        assert_eq!(range(300, 400), (100, 100));
        // Gaps: read whole once, and then no more.
        assert_eq!(range(2_000, 3_000), (100, 100));
        assert_eq!(range(3_000, 4_000), (8, 100));
        // One key tells nothing.
        assert_eq!(range(500, 501), (1, 1));
        assert_eq!(range(3_000, 4_000), (8, 100));
        // Full again.
        assert_eq!(range(100, 200), (8, 100));
        assert_eq!(range(100, 200), (100, 100));
    }
    trans.rollback();
}

/// Indexes of other widths before and behind, whose keys a search must not
/// take for its own.
#[test]
fn the_last_entry_is_the_indexs_own() {
    let home = Home::new("last");
    let low = filled(&home, 5, |id| Small { id, k: u16::MAX, g: u8::MAX, pay: 0 });
    home.store.create("u", &WIDTHS, 1, false).unwrap();
    let high = home.store.table("u").unwrap();
    let mut trans = begun(&home);
    let mut out = [0; IMAGE];
    let mut last = |trans: &mut Trans, table: &Arc<Table>, index: usize| {
        let from = table.indexes[index].prefix.clone();
        let mut cursor = cursor(table);
        let found = cursor.last(trans, index, &from, None, Want::PLAIN, Some(&mut out)).unwrap();
        found.is_some().then(|| Small::read(&out).id)
    };
    for index in 0..3 {
        assert_eq!(last(&mut trans, &low, index), Some(4));
        assert_eq!(last(&mut trans, &high, index), None);
    }
    // Its own, not committed.
    Small { id: 0, k: 0, g: 0, pay: 0 }.insert(&mut trans, &high, NOW).unwrap();
    for index in 0..3 {
        assert_eq!(last(&mut trans, &high, index), Some(0));
        assert_eq!(last(&mut trans, &low, index), Some(4));
    }
    trans.commit().unwrap();
    // The greatest keys there are.
    let mut trans = begun(&home);
    let end = Small { id: u32::MAX, k: u16::MAX, g: u8::MAX, pay: 0 };
    end.insert(&mut trans, &high, NOW).unwrap();
    trans.commit().unwrap();
    trans.begin(Isolation::Committed, false, usize::MAX);
    for index in 0..3 {
        assert_eq!(last(&mut trans, &high, index), Some(u32::MAX));
    }
}

/// The last entry behind many that the transaction has deleted, and not once the
/// client is told to stop.
#[test]
fn the_last_entry_behind_many_deleted() {
    struct Told(Arc<AtomicUsize>);
    impl Client for Told {
        fn killed(&self) -> bool {
            self.0.fetch_sub(1, Ordering::Relaxed) == 1
        }
    }
    const N: u32 = 6_000;
    let home = Home::new("last-deleted");
    let table = filled(&home, N, |id| Small { id, k: (id / 3) as u16, g: 0, pay: 0 });
    let looks = Arc::new(AtomicUsize::new(usize::MAX));
    let mut trans = Trans::new(home.store.clone(), Box::new(Told(looks.clone())));
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    let mut scan = cursor(&table);
    let want = Want { lock: Some(Mode::Exclusive), ..Want::PLAIN };
    let from = |index: usize| table.indexes[index].prefix.clone();
    let mut out = [0; IMAGE];
    scan.seek(0, &key(&table, 10), None, 0, want);
    while scan.next(&mut trans, Some(&mut out)).unwrap().is_some() {
        // One of its own is left, far down, for the walk over its changes.
        let row = Small::read(&out);
        row.delete(&mut trans, &table).unwrap();
    }
    Small { id: 12, k: 4, g: 0, pay: 0 }.insert(&mut trans, &table, NOW).unwrap();
    for index in 0..2 {
        looks.store(usize::MAX, Ordering::Relaxed);
        let found = scan.last(&mut trans, index, &from(index), None, Want::PLAIN, Some(&mut out));
        assert!(found.unwrap().is_some());
        assert_eq!(Small::read(&out).id, 12);
        let looked = usize::MAX - looks.load(Ordering::Relaxed);
        assert!(looked > 1_000, "{looked}");
        looks.store(500, Ordering::Relaxed);
        let found = scan.last(&mut trans, index, &from(index), None, Want::PLAIN, None);
        assert!(matches!(found, Err(Stop::Killed)));
    }
}

/// A statement locks rows, and takes its view only as it reads another table
/// for the first of them. What changed before that is no conflict, though the
/// page is older; what changes after it is one.
#[test]
fn a_page_from_before_the_view() {
    for (index, late) in [(0, false), (0, true), (1, false), (1, true)] {
        let home = Home::new("before-the-view");
        let row = |id: u32, pay: u32| Small { id, k: id as u16, g: 0, pay };
        let table = filled(&home, 5, |id| row(id, 0));
        let change = |id: u32| {
            let mut trans = begun(&home);
            let want = Want { lock: Some(Mode::Exclusive), ..Want::PLAIN };
            let mut out = [0; IMAGE];
            assert!(trans.get(1, &table, &key(&table, id), &want, &mut out).unwrap());
            Small::read(&out).update(&row(id, 7), &mut trans, &table, NOW).unwrap();
            trans.commit().unwrap();
        };
        let mut trans = begun(&home);
        let mut scan = cursor(&table);
        let want = Want { lock: Some(Mode::Exclusive), ..Want::PLAIN };
        scan.seek(index, &table.indexes[index].prefix, None, 0, want);
        let mut out = [0; IMAGE];
        assert!(scan.next(&mut trans, Some(&mut out)).unwrap().is_some());
        change(2);
        trans.take_view().unwrap();
        if late {
            change(3);
        }
        let mut pays = vec![Small::read(&out).pay];
        let end = loop {
            match scan.next(&mut trans, Some(&mut out)) {
                Ok(Some(_)) => pays.push(Small::read(&out).pay),
                Ok(None) => break None,
                Err(stop) => break Some(stop),
            }
        };
        if late {
            assert_eq!((pays, end), (vec![0, 0, 7], Some(Stop::Changed)));
        } else {
            assert_eq!((pays, end), (vec![0, 0, 7, 0, 0], None));
        }
    }
}

/// Rows of a page that others delete, or move out of the range, before the scan
/// comes to them: it passes over them, and does not keep them locked.
#[test]
fn what_is_gone_from_a_page_is_not_kept_locked() {
    for index in [0, 1] {
        let home = Home::new("gone");
        let row = |id: u32, k: u16| Small { id, k, g: 0, pay: 0 };
        let table = filled(&home, 6, |id| row(id, id as u16));
        let mut trans = begun(&home);
        let mut scan = cursor(&table);
        let want = Want { lock: Some(Mode::Exclusive), ..Want::PLAIN };
        let to = [&table.indexes[index].prefix[..], &row(0, 50).run(&table, 1)[1..]].concat();
        let to = (index == 1).then_some(&to[..]);
        scan.seek(index, &table.indexes[index].prefix, to, 0, want);
        assert!(scan.next(&mut trans, None).unwrap().is_some());
        let mut other = begun(&home);
        let mut out = [0; IMAGE];
        for id in [2, 4] {
            assert!(other.get(1, &table, &key(&table, id), &want, &mut out).unwrap());
        }
        row(2, 2).delete(&mut other, &table).unwrap();
        row(4, 4).update(&row(4, 99), &mut other, &table, NOW).unwrap();
        other.commit().unwrap();
        let rest = walk(&mut scan, &mut trans);
        assert_eq!(rest, if index == 0 { vec![1, 3, 4, 5] } else { vec![1, 3, 5] });
        assert_eq!(trans.locks(), 1 + rest.len(), "index {index}");
    }
}

/// What a store that is damaged has: CHECK TABLE says so, and says where.
#[test]
fn a_check_finds_what_is_wrong() {
    type Harm = fn(&Table) -> (Vec<u8>, Option<Vec<u8>>);
    let harms: [(&str, Harm); 7] = [
        ("cut short", |t| (key(t, 7), Some(vec![1, 2, 3]))),
        ("bytes long and not", |t| (key(t, 7), Some(vec![1; 30]))),
        ("is the row of", |t| (key(t, 7), Some([&small(8).image()[..], &[0; 6]].concat()))),
        ("without its row", |t| (key(t, 7), None)),
        ("has 49 entries for 50 rows", |t| {
            let names: Vec<u8> = (0..50u32)
                .filter(|id| id % 5 == 2 && *id != 7)
                .flat_map(|id| id.to_be_bytes())
                .collect();
            (small(7).run(t, 1), Some([&[3][..], &names].concat()))
        }),
        ("what is no entry", |t| (small(7).run(t, 1), Some(vec![9, 9]))),
        ("what is no entry", |t| (t.indexes[1].prefix.clone(), Some(vec![1, 0, 0, 0, 7]))),
    ];
    fn small(id: u32) -> Small {
        Small { id, k: (id % 5) as u16, g: 0, pay: id }
    }
    for (what, harm) in harms {
        let mut home = Home::new("check");
        let table = filled(&home, 50, small);
        let mut trans = begun(&home);
        assert_eq!(check(&mut trans, &table), Ok(None));
        drop(trans);
        home.store.close().unwrap();
        let mut db = supdb::Db::open(&home.dir, options()).unwrap();
        match harm(&table) {
            (key, Some(value)) => db.put(&key, &value),
            (key, None) => db.delete(&key),
        }
        db.commit().unwrap();
        db.close().unwrap();
        home.store = Store::open(&home.dir, options(), home.told.clone()).unwrap();
        let table = home.store.table("t").unwrap();
        let mut trans = begun(&home);
        let said = check(&mut trans, &table).unwrap().unwrap_or_default();
        assert!(said.contains(what), "{what}: {said}");
    }
}
