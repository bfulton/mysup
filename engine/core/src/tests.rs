//! The line, called as the plugin calls it. What lies behind it has tests of its
//! own.

use super::*;
use crate::key::past;
use crate::testing::{Small, IMAGE};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize};

/// The server: a session is a pointer to one of these.
#[derive(Default)]
struct Client {
    killed: AtomicBool,
    began: AtomicU32,
    ended: AtomicU32,
    waits_for: AtomicUsize,
}

extern "C" fn wait_begins(session: *mut c_void, _: c_int) {
    unsafe { &*session.cast::<Client>() }.began.fetch_add(1, Ordering::Relaxed);
}
extern "C" fn wait_ends(session: *mut c_void, _: c_int) {
    unsafe { &*session.cast::<Client>() }.ended.fetch_add(1, Ordering::Relaxed);
}
extern "C" fn killed(session: *mut c_void) -> c_int {
    c_int::from(unsafe { &*session.cast::<Client>() }.killed.load(Ordering::Relaxed))
}
extern "C" fn log(_: c_int, _: *const c_char, _: usize) {}
extern "C" fn die(message: *const c_char, length: usize) {
    let message = unsafe { bytes(message.cast(), length) };
    eprintln!("the store would have the server die: {}", String::from_utf8_lossy(message));
    std::process::abort();
}

extern "C" fn log_grew() {}
extern "C" fn wants_to_know(_: *mut c_void) -> c_int {
    1
}
extern "C" fn waits_for(session: *mut c_void, other: *mut c_void) {
    unsafe { &*session.cast::<Client>() }.waits_for.store(other as usize, Ordering::Relaxed);
}

const HOST: HostCalls =
    HostCalls { wait_begins, wait_ends, killed, wants_to_know, waits_for, log, die, log_grew };
const REPEATABLE: c_int = 1;
const NO_WAIT: u64 = 0;
const PLAIN: WantOf = WantOf { lock: 0, skip: 0, wait_ms: NO_WAIT };
const EXCLUSIVE: WantOf = WantOf { lock: 2, skip: 0, wait_ms: NO_WAIT };

fn said() -> String {
    let mut buf = [0u8; 512];
    let n = unsafe { mysup_last_error(buf.as_mut_ptr().cast(), buf.len()) };
    String::from_utf8_lossy(&buf[..n.min(buf.len() - 1)]).into_owned()
}

fn at(name: &str) -> (*const c_char, usize) {
    (name.as_ptr().cast(), name.len())
}

struct Server {
    dir: PathBuf,
    store: *mut Opened,
}

/// The columns of a table of small rows: one in each key.
const ONES: [u8; 3] = [1; 3];
const WIDTHS: [u16; 3] = [4, 2, 1];

impl Server {
    fn new(name: &str) -> Server {
        let dir = std::env::temp_dir().join(format!("mysup-line-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut server = Server { dir, store: null_mut() };
        server.start();
        server
    }

    fn start(&mut self) {
        let (p, n) = at(self.dir.to_str().unwrap());
        assert_eq!(unsafe { mysup_start(p, n, &HOST, &mut self.store) }, OK, "{}", said());
    }

    fn table(&self, name: &str) -> *const Table {
        let ((p, n), mut table) = (at(name), null());
        unsafe {
            assert_eq!(
                mysup_table_create(self.store, p, n, ONES.as_ptr(), WIDTHS.as_ptr(), 3, 1, 0),
                OK
            );
            assert_eq!(mysup_table_open(self.store, p, n, &mut table), OK);
        }
        table
    }

    fn session(&self, client: &Client) -> *mut Trx {
        let session = std::ptr::from_ref(client).cast_mut().cast();
        unsafe { mysup_trx_new(self.store, session) }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(unsafe { mysup_stop(self.store) }, OK, "{}", said());
            std::fs::remove_dir_all(&self.dir).unwrap();
        }
    }
}

fn insert(table: *const Table, trx: *const Trx, row: &Small) -> c_int {
    let of = unsafe { &*table };
    let (key, runs, image) = (row.key(of), row.runs(of), row.image());
    unsafe {
        mysup_insert(
            table,
            trx,
            key.as_ptr(),
            key.len(),
            image.as_ptr(),
            IMAGE,
            runs.as_ptr(),
            runs.len(),
            0,
            NO_WAIT,
        )
    }
}

fn get(cursor: *mut Cursor, trx: *const Trx, want: &WantOf, id: u32) -> Result<Small, c_int> {
    let mut row = [0; IMAGE];
    let key = crate::testing::key(unsafe { &*cursor }.table(), id);
    let answer =
        unsafe { mysup_get(cursor, trx, want, key.as_ptr(), key.len(), row.as_mut_ptr(), IMAGE) };
    if answer == FOUND {
        Ok(Small::read(&row))
    } else {
        Err(answer)
    }
}

const A: Small = Small { id: 1, k: 10, g: 1, pay: 5 };
const B: Small = Small { id: 2, k: 10, g: 2, pay: 6 };

#[test]
fn a_statement_goes_through_the_line() {
    let mut server = Server::new("statement");
    let table = server.table("./d/t");
    let client = Client::default();
    let trx = server.session(&client);
    unsafe {
        let cursor = mysup_cursor_open(table);
        let of = &*table;
        let mut prefix = [0; 5];
        assert_eq!((mysup_index_prefix(table, 2, prefix.as_mut_ptr()), prefix[0]), (1, 3));
        mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        assert_eq!((insert(table, trx, &A), insert(table, trx, &B)), (OK, OK));
        assert_eq!(insert(table, trx, &A), DUPLICATE);
        assert_eq!((mysup_rows(table, null()), mysup_rows(table, trx)), (0, 2));
        mysup_trx_statement(trx, 0);
        let mut savepoint = Savepoint::default();
        mysup_savepoint_set(trx, &mut savepoint);
        // Change B's first index, then its primary key; then go back.
        assert_eq!(get(cursor, trx, &EXCLUSIVE, 2), Ok(B));
        let to = Small { k: 11, ..B };
        let (key, runs) = (B.key(of), [B.run(of, 1), to.run(of, 1)].concat());
        let update = |new: Option<&Small>, row: &Small, changed: u64, runs: &[u8]| {
            let new = new.map(|n| n.key(of));
            mysup_update(
                table,
                trx,
                key.as_ptr(),
                key.len(),
                new.as_ref().map_or(null(), |n| n.as_ptr()),
                row.image().as_ptr(),
                IMAGE,
                changed,
                runs.as_ptr(),
                runs.len(),
                NO_WAIT,
            )
        };
        assert_eq!(update(None, &to, 1, &runs), OK, "{}", said());
        let moved = Small { id: 7, ..to };
        let runs = [to.run(of, 1), moved.run(of, 1), to.run(of, 2), moved.run(of, 2)].concat();
        assert_eq!(update(Some(&A), &moved, 3, &runs), DUPLICATE);
        assert_eq!(update(Some(&moved), &moved, 3, &runs), OK);
        assert_eq!(get(cursor, trx, &PLAIN, 2), Err(OK));
        assert_eq!(get(cursor, trx, &PLAIN, 7), Ok(moved));
        mysup_savepoint_undo(trx, &savepoint);
        mysup_savepoint_release(trx, &savepoint);
        assert_eq!(get(cursor, trx, &PLAIN, 2), Ok(B));
        assert_eq!(mysup_trx_commit(trx, 0), OK);
        assert_eq!((mysup_rows(table, null()), mysup_trx_locks(trx)), (2, 0));

        // Through an index, and the last of it.
        mysup_trx_begin(trx, REPEATABLE, 1, u64::MAX);
        assert_eq!(mysup_trx_view(trx), OK);
        let (from, mut row) = (A.run(of, 1), [0; IMAGE]);
        mysup_seek(cursor, 1, &PLAIN, from.as_ptr(), from.len(), null(), 0, 0);
        let mut entry = EntryOf { key: null(), key_len: 0, name: null(), name_len: 0 };
        for expected in [A, B] {
            assert_eq!(mysup_next(cursor, trx, row.as_mut_ptr(), IMAGE, &mut entry), FOUND);
            assert_eq!(Small::read(&row), expected);
            assert_eq!(bytes(entry.key, entry.key_len), from);
            assert_eq!(bytes(entry.name, entry.name_len), expected.id.to_be_bytes());
        }
        assert_eq!(mysup_next(cursor, trx, null_mut(), 0, &mut entry), OK);
        let from = &from[..1];
        let last = mysup_last(
            cursor,
            trx,
            1,
            &PLAIN,
            from.as_ptr(),
            1,
            null(),
            0,
            row.as_mut_ptr(),
            IMAGE,
            &mut entry,
        );
        assert_eq!((last, Small::read(&row)), (FOUND, B));
        let mut rows = 0;
        let run = A.run(of, 1);
        let to = past(&run).unwrap();
        let (from, n, end) = (run.as_ptr(), run.len(), to.as_ptr());
        assert_eq!(mysup_estimate(table, trx, 1, from, n, end, to.len(), &mut rows), OK);
        assert_eq!(rows, 2);
        rows = 0;
        assert_eq!(mysup_estimate(table, trx, 1, from, n, null(), 0, &mut rows), OK);
        assert_eq!((rows, mysup_analyze(table, trx)), (2, OK));
        assert_ne!(mysup_stats_version(table), 0);
        let mut runs = [0.0; 2];
        assert_eq!(mysup_runs(table, 1, runs.as_mut_ptr(), 2), 1);
        assert_eq!((runs, mysup_runs(table, 0, runs.as_mut_ptr(), 0)), ([2.0, 0.0], 0));
        assert_eq!(mysup_runs(table, 3, runs.as_mut_ptr(), 2), 0);

        // A row that is changed as it was read is deleted, and the counter
        // goes on.
        assert_eq!(get(cursor, trx, &EXCLUSIVE, 1), Ok(A));
        let (key, runs) = (A.key(of), A.runs(of));
        let deleted = mysup_delete(table, trx, key.as_ptr(), key.len(), runs.as_ptr(), runs.len());
        assert_eq!((deleted, mysup_trx_commit(trx, 0)), (OK, OK));
        assert_eq!(mysup_auto_reserve(table, 1, 1, 5, 127), 1);
        mysup_auto_raise(table, 9, 1, 1, 127);
        assert_eq!(mysup_auto_next(table), 10);
        assert_eq!(client.began.load(Ordering::Relaxed), 2, "two commits");
        assert_eq!(client.ended.load(Ordering::Relaxed), 2);

        mysup_cursor_stop(cursor);
        mysup_cursor_close(cursor);
        mysup_trx_free(trx);
        mysup_table_close(table);
        assert_eq!((mysup_settle(server.store), mysup_stop(server.store)), (OK, OK));
        server.start();
        let ((p, n), mut table) = (at("./d/t"), null());
        assert_eq!(mysup_table_open(server.store, p, n, &mut table), OK);
        assert_eq!((mysup_rows(table, null()), mysup_auto_next(table)), (1, 10));
        mysup_table_close(table);
    }
}

#[test]
fn tables_go_by_their_names() {
    let server = Server::new("names");
    let store = server.store;
    unsafe {
        for name in ["./a/t", "./a/u", "./b/t"] {
            mysup_table_close(server.table(name));
        }
        let ((t, n), (u, m), (v, l)) = (at("./a/t"), at("./a/u"), at("./b/v"));
        assert_eq!(
            mysup_table_create(store, t, n, ONES.as_ptr(), WIDTHS.as_ptr(), 3, 0, 0),
            EXISTS
        );
        assert_eq!(mysup_table_create(store, t, n, ONES.as_ptr(), WIDTHS.as_ptr(), 3, 0, 1), OK);
        assert_eq!(mysup_table_rename(store, t, n, u, m), EXISTS);
        assert_eq!(mysup_table_rename(store, v, l, u, m), ABSENT);
        assert_eq!(mysup_table_rename(store, t, n, v, l), OK);
        assert_eq!(mysup_table_drop(store, t, n), ABSENT);
        let mut table = null();
        assert_eq!((mysup_table_open(store, t, n, &mut table), table), (ABSENT, null()));
        extern "C" fn each(arg: *mut c_void, name: *const c_char, n: usize) {
            let name = unsafe { name_of(name, n) }.unwrap().to_string();
            unsafe { &mut *arg.cast::<Vec<String>>() }.push(name);
        }
        let mut names: Vec<String> = Vec::new();
        assert_eq!(mysup_tables(store, each, (&raw mut names).cast()), OK);
        names.sort();
        assert_eq!(names, ["./a/u", "./b/t", "./b/v"]);
        let (p, n) = at("./b/");
        assert_eq!((mysup_tables_drop(store, p, n), mysup_table_drop(store, u, m)), (OK, OK));
        names.clear();
        assert_eq!((mysup_tables(store, each, (&raw mut names).cast()), names.len()), (OK, 0));
        assert_eq!(mysup_table_drop(store, b"\xff".as_ptr().cast(), 1), ERR);
        assert_eq!(said(), "a name that is not UTF-8");
    }
}

#[test]
fn each_refusal_has_its_answer() {
    let server = Server::new("refusals");
    let table = server.table("t");
    let clients = [Client::default(), Client::default()];
    let trxs = [server.session(&clients[0]), server.session(&clients[1])];
    let [a, b] = trxs;
    unsafe {
        let cursors = [mysup_cursor_open(table), mysup_cursor_open(table)];
        let begin = |trx| mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        begin(a);
        assert_eq!(
            (insert(table, a, &A), insert(table, a, &B), mysup_trx_commit(a, 0)),
            (OK, OK, OK)
        );

        begin(a);
        begin(b);
        assert_eq!(get(cursors[0], a, &EXCLUSIVE, 1), Ok(A));
        assert_eq!(get(cursors[1], b, &EXCLUSIVE, 1), Err(TIMEOUT));
        assert_eq!(get(cursors[1], b, &WantOf { skip: 1, ..EXCLUSIVE }, 1), Err(OK));
        mysup_unlock(cursors[0], a);
        assert_eq!(get(cursors[1], b, &EXCLUSIVE, 1), Ok(A));
        // A killed session does not wait, and one that waits stops.
        let patient = WantOf { wait_ms: 20_000, ..EXCLUSIVE };
        clients[0].killed.store(true, Ordering::Relaxed);
        assert_eq!(get(cursors[0], a, &patient, 1), Err(KILLED));
        clients[0].killed.store(false, Ordering::Relaxed);
        std::thread::scope(|s| {
            // The pointers are for this thread; the owner is for any.
            let owner = &(*a).owner;
            let client = &clients[0];
            s.spawn(move || {
                while !owner.waits() {
                    std::thread::yield_now();
                }
                client.killed.store(true, Ordering::Relaxed);
                owner.stir();
            });
            assert_eq!(get(cursors[0], a, &patient, 1), Err(KILLED));
        });
        clients[0].killed.store(false, Ordering::Relaxed);
        mysup_trx_kill(a);

        // Changed since the view: undone, until the server says that it knows.
        assert_eq!(get(cursors[0], a, &PLAIN, 1), Ok(A));
        let of = &*table;
        let (key, runs) = (A.key(of), A.runs(of));
        let delete =
            |trx| mysup_delete(table, trx, key.as_ptr(), key.len(), runs.as_ptr(), runs.len());
        assert_eq!((delete(b), mysup_trx_commit(b, 0)), (OK, OK));
        assert_eq!(get(cursors[0], a, &EXCLUSIVE, 1), Err(CHANGED));
        assert_eq!(get(cursors[0], a, &PLAIN, 1), Err(UNDONE));
        assert_eq!(mysup_trx_commit(a, 0), UNDONE);

        // A view from before a table was made.
        begin(a);
        assert_eq!(mysup_trx_view(a), OK);
        let late = server.table("late");
        let cursor = mysup_cursor_open(late);
        assert_eq!(get(cursor, a, &PLAIN, 1), Err(NEW_TABLE));
        mysup_cursor_close(cursor);
        mysup_table_close(late);
        mysup_trx_rollback(a);

        mysup_trx_begin(a, 0, 0, 10);
        assert_eq!(insert(table, a, &A), FULL);
        mysup_trx_rollback(a);
        begin(a);
        assert_eq!(delete(a), ERR);
        assert_eq!(said(), "a change of a row that was not locked");
        let mut short = [0; 3];
        let key = B.key(of);
        let got = mysup_get(cursors[0], a, &PLAIN, key.as_ptr(), key.len(), short.as_mut_ptr(), 3);
        assert_eq!((got, said().as_str()), (DAMAGED, "a row is 11 bytes long and not 3"));

        // A copy, and one that is given up.
        assert_eq!((mysup_copy_end(table, a), mysup_copy_abort(table, a)), (OK, OK));
        mysup_copy_begin(table, a, 1);
        assert_eq!((mysup_copy_end(table, a), mysup_copy_abort(table, a)), (OK, OK));
        mysup_copy_begin(table, a, 1);
        assert_eq!(mysup_copy_abort(table, a), FOUND);
        for (trx, cursor) in trxs.into_iter().zip(cursors) {
            mysup_cursor_close(cursor);
            mysup_trx_free(trx);
        }
        mysup_table_close(table);
    }
}

#[test]
fn a_check_asks_the_plugin_for_a_rows_keys() {
    let server = Server::new("check");
    let table = server.table("t");
    let client = Client::default();
    let trx = server.session(&client);
    extern "C" fn keys_of(arg: *mut c_void, row: *const u8, key: *mut u8, runs: *mut u8) {
        let (table, wrong) = unsafe { *arg.cast::<(*const Table, bool)>() };
        let mut row = Small::read(unsafe { bytes(row, IMAGE) });
        row.k += u16::from(wrong);
        let (of, copy) = (unsafe { &*table }, std::ptr::copy_nonoverlapping::<u8>);
        let (k, r) = (row.key(of), row.runs(of));
        unsafe {
            copy(k.as_ptr(), key, k.len());
            copy(r.as_ptr(), runs, r.len());
        }
    }
    unsafe {
        let cursor = mysup_cursor_open(table);
        mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        assert_eq!((insert(table, trx, &A), insert(table, trx, &B)), (OK, OK));
        for (wrong, answer) in [(false, OK), (true, FOUND)] {
            let (mut arg, mut why) = ((table, wrong), [0u8; 40]);
            let got = mysup_check(
                cursor,
                trx,
                IMAGE,
                keys_of,
                (&raw mut arg).cast(),
                why.as_mut_ptr().cast(),
                40,
            );
            assert_eq!(got, answer);
            let why = CStr::from_bytes_until_nul(&why).unwrap().to_str().unwrap();
            assert_eq!(why, if wrong { "index 1: under [02, 00, 0a, 00, 00, 00," } else { "" });
        }
        mysup_cursor_close(cursor);
        mysup_trx_free(trx);
        mysup_table_close(table);
    }
}

/// A fault in a call is that call's error and its transaction's end, and the
/// others go on.
#[test]
fn a_panic_does_not_cross() {
    assert_eq!(guard(|| panic!("on purpose")), ERR);
    assert_eq!(said(), "mysup core panicked: on purpose");
    let server = Server::new("panic");
    let table = server.table("t");
    let client = Client::default();
    let trx = server.session(&client);
    unsafe {
        let cursor = mysup_cursor_open(table);
        mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        assert_eq!(insert(table, trx, &A), OK);
        assert_eq!((*trx).with(|_| panic!("in a call")), ERR);
        assert_eq!(said(), "mysup core panicked: in a call");
        assert_eq!(mysup_trx_locks(trx), 0);
        assert_eq!(get(cursor, trx, &PLAIN, 1), Err(UNDONE));
        mysup_trx_rollback(trx);
        mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        assert_eq!(get(cursor, trx, &PLAIN, 1), Err(OK));
        mysup_cursor_close(cursor);
        mysup_trx_free(trx);
        mysup_table_close(table);
    }
}

#[test]
fn two_phases_go_through_the_line() {
    extern "C" fn each(to: *mut c_void, name: *const u8, len: usize) {
        unsafe { &mut *to.cast::<Vec<Vec<u8>>>() }.push(unsafe { bytes(name, len) }.to_vec());
    }
    let mut server = Server::new("phases");
    let name = "./d/t";
    let mut table = server.table(name);
    let (p, n) = at(name);
    let client = Client::default();
    let session = std::ptr::from_ref(&client).cast_mut().cast::<c_void>();
    let begin = |trx: *const Trx| unsafe { mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX) };
    let prepared = |server: &Server, most: usize| {
        let mut all: Vec<Vec<u8>> = Vec::new();
        let n = unsafe {
            mysup_prepared(server.store, most, each, std::ptr::from_mut(&mut all).cast())
        };
        assert_eq!(n, all.len());
        all
    };
    let decide = |server: &Server, name: &[u8], commit: c_int| unsafe {
        mysup_decide(server.store, name.as_ptr(), name.len(), commit)
    };
    unsafe {
        // Between the server and its engines: the word comes from another thread.
        let trx = server.session(&client);
        begin(trx);
        assert_eq!(insert(table, trx, &A), OK);
        assert_eq!(mysup_trx_is_prepared(trx), 0);
        assert_eq!(mysup_trx_prepare(trx, b"1".as_ptr(), 1, 0), OK, "{}", said());
        assert_eq!(mysup_trx_is_prepared(trx), 1);
        assert_eq!(mysup_trx_prepare(trx, b"1".as_ptr(), 1, 0), ERR);
        assert_eq!((prepared(&server, 9).len(), mysup_rows(table, null())), (0, 0));
        assert_eq!(mysup_table_wait(server.store, p, n, null_mut(), 0), OK);
        let there = trx as usize;
        std::thread::spawn(move || mysup_trx_commit_in_order(there as *const Trx)).join().unwrap();
        assert_eq!((mysup_reach(server.store, 0), mysup_rows(table, null())), (OK, 1));
        assert_eq!(mysup_trx_commit(trx, 0), OK, "{}", said());

        // The client's own, which outlives its session.
        begin(trx);
        assert_eq!(insert(table, trx, &B), OK);
        assert_eq!(mysup_trx_prepare(trx, b"xa".as_ptr(), 2, 1), OK);
        mysup_trx_commit_in_order(trx);
        mysup_trx_free(trx);
        assert_eq!(prepared(&server, 9), Vec::<Vec<u8>>::new(), "it had the word");
        assert_eq!(mysup_rows(table, null()), 2);
        for commit in [0, 1] {
            let trx = server.session(&client);
            begin(trx);
            let row = Small { id: 3 + commit as u32, ..A };
            assert_eq!(insert(table, trx, &row), OK);
            assert_eq!(mysup_trx_prepare(trx, b"xa".as_ptr(), 2, 1), OK);
            mysup_trx_free(trx);
            assert_eq!(prepared(&server, 1), [b"xa"]);
            assert!(prepared(&server, 1).is_empty());
            // Its table stays, and its row is locked, by nobody who has a session.
            assert_eq!(mysup_table_wait(server.store, p, n, null_mut(), 20), TIMEOUT);
            client.killed.store(true, Ordering::Relaxed);
            assert_eq!(mysup_table_wait(server.store, p, n, session, 60_000), KILLED);
            client.killed.store(false, Ordering::Relaxed);
            assert_eq!(mysup_table_drop(server.store, p, n), ERR);
            assert!(said().contains("a prepared XA transaction"), "{}", said());
            // Found again by a store that is opened anew.
            mysup_table_close(table);
            let (dir, len) = at(server.dir.to_str().unwrap());
            assert_eq!(mysup_stop(server.store), OK, "{}", said());
            assert_eq!(mysup_start(dir, len, &HOST, &mut server.store), OK, "{}", said());
            assert_eq!(mysup_table_open(server.store, p, n, &mut table), OK);
            assert_eq!(prepared(&server, 9), [b"xa"]);
            assert_eq!(
                (decide(&server, b"nobody", 1), decide(&server, b"xa", commit)),
                (ABSENT, OK)
            );
            assert_eq!((decide(&server, b"xa", 1), mysup_reach(server.store, 1)), (ABSENT, OK));
            assert_eq!(mysup_rows(table, null()), 2 + commit as u64);
        }

        // Who waits is told of whom.
        let other = Client::default();
        let (a, b) = (server.session(&client), server.session(&other));
        let cursor = mysup_cursor_open(table);
        begin(a);
        begin(b);
        assert_eq!(get(cursor, a, &EXCLUSIVE, 1), Ok(A));
        let want = WantOf { wait_ms: 20, ..EXCLUSIVE };
        assert_eq!(get(cursor, b, &want, 1), Err(TIMEOUT));
        assert_eq!(other.waits_for.load(Ordering::Relaxed), session as usize);
        mysup_cursor_close(cursor);
        mysup_trx_free(a);
        mysup_trx_free(b);
        assert_eq!(mysup_table_drop(server.store, p, n), OK, "{}", said());
        assert_eq!(mysup_table_wait(server.store, p, n, null_mut(), 0), ABSENT);
        mysup_table_close(table);
    }
}

#[test]
fn the_header_says_what_is_here() {
    let manifest = include_str!("../Cargo.toml");
    assert_eq!(manifest.matches(SUPDB_REV.trim_end_matches('\0')).count(), 2);
    let header = include_str!("../include/mysup_core.h");
    assert!(header.contains(&format!("#define MYSUP_ABI_VERSION {}u", mysup_abi_version())));
    // Every function of the one is one of the other's.
    let line = include_str!("lib.rs");
    let here = line.matches("#[no_mangle]").count();
    let names: Vec<&str> = line
        .split("extern \"C\" fn ")
        .filter(|f| f.starts_with("mysup_"))
        .map(|f| f.split('(').next().unwrap())
        .collect();
    assert_eq!(names.len(), here);
    for name in &names {
        assert!(header.contains(&format!("{name}(")), "{name}");
    }
    assert_eq!(std::mem::size_of::<Savepoint>(), 24);
    assert_eq!(std::mem::size_of::<WantOf>(), 16);
}

#[test]
fn options_and_counters_have_names() {
    let server = Server::new("stats");
    let set = |name: &CStr, value: &CStr| unsafe { mysup_option(name.as_ptr(), value.as_ptr()) };
    assert_eq!((set(c"zpages", c"auto"), set(c"read_advice", c"adaptive")), (OK, OK));
    assert_eq!(set(c"zpages", c"sometimes"), ERR);
    assert_eq!(said(), "no option zpages with the value sometimes");
    mysup_stat_name(0);
    let n = mysup_stat_count();
    let name = |i| unsafe { CStr::from_ptr(mysup_stat_name(i)) }.to_str().unwrap();
    assert_eq!((name(0), name(STATS.len()), mysup_stat_name(n)), ("commits", "z_gate", null()));
    let mut values = vec![u64::MAX; n + 1];
    let table = server.table("t");
    assert_eq!(unsafe { mysup_stats(server.store, values.as_mut_ptr(), n) }, OK);
    assert_eq!((values[0], values[1], values[n]), (1, 1, u64::MAX), "one commit made the table");
    unsafe { mysup_table_close(table) };
}

#[test]
fn a_table_is_altered_through_the_line() {
    let server = Server::new("altered");
    let client = Client::default();
    let session = (&raw const client).cast_mut().cast();
    let table = server.table("t");
    let trx = server.session(&client);
    let keys = unsafe { &*table };
    let row = Small { id: 5, k: 1, g: 2, pay: 3 };
    let image = row.image();
    unsafe {
        mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        let (key, runs) = (row.key(keys), row.runs(keys));
        let put = mysup_insert(
            table,
            trx,
            key.as_ptr(),
            key.len(),
            image.as_ptr(),
            image.len(),
            runs.as_ptr(),
            runs.len(),
            0,
            NO_WAIT,
        );
        assert_eq!((put, mysup_trx_commit(trx, 1)), (OK, OK));
    }
    // `g` before all else, and its first bit in front as if it said something.
    let base = [&[0, 0][..], &[9; IMAGE - 1]].concat();
    let moves = [
        MoveOf { from: 0, to: 2, length: 4 },
        MoveOf { from: 4, to: 6, length: 2 },
        MoveOf { from: 7, to: 8, length: 4 },
    ];
    let bits = [BitOf { from: 6, to: 1, from_mask: 2, to_mask: 0x80 }];
    let recast = RecastOf {
        length: IMAGE,
        row: base.as_ptr(),
        moves: moves.as_ptr(),
        n_moves: moves.len(),
        signs: std::ptr::null(),
        n_signs: 0,
        bits: bits.as_ptr(),
        n_bits: bits.len(),
    };
    let parts = [
        PartOf { at: 8, width: 4, with_sign: 0, last: 0 },
        PartOf { at: 6, width: 2, with_sign: 0, last: 1 },
        PartOf { at: 2, width: 1, with_sign: 1, last: 1 },
    ];
    let begin = |recast: &RecastOf| {
        let mut alter = null_mut();
        let (table, parts) = (table, parts.as_ptr());
        let r = unsafe {
            mysup_alter_begin(server.store, table, recast, base.len(), parts, 3, &mut alter)
        };
        (r, alter)
    };
    let (t, t_len) = at("t");
    let temp = std::env::temp_dir().to_string_lossy().into_owned();
    let (dir, dir_len) = at(&temp);
    let (r, alter) = begin(&recast);
    assert_eq!(r, OK);
    let is = |version| unsafe { mysup_table_is(server.store, t, t_len, version) };
    unsafe {
        client.killed.store(true, Ordering::Relaxed);
        assert_eq!(mysup_alter_fill(server.store, alter, session, dir, dir_len), KILLED);
        client.killed.store(false, Ordering::Relaxed);
        assert_eq!(mysup_alter_fill(server.store, alter, session, dir, dir_len), OK);
        assert_eq!((is(0), is(1), mysup_table_version(table)), (FOUND, OK, 0));
        let enter = |indexes: &[u32]| {
            let (from, n) = (indexes.as_ptr(), indexes.len());
            mysup_alter_enter(server.store, alter, t, t_len, from, n, 40)
        };
        assert_eq!(enter(&[0, 1, 3]), ERR);
        assert_eq!(enter(&[0, 4, 1, 3]), OK);
        mysup_alter_free(alter);
        mysup_alter_free(null_mut());
        assert_eq!((is(0), is(1)), (OK, FOUND));
        let (u, u_len) = at("u");
        assert_eq!(mysup_table_is(server.store, u, u_len, 0), OK);
        let mut altered = null();
        assert_eq!(mysup_table_open(server.store, t, t_len, &mut altered), OK);
        assert_eq!((mysup_table_version(altered), mysup_table_forms(altered)), (1, 1));
        assert_eq!((mysup_table_version(table), mysup_table_forms(table)), (0, 0));
        assert_eq!(mysup_auto_next(altered), 40);
        let widths: Vec<u16> = (*altered).indexes.iter().map(|i| i.width).collect();
        assert_eq!(widths, [4, 1, 2, 6]);
        let mut out = vec![0; base.len()];
        mysup_trx_begin(trx, REPEATABLE, 0, u64::MAX);
        let cursor = mysup_cursor_open(altered);
        let key = row.key(&*altered);
        let got =
            mysup_get(cursor, trx, &PLAIN, key.as_ptr(), key.len(), out.as_mut_ptr(), out.len());
        assert_eq!(got, FOUND);
        assert_eq!(out, [&[0, 0x80], &image[..4], &image[4..6], &image[7..]].concat());
        mysup_cursor_close(cursor);
        mysup_trx_free(trx);
        mysup_table_close(altered);
        // The one from before is no table's any more.
        let (r, alter) = begin(&recast);
        assert_eq!(r, OK);
        assert_eq!(mysup_alter_fill(server.store, alter, session, dir, dir_len), OK);
        assert_eq!(mysup_alter_enter(server.store, alter, t, t_len, [0, 3, 4].as_ptr(), 3, 0), ERR);
        assert!(said().contains("another by now"), "{}", said());
        mysup_alter_free(alter);
        let wrong = RecastOf { length: 3, ..recast };
        assert_eq!(begin(&wrong).0, ERR);
        mysup_table_close(table);
    }
}
