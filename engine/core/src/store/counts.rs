//! What the optimizer is told of the indexes, kept up: by every commit, by a thread
//! that counts anew what has changed much, and by ANALYZE. See `stats`.

use std::ops::Bound;

use super::*;
use crate::buffer::Change;
use crate::run::weigh;
use crate::stats::{possible, Count, Due, MANY};

/// Keys asked of the store at a time.
const PAGE: usize = 1 << 12;
/// Rows counted before the others get the processor and the device.
const AT_ONCE: u64 = if cfg!(test) { 256 } else { 1 << 16 };
/// Of the thread's time one part in so many is for counting.
const SHARE: u32 = 10;
/// How often what is known is saved, where it has changed.
const SAVING: Duration = Duration::from_secs(60);
/// How often it is looked whether what was told is what there is.
const CHECKING: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 600 });
/// Changes told with nobody else waiting for their turn. A transaction that has more of
/// one index is a large one.
const TOLD: usize = 1 << 10;
/// Keys looked at for an estimate, and rows of them, about.
const KEYS: f64 = 64.0;
const ROWS: f64 = MANY as f64;
/// Places of a table where rows are looked at for how long they are, and rows there.
const PLACES: usize = 32;
const LONG: usize = 8;
/// Rows without a commit of a transaction's own that are looked at for it.
const OWN: usize = 1 << 10;

/// The key that a change gives a row more, or takes one from: its length, and which of
/// the two.
fn says<'a>((key, change): (&'a Key, &Change)) -> Option<(&'a Key, usize, bool)> {
    match *change {
        Change::Row { replaces: false, .. } => Some((key, key.len(), true)),
        Change::Row { .. } => None,
        Change::Gone => Some((key, key.len(), false)),
        Change::Entry { run, has } => Some((key, usize::from(run), has)),
    }
}

impl Work {
    /// Tell the indexes what the commit has done to them.
    pub(super) fn tell(&self) {
        let mut left = self.buffer.all().filter_map(says).peekable();
        while let Some((key, ..)) = left.peek() {
            let mut all = self.tables.iter().flat_map(|t| t.indexes.iter().enumerate());
            let Some((at, index)) = all.find(|(_, index)| key.starts_with(&index.prefix)) else {
                debug_assert!(false, "a change of no table that was changed");
                return;
            };
            let from = index.prefix.len();
            let mut large = false;
            loop {
                let one = || left.next_if(|(key, ..)| key.starts_with(&index.prefix));
                let some = std::iter::from_fn(one).take(TOLD);
                let some = some.map(|(key, to, more)| (&key[from..to], more));
                index.stats.tell(&index.ends, at == 0, some);
                if !left.peek().is_some_and(|(key, ..)| key.starts_with(&index.prefix)) {
                    break;
                }
                if !std::mem::replace(&mut large, true) {
                    index.stats.telling(true);
                }
            }
            if large {
                index.stats.telling(false);
            }
        }
    }
}

impl Store {
    /// Count the keys of an index from `from` on and below `to`, and the rows under
    /// them, until there are `most` rows: whether that is all, or None where `stop`
    /// has said so. A page at a time and each page of the newest state: a view held
    /// through it would keep what everybody else replaces.
    fn count_keys(
        &self,
        (at, index): (usize, &Index),
        due: &Due,
        width: usize,
        count: &mut Count,
        most: u64,
        stop: impl Fn() -> bool,
    ) -> Res<Option<bool>> {
        let n = index.prefix.len();
        let behind = |key: &Option<Vec<u8>>| key.as_ref().map(|k| [&index.prefix[..], k].concat());
        let mut from = behind(&due.from).unwrap_or_else(|| index.prefix.clone());
        let to = behind(&due.to).or_else(|| past(&index.prefix)).ok_or("an index past the last")?;
        let handle = Handle::default();
        while count.rows() < most {
            if stop() {
                return Ok(None);
            }
            let mut last: Vec<u8> = Vec::new();
            let mut rows = 0;
            let mut told = |last: &[u8], rows: i64| {
                if rows > 0 {
                    count.key(&last[n..], rows as u64);
                }
            };
            let keys = self
                .handle(&handle)?
                .scan_range(&from, &to, PAGE, |k, v| {
                    if last != k {
                        told(&last, std::mem::take(&mut rows));
                        last.clear();
                        last.extend_from_slice(k);
                    }
                    rows += if at == 0 { 1 } else { weigh(v, width) };
                })
                .map_err(text)?;
            told(&last, rows);
            if keys < PAGE {
                return Ok(Some(true));
            }
            last.push(0);
            from = last;
        }
        Ok(Some(false))
    }

    /// Count a table's indexes, and save what comes of it. An estimate. `stop` is
    /// asked now and then: false where it said so.
    pub fn count(&self, table: &Arc<Table>, stop: impl Fn() -> bool) -> Res<bool> {
        let rows = table.rows().max(0) as u64;
        let width = usize::from(table.primary().width);
        for (at, index) in table.indexes.iter().enumerate() {
            // Keys of one column that have one row each are told whole, and to look
            // at them is to read the table.
            if at == 0 && index.ends.len() == 1 {
                index.stats.check(&index.ends, rows);
                while let Some(due) = index.stats.due(true) {
                    if !self.recount(table, at, due, &stop)? {
                        return Ok(false);
                    }
                }
                continue;
            }
            let due = Due::all(rows);
            let mut count = due.count(&index.ends);
            let whole = self.count_keys((at, index), &due, width, &mut count, u64::MAX, &stop)?;
            if whole.is_none() {
                return Ok(false);
            }
            index.stats.counted(due, count, true);
        }
        self.measure_rows(table)?;
        self.save_counts(true)?;
        Ok(true)
    }

    /// Count some of an index anew. False where it was to stop.
    fn recount(&self, table: &Table, at: usize, due: Due, stop: impl Fn() -> bool) -> Res<bool> {
        let index = &table.indexes[at];
        let width = usize::from(table.primary().width);
        let mut count = due.count(&index.ends);
        let whole = self.count_keys((at, index), &due, width, &mut count, AT_ONCE, stop)?;
        if let Some(whole) = whole {
            // If it was in vain, it is still due.
            index.stats.counted(due, count, whole);
        }
        Ok(whole.is_some())
    }

    /// Look at some of a table's rows for how long they are.
    fn measure_rows(&self, table: &Table) -> Res<()> {
        let index = table.primary();
        let to = past(&index.prefix).ok_or("an index past the last")?;
        let handle = Handle::default();
        let (mut rows, mut bytes) = (0, 0);
        for place in index.stats.spread(PLACES) {
            let from = [&index.prefix[..], &place].concat();
            let seen = self.handle(&handle)?.scan_range(&from, &to, LONG, |key, row| {
                bytes += key.len() + row.len();
            });
            rows += seen.map_err(text)?;
        }
        if rows > 0 {
            table.set_row_bytes(bytes as f64 / rows as f64);
        }
        Ok(())
    }

    /// Save what is known of the indexes, where it has changed much, or `any`thing.
    pub(super) fn save_counts(&self, any: bool) -> Res<()> {
        // Nobody is to save what belongs to a table that is dropped.
        let _defining = self.defining.lock().unwrap();
        let mut writes = Vec::new();
        for table in self.names().tables.values() {
            for index in &table.indexes {
                let saved = index.stats.save(any);
                writes.extend(saved.map(|s| Write::Put(dict::counts_key(index.id), s)));
            }
        }
        if writes.is_empty() {
            return Ok(());
        }
        self.write(writes).map(|_| ())
    }

    /// Look at every index once, and `save` what is known then. False where the thread
    /// is to stop.
    fn recount_due(&self, purge: &Purge, check: bool, save: bool) -> bool {
        let tables: Vec<Arc<Table>> = self.names().tables.values().cloned().collect();
        for table in tables {
            for (at, index) in table.indexes.iter().enumerate() {
                if check {
                    index.stats.check(&index.ends, table.rows().max(0) as u64);
                }
                while let Some(due) = index.stats.due(at == 0) {
                    let began = Instant::now();
                    if self.recount(&table, at, due, || purge.stops()).is_err() {
                        // A store that cannot be read says so to those who need it.
                        break;
                    }
                    if !purge.pause(began.elapsed() * (SHARE - 1)) {
                        return false;
                    }
                }
            }
            if check || table.row_bytes_due() {
                let _ = self.measure_rows(&table);
            }
        }
        if save {
            // For want of room, perhaps. There will be another time.
            let _ = self.save_counts(false);
        }
        true
    }
}

/// The counting thread. It lasts as long as the purge's, and is told by the same word
/// to stop.
pub(super) fn count_all(store: &Weak<Store>, purge: &Purge) {
    let mut saved = Instant::now();
    // What was saved last may be older than the last commit.
    let mut checked: Option<Instant> = None;
    while purge.pause(QUIET) {
        let Some(store) = store.upgrade() else {
            return;
        };
        let check = checked.is_none_or(|then| then.elapsed() >= CHECKING);
        if check {
            checked = Some(Instant::now());
        }
        let save = saved.elapsed() >= SAVING;
        if !store.recount_due(purge, check, save) {
            return;
        }
        if save {
            saved = Instant::now();
        }
    }
}

/// About how many rows have keys from `from` on, and below `to` where it is given, of
/// a table with `rows`: one at least. `look` counts the first keys there, and the rows
/// under them: so many keys at most.
pub fn estimate<E>(
    (at, index): (usize, &Index),
    from: &[u8],
    to: Option<&[u8]>,
    rows: u64,
    look: impl FnOnce(usize) -> Result<(usize, u64), E>,
) -> Result<u64, E> {
    let one = at == 0;
    let possible = possible(from, to, index.width.into()).map(|keys| keys as f64);
    if possible == Some(0.0) || one && possible == Some(1.0) {
        return Ok(1);
    }
    let guess = index.stats.between(from, to);
    let mut most = KEYS;
    let mut about = rows as f64 / 10.0;
    if let Some(guess) = guess {
        about = guess.rows;
        // Where nearly every key there can be is there, or the range is much longer
        // than what the ends may be wrong by, nobody has to look. Nor at one key with
        // many rows.
        let keys = guess.rows / guess.run;
        let dense = possible.is_some_and(|all| all > 1.0 && keys >= all / 2.0);
        if one {
            about = possible.map_or(about, |all| about.min(all));
        }
        let sure = guess.sure && guess.rows > ROWS;
        if dense || sure || guess.rows >= 2.0 * guess.step as f64 {
            return Ok((about.round() as u64).max(1));
        }
        most = (ROWS / guess.run).clamp(1.0, KEYS);
    }
    let most = most as usize;
    let (keys, seen) = look(most)?;
    // All of them, or as many as those at least.
    Ok(if keys < most { seen } else { seen.max(about.round() as u64) }.max(1))
}

/// Of a transaction's own changes that are not committed, the rows more in a range.
pub fn own(buffer: &Buffer, from: &[u8], to: Bound<&[u8]>) -> i64 {
    let changes = buffer.range(from, to).take(OWN).filter_map(says);
    changes.map(|(.., more)| if more { 1 } else { -1 }).sum()
}

#[cfg(test)]
#[path = "counts/tests.rs"]
mod tests;
