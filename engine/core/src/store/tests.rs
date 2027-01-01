use std::collections::BTreeSet;
use std::time::Instant;

use super::*;
use crate::locks::Mode;
use crate::run::HAS;
use crate::testing::*;
use crate::trans::{Isolation, Stop, Trans, Want};

const LONG: Duration = Duration::from_secs(20);

pub fn fill(home: &Home, table: &Arc<Table>, rows: std::ops::Range<u32>) {
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    for id in rows {
        let row = Small { id, k: (id % 10) as u16, g: (id % 2) as u8, pay: id };
        row.insert(&mut trans, table, LONG).unwrap();
    }
    trans.commit().unwrap();
}

pub fn purged(home: &Home) {
    let began = Instant::now();
    while home.store.purging() > 0 {
        assert!(began.elapsed() < LONG, "still purging");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Keys of the store that belong to none of its tables, and are not the
/// dictionary's own three.
pub fn strays(home: &Home) -> Vec<Vec<u8>> {
    let names = home.store.names();
    let prefixes: Vec<&[u8]> =
        names.tables.values().flat_map(|t| t.indexes.iter().map(|i| &i.prefix[..])).collect();
    let known: Vec<Vec<u8>> = names
        .tables
        .iter()
        .flat_map(|(name, t)| {
            let own = [dict::table_key(name), dict::tally_key(t.primary().id)];
            own.into_iter().chain(t.ids().map(dict::counts_key))
        })
        .chain([dict::VERSION, dict::NEXT_ID, dict::LAST].map(|k| k.to_vec()))
        .collect();
    home.dump()
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| !known.contains(key) && !prefixes.iter().any(|p| key.starts_with(p)))
        .collect()
}

#[test]
fn a_table_is_made_renamed_and_dropped() {
    let mut home = Home::new("tables");
    let t = home.small("db/t");
    fill(&home, &t, 0..50);
    assert_eq!(home.store.create("db/t", &ENDS, 1, false), Err(Refusal::Exists));
    assert_eq!(home.store.rename("db/t", "db/t"), Err(Refusal::Exists));
    assert_eq!(home.store.rename("db/u", "db/v"), Err(Refusal::Absent));
    assert_eq!(home.store.drop_table("db/u"), Err(Refusal::Absent));
    let u = home.small("db/u");
    assert_eq!(home.store.rename("db/t", "db/u"), Err(Refusal::Exists));
    home.store.rename("db/t", "db/v").unwrap();
    assert!(home.store.table("db/t").is_none());
    assert!(Arc::ptr_eq(&home.store.table("db/v").unwrap(), &t), "one table under a new name");
    let ids: Vec<u32> = t.indexes.iter().chain(&u.indexes).map(|i| i.id).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
    for crash in [true, false, true] {
        home.again(crash);
        assert!(home.store.table("db/t").is_none());
        let v = home.store.table("db/v").unwrap();
        assert_eq!(v.indexes, t.indexes);
        assert_eq!(home.rows(&v).len(), 50);
        assert_eq!(home.store.table("db/u").unwrap().indexes, u.indexes);
    }
    home.store.drop_table("db/v").unwrap();
    assert_eq!(home.store.drop_table("db/v"), Err(Refusal::Absent));
    purged(&home);
    assert_eq!(strays(&home), Vec::<Vec<u8>>::new());
    // The numbers of a dropped table's indexes are not used again.
    home.again(true);
    let w = home.small("db/w");
    assert_eq!(w.primary().id, 7);
}

#[test]
fn a_dropped_tables_keys_go_and_nobody_elses() {
    let mut home = Home::new("purge");
    let (stays, goes) = (home.small("stays"), home.small("goes"));
    fill(&home, &stays, 0..3_000);
    fill(&home, &goes, 0..20_000);
    home.store.drop_table("goes").unwrap();
    // The server dies, and the next one goes on where it was.
    home.again(true);
    let left = home.store.purging();
    fill(&home, &home.store.table("stays").unwrap(), 3_000..3_500);
    purged(&home);
    assert!(left > 0, "nothing was left to purge after the restart, so this shows nothing");
    assert_eq!(strays(&home), Vec::<Vec<u8>>::new());
    let stays = home.store.table("stays").unwrap();
    assert_eq!(home.rows(&stays).len(), 3_500);
    home.again(false);
    assert_eq!(home.store.purging(), 0, "and it is done for good");
}

/// Keys that supdb has in memory only.
fn unsealed(home: &Home) -> usize {
    home.store.with_template(|reader| reader.unsealed_keys()).unwrap()
}

/// Until supdb has nothing in memory only, with nobody writing.
fn sealed(home: &Home) {
    let began = Instant::now();
    while unsealed(home) > 0 {
        assert!(began.elapsed() < LONG, "{} keys in memory", unsealed(home));
        std::thread::sleep(QUIET);
    }
}

/// A server that was killed for its memory is not killed for it at every start.
#[test]
fn what_the_log_held_is_written_out_from_the_open_on() {
    let mut home = Home::new("recovered");
    home.small("t");
    for turn in 0..3 {
        let t = home.store.table("t").unwrap();
        fill(&home, &t, turn * 100..(turn + 1) * 100);
        assert!(unsealed(&home) > 0, "nothing is in memory, so this shows nothing");
        home.again(true);
        sealed(&home);
        assert_eq!(home.rows(&t).len(), (turn as usize + 1) * 100);
    }
}

/// Which can fail, for want of room say. The store goes on with it in memory, and
/// the commit that hears of it is made all the same.
#[test]
fn a_start_goes_on_where_the_log_cannot_be_written_out() {
    let mut home = Home::new("stuck");
    let t = home.small("t");
    fill(&home, &t, 0..100);
    home.store.crash();
    // Directories are in the way of the file that a start writes it to.
    let segment = |n| home.dir.join(format!("seal-{n:08}.tmp"));
    let taken: Vec<PathBuf> = (0..10).map(segment).collect();
    taken.iter().for_each(|dir| std::fs::create_dir(dir).unwrap());
    home.store = Store::open(&home.dir, options(), home.told.clone()).unwrap();
    let t = home.store.table("t").unwrap();
    let (mut rows, began) = (100, Instant::now());
    while home.store.reopened() == 0 {
        assert!(began.elapsed() < LONG, "nothing failed");
        fill(&home, &t, rows..rows + 1);
        rows += 1;
    }
    assert!(unsealed(&home) >= 100);
    taken.iter().for_each(|dir| std::fs::remove_dir(dir).unwrap());
    fill(&home, &t, rows..rows + 100);
    assert_eq!((home.store.reopened(), home.rows(&t).len()), (1, rows as usize + 100));
}

/// For the next start to have nothing to read from the log.
#[test]
fn a_stop_writes_out_what_is_in_memory() {
    let home = Home::new("stopped");
    fill(&home, &home.small("t"), 0..100);
    assert!(unsealed(&home) > 0, "nothing is in memory, so this shows nothing");
    home.store.close().unwrap();
    let db = Db::open(&home.dir, options()).unwrap();
    assert_eq!(db.reader().unwrap().unsealed_keys(), 0);
}

/// Where it cannot, it says so, and the log has it all.
#[test]
fn a_stop_that_cannot_write_out_loses_nothing() {
    for turn in 0..3 {
        let mut home = Home::new("halted");
        fill(&home, &home.small("t"), 0..100);
        home.store.fault(|db| match turn {
            0 => db.fail_next_seal_sync(),
            1 => db.fail_next_landing(),
            _ => db.fail_next_slot_sync(),
        });
        assert!(home.store.close().is_err(), "turn {turn}");
        home.store = Store::open(&home.dir, options(), home.told.clone()).unwrap();
        assert_eq!(home.rows(&home.store.table("t").unwrap()).len(), 100, "turn {turn}");
    }
}

/// It would take as long as the store is large, for a few rows here and there.
#[test]
fn a_store_is_not_merged_for_being_stopped_or_started() {
    let mut home = Home::new("partitions");
    let t = home.small("t");
    fill(&home, &t, 0..20_000);
    home.store.settle().unwrap();
    let partitions = |home: &Home| -> BTreeSet<String> {
        let names = std::fs::read_dir(&home.dir).unwrap().map(|e| e.unwrap().file_name());
        names.map(|n| n.into_string().unwrap()).filter(|n| n.starts_with("par-")).collect()
    };
    let there = partitions(&home);
    assert!(there.len() > 3, "{there:?}");
    for (turn, crash) in (1..).zip([true, false, true]) {
        let t = home.store.table("t").unwrap();
        let mut trans = home.trans();
        trans.begin(Isolation::Repeatable, false, usize::MAX);
        let mut out = [0; IMAGE];
        let want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };
        for id in (0..20_000).step_by(50) {
            assert!(trans.get(1, &t, &key(&t, id), &want, &mut out).unwrap());
            let was = Small::read(&out);
            was.update(&Small { pay: was.pay + 1, ..was }, &mut trans, &t, LONG).unwrap();
        }
        trans.commit().unwrap();
        drop(trans);
        home.again(crash);
        sealed(&home);
        // For any merge that was begun.
        home.store.fault(|db| db.settle().unwrap());
        assert_eq!(partitions(&home), there, "{}", if crash { "killed" } else { "stopped" });
        assert_eq!(home.rows(&t)[&50].0.pay, 50 + turn);
    }
}

/// Of a server's connections most are idle, and a reader keeps memory.
#[test]
fn a_reader_nobody_uses_is_taken_back() {
    let home = Home::new("idle");
    let table = home.small("t");
    fill(&home, &table, 0..100);
    let has = |handle: &Handle| have(&handle.0).reader.is_some();
    // One look for them after another, with nobody else looking.
    let template = home.store.with_template(|r| r.reader().unwrap()).unwrap();
    let mut readers = Readers::new(template).into_inner().unwrap();
    let handles: [Handle; 4] = Default::default();
    for handle in &handles {
        have(&handle.0).reader = Some(readers.lend(handle).unwrap());
    }
    let [idle, used, view, reading] = &handles;
    idle.look().unwrap();
    used.look().unwrap();
    view.look().unwrap().snapshot();
    let look = reading.look().unwrap();
    assert_eq!(readers.idle().len(), 0, "all of them were used since they were lent");
    used.look().unwrap();
    assert_eq!(readers.idle().len(), 1);
    assert!(!has(idle) && has(used) && has(view));
    assert!(idle.look().is_err());
    drop(look);
    assert_eq!(readers.idle().len(), 1);
    assert!(!has(used) && has(view) && has(reading), "one that reads is in use");
    assert_eq!(readers.idle().len(), 1);
    assert_eq!(readers.idle().len(), 0, "what a view holds is not to be had again");
    assert!(has(view) && !has(reading));
    view.look().unwrap().release();
    assert_eq!((readers.idle().len(), readers.idle().len()), (0, 1));
    assert!(!has(view) && readers.lent.is_empty());
    // And the store's own thread does it.
    let handle = Handle::default();
    home.store.handle(&handle).unwrap();
    let began = Instant::now();
    while has(&handle) {
        assert!(began.elapsed() < Duration::from_secs(30), "it is not taken back");
        std::thread::sleep(QUIET);
    }
    fill(&home, &table, 100..200);
    let look = home.store.handle(&handle).unwrap();
    let prefix = &table.primary().prefix;
    assert_eq!(look.scan_prefix(prefix, usize::MAX, |_, _| {}).unwrap(), 200, "a new one");
    drop(look);
    // In the middle of a purge too, which can take minutes.
    fill(&home, &home.small("goes"), 0..20_000);
    home.store.handle(&handle).unwrap();
    home.store.drop_table("goes").unwrap();
    while has(&handle) {
        // It is slower beside others.
        home.store.write(vec![Write::Put(b"~".to_vec(), Vec::new())]).unwrap();
        assert!(home.store.purging() > 0, "not while it lasted");
    }
}

#[test]
fn what_a_purge_deleted_is_written_out_once_nobody_commits() {
    let home = Home::new("held");
    let stays = home.small("stays");
    fill(&home, &stays, 0..100);
    // As long as somebody commits it waits. This thread may be kept from that
    // for so long that nobody did: then again.
    let mut began = Instant::now();
    let kept_at_it = (0..50).any(|_| {
        let goes = home.small("goes");
        fill(&home, &goes, 0..PURGE_HELD as u32);
        home.store.settle().unwrap();
        home.store.drop_table("goes").unwrap();
        began = Instant::now();
        let (mut last, mut longest) = (began, Duration::ZERO);
        while began.elapsed() < QUIET * 10 {
            let now = Instant::now();
            home.store.write(vec![Write::Put(b"~".to_vec(), Vec::new())]).unwrap();
            longest = longest.max(last.elapsed());
            last = now;
            std::thread::sleep(QUIET / 10);
        }
        // Not purged yet, it shows nothing either.
        let (purged, held) = (home.store.purging() == 0, unsealed(&home));
        let kept_at_it = purged && longest.max(last.elapsed()) < QUIET;
        assert!(held >= PURGE_HELD || !kept_at_it, "{held} keys, {longest:?} the longest");
        kept_at_it
    });
    assert!(kept_at_it, "never at it for long enough");
    sealed(&home);
    assert_eq!(home.rows(&stays).len(), 100);
    // A few are not worth it.
    home.small("few");
    home.store.drop_table("few").unwrap();
    purged(&home);
    std::thread::sleep(QUIET * 10);
    assert!(unsealed(&home) > 0);
}

/// Two transactions can find that a run is in need of it, one after the other.
#[test]
fn a_run_folded_already_is_not_folded_again() {
    let home = Home::new("folded");
    let mut writer = home.store.writer.lock().unwrap();
    let db = writer.db.as_mut().unwrap();
    for name in 0..100u32 {
        db.append(b"~run", &[&[HAS][..], &name.to_be_bytes()].concat());
        db.append(b"~torn", &[HAS, 1]);
    }
    let (mut run, mut record) = (Run::default(), Vec::new());
    let mut folds = |key: &[u8]| commit::fold(db, &mut run, &mut record, key, 4);
    assert_eq!([folds(b"~run"), folds(b"~run")], [true, false]);
    assert!(!folds(b"~torn"));
}

/// Writing it out can fail at any step.
#[test]
fn a_purge_goes_on_where_writing_out_fails() {
    let home = Home::new("unsealed");
    let stays = home.small("stays");
    fill(&home, &stays, 0..300);
    let mut rows = 300;
    for turn in 0..9 {
        let goes = home.small("goes");
        fill(&home, &goes, 0..PURGE_HELD as u32);
        let before = home.store.reopened();
        home.store.drop_table("goes").unwrap();
        {
            let mut writer = home.store.writer.lock().unwrap();
            let db = writer.db.as_mut().unwrap();
            match turn % 3 {
                0 => db.fail_next_seal_sync(),
                1 => db.fail_next_landing(),
                _ => db.fail_next_slot_sync(),
            }
        }
        purged(&home);
        // The next commit after that hears of it, and is made.
        let began = Instant::now();
        while home.store.reopened() == before {
            assert!(began.elapsed() < LONG, "turn {turn}: nothing failed");
            std::thread::sleep(QUIET * 2);
            fill(&home, &stays, rows..rows + 1);
            rows += 1;
        }
        assert_eq!(home.rows(&stays).len(), rows as usize, "turn {turn}");
        assert_eq!(strays(&home), Vec::<Vec<u8>>::new(), "turn {turn}");
    }
}

#[test]
fn a_table_replaced_is_another_and_empty() {
    let home = Home::new("replace");
    let old = home.small("t");
    fill(&home, &old, 0..100);
    let mut before = home.trans();
    before.begin(Isolation::Repeatable, false, usize::MAX);
    before.take_view().unwrap();
    home.store.create("t", &ENDS, 1, true).unwrap();
    let new = home.store.table("t").unwrap();
    assert!(new.primary().id > old.primary().id);
    assert_eq!((new.rows(), home.rows(&new).len()), (0, 0));
    let mut out = [0; IMAGE];
    // To a view from before, the table is not there yet: not even empty.
    let got = before.get(9, &new, &key(&new, 1), &Want::PLAIN, &mut out);
    assert_eq!(got, Err(Stop::NewTable));
    before.commit().unwrap();
    before.begin(Isolation::Repeatable, false, usize::MAX);
    assert_eq!(before.get(9, &new, &key(&new, 1), &Want::PLAIN, &mut out), Ok(false));
    before.commit().unwrap();
    // What is written to the new one is not the old one's.
    fill(&home, &new, 0..3);
    purged(&home);
    assert_eq!(strays(&home), Vec::<Vec<u8>>::new());
    assert_eq!(home.rows(&new).len(), 3);
}

#[test]
fn counts_and_values_come_back_whatever_way_the_store_ended() {
    let mut home = Home::new("counts");
    home.small("t");
    let mut rows = 0;
    for (i, crash) in [true, false, true, true, false].into_iter().enumerate() {
        let t = home.store.table("t").unwrap();
        assert_eq!(t.rows(), rows);
        // Values above those used: one commit has them, whatever follows.
        let i = i as u32;
        let first = t.reserve(1, 1, 100, u64::MAX);
        assert_eq!(first, u64::from(i) * 100 + 1);
        fill(&home, &t, i * 100..i * 100 + 7);
        rows += 7;
        assert_eq!(t.rows(), rows);
        home.again(crash);
    }
    // A value taken with no commit behind it is given again after a crash,
    // and not after an orderly end.
    for (crash, again) in [(false, false), (true, true)] {
        let t = home.store.table("t").unwrap();
        let value = t.reserve(1, 1, 1, u64::MAX);
        home.again(crash);
        let next = home.store.table("t").unwrap().next();
        assert_eq!(next, if again { value } else { value + 1 });
    }
}

#[test]
fn a_store_that_somebody_has_is_waited_for() {
    let home = Home::new("locked");
    fill(&home, &home.small("t"), 0..5);
    let began = Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(400));
            home.store.close().unwrap();
        });
        let again = Store::open(&home.dir, options(), home.told.clone()).unwrap();
        assert!(began.elapsed() >= Duration::from_millis(400));
        assert_eq!(again.table("t").unwrap().rows(), 5);
        again.close().unwrap();
    });
}

#[test]
fn what_is_no_store_of_ours_is_refused() {
    let dir = std::env::temp_dir().join(format!("mysup-other-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let open = || Store::open(&dir, options(), Arc::new(Told::default())).err().unwrap();
    let write = |key: &[u8], value: &[u8]| {
        let mut db = Db::open(&dir, options()).unwrap();
        db.put(key, value);
        db.commit().unwrap();
        db.close().unwrap();
    };
    Db::create(&dir, options()).unwrap().close().unwrap();
    write(b"a", b"b");
    assert!(open().contains("of something else"), "{}", open());
    write(dict::VERSION, &99u32.to_le_bytes());
    assert!(open().contains("format"), "{}", open());
    write(dict::VERSION, &dict::FORMAT.to_le_bytes());
    assert!(open().contains("no next index number"), "{}", open());
    write(dict::NEXT_ID, &5u32.to_le_bytes());
    assert!(open().contains("no commit number"), "{}", open());
    write(dict::LAST, &5u64.to_le_bytes());
    write(&dict::table_key("t"), &[9]);
    assert!(open().contains("damaged: t"), "{}", open());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Whoever leads the queue does the others' jobs, and tells each what came of
/// it: here a store that is gone.
#[test]
fn a_closed_store_says_so() {
    let home = Home::new("closed");
    let t = home.small("t");
    fill(&home, &t, 0..5);
    let mut trans = home.trans();
    trans.begin(Isolation::Repeatable, false, usize::MAX);
    Small { id: 9, k: 0, g: 0, pay: 0 }.insert(&mut trans, &t, LONG).unwrap();
    home.store.close().unwrap();
    assert_eq!(trans.commit(), Err(Stop::Failed(CLOSED.to_string())));
    assert_eq!((trans.locks(), home.store.locks.held()), (0, 0));
    let refused = |r: Result<(), Refusal>| assert_eq!(r, Err(Refusal::Failed(CLOSED.to_string())));
    refused(home.store.create("u", &ENDS, 1, false));
    refused(home.store.rename("t", "u"));
    refused(home.store.drop_table("t"));
    assert!(home.store.table("t").is_some() && home.store.table("u").is_none());
    assert_eq!(home.store.settle(), Err(CLOSED.to_string()));
    assert_eq!(t.rows(), 5);
}

/// Whoever asks for a reader while the store is opened again gets one of the store
/// as it is then, and keeps it until the next time.
#[test]
fn readers_are_lent_beside_a_reopening() {
    let home = Home::new("beside");
    let table = home.small("t");
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        for seed in 0..3 {
            let (home, done) = (&home, &done);
            s.spawn(move || {
                with_pauses(seed);
                let read = |handle: &Handle| {
                    let look = home.store.handle(handle).unwrap();
                    let mut last = 0;
                    look.read_all(dict::LAST, |v| last = Last::decode(v).unwrap().number).unwrap();
                    last
                };
                let ask = |handle: &Handle| {
                    let published = home.store.committed();
                    let mut last = read(handle);
                    // Lost by the sync that failed, and about to be made again
                    // under another number: whoever asks then has it.
                    while last < published && home.store.committed() == published {
                        assert!(!done.load(Ordering::Relaxed), "{published} is lost");
                        std::thread::yield_now();
                    }
                    if last < published {
                        last = read(handle);
                    }
                    assert!(last >= published, "{last} read, and {published} was published");
                };
                // A reader of the store as it was shows only once there is a
                // commit that it has not: each handle is kept until then.
                let mut kept = std::collections::VecDeque::new();
                let mut seen = 0;
                while !done.load(Ordering::Relaxed) {
                    let handle = Handle::default();
                    ask(&handle);
                    kept.push_back(handle);
                    if kept.len() > 200 {
                        kept.pop_front();
                    }
                    let now = home.store.committed();
                    if now != std::mem::replace(&mut seen, now) {
                        kept.drain(..).for_each(|handle| ask(&handle));
                    }
                }
            });
        }
        let mut trans = home.trans();
        for id in 0..60 {
            home.store.writer.lock().unwrap().db.as_mut().unwrap().fail_next_wal_sync();
            trans.begin(Isolation::Repeatable, false, usize::MAX);
            let put = Small { id, k: 0, g: 0, pay: 0 }.insert(&mut trans, &table, LONG);
            let put = put.and_then(|()| trans.commit());
            done.store(put.is_err(), Ordering::Relaxed);
            put.unwrap();
        }
        done.store(true, Ordering::Relaxed);
    });
    assert_eq!(home.store.reopened(), 60);
}

/// A CREATE TABLE can wait long for its commit, behind an OPTIMIZE.
#[test]
fn tables_are_opened_while_another_is_made() {
    let home = Home::new("opened");
    home.small("t");
    let busy = home.store.writer.lock().unwrap();
    std::thread::scope(|s| {
        s.spawn(|| home.store.create("u", &ENDS, 1, false).unwrap());
        while home.store.defining.try_lock().is_ok() {
            std::thread::yield_now();
        }
        let (say, said) = std::sync::mpsc::channel();
        let store = &home.store;
        s.spawn(move || say.send((store.table("t").is_some(), store.table("u").is_some())));
        let there = said.recv_timeout(Duration::from_secs(5));
        drop(busy);
        assert_eq!(there, Ok((true, false)));
    });
    assert!(home.store.table("u").is_some());
}

/// Read and lock a row as it is now, and let it go again.
fn newest(trans: &mut Trans, table: &Table, id: u32) -> Option<Small> {
    let mut out = [0; IMAGE];
    trans.begin(Isolation::Committed, false, usize::MAX);
    let want = Want { lock: Some(Mode::Shared), most: LONG, skip: false };
    let there = trans.get(9, table, &key(table, id), &want, &mut out).unwrap();
    trans.rollback();
    there.then(|| Small::read(&out))
}

/// supdb writes no more after some failures until its store is opened again.
/// Whoever commits is not to notice, nor whoever reads the newest state. A view
/// from before is gone then, and says so.
#[test]
fn a_store_goes_on_after_what_supdb_takes_for_its_end() {
    type Fault = fn(&mut Db);
    let faults: [(&str, u64, Fault); 4] = [
        ("a write of the log", 0, |db| db.fail_next_wal_write(0)),
        ("a write of the log, half way", 0, |db| db.fail_next_wal_write(40)),
        ("a sync of the log", 1, |db| db.fail_next_wal_sync()),
        ("a sync of a seal", 1, |db| db.fail_next_seal_sync()),
    ];
    for (what, opened, fault) in faults {
        let mut home = Home::new("goes-on");
        let table = home.small("t");
        let row = |id: u32, pay: u32| Small { id, k: (id % 10) as u16, g: 0, pay };
        fill(&home, &table, 0..100);
        // A view, and a handle on the newest state, from before.
        let mut view = home.trans();
        view.begin(Isolation::Repeatable, false, usize::MAX);
        view.take_view().unwrap();
        let mut other = home.trans();
        assert_eq!(newest(&mut other, &table, 7), Some(Small { id: 7, k: 7, g: 1, pay: 7 }));

        fault(home.store.writer.lock().unwrap().db.as_mut().unwrap());
        let mut trans = home.trans();
        let mut number = home.store.committed();
        let mut before = Small { id: 7, k: 7, g: 1, pay: 7 };
        for i in 0..3_000 {
            trans.begin(Isolation::Repeatable, false, usize::MAX);
            let mut out = [0; IMAGE];
            let want = Want { lock: Some(Mode::Exclusive), most: LONG, skip: false };
            assert!(trans.get(1, &table, &before.key(&table), &want, &mut out).unwrap());
            assert_eq!(Small::read(&out), before, "{what}: change {i}");
            let after = row(7, 1_000 + i);
            before.update(&after, &mut trans, &table, LONG).unwrap();
            let reopened = home.store.reopened();
            trans.commit().unwrap();
            number += 1;
            // Others could see the commit before its sync failed. It was made
            // again under a number of its own.
            if home.store.reopened() > reopened && home.store.committed() > number {
                number += 1;
            }
            assert_eq!(home.store.committed(), number, "{what}: change {i}");
            before = after;
            if i % 100 == 0 {
                assert_eq!(newest(&mut other, &table, 7), Some(after), "{what}: change {i}");
            }
        }
        assert_eq!(home.store.reopened(), opened, "{what}");
        assert!(!home.told.0.lock().unwrap().is_empty(), "{what}: nothing failed");
        // The view is of the time before any of that.
        let mut out = [0; IMAGE];
        let seen = view.get(1, &table, &key(&table, 7), &Want::PLAIN, &mut out);
        if opened == 0 {
            assert_eq!((seen, Small::read(&out).pay), (Ok(true), 7), "{what}");
        } else {
            let gone = |stop: &Stop| matches!(stop, Stop::Failed(why) if why.contains("is gone"));
            assert!(seen.is_err_and(|stop| gone(&stop)), "{what}");
            let mut by = cursor(&table);
            by.seek(0, &table.primary().prefix, None, 0, Want::PLAIN);
            let next = by.next(&mut view, Some(&mut out)).map(|_| ());
            assert!(next.is_err_and(|stop| gone(&stop)), "{what}");
        }
        view.commit().unwrap();
        view.begin(Isolation::Repeatable, false, usize::MAX);
        assert!(view.get(1, &table, &key(&table, 7), &Want::PLAIN, &mut out).unwrap());
        assert_eq!(Small::read(&out), before, "{what}: a view taken now");
        view.commit().unwrap();
        for crash in [true, false] {
            home.again(crash);
            assert_eq!(home.store.committed(), number, "{what}");
            let table = home.store.table("t").unwrap();
            let rows = home.rows(&table);
            assert_eq!((rows.len(), rows[&7]), (100, (before, number)), "{what}");
        }
    }
}

#[test]
fn a_databases_tables_are_dropped_together() {
    let mut home = Home::new("database");
    for name in ["./a/t", "./a/u", "./ab/t", "./b/t"] {
        let table = home.small(name);
        fill(&home, &table, 0..10);
    }
    home.store.drop_all("./a/").unwrap();
    home.store.drop_all("./a/").unwrap();
    home.store.drop_all("./none/").unwrap();
    for crash in [true, false] {
        let mut names = home.store.all_tables();
        names.sort();
        assert_eq!(names, ["./ab/t", "./b/t"]);
        purged(&home);
        assert_eq!(strays(&home), Vec::<Vec<u8>>::new());
        home.again(crash);
    }
}
