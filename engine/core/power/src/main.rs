//! Power cuts and failing disks under MySup's core.
//!
//!     cargo run --release -- [SECONDS=50] [SEED]     rounds, several at a time
//!     cargo run --release -- cut|fault|birth|answer SEED    one of them
//!
//! In a round thirteen threads work on one store. Writers change rows of their own
//! in two tables at once, some of them by the hundred; others all raise the same
//! few rows; one inserts under numbers of the table's; one makes, fills, renames,
//! alters and drops tables, and counts their indexes; one puts new indexes in the place
//! of old ones beside those who write; two hold views, and read them again and again. Half of the
//! commits are in two phases, with a log beside the store as a server has one, and
//! one thread has the store sync now and then and forgets what the log had. Or, in
//! every other round, the log is in the store (`logged`): every commit writes a group
//! to it, some for another engine too, one thread purges it, and two follow it. Then, by
//! supdb's own file layer for tests (`tests/cutfs` in its repository):
//!
//! - `cut`: at some step of the store the power goes. What no sync had covered is
//!   gone or torn. The store is opened on what is left.
//! - `fault`: for a while the disk is full, or fails, or no file can be opened, for
//!   one kind of call on one kind of file; this many times over, with a cut at the
//!   end of some rounds. A failed commit must not have happened, nobody may be
//!   answered wrongly meanwhile, and once the disk is well everybody goes on.
//! - `birth`: the power goes at each step of a new store's making.
//! - `answer`: one after another each kind of thing is done that is to last, with nobody
//!   else at work, and the power goes as soon as it is answered.
//!
//! Everything answered has to be there, everything that failed must not, every
//! transaction whole; each index and each count as its table's rows have it; no key
//! that belongs to nothing. A log in the store has just what the tables have, and all
//! that somebody has read from it before the power went.

// Of the core not everything is used here.
#![allow(dead_code)]

/// A place where what other threads do can fall between two steps, as in the
/// core's own tests.
macro_rules! race {
    () => {
        crate::testing::pause();
    };
}

/// Say what is wrong, and end.
macro_rules! wrong {
    ($($t:tt)*) => {{
        println!("WRONG {}", format!($($t)*));
        std::process::exit(1)
    }};
}

mod check;
mod journal;
mod logged;
mod work;

// supdb's `tests/cutfs`, wherever cargo has put it.
include!(concat!(env!("OUT_DIR"), "/cutfs.rs"));

#[path = "../../src/blocks.rs"]
mod blocks;
#[path = "../../src/buffer.rs"]
mod buffer;
#[path = "../../src/cursor.rs"]
mod cursor;
#[path = "../../src/dict.rs"]
mod dict;
#[path = "../../src/key.rs"]
mod key;
#[path = "../../src/layout.rs"]
mod layout;
#[path = "../../src/locks.rs"]
mod locks;
#[path = "../../src/prepared.rs"]
mod prepared;
#[path = "../../src/queue.rs"]
mod queue;
#[path = "../../src/reserve.rs"]
mod reserve;
#[path = "../../src/run.rs"]
mod run;
#[path = "../../src/sorter.rs"]
mod sorter;
#[path = "../../src/stats.rs"]
mod stats;
#[path = "../../src/store.rs"]
mod store;
#[path = "../../src/testing.rs"]
mod testing;
#[path = "../../src/trans.rs"]
mod trans;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use journal::Journal;
use logged::InStore;
use store::{Host, Level, Store};
use testing::{Dice, ENDS};

/// What the store says to the server.
struct Server;

impl Host for Server {
    fn log(&self, _: Level, message: &str) {
        println!("said: {message}");
    }
    fn die(&self, message: &str) {
        wrong!("the server is stopped: {message}");
    }
}

fn options(dice: &mut Dice) -> supdb::Options {
    // Small, so that a round sees seals, merges and partitions.
    let (seal, partition) = if dice.one_in(3) { (8, 20) } else { (32, 64) };
    supdb::Options {
        seal_bytes: seal << 10,
        partition_bytes: Some(partition << 10),
        ..store::fixed_options()
    }
}

fn open(dir: &Path, options: &supdb::Options, what: &str) -> Arc<Store> {
    Store::open(dir, options.clone(), Arc::new(Server))
        .unwrap_or_else(|why| wrong!("{what}: the store does not open: {why}"))
}

/// Where the log is in this round.
fn begin_log(store: &Store, seed: u64) -> Option<InStore> {
    (seed / 2 % 2 == 1).then(|| {
        store.log_most(FILE);
        InStore::begin(store)
    })
}

/// The largest a file of it becomes.
const FILE: u64 = 100_000;

fn some_mode(dice: &mut Dice) -> cutfs::Mode {
    if dice.one_in(3) {
        cutfs::Mode::Drop
    } else {
        cutfs::Mode::Tear(dice.roll(1 << 40))
    }
}

/// The power goes at some step of the work.
fn cut(root: &Path, seed: u64) {
    let mut dice = Dice::new(seed);
    let options = options(&mut dice);
    let session = cutfs::watch(&[root]);
    let dir = root.join("store");
    let store = open(&dir, &options, "new");
    work::make(&store);
    let j = Journal::new(session.flag(), false, begin_log(&store, seed));
    session.cut_at(session.steps() + 1 + dice.roll(6_000));
    let began = Instant::now();
    work::work(&store, &j, seed, || {
        while !session.taken() && began.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    store.crash();
    drop(store);
    if !session.taken() {
        wrong!("the power did not go: {} steps", session.steps());
    }
    let what = format!("cut at {:?}", session.cut_step());
    session.restore(some_mode(&mut dice));
    let store = open(&dir, &options, &what);
    check::recover(&store, &j, true, &what);
    check::check(&store, &j, true, &what);
    check::purged(&store, &what);
    check::check(&store, &j, true, &format!("{what}, after the purge"));
    logged::anew(&store, &j, &what);
    store.close().unwrap_or_else(|why| wrong!("{what}: {why}"));
    drop(store);
    let store = open(&dir, &options, &what);
    check::check(&store, &j, true, &format!("{what}, opened again"));
    println!("{}", j.counts());
}

/// The power goes at each step of a new store's making, one after another.
fn birth(root: &Path, seed: u64) {
    let mut dice = Dice::new(seed);
    let options = options(&mut dice);
    for step in 1.. {
        let dir = root.join(format!("{step}"));
        std::fs::create_dir(&dir).unwrap();
        let session = cutfs::watch(&[&dir]);
        session.cut_at(step);
        let store = open(&dir.join("store"), &options, "new");
        store.create("A", &ENDS, 1, false).unwrap();
        store.log_flush(&[7; 8]).unwrap();
        store.crash();
        drop(store);
        if !session.taken() {
            println!("births={step}");
            return;
        }
        let what = format!("born, cut at {:?}", session.cut_step());
        session.restore(some_mode(&mut dice));
        drop(session);
        let store = open(&dir.join("store"), &options, &what);
        if store.table("A").is_none() {
            store.create("A", &ENDS, 1, false).unwrap_or_else(|why| wrong!("{what}: {why:?}"));
        }
        if !store.log_begun() {
            store.log_flush(&[7; 8]).unwrap_or_else(|why| wrong!("{what}: {why}"));
        }
        if store.log_files().len() != 1 || store.log_first_state() != Ok(vec![7; 8]) {
            wrong!("{what}: the log has {:?}", store.log_files());
        }
        store.close().unwrap_or_else(|why| wrong!("{what}: {why}"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// What was answered is there, though the power goes at that very moment.
fn answer(root: &Path, _: u64) {
    let mut n = 0;
    for (what, done, look) in work::ANSWERS.iter().chain(logged::ANSWERS) {
        n += 1;
        let options = store::fixed_options();
        let dir = root.join(format!("{n}"));
        std::fs::create_dir(&dir).unwrap();
        let session = cutfs::watch(&[&dir]);
        let store = open(&dir.join("store"), &options, "new");
        work::make(&store);
        done(&store);
        session.cut_now();
        store.crash();
        drop(store);
        session.restore(cutfs::Mode::Drop);
        drop(session);
        let store = open(&dir.join("store"), &options, what);
        if !look(&store) {
            wrong!("{what} was answered, and is not there after the power went");
        }
        store.close().unwrap_or_else(|why| wrong!("{what}: {why}"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    println!("answers={n}");
}

/// Calls that fail for a while.
struct Rule {
    calls: &'static [&'static str],
    files: Files,
    errno: i32,
    /// So many go well first, and so many fail then.
    skip: u64,
    most: u64,
}

#[derive(Debug, Clone, Copy)]
enum Files {
    Log,
    Manifest,
    /// supdb's ordered indexes, which it writes without a sync.
    Indexes,
    Others,
    /// The two before this.
    Data,
    All,
}

impl Files {
    fn have(self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let log = name.starts_with("wal-") || name.starts_with("spare");
        let manifest = name.contains("manifest");
        let index = name.ends_with(".oidx");
        match self {
            Files::Log => log,
            Files::Manifest => manifest,
            Files::Indexes => index,
            Files::Others => !log && !manifest && !index,
            Files::Data => !log && !manifest,
            Files::All => true,
        }
    }
}

const OPENS: &[&str] = &["create", "open"];
const WRITES: &[&str] = &["write", "truncate", "falloc"];
const SYNCS: &[&str] = &["sync"];
const NAMES: &[&str] = &["rename", "link"];
const ANY: &[&str] = &["create", "open", "write", "truncate", "falloc", "sync"];

impl Rule {
    /// `aimed` at what an open again reads: files that a failed sync has cost
    /// their pages, with readers at work in them.
    fn some(dice: &mut Dice, long: bool, aimed: bool) -> Rule {
        if aimed {
            let (skip, most) = (dice.roll(4), if long { u64::MAX } else { 2 + dice.roll(8) });
            return Rule { calls: SYNCS, files: Files::Data, errno: libc::EIO, skip, most };
        }
        let calls = [OPENS, WRITES, SYNCS, NAMES, ANY][dice.roll(5) as usize];
        let kinds =
            [Files::Log, Files::Manifest, Files::Indexes, Files::Others, Files::All, Files::All];
        let errno = match dice.roll(3) {
            0 => libc::EIO,
            1 if calls == OPENS => libc::EMFILE,
            _ => libc::ENOSPC,
        };
        Rule {
            calls,
            files: kinds[dice.roll(6) as usize],
            errno,
            skip: dice.roll(8),
            most: if long { u64::MAX } else { 1 + dice.roll(6) },
        }
    }

    fn fails(&mut self, call: &str, path: &Path) -> bool {
        if self.most == 0 || !self.files.have(path) || !self.calls.iter().any(|c| call.contains(c))
        {
            return false;
        }
        if self.skip > 0 {
            self.skip -= 1;
            return false;
        }
        self.most -= 1;
        true
    }
}

/// The disk fails now and then, for a call or for a second.
fn fault(root: &Path, seed: u64) {
    let mut dice = Dice::new(seed);
    let options = options(&mut dice);
    let session = cutfs::watch(&[root]);
    let dir = root.join("store");
    let store = open(&dir, &options, "new");
    work::make(&store);
    let j = Journal::new(session.flag(), true, begin_log(&store, seed));
    let rule: Arc<Mutex<Option<Rule>>> = Arc::default();
    let hits = Arc::new(Mutex::new(0u64));
    let (the, count) = (rule.clone(), hits.clone());
    session.fault(Box::new(move |call, path| {
        let mut rule = the.lock().unwrap();
        let rule = rule.as_mut()?;
        rule.fails(call, path).then(|| {
            *count.lock().unwrap() += 1;
            rule.errno
        })
    }));
    if dice.one_in(3) {
        session.cut_at(session.steps() + 500 + dice.roll(6_000));
    }
    let mut said = Vec::new();
    work::work(&store, &j, seed, || {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(20 + dice.roll(120)));
            let long = dice.one_in(4).then(|| 200 + dice.roll(1_800));
            let some = Rule::some(&mut dice, long.is_some(), seed % 8 == 1);
            said.push(format!("{:?} of {:?}: {}", some.calls, some.files, some.errno));
            *rule.lock().unwrap() = Some(some);
            let until = Instant::now() + Duration::from_millis(long.unwrap_or(400));
            while Instant::now() < until && rule.lock().unwrap().as_ref().unwrap().most > 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            *rule.lock().unwrap() = None;
            if session.taken() {
                return;
            }
        }
        // The disk is well: everybody has to be able to go on.
        let (was, until) = (j.counted("commits"), Instant::now() + Duration::from_secs(30));
        while j.counted("commits") < was + 20 && !session.taken() {
            if Instant::now() > until {
                wrong!("nobody commits once the disk is well: {said:?}");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let mut what = said.join("; ");
    if !session.taken() {
        check::check(&store, &j, false, &format!("live, {what}"));
        check::purged(&store, &what);
    }
    let (cut, reopened) = (session.taken(), store.reopened());
    match dice.roll(3) {
        _ if cut => what += ", cut",
        0 => {
            session.cut_now();
            what += ", cut at rest";
        }
        1 => store.close().unwrap_or_else(|why| wrong!("{what}: {why}")),
        _ => {}
    }
    store.crash();
    drop(store);
    if session.taken() {
        session.restore(some_mode(&mut dice));
    }
    let store = open(&dir, &options, &what);
    check::recover(&store, &j, cut, &what);
    check::check(&store, &j, cut, &what);
    check::purged(&store, &what);
    check::check(&store, &j, cut, &format!("after the purge, {what}"));
    logged::anew(&store, &j, &what);
    println!("{} faults={} reopened={}", j.counts(), hits.lock().unwrap(), reopened);
}

/// One round in a process of its own: a cut is a cut for all of it.
fn round(mode: &str, seed: u64) -> (bool, String) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args([mode, &seed.to_string()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
}

fn rounds(seconds: u64, first: u64) -> bool {
    let until = Instant::now() + Duration::from_secs(seconds);
    let next = Mutex::new(0u64);
    let sums: Mutex<std::collections::BTreeMap<String, u64>> = Mutex::default();
    let good = AtomicBool::new(true);
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while Instant::now() < until {
                    let n = {
                        let mut next = next.lock().unwrap();
                        *next += 1;
                        *next - 1
                    };
                    let mode = match n {
                        0 => "birth",
                        1 => "answer",
                        _ => ["cut", "fault"][n as usize % 2],
                    };
                    let (well, out) = round(mode, first + n);
                    let mut sums = sums.lock().unwrap();
                    *sums.entry(format!("{mode} rounds")).or_default() += 1;
                    if !well {
                        good.store(false, std::sync::atomic::Ordering::Relaxed);
                        let tail: Vec<&str> = out.lines().rev().take(12).collect();
                        println!("{mode} {}:", first + n);
                        tail.iter().rev().for_each(|line| println!("  {line:.1500}"));
                    }
                    for word in out.lines().last().unwrap_or_default().split(' ') {
                        if let Some((name, Ok(n))) =
                            word.split_once('=').map(|(a, n)| (a, n.parse()))
                        {
                            let n: u64 = n;
                            *sums.entry(name.to_string()).or_default() += n;
                        }
                    }
                }
            });
        }
    });
    let sums = sums.into_inner().unwrap();
    let words: Vec<String> = sums.iter().map(|(name, n)| format!("{n} {name}")).collect();
    println!("seeds from {first}: {}", words.join(", "));
    good.into_inner()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|n| n.parse::<u64>().ok());
    let Some(run) = args.first().and_then(|mode| match &mode[..] {
        "cut" => Some(cut as fn(&Path, u64)),
        "fault" => Some(fault),
        "birth" => Some(birth),
        "answer" => Some(answer),
        _ => None,
    }) else {
        let seed = number(1).unwrap_or_else(|| u64::from(std::process::id()) * 1_000);
        std::process::exit(i32::from(!rounds(number(0).unwrap_or(50), seed)));
    };
    std::panic::set_hook(Box::new(|why| {
        println!("{}\nWRONG {why}", std::backtrace::Backtrace::force_capture());
        std::process::exit(3);
    }));
    let root = PathBuf::from("/var/tmp/mysup-power").join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    run(&root, number(1).expect("a seed"));
    let _ = std::fs::remove_dir_all(&root);
}
