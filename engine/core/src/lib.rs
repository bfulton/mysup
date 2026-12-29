//! MySup's core: supdb, the transactions on top of it, and everything of the
//! engine that needs no MySQL header. This file is the line between the two
//! halves: `include/mysup_core.h` is the whole of what the plugin sees, and says
//! what each call means.
//!
//! What crosses is bytes and numbers. No panic does: one is caught here and
//! answered as an error, and the transaction it happened in is undone. Where
//! it left something of everybody's half done, the server is stopped.

/// A place where what other threads do can fall between two steps: the tests
/// pause here now and then.
macro_rules! race {
    () => {
        #[cfg(test)]
        crate::testing::pause();
    };
}

mod blocks;
mod buffer;
mod cursor;
mod dict;
mod key;
mod layout;
mod locks;
mod prepared;
mod queue;
mod reserve;
mod run;
mod sorter;
mod stats;
mod store;
#[cfg(test)]
mod testing;
mod trans;

use std::cell::{RefCell, UnsafeCell};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::mem::ManuallyDrop;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use supdb::{Options, ReadAdvice, ZPages};

use buffer::Savepoint;
use cursor::{Cursor, Shape};
use dict::Table;
use layout::{Bit, Move, Recast};
use locks::{Client, For, Mode, Owner, Refused};
use store::log::{Group, Running, Tailing};
use store::{text, Alter, Host, Level, Part, Refusal, Res, Source, Store};
use trans::{Isolation, Stop, Trans, Want};

const OK: c_int = 0;
const FOUND: c_int = 1;
const DUPLICATE: c_int = 2;
const EXISTS: c_int = 3;
const ABSENT: c_int = 4;
const ERR: c_int = -1;
const TIMEOUT: c_int = -2;
const DEADLOCK: c_int = -3;
const CHANGED: c_int = -4;
const KILLED: c_int = -5;
const UNDONE: c_int = -6;
const NEW_TABLE: c_int = -7;
const FULL: c_int = -8;
const DAMAGED: c_int = -9;

const ABI_VERSION: u32 = 11;
/// Kept beside the dependency in Cargo.toml; a test holds the two together.
const SUPDB_REV: &str = "9942100053dc6ea7573d836074a5cc3dfe72c10c\0";

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn fail(message: String) -> c_int {
    LAST_ERROR.with(|e| *e.borrow_mut() = message);
    ERR
}

fn stopped(stop: Stop) -> c_int {
    match stop {
        Stop::Timeout => TIMEOUT,
        Stop::Deadlock => DEADLOCK,
        Stop::Changed => CHANGED,
        Stop::Killed => KILLED,
        Stop::Undone => UNDONE,
        Stop::NewTable => NEW_TABLE,
        Stop::Duplicate => DUPLICATE,
        Stop::Full => FULL,
        Stop::Damaged(why) => {
            fail(why);
            DAMAGED
        }
        Stop::Failed(why) => fail(why),
    }
}

fn refused(refusal: Refusal) -> c_int {
    match refusal {
        Refusal::Exists => EXISTS,
        Refusal::Absent => ABSENT,
        Refusal::Failed(why) => fail(why),
    }
}

/// Run a call's body. Where it panics: why.
fn caught(body: impl FnOnce() -> c_int) -> Result<c_int, String> {
    catch_unwind(AssertUnwindSafe(body)).map_err(|panic| {
        let what = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "a panic that is not a message".to_string());
        format!("mysup core panicked: {what}")
    })
}

fn guard(body: impl FnOnce() -> c_int) -> c_int {
    caught(body).unwrap_or_else(fail)
}

/// The same for a call that uses a store.
fn guard_store(store: &Store, body: impl FnOnce() -> c_int) -> c_int {
    caught(body).unwrap_or_else(|why| {
        if store.poisoned() {
            store.host.die(&why);
        }
        fail(why)
    })
}

/// # Safety
/// `ptr` must be valid for `len` bytes.
unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

/// # Safety
/// `ptr` must be valid for `len` of them, or null: then there is no room.
unsafe fn room<'a, T>(ptr: *mut T, len: usize) -> Option<&'a mut [T]> {
    (!ptr.is_null()).then(|| unsafe { std::slice::from_raw_parts_mut(ptr, len) })
}

/// # Safety
/// `ptr` must be valid for `len` bytes.
unsafe fn name_of<'a>(ptr: *const c_char, len: usize) -> Res<&'a str> {
    std::str::from_utf8(unsafe { bytes(ptr.cast(), len) })
        .map_err(|_| "a name that is not UTF-8".to_string())
}

// -- the server ---------------------------------------------------------

/// `mysup_host` of the header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostCalls {
    wait_begins: extern "C" fn(*mut c_void, c_int),
    wait_ends: extern "C" fn(*mut c_void, c_int),
    killed: extern "C" fn(*mut c_void) -> c_int,
    wants_to_know: extern "C" fn(*mut c_void) -> c_int,
    waits_for: extern "C" fn(*mut c_void, *mut c_void),
    log: extern "C" fn(c_int, *const c_char, usize),
    die: extern "C" fn(*const c_char, usize),
    log_grew: extern "C" fn(),
}

impl Host for HostCalls {
    fn log(&self, level: Level, message: &str) {
        (self.log)(level as c_int, message.as_ptr().cast(), message.len());
    }
    fn die(&self, message: &str) {
        (self.die)(message.as_ptr().cast(), message.len());
        std::process::abort();
    }
    fn log_grew(&self) {
        (self.log_grew)();
    }
}

/// A session of the server's, by the pointer it gave.
struct Session {
    session: *mut c_void,
    host: HostCalls,
}

// SAFETY: the pointer is the server's and is only handed back to it, in the
// thread that has the session.
unsafe impl Send for Session {}

fn waited_for(what: For) -> c_int {
    match what {
        For::Row => 0,
        For::Commit => 1,
    }
}

impl Client for Session {
    fn killed(&self) -> bool {
        (self.host.killed)(self.session) != 0
    }
    fn wait_begins(&self, what: For) {
        (self.host.wait_begins)(self.session, waited_for(what));
    }
    fn wait_ends(&self, what: For) {
        (self.host.wait_ends)(self.session, waited_for(what));
    }
    fn session(&self) -> usize {
        self.session as usize
    }
    fn wants_to_know(&self) -> bool {
        (self.host.wants_to_know)(self.session) != 0
    }
    fn waits_for(&self, other: usize) {
        (self.host.waits_for)(self.session, other as *mut c_void);
    }
}

/// What the plugin holds a store by.
pub struct Opened {
    store: Arc<Store>,
    host: HostCalls,
}

/// What it holds a session's transactions by. `trans` is of the thread that has
/// the session, `owner` of any.
pub struct Trx {
    owner: Arc<Owner>,
    store: Arc<Store>,
    trans: UnsafeCell<Trans>,
}

impl Trx {
    /// Run a call's body with the transaction.
    ///
    /// # Safety
    /// Only the thread that has the session, one call at a time.
    unsafe fn with(&self, body: impl FnOnce(&mut Trans) -> Result<c_int, Stop>) -> c_int {
        let trans = unsafe { &mut *self.trans.get() };
        let answer = caught(|| body(trans).unwrap_or_else(stopped));
        answer.unwrap_or_else(|why| {
            let undone = !self.store.poisoned()
                && caught(|| {
                    trans.give_up();
                    OK
                })
                .is_ok();
            if !undone {
                self.store.host.die(&why);
            }
            fail(why)
        })
    }
}

/// `mysup_want` of the header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WantOf {
    lock: u8,
    skip: u8,
    wait_ms: u64,
}

impl WantOf {
    fn read(&self) -> Want {
        Want {
            lock: match self.lock {
                0 => None,
                1 => Some(Mode::Shared),
                _ => Some(Mode::Exclusive),
            },
            most: Duration::from_millis(self.wait_ms),
            skip: self.skip != 0,
        }
    }
}

/// `mysup_entry` of the header.
#[repr(C)]
pub struct EntryOf {
    key: *const u8,
    key_len: usize,
    name: *const u8,
    name_len: usize,
}

type KeysOf = extern "C" fn(*mut c_void, *const u8, *mut u8, *mut u8);

/// The plugin's function that knows a row's keys.
struct Asked(KeysOf, *mut c_void);

impl Shape for Asked {
    fn keys(&self, image: &[u8], key: &mut [u8], runs: &mut [u8]) {
        (self.0)(self.1, image.as_ptr(), key.as_mut_ptr(), runs.as_mut_ptr());
    }
}

/// A table by the pointer the plugin has: on loan, as its count is not moved.
///
/// # Safety
/// The pointer must be from `mysup_table_open`, and not closed.
unsafe fn table_of(table: *const Table) -> ManuallyDrop<Arc<Table>> {
    ManuallyDrop::new(unsafe { Arc::from_raw(table) })
}

// -- settings and counters ----------------------------------------------

/// What the server asked of a store opened from now on (`mysup_option`): supdb's
/// defaults until it asks.
#[derive(Clone, Copy)]
struct Settings {
    read_advice: ReadAdvice,
    zpages: ZPages,
    scan_prefetch: bool,
    /// None is as supdb reads the machine.
    memory_budget: Option<u64>,
}

fn settings() -> &'static RwLock<Settings> {
    static SETTINGS: OnceLock<RwLock<Settings>> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        RwLock::new(Settings {
            read_advice: ReadAdvice::default(),
            zpages: ZPages::default(),
            scan_prefetch: false,
            memory_budget: None,
        })
    })
}

fn set_option(name: &str, value: &str) -> Res<()> {
    let mut s = settings().write().map_err(text)?;
    match (name, value) {
        ("read_advice", "adaptive") => s.read_advice = ReadAdvice::Adaptive,
        ("read_advice", "random") => s.read_advice = ReadAdvice::Random,
        ("read_advice", "normal") => s.read_advice = ReadAdvice::Normal,
        ("read_advice", "prefetch") => s.read_advice = ReadAdvice::Prefetch,
        ("zpages", "auto") => s.zpages = ZPages::Auto,
        ("zpages", "off") => s.zpages = ZPages::Off,
        ("zpages", "always") => s.zpages = ZPages::Always,
        ("scan_prefetch", "off") => s.scan_prefetch = false,
        ("scan_prefetch", "on") => s.scan_prefetch = true,
        ("memory_budget", bytes) => {
            let bytes = bytes.parse().map_err(|e| format!("{name} {bytes}: {e}"))?;
            s.memory_budget = (bytes > 0).then_some(bytes);
        }
        _ => return Err(format!("no option {name} with the value {value}")),
    }
    Ok(())
}

fn options() -> Res<Options> {
    let s = *settings().read().map_err(text)?;
    Ok(Options {
        read_advice: s.read_advice,
        zpages: s.zpages,
        // supdb's experiment: a scan through the compact form asks the kernel
        // for the pages it will cross. Off is supdb's default.
        zpages_scan_prefetch: s.scan_prefetch,
        memory_budget: s.memory_budget,
        ..store::fixed_options()
    })
}

/// Names, each with how to read its number from a `T`.
type Stats<T> = &'static [(&'static str, fn(&T) -> u64)];

/// What the core counts itself.
const STATS: Stats<Store> = &[
    ("commits\0", |s| s.grouped.load(Ordering::Relaxed)),
    ("commit_groups\0", |s| s.groups.load(Ordering::Relaxed)),
    ("commit_syncs\0", |s| s.syncs.load(Ordering::Relaxed)),
    ("prepared\0", |s| s.prepared_now() as u64),
    ("log_names\0", |s| s.log_names() as u64),
    ("folds\0", |s| s.folds.load(Ordering::Relaxed)),
    ("rows_locked\0", |s| s.locks.held() as u64),
    ("lock_waits\0", |s| s.locks.counts.waits.load(Ordering::Relaxed)),
    ("lock_wait_us\0", |s| s.locks.counts.wait_micros.load(Ordering::Relaxed)),
    ("lock_timeouts\0", |s| s.locks.counts.timeouts.load(Ordering::Relaxed)),
    ("deadlocks\0", |s| s.locks.counts.deadlocks.load(Ordering::Relaxed)),
    ("dropped_indexes\0", |s| s.purging() as u64),
    ("store_reopened\0", |s| s.reopened()),
];

/// What supdb counts about its compact form and the reads around it, as the
/// server shows them: the names are supdb's own (`supdb::db::ZCounts`, which
/// supdb keeps for its tests and may change).
const ZSTATS: Stats<supdb::db::ZCounts> = &[
    ("z_gate\0", |c| c.gate as u64),
    ("z_phase\0", |c| c.phase as u64),
    ("z_auto_inert\0", |c| c.auto_inert),
    ("z_partitions\0", |c| c.partitions),
    ("z_form_files\0", |c| c.form_files),
    ("z_file_bytes\0", |c| c.file_bytes),
    ("z_resident_bytes\0", |c| c.resident_bytes),
    ("z_footprint_bytes\0", |c| c.footprint_bytes),
    ("z_reads\0", |c| c.reads),
    ("z_counts\0", |c| c.counts),
    ("z_rawserves\0", |c| c.rawserves),
    ("z_nopage_reads\0", |c| c.nopage_reads),
    ("z_fallbacks\0", |c| c.fallbacks),
    ("z_scans\0", |c| c.scans),
    ("z_raw_scans\0", |c| c.raw_scans),
    ("z_builds\0", |c| c.builds),
    ("z_build_bytes\0", |c| c.build_bytes),
    ("z_build_wall_us\0", |c| c.build_wall_us),
    ("z_attached\0", |c| c.attached),
    ("z_sel_switches\0", |c| c.sel_switches),
    ("z_sel_installs\0", |c| c.sel_installs),
    ("z_sel_exit_e1\0", |c| c.sel_exit_e1),
    ("z_sel_exit_e2\0", |c| c.sel_exit_e2),
    ("z_sel_exit_e3\0", |c| c.sel_exit_e3),
    ("z_sel_trials\0", |c| c.sel_trials),
    ("z_sel_trials_back\0", |c| c.sel_trials_back),
    ("z_sel_threads\0", |c| c.sel_threads),
    ("z_sel_t_f_ns\0", |c| c.sel_t_f_ns),
    ("z_sel_t_hit_ns\0", |c| c.sel_t_hit_ns),
    ("z_sel_t_z_ns\0", |c| c.sel_t_z_ns),
    ("z_model_hash_bytes\0", |c| c.model_hash_bytes),
    ("z_model_record_bytes\0", |c| c.model_record_bytes),
    ("z_model_whole_bytes\0", |c| c.model_whole_bytes),
    ("z_hot_raw\0", |c| c.hot_raw),
    ("z_hot_back\0", |c| c.hot_back),
    ("z_hot_raw_now\0", |c| c.hot_raw_now),
    ("z_raw_dropped\0", |c| c.raw_dropped),
    ("z_block_willneeds\0", |c| c.block_willneeds),
    ("z_willneed_asks\0", |c| c.willneed_asks),
    ("z_prefetches\0", |c| c.prefetches),
    ("z_census_reads\0", |c| c.census_reads),
    ("z_census_read_faults\0", |c| c.census_read_faults),
    ("z_census_scans\0", |c| c.census_scans),
    ("z_census_scan_faults\0", |c| c.census_scan_faults),
    ("z_census_windows\0", |c| c.census_windows),
    ("z_census_mixed\0", |c| c.census_mixed),
    ("z_census_moved\0", |c| c.census_moved),
    ("z_census_stamped\0", |c| c.census_stamped),
    ("z_census_busy_ns\0", |c| c.census_busy_ns),
    ("z_census_cpu_ns\0", |c| c.census_cpu_ns),
    ("z_census_t_f_ns\0", |c| c.census_t_f_ns),
    ("z_census_t_hit_ns\0", |c| c.census_t_hit_ns),
    ("z_census_t_hit_scan_ns\0", |c| c.census_t_hit_scan_ns),
    ("z_census_t_z_ns\0", |c| c.census_t_z_ns),
    ("z_census_t_z_scan_ns\0", |c| c.census_t_z_scan_ns),
    ("z_sel_t_hit_scan_ns\0", |c| c.sel_t_hit_scan_ns),
    ("z_sel_t_z_scan_ns\0", |c| c.sel_t_z_scan_ns),
    ("z_cover_looks\0", |c| c.cover_looks),
];

// -- the boundary -------------------------------------------------------

#[no_mangle]
pub extern "C" fn mysup_abi_version() -> u32 {
    ABI_VERSION
}

#[no_mangle]
pub extern "C" fn mysup_supdb_rev() -> *const c_char {
    SUPDB_REV.as_ptr().cast()
}

/// # Safety
/// `buf` must be valid for `cap` bytes, or null with `cap` zero.
#[no_mangle]
pub unsafe extern "C" fn mysup_last_error(buf: *mut c_char, cap: usize) -> usize {
    LAST_ERROR.with(|e| {
        let message = e.borrow();
        if !buf.is_null() && cap > 0 {
            let n = message.len().min(cap - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(message.as_ptr(), buf.cast::<u8>(), n);
                *buf.add(n) = 0;
            }
        }
        message.len()
    })
}

/// # Safety
/// `name` and `value` must be NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn mysup_option(name: *const c_char, value: *const c_char) -> c_int {
    guard(|| {
        let of = |s: *const c_char| unsafe { CStr::from_ptr(s) }.to_str().map_err(text);
        let set = || set_option(of(name)?, of(value)?);
        set().map_or_else(fail, |()| OK)
    })
}

/// # Safety
/// `dir` must be valid for `dir_len` bytes, `host` and `out` for their types.
#[no_mangle]
pub unsafe extern "C" fn mysup_start(
    dir: *const c_char,
    dir_len: usize,
    host: *const HostCalls,
    out: *mut *mut Opened,
) -> c_int {
    guard(|| {
        let host = unsafe { *host };
        let open = || {
            let dir = PathBuf::from(unsafe { name_of(dir, dir_len) }?);
            Store::open(&dir, options()?, Arc::new(host))
        };
        match open() {
            Ok(store) => {
                unsafe { *out = Box::into_raw(Box::new(Opened { store, host })) };
                OK
            }
            Err(why) => fail(why),
        }
    })
}

/// # Safety
/// `opened` must be from `mysup_start`, and nobody may use it any more.
#[no_mangle]
pub unsafe extern "C" fn mysup_stop(opened: *mut Opened) -> c_int {
    guard(|| {
        let opened = unsafe { Box::from_raw(opened) };
        opened.store.close().map_or_else(fail, |()| OK)
    })
}

#[no_mangle]
pub extern "C" fn mysup_stat_count() -> usize {
    STATS.len() + ZSTATS.len()
}

#[no_mangle]
pub extern "C" fn mysup_stat_name(i: usize) -> *const c_char {
    let names = STATS.iter().map(|s| s.0).chain(ZSTATS.iter().map(|s| s.0));
    names.into_iter().nth(i).map_or(std::ptr::null(), |name| name.as_ptr().cast())
}

/// # Safety
/// `opened` must be open and `out` valid for `n` words.
#[no_mangle]
pub unsafe extern "C" fn mysup_stats(opened: *const Opened, out: *mut u64, n: usize) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let form = store.with_template(|reader| reader.zpage_counts());
        let own = STATS.iter().map(|s| s.1(store));
        let all = own.chain(ZSTATS.iter().map(|s| form.as_ref().map_or(0, s.1)));
        for (i, value) in all.take(n).enumerate() {
            unsafe { *out.add(i) = value };
        }
        OK
    })
}

// -- tables --

/// # Safety
/// `opened` must be open, `name` valid for `name_len` bytes, `columns` for `n` numbers
/// and `ends` for as many as those say together.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_create(
    opened: *const Opened,
    name: *const c_char,
    name_len: usize,
    columns: *const u8,
    ends: *const u16,
    n: usize,
    next: u64,
    replace: c_int,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let create = || {
            let name = unsafe { name_of(name, name_len) }?;
            let columns = unsafe { std::slice::from_raw_parts(columns, n) };
            let all = columns.iter().map(|n| usize::from(*n)).sum();
            let mut left = unsafe { std::slice::from_raw_parts(ends, all) };
            let mut one = |n: &u8| left.split_off(..usize::from(*n)).unwrap();
            let ends: Vec<&[u16]> = columns.iter().map(&mut one).collect();
            store.create(name, &ends, next, replace != 0)
        };
        create().map_or_else(refused, |()| OK)
    })
}

/// # Safety
/// `opened` must be open and `name` valid for `name_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_drop(
    opened: *const Opened,
    name: *const c_char,
    name_len: usize,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let drop = || store.drop_table(unsafe { name_of(name, name_len) }?);
        drop().map_or_else(refused, |()| OK)
    })
}

/// # Safety
/// As `mysup_table_drop`.
#[no_mangle]
pub unsafe extern "C" fn mysup_tables_drop(
    opened: *const Opened,
    prefix: *const c_char,
    prefix_len: usize,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let drop = || store.drop_all(unsafe { name_of(prefix, prefix_len) }?);
        drop().map_or_else(fail, |()| OK)
    })
}

/// # Safety
/// `opened` must be open, and the names valid for their lengths.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_rename(
    opened: *const Opened,
    from: *const c_char,
    from_len: usize,
    to: *const c_char,
    to_len: usize,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let rename = || {
            let (from, to) = unsafe { (name_of(from, from_len)?, name_of(to, to_len)?) };
            store.rename(from, to)
        };
        rename().map_or_else(refused, |()| OK)
    })
}

/// # Safety
/// `opened` must be open; `each` is called with `arg`.
#[no_mangle]
pub unsafe extern "C" fn mysup_tables(
    opened: *const Opened,
    each: extern "C" fn(*mut c_void, *const c_char, usize),
    arg: *mut c_void,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        for name in store.all_tables() {
            each(arg, name.as_ptr().cast(), name.len());
        }
        OK
    })
}

/// # Safety
/// `opened` must be open, `name` valid for `name_len` bytes and `out` for a
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_open(
    opened: *const Opened,
    name: *const c_char,
    name_len: usize,
    out: *mut *const Table,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || match unsafe { name_of(name, name_len) }.map(|n| store.table(n)) {
        Ok(Some(table)) => {
            unsafe { *out = Arc::into_raw(table) };
            OK
        }
        Ok(None) => ABSENT,
        Err(why) => fail(why),
    })
}

/// # Safety
/// `table` must be from `mysup_table_open`, and closed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_close(table: *const Table) {
    guard(|| {
        drop(unsafe { Arc::from_raw(table) });
        OK
    });
}

/// # Safety
/// `table` must be open, index `i` one of its own, and `out` valid for 5 bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_index_prefix(table: *const Table, i: usize, out: *mut u8) -> usize {
    let prefix = unsafe { &(&(*table).indexes)[i].prefix };
    unsafe { std::ptr::copy_nonoverlapping(prefix.as_ptr(), out, prefix.len()) };
    prefix.len()
}

// -- transactions --

/// # Safety
/// `opened` must be open; `session` is handed back to the host's functions.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_new(opened: *const Opened, session: *mut c_void) -> *mut Trx {
    let opened = unsafe { &*opened };
    let client = Box::new(Session { session, host: opened.host });
    let trans = Trans::new(opened.store.clone(), client);
    Box::into_raw(Box::new(Trx {
        owner: trans.owner.clone(),
        store: opened.store.clone(),
        trans: UnsafeCell::new(trans),
    }))
}

/// # Safety
/// `trx` must be from `mysup_trx_new`, and nobody may use it any more.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_free(trx: *mut Trx) {
    let trx = unsafe { Box::from_raw(trx) };
    let store = trx.store.clone();
    guard_store(&store, || {
        drop(trx);
        OK
    });
}

/// # Safety
/// `trx` must be alive. From any thread.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_kill(trx: *const Trx) {
    guard(|| {
        unsafe { &(*trx).owner }.stir();
        OK
    });
}

/// # Safety
/// `trx` must be the calling session's: so for every call with one below.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_begin(
    trx: *const Trx,
    isolation: c_int,
    alone: c_int,
    most: u64,
) {
    unsafe { &*trx }.with_nothing(|trans| {
        let isolation = if isolation == 0 { Isolation::Committed } else { Isolation::Repeatable };
        trans.begin(isolation, alone != 0, usize::try_from(most).unwrap_or(usize::MAX));
    });
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_statement(trx: *const Trx, undo: c_int) {
    unsafe { &*trx }.with_nothing(|trans| trans.end_statement(undo != 0));
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_prepare(
    trx: *const Trx,
    name: *const u8,
    name_len: usize,
    own: c_int,
) -> c_int {
    let name = unsafe { bytes(name, name_len) };
    unsafe { (*trx).with(|trans| trans.prepare(name, own != 0).map(|()| OK)) }
}

/// # Safety
/// As `mysup_trx_begin`, or from another thread while the session waits for it.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_commit_in_order(trx: *const Trx) {
    unsafe { &*trx }.with_nothing(|trans| trans.commit_in_order());
}

/// # Safety
/// As `mysup_trx_commit_in_order`, and `group` must be valid, with all it points to.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_commit_logged(
    trx: *const Trx,
    group: *const GroupOf,
    sure: c_int,
) -> c_int {
    let trx = unsafe { &*trx };
    trx.with(|trans| {
        let entry = trx.store.log_entry(unsafe { (*group).read() });
        if sure != 0 {
            return trans.commit_surely(entry).map(|()| OK);
        }
        trans.commit_logged(entry);
        Ok(OK)
    })
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_commit(trx: *const Trx, sync: c_int) -> c_int {
    unsafe { (*trx).with(|trans| trans.commit_and(sync != 0).map(|()| OK)) }
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_rollback(trx: *const Trx) {
    unsafe { &*trx }.with_nothing(|trans| trans.rollback());
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_leave(trx: *const Trx) {
    unsafe { &*trx }.with_nothing(|trans| trans.leave());
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_is_prepared(trx: *const Trx) -> c_int {
    c_int::from(unsafe { (*(*trx).trans.get()).is_prepared() })
}

/// # Safety
/// As `mysup_trx_commit_in_order`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_in_line(trx: *const Trx) -> c_int {
    let mut queued = false;
    unsafe { &*trx }.with_nothing(|trans| queued = trans.is_queued());
    c_int::from(queued)
}

// -- the server's binary log --

/// `mysup_log_at` of the header.
#[repr(C)]
pub struct AtOf {
    file: u64,
    offset: u64,
    state: c_int,
}

/// `mysup_log_group` of the header.
#[repr(C)]
pub struct GroupOf {
    first: *const u8,
    first_len: usize,
    rest: *const u8,
    rest_len: usize,
    pieces: [*mut Running; 2],
    state: *const u8,
    state_len: usize,
    xid: *const u8,
    xid_len: usize,
}

impl GroupOf {
    /// # Safety
    /// The pointers must be valid for their lengths, and what is in `pieces` nobody
    /// else's, or null.
    unsafe fn read<'a>(&self) -> Group<'a> {
        unsafe {
            let running = self.pieces.iter().filter(|p| !p.is_null());
            Group {
                first: bytes(self.first, self.first_len),
                rest: bytes(self.rest, self.rest_len),
                pieces: running.filter_map(|p| (**p).take()).collect(),
                state: bytes(self.state, self.state_len),
                xid: (!self.xid.is_null()).then(|| bytes(self.xid, self.xid_len)),
            }
        }
    }
}

type Each = extern "C" fn(*mut c_void, *const u8, usize) -> c_int;

fn done(result: Res<()>) -> c_int {
    result.map_or_else(fail, |()| OK)
}

/// # Safety
/// `opened` must be open: so for every call below. `out` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_next(opened: *const Opened, out: *mut AtOf) {
    let at = unsafe { &(*opened).store }.log_at();
    let at = AtOf { file: at.file, offset: at.offset, state: c_int::from(at.state) };
    unsafe { *out = at };
}

/// # Safety
/// As `mysup_log_next`.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_most(opened: *const Opened, bytes: u64) {
    unsafe { &(*opened).store }.log_most(bytes);
}

/// # Safety
/// As `mysup_log_next`.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_begun(opened: *const Opened) -> c_int {
    c_int::from(unsafe { &(*opened).store }.log_begun())
}

/// # Safety
/// `state` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_flush(
    opened: *const Opened,
    state: *const u8,
    len: usize,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || done(store.log_flush(unsafe { bytes(state, len) })))
}

/// # Safety
/// `state` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_reset(
    opened: *const Opened,
    state: *const u8,
    len: usize,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || done(store.log_reset(unsafe { bytes(state, len) })))
}

/// # Safety
/// As `mysup_log_next`.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_purge(opened: *const Opened, first: u64) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || done(store.log_purge(first)))
}

/// `mysup_log_file` of the header.
#[repr(C)]
pub struct FileOf {
    number: u64,
    size: u64,
    made: u64,
}

/// # Safety
/// `each` is handed `to` and a file that is valid while it runs.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_files(
    opened: *const Opened,
    each: extern "C" fn(*mut c_void, *const FileOf),
    to: *mut c_void,
) {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        for file in store.log_files() {
            each(to, &FileOf { number: file.number, size: file.size, made: file.made });
        }
        OK
    });
}

/// # Safety
/// `each` is handed `to` and bytes that are valid while it runs.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_first_state(
    opened: *const Opened,
    each: Each,
    to: *mut c_void,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || match store.log_first_state() {
        Ok(state) => each(to, state.as_ptr(), state.len()),
        Err(why) => fail(why),
    })
}

// What is written while a transaction runs, and a group that is written by itself.

/// # Safety
/// As `mysup_log_next`.
#[no_mangle]
pub unsafe extern "C" fn mysup_running_new(opened: *const Opened) -> *mut Running {
    Box::into_raw(Box::new(Running::new(unsafe { (*opened).store.clone() })))
}

/// # Safety
/// `running` must be from `mysup_running_new` or null, and freed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_running_free(running: *mut Running) {
    if !running.is_null() {
        guard(|| {
            drop(unsafe { Box::from_raw(running) });
            OK
        });
    }
}

/// # Safety
/// `running` must be from `mysup_running_new` and nobody else's now: so for every
/// call with one. `data` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_running_write(
    running: *mut Running,
    data: *const u8,
    len: usize,
) -> c_int {
    let running = unsafe { &mut *running };
    guard(|| done(running.write(unsafe { bytes(data, len) })))
}

/// # Safety
/// As `mysup_running_write`.
#[no_mangle]
pub unsafe extern "C" fn mysup_running_savepoint(running: *const Running) -> usize {
    unsafe { &*running }.savepoint()
}

/// # Safety
/// As `mysup_running_write`.
#[no_mangle]
pub unsafe extern "C" fn mysup_running_back_to(running: *mut Running, savepoint: usize) {
    unsafe { &mut *running }.back_to(savepoint);
}

/// # Safety
/// As `mysup_running_write`.
#[no_mangle]
pub unsafe extern "C" fn mysup_running_reset(running: *mut Running) {
    let running = unsafe { &mut *running };
    guard(|| {
        running.reset();
        OK
    });
}

/// # Safety
/// `group` must be valid, with all it points to; `running` may be in it.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_write(
    opened: *const Opened,
    running: *mut Running,
    group: *const GroupOf,
    sure: c_int,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let entry = store.log_entry(unsafe { (*group).read() });
        done(unsafe { &mut *running }.log(entry, sure != 0))
    })
}

/// # Safety
/// As `mysup_log_write`.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_written(opened: *const Opened, running: *mut Running) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || done(unsafe { &mut *running }.logged()))
}

// Transactions the log has by name.

/// # Safety
/// `xid` must be valid for `len` bytes, and `running` may be null.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_prepare(
    opened: *const Opened,
    xid: *const u8,
    len: usize,
    engines: u32,
    running: *mut Running,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let pieces = unsafe { running.as_mut() }.and_then(Running::take);
        done(store.log_prepare(unsafe { bytes(xid, len) }, engines, pieces))
    })
}

/// # Safety
/// `xid` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_roll_back(
    opened: *const Opened,
    xid: *const u8,
    len: usize,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || done(store.log_roll_back(unsafe { bytes(xid, len) })))
}

/// # Safety
/// `xid` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_waits(
    opened: *const Opened,
    xid: *const u8,
    len: usize,
) -> c_int {
    c_int::from(unsafe { &(*opened).store }.log_waits(unsafe { bytes(xid, len) }))
}

/// # Safety
/// `xid` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_over(opened: *const Opened, xid: *const u8, len: usize) -> u64 {
    let store = unsafe { &(*opened).store };
    let mut all = 0;
    guard_store(store, || {
        all = store.log_over(unsafe { bytes(xid, len) }).unwrap_or(0);
        OK
    });
    all
}

/// # Safety
/// `opened` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_forget(opened: *const Opened, all: u64) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || done(store.log_forget(if all == 0 { store.log_all_over() } else { all })))
}

/// # Safety
/// `each` is handed `to`, bytes that are valid while it runs, what the log says and
/// how many engines there are.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_xids(
    opened: *const Opened,
    each: extern "C" fn(*mut c_void, *const u8, usize, c_int, u32),
    to: *mut c_void,
) {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        for (name, xid) in store.log_xids() {
            each(to, name.as_ptr(), name.len(), xid.said as c_int, xid.engines);
        }
        OK
    });
}

// Reading it.

/// A reader for the caller, or what became of it.
fn hand_over(reader: Res<Option<Tailing>>, out: *mut *mut Tailing) -> c_int {
    match reader {
        Ok(Some(reader)) => {
            // SAFETY: the callers say that it is valid.
            unsafe { *out = Box::into_raw(Box::new(reader)) };
            FOUND
        }
        Ok(None) => ABSENT,
        Err(why) => fail(why),
    }
}

/// # Safety
/// `test` is handed `to` and bytes that are valid while it runs, and `out` must be
/// valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_find(
    opened: *const Opened,
    test: Each,
    to: *mut c_void,
    out: *mut *mut Tailing,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let test = |state: &[u8]| match test(to, state.as_ptr(), state.len()) {
            OK => Ok(false),
            FOUND => Ok(true),
            _ => Err("a GTID state cannot be read".to_string()),
        };
        hand_over(store.log_find(test), out)
    })
}

/// # Safety
/// `out` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_seek(
    opened: *const Opened,
    first: c_int,
    file: u64,
    offset: u64,
    out: *mut *mut Tailing,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || hand_over(store.log_seek((first == 0).then_some(file), offset), out))
}

/// # Safety
/// `reader` must be from one of the two above or null, and closed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_close(reader: *mut Tailing) {
    if !reader.is_null() {
        drop(unsafe { Box::from_raw(reader) });
    }
}

/// # Safety
/// `reader` must be open and nobody else's: so for every call with one. `buf` must
/// be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_read(reader: *mut Tailing, buf: *mut u8, len: usize) -> i64 {
    let (reader, mut got) = (unsafe { &mut *reader }, 0);
    let answer = guard(|| match reader.read(unsafe { room(buf, len) }.unwrap_or_default()) {
        Ok(n) => {
            got = n as i64;
            OK
        }
        Err(why) => fail(why),
    });
    if answer == OK {
        got
    } else {
        -1
    }
}

/// # Safety
/// As `mysup_log_read`.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_available(reader: *const Tailing) -> c_int {
    c_int::from(unsafe { &*reader }.available())
}

/// # Safety
/// `out` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_where(reader: *const Tailing, out: *mut AtOf) {
    let reader = unsafe { &*reader };
    unsafe { *out = AtOf { file: reader.file, offset: reader.offset, state: 0 } };
}

/// # Safety
/// As `mysup_log_read`.
#[no_mangle]
pub unsafe extern "C" fn mysup_log_only_this_file(reader: *mut Tailing) {
    unsafe { &mut *reader }.only_this_file();
}

// -- what is prepared and has no session --

/// # Safety
/// `opened` must be open; `each` is handed `to` and bytes that are valid while it
/// runs.
#[no_mangle]
pub unsafe extern "C" fn mysup_prepared(
    opened: *const Opened,
    most: usize,
    each: extern "C" fn(*mut c_void, *const u8, usize),
    to: *mut c_void,
) -> usize {
    let store = unsafe { &(*opened).store };
    let mut names = Vec::new();
    guard_store(store, || {
        names = store.prepared.tell(most);
        OK
    });
    names.iter().for_each(|name| each(to, name.as_ptr(), name.len()));
    names.len()
}

/// # Safety
/// `opened` must be open and `name` valid for `name_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_decide(
    opened: *const Opened,
    name: *const u8,
    name_len: usize,
    commit: c_int,
) -> c_int {
    let store = unsafe { &(*opened).store };
    let name = unsafe { bytes(name, name_len) };
    guard_store(store, || match store.decide_alone(name, commit != 0) {
        Some(done) => done.map_or_else(fail, |()| OK),
        None => ABSENT,
    })
}

/// # Safety
/// `opened` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_reach(opened: *const Opened, sync: c_int) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || store.reach(sync != 0).map_or_else(fail, |()| OK))
}

/// # Safety
/// `opened` must be open and `name` valid for `name_len` bytes; `session` is handed
/// back to the host, where it is not null.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_wait(
    opened: *const Opened,
    name: *const c_char,
    name_len: usize,
    session: *mut c_void,
    most_ms: u64,
) -> c_int {
    let Opened { store, host } = unsafe { &*opened };
    guard_store(store, || {
        let table = match unsafe { name_of(name, name_len) } {
            Ok(name) => store.table(name),
            Err(why) => return fail(why),
        };
        let Some(table) = table else {
            return ABSENT;
        };
        let killed = || !session.is_null() && (host.killed)(session) != 0;
        let most = Duration::from_millis(most_ms);
        match store.prepared.wait_for(table.primary().id, most, killed) {
            Ok(()) => OK,
            Err(Refused::Killed) => KILLED,
            Err(_) => TIMEOUT,
        }
    })
}

// -- altering a table --

/// `mysup_move` of the header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MoveOf {
    from: u32,
    to: u32,
    length: u32,
}

/// `mysup_bit` of the header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BitOf {
    from: u16,
    to: u16,
    from_mask: u8,
    to_mask: u8,
}

/// `mysup_recast` of the header.
#[repr(C)]
pub struct RecastOf {
    length: usize,
    row: *const u8,
    moves: *const MoveOf,
    n_moves: usize,
    signs: *const MoveOf,
    n_signs: usize,
    bits: *const BitOf,
    n_bits: usize,
}

/// `mysup_part` of the header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PartOf {
    at: u32,
    width: u8,
    with_sign: u8,
    last: u8,
}

/// # Safety
/// `ptr` must be valid for `len` of them.
unsafe fn items<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }
}

impl RecastOf {
    /// # Safety
    /// Everything it points to must be valid, and `row` for `row_len` bytes.
    unsafe fn read(&self, row_len: usize) -> Recast {
        let moves = |at, n| {
            let all = unsafe { items::<MoveOf>(at, n) }.iter();
            all.map(|m| Move { from: m.from, to: m.to, len: m.length }).collect()
        };
        let bits = unsafe { items(self.bits, self.n_bits) }.iter();
        Recast {
            length: self.length as u32,
            base: unsafe { bytes(self.row, row_len) }.to_vec(),
            moves: moves(self.moves, self.n_moves),
            signs: moves(self.signs, self.n_signs),
            bits: bits
                .map(|b| Bit { from: (b.from, b.from_mask), to: (b.to, b.to_mask) })
                .collect(),
        }
    }
}

/// # Safety
/// `opened` and `table` must be open, `recast` null or valid with all it points
/// to, `parts` valid for `n_parts` and `out` for a pointer.
#[no_mangle]
pub unsafe extern "C" fn mysup_alter_begin(
    opened: *const Opened,
    table: *const Table,
    recast: *const RecastOf,
    row_len: usize,
    parts: *const PartOf,
    n_parts: usize,
    out: *mut *mut Alter,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || {
        let table = unsafe { table_of(table) };
        let recast = unsafe { recast.as_ref().map(|r| r.read(row_len)) };
        let mut fresh = Vec::new();
        for parts in unsafe { items(parts, n_parts) }.split_inclusive(|p| p.last != 0) {
            let part = |p: &PartOf| Part { at: p.at, width: p.width, signed: p.with_sign != 0 };
            fresh.push(parts.iter().map(part).collect());
        }
        match Alter::begin(store, &table, recast, row_len, fresh) {
            Ok(alter) => {
                unsafe { *out = Box::into_raw(Box::new(alter)) };
                OK
            }
            Err(why) => fail(why),
        }
    })
}

/// # Safety
/// `opened` must be open, `alter` from `mysup_alter_begin`, `dir` valid for
/// `dir_len` bytes; `session` is handed back to the host.
#[no_mangle]
pub unsafe extern "C" fn mysup_alter_fill(
    opened: *const Opened,
    alter: *const Alter,
    session: *mut c_void,
    dir: *const c_char,
    dir_len: usize,
) -> c_int {
    let Opened { store, host } = unsafe { &*opened };
    guard_store(store, || {
        let dir = match unsafe { name_of(dir, dir_len) } {
            Ok(dir) => PathBuf::from(dir),
            Err(why) => return fail(why),
        };
        match unsafe { &*alter }.fill(&dir, || (host.killed)(session) != 0) {
            Ok(true) => OK,
            Ok(false) => KILLED,
            Err(why) => fail(why),
        }
    })
}

/// # Safety
/// As `mysup_alter_fill`; `name` must be valid for `name_len` bytes and `indexes`
/// for `n` numbers.
#[no_mangle]
pub unsafe extern "C" fn mysup_alter_enter(
    opened: *const Opened,
    alter: *mut Alter,
    name: *const c_char,
    name_len: usize,
    indexes: *const u32,
    n: usize,
    next: u64,
) -> c_int {
    guard_store(unsafe { &(*opened).store }, || {
        let name = match unsafe { name_of(name, name_len) } {
            Ok(name) => name,
            Err(why) => return fail(why),
        };
        let alter = unsafe { &mut *alter };
        let old = alter.indexes();
        let source = |i: &u32| match *i as usize {
            i if i < old => Source::Old(i),
            i => Source::New(i - old),
        };
        let indexes: Vec<Source> = unsafe { items(indexes, n) }.iter().map(source).collect();
        let next = (next > 0).then_some(next);
        alter.enter(name, &indexes, next).map_or_else(refused, |()| OK)
    })
}

/// # Safety
/// `alter` must be null or from `mysup_alter_begin`, and freed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_alter_free(alter: *mut Alter) {
    if !alter.is_null() {
        guard(|| {
            drop(unsafe { Box::from_raw(alter) });
            OK
        });
    }
}

/// # Safety
/// `table` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_forms(table: *const Table) -> usize {
    unsafe { &*table }.layout.forms()
}

/// # Safety
/// `table` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_version(table: *const Table) -> u64 {
    unsafe { &*table }.version
}

/// # Safety
/// `opened` must be open and `name` valid for `name_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_is(
    opened: *const Opened,
    name: *const c_char,
    name_len: usize,
    version: u64,
) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || match unsafe { name_of(name, name_len) } {
        Ok(name) if store.table(name).is_some_and(|t| t.version == version) => FOUND,
        Ok(_) => OK,
        Err(why) => fail(why),
    })
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_view(trx: *const Trx) -> c_int {
    unsafe { (*trx).with(|trans| trans.take_view().map(|()| OK)) }
}

/// # Safety
/// As `mysup_trx_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_trx_locks(trx: *const Trx) -> u64 {
    unsafe { (*(*trx).trans.get()).locks() as u64 }
}

/// # Safety
/// As `mysup_trx_begin`, and `out` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_savepoint_set(trx: *const Trx, out: *mut Savepoint) {
    unsafe { &*trx }.with_nothing(|trans| unsafe { *out = trans.savepoint() });
}

/// # Safety
/// As `mysup_trx_begin`, and `to` must be a savepoint of this transaction.
#[no_mangle]
pub unsafe extern "C" fn mysup_savepoint_undo(trx: *const Trx, to: *const Savepoint) {
    unsafe { &*trx }.with_nothing(|trans| trans.back_to(unsafe { *to }));
}

/// # Safety
/// As `mysup_savepoint_undo`.
#[no_mangle]
pub unsafe extern "C" fn mysup_savepoint_release(trx: *const Trx, which: *const Savepoint) {
    unsafe { &*trx }.with_nothing(|trans| trans.forget(unsafe { *which }));
}

impl Trx {
    /// The same as `with` for what cannot fail.
    fn with_nothing(&self, body: impl FnOnce(&mut Trans)) {
        // SAFETY: the callers say so.
        unsafe {
            self.with(|trans| {
                body(trans);
                Ok(OK)
            })
        };
    }
}

// -- reading --

/// # Safety
/// `table` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_cursor_open(table: *const Table) -> *mut Cursor {
    let table = unsafe { table_of(table) };
    Box::into_raw(Box::new(Cursor::new(Arc::clone(&table))))
}

/// # Safety
/// `cursor` must be from `mysup_cursor_open`, and closed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_cursor_close(cursor: *mut Cursor) {
    drop(unsafe { Box::from_raw(cursor) });
}

/// # Safety
/// `cursor` must be open and nobody else's: so for every call with one below.
#[no_mangle]
pub unsafe extern "C" fn mysup_cursor_stop(cursor: *mut Cursor) {
    unsafe { &mut *cursor }.stop();
}

/// # Safety
/// The pointers must be valid for their lengths: so for every call below.
#[no_mangle]
pub unsafe extern "C" fn mysup_get(
    cursor: *mut Cursor,
    trx: *const Trx,
    want: *const WantOf,
    key: *const u8,
    key_len: usize,
    row: *mut u8,
    row_len: usize,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let (key, want) = (bytes(key, key_len), (*want).read());
            let row = room(row, row_len).unwrap_or_default();
            Ok(if (*cursor).get(trans, key, &want, row)? { FOUND } else { OK })
        })
    }
}

/// # Safety
/// As `mysup_get`.
#[no_mangle]
pub unsafe extern "C" fn mysup_seek(
    cursor: *mut Cursor,
    index: usize,
    want: *const WantOf,
    from: *const u8,
    from_len: usize,
    to: *const u8,
    to_len: usize,
    max_keys: u64,
) {
    guard(|| {
        let (from, to) = unsafe { (bytes(from, from_len), bytes(to, to_len)) };
        let to = (!to.is_empty()).then_some(to);
        unsafe { (*cursor).seek(index, from, to, max_keys, (*want).read()) };
        OK
    });
}

/// An entry as the header has it, on loan from the cursor.
fn lend(found: Option<cursor::Found>, out: *mut EntryOf) -> c_int {
    let Some(found) = found else {
        return OK;
    };
    let entry = EntryOf {
        key: found.key.as_ptr(),
        key_len: found.key.len(),
        name: found.name.as_ptr(),
        name_len: found.name.len(),
    };
    // SAFETY: the callers say that it is valid.
    unsafe { *out = entry };
    FOUND
}

/// # Safety
/// As `mysup_get`; `row` may be null.
#[no_mangle]
pub unsafe extern "C" fn mysup_next(
    cursor: *mut Cursor,
    trx: *const Trx,
    row: *mut u8,
    row_len: usize,
    entry: *mut EntryOf,
) -> c_int {
    unsafe { (*trx).with(|trans| Ok(lend((*cursor).next(trans, room(row, row_len))?, entry))) }
}

/// # Safety
/// As `mysup_next`.
#[no_mangle]
pub unsafe extern "C" fn mysup_last(
    cursor: *mut Cursor,
    trx: *const Trx,
    index: usize,
    want: *const WantOf,
    from: *const u8,
    from_len: usize,
    to: *const u8,
    to_len: usize,
    row: *mut u8,
    row_len: usize,
    entry: *mut EntryOf,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let (from, to) = (bytes(from, from_len), bytes(to, to_len));
            let to = (!to.is_empty()).then_some(to);
            let row = room(row, row_len);
            Ok(lend((*cursor).last(trans, index, from, to, (*want).read(), row)?, entry))
        })
    }
}

/// # Safety
/// As `mysup_get`.
#[no_mangle]
pub unsafe extern "C" fn mysup_unlock(cursor: *const Cursor, trx: *const Trx) {
    unsafe { &*trx }.with_nothing(|trans| unsafe { &*cursor }.unlock(trans));
}

// -- writing --

/// # Safety
/// As `mysup_get`.
#[no_mangle]
pub unsafe extern "C" fn mysup_insert(
    table: *const Table,
    trx: *const Trx,
    key: *const u8,
    key_len: usize,
    row: *const u8,
    row_len: usize,
    runs: *const u8,
    runs_len: usize,
    replaces: c_int,
    wait_ms: u64,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let (key, row) = (bytes(key, key_len), bytes(row, row_len));
            let (runs, most) = (bytes(runs, runs_len), Duration::from_millis(wait_ms));
            let found = if replaces != 0 { Mode::Exclusive } else { Mode::Shared };
            trans.insert(&table_of(table), key, row, runs, found, most).map(|()| OK)
        })
    }
}

/// # Safety
/// As `mysup_get`; `new_key` may be null.
#[no_mangle]
pub unsafe extern "C" fn mysup_update(
    table: *const Table,
    trx: *const Trx,
    key: *const u8,
    key_len: usize,
    new_key: *const u8,
    row: *const u8,
    row_len: usize,
    changed: u64,
    runs: *const u8,
    runs_len: usize,
    wait_ms: u64,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let new_key = (!new_key.is_null()).then(|| bytes(new_key, key_len));
            let (key, row) = (bytes(key, key_len), bytes(row, row_len));
            let (runs, most) = (bytes(runs, runs_len), Duration::from_millis(wait_ms));
            trans.update(&table_of(table), key, new_key, row, changed, runs, most).map(|()| OK)
        })
    }
}

/// # Safety
/// As `mysup_get`.
#[no_mangle]
pub unsafe extern "C" fn mysup_delete(
    table: *const Table,
    trx: *const Trx,
    key: *const u8,
    key_len: usize,
    runs: *const u8,
    runs_len: usize,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let (key, runs) = (bytes(key, key_len), bytes(runs, runs_len));
            trans.delete(&table_of(table), key, runs).map(|()| OK)
        })
    }
}

/// # Safety
/// `table` must be open and `trx` the calling session's.
#[no_mangle]
pub unsafe extern "C" fn mysup_copy_begin(table: *const Table, trx: *const Trx, still: c_int) {
    let table = unsafe { table_of(table) };
    unsafe { &*trx }.with_nothing(|trans| trans.begin_copy(&table, still != 0));
}

/// # Safety
/// As `mysup_copy_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_copy_end(table: *const Table, trx: *const Trx) -> c_int {
    unsafe { (*trx).with(|trans| trans.end_copy(&table_of(table)).map(|()| OK)) }
}

/// # Safety
/// As `mysup_copy_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_copy_abort(table: *const Table, trx: *const Trx) -> c_int {
    unsafe { (*trx).with(|trans| Ok(if trans.abort_copy(&table_of(table)) { FOUND } else { OK })) }
}

/// # Safety
/// `table` must be open: so for every call with a table alone below.
#[no_mangle]
pub unsafe extern "C" fn mysup_auto_reserve(
    table: *const Table,
    offset: u64,
    increment: u64,
    n: u64,
    max: u64,
) -> u64 {
    unsafe { &*table }.reserve(offset, increment, n, max)
}

/// # Safety
/// As `mysup_auto_reserve`.
#[no_mangle]
pub unsafe extern "C" fn mysup_auto_raise(
    table: *const Table,
    value: u64,
    offset: u64,
    increment: u64,
    max: u64,
) {
    unsafe { &*table }.raise(value, offset, increment, max);
}

/// # Safety
/// As `mysup_auto_reserve`.
#[no_mangle]
pub unsafe extern "C" fn mysup_auto_next(table: *const Table) -> u64 {
    unsafe { &*table }.next()
}

// -- what the optimizer asks, and upkeep --

/// # Safety
/// `table` must be open, and `trx` the calling session's or null.
#[no_mangle]
pub unsafe extern "C" fn mysup_rows(table: *const Table, trx: *const Trx) -> u64 {
    let table = unsafe { &*table };
    if trx.is_null() {
        return table.rows().max(0) as u64;
    }
    unsafe { (*(*trx).trans.get()).rows(table) }
}

/// Bytes of a row with its key on average: zero where it is not known.
///
/// # Safety
/// `table` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_row_bytes(table: *const Table) -> f64 {
    unsafe { &*table }.row_bytes()
}

/// Another number whenever what `mysup_runs` answers has changed.
///
/// # Safety
/// `table` must be valid.
#[no_mangle]
pub unsafe extern "C" fn mysup_stats_version(table: *const Table) -> u64 {
    unsafe { &*table }.indexes.iter().map(|index| index.stats.version()).sum()
}

/// # Safety
/// `table` must be valid, and `runs` for `n` numbers.
#[no_mangle]
pub unsafe extern "C" fn mysup_runs(
    table: *const Table,
    index: usize,
    runs: *mut f64,
    n: usize,
) -> usize {
    let known = unsafe { &*table }.indexes.get(index).map(|i| i.stats.runs(index == 0));
    let known = known.unwrap_or_default();
    let to = unsafe { room(runs, n) }.unwrap_or_default();
    let n = n.min(known.len());
    to[..n].copy_from_slice(&known[..n]);
    n
}

/// # Safety
/// As `mysup_get`, `from` valid for `from_len` bytes, and `to` null or valid for
/// `to_len`.
#[no_mangle]
pub unsafe extern "C" fn mysup_estimate(
    table: *const Table,
    trx: *const Trx,
    index: usize,
    from: *const u8,
    from_len: usize,
    to: *const u8,
    to_len: usize,
    rows: *mut u64,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let to = (!to.is_null()).then(|| bytes(to, to_len));
            *rows = trans.estimate(&*table, index, bytes(from, from_len), to)?;
            Ok(OK)
        })
    }
}

/// # Safety
/// As `mysup_copy_begin`.
#[no_mangle]
pub unsafe extern "C" fn mysup_analyze(table: *const Table, trx: *const Trx) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let counted = trans.store.count(&table_of(table), || trans.killed())?;
            Ok(if counted { OK } else { KILLED })
        })
    }
}

/// # Safety
/// `cursor` must be open, `trx` the calling session's, `keys_of` as the header
/// says it, and `why` valid for `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_check(
    cursor: *mut Cursor,
    trx: *const Trx,
    row_len: usize,
    keys_of: KeysOf,
    arg: *mut c_void,
    why: *mut c_char,
    cap: usize,
) -> c_int {
    unsafe {
        (*trx).with(|trans| {
            let Some(wrong) = (*cursor).check(trans, &Asked(keys_of, arg), row_len)? else {
                return Ok(OK);
            };
            if let Some(why) = room(why.cast(), cap).filter(|_| cap > 0) {
                let n = wrong.len().min(cap - 1);
                why[..n].copy_from_slice(&wrong.as_bytes()[..n]);
                why[n] = 0;
            }
            Ok(FOUND)
        })
    }
}

/// # Safety
/// `opened` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_settle(opened: *const Opened) -> c_int {
    let store = unsafe { &(*opened).store };
    guard_store(store, || store.settle().map_or_else(fail, |()| OK))
}

#[cfg(test)]
mod tests;
