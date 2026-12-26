//! What the threads tried, and what they were told.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use crate::testing::Small;

pub const WRITERS: u32 = 4;
/// Rows that everybody raises, by their numbers.
pub const HOT: std::ops::Range<u32> = 1_000_000..1_000_004;
/// A writer's own rows begin here; below are the rows that say how far it is.
pub const FIRST: u32 = 100;

/// A row's place: the table, `A` or `B`, and its number.
pub type Place = (usize, u32);
pub type Rows = BTreeMap<Place, Small>;

/// Who changes a row.
pub fn writer_of(id: u32) -> u32 {
    if id < FIRST {
        id
    } else {
        (id - FIRST) % WRITERS
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answer {
    None,
    /// `true` where it came before the power went.
    Done(bool),
    Failed(bool),
}

/// A commit that a writer asked for.
pub struct Try {
    pub rows: BTreeMap<Place, Option<Small>>,
    pub answer: Answer,
}

/// How often a hot row was raised: commits asked for, done, and done before
/// the power went.
#[derive(Default)]
pub struct Raised {
    pub tried: AtomicU64,
    pub done: AtomicU64,
    pub sure: AtomicU64,
}

/// The tables that come and go, each with how many rows it has.
pub type Tables = BTreeMap<String, u32>;

/// The states those tables were to go through. The last answer from before
/// the power went was of state `sure`.
pub struct Defined {
    pub states: Vec<Tables>,
    pub sure: usize,
    /// A statement failed after the power went: any state from `sure` on.
    pub unclear: bool,
}

pub struct Journal {
    pub tries: Vec<Mutex<Vec<Try>>>,
    pub raised: Vec<Raised>,
    pub defined: Mutex<Defined>,
    /// Rows of table `C`, whose numbers it gives itself.
    pub numbers: Mutex<BTreeMap<u32, Answer>>,
    /// The power is gone.
    pub cut: Arc<AtomicBool>,
    /// Calls may fail.
    pub faulty: bool,
    pub stop: AtomicBool,
    counts: Mutex<BTreeMap<&'static str, u64>>,
}

impl Journal {
    pub fn new(cut: Arc<AtomicBool>, faulty: bool) -> Journal {
        Journal {
            tries: (0..WRITERS).map(|_| Mutex::default()).collect(),
            raised: HOT.map(|_| Raised::default()).collect(),
            defined: Mutex::new(Defined { states: vec![Tables::new()], sure: 0, unclear: false }),
            numbers: Mutex::default(),
            cut,
            faulty,
            stop: AtomicBool::new(false),
            counts: Mutex::default(),
        }
    }

    pub fn over(&self) -> bool {
        self.stop.load(SeqCst)
    }

    /// Note an answer, which has just come.
    pub fn answer<E: std::fmt::Debug>(&self, result: Result<(), E>) -> Answer {
        let before = !self.cut.load(SeqCst);
        match result {
            Ok(()) => {
                self.count("commits");
                Answer::Done(before)
            }
            Err(why) => {
                self.failed("a commit", &why);
                Answer::Failed(before)
            }
        }
    }

    /// Something failed: only where calls may.
    pub fn failed(&self, what: &str, why: &dyn std::fmt::Debug) {
        if !self.faulty {
            wrong!("{what} failed: {why:?}");
        }
        self.count("failures");
    }

    pub fn count(&self, what: &'static str) {
        *self.counts.lock().unwrap().entry(what).or_default() += 1;
    }

    pub fn counted(&self, what: &str) -> u64 {
        self.counts.lock().unwrap().get(what).copied().unwrap_or(0)
    }

    pub fn counts(&self) -> String {
        let counts = self.counts.lock().unwrap();
        counts.iter().map(|(what, n)| format!("{what}={n}")).collect::<Vec<_>>().join(" ")
    }
}
