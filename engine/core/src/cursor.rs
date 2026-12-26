//! A handler's way to a table's rows: one by its primary key, or a walk along
//! an index, forward, by the rows themselves or by the entries of a secondary
//! index and the rows they stand for.
//!
//! A walk reads the store a page at a time and puts the transaction's own
//! changes into each page as it is filled. One that locks its rows locks them
//! one at a time, as they are handed out, and hands out what the row is then.
//!
//! A cursor keeps nothing of a transaction: the server hands its handler from
//! one connection to another.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Bound;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::buffer::{Change, NUMBER};
use crate::dict::Table;
use crate::key::{past, Key};
use crate::run::{Run, HAD, HAS};
use crate::store::text;
use crate::trans::{give, number_of, Stop, There, Trans, Want, SHORT};

/// Keys in the first page of a walk, and in the largest. A page is read whole
/// before its first entry is handed over, so a short walk should not pay for a
/// long one's page.
const FIRST_PAGE: usize = 8;
const MAX_PAGE: usize = 256;
/// The most keys read at once for a walk whose length is known.
const MAX_KNOWN_PAGE: u64 = 4096;

/// A part of the page's bytes.
type Span = (usize, usize);

/// One entry of the page. Of a primary key: its key, its image and the image's
/// number. Of a secondary index: the run's key, and the row's name.
#[derive(Clone, Copy)]
struct Entry {
    key: Span,
    value: Span,
    number: u64,
}

/// What the core cannot tell by itself: the keys of a row.
pub trait Shape {
    /// Of the row with this image, the primary key to `key`, and to `runs` its
    /// keys in the secondary indexes, one behind the other: each with its
    /// index's number in front, and in all just as long as the room for them.
    fn keys(&self, image: &[u8], key: &mut [u8], runs: &mut [u8]);
}

pub struct Cursor {
    /// By which a transaction tells the locks of its cursors apart.
    id: u64,
    table: Arc<Table>,
    shape: Box<dyn Shape>,
    index: usize,
    want: Want,
    bytes: Vec<u8>,
    entries: Vec<Entry>,
    at: usize,
    /// Where the next page starts, or none at the walk's end, and where the
    /// walk ends.
    from: Option<Vec<u8>>,
    to: Vec<u8>,
    /// Keys to ask for in the next page.
    ask: usize,
    /// Keys the walk can still meet in the store, where that is known.
    known: Option<u64>,
    /// The page is of the view, and the last commit known to be in it.
    by_view: bool,
    as_of: u64,
    run: Run,
    spare: Vec<Entry>,
    row: Vec<u8>,
}

/// An entry as it is handed over: the bytes are the cursor's, until it moves.
pub struct Found<'a> {
    /// The index's key, its number in front.
    pub key: &'a [u8],
    /// In a secondary index, the name of the row: its primary key without the
    /// number in front.
    pub name: &'a [u8],
}

fn part(bytes: &[u8], span: Span) -> &[u8] {
    &bytes[span.0..][..span.1]
}

/// `keys` were read of the `ask` asked for: whether the store can have more.
fn more(known: &mut Option<u64>, ask: usize, keys: usize) -> bool {
    if let Some(known) = known {
        *known = known.saturating_sub(keys as u64);
    }
    keys == ask && *known != Some(0)
}

/// The key in the middle between two of the same length, read as numbers: above
/// `low` and below `high`. None where they are neighbours.
fn between(low: &[u8], high: &[u8]) -> Option<Vec<u8>> {
    let mut sum = vec![0; low.len()];
    let mut carry = 0;
    for i in (0..low.len()).rev() {
        carry += u16::from(low[i]) + u16::from(high[i]);
        sum[i] = carry as u8;
        carry >>= 8;
    }
    for byte in &mut sum {
        let whole = carry << 8 | u16::from(*byte);
        *byte = (whole >> 1) as u8;
        carry = whole & 1;
    }
    (sum[..] > *low).then_some(sum)
}

fn push(bytes: &mut Vec<u8>, part: &[u8]) -> Span {
    let at = bytes.len();
    bytes.extend_from_slice(part);
    (at, part.len())
}

impl Cursor {
    pub fn new(table: Arc<Table>, shape: Box<dyn Shape>) -> Cursor {
        static CURSORS: AtomicU64 = AtomicU64::new(1);
        Cursor {
            id: CURSORS.fetch_add(1, Ordering::Relaxed),
            to: Vec::new(),
            table,
            shape,
            index: 0,
            want: Want::PLAIN,
            bytes: Vec::new(),
            entries: Vec::new(),
            at: 0,
            from: None,
            ask: FIRST_PAGE,
            known: None,
            by_view: true,
            as_of: 0,
            run: Run::default(),
            spare: Vec::new(),
            row: Vec::new(),
        }
    }

    pub fn table(&self) -> &Arc<Table> {
        &self.table
    }

    /// The row under a whole primary key, its image to `out`. Whether there is
    /// one.
    pub fn get(
        &mut self,
        trans: &mut Trans,
        key: &[u8],
        want: &Want,
        out: &mut [u8],
    ) -> Result<bool, Stop> {
        trans.get(self.id, &self.table, key, want, out)
    }

    /// The row read last was not wanted: see `Trans::unlock`.
    pub fn unlock(&self, trans: &mut Trans) {
        trans.unlock(self.id);
    }

    /// Stand before the first key at or above `from` and below `to`, or the
    /// index's end where there is no `to`, of the table's index number `index`.
    /// `known`, where it is not zero, is the most keys there can be between the
    /// two.
    pub fn seek(&mut self, index: usize, from: &[u8], to: Option<&[u8]>, known: u64, want: Want) {
        self.stop();
        self.index = index;
        self.want = want;
        self.to.clear();
        match to {
            Some(to) => self.to.extend_from_slice(to),
            None => self.to = past(&self.table.indexes[index].prefix).unwrap_or_default(),
        }
        self.from = Some(from.to_vec());
        self.known = (known > 0).then_some(known);
        self.ask = match known {
            0 => FIRST_PAGE,
            n => n.min(MAX_KNOWN_PAGE) as usize,
        };
    }

    /// Forget where it stands.
    pub fn stop(&mut self) {
        self.bytes.clear();
        self.entries.clear();
        self.at = 0;
        self.from = None;
    }

    /// The next entry, and its row's image to `out` where that is asked for.
    pub fn next(
        &mut self,
        trans: &mut Trans,
        mut out: Option<&mut [u8]>,
    ) -> Result<Option<Found<'_>>, Stop> {
        loop {
            let Some(entry) = self.entries.get(self.at).copied() else {
                if !self.fill(trans)? {
                    return Ok(None);
                }
                continue;
            };
            self.at += 1;
            if self.hand_out(trans, &entry, out.as_deref_mut())? {
                return Ok(Some(self.found(&entry)));
            }
        }
    }

    /// The last entry of an index at or above `from` and below `to`, or the
    /// index's end. The cursor then stands nowhere.
    ///
    /// The store goes forward only, so the last key is found by halving what
    /// lies between the bounds: a step for each bit of the keys at most, each
    /// a look for one key.
    pub fn last(
        &mut self,
        trans: &mut Trans,
        index: usize,
        from: &[u8],
        to: Option<&[u8]>,
        want: Want,
        mut out: Option<&mut [u8]>,
    ) -> Result<Option<Found<'_>>, Stop> {
        self.seek(index, from, to, 0, want);
        let mut to = self.to.clone();
        while let Some(key) = self.greatest(trans, from, &to)? {
            self.seek(index, &key, past(&key).as_deref(), 1, want);
            self.fill(trans)?;
            // Nothing after this: the page is all there is of the key.
            self.from = None;
            while let Some(entry) = self.entries.pop() {
                if self.hand_out(trans, &entry, out.as_deref_mut())? {
                    self.entries.clear();
                    return Ok(Some(self.found(&entry)));
                }
            }
            to = key;
        }
        self.stop();
        Ok(None)
    }

    /// The greatest key of the index at or above `from` and below `to` that the
    /// store has or the transaction has put something under.
    fn greatest(
        &mut self,
        trans: &mut Trans,
        from: &[u8],
        to: &[u8],
    ) -> Result<Option<Vec<u8>>, Stop> {
        let (by_view, _) = trans.scans(&self.table, self.want.lock.is_some())?;
        let length = self.table.indexes[self.index].key_len();
        let own = trans
            .work
            .buffer
            .range(from, Bound::Excluded(to))
            .rfind(|(_, change)| !matches!(change, Change::Gone | Change::Entry { has: false, .. }))
            .map(|(key, _)| key[..length].to_vec());
        let reader = trans.reader(by_view);
        let first = |from: &[u8], to: &[u8]| {
            let mut key: Option<Vec<u8>> = None;
            reader
                .scan_range(from, to, 1, |k, _| {
                    key.get_or_insert_with(|| k.to_vec());
                })
                .map_err(text)?;
            Ok::<_, Stop>(key)
        };
        // The store has `low`, and nothing from `end` on.
        let Some(mut low) = first(from, to)? else {
            return Ok(own);
        };
        let mut end = to.to_vec();
        loop {
            // As long as a key, for the arithmetic only: `end` can be the
            // beginning of the next index, whose keys may be shorter, and
            // then some of them lie below this.
            let mut high = end.clone();
            high.resize(length, 0);
            let Some(middle) = between(&low, &high) else {
                break;
            };
            match first(&middle, &end)? {
                Some(key) => low = key,
                None => end = middle,
            }
        }
        Ok(own.into_iter().chain([low]).max())
    }

    /// An entry as the caller sees it.
    fn found(&self, entry: &Entry) -> Found<'_> {
        let key = part(&self.bytes, entry.key);
        Found {
            key,
            name: match self.index {
                0 => &key[self.table.primary().prefix.len()..],
                _ => part(&self.bytes, entry.value),
            },
        }
    }

    /// Lock an entry of the page and read its row, as was asked. False where it
    /// is not there any more, or not to be waited for.
    fn hand_out(
        &mut self,
        trans: &mut Trans,
        entry: &Entry,
        out: Option<&mut [u8]>,
    ) -> Result<bool, Stop> {
        if self.index == 0 {
            return self.hand_out_row(trans, entry, out);
        }
        let (run, name) = (part(&self.bytes, entry.key), part(&self.bytes, entry.value));
        self.row.clear();
        self.row.extend_from_slice(&self.table.primary().prefix);
        self.row.extend_from_slice(name);
        let Some(mode) = self.want.lock else {
            // Taken out by the transaction itself, since the page was read.
            if trans.own_entry(run, name) == Some(false) {
                return Ok(false);
            }
            let Some(out) = out else {
                return Ok(true);
            };
            if trans.get(self.id, &self.table, &self.row, &self.want, out)? {
                return Ok(true);
            }
            return Err(Stop::Damaged("an index entry without its row".to_string()));
        };
        if !trans.lock(self.id, &self.row, mode, &self.want)? {
            return Ok(false);
        }
        // The row is now as it will stay. That it still has this key is
        // certain where it is the row that the page's state had: the view's,
        // or one that was committed before the page was read.
        let has = match (trans.get_locked(&self.row, out)?, trans.own_entry(run, name)) {
            (There::Nothing, _) => false,
            (_, Some(has)) => has,
            (There::Stored(number), None) if self.by_view || number <= self.as_of => true,
            _ => trans.in_run(run, name)?,
        };
        if !has {
            trans.unlock(self.id);
        }
        Ok(has)
    }

    fn hand_out_row(
        &mut self,
        trans: &mut Trans,
        entry: &Entry,
        out: Option<&mut [u8]>,
    ) -> Result<bool, Stop> {
        let key = part(&self.bytes, entry.key);
        if let Some(mode) = self.want.lock {
            if !trans.lock(self.id, key, mode, &self.want)? {
                return Ok(false);
            }
            if trans.work.buffer.get(key).is_some() || !trans.still(key, entry.number, self.as_of)? {
                let there = trans.get_locked(key, out)? != There::Nothing;
                if !there {
                    trans.unlock(self.id);
                }
                return Ok(there);
            }
        }
        if let Some(out) = out {
            give(part(&self.bytes, entry.value), out)?;
        }
        Ok(true)
    }

    /// Read the next page that has something in it. False at the walk's end.
    fn fill(&mut self, trans: &mut Trans) -> Result<bool, Stop> {
        while let Some(from) = self.from.take() {
            self.bytes.clear();
            self.entries.clear();
            self.at = 0;
            (self.by_view, self.as_of) = trans.scans(&self.table, self.want.lock.is_some())?;
            let keys = match self.index {
                0 => self.fill_rows(trans, &from)?,
                _ => self.fill_runs(trans, &from)?,
            };
            if let Some(last) = keys {
                self.from = past(&last);
                self.ask = match self.known {
                    Some(left) => left.min(MAX_KNOWN_PAGE) as usize,
                    None => (self.ask * 4).min(MAX_PAGE),
                };
            }
            if !self.entries.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// A page of rows. Answers its last key if there may be more behind it.
    fn fill_rows(&mut self, trans: &Trans, from: &[u8]) -> Result<Option<Key>, Stop> {
        let (bytes, entries) = (&mut self.bytes, &mut self.entries);
        let mut whole = true;
        let keys = trans
            .reader(self.by_view)
            .scan_range(from, &self.to, self.ask, |k, v| {
                let Some(number) = number_of(v) else {
                    whole = false;
                    return;
                };
                let key = push(bytes, k);
                let value = push(bytes, &v[..v.len() - NUMBER]);
                entries.push(Entry { key, value, number });
            })
            .map_err(text)?;
        if !whole {
            return Err(Stop::Damaged(SHORT.to_string()));
        }
        let more = more(&mut self.known, self.ask, keys);
        let last = match self.entries.last() {
            Some(last) if more => Some(Key::new(part(&self.bytes, last.key))),
            _ => None,
        };
        // The transaction's own rows of the same part of the table.
        let buffer = &trans.work.buffer;
        let mut own = match &last {
            Some(last) => buffer.range(from, Bound::Included(last)),
            None => buffer.range(from, Bound::Excluded(&self.to)),
        }
        .peekable();
        if own.peek().is_none() {
            return Ok(last);
        }
        std::mem::swap(&mut self.entries, &mut self.spare);
        self.entries.clear();
        let mut page = self.spare.iter().peekable();
        for (key, change) in own {
            while let Some(entry) = page.next_if(|e| part(&self.bytes, e.key) < &key[..]) {
                self.entries.push(*entry);
            }
            // Replaced, or gone.
            page.next_if(|e| part(&self.bytes, e.key) == &key[..]);
            if let Change::Row { .. } = change {
                let key = push(&mut self.bytes, key);
                let value = push(&mut self.bytes, buffer.image(*change));
                self.entries.push(Entry { key, value, number: 0 });
            }
        }
        self.entries.extend(page);
        Ok(last)
    }

    /// The keys of a row of this table in all its indexes.
    fn keys(&self, image: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let length = |i: usize| self.table.indexes[i].key_len();
        let mut key = vec![0; length(0)];
        let mut runs = vec![0; (1..self.table.indexes.len()).map(length).sum()];
        self.shape.keys(image, &mut key, &mut runs);
        (key, runs)
    }

    /// Of a row's keys in the secondary indexes, the one in this index.
    fn own_run<'a>(&self, runs: &'a [u8], index: usize) -> &'a [u8] {
        let at: usize = self.table.indexes[1..index].iter().map(|i| i.key_len()).sum();
        &runs[at..][..self.table.indexes[index].key_len()]
    }

    /// A page of a secondary index: so many runs, each whole. Answers the
    /// last run's key if there may be more behind it.
    fn fill_runs(&mut self, trans: &Trans, from: &[u8]) -> Result<Option<Key>, Stop> {
        let width = usize::from(self.table.primary().width);
        let length = self.table.indexes[self.index].key_len();
        // Rows whose entries are those of their images here and no others,
        // whatever the page's state has.
        let mut rebased: BTreeMap<&[u8], Vec<u8>> = BTreeMap::new();
        if self.by_view {
            let prefix = &self.table.primary().prefix;
            for (key, image) in trans.rebased(prefix) {
                let run = image.map(|image| self.own_run(&self.keys(image).1, self.index).to_vec());
                rebased.insert(&key[prefix.len()..], run.unwrap_or_default());
            }
        }
        let changes = trans.work.buffer.range(from, Bound::Excluded(&self.to[..]));
        let changes = changes.map(|(key, change)| {
            (Cow::Borrowed(&key[..]), matches!(change, Change::Entry { has: true, .. }))
        });
        let own: Box<dyn Iterator<Item = (Cow<'_, [u8]>, bool)>> = if rebased.is_empty() {
            Box::new(changes)
        } else {
            let mut all: BTreeMap<Cow<'_, [u8]>, bool> = changes.collect();
            for (name, run) in &rebased {
                if from <= &run[..] && run[..] < self.to[..] {
                    all.insert([run, *name].concat().into(), true);
                }
            }
            Box::new(all.into_iter())
        };
        let mut own = own.peekable();
        let (bytes, entries, run) = (&mut self.bytes, &mut self.entries, &mut self.run);
        // The run being read: its key, in the page's bytes.
        let mut current: Option<Span> = None;
        let mut whole = true;
        let mut end = |bytes: &mut Vec<u8>, run: &mut Run, key: Span| {
            let at = bytes.len();
            for name in run.finish().chunks_exact(width) {
                if rebased.get(name).is_some_and(|of| of[..] != *part(bytes, key)) {
                    continue;
                }
                bytes.extend_from_slice(name);
            }
            for value in (at..bytes.len()).step_by(width) {
                entries.push(Entry { key, value: (value, width), number: 0 });
            }
        };
        // Everything of the transaction's own about runs below `upto`, and
        // about the run that is open.
        macro_rules! own_until {
            ($upto:expr) => {
                while let Some((key, has)) = own.next_if(|(key, _)| $upto(&key[..length])) {
                    let (of, name) = key.split_at(length);
                    if current.map_or(true, |c| part(bytes, c) != of) {
                        if let Some(c) = current {
                            end(bytes, run, c);
                        }
                        current = Some(push(bytes, of));
                        run.begin(width);
                    }
                    run.push_own(if has { HAS } else { HAD }, name);
                }
            };
        }
        let keys = trans
            .reader(self.by_view)
            .scan_range(from, &self.to, self.ask, |k, v| {
                if current.map_or(true, |c| part(bytes, c) != k) {
                    own_until!(|of: &[u8]| of < k);
                    if let Some(c) = current {
                        end(bytes, run, c);
                    }
                    current = Some(push(bytes, k));
                    run.begin(width);
                }
                whole &= k.len() == length && run.push(v);
            })
            .map_err(text)?;
        if !whole {
            return Err(Stop::Damaged("an index holds what is no entry".to_string()));
        }
        let more = more(&mut self.known, self.ask, keys);
        let last = match current {
            Some(c) if more => Some(Key::new(part(bytes, c))),
            _ => None,
        };
        match &last {
            Some(last) => own_until!(|of: &[u8]| of <= &last[..]),
            None => own_until!(|_: &[u8]| true),
        }
        if let Some(c) = current {
            end(bytes, run, c);
        }
        Ok(last)
    }

    /// Compare every row with every index in one state of the store, the
    /// transaction's: answers what is wrong first. `length` is a row's.
    pub fn check(&mut self, trans: &mut Trans, length: usize) -> Result<Option<String>, Stop> {
        const LOOK: u64 = 1 << 10;
        let mut image = vec![0; length];
        let mut rows = 0u64;
        for index in 0..self.table.indexes.len() {
            let from = self.table.indexes[index].prefix.clone();
            self.seek(index, &from, None, 0, Want::PLAIN);
            let mut entries = 0u64;
            let mut at = Vec::new();
            loop {
                match self.next(trans, Some(&mut image)) {
                    Ok(None) => break,
                    Ok(Some(found)) => at = [found.key, found.name].concat(),
                    Err(Stop::Damaged(why)) => {
                        return Ok(Some(format!("index {index}, after key {at:02x?}: {why}")));
                    }
                    Err(other) => return Err(other),
                }
                let (key, runs) = self.keys(&image);
                let name = &key[self.table.primary().prefix.len()..];
                let own = match index {
                    0 => [&key[..], name].concat(),
                    _ => [self.own_run(&runs, index), name].concat(),
                };
                if own != at {
                    let why = format!("index {index}: under {at:02x?} is the row of {own:02x?}");
                    return Ok(Some(why));
                }
                entries += 1;
                if entries % LOOK == 0 && trans.killed() {
                    return Err(Stop::Killed);
                }
            }
            // No row is twice in an index, and each entry is a row's: so if
            // there are as many of them as rows, none is missing.
            if index == 0 {
                rows = entries;
            } else if entries != rows {
                let why = format!("index {index} has {entries} entries for {rows} rows");
                return Ok(Some(why));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
