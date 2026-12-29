//! A table altered while it is read and written: with other columns, of which its
//! rows know nothing (`layout`), with fewer indexes, and with new ones that are
//! made beside everybody else.
//!
//! Whoever leads the commits knows of each index that is being made and feeds it.
//! For each row a group changes it reads what the row was, and appends to the new
//! index's runs that the row has left the one key and entered the other. Nobody
//! else has to know: not the sessions, whose idea of the table is the old one, and
//! not a transaction that was open before or was prepared.
//!
//! Meanwhile the session that makes the index reads the whole table, a page at a
//! time and each in the newest state, sorts the keys, and has the leader put them
//! under all that was fed before. That is right whenever a row was read, as long as
//! the feeding had begun: what was fed about the row until then ends with what was
//! read, and what is fed later comes after it. A run says of a row what its last
//! record says.
//!
//! So with the last key the index is whole, however much was written meanwhile, and
//! there is nothing to catch up on. What is left is to enter it into the table when
//! nobody has the table open.
//!
//! An index being made stands among the dropped ones, so a server that starts after
//! a crash deletes what there is of it. And it is never in the way of a commit:
//! where a commit fails, or what it is to be fed cannot be read, the index is given
//! up.

use std::cell::Cell;
use std::ops::Bound;
use std::sync::OnceLock;

use super::*;
use crate::buffer::{Change, NUMBER};
use crate::layout::{Layout, Recast, OWN};
use crate::run::{HAD, HAS, ROWS};
use crate::sorter::Sorter;
use crate::stats::Due;
use crate::trans::{number_of, Stop, SHORT};

/// Keys put in one commit: beside others, and alone.
const KEYS_BESIDE: usize = 64;
const KEYS_ALONE: usize = 4096;
/// Bytes put in one commit, about.
const BYTES: usize = 1 << 20;
/// Bytes sorted in memory, for all indexes of a statement.
const SORTED: usize = if cfg!(test) { 1 << 14 } else { 32 << 20 };

/// A column of a key: an integer in a row, its least significant byte first.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub at: u32,
    pub width: u8,
    pub signed: bool,
}

/// An index being made.
struct Fresh {
    index: Index,
    parts: Vec<Part>,
}

impl Fresh {
    /// A row's columns in the index, in the order of its keys, behind what is in
    /// `to`.
    fn columns(&self, row: &[u8], to: &mut Vec<u8>) {
        for part in &self.parts {
            let at = to.len();
            let from = part.at as usize;
            to.extend(row[from..from + usize::from(part.width)].iter().rev());
            if part.signed {
                to[at] ^= 0x80;
            }
        }
    }
}

/// The indexes one statement makes.
pub(super) struct Build {
    /// The table's primary key.
    primary: Index,
    /// How long a row is once the statement is done, and how it is made of one that
    /// is there or that somebody puts meanwhile.
    length: usize,
    layout: Layout,
    fresh: Vec<Fresh>,
    /// Why nothing will come of it.
    spoiled: OnceLock<String>,
    /// All rows are in each.
    filled: OnceLock<()>,
    /// Runs that had been fed before they were put.
    #[cfg(test)]
    merged: AtomicU64,
}

impl Build {
    /// The number of the table's primary key.
    pub fn table(&self) -> u32 {
        self.primary.id
    }

    pub fn spoil(&self, why: &str) {
        let _ = self.spoiled.set(format!("the index was given up: {why}"));
    }

    pub fn spoiled(&self) -> Option<String> {
        self.spoiled.get().cloned()
    }

    fn sound(&self) -> Res<()> {
        self.spoiled().map_or(Ok(()), Err)
    }

    /// The row that commit `number` wrote, or that is about to be committed.
    fn give(&self, number: u64, image: &[u8], row: &mut [u8]) -> Res<()> {
        self.layout.give(number, image, row).map_err(|stop| match stop {
            Stop::Damaged(why) => why,
            _ => unreachable!("rows are given or damaged"),
        })
    }

    fn give_stored(&self, value: &[u8], row: &mut [u8]) -> Res<()> {
        let number = number_of(value).ok_or(SHORT)?;
        self.give(number, &value[..value.len() - NUMBER], row)
    }
}

/// Keys and a record for each.
#[derive(Default)]
pub(super) struct Records {
    bytes: Vec<u8>,
    /// Where the key ends, and the record behind it.
    ends: Vec<(usize, usize)>,
}

impl Records {
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// `write` puts the record.
    fn push(&mut self, prefix: &[u8], columns: &[u8], write: impl FnOnce(&mut Vec<u8>)) {
        self.bytes.extend_from_slice(prefix);
        self.bytes.extend_from_slice(columns);
        let key = self.bytes.len();
        write(&mut self.bytes);
        self.ends.push((key, self.bytes.len()));
    }

    /// More of the last one's record.
    fn more(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        self.ends.last_mut().unwrap().1 = self.bytes.len();
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        let mut at = 0;
        self.ends.iter().map(move |(key, end)| {
            let from = std::mem::replace(&mut at, *end);
            (&self.bytes[from..*key], &self.bytes[*key..*end])
        })
    }
}

/// Keys that something was fed to: certain where it says no.
struct Touched(Box<[u64]>);

impl Touched {
    const BITS: u64 = 1 << 23;

    fn new() -> Touched {
        Touched(vec![0; Self::BITS as usize / 64].into())
    }

    fn places(key: &[u8]) -> [(usize, u64); 2] {
        let hash = key.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29)
        });
        [hash, hash >> 32].map(|h| {
            let bit = h % Self::BITS;
            (bit as usize / 64, 1 << (bit % 64))
        })
    }

    fn add(&mut self, key: &[u8]) {
        for (at, bit) in Self::places(key) {
            self.0[at] |= bit;
        }
    }

    fn may_have(&self, key: &[u8]) -> bool {
        Self::places(key).iter().all(|(at, bit)| self.0[*at] & bit != 0)
    }
}

/// A build that commits feed.
pub(super) struct Fed {
    pub build: Arc<Build>,
    touched: Touched,
}

impl Fed {
    pub fn new(build: Arc<Build>) -> Fed {
        Fed { build, touched: Touched::new() }
    }

    /// What a transaction's changes, which are not in the store yet, are to the
    /// new indexes.
    pub fn feed(&mut self, db: &Db, buffer: &Buffer, to: &mut Records) -> Res<()> {
        let Build { primary, length, fresh, .. } = &*self.build;
        let end = past(&primary.prefix).ok_or("an index past the last")?;
        let (mut old, mut new) = (vec![0; *length], vec![0; *length]);
        let (mut left, mut entered) = (Vec::new(), Vec::new());
        for (key, change) in buffer.range(&primary.prefix, Bound::Excluded(&end)) {
            let had = !matches!(change, Change::Row { replaces: false, .. });
            if had {
                let mut found = Err("a row that is changed is not there".to_string());
                let give = |v: &[u8]| {
                    found = self.build.give_stored(v, &mut old);
                };
                db.read_all(key, give).map_err(text)?;
                found?;
            }
            let has = matches!(change, Change::Row { .. });
            if has {
                self.build.give(OWN, buffer.image(*change), &mut new)?;
            }
            let name = &key[primary.prefix.len()..];
            for one in fresh {
                left.clear();
                entered.clear();
                if had {
                    one.columns(&old, &mut left);
                }
                if has {
                    one.columns(&new, &mut entered);
                }
                if had && has && left == entered {
                    continue;
                }
                for (is, columns, kind) in [(had, &left, HAD), (has, &entered, HAS)] {
                    if !is {
                        continue;
                    }
                    let at = to.size();
                    to.push(&one.index.prefix, columns, |record| {
                        record.push(kind);
                        record.extend_from_slice(name);
                    });
                    let key_len = one.index.prefix.len() + columns.len();
                    self.touched.add(&to.bytes[at..at + key_len]);
                }
            }
        }
        Ok(())
    }

    /// Put runs under what was fed to them.
    pub fn put(&self, db: &mut Db, run: &mut Run, record: &mut Vec<u8>, runs: &Records) -> Res<()> {
        let width = usize::from(self.build.primary.width);
        for (key, rows) in runs.iter() {
            if !self.touched.may_have(key) {
                db.append(key, rows);
                continue;
            }
            #[cfg(test)]
            self.build.merged.fetch_add(1, Ordering::Relaxed);
            run.begin(width);
            let mut good = run.push(rows);
            db.read_all(key, |fed| good &= run.push(fed)).map_err(text)?;
            if !good {
                return Err("it holds what is no entry".to_string());
            }
            run.finish();
            if run.folded(record) {
                db.put(key, record);
            } else {
                db.delete(key);
            }
        }
        Ok(())
    }
}

/// Where an index of the altered table comes from: one that it had, or one that
/// was made for it, by their places among those.
#[derive(Clone, Copy, Debug)]
pub enum Source {
    Old(usize),
    New(usize),
}

/// A table being altered, from the statement's beginning to its end. If it goes
/// before `enter` was well, nothing was altered.
pub struct Alter {
    store: Arc<Store>,
    table: Arc<Table>,
    /// How its rows become those of the altered table, where they are other ones.
    recast: Option<Recast>,
    build: Option<Arc<Build>>,
}

impl Alter {
    /// `length` is how long a row of the altered table is, and `fresh` are the keys
    /// of its new indexes, which every commit feeds from here on.
    pub fn begin(
        store: &Arc<Store>,
        table: &Arc<Table>,
        recast: Option<Recast>,
        length: usize,
        fresh: Vec<Vec<Part>>,
    ) -> Res<Alter> {
        // Until the statement is done, whoever writes has rows of the old form.
        let layout = recast_all(table, &recast)?;
        let within = |p: &Part| p.width > 0 && p.at as usize + usize::from(p.width) <= length;
        if !fresh.iter().flatten().all(within) {
            return Err("a key's column is not in the row".to_string());
        }
        let mut alter = Alter { store: store.clone(), table: table.clone(), recast, build: None };
        if !fresh.is_empty() {
            alter.build = Some(store.begin_build(table, layout, length, fresh)?);
        }
        Ok(alter)
    }

    /// How many indexes the table has, as it is.
    pub fn indexes(&self) -> usize {
        self.table.indexes.len()
    }

    /// Put all rows into the new indexes. `dir` is for what does not fit into
    /// memory, and `stop` is asked now and then: false where it said so.
    pub fn fill(&self, dir: &Path, stop: impl Fn() -> bool) -> Res<bool> {
        self.build.as_ref().map_or(Ok(true), |build| self.store.fill_build(build, dir, stop))
    }

    /// Make the table what it was altered to: with `indexes`, the primary key's
    /// first, and `next` for its next AUTO_INCREMENT value. Nobody else has the
    /// table open, and no transaction has changed it that is not at its end.
    pub fn enter(
        &mut self,
        name: &str,
        indexes: &[Source],
        next: Option<u64>,
    ) -> Result<(), Refusal> {
        self.store.alter(name, &self.table, &self.recast, self.build.as_ref(), indexes, next)?;
        self.build = None;
        Ok(())
    }
}

/// The table's layout with all rows there are, and any that comes, to be recast.
fn recast_all(table: &Table, recast: &Option<Recast>) -> Res<Layout> {
    match recast {
        Some(recast) => {
            let layout = table.layout.with(recast.clone(), OWN);
            Ok(layout.ok_or("the table's rows cannot be made into those that are wanted")?)
        }
        None => Ok(table.layout.clone()),
    }
}

impl Drop for Alter {
    fn drop(&mut self) {
        if let Some(build) = self.build.take() {
            self.store.end_build(&build);
        }
    }
}

impl Store {
    fn begin_build(
        &self,
        table: &Table,
        layout: Layout,
        length: usize,
        fresh: Vec<Vec<Part>>,
    ) -> Res<Arc<Build>> {
        let _defining = self.defining.lock().unwrap();
        let first = self.names().next_id;
        let next = number_indexes(first, fresh.len())?;
        let fresh: Vec<Fresh> = (first..next)
            .zip(fresh)
            .map(|(id, parts)| {
                let end = |to: &mut u16, part: &Part| {
                    *to += u16::from(part.width);
                    Some(*to)
                };
                let ends: Vec<u16> = parts.iter().scan(0, end).collect();
                Fresh { index: Index::new(id, &ends), parts }
            })
            .collect();
        let mut writes = vec![Write::Put(dict::NEXT_ID.to_vec(), next.to_le_bytes().to_vec())];
        writes.extend((first..next).map(|id| Write::Put(dict::dropped_key(id), vec![1])));
        let build = Arc::new(Build {
            primary: table.primary().clone(),
            length,
            layout,
            fresh,
            spoiled: OnceLock::new(),
            filled: OnceLock::new(),
            #[cfg(test)]
            merged: AtomicU64::new(0),
        });
        self.call(Job::Build(build.clone(), Step::Begin(writes))).number?;
        self.names().next_id = next;
        Ok(build)
    }

    /// Nothing comes of it.
    fn end_build(&self, build: &Arc<Build>) {
        let _ = self.call(Job::Build(build.clone(), Step::End));
        self.purge.add(build.fresh.iter().map(|f| f.index.id));
    }

    fn fill_build(&self, build: &Arc<Build>, dir: &Path, stop: impl Fn() -> bool) -> Res<bool> {
        const PAGE: usize = 1 << 10;
        let Build { primary, length, fresh, .. } = &**build;
        let name = usize::from(primary.width);
        let sorter =
            |f: &Fresh| Sorter::new(usize::from(f.index.width) + name, SORTED / fresh.len(), dir);
        let mut sorters: Vec<Sorter> = fresh.iter().map(sorter).collect();
        let mut rows = 0;
        let handle = Handle::default();
        let mut row = vec![0; *length];
        let mut from = primary.prefix.clone();
        let to = past(&primary.prefix).ok_or("an index past the last")?;
        loop {
            if stop() {
                return Ok(false);
            }
            build.sound()?;
            let mut last: Vec<u8> = Vec::new();
            let mut took: Res<()> = Ok(());
            let mut take = |key: &[u8], value: &[u8]| -> Res<()> {
                last.clear();
                last.extend_from_slice(key);
                rows += 1;
                build.give_stored(value, &mut row)?;
                for (one, sorter) in fresh.iter().zip(&mut sorters) {
                    let put = |to: &mut Vec<u8>| {
                        one.columns(&row, to);
                        to.extend_from_slice(&key[primary.prefix.len()..]);
                    };
                    sorter.push(put).map_err(text)?;
                }
                Ok(())
            };
            let keys = self
                .handle(&handle)?
                .scan_range(&from, &to, PAGE, |k, v| {
                    if took.is_ok() {
                        took = take(k, v);
                    }
                })
                .map_err(text)?;
            took?;
            if keys < PAGE {
                break;
            }
            last.push(0);
            from = last;
        }
        drop(handle);
        let most = Cell::new(KEYS_BESIDE);
        for (one, sorter) in fresh.iter().zip(sorters) {
            let mut sorted = sorter.sorted().map_err(text)?;
            let mut record = vec![0; usize::from(one.index.width) + name];
            let all = Due::all(rows);
            let mut count = all.count(&one.index.ends);
            let mut here = 0;
            let mut runs = Records::default();
            let mut open: Vec<u8> = Vec::new();
            let send = |runs: &mut Records| -> Res<bool> {
                let step = Step::Runs(std::mem::take(runs));
                let answer = self.call(Job::Build(build.clone(), step));
                answer.number?;
                build.sound()?;
                let alone = (most.get() * 2).min(KEYS_ALONE);
                most.set(if answer.group > 1 { KEYS_BESIDE } else { alone });
                Ok(stop())
            };
            while sorted.next(&mut record).map_err(text)? {
                let (columns, row) = record.split_at(one.index.width.into());
                if here == 0 || open != columns {
                    let full = runs.ends.len() >= most.get() || runs.size() >= BYTES;
                    if full && send(&mut runs)? {
                        return Ok(false);
                    }
                    if here > 0 {
                        count.key(&open, here);
                    }
                    here = 0;
                    open.clear();
                    open.extend_from_slice(columns);
                    runs.push(&one.index.prefix, columns, |record| record.push(ROWS));
                }
                runs.more(row);
                here += 1;
            }
            if here > 0 {
                count.key(&open, here);
            }
            if !runs.ends.is_empty() && send(&mut runs)? {
                return Ok(false);
            }
            one.index.stats.counted(all, count, true);
        }
        let _ = build.filled.set(());
        Ok(true)
    }

    fn alter(
        &self,
        name: &str,
        table: &Arc<Table>,
        recast: &Option<Recast>,
        build: Option<&Arc<Build>>,
        indexes: &[Source],
        next: Option<u64>,
    ) -> Result<(), Refusal> {
        let failed = |why: &str| Refusal::Failed(why.to_string());
        let _defining = self.defining.lock().unwrap();
        let now = self.table(name).ok_or(Refusal::Absent)?;
        if !Arc::ptr_eq(&now, table) {
            return Err(failed("the table is another by now"));
        }
        // Of what it is to do nothing would come to a new index, and to an old one
        // when its keys are gone.
        self.may_go(table)?;
        if build.is_some_and(|build| build.filled.get().is_none()) {
            return Err(failed("an index is not filled"));
        }
        let mut all: Vec<Index> = Vec::new();
        for source in indexes {
            let index = match *source {
                Source::Old(i) => table.indexes.get(i),
                Source::New(i) => build.and_then(|b| b.fresh.get(i)).map(|f| &f.index),
            };
            let index = index.filter(|index| !all.contains(*index));
            all.push(index.ok_or_else(|| failed("an index that is not there, or twice"))?.clone());
        }
        let fresh = build.map_or(&[][..], |b| &b.fresh);
        if all.first() != Some(table.primary()) || !fresh.iter().all(|f| all.contains(&f.index)) {
            return Err(failed("the primary key is not first, or a new index is left out"));
        }
        let gone: Vec<u32> =
            table.indexes.iter().filter(|i| !all.contains(i)).map(|i| i.id).collect();
        let id = table.primary().id;
        let mut altered = table.altered(all, recast_all(table, recast)?);
        // The rows to be recast end with this very commit.
        let put = if recast.is_some() { Write::PutNumbered } else { Write::Put };
        let mut writes = vec![put(dict::table_key(name), altered.encode())];
        for id in &gone {
            writes.push(Write::Put(dict::dropped_key(*id), vec![1]));
            writes.push(Write::Delete(dict::counts_key(*id)));
        }
        for Fresh { index, .. } in fresh {
            writes.push(Write::Delete(dict::dropped_key(index.id)));
            let saved = index.stats.save(true);
            writes.extend(saved.map(|s| Write::Put(dict::counts_key(index.id), s)));
        }
        if let Some(next) = next {
            writes.push(Write::Put(dict::tally_key(id), altered.tally_from(next)));
        }
        let number = match build {
            Some(build) => self.call(Job::Build(build.clone(), Step::Enter(writes))).number,
            None => self.must_write(writes),
        }?;
        if recast.is_some() {
            altered.layout.set_until(number);
        }
        for index in &mut altered.indexes {
            if fresh.iter().any(|f| f.index.id == index.id) {
                index.born = number;
            }
        }
        if let Some(next) = next {
            altered.go_on_from(next);
        }
        for Fresh { index, .. } in fresh {
            // Nobody has told it what was put while it was filled.
            index.stats.check(&index.ends, altered.rows().max(0) as u64);
        }
        self.names().tables.insert(name.to_string(), Arc::new(altered));
        self.purge.add(gone);
        Ok(())
    }
}

#[cfg(test)]
#[path = "alter/tests.rs"]
mod tests;
