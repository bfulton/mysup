//! More records than memory has room for, all of one length, put in order: a
//! part at a time in memory, each part to a file that has no name, and then all
//! parts read at once.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Bytes read of one part at a time, at least.
const PIECE: usize = 16 << 10;
/// Bytes of a record's place in the order.
const PLACE: usize = std::mem::size_of::<Place>();

/// What a record begins with, as a number, and where it is: most pairs are told
/// apart without a look at the records.
type Place = (u64, u32);

pub struct Sorter {
    width: usize,
    /// Records in memory, at most.
    most: usize,
    bytes: Vec<u8>,
    order: Vec<Place>,
    dir: PathBuf,
    file: Option<File>,
    /// Where each part in the file ends.
    ends: Vec<u64>,
}

/// A file that is gone when it is closed, however that comes.
fn nameless(dir: &Path) -> io::Result<File> {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true).mode(0o600);
    loop {
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("mysup-sort-{}-{n}", std::process::id()));
        match options.open(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            file => {
                let file = file?;
                std::fs::remove_file(&path)?;
                return Ok(file);
            }
        }
    }
}

fn front(record: &[u8]) -> u64 {
    let mut word = [0; 8];
    let n = record.len().min(8);
    word[..n].copy_from_slice(&record[..n]);
    u64::from_be_bytes(word)
}

impl Sorter {
    /// For records of `width` bytes, of which about `room` bytes are in memory
    /// and the others in a file in `dir`.
    pub fn new(width: usize, room: usize, dir: &Path) -> Sorter {
        assert!(width > 0);
        Sorter {
            width,
            most: (room / (width + PLACE)).clamp(1, u32::MAX as usize),
            bytes: Vec::new(),
            order: Vec::new(),
            dir: dir.to_path_buf(),
            file: None,
            ends: Vec::new(),
        }
    }

    /// One more record, of which `write` puts every byte.
    pub fn push(&mut self, write: impl FnOnce(&mut Vec<u8>)) -> io::Result<()> {
        if self.order.len() == self.most {
            self.spill()?;
        }
        let at = self.bytes.len();
        write(&mut self.bytes);
        debug_assert_eq!(self.bytes.len(), at + self.width);
        self.order.push((front(&self.bytes[at..]), self.order.len() as u32));
        Ok(())
    }

    fn sort(&mut self) {
        let (bytes, width) = (&self.bytes, self.width);
        let record = |p: &Place| &bytes[p.1 as usize * width..][..width];
        self.order.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| record(a).cmp(record(b))));
    }

    fn spill(&mut self) -> io::Result<()> {
        self.sort();
        let file = match &mut self.file {
            Some(file) => file,
            None => self.file.insert(nameless(&self.dir)?),
        };
        let mut out = io::BufWriter::with_capacity(1 << 20, file);
        for (_, i) in &self.order {
            out.write_all(&self.bytes[*i as usize * self.width..][..self.width])?;
        }
        out.flush()?;
        let before = self.ends.last().copied().unwrap_or(0);
        self.ends.push(before + self.bytes.len() as u64);
        self.order.clear();
        self.bytes.clear();
        Ok(())
    }

    /// Every record, in order.
    pub fn sorted(mut self) -> io::Result<Sorted> {
        if self.file.is_some() && !self.order.is_empty() {
            self.spill()?;
        }
        let Some(file) = self.file.take() else {
            self.sort();
            return Ok(Sorted { width: self.width, from: From::Memory(self.bytes, self.order, 0) });
        };
        let room = self.most * (self.width + PLACE) / self.ends.len();
        let piece = (room.max(PIECE) / self.width).max(1) * self.width;
        let mut at = 0;
        let mut parts = Vec::with_capacity(self.ends.len());
        for end in &self.ends {
            let mut part = Part { at, end: *end, bytes: Vec::new(), next: 0 };
            part.fill(&file, piece)?;
            parts.push(part);
            at = *end;
        }
        let mut merge = Merge { file, piece, parts, heap: Vec::new() };
        merge.heap = (0..merge.parts.len()).collect();
        for i in (0..merge.heap.len() / 2).rev() {
            merge.sink(i, self.width);
        }
        Ok(Sorted { width: self.width, from: From::File(merge) })
    }
}

/// Records in order, one after another.
pub struct Sorted {
    width: usize,
    from: From,
}

enum From {
    Memory(Vec<u8>, Vec<Place>, usize),
    File(Merge),
}

struct Part {
    /// What of the file is not read yet.
    at: u64,
    end: u64,
    bytes: Vec<u8>,
    next: usize,
}

impl Part {
    fn fill(&mut self, file: &File, piece: usize) -> io::Result<()> {
        let n = (self.end - self.at).min(piece as u64) as usize;
        self.bytes.resize(n, 0);
        file.read_exact_at(&mut self.bytes, self.at)?;
        self.at += n as u64;
        self.next = 0;
        Ok(())
    }

    fn record(&self, width: usize) -> &[u8] {
        &self.bytes[self.next..self.next + width]
    }
}

struct Merge {
    file: File,
    piece: usize,
    parts: Vec<Part>,
    /// Parts that have a record left, the least of those on top.
    heap: Vec<usize>,
}

impl Merge {
    fn sink(&mut self, mut i: usize, width: usize) {
        let below = |a: usize, b: usize| self.parts[a].record(width) < self.parts[b].record(width);
        loop {
            let mut least = i;
            for child in [2 * i + 1, 2 * i + 2] {
                if child < self.heap.len() && below(self.heap[child], self.heap[least]) {
                    least = child;
                }
            }
            if least == i {
                return;
            }
            self.heap.swap(i, least);
            i = least;
        }
    }
}

impl Sorted {
    /// The next record to `out`, which is as long. False where there is none.
    pub fn next(&mut self, out: &mut [u8]) -> io::Result<bool> {
        let width = self.width;
        match &mut self.from {
            From::Memory(bytes, order, next) => {
                let Some((_, i)) = order.get(*next) else {
                    return Ok(false);
                };
                out.copy_from_slice(&bytes[*i as usize * width..][..width]);
                *next += 1;
            }
            From::File(merge) => {
                let Some(top) = merge.heap.first().copied() else {
                    return Ok(false);
                };
                let part = &mut merge.parts[top];
                out.copy_from_slice(part.record(width));
                part.next += width;
                if part.next == part.bytes.len() {
                    part.fill(&merge.file, merge.piece)?;
                }
                if part.bytes.is_empty() {
                    merge.heap.swap_remove(0);
                }
                if !merge.heap.is_empty() {
                    merge.sink(0, width);
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dice;

    #[test]
    fn records_come_back_in_order() {
        let dir = std::env::temp_dir();
        let mut dice = Dice::new(5);
        // From all in memory to a part for each record or two.
        for (n, width, room) in [
            (0, 4, 1 << 20),
            (1, 1, 0),
            (5_000, 3, 1 << 20),
            (5_000, 12, 1 << 20),
            (5_000, 12, 20_000),
            (4_096, 16, 512 * 32),
            (300, 20, 72),
            (300, 20, 0),
        ] {
            let mut sorter = Sorter::new(width, room, &dir);
            let mut all = Vec::new();
            for _ in 0..n {
                // Few values, so that many are alike in what they begin with.
                let record: Vec<u8> = (0..width).map(|_| dice.roll(3) as u8 * 127).collect();
                sorter.push(|to| to.extend_from_slice(&record)).unwrap();
                all.push(record);
            }
            all.sort();
            let mut sorted = sorter.sorted().unwrap();
            let in_file = matches!(sorted.from, From::File(_));
            assert_eq!(in_file, n * (width + PLACE) > room && n > 1, "{n} {width} {room}");
            let mut out = vec![0; width];
            for (i, record) in all.iter().enumerate() {
                assert!(sorted.next(&mut out).unwrap());
                assert_eq!(&out, record, "{i} of {n}, {width} bytes, room {room}");
            }
            assert!(!sorted.next(&mut out).unwrap());
            assert!(!sorted.next(&mut out).unwrap());
        }
    }

    #[test]
    fn a_directory_that_is_not_there_is_an_error() {
        let mut sorter = Sorter::new(4, 0, Path::new("/nowhere"));
        sorter.push(|to| to.extend_from_slice(&[1; 4])).unwrap();
        assert!(sorter.push(|to| to.extend_from_slice(&[1; 4])).is_err());
    }
}
