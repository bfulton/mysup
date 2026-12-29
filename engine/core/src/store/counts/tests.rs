use super::super::tests::{fill, purged};
use super::*;
use crate::testing::{key, Dice, Home, Small, ENDS, IMAGE};
use crate::trans::{Isolation, Trans, Want};

const LONG: Duration = Duration::from_secs(20);

/// Wait until what is said of a table's indexes is what `like` wants.
fn wait(table: &Table, like: impl Fn(&[Index]) -> bool) {
    let began = Instant::now();
    while !like(&table.indexes) {
        let said: Vec<_> =
            table.indexes.iter().map(|i| (i.stats.rows(), i.stats.runs(false))).collect();
        assert!(began.elapsed() < LONG, "{said:?} of {}", table.rows());
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn near(said: f64, real: f64) -> bool {
    (said - real).abs() <= real / 4.0
}

/// One value of `k` for ten rows, and two of `g`: see `fill`.
fn known(rows: u64) -> impl Fn(&[Index]) -> bool {
    move |all| {
        all.iter().all(|index| index.stats.rows().abs_diff(rows) <= 16 + rows / 10)
            && all[0].stats.runs(true) == [1.0]
            && near(all[1].stats.runs(false)[0], rows as f64 / 10.0)
            && near(all[2].stats.runs(false)[0], rows as f64 / 2.0)
    }
}

#[test]
fn it_is_known_how_long_rows_are() {
    let home = Home::new("known-rows");
    let t = home.small("t");
    assert_eq!(t.row_bytes(), 0.0);
    fill(&home, &t, 0..3_000);
    let began = Instant::now();
    while t.row_bytes() == 0.0 {
        assert!(began.elapsed() < LONG);
        std::thread::sleep(Duration::from_millis(1));
    }
    let (mut rows, mut bytes) = (0, 0);
    let (from, to) = (&t.primary().prefix, past(&t.primary().prefix).unwrap());
    let handle = Handle::default();
    let db = home.store.handle(&handle).unwrap();
    rows +=
        db.scan_range(from, &to, usize::MAX, |key, row| bytes += key.len() + row.len()).unwrap();
    drop(db);
    assert!(near(t.row_bytes(), bytes as f64 / rows as f64), "{} {bytes} {rows}", t.row_bytes());
}

fn begin(trans: &mut Trans) {
    trans.begin(Isolation::Repeatable, false, usize::MAX);
}

#[test]
fn an_index_is_known_by_its_keys_and_its_rows() {
    let mut home = Home::new("known");
    let t = home.small("t");
    fill(&home, &t, 0..9_000);
    wait(&t, known(9_000));
    // Rows that left their runs, and runs that lost all of theirs.
    let mut trans = home.trans();
    begin(&mut trans);
    let mut out = [0; IMAGE];
    let want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };
    for id in (0..9_000).filter(|id| id % 10 == 3 || id % 10 == 5) {
        assert!(trans.get(1, &t, &key(&t, id), &want, &mut out).unwrap());
        let row = Small::read(&out);
        if id % 10 == 3 {
            row.delete(&mut trans, &t).unwrap();
        } else {
            row.update(&Small { k: 700 + (id % 4) as u16, ..row }, &mut trans, &t, LONG).unwrap();
        }
    }
    trans.commit().unwrap();
    wait(&t, known(8_100));
    assert_eq!(home.store.count(&t, || true), Ok(false), "told to stop");
    assert_eq!(home.store.count(&t, || false), Ok(true));
    let expected = [vec![1.0], vec![810.0], vec![4_050.0]];
    let said = |t: &Table| [0, 1, 2].map(|i| t.indexes[i].stats.runs(i == 0));
    assert_eq!(said(&t), expected);
    for crash in [true, false] {
        home.again(crash);
        assert_eq!(said(&home.store.table("t").unwrap()), expected);
    }
    // In another order nothing is told of what goes with a rollback.
    let t = home.store.table("t").unwrap();
    let mut trans = home.trans();
    begin(&mut trans);
    Small { id: 90_000, k: 4_000, g: 7, pay: 1 }.insert(&mut trans, &t, LONG).unwrap();
    trans.rollback();
    assert_eq!(said(&t), expected);
}

/// The process dies with nothing saved, and what an older engine saved is of no use.
#[test]
fn what_is_not_known_is_counted_at_the_start() {
    let mut home = Home::new("unknown");
    let t = home.small("t");
    fill(&home, &t, 0..5_000);
    let forget = |id: u32, value: &[u8]| Write::Put(dict::counts_key(id), value.to_vec());
    for value in [&[0; 48][..], &[]] {
        // The thread that saves them is not to come after.
        home.store.stop_threads();
        let ids = home.store.table("t").unwrap().ids().collect::<Vec<_>>();
        home.store.write(ids.iter().map(|id| forget(*id, value)).collect()).unwrap();
        home.again(true);
        wait(&home.store.table("t").unwrap(), known(5_000));
    }
}

/// Prepared transactions are told of when they are decided, whoever does it.
#[test]
fn a_decision_is_told() {
    let mut home = Home::new("decided");
    let t = home.small("t");
    let rows = |t: &Table| [0, 1, 2].map(|i| t.indexes[i].stats.rows());
    let mut trans = home.trans();
    for (n, commit) in [(1, true), (1, false)] {
        begin(&mut trans);
        let row = Small { id: 10 + u32::from(commit), k: 1, g: 1, pay: 1 };
        row.insert(&mut trans, &t, LONG).unwrap();
        trans.prepare(b"x", false).unwrap();
        assert_eq!(rows(&t), [u64::from(!commit); 3]);
        if commit {
            trans.commit().unwrap();
        } else {
            trans.rollback();
        }
        assert_eq!(rows(&t), [n; 3]);
    }
    begin(&mut trans);
    Small { id: 20, k: 1, g: 1, pay: 1 }.insert(&mut trans, &t, LONG).unwrap();
    trans.prepare(b"y", true).unwrap();
    drop(trans);
    home.store.save_counts(true).unwrap();
    home.again(true);
    let t = home.store.table("t").unwrap();
    home.store.decide_alone(b"y", true).unwrap().unwrap();
    assert_eq!(rows(&t), [2; 3]);
}

/// A dropped index leaves nothing of what was known of it.
#[test]
fn nothing_is_left_of_a_dropped_one() {
    let home = Home::new("left");
    let t = home.small("t");
    fill(&home, &t, 0..500);
    home.store.save_counts(true).unwrap();
    let saved = || home.dump().iter().filter(|(k, _)| k.starts_with(b"\0c")).count();
    assert_eq!(saved(), 3);
    home.store.create("t", &ENDS, 1, true).unwrap();
    home.store.save_counts(true).unwrap();
    assert_eq!(saved(), 0, "the new one has no rows");
    fill(&home, &home.store.table("t").unwrap(), 0..500);
    home.store.save_counts(true).unwrap();
    assert_eq!(saved(), 3);
    home.store.drop_table("t").unwrap();
    // Somebody has it still.
    home.store.count(&t, || false).unwrap();
    assert_eq!(saved(), 0);
    purged(&home);
}

/// How many rows a range has: right where they are few, and about right where many.
#[test]
fn ranges_are_estimated() {
    let home = Home::new("ranges");
    let t = home.small("t");
    let mut dice = Dice::new(11);
    let mut trans = home.trans();
    begin(&mut trans);
    let mut rows: Vec<Small> = Vec::new();
    for i in 0..20_000 {
        // Dense at first, then with gaps.
        let id = if i < 10_000 { i } else { 10_000 + (i - 10_000) * 900 };
        let k = if dice.one_in(4) { 77 } else { (dice.roll(200) * dice.roll(300)) as u16 };
        rows.push(Small { id, k, g: dice.roll(3) as u8, pay: 0 });
        rows.last().unwrap().insert(&mut trans, &t, LONG).unwrap();
    }
    trans.commit().unwrap();
    wait(&t, |all| all.iter().all(|i| i.stats.rows() == 20_000 && i.stats.due(false).is_none()));
    begin(&mut trans);
    let mut exact = 0;
    let turns = 6_000;
    for turn in 0..turns {
        let at = dice.roll(3) as usize;
        let mut ends = [0; 2].map(|_| {
            let id = match dice.roll(3) {
                0 => dice.roll(12_000),
                1 => 10_000 + dice.roll(9_200_000),
                _ => 1_000 + dice.roll(40),
            } as u32;
            let k = if dice.one_in(3) { 70 + dice.roll(20) } else { dice.roll(60_100) } as u16;
            Small { id, k, g: dice.roll(4) as u8, pay: 0 }.at(&t, at)
        });
        ends.sort();
        let [from, to] = &ends;
        let to = (!dice.one_in(20)).then_some(&to[..]);
        let within = |row: &&Small| {
            let key = row.at(&t, at);
            key >= *from && to.is_none_or(|to| key[..] < *to)
        };
        let real = rows.iter().filter(within).count() as u64;
        let said = trans.estimate(&t, at, from, to).unwrap();
        exact += u64::from(said == real.max(1));
        let step = 20_000 / 128 + 1;
        // Of few keys all are looked at.
        let off = if at == 0 && real < 64 { real / 2 + 1 } else { real / 4 + 2 * step };
        assert!(
            said >= 1 && said.abs_diff(real) <= off,
            "{turn}: {said} for {real}, {at} {ends:?}"
        );
    }
    assert!(exact > turns / 4, "{exact}");
    // With what the transaction itself has done, and nobody else sees.
    let one = |id: u32| (key(&t, id), key(&t, id + 1));
    let (from, to) = (key(&t, 9_300_000), key(&t, 9_300_100));
    assert_eq!(trans.estimate(&t, 0, &from, Some(&to)), Ok(1));
    for i in 0..30 {
        Small { id: 9_300_000 + i, k: 9, g: 9, pay: 0 }.insert(&mut trans, &t, LONG).unwrap();
    }
    assert_eq!(trans.estimate(&t, 0, &from, Some(&to)), Ok(31));
    // Nor does anybody see what it has deleted.
    let (from, to) = (key(&t, 2_000), key(&t, 2_040));
    assert_eq!(trans.estimate(&t, 0, &from, Some(&to)), Ok(40));
    let want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };
    for row in &rows[2_010..2_025] {
        assert!(trans.get(1, &t, &key(&t, row.id), &want, &mut [0; IMAGE]).unwrap());
        row.delete(&mut trans, &t).unwrap();
    }
    assert_eq!(trans.estimate(&t, 0, &from, Some(&to)), Ok(25));
    let (from, to) = one(5);
    assert_eq!(trans.estimate(&t, 0, &from, Some(&to)), Ok(1));
    assert_eq!(trans.estimate(&t, 0, &to, Some(&from)), Ok(1), "nothing");
}

/// A commit tells every index the rows it has more, or fewer, and no others. A large
/// one says before that it does.
#[test]
fn a_commit_tells_what_it_did() {
    let home = Home::new("tells");
    let t = home.small("t");
    // Nobody counts.
    home.store.stop_threads();
    let said =
        |t: &Table| [0, 1, 2].map(|i| (t.indexes[i].stats.rows(), t.indexes[i].stats.told()));
    fill(&home, &t, 0..500);
    assert_eq!(said(&t), [(500, (0, 0)); 3]);
    let mut trans = home.trans();
    begin(&mut trans);
    let mut out = [0; IMAGE];
    let want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };
    for id in 0..300 {
        assert!(trans.get(1, &t, &key(&t, id), &want, &mut out).unwrap());
        let row = Small::read(&out);
        match id % 3 {
            0 => row.delete(&mut trans, &t).unwrap(),
            1 => row.update(&Small { pay: 7, ..row }, &mut trans, &t, LONG).unwrap(),
            _ => row.update(&Small { k: 77, ..row }, &mut trans, &t, LONG).unwrap(),
        }
    }
    trans.commit().unwrap();
    assert_eq!(said(&t), [(400, (0, 0)); 3]);
    fill(&home, &t, 1_000..6_000);
    assert_eq!(said(&t), [(5_400, (0, 1)); 3]);
}

/// ANALYZE alone knows a table again of which nothing is known.
#[test]
fn a_count_is_whole_without_the_thread() {
    let mut home = Home::new("count-alone");
    let t = home.small("t");
    home.store.stop_threads();
    fill(&home, &t, 0..5_000);
    home.again(true);
    home.store.stop_threads();
    let t = home.store.table("t").unwrap();
    let rows = |t: &Table| [0, 1, 2].map(|i| t.indexes[i].stats.rows());
    assert_eq!((rows(&t), t.row_bytes()), ([0; 3], 0.0));
    assert_eq!(home.store.count(&t, || false), Ok(true));
    assert_eq!(rows(&t), [5_000; 3]);
    assert!(t.indexes[0].stats.due(true).is_none() && t.row_bytes() > 0.0);
    let runs = [1, 2].map(|i| t.indexes[i].stats.runs(false));
    assert_eq!(runs, [[500.0], [2_500.0]]);
}

/// Nobody looks at a range of which enough is known.
#[test]
fn an_estimate_looks_where_it_has_to() {
    // Of as many rows as each key has, for the keys from 1,000 on.
    let index = |keys: u32, rows: u64| {
        let index = Index::new(7, &[4]);
        let due = Due::all(u64::from(keys) * rows);
        let mut count = due.count(&index.ends);
        (1_000..1_000 + keys).for_each(|key| count.key(&key.to_be_bytes(), rows));
        index.stats.counted(due, count, true);
        index
    };
    let ask = |at: usize, index: &Index, from: u32, to: u32, look: Option<(usize, u64)>| {
        let (from, to) = (from.to_be_bytes(), to.to_be_bytes());
        let mut asked = false;
        let rows = 1_000_000;
        let got = estimate::<()>((at, index), &from, Some(&to), rows, |_| {
            asked = true;
            Ok(look.unwrap_or((0, 0)))
        });
        assert_eq!(asked, look.is_some(), "{at}: {from:?} to {to:?}");
        got.unwrap()
    };
    let (dense, long) = (index(100_000, 1), index(200, 5_000));
    // Nothing, and one key of a primary key.
    assert_eq!([ask(0, &dense, 1_500, 1_500, None), ask(1, &dense, 1_500, 1_400, None)], [1, 1]);
    assert_eq!(ask(0, &dense, 1_500, 1_501, None), 1);
    // Every key there can be is there.
    assert_eq!(ask(0, &dense, 1_500, 1_540, None), 40);
    // One key that has a part to itself.
    assert_eq!(ask(1, &long, 1_100, 1_101, None), 5_000);
    // Many parts.
    assert_eq!(ask(1, &dense, 11_000, 61_000, None), 50_000);
    // One key of many in a part, and an index of which nothing is known.
    assert_eq!(ask(1, &dense, 1_500, 1_501, Some((1, 9))), 9);
    let unknown = Index::new(8, &[4]);
    assert_eq!(ask(1, &unknown, 1_500, 9_000, Some((3, 11))), 11);
    assert_eq!(ask(1, &unknown, 1_500, 9_000, Some((64, 80))), 100_000);
}

/// What is known is saved now and then with nobody asking, where it has changed much.
#[test]
fn what_is_known_is_saved_by_itself() {
    let home = Home::new("saved-itself");
    let t = home.small("t");
    home.store.stop_threads();
    let saved = || home.dump().iter().filter(|(k, _)| k.starts_with(b"\0c")).count();
    let purge = Purge::default();
    fill(&home, &t, 0..500);
    assert!(home.store.recount_due(&purge, true, false));
    assert_eq!(saved(), 0);
    assert!(home.store.recount_due(&purge, false, true));
    assert_eq!(saved(), 3);
    let last = || home.store.committed();
    let was = last();
    fill(&home, &t, 500..505);
    assert!(home.store.recount_due(&purge, false, true));
    assert_eq!(last(), was + 1, "of so few nothing is saved");
}

/// How many rows one key has is looked up and right, with what the transaction did
/// itself, unless some key has so many that nobody should read them for that.
#[test]
fn the_rows_of_one_key_are_counted() {
    let home = Home::new("one-key");
    let t = home.small("t");
    fill(&home, &t, 0..3_000);
    let mut trans = home.trans();
    begin(&mut trans);
    let rows = |trans: &mut Trans, k: u16| {
        let [from, to] = [k, k + 1].map(|k| Small { id: 0, k, g: 0, pay: 0 }.at(&t, 1));
        trans.estimate(&t, 1, &from, Some(&to)).unwrap()
    };
    let there = home.rows(&t);
    let real = |k: u16| there.values().filter(|row| row.0.k == k).count().max(1) as u64;
    assert!(!t.indexes[1].stats.heavy());
    // The last byte of some is the largest there is.
    for k in 0..600 {
        assert_eq!(rows(&mut trans, k), real(k), "{k}");
    }
    for id in 10_000..10_005 {
        Small { id, k: 700, g: 0, pay: 0 }.insert(&mut trans, &t, LONG).unwrap();
    }
    assert_eq!(rows(&mut trans, 700), 5);
    for id in 20_000..20_000 + 2 * MANY as u32 {
        Small { id, k: 900, g: 0, pay: 0 }.insert(&mut trans, &t, LONG).unwrap();
    }
    trans.commit().unwrap();
    wait(&t, |all| all[1].stats.heavy());
    begin(&mut trans);
    let many = rows(&mut trans, 900);
    assert!(many.abs_diff(2 * MANY) < 200, "{many}");
    assert_eq!(rows(&mut trans, 700), 5);
}
