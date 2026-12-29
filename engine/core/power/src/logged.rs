//! The server's binary log, where the store keeps it: what the threads write there,
//! what those who follow it read, and whether it says what the tables have.
//!
//! Every group has a number, of when it got its place. The state before one is how
//! many had a place before it, also those that failed then.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::check::{dump, Rows1};
use crate::dict;
use crate::journal::*;
use crate::key;
use crate::store::log::{Entry, Group, Loose, Running, Said, Tailing, RESERVED};
use crate::store::Store;
use crate::testing::*;
use crate::trans::{Stop, Trans};
use crate::work::{has_row, one_row, Lasts};

/// What else the transaction of a group did.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Of {
    /// A writer, and which of its transactions.
    Writer(u32, u32),
    Hot(u32),
    /// The first of the rows it put into `C`.
    Row(u32),
    Nothing,
}

struct Placed {
    of: Of,
    answer: Answer,
}

/// What somebody read who follows the log.
struct Followed {
    /// They have everything from here on.
    goal: usize,
    numbers: Vec<usize>,
    /// So many of them before the power went.
    sure: usize,
}

pub struct InStore {
    /// Every group that got a place, by its number. Whoever has the lock gives the
    /// next one, as the server has a lock for it.
    line: Mutex<Vec<Placed>>,
    /// What another engine has prepared, as the device has it there, each with the
    /// number of its group.
    other: Mutex<BTreeMap<Vec<u8>, usize>>,
    /// Those of it that have ended there, but not on the device.
    ended: Mutex<Vec<Vec<u8>>>,
    followed: Mutex<Vec<Followed>>,
    /// How often some of the log was purged, or all of it.
    purges: AtomicU64,
}

impl InStore {
    pub fn begin(store: &Store) -> InStore {
        store.log_flush(&state(0)).unwrap();
        InStore {
            line: Mutex::default(),
            other: Mutex::default(),
            ended: Mutex::default(),
            followed: Mutex::default(),
            purges: AtomicU64::new(0),
        }
    }
}

const HEAD: usize = 28;

fn state(number: usize) -> [u8; 8] {
    (number as u64).to_le_bytes()
}

fn number_of(state: &[u8]) -> usize {
    u64::from_le_bytes(state.try_into().expect("a state")) as usize
}

fn number_of_first(bytes: &[u8]) -> usize {
    number_of(&bytes[..8])
}

fn head(number: usize, of: Of, token: u32, len: u32) -> Vec<u8> {
    let (kind, a, b) = match of {
        Of::Writer(who, nth) => (0, who, nth),
        Of::Hot(n) => (1, n, 0),
        Of::Row(id) => (2, id, 0),
        Of::Nothing => (3, 0, 0),
    };
    let mut head = state(number).to_vec();
    [kind, a, b, token, len].iter().for_each(|n: &u32| head.extend(n.to_le_bytes()));
    head
}

/// The bytes of a group behind its head, from the one at `at` on.
fn filler(token: u32, at: u32, len: u32) -> Vec<u8> {
    (at..at + len).map(|i| (token.wrapping_mul(31).wrapping_add(i * 7 + (i >> 8))) as u8).collect()
}

/// The next group. None where the log has no more for now.
fn read(reader: &mut Tailing, dice: &mut Dice) -> Result<Option<(usize, Of)>, String> {
    let mut first = [0; HEAD];
    match reader.read(&mut first)? {
        0 => return Ok(None),
        HEAD => {}
        n => wrong!("the log ends within a group: {n} bytes"),
    }
    let word = |i: usize| u32::from_le_bytes(first[i..i + 4].try_into().unwrap());
    let number = number_of(&first[..8]);
    let of = match (word(8), word(12), word(16)) {
        (0, who, nth) => Of::Writer(who, nth),
        (1, n, _) => Of::Hot(n),
        (2, id, _) => Of::Row(id),
        (3, ..) => Of::Nothing,
        _ => wrong!("what the log has at {number} is no group: {first:?}"),
    };
    let (token, len) = (word(20), word(24));
    let mut at = 0;
    while at < len {
        let ask = (1 + dice.roll(5_000) as u32).min(len - at);
        let mut buf = vec![0; ask as usize];
        if reader.read(&mut buf)? != buf.len() || buf != filler(token, at, ask) {
            wrong!("group {number} of the log, {of:?}, is wrong from byte {at} of {len} on");
        }
        at += ask;
    }
    Ok(Some((number, of)))
}

/// Events to be written.
struct Events {
    of: Of,
    token: u32,
    /// So many with the group, and then so many that were written before.
    rest: u32,
    loose: u32,
}

impl Events {
    /// With some written already, now and then, and of those some undone again.
    fn some(running: &mut Running, dice: &mut Dice, of: Of) -> Result<Events, String> {
        let rest = if dice.one_in(6) { 1_100 + dice.roll(4_000) } else { dice.roll(300) };
        let mut events =
            Events { of, token: dice.roll(1 << 32) as u32, rest: rest as u32, loose: 0 };
        if dice.one_in(3) {
            for _ in 0..1 + dice.roll(4) {
                let (was, len) = (running.savepoint(), 1 + dice.roll(3_000) as u32);
                if dice.one_in(5) {
                    running.write(&filler(0, 0, len))?;
                    running.back_to(was);
                }
                running.write(&filler(events.token, events.rest + events.loose, len))?;
                events.loose += len;
            }
        }
        Ok(events)
    }

    /// Get a place, and hand the group over there.
    fn place(
        &self,
        (store, j): (&Arc<Store>, &Journal),
        loose: Option<Loose>,
        xid: Option<&[u8]>,
        put: impl FnOnce(Box<Entry>),
    ) -> usize {
        let mut line = j.inside().line.lock().unwrap();
        let number = line.len();
        let first = head(number, self.of, self.token, self.rest + self.loose);
        let state = if store.log_at().state { &state(number)[..] } else { &[] };
        put(store.log_entry(Group {
            first: &first,
            rest: &filler(self.token, 0, self.rest),
            pieces: loose.into_iter().collect(),
            state,
            xid,
        }));
        line.push(Placed { of: self.of, answer: Answer::None });
        number
    }
}

/// Commit, with a group in the log: by itself, for another engine too, or as a
/// client's own that was prepared before.
pub fn commit(
    trans: &mut Trans,
    (store, j): (&Arc<Store>, &Journal),
    dice: &mut Dice,
    of: Of,
) -> Answer {
    let log = j.inside();
    let mut running = Running::new(store.clone());
    let events = match Events::some(&mut running, dice, of) {
        Ok(events) => events,
        Err(why) => {
            trans.rollback();
            return j.answer(Err(why));
        }
    };
    if dice.one_in(6) {
        return by_client(trans, (store, j), dice, &events, &mut running);
    }
    let name = dice.one_in(3).then(|| crate::work::a_name(j));
    if let Some(name) = &name {
        // No group has this number yet.
        log.other.lock().unwrap().insert(name.clone(), usize::MAX);
    }
    let loose = running.take();
    // Where a call fails the server may have to stop for one of these.
    let surely = !j.faulty && dice.one_in(3);
    let mut refused = None;
    let number = events.place((store, j), loose, name.as_deref(), |entry| match surely {
        true => refused = trans.commit_surely(entry).err(),
        false => trans.commit_logged(entry),
    });
    if let Some(name) = &name {
        log.other.lock().unwrap().insert(name.clone(), number);
    }
    if dice.one_in(10) {
        thread::sleep(Duration::from_millis(dice.roll(10)));
    }
    let answer = j.answer(match refused {
        Some(why) => Err(why),
        None if trans.is_queued() || !surely => trans.commit(),
        None => Ok(()),
    });
    if surely && matches!(answer, Answer::Failed(_)) {
        wrong!("a commit that others go on with was refused: {number}, {of:?}");
    }
    log.line.lock().unwrap()[number].answer = answer;
    if let Some(name) = name {
        log.ended.lock().unwrap().push(name.clone());
        if matches!(answer, Answer::Done(_)) {
            over(store, j, &name);
        }
    }
    answer
}

fn by_client(
    trans: &mut Trans,
    (store, j): (&Arc<Store>, &Journal),
    dice: &mut Dice,
    events: &Events,
    running: &mut Running,
) -> Answer {
    let log = j.inside();
    let name = crate::work::a_name(j);
    if let Err(why) = prepare(trans, store, &name, running) {
        trans.rollback();
        return j.answer(Err(why));
    }
    if dice.one_in(20) {
        thread::sleep(Duration::from_millis(dice.roll(20)));
    }
    let number =
        events.place((store, j), None, Some(&name), |entry| store.log_write(&running.place, entry));
    if let Err(why) = store.log_written(&running.place) {
        let answer = j.answer(Err(why));
        log.line.lock().unwrap()[number].answer = answer;
        undo(trans, (store, j), dice, &name);
        return answer;
    }
    // It is in the log, and nothing may fail any more.
    let answer = Answer::Done(j.before());
    log.line.lock().unwrap()[number].answer = answer;
    end(trans, store, dice, &name, true);
    over(store, j, &name);
    j.count("commits");
    j.count("commits_by_name");
    answer
}

/// The log has all of its events first, and then the store the transaction.
fn prepare(
    trans: &mut Trans,
    store: &Arc<Store>,
    name: &[u8],
    running: &mut Running,
) -> Result<(), String> {
    store.log_prepare(name, 1, running.take())?;
    trans.prepare(name, true).map_err(|why| {
        // The log may keep it as prepared: nobody has it, when the server starts.
        let _ = store.log_roll_back(name);
        format!("{why:?}")
    })
}

/// End what was prepared, by its session or by its name.
fn end(trans: &mut Trans, store: &Arc<Store>, dice: &mut Dice, name: &[u8], commit: bool) {
    let done = if dice.one_in(2) {
        *trans = Trans::new(store.clone(), Box::new(Calm));
        match store.decide_alone(name, commit) {
            Some(done) => done.map_err(Stop::Failed),
            None => wrong!("{name:?} was prepared, and is not there"),
        }
    } else if commit {
        trans.commit()
    } else {
        trans.rollback();
        Ok(())
    };
    if let Err(why) = done {
        wrong!("the end of what was prepared: {why:?}");
    }
}

/// A client's own is rolled back: as often as it takes.
fn undo(trans: &mut Trans, (store, j): (&Arc<Store>, &Journal), dice: &mut Dice, name: &[u8]) {
    while let Err(why) = store.log_roll_back(name) {
        j.failed("a roll back in the log", &why);
        thread::sleep(Duration::from_millis(5));
    }
    end(trans, store, dice, name, false);
    over(store, j, name);
}

/// Undo a transaction that has written to the log, prepared or not.
pub fn give_up(trans: &mut Trans, (store, j): (&Arc<Store>, &Journal), dice: &mut Dice) {
    let mut running = Running::new(store.clone());
    if let Err(why) = Events::some(&mut running, dice, Of::Nothing) {
        j.failed("events", &why);
    } else if dice.one_in(2) {
        let name = crate::work::a_name(j);
        match prepare(trans, store, &name, &mut running) {
            Ok(()) => undo(trans, (store, j), dice, &name),
            Err(why) => j.failed("a prepare", &why),
        }
    }
    trans.rollback();
}

/// Every engine has done what the log says of it.
fn over(store: &Store, j: &Journal, name: &[u8]) {
    if let Some(all) = store.log_over(name) {
        forget(store, j, all);
    }
}

/// The other engine writes down what it has, and then the log need not know it.
fn forget(store: &Store, j: &Journal, all: u64) {
    let log = j.inside();
    let names = std::mem::take(&mut *log.ended.lock().unwrap());
    if j.before() {
        let mut other = log.other.lock().unwrap();
        other.retain(|name, _| !names.contains(name));
        j.count("forgotten");
    }
    if let Err(why) = store.log_forget(all) {
        j.failed("that the log forgets", &why);
    }
}

/// What the server does with the log besides.
pub fn keeper(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    let log = j.inside();
    while !j.over() {
        thread::sleep(Duration::from_millis(dice.roll(30)));
        let done = match dice.roll(20) {
            0..=8 => {
                let mut running = Running::new(store.clone());
                Events::some(&mut running, &mut dice, Of::Nothing).map(|events| {
                    let loose = running.take();
                    let put = |entry| store.log_write(&running.place, entry);
                    let number = events.place((store, j), loose, None, put);
                    let answer = j.answer(store.log_written(&running.place));
                    log.line.lock().unwrap()[number].answer = answer;
                })
            }
            9..=11 => {
                forget(store, j, store.log_all_over());
                Ok(())
            }
            12..=14 => {
                j.count("files");
                let line = log.line.lock().unwrap();
                store.log_flush(&state(line.len()))
            }
            15..=17 => {
                let files = store.log_files();
                log.purges.fetch_add(1, SeqCst);
                j.count("purges");
                store.log_purge(files[dice.roll(files.len() as u64) as usize].number)
            }
            18 if dice.one_in(3) => {
                let line = log.line.lock().unwrap();
                log.purges.fetch_add(1, SeqCst);
                j.count("resets");
                store.log_reset(&state(line.len()))
            }
            _ => Ok(()),
        };
        if let Err(why) = done {
            j.failed("something with the log", &why);
        }
    }
}

/// Reads the log as a replica does: goes on from where it was, or begins somewhere.
pub fn follower(store: &Arc<Store>, j: &Journal, _: u32, mut dice: Dice) {
    let log = j.inside();
    let mut from = None;
    while !j.over() {
        let placed = log.line.lock().unwrap().len();
        let goal = from.unwrap_or_else(|| dice.roll(placed as u64 + 1) as usize);
        let purges = log.purges.load(SeqCst);
        let gone = |why: &String| {
            if !j.faulty && log.purges.load(SeqCst) == purges {
                wrong!("reading the log from {goal} on: {why}");
            }
            j.count("cut_off");
        };
        let mut reader = match store.log_find(|state| Ok(number_of(state) <= goal)) {
            Ok(Some(reader)) => reader,
            other => {
                if let Err(why) = &other {
                    gone(why);
                }
                from = None;
                thread::sleep(Duration::from_millis(1));
                continue;
            }
        };
        let mut run = Followed { goal, numbers: Vec::new(), sure: 0 };
        from = Some(goal);
        loop {
            match read(&mut reader, &mut dice) {
                Ok(Some((number, _))) => {
                    run.numbers.push(number);
                    if j.before() {
                        run.sure = run.numbers.len();
                    }
                    j.count("followed");
                    from = Some(goal.max(number + 1));
                }
                Ok(None) if j.over() || dice.one_in(200) => break,
                Ok(None) => thread::sleep(Duration::from_millis(1)),
                Err(why) => {
                    gone(&why);
                    from = None;
                    break;
                }
            }
        }
        if dice.one_in(3) {
            from = None;
        }
        log.followed.lock().unwrap().push(run);
    }
}

/// All that the log has.
fn everything(store: &Arc<Store>, what: &str) -> (usize, Vec<(usize, Of)>) {
    let must = |why: String| -> ! { wrong!("{what}: the log: {why}") };
    let first = store.log_first_state().unwrap_or_else(|why| must(why));
    let reader = store.log_seek(None, 0).unwrap_or_else(|why| must(why));
    (number_of(&first), rest_of(reader.unwrap_or_else(|| must("no file".to_string())), what))
}

fn rest_of(mut reader: Tailing, what: &str) -> Vec<(usize, Of)> {
    let mut dice = Dice::new(1);
    let mut all = Vec::new();
    loop {
        match read(&mut reader, &mut dice) {
            Ok(Some(group)) => all.push(group),
            Ok(None) => return all,
            Err(why) => wrong!("{what}: the log, behind {:?}: {why}", all.last()),
        }
    }
}

/// Decide what is prepared, as a server does when it starts: by what the log in the
/// store has, here and in the other engine. Then nobody needs that any more.
pub fn recover(store: &Arc<Store>, j: &Journal, cut: bool, what: &str) {
    let log = j.inside();
    let said: BTreeMap<Vec<u8>, Said> =
        store.log_xids().into_iter().map(|(name, xid)| (name, xid.said)).collect();
    let committed = |name: &[u8]| said.get(name) == Some(&Said::Committed);
    for name in store.prepared.tell(usize::MAX) {
        let commit = committed(&name);
        j.count(if commit { "committed_at_the_start" } else { "undone_at_the_start" });
        match store.decide_alone(&name, commit) {
            Some(Ok(())) => {}
            other => wrong!("{what}: {name:?} is told and cannot be decided: {other:?}"),
        }
    }
    let (first, there) = everything(store, what);
    let there: BTreeSet<usize> = there.into_iter().map(|(number, _)| number).collect();
    let line = log.line.lock().unwrap();
    for (name, number) in log.other.lock().unwrap().iter() {
        let answer = line[*number].answer;
        let sure = matches!(answer, Answer::Done(before) if before || !cut);
        let good = if *number < first {
            committed(name) || !sure
        } else {
            committed(name) == there.contains(number) && (committed(name) || !sure)
        };
        if !good {
            wrong!(
                "{what}: another engine has {name:?} prepared, of group {number}, which was \
                 answered {answer:?}, and the log says {:?}; its first is {first}",
                said.get(name)
            );
        }
        j.count("known_to_the_log");
    }
    for (name, what_of_it) in &said {
        if *what_of_it == Said::Prepared {
            store.log_roll_back(name).unwrap_or_else(|why| wrong!("{what}: {why}"));
        }
        let _ = store.log_over(name);
    }
    store.log_forget(store.log_all_over()).unwrap_or_else(|why| wrong!("{what}: {why}"));
    let left = store.log_xids();
    if !left.is_empty() {
        wrong!("{what}: the log does not forget {left:?}");
    }
}

/// The log has what the tables have, and nothing else.
pub fn check(store: &Arc<Store>, j: &Journal, tables: [&Rows1; 3], cut: bool, what: &str) {
    let Some(log) = &j.inside else {
        return;
    };
    let [a, _, c] = tables;
    let line = log.line.lock().unwrap();
    let (first, there) = everything(store, what);
    if let Some(w) = there.windows(2).find(|w| w[0].0 >= w[1].0) {
        wrong!("{what}: the log has {w:?} in this order");
    }
    if let Some(odd) = there.iter().find(|(n, of)| *n < first || line[*n].of != *of) {
        wrong!("{what}: the log has {odd:?}, and its first is {first} of {}", line.len());
    }
    let has: BTreeSet<usize> = there.iter().map(|(number, _)| *number).collect();
    let upto = |who: u32| a.get(&who).map_or(0, |(row, _)| row.pay);
    let failed = |n: usize| matches!(line[n].answer, Answer::Failed(_));
    let mut hot = [0; HOT.end as usize - HOT.start as usize];
    for (n, Placed { of, answer }) in line.iter().enumerate() {
        let is = has.contains(&n) || (n < first && !failed(n));
        if let (Of::Hot(which), true) = (of, is) {
            hot[*which as usize] += 1;
        }
        if n < first {
            continue;
        }
        let told = match answer {
            Answer::None => false,
            Answer::Done(before) => is || (cut && !before),
            Answer::Failed(before) => !is || (cut && !before),
        };
        let rows = match *of {
            Of::Writer(who, nth) => nth < upto(who) && !failed(n) || nth == upto(who),
            Of::Row(id) => c.contains_key(&id),
            Of::Hot(_) | Of::Nothing => is,
        };
        if !told || rows != is {
            wrong!(
                "{what}: group {n}, {of:?}, was answered {answer:?}; the log has it: {is}, the \
                 tables: {rows}"
            );
        }
    }
    for (n, id) in hot.iter().zip(HOT) {
        if *n != a[&id].0.pay {
            wrong!("{what}: hot row {id} was raised {n} times in the log, and is {:?}", a[&id]);
        }
    }
    for run in log.followed.lock().unwrap().iter() {
        let read = &run.numbers[..run.sure];
        let Some(last) = read.last() else {
            continue;
        };
        if let Some(n) = read.iter().find(|n| failed(**n) && !has.contains(n)) {
            wrong!("{what}: somebody read group {n}, {:?}, which failed", line[*n].of);
        }
        if let Some(n) = read.iter().find(|n| **n >= first && !has.contains(n)) {
            wrong!("{what}: somebody read group {n}, {:?}, and it is gone", line[*n].of);
        }
        let read: BTreeSet<usize> = read.iter().copied().collect();
        let missed =
            |n: &usize| !read.contains(n) && if *n < first { !failed(*n) } else { has.contains(n) };
        if let Some(n) = (run.goal..*last).find(missed) {
            wrong!("{what}: who read from {} to {last} did not get {n}", run.goal);
        }
    }
    if let Err(why) = store.log_states(number_of_first) {
        wrong!("{what}: {why}");
    }
    // Every place is found.
    let mut dice = Dice::new(first as u64 + 1);
    for _ in 0..6 {
        let goal = dice.roll(line.len() as u64 + 1) as usize;
        match store.log_find(|state| Ok(number_of(state) <= goal)) {
            Ok(None) if goal < first => {}
            Ok(Some(reader)) if goal >= first => {
                let rest = rest_of(reader, what);
                let skipped = there.len().checked_sub(rest.len());
                let good = skipped.is_some_and(|n| {
                    there[n..] == rest[..] && there[..n].iter().all(|(number, _)| *number < goal)
                });
                if !good {
                    wrong!("{what}: looking for {goal} gave {:?}", rest.first());
                }
            }
            Ok(found) => wrong!("{what}: {goal} of {first}: found {}", found.is_some()),
            Err(why) => wrong!("{what}: looking for {goal}: {why}"),
        }
    }
}

/// Note what there is as the truth, begin the log anew, and wait until nothing of
/// the old one is left.
pub fn anew(store: &Arc<Store>, j: &Journal, what: &str) {
    let Some(log) = &j.inside else {
        return;
    };
    let mut line = log.line.lock().unwrap();
    let (first, there) = everything(store, what);
    let has: BTreeSet<usize> = there.into_iter().map(|(number, _)| number).collect();
    for (n, placed) in line.iter_mut().enumerate().skip(first) {
        let is = has.contains(&n);
        placed.answer = if is { Answer::Done(true) } else { Answer::Failed(true) };
    }
    log.other.lock().unwrap().clear();
    store.log_reset(&state(line.len())).unwrap_or_else(|why| wrong!("{what}: a reset: {why}"));
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        let of_log = |key: &&Vec<u8>| {
            let file = key.starts_with(dict::LOG_FILES) && **key != dict::log_file_key(0);
            let of = [dict::LOG_MARKS, dict::PIECED, dict::XIDS];
            file || of.iter().any(|of| key.starts_with(of))
                || key::index_of(key).unwrap().0 >= RESERVED
        };
        let all = dump(store);
        let left: Vec<&Vec<u8>> = all.iter().map(|(key, _)| key).filter(of_log).collect();
        if left.is_empty() {
            return;
        }
        if Instant::now() > until {
            wrong!("{what}: {} keys of the log are left: {:?}", left.len(), &left[..1]);
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// What is to last of the log once it is answered. `work::ANSWERS` has the rest.
pub const ANSWERS: &[Lasts] = &[
    ("an event group", |s| write(s, None).unwrap(), |s| has(s, 1)),
    (
        "a commit with its event group",
        |s| {
            begin(s);
            let mut trans = one_row(s);
            trans.commit_logged(s.log_entry(Group { first: &one(), ..Group::default() }));
            trans.commit().unwrap();
        },
        |s| has(s, 1) && has_row(s),
    ),
    (
        "a name in the log",
        |s| write(s, Some(b"one")).unwrap(),
        |s| has(s, 1) && says(s, Said::Committed),
    ),
    ("a prepare in the log", prepared, |s| says(s, Said::Prepared)),
    (
        "a roll back in the log",
        |s| {
            prepared(s);
            s.log_roll_back(b"one").unwrap();
        },
        |s| says(s, Said::RolledBack),
    ),
    ("a log", begin, |s| s.log_begun()),
    (
        "another file of the log",
        |s| {
            begin(s);
            s.log_flush(&state(0)).unwrap();
        },
        |s| s.log_files().len() == 2,
    ),
    (
        "a commit that others went on with",
        |s| {
            begin(s);
            let mut trans = one_row(s);
            let entry = s.log_entry(Group { first: &one(), ..Group::default() });
            trans.commit_surely(entry).unwrap();
            trans.commit().unwrap();
        },
        |s| has(s, 1) && has_row(s),
    ),
    (
        "a purge of the log",
        |s| {
            begin(s);
            s.log_flush(&state(0)).unwrap();
            s.log_purge(1).unwrap();
        },
        |s| s.log_files().len() == 1,
    ),
    (
        "a log begun anew",
        |s| {
            write(s, None).unwrap();
            s.log_reset(&state(0)).unwrap();
        },
        |s| has(s, 0),
    ),
];

fn begin(store: &Arc<Store>) {
    store.log_flush(&state(0)).unwrap();
}

fn one() -> Vec<u8> {
    head(0, Of::Nothing, 0, 0)
}

fn write(store: &Arc<Store>, xid: Option<&[u8]>) -> Result<(), String> {
    begin(store);
    let place = Running::new(store.clone()).place.clone();
    store.log_write(&place, store.log_entry(Group { first: &one(), xid, ..Group::default() }));
    store.log_written(&place)
}

fn prepared(store: &Arc<Store>) {
    begin(store);
    let mut running = Running::new(store.clone());
    running.write(b"some").unwrap();
    store.log_prepare(b"one", 1, running.take()).unwrap();
}

fn says(store: &Arc<Store>, what: Said) -> bool {
    store.log_xids().iter().any(|(name, xid)| name == b"one" && xid.said == what)
}

fn has(store: &Arc<Store>, groups: usize) -> bool {
    store.log_begun() && everything(store, "at the end").1.len() == groups
}
