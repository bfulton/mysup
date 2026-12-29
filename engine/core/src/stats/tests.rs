use super::*;
use crate::testing::Dice;
use std::collections::BTreeMap;
use std::ops::Bound;

/// An index, and what is said of it. Its keys are of two columns, a byte and two.
struct Twin {
    one: bool,
    rows: BTreeMap<Vec<u8>, u64>,
    stats: Stats,
}

const ENDS: [u16; 2] = [1, 3];

fn key(a: u8, b: u16) -> Vec<u8> {
    [&[a][..], &b.to_be_bytes()].concat()
}

impl Twin {
    fn new(one: bool) -> Twin {
        Twin { one, rows: BTreeMap::new(), stats: Stats::default() }
    }

    fn all(&self) -> u64 {
        self.rows.values().sum()
    }

    /// Rows more, or fewer where there are any, told together.
    fn tell(&mut self, changes: &[(Vec<u8>, bool)]) {
        let mut told = Vec::new();
        for (key, more) in changes {
            let rows = self.rows.entry(key.clone()).or_default();
            let does = if *more { !self.one || *rows == 0 } else { *rows > 0 };
            if does {
                *rows = if *more { *rows + 1 } else { *rows - 1 };
                told.push((&key[..], *more));
            }
            if *rows == 0 {
                self.rows.remove(key);
            }
        }
        self.stats.tell(&ENDS, self.one, told.into_iter());
    }

    /// The rows that are due, some of them, and whether that is all.
    fn count(&self, due: &Due, most: u64) -> (Count<'static>, bool) {
        let from = due.from.clone().unwrap_or_default();
        let to = due.to.as_ref().map_or(Bound::Unbounded, Bound::Excluded);
        let mut count = due.count(&ENDS);
        let mut left = self.rows.range::<Vec<u8>, _>((Bound::Included(&from), to)).peekable();
        while count.rows() < most {
            let Some((key, rows)) = left.next() else { break };
            count.key(key, *rows);
        }
        (count, left.peek().is_none())
    }

    /// Count what is due, some rows at a time. How many were counted.
    fn recount(&self, most: u64, check: bool) -> u64 {
        let (mut turns, mut all) = (0, 0);
        if check {
            self.stats.check(&ENDS, self.all());
        }
        while let Some(due) = self.stats.due(self.one) {
            let (count, whole) = self.count(&due, most);
            all += count.rows();
            assert!(self.stats.counted(due, count, whole));
            if turns % 32 == 0 {
                self.sound(self.all().abs_diff(self.stats.rows()));
            }
            turns += 1;
            assert!(turns < 10_000, "no end of it");
        }
        all
    }

    /// Every part has the rows it says. How many keys it is off by, of the whole.
    fn sound(&self, off: u64) -> [f64; 2] {
        let state = self.stats.state();
        let parts = &state.parts;
        assert!(parts.len() <= MOST && state.step >= LEAST);
        assert_eq!(state.rows, parts.iter().map(|p| p.rows).sum::<u64>());
        assert!(state.rows.abs_diff(self.all()) <= off, "{} for {}", state.rows, self.all());
        for (i, part) in parts.iter().enumerate() {
            assert!(part.first <= part.last && part.rows > 0, "{part:?}");
            let next = parts.get(i + 1).map(|next| next.first.clone());
            assert!(next.as_ref().is_none_or(|next| part.last < *next));
            let from = if i == 0 { Bound::Unbounded } else { Bound::Included(&part.first) };
            let to = next.as_ref().map_or(Bound::Unbounded, Bound::Excluded);
            let here = self.rows.range::<Vec<u8>, _>((from, to));
            let (mut rows, mut last) = (0, None);
            for (key, n) in here {
                rows += n;
                last = Some(key);
            }
            assert!(rows.abs_diff(part.rows) <= off, "{part:?} has {rows}");
            assert!(off > 0 || last.is_none_or(|last| *last <= part.last), "{part:?}, {last:?}");
        }
        [0, 1].map(|j| {
            let said: u64 = parts.iter().map(|p| p.keys[j]).sum();
            let mut keys: Vec<&[u8]> = self.rows.keys().map(|k| &k[..ENDS[j].into()]).collect();
            keys.dedup();
            (said as f64 - keys.len() as f64).abs() / keys.len().max(1) as f64
        })
    }

    fn real(&self, from: &[u8], to: Option<&[u8]>) -> u64 {
        let to = to.map_or(Bound::Unbounded, |to| Bound::Excluded(to.to_vec()));
        self.rows.range((Bound::Included(from.to_vec()), to)).map(|k| k.1).sum()
    }

    /// Ranges are said about as they are.
    fn guess(&self, dice: &mut Dice) {
        let several = |p: &&Part| !p.one_key();
        let parts = self.stats.state().parts.clone();
        let most = parts.iter().filter(several).map(|p| p.rows).max().unwrap_or(0) as f64;
        for _ in 0..40 {
            let mut ends = [0; 2].map(|_| key(dice.roll(6) as u8, dice.roll(1 << 16) as u16));
            ends.sort();
            let [from, to] = &ends;
            let from = &from[..1 + 2 * dice.roll(2) as usize];
            let to = (!dice.one_in(9)).then_some(&to[..]);
            let real = self.real(from, to) as f64;
            let guess = self.stats.between(from, to).unwrap();
            if guess.sure {
                assert_eq!(guess.rows, real);
            }
            // A part lies at either end, and how it is within nobody knows.
            let off = (guess.rows - real).abs();
            assert!(off <= 2.0 * most + 1.0, "{guess:?} for {real} in {from:?} {to:?}, {most}");
        }
    }
}

/// Keys that come and go in many ways: the rows of every part are always right, and
/// the keys after what is due was counted.
#[test]
fn what_is_told_is_what_there_is() {
    let mut counted = 0;
    for seed in 0..12 {
        let mut dice = Dice::new(seed);
        let mut twin = Twin::new(seed % 3 == 0);
        let mut told = 0;
        for round in 0..60 {
            let way = dice.roll(5);
            let some = 1 + dice.roll(1500);
            let changes: Vec<_> = (0..some)
                .map(|i| match way {
                    // One behind the other.
                    0 => (key(5, (round * 1500 + i) as u16), true),
                    // Few that have many.
                    1 => (key(dice.roll(3) as u8, dice.roll(4) as u16), !dice.one_in(3)),
                    // Dense here and sparse there.
                    2 => {
                        let a = dice.roll(4) as u8;
                        (key(a, dice.roll(1 << (4 + 4 * a)) as u16), true)
                    }
                    // From the front.
                    3 => (key(1, 60_000 - (round * 900 + i % 900) as u16), true),
                    _ => {
                        let there = twin.rows.len() as u64;
                        let any = twin.rows.keys().nth(dice.roll(there.max(1)) as usize);
                        (any.cloned().unwrap_or(key(0, 0)), dice.one_in(4))
                    }
                })
                .collect();
            twin.tell(&changes);
            told += some;
            twin.sound(0);
            if !twin.rows.is_empty() {
                twin.guess(&mut dice);
            }
            if dice.one_in(3) {
                counted += twin.recount(if dice.one_in(2) { 100 } else { u64::MAX }, false);
                let off = twin.sound(0);
                assert!(off[0] < 0.6 && off[1] < 0.3, "{off:?} at {round} of {seed}");
                let state = twin.stats.state();
                let large = |p: &&Part| !p.one_key() && !(twin.one && p.full());
                let most = state.parts.iter().filter(large).map(|p| p.rows).max();
                assert!(most.is_none_or(|most| most <= 2 * state.step), "{most:?}");
            }
        }
        // All of it anew.
        let due = Due::all(twin.all());
        let mut count = due.count(&ENDS);
        twin.rows.iter().for_each(|(key, rows)| count.key(key, *rows));
        assert!(twin.stats.counted(due, count, true));
        assert_eq!(twin.sound(0), [0.0; 2]);
        assert_eq!(twin.recount(9, true), 0, "nothing is due");
        let runs = twin.stats.runs(twin.one);
        let keys = twin.rows.keys().map(|k| k[0]).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(runs[0], twin.all() as f64 / keys.len() as f64);
        assert_eq!(runs[1], twin.all() as f64 / twin.rows.len() as f64);
        assert!(told > 0);
    }
    assert!(counted > 0);
}

/// Keys that come behind the last are known, and nothing is read for them.
#[test]
fn an_index_that_grows_at_its_end_is_never_counted() {
    for one in [true, false] {
        let mut twin = Twin::new(one);
        for i in 0..40_000u32 {
            // Of the first column's values each has a thousand of the second.
            let of = key((i / 1000) as u8, (i % 1000) as u16);
            twin.tell(&[(of.clone(), true)]);
            if !one && i % 7 == 0 {
                twin.tell(&[(of, true)]);
            }
        }
        assert_eq!(twin.recount(9, true), 0);
        assert_eq!(twin.sound(0), [0.0; 2]);
        assert!(twin.stats.state().parts.len() > MOST / 3);
        assert!(twin.stats.version() < 80, "{}", twin.stats.version());
        // A tenant, and a part of what they have.
        let guess = twin.stats.between(&[3], Some(&[4])).unwrap();
        let each = if one { 1000.0 } else { 1000.0 * 8.0 / 7.0 };
        assert!((guess.rows - each).abs() <= guess.step as f64 / 2.0, "{guess:?}");
    }
}

/// Of a column of one key a row, the whole numbers without a gap, a range is known
/// however short it is, and random ones are not read either.
#[test]
fn numbers_of_one_column() {
    let (mut dice, ends) = (Dice::new(3), [4]);
    let stats = Stats::default();
    let all: Vec<_> = (1000..101_000u32).map(u32::to_be_bytes).collect();
    stats.tell(&ends, true, all.iter().map(|k| (&k[..], true)));
    for (from, to) in [(1000, 1001), (5_000, 5_100), (0, 2_000), (99_000, 200_000), (7, 9)] {
        let real = f64::from(to.min(101_000) - from.max(1000).min(to));
        let said = stats.between(&u32::to_be_bytes(from), Some(&u32::to_be_bytes(to))).unwrap();
        assert!((said.rows - real).abs() < 1e-6, "{from} {to}: {said:?} for {real}");
    }
    stats.check(&ends, 100_000);
    assert_eq!((stats.due(true), stats.runs(true)), (None, vec![1.0]));
    // Somebody deletes most of them.
    let some: Vec<_> = all.iter().filter(|_| !dice.one_in(9)).collect();
    stats.tell(&ends, true, some.iter().map(|k| (&k[..], false)));
    assert_eq!(stats.rows(), (all.len() - some.len()) as u64);
    assert_eq!(stats.due(true), None);
}

#[test]
fn a_key_with_many_rows_is_known_by_itself() {
    let mut twin = Twin::new(false);
    let mut changes: Vec<_> = (0..3_000).map(|i| (key(2, i * 7), true)).collect();
    changes.extend((0..9_000).map(|_| (key(2, 7 * 700), true)));
    twin.tell(&changes);
    twin.recount(500, false);
    let run = [&key(2, 4_900)[..], &[0]].concat();
    let guess = twin.stats.between(&key(2, 4_900), Some(&run)).unwrap();
    assert_eq!((guess.rows, guess.sure, guess.run), (9_001.0, true, 9_001.0));
    let guess = twin.stats.between(&key(2, 4_901), Some(&key(2, 4_907))).unwrap();
    assert!(!guess.sure && guess.rows < 9.0, "{guess:?}");
    let guess = twin.stats.between(&key(2, 4_890), Some(&key(2, 4_907))).unwrap();
    assert!(!guess.sure && guess.rows > 9_000.0, "{guess:?}");
}

/// What was not told, as after a crash, is found by the rows of the table.
#[test]
fn what_was_not_told_is_counted() {
    let mut twin = Twin::new(false);
    twin.tell(&(0..5_000).map(|i| (key(1, i), true)).collect::<Vec<_>>());
    let other = Twin::new(false);
    let mut twin = Twin { stats: other.stats, ..twin };
    assert_eq!(twin.stats.due(false), None);
    assert!(twin.stats.between(&[1], None).is_none() && twin.stats.runs(false).is_empty());
    twin.stats.telling(true);
    twin.stats.check(&ENDS, 5_000);
    twin.stats.telling(false);
    assert_eq!(twin.stats.due(false), None, "somebody was about to tell");
    assert_eq!(twin.recount(700, true), 5_000);
    assert_eq!(twin.sound(0), [0.0; 2]);
    // And where something was: of all parts, but for a few rows of none.
    for i in 5_000..9_000 {
        twin.rows.insert(key(1, i), 1);
    }
    assert_eq!(twin.recount(300, false), 0);
    assert_eq!(twin.recount(300, true), 9_000);
    assert_eq!(twin.sound(0), [0.0; 2]);
    twin.rows.insert(key(9, 9), 16);
    assert_eq!(twin.recount(300, true), 0);
}

/// While some keys are counted, others are put and deleted.
#[test]
fn what_comes_while_it_is_counted() {
    let mut twin = Twin::new(false);
    twin.tell(&(0..64).map(|i| (key(1, i * 2), true)).collect::<Vec<_>>());
    twin.tell(&(0..60).map(|i| (key(1, i * 2 + 1), true)).collect::<Vec<_>>());
    let count = |twin: &Twin, due: &Due, most: usize| {
        let mut count = due.count(&ENDS);
        let to = due.to.as_ref().map_or(Bound::Unbounded, Bound::Excluded);
        let from = due.from.clone().unwrap_or_default();
        twin.rows
            .range::<Vec<u8>, _>((Bound::Included(&from), to))
            .take(most)
            .for_each(|(key, rows)| count.key(key, *rows));
        count
    };
    // Behind the last, and all is counted: those that came are added.
    let due = twin.stats.due(false).unwrap();
    let counted = count(&twin, &due, 999);
    twin.tell(&(0..5).map(|i| (key(1, 500 + i), true)).collect::<Vec<_>>());
    assert!(twin.stats.counted(due, counted, true));
    twin.sound(0);
    // Only the first are counted: the others are to be.
    twin.tell(&(0..99).map(|i| (key(1, 200 + i * 2), true)).collect::<Vec<_>>());
    twin.tell(&(0..99).map(|i| (key(1, 201 + i * 2), true)).collect::<Vec<_>>());
    let due = twin.stats.due(false).unwrap();
    let counted = count(&twin, &due, 50);
    assert!(twin.stats.counted(due, counted, false));
    assert_eq!(twin.stats.rows(), 327);
    assert!(twin.recount(30, false) > 0);
    assert!(twin.sound(0)[1] < 0.2);
    // The part is another by then.
    twin.tell(&(0..60).map(|i| (key(1, i), false)).collect::<Vec<_>>());
    if let Some(due) = twin.stats.due(false) {
        let counted = count(&twin, &due, 50);
        twin.tell(&twin.rows.keys().map(|k| (k.clone(), false)).collect::<Vec<_>>());
        assert!(!twin.stats.counted(due, counted, true));
    }
}

#[test]
fn how_many_keys_there_can_be() {
    let up_to = |from: &[u8], to: &[u8], width| possible(from, Some(to), width);
    assert_eq!(up_to(&[0, 5], &[1, 5], 2), Some(256));
    assert_eq!(up_to(&[0, 5], &[0, 9], 2), Some(4));
    assert_eq!(up_to(&[7], &[8], 5), Some(1 << 32));
    assert_eq!(up_to(&[7], &[8], 9), None);
    assert_eq!(up_to(&[7; 12], &[7; 12], 12), Some(0));
    assert_eq!(up_to(&[7, 1], &[7], 2), Some(0));
    let later = [7, 7, 7, 7, 7, 7, 7, 8];
    assert_eq!(up_to(&[7; 12], &later, 12), Some(0x08_0000_0000 - 0x07_0707_0707));
    assert_eq!(possible(&[0, 5], None, 2), Some(65_531));
    assert_eq!(possible(&[0xff; 8], None, 8), Some(1));
    assert_eq!(possible(&[0; 8], None, 8), None);
    assert_eq!(possible(&[], None, 9), None);
}

#[test]
fn they_read_as_they_were_saved() {
    let mut twin = Twin::new(false);
    assert_eq!(twin.stats.save(true), None, "nothing is known");
    twin.tell(&(0..3_000).map(|i| (key((i >> 8) as u8, i), true)).collect::<Vec<_>>());
    let (saved, again) = (twin.stats.save(false).unwrap(), Stats::default());
    assert_eq!((twin.stats.save(false), twin.stats.save(true)), (None, None));
    assert_eq!(again.load(&saved, &ENDS), Some(()));
    assert_eq!(again.state().parts, twin.stats.state().parts);
    let numbers = |s: &Stats| (s.runs(false), s.rows(), s.state().step);
    assert_eq!(numbers(&again), numbers(&twin.stats));
    twin.tell(&[(key(1, 1), true)]);
    assert!(twin.stats.save(false).is_none() && twin.stats.save(true).is_some());
    // Of other columns, in another form, cut short, and out of order.
    let refuses = |saved: &[u8], ends: &[u16]| {
        let stats = Stats::default();
        assert_eq!((stats.load(saved, ends), stats.rows()), (None, 0));
    };
    refuses(&saved, &[2]);
    refuses(&[0; 48], &ENDS);
    refuses(&[], &ENDS);
    refuses(&saved[..saved.len() - 1], &ENDS);
    let mut wrong = saved.clone();
    let at = FORM.len() + 8;
    wrong[at..at + 8].fill(0);
    refuses(&wrong, &ENDS);
    let one = 8 * 4 + 2 * 3;
    refuses(&[&saved[..at], &saved[at + one..at + 2 * one], &saved[at..at + one]].concat(), &ENDS);
}

/// Two count the same keys at the same time, as ANALYZE and the counting thread may.
/// Only what the first says is taken.
#[test]
fn who_counts_second_is_not_heard() {
    let mut dice = Dice::new(5);
    let mut twin = Twin::new(false);
    let mut refused = 0;
    for _ in 0..40 {
        let rows: Vec<_> = (0..4_000)
            .map(|_| (key(dice.roll(6) as u8, dice.roll(900) as u16), dice.one_in(2)))
            .collect();
        twin.tell(&rows);
        while let Some(first) = twin.stats.due(false) {
            let second = twin.stats.due(false).unwrap();
            let most = [100, u64::MAX][dice.roll(2) as usize];
            let [one, other] = [&first, &second].map(|due| twin.count(due, most));
            assert!(twin.stats.counted(first, one.0, one.1));
            assert!(!twin.stats.counted(second, other.0, other.1));
            refused += 1;
            twin.sound(twin.all().abs_diff(twin.stats.rows()));
        }
        assert!(twin.sound(0)[1] < 0.1);
    }
    assert!(refused > 200, "{refused}");
}

/// Neighbours that become one have been changed as often as both were.
#[test]
fn what_has_changed_is_kept_where_parts_are_joined() {
    let part = |i: u16| Part { changes: 3, rows: 2, ..Part::new(&ENDS, &key(0, i), 0, 1) };
    let mut parts: Vec<Part> = (0..=MOST as u16).map(part).collect();
    let mut step = 1;
    thin(&mut parts, &mut step);
    assert!(parts.len() <= MOST && step >= LEAST);
    let all = |of: fn(&Part) -> u64| parts.iter().map(of).sum::<u64>();
    let was = MOST as u64 + 1;
    assert_eq!((all(|p| p.rows), all(|p| p.changes)), (2 * was, 3 * was));
    let mut never = Part { changes: u64::MAX / 2, ..part(1) };
    (2..5).for_each(|i| never.join(Part { changes: u64::MAX / 2, ..part(i) }));
    assert_eq!((never.changes, never.rows), (u64::MAX, 8));
}

/// Whoever has asked is told that there is something new to know: after some changes,
/// and not after each.
#[test]
fn it_says_when_there_is_something_new() {
    let mut twin = Twin::new(true);
    let keys = |n: std::ops::Range<u16>| n.map(|i| (key(0, i), true)).collect::<Vec<_>>();
    let was = twin.stats.version();
    twin.tell(&keys(0..10));
    assert_eq!(twin.stats.version(), was);
    twin.tell(&keys(10..100));
    let few = twin.stats.version();
    assert!((was + 2..was + 6).contains(&few), "{was} {few}");
    // From when it has just said so an eighth more is told before it does again.
    let now = twin.stats.version();
    let first = (100..).find(|i| {
        twin.tell(&keys(*i..i + 1));
        twin.stats.version() > now
    });
    let rows = first.unwrap() + 1;
    let quiet = rows + rows / 8 + SOME as u16;
    let now = twin.stats.version();
    twin.tell(&keys(rows..quiet));
    assert_eq!(twin.stats.version(), now);
    twin.tell(&keys(quiet..quiet + rows / 8));
    assert_eq!(twin.stats.version(), now + 1);
}

/// While a large transaction tells what it did nothing is counted, and what was begun
/// before it is not heard: some of its rows were counted, and nobody knows which.
#[test]
fn nothing_is_counted_while_one_is_telling() {
    let mut twin = Twin::new(false);
    twin.tell(&(0..64).map(|i| (key(1, i * 2), true)).collect::<Vec<_>>());
    twin.tell(&(0..60).map(|i| (key(1, i * 2 + 1), true)).collect::<Vec<_>>());
    let before = twin.stats.due(false).unwrap();
    twin.stats.telling(true);
    twin.stats.telling(true);
    assert_eq!(twin.stats.due(false), None);
    let (count, whole) = twin.count(&before, 999);
    assert!(!twin.stats.counted(before, count, whole));
    twin.stats.telling(false);
    assert_eq!(twin.stats.due(false), None, "there is another");
    twin.stats.telling(false);
    // Where one follows the other it is taken as it is in the end.
    let heard = |vain: u32| {
        let due = twin.stats.due(false).unwrap();
        twin.stats.telling(true);
        twin.stats.telling(false);
        let (count, whole) = twin.count(&due, 999);
        assert_eq!(twin.stats.counted(due, count, whole), vain == VAIN, "{vain}");
    };
    (1..=VAIN).for_each(heard);
    assert_eq!(twin.stats.due(false), None);
    twin.sound(0);
}

/// Rows that came while a part was counted are added to it, whether all of it was
/// counted or its beginning, and the part behind it knows what key it follows now.
#[test]
fn what_is_counted_fits_what_is_beside_it() {
    for most in [64, 999] {
        let mut twin = Twin::new(false);
        twin.tell(&(0..64).map(|i| (key(1, i * 2), true)).collect::<Vec<_>>());
        twin.tell(&(0..60).map(|i| (key(1, i * 2 + 1), true)).collect::<Vec<_>>());
        let due = twin.stats.due(false).unwrap();
        let (count, whole) = twin.count(&due, most);
        assert_eq!(whole, most == 999);
        twin.tell(&vec![(key(1, 119), true); 8]);
        assert!(twin.stats.counted(due, count, whole));
        twin.sound(0);
    }
    let mut twin = Twin::new(false);
    let first = (0..63).map(|i| key(1, i)).chain((0..30).map(|i| key(2, i)));
    twin.tell(&first.map(|key| (key, true)).collect::<Vec<_>>());
    assert_eq!(twin.sound(0), [0.0; 2]);
    // The first part ended with a row of the second's value, and does no more.
    twin.tell(&[(key(2, 0), false)]);
    twin.tell(&vec![(key(1, 5), true); 60]);
    assert_eq!(twin.recount(999, false), 123);
    assert_eq!(twin.sound(0), [0.0; 2]);
}

/// A part is found by its first bytes, also where others begin with the same.
#[test]
fn a_part_is_found_by_its_first_key() {
    let mut dice = Dice::new(5);
    for turn in 0..200 {
        // Of few columns or of long ones, and shorter where only a few of them are given.
        let mut key = |whole: bool| {
            let mut key = vec![0; 11];
            key[6] = dice.roll(3) as u8;
            key[7] = [0, 7, 255][dice.roll(3) as usize];
            key[8] = dice.roll(3) as u8;
            key[10] = dice.roll(256) as u8;
            key.truncate(if whole { 11 } else { dice.roll(12) as usize });
            key
        };
        let mut firsts: Vec<Vec<u8>> = (0..1 + turn).map(|_| key(true)).collect();
        firsts.sort();
        firsts.dedup();
        let stats = Stats::default();
        let mut state = stats.change();
        state.parts = firsts.iter().map(|first| Part::new(&[11], first, 0, 1)).collect();
        stats.changed(&mut state);
        assert!(state.is_marked());
        for _ in 0..200 {
            let key = key(false);
            let real = firsts.iter().filter(|first| **first <= key).count();
            assert_eq!(state.up_to(&key), real, "{key:?} in {firsts:?}");
        }
    }
}

/// Whether some key has many rows is known, however that came about.
#[test]
fn a_key_with_many_rows_is_noticed() {
    let ends = [3];
    let stats = Stats::default();
    let few: Vec<_> = (0..512).map(|i| key(1, i)).collect();
    stats.tell(&ends, false, few.iter().map(|key| (&key[..], true)));
    let one = key(9, 9);
    let more = |n: u64| stats.tell(&ends, false, (0..n).map(|_| (&one[..], true)));
    // The part before it is full, and so it has its own.
    more(1);
    assert!(stats.state().parts.last().unwrap().one_key());
    more(MANY - 2);
    assert!(!stats.heavy());
    more(1);
    assert!(stats.heavy());
    let saved = stats.save(true).unwrap();
    let again = Stats::default();
    again.load(&saved, &ends).unwrap();
    assert!(again.heavy());
    let mut count = Due::all(500).count(&ends);
    few.iter().for_each(|key| count.key(key, 1));
    again.counted(Due::all(500), count, true);
    assert!(!again.heavy());
}
