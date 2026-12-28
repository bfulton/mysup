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

use std::ops::Bound;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use supdb::Reader;

use crate::buffer::{Change, NUMBER};
use crate::dict::Table;
use crate::key::{past, Key};
use crate::layout::OWN;
use crate::run::{Run, HAD, HAS};
use crate::store::text;
use crate::trans::{number_of, Stop, There, Trans, Want, SHORT};

/// Keys in the first page of a walk, and in the largest. A page is read whole
/// before its first entry is handed over, so a short walk should not pay for a
/// long one's page.
const FIRST_PAGE: usize = 8;
const MAX_PAGE: usize = 256;
/// The most keys read at once for a walk whose length is known.
const MAX_KNOWN_PAGE: u64 = 4096;

/// How many keys a walk asks for at once.
struct Pace {
    /// In the next page.
    ask: usize,
    /// Keys the walk can still meet in the store, where that is known, and how
    /// many it could at its start.
    left: Option<u64>,
    room: u64,
    /// The last walk that knew its length and came to its end met half the keys
    /// it could. After one that did not, a length says little: ids have gaps.
    dense: bool,
}

impl Pace {
    /// At the start of a walk that can meet `room` keys, or of one of which
    /// that is not known: zero.
    fn start(&mut self, room: u64) {
        self.left = (room > 0).then_some(room);
        self.room = room;
        self.ask = self.page(FIRST_PAGE);
    }

    /// At the turn of a page.
    fn turn(&mut self) {
        self.ask = self.page((self.ask * 4).min(MAX_PAGE));
    }

    /// All that is left, or `careful` keys where that may be more than there
    /// are.
    fn page(&self, careful: usize) -> usize {
        let left = self.left.unwrap_or(u64::MAX);
        let most = if self.dense && self.left.is_some() { MAX_KNOWN_PAGE } else { careful as u64 };
        left.min(most) as usize
    }

    /// The page met `met` keys of the walk's, and `walked` is what `read_page` said:
    /// whether the store can have more.
    fn more(&mut self, met: usize, walked: Option<usize>) -> bool {
        self.left = self.left.map(|left| left.saturating_sub(met as u64));
        let more = walked == Some(self.ask) && self.left != Some(0);
        if let (false, Some(left)) = (more, self.left) {
            // A few keys more or less say nothing.
            if self.room > FIRST_PAGE as u64 {
                self.dense = left <= self.room / 2;
            }
        }
        more
    }
}

/// Up to `ask` keys from `from` on, those below `to` handed to `f`: how many
/// keys were walked, or none where the walk came to `to`.
///
/// supdb walks a range it is told the end of in small pieces, since it cannot
/// tell how far off that is, and a count in one, for which it asks the disk
/// once. What lies past the end in the last page is walked for nothing.
fn read_page(
    reader: &Reader,
    from: &[u8],
    to: &[u8],
    ask: usize,
    mut f: impl FnMut(&[u8], &[u8]),
) -> Result<Option<usize>, Stop> {
    let mut ended = false;
    let keys = reader
        .scan(from, ask, |k, v| {
            ended = ended || k >= to;
            if !ended {
                f(k, v);
            }
        })
        .map_err(text)?;
    Ok((!ended).then_some(keys))
}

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
    index: usize,
    want: Want,
    bytes: Vec<u8>,
    entries: Vec<Entry>,
    at: usize,
    /// Where the next page starts, or none at the walk's end, and where the
    /// walk ends.
    from: Option<Vec<u8>>,
    to: Vec<u8>,
    pace: Pace,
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
    pub fn new(table: Arc<Table>) -> Cursor {
        static CURSORS: AtomicU64 = AtomicU64::new(1);
        Cursor {
            id: CURSORS.fetch_add(1, Ordering::Relaxed),
            to: Vec::new(),
            table,
            index: 0,
            want: Want::PLAIN,
            bytes: Vec::new(),
            entries: Vec::new(),
            at: 0,
            from: None,
            pace: Pace { ask: FIRST_PAGE, left: None, room: 0, dense: true },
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
        self.pace.start(known);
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
        // The greatest of the transaction's own is there, so that the walk
        // ends with it at the latest. Looked for once: there may be many
        // before it that are deleted.
        let length = self.table.indexes[index].key_len();
        let own = trans
            .work
            .buffer
            .range(from, Bound::Excluded(&to))
            .rfind(|(_, change)| !matches!(change, Change::Gone | Change::Entry { has: false, .. }))
            .map(|(key, _)| key[..length].to_vec());
        while let Some(key) = self.greatest(trans, from, &to, own.as_deref())? {
            if trans.killed() {
                return Err(Stop::Killed);
            }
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
    /// store has, or `own` where that is one and greater.
    fn greatest(
        &mut self,
        trans: &mut Trans,
        from: &[u8],
        to: &[u8],
        own: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>, Stop> {
        let (by_view, _) = trans.scans(&self.table, self.index, self.want.lock.is_some())?;
        let length = self.table.indexes[self.index].key_len();
        let own = own.filter(|key| *key < to).map(<[u8]>::to_vec);
        let reader = trans.reader(by_view)?;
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
        race!();
        // The row is now as it will stay. That it still has this key is
        // certain where it is the row that the page's state had: the view's,
        // or one that was committed before the page was read.
        let has = match (trans.get_locked(&self.table, &self.row, out)?, trans.own_entry(run, name))
        {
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
            if trans.work.buffer.get(key).is_some()
                || !trans.still(key, entry.number, self.by_view, self.as_of)?
            {
                let there = trans.get_locked(&self.table, key, out)? != There::Nothing;
                if !there {
                    trans.unlock(self.id);
                }
                return Ok(there);
            }
        }
        if let Some(out) = out {
            self.table.layout.give(entry.number, part(&self.bytes, entry.value), out)?;
        }
        Ok(true)
    }

    /// Read the next page that has something in it. False at the walk's end.
    fn fill(&mut self, trans: &mut Trans) -> Result<bool, Stop> {
        while let Some(from) = self.from.take() {
            self.bytes.clear();
            self.entries.clear();
            self.at = 0;
            (self.by_view, self.as_of) =
                trans.scans(&self.table, self.index, self.want.lock.is_some())?;
            race!();
            let keys = match self.index {
                0 => self.fill_rows(trans, &from)?,
                _ => self.fill_runs(trans, &from)?,
            };
            if let Some(last) = keys {
                self.from = past(&last);
                self.pace.turn();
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
        let mut met = 0;
        let reader = trans.reader(self.by_view)?;
        let keys = read_page(&reader, from, &self.to, self.pace.ask, |k, v| {
            met += 1;
            let Some(number) = number_of(v) else {
                whole = false;
                return;
            };
            let key = push(bytes, k);
            let value = push(bytes, &v[..v.len() - NUMBER]);
            entries.push(Entry { key, value, number });
        })?;
        if !whole {
            return Err(Stop::Damaged(SHORT.to_string()));
        }
        let more = self.pace.more(met, keys);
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
                self.entries.push(Entry { key, value, number: OWN });
            }
        }
        self.entries.extend(page);
        Ok(last)
    }

    /// The keys of a row of this table in all its indexes.
    fn keys(&self, shape: &dyn Shape, image: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let length = |i: usize| self.table.indexes[i].key_len();
        let mut key = vec![0; length(0)];
        let mut runs = vec![0; (1..self.table.indexes.len()).map(length).sum()];
        shape.keys(image, &mut key, &mut runs);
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
        // They say how the transaction differs from the newest state, and the
        // page may be of the view. For a row it has changed that is one: the
        // row was locked in the state that the view has, and stays so.
        let changes = trans.work.buffer.range(from, Bound::Excluded(&self.to[..]));
        let mut own = changes.peekable();
        let (bytes, entries, run) = (&mut self.bytes, &mut self.entries, &mut self.run);
        // The run being read: its key, in the page's bytes.
        let mut current: Option<Span> = None;
        let mut whole = true;
        let mut met = 0;
        let mut end = |bytes: &mut Vec<u8>, run: &mut Run, key: Span| {
            let (at, _) = push(bytes, run.finish());
            for value in (at..bytes.len()).step_by(width) {
                entries.push(Entry { key, value: (value, width), number: 0 });
            }
        };
        // Everything of the transaction's own about runs below `upto`, and
        // about the run that is open.
        macro_rules! own_until {
            ($upto:expr) => {
                while let Some((key, change)) = own.next_if(|(key, _)| $upto(&key[..length])) {
                    let (of, name) = key.split_at(length);
                    if current.map_or(true, |c| part(bytes, c) != of) {
                        if let Some(c) = current {
                            end(bytes, run, c);
                        }
                        current = Some(push(bytes, of));
                        run.begin(width);
                    }
                    run.push_own(
                        if let Change::Entry { has: true, .. } = change { HAS } else { HAD },
                        name,
                    );
                }
            };
        }
        let reader = trans.reader(self.by_view)?;
        let keys = read_page(&reader, from, &self.to, self.pace.ask, |k, v| {
            if current.is_none_or(|c| part(bytes, c) != k) {
                own_until!(|of: &[u8]| of < k);
                if let Some(c) = current {
                    end(bytes, run, c);
                }
                current = Some(push(bytes, k));
                run.begin(width);
                met += 1;
            }
            whole &= k.len() == length && run.push(v);
        })?;
        if !whole {
            return Err(Stop::Damaged("an index holds what is no entry".to_string()));
        }
        let more = self.pace.more(met, keys);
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
    pub fn check(
        &mut self,
        trans: &mut Trans,
        shape: &dyn Shape,
        length: usize,
    ) -> Result<Option<String>, Stop> {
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
                let (key, runs) = self.keys(shape, &image);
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
                if entries.is_multiple_of(LOOK) && trans.killed() {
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
