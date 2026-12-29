//! Room on the store's disk that is kept for what must not fail for want of it.
//!
//! An ALTER TABLE that copies ends with two renames and a drop. Where a rename
//! fails the server renames back, and where that fails too the table is there
//! under a name nobody looks for; a drop that fails leaves a table nobody knows
//! of. None of them needs more than a few kilobytes. And whoever has prepared a
//! transaction is promised its commit, which writes all its changes once more.
//!
//! So a file lies beside supdb's, which pass it over, and is cut shorter where one
//! of those, or the opening of the store after a failure, meets a full disk.
//! Afterwards it takes back what is left. It has a size for all that is small, and
//! grows with what is promised beyond that.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::path::Path;

const NAME: &str = "mysup-reserve";
const WHOLE: u64 = 8 << 20;
const STEP: u64 = 1 << 20;
/// Of the whole, what is for transactions that are prepared: together they can
/// be this large before the file grows.
const SMALL: u64 = 4 << 20;
/// The least that is taken at once.
const LEAST: u64 = 4 << 10;

fn is_full(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::StorageFull | ErrorKind::QuotaExceeded)
}

/// Have the disk set room aside for these bytes of the file.
fn take(file: &File, at: u64, bytes: u64) -> io::Result<()> {
    // SAFETY: the file is open, and nothing of this process is touched.
    let done = unsafe { libc::fallocate(file.as_raw_fd(), 0, at as i64, bytes as i64) };
    if done == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if !matches!(e.raw_os_error(), Some(libc::EOPNOTSUPP | libc::ENOSYS)) {
        return Err(e);
    }
    // A file system that cannot.
    (at..at + bytes)
        .step_by(LEAST as usize)
        .try_for_each(|at| file.write_all_at(&[0; LEAST as usize], at))
}

pub struct Reserve {
    /// None where it cannot be made: then there is none.
    file: Option<File>,
    held: u64,
    /// What the commits of prepared transactions will write.
    promised: u64,
}

impl Reserve {
    pub fn open(dir: &Path) -> Reserve {
        let path = dir.join(NAME);
        let file = File::options().write(true).create(true).truncate(false).open(path).ok();
        let held = file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
        let mut reserve = Reserve { file, held, promised: 0 };
        reserve.fill();
        reserve
    }

    fn whole(&self) -> u64 {
        WHOLE + self.promised.saturating_sub(SMALL)
    }

    /// Whether nothing of it was given, or it has come back.
    pub fn is_whole(&self) -> bool {
        self.held >= self.whole()
    }

    /// Take room up to the whole of it, as far as there is any.
    pub fn fill(&mut self) {
        let whole = self.whole();
        let Some(file) = self.file.as_ref().filter(|_| self.held < whole) else {
            return;
        };
        let short = |held: u64| whole.saturating_sub(held).next_multiple_of(LEAST);
        let mut more = short(self.held);
        while more > 0 {
            match take(file, self.held, more) {
                Ok(()) => {
                    self.held += more;
                    more = more.min(short(self.held));
                }
                Err(e) => {
                    // Of what it got before it failed.
                    let _ = file.set_len(self.held);
                    more = if is_full(e.kind()) { more / 2 / LEAST * LEAST } else { 0 };
                }
            }
        }
    }

    /// Keep room for a commit that will write so many bytes. False where there is
    /// none: then nothing is promised.
    pub fn promise(&mut self, bytes: u64) -> bool {
        self.promised(bytes);
        let kept = self.promised <= SMALL || self.held >= self.whole();
        if !kept {
            self.keep(bytes);
        }
        kept
    }

    /// The same of a commit that was promised already.
    pub fn promised(&mut self, bytes: u64) {
        self.promised += bytes;
        if self.promised > SMALL {
            self.fill();
        }
    }

    /// That commit is made, or is not to be.
    pub fn keep(&mut self, bytes: u64) {
        debug_assert!(self.promised >= bytes);
        self.promised = self.promised.saturating_sub(bytes);
        self.cut(self.whole());
    }

    /// What is promised, in all.
    #[cfg(test)]
    pub fn in_all(&self) -> u64 {
        self.promised
    }

    /// Go on as where the file cannot be made.
    #[cfg(test)]
    pub fn lose(&mut self) {
        (self.file, self.held) = (None, 0);
    }

    /// Make the file no longer than this. Whether it was.
    fn cut(&mut self, to: u64) -> bool {
        let long = self.held > to;
        let cut = long && self.file.as_ref().is_some_and(|f| f.set_len(to).is_ok());
        if cut {
            self.held = to;
        }
        cut
    }

    /// Give up some, `least` of it where there is as much, if `failed` is for want
    /// of room. Whether there was any.
    pub fn give(&mut self, failed: &supdb::Error, least: u64) -> bool {
        let kind = failed.raw_os_error().map(|n| io::Error::from_raw_os_error(n).kind());
        kind.is_some_and(is_full) && self.cut(self.held.saturating_sub(least.max(STEP)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Home;

    #[test]
    fn room_is_given_a_step_at_a_time_and_taken_back() {
        let home = Home::new("reserve");
        let long = || home.dir.join(NAME).metadata().unwrap().len();
        assert_eq!(long(), WHOLE);
        let mut reserve = Reserve::open(&home.dir);
        let full = supdb::Error::from(io::Error::from_raw_os_error(28));
        let other = supdb::Error::from(io::Error::from_raw_os_error(5));
        assert!(!reserve.give(&other, 0));
        for left in (0..8).rev() {
            assert!(reserve.give(&full, 0));
            assert_eq!(long(), left * STEP);
        }
        assert!(!reserve.give(&full, 0), "there is none left");
        reserve.fill();
        assert_eq!(long(), WHOLE);
        assert!(reserve.give(&full, 0));
        drop(reserve);
        Reserve::open(&home.dir);
        assert_eq!(long(), WHOLE);
    }

    #[test]
    fn it_grows_with_what_is_promised() {
        let home = Home::new("promised");
        let long = || home.dir.join(NAME).metadata().unwrap().len();
        let mut reserve = Reserve::open(&home.dir);
        let near = |to: u64| (to..to + LEAST).contains(&long());
        for _ in 0..4 {
            assert!(reserve.promise(1 << 20));
            assert!(near(WHOLE), "small ones have their room in it");
        }
        assert!(reserve.promise((10 << 20) + 77));
        assert!(near(WHOLE + (10 << 20) + 77), "{}", long());
        // As much as is needed at once.
        let full = supdb::Error::from(io::Error::from_raw_os_error(28));
        assert!(reserve.give(&full, 9 << 20));
        assert!(near(WHOLE + (1 << 20) + 77), "{}", long());
        reserve.fill();
        reserve.keep((10 << 20) + 77);
        assert!(near(WHOLE), "{}", long());
        for _ in 0..4 {
            reserve.keep(1 << 20);
        }
        assert_eq!(reserve.promised, 0);
        assert!(near(WHOLE));
        // Where there is no file there is no promise of more than is small.
        reserve.lose();
        assert!(reserve.promise(SMALL));
        assert!(!reserve.promise(5 << 20));
        assert_eq!(reserve.promised, SMALL);
    }
}
