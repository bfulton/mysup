//! Room on the store's disk that is kept for what must not fail for want of it.
//!
//! An ALTER TABLE that copies ends with two renames and a drop. Where a rename
//! fails the server renames back, and where that fails too the table is there
//! under a name nobody looks for; a drop that fails leaves a table nobody knows
//! of. None of them needs more than a few kilobytes. So a file of this size lies
//! beside supdb's, which pass it over, and is cut shorter by a step where one of
//! them, or the opening of the store after a failure, meets a full disk.
//! Afterwards it takes back what is left.

use std::fs::File;
use std::io::{self, ErrorKind, Seek, SeekFrom, Write};
use std::path::Path;

const NAME: &str = "mysup-reserve";
const WHOLE: u64 = 8 << 20;
const STEP: u64 = 1 << 20;
/// Written at once, and what is lost of the room where that fails.
const BLOCK: usize = 4 << 10;

pub struct Reserve {
    /// None where it cannot be made: then there is none.
    file: Option<File>,
    held: u64,
}

impl Reserve {
    pub fn open(dir: &Path) -> Reserve {
        let path = dir.join(NAME);
        let file = File::options().write(true).create(true).truncate(false).open(path).ok();
        let held = file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
        let mut reserve = Reserve { file, held };
        reserve.fill();
        reserve
    }

    /// Take room up to the whole of it, as far as there is any.
    pub fn fill(&mut self) {
        let Some(file) = self.file.as_mut().filter(|_| self.held < WHOLE) else {
            return;
        };
        if file.seek(SeekFrom::Start(self.held)).is_err() {
            return;
        }
        while self.held < WHOLE && file.write_all(&[0; BLOCK]).is_ok() {
            self.held += BLOCK as u64;
        }
        // Of a block that was written in part.
        let _ = file.set_len(self.held);
    }

    /// Give up some, where `failed` is for want of room. Whether there was any.
    pub fn give(&mut self, failed: &supdb::Error) -> bool {
        let kind = failed.raw_os_error().map(|n| io::Error::from_raw_os_error(n).kind());
        let full = matches!(kind, Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded));
        let Some(file) = self.file.as_ref().filter(|_| full && self.held > 0) else {
            return false;
        };
        let less = self.held.saturating_sub(STEP);
        let given = file.set_len(less).is_ok();
        if given {
            self.held = less;
        }
        given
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
        assert!(!reserve.give(&other));
        for left in (0..8).rev() {
            assert!(reserve.give(&full));
            assert_eq!(long(), left * STEP);
        }
        assert!(!reserve.give(&full), "there is none left");
        reserve.fill();
        assert_eq!(long(), WHOLE);
        assert!(reserve.give(&full));
        drop(reserve);
        Reserve::open(&home.dir);
        assert_eq!(long(), WHOLE);
    }
}
