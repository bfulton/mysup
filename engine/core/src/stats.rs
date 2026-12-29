//! What the optimizer is told of an index: how many different values each of its
//! leading columns has, and how many rows lie in a range of its keys.
//!
//! An index is seen as parts of about as many rows, a hundred or two. A commit tells
//! each part how many rows it has more or fewer, so that is always known. How many
//! different keys a part has is known as long as they come at its end, as those of an
//! AUTO_INCREMENT column do. Where they come in its midst it is counted anew after so
//! many changes, by itself.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Parts there are at most. Then neighbours become one.
const MOST: usize = 256;
/// A part of fewer rows is not worth it: so many are looked at in the store.
const LEAST: u64 = 64;
/// Changes before anything is counted anew, however small it is.
const SOME: u64 = 16;
/// How often something is counted in vain before it is taken as it is.
const VAIN: u32 = 8;
/// Rows of one key that are more than anybody should read for an estimate.
pub const MANY: u64 = 1 << 10;

/// Keys of an index that stand together. The columns alone: not the index's number.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    first: Vec<u8>,
    last: Vec<u8>,
    rows: u64,
    /// Different values of the first column that begin here, and are not in the part
    /// before; of the first two together; and so on.
    keys: Vec<u64>,
    /// Changes in its midst since it was counted.
    changes: u64,
}

impl Part {
    /// Of one key, whose first `same` bytes the key before it has too.
    fn new(ends: &[u16], key: &[u8], same: usize, rows: u64) -> Part {
        let keys = ends.iter().map(|end| u64::from(same < usize::from(*end))).collect();
        Part { first: key.to_vec(), last: key.to_vec(), rows, keys, changes: 0 }
    }

    /// Other keys that have the same first `same` bytes as one next to them.
    fn more(&mut self, ends: &[u16], same: usize) {
        for (keys, end) in self.keys.iter_mut().zip(ends) {
            *keys += u64::from(same < usize::from(*end));
        }
    }

    /// The key before the first was one and is another. What they both begin with does
    /// not begin here.
    fn follow(&mut self, ends: &[u16], was: Option<&[u8]>, now: Option<&[u8]>) {
        let [was, now] = [was, now].map(|key| key.map_or(0, |key| same(key, &self.first)));
        for (keys, end) in self.keys.iter_mut().zip(ends) {
            match (was < usize::from(*end), now < usize::from(*end)) {
                (true, false) => *keys = keys.saturating_sub(1),
                (false, true) => *keys += 1,
                _ => {}
            }
        }
    }

    fn join(&mut self, next: Part) {
        self.last = next.last;
        self.rows += next.rows;
        self.changes = self.changes.saturating_add(next.changes);
        self.keys.iter_mut().zip(next.keys).for_each(|(keys, more)| *keys += more);
    }

    fn one_key(&self) -> bool {
        self.first == self.last
    }

    fn heavy(&self) -> bool {
        self.rows >= MANY && self.one_key()
    }

    /// Rows of a key, on average.
    fn run(&self) -> f64 {
        self.rows as f64 / (*self.keys.last().unwrap()).max(1) as f64
    }

    /// Rows whose keys come before `key`, which may be the beginning of one, taken to
    /// be spread evenly.
    fn below(&self, key: &[u8]) -> f64 {
        if *key <= self.first[..] {
            return 0.0;
        }
        if *key > self.last[..] {
            return self.rows as f64;
        }
        let same = same(&self.first, &self.last);
        let n = (self.last.len() - same).min(8);
        let at = |key: &[u8]| number(key, same, n);
        let all = (at(&self.last) - at(&self.first)) as f64 + 1.0;
        let here = at(key).saturating_sub(at(&self.first)) as f64;
        self.rows as f64 * (here / all).min(1.0)
    }

    /// Whether nearly every key that can be in it is, each with one row.
    fn full(&self) -> bool {
        possible(&self.first, Some(&self.last), self.last.len())
            .is_some_and(|keys| self.rows as f64 >= 0.9 * (keys + 1) as f64)
    }
}

fn same(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// `n` bytes of a key from `at` on as a number, with zeros where it is shorter.
fn number(key: &[u8], at: usize, n: usize) -> u64 {
    (at..at + n).fold(0, |v, i| v << 8 | u64::from(key.get(i).copied().unwrap_or(0)))
}

/// What a key begins with. No key has a smaller one than those before it.
fn mark(key: &[u8]) -> u64 {
    number(key, 0, 8)
}

/// How many keys of `width` bytes there can be from `from` up to `to`, or to the end:
/// both may be shorter than a key. None where they are too many to say.
pub fn possible(from: &[u8], to: Option<&[u8]>, width: usize) -> Option<u64> {
    let Some(to) = to else {
        return possible(from, Some(&vec![0xff; width]), width)?.checked_add(1);
    };
    let byte = |key: &[u8], i: usize| key.get(i).copied().unwrap_or(0);
    let same = (0..width).take_while(|i| byte(from, *i) == byte(to, *i)).count();
    let n = width - same;
    (n <= 8).then(|| number(to, same, n).saturating_sub(number(from, same, n)))
}

/// The key that comes right behind one of the same length.
fn next(key: &[u8]) -> Option<Vec<u8>> {
    let mut next = key.to_vec();
    for byte in next.iter_mut().rev() {
        *byte = byte.wrapping_add(1);
        if *byte != 0 {
            return Some(next);
        }
    }
    None
}

/// Rows a part should have of so many.
fn step_of(rows: u64) -> u64 {
    (rows / (MOST as u64 / 2)).max(LEAST)
}

/// Neighbours made one as long as there are too many: `step`, the rows a part should
/// have, rises with it. Whether there were.
fn thin(parts: &mut Vec<Part>, step: &mut u64) -> bool {
    if parts.len() <= MOST {
        return false;
    }
    let rows: u64 = parts.iter().map(|p| p.rows).sum();
    *step = step_of(rows).max(*step);
    while parts.len() > MOST {
        let mut kept: Vec<Part> = Vec::with_capacity(MOST);
        for part in parts.drain(..) {
            match kept.last_mut() {
                Some(last) if last.rows + part.rows <= *step => last.join(part),
                _ => kept.push(part),
            }
        }
        *parts = kept;
        if parts.len() > MOST {
            *step *= 2;
        }
    }
    true
}

/// Counts keys, which are told in their order.
pub struct Count<'a> {
    /// Where each column of a key ends.
    ends: &'a [u16],
    /// The key before the first.
    before: Option<Vec<u8>>,
    step: u64,
    rows: u64,
    parts: Vec<Part>,
}

impl<'a> Count<'a> {
    /// Of an index with about so many rows.
    pub fn new(ends: &'a [u16], rows: u64) -> Count<'a> {
        let step = step_of(rows);
        Count { ends, before: None, step, rows: 0, parts: Vec::new() }
    }

    /// The next key, and how many rows it has: one at least.
    pub fn key(&mut self, columns: &[u8], rows: u64) {
        self.rows += rows;
        let before = self.parts.last().map(|p| &p.last).or(self.before.as_ref());
        let same = before.map_or(0, |before| same(before, columns));
        match self.parts.last_mut() {
            Some(part) if part.rows + rows <= self.step => {
                part.more(self.ends, same);
                part.rows += rows;
                part.last.clear();
                part.last.extend_from_slice(columns);
            }
            _ => self.parts.push(Part::new(self.ends, columns, same, rows)),
        }
        thin(&mut self.parts, &mut self.step);
    }

    pub fn rows(&self) -> u64 {
        self.rows
    }
}

/// Of one index. The optimizer asks for each range of each statement, in all sessions
/// at once.
pub struct Stats {
    /// Goes up when what is said of the whole has changed.
    version: AtomicU64,
    /// Whether there is a key with `MANY` rows and more.
    heavy: AtomicBool,
    state: RwLock<State>,
}

struct State {
    parts: Vec<Part>,
    /// The first bytes of each part's first key, side by side: a part is found by these
    /// without a look at the others.
    marks: Vec<u64>,
    /// Of all parts.
    rows: u64,
    /// Rows a part should have.
    step: u64,
    /// Changes since the version last went up.
    stirred: u64,
    /// Changes since it was last saved.
    unsaved: u64,
    /// Large transactions that are telling what they did, and how many ever have.
    telling: u32,
    told: u64,
    /// How often in a row what was counted was of no use for one of those.
    vain: u32,
    /// How often any of it was counted anew.
    counted: u64,
}

/// What is thought of a range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guess {
    pub rows: f64,
    /// Rows of a key there, on average.
    pub run: f64,
    /// Rows that a part has, and that it may be wrong by at either end.
    pub step: u64,
    /// All of it is one key.
    pub sure: bool,
}

/// Keys that are to be counted anew.
#[derive(Debug, PartialEq, Eq)]
pub struct Due {
    /// They begin there, or where the index does.
    pub from: Option<Vec<u8>>,
    /// They end before that, or where the index does.
    pub to: Option<Vec<u8>>,
    /// The key before them.
    before: Option<Vec<u8>>,
    /// The part that they were, as it was.
    part: Option<Part>,
    /// Rows of the whole index.
    rows: u64,
    /// `State::told` as it was, and `State::counted`.
    told: u64,
    counted: u64,
}

impl Due {
    /// All of an index, of a table with so many rows.
    pub fn all(rows: u64) -> Due {
        Due { from: None, to: None, before: None, part: None, rows, told: 0, counted: 0 }
    }

    pub fn count<'a>(&self, ends: &'a [u16]) -> Count<'a> {
        Count { before: self.before.clone(), ..Count::new(ends, self.rows) }
    }
}

impl Default for Stats {
    fn default() -> Stats {
        let state = State {
            parts: Vec::new(),
            marks: Vec::new(),
            rows: 0,
            step: LEAST,
            stirred: 0,
            unsaved: 0,
            telling: 0,
            told: 0,
            vain: 0,
            counted: 0,
        };
        let (version, heavy) = (AtomicU64::new(1), AtomicBool::new(false));
        Stats { version, heavy, state: RwLock::new(state) }
    }
}

impl Stats {
    fn state(&self) -> RwLockReadGuard<'_, State> {
        self.state.read().unwrap()
    }

    fn change(&self) -> RwLockWriteGuard<'_, State> {
        self.state.write().unwrap()
    }

    /// Whether a key may have so many rows that it is better not to count them.
    pub fn heavy(&self) -> bool {
        self.heavy.load(Ordering::Relaxed)
    }

    /// The parts are others.
    fn changed(&self, state: &mut State) {
        state.marks = state.parts.iter().map(|part| mark(&part.first)).collect();
        self.heavy.store(state.parts.iter().any(Part::heavy), Ordering::Relaxed);
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    fn renew(&self, state: &mut State) {
        state.stirred = 0;
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    /// A large transaction begins to tell what it did, or has told it all. What is
    /// counted meanwhile has some of it already, and nobody knows what.
    pub fn telling(&self, begins: bool) {
        let mut state = self.change();
        state.telling = if begins { state.telling + 1 } else { state.telling - 1 };
        state.told += u64::from(begins);
    }

    /// Rows more under the keys, or fewer, that a commit has made. `one`: a key has
    /// one row at most.
    pub fn tell<'k>(
        &self,
        ends: &[u16],
        one: bool,
        changes: impl Iterator<Item = (&'k [u8], bool)>,
    ) {
        let mut state = self.change();
        for (key, more) in changes {
            if state.tell(ends, one, key, more) {
                self.heavy.store(true, Ordering::Relaxed);
            }
            if state.stirred > SOME + state.rows / 8 {
                self.renew(&mut state);
            }
        }
        debug_assert!(state.is_marked());
    }

    pub fn rows(&self) -> u64 {
        self.state().rows
    }

    /// Large transactions that are telling what they did, and all that ever have.
    #[cfg(test)]
    pub fn told(&self) -> (u32, u64) {
        let state = self.state();
        (state.telling, state.told)
    }

    /// Keys spread over the index: `n` at most.
    pub fn spread(&self, n: usize) -> Vec<Vec<u8>> {
        let state = self.state();
        let every = state.parts.len().div_ceil(n).max(1);
        state.parts.iter().step_by(every).map(|part| part.first.clone()).collect()
    }

    /// Rows of an index that have the same values in its first columns, on average:
    /// for the first, the first two, and so on. Empty where nothing is known.
    pub fn runs(&self, one: bool) -> Vec<f64> {
        let state = self.state();
        let Some(part) = state.parts.first() else {
            return Vec::new();
        };
        let n = part.keys.len();
        let keys = |i: usize| state.parts.iter().map(|p| p.keys[i]).sum::<u64>().max(1);
        let mut runs: Vec<f64> =
            (0..n).map(|i| (state.rows as f64 / keys(i) as f64).max(1.0)).collect();
        if one {
            runs[n - 1] = 1.0;
        }
        runs
    }

    /// About how many rows have keys from `from` on, and below `to` where it is given.
    pub fn between(&self, from: &[u8], to: Option<&[u8]>) -> Option<Guess> {
        let state = self.state();
        let parts = &state.parts;
        let at = state.up_to(from).saturating_sub(1);
        let mut guess =
            Guess { rows: 0.0, run: parts.get(at)?.run(), step: state.step, sure: false };
        let mut within = 0;
        for part in &parts[at..] {
            if to.is_some_and(|to| part.first[..] >= *to) {
                break;
            }
            let rows = to.map_or(part.rows as f64, |to| part.below(to)) - part.below(from);
            if rows > 0.0 {
                within += 1;
                guess.rows += rows;
                guess.sure = within == 1 && part.one_key();
                guess.run = if within == 1 { part.run() } else { guess.run.max(part.run()) };
            }
        }
        Some(guess)
    }

    /// There are `rows`. Where that is not what was told, all of it is to be counted.
    pub fn check(&self, ends: &[u16], rows: u64) {
        let mut state = self.change();
        if state.telling > 0 || state.rows.abs_diff(rows) <= SOME + rows / 10 {
            return;
        }
        if state.parts.is_empty() {
            let width = usize::from(*ends.last().unwrap());
            let (first, last) = (vec![0; width], vec![0xff; width]);
            state.parts.push(Part { first, last, rows, keys: vec![rows; ends.len()], changes: 0 });
            state.step = step_of(rows);
            state.rows = rows;
            self.changed(&mut state);
        }
        state.parts.iter_mut().for_each(|part| part.changes = u64::MAX / 2);
    }

    /// What is to be counted anew, if anything is.
    pub fn due(&self, one: bool) -> Option<Due> {
        let state = self.state();
        if state.telling > 0 {
            return None;
        }
        let single = state.parts.first()?.keys.len() == 1;
        let step = state.step;
        let due = |part: &Part| {
            let large = part.rows > 2 * step && !part.one_key() && !(one && part.full());
            // There is nothing to learn of keys that have one row and one column.
            let changed = part.changes > SOME + part.rows / 4;
            large || changed && !(one && single && part.changes < u64::MAX / 4)
        };
        let i = state.parts.iter().position(due)?;
        let part = &state.parts[i];
        Some(Due {
            from: (i > 0).then(|| part.first.clone()),
            to: state.parts.get(i + 1).map(|next| next.first.clone()),
            before: i.checked_sub(1).map(|i| state.parts[i].last.clone()),
            part: Some(part.clone()),
            rows: state.rows,
            told: state.told,
            counted: state.counted,
        })
    }

    /// Those were counted, or, if not `whole`, the first of them. False where they
    /// are not what they were, and are to be counted once more.
    pub fn counted(&self, due: Due, count: Count, whole: bool) -> bool {
        let mut state = self.change();
        // ANALYZE and the thread that counts may be at the same keys. Who comes second
        // would put them beside those that are there.
        if due.part.is_some() && due.counted != state.counted {
            return false;
        }
        if due.part.is_some() && due.told != state.told && state.vain < VAIN {
            state.vain += 1;
            return false;
        }
        (state.vain, state.counted) = (0, state.counted + 1);
        let State { parts: all, step, .. } = &mut *state;
        let mut parts = count.parts;
        *step = if due.part.is_some() { count.step.max(*step) } else { count.step };
        let at = match &due.part {
            None => 0..all.len(),
            Some(part) => match all.iter().position(|p| p.first == part.first) {
                Some(i) => i..i + 1,
                None => return false,
            },
        };
        if let (Some(was), Some(now)) = (&due.part, all.get(at.start)) {
            // What came meanwhile may have been counted or not: it is taken not to be.
            let more = now.rows.saturating_sub(was.rows);
            let left = was.rows.saturating_sub(count.rows).max(1);
            let end = parts.last().and_then(|p| next(&p.last));
            let before = |to: &Vec<u8>| end.as_ref().is_some_and(|end| end < to);
            let more_to_come = !whole && due.to.as_ref().is_none_or(before);
            match end.clone().filter(|_| more_to_come) {
                Some(first) => parts.push(Part {
                    last: now.last.clone().max(first.clone()),
                    first,
                    rows: left + more,
                    // Of what is there now, its share.
                    keys: was
                        .keys
                        .iter()
                        .map(|n| (*n as u128 * left as u128 / was.rows.max(1) as u128) as u64)
                        .map(|n| n.max(1))
                        .collect(),
                    changes: u64::MAX / 2,
                }),
                None => match parts.last_mut() {
                    Some(last) => {
                        last.rows += more;
                        last.changes = now.changes.saturating_sub(was.changes);
                        if now.last > was.last && now.last > last.last {
                            last.last.clone_from(&now.last);
                        }
                    }
                    None if more > 0 => parts.push(Part { rows: more, changes: 0, ..now.clone() }),
                    None => {}
                },
            }
        }
        let was = all.get(at.start).filter(|_| due.part.is_some()).map(|p| p.last.clone());
        let next = at.start + parts.len();
        all.splice(at, parts);
        if let (Some(was), Some(_)) = (was, all.get(next)) {
            let before = next.checked_sub(1).map(|i| all[i].last.clone());
            all[next].follow(count.ends, Some(&was), before.as_deref());
        }
        thin(all, step);
        state.rows = state.parts.iter().map(|p| p.rows).sum();
        state.unsaved = u64::MAX / 2;
        self.changed(&mut state);
        self.renew(&mut state);
        true
    }

    /// What is to be saved, where there are changes enough since the last time, or
    /// `any`.
    pub fn save(&self, any: bool) -> Option<Vec<u8>> {
        let mut state = self.change();
        let enough = if any { 0 } else { SOME + state.rows / 100 };
        if state.unsaved <= enough {
            return None;
        }
        state.unsaved = 0;
        let mut to = FORM.to_vec();
        to.extend_from_slice(&state.step.to_le_bytes());
        for part in &state.parts {
            for n in [part.rows, part.changes].iter().chain(&part.keys) {
                to.extend_from_slice(&n.to_le_bytes());
            }
            to.extend_from_slice(&part.first);
            to.extend_from_slice(&part.last);
        }
        Some(to)
    }

    /// Take what was saved of an index whose columns end there. Where it is nothing
    /// of the kind, nothing is known.
    pub fn load(&self, saved: &[u8], ends: &[u16]) -> Option<()> {
        let (step, saved) = saved.strip_prefix(FORM)?.split_first_chunk()?;
        let (n, width) = (ends.len(), usize::from(*ends.last()?));
        let numbers = 8 * (2 + n);
        let part = |part: &[u8]| {
            let (numbers, keys) = part.split_at(numbers);
            let numbers: Vec<u64> =
                numbers.as_chunks().0.iter().map(|n| u64::from_le_bytes(*n)).collect();
            Part {
                first: keys[..width].to_vec(),
                last: keys[width..].to_vec(),
                rows: numbers[0],
                changes: numbers[1],
                keys: numbers[2..].to_vec(),
            }
        };
        let parts = saved.chunks_exact(numbers + 2 * width);
        if !parts.remainder().is_empty() {
            return None;
        }
        let parts: Vec<Part> = parts.map(part).collect();
        // Whoever reads them counts on that.
        let one = |p: &Part| p.first <= p.last && p.rows > 0;
        if !parts.iter().all(one) || !parts.is_sorted_by(|a, b| a.last < b.first) {
            return None;
        }
        let mut state = self.change();
        state.rows = parts.iter().try_fold(0u64, |all, p| all.checked_add(p.rows))?;
        state.parts = parts;
        state.step = u64::from_le_bytes(*step).max(LEAST);
        self.changed(&mut state);
        Some(())
    }
}

/// What stands before what is saved. In an older form there is another.
const FORM: &[u8] = b"parts 1\0";

impl State {
    /// How many parts begin with this key or before it.
    fn up_to(&self, key: &[u8]) -> usize {
        let mark = mark(key);
        let before = self.marks.partition_point(|m| *m < mark);
        // Those that begin with the same bytes: seldom more than one.
        let same = self.marks[before..].partition_point(|m| *m == mark);
        before + self.parts[before..before + same].partition_point(|p| p.first[..] <= *key)
    }

    fn is_marked(&self) -> bool {
        self.marks.iter().copied().eq(self.parts.iter().map(|part| mark(&part.first)))
    }

    /// Whether the key has many rows now.
    fn tell(&mut self, ends: &[u16], one: bool, key: &[u8], more: bool) -> bool {
        self.stirred += 1;
        self.unsaved = self.unsaved.saturating_add(1);
        let i = self.up_to(key);
        let (parts, marks) = (&mut self.parts, &mut self.marks);
        let Some(i) = i.checked_sub(1) else {
            if more {
                self.rows += 1;
                match parts.first_mut() {
                    Some(part) if part.rows < self.step => {
                        part.more(ends, same(key, &part.first));
                        part.rows += 1;
                        part.first.clear();
                        part.first.extend_from_slice(key);
                        marks[0] = mark(key);
                    }
                    first => {
                        if let Some(part) = first {
                            part.follow(ends, None, Some(key));
                        }
                        parts.insert(0, Part::new(ends, key, 0, 1));
                        marks.insert(0, mark(key));
                    }
                }
                self.thin();
            }
            return false;
        };
        let part = &mut parts[i];
        if more {
            self.rows += 1;
            if *key > part.last[..] {
                let same = same(key, &part.last);
                if let [part, next, ..] = &mut parts[i..] {
                    next.follow(ends, Some(&part.last), Some(key));
                }
                let part = &mut parts[i];
                if part.rows >= self.step {
                    parts.insert(i + 1, Part::new(ends, key, same, 1));
                    marks.insert(i + 1, mark(key));
                    self.thin();
                } else {
                    part.more(ends, same);
                    part.rows += 1;
                    part.last.clear();
                    part.last.extend_from_slice(key);
                }
                return false;
            }
            part.rows += 1;
            if *key == part.last[..] || *key == part.first[..] {
                return part.heavy();
            }
        } else {
            self.rows -= 1;
            part.rows -= 1;
            if part.rows == 0 {
                let was = parts.remove(i);
                marks.remove(i);
                let before = i.checked_sub(1).map(|i| parts[i].last.clone());
                if let Some(next) = parts.get_mut(i) {
                    next.follow(ends, Some(&was.last), before.as_deref());
                }
                return false;
            }
            part.keys.iter_mut().for_each(|keys| *keys = (*keys).min(part.rows));
            if part.one_key() {
                return false;
            }
        }
        if one {
            let keys = part.keys.last_mut().unwrap();
            *keys = if more { *keys + 1 } else { keys.saturating_sub(1) };
        }
        part.changes = part.changes.saturating_add(1);
        false
    }

    fn thin(&mut self) {
        if thin(&mut self.parts, &mut self.step) {
            self.marks = self.parts.iter().map(|part| mark(&part.first)).collect();
        }
    }
}

#[cfg(test)]
#[path = "stats/tests.rs"]
mod tests;
