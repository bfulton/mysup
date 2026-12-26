//! MySup's core: supdb, and everything of the engine that needs no MySQL
//! header. `include/mysup_core.h` is the whole of what the plugin sees,
//! and says what each call means.

// The core that M3 is to use. Nothing reaches it yet.
#[allow(dead_code)]
mod buffer;
#[allow(dead_code)]
mod cursor;
#[allow(dead_code)]
mod dict;
#[allow(dead_code)]
mod key;
#[allow(dead_code)]
mod locks;
#[allow(dead_code)]
mod queue;
#[allow(dead_code)]
mod run;
#[allow(dead_code)]
mod store;
#[cfg(test)]
mod testing;
#[allow(dead_code)]
mod trans;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, Weak};

use supdb::{Db, Options, ReadAdvice, SyncPolicy, ZPages};

const ERR: c_int = -1;
const OK: c_int = 0;
const FOUND: c_int = 1;
const DUPLICATE: c_int = 2;
const ABI_VERSION: u32 = 4;
/// Kept beside the dependency in Cargo.toml; a test holds the two together.
const SUPDB_REV: &str = "f8353ebc9e3c5e6365f33f548783af7f8a515efd\0";

/// Where a table's counts are kept in its store: a key no index's tag
/// reaches, since a table has far fewer than 254 indexes.
const COUNTS_KEY: &[u8] = b"\xffcounts";
const COUNT_BYTES: usize = 1 + 8 + 8;

/// The first page of a scan that was promised no bound, and the most a
/// page grows to. A page is read whole before its first entry is handed
/// over, so a short scan should not pay for a long one's page.
const FIRST_PAGE: usize = 8;
const MAX_PAGE: usize = 256;
/// The most keys read in one piece on a promise.
const MAX_PROMISED_PAGE: u64 = 4096;

type Res<T> = Result<T, String>;

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn fail(message: String) -> c_int {
    LAST_ERROR.with(|e| *e.borrow_mut() = message);
    ERR
}

/// Run a call's body and answer for it: its error, or a panic's, becomes
/// `ERR` with the reason kept for `mysup_last_error`.
fn guard(body: impl FnOnce() -> Res<c_int>) -> c_int {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(answer)) => answer,
        Ok(Err(message)) => fail(message),
        Err(panic) => {
            let what = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic that is not a message".to_string());
            fail(format!("mysup core panicked: {what}"))
        }
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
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
/// `ptr` must be valid for `len` bytes.
unsafe fn path_of(ptr: *const c_char, len: usize) -> Res<PathBuf> {
    if ptr.is_null() {
        return Err("a null path".to_string());
    }
    std::str::from_utf8(unsafe { bytes(ptr.cast(), len) })
        .map(PathBuf::from)
        .map_err(|_| "a path that is not UTF-8".to_string())
}

/// What the server asked of the stores opened from now on (`mysup_option`).
/// Both are supdb's defaults until it asks.
#[derive(Clone, Copy)]
struct Settings {
    read_advice: ReadAdvice,
    zpages: ZPages,
    scan_prefetch: bool,
}

fn settings() -> &'static RwLock<Settings> {
    static SETTINGS: OnceLock<RwLock<Settings>> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        RwLock::new(Settings {
            read_advice: ReadAdvice::default(),
            zpages: ZPages::default(),
            scan_prefetch: false,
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
        _ => return Err(format!("no option {name} with the value {value}")),
    }
    Ok(())
}

fn options() -> Res<Options> {
    let s = *settings().read().map_err(text)?;
    let mut o = Options::default();
    // The engine does not yet promise a commit to the device: a load is
    // on the device from its settle, or the table's close.
    o.sync = SyncPolicy::Explicit;
    o.read_advice = s.read_advice;
    o.zpages = s.zpages;
    // supdb's experiment: a scan through the compact form asks the kernel
    // for the pages it will cross. Off is supdb's default.
    o.zpages_scan_prefetch = s.scan_prefetch;
    Ok(o)
}

/// An open table: one supdb store.
pub struct Table {
    dir: PathBuf,
    /// The writer's handle. Readers are made from it and read beside it.
    db: Mutex<Db>,
    /// Keys and values under each tag. Values are counted as they are put.
    /// Keys are counted at a settle, but for the rows' own tag, where a
    /// key holds one value: so the rows are always known, and how many
    /// rows share an index's key is known as of the last settle.
    counts: RwLock<HashMap<u8, (u64, u64)>>,
    /// Puts the counts in the store do not have yet.
    uncounted: AtomicU64,
}

impl Table {
    fn db(&self) -> Res<MutexGuard<'_, Db>> {
        self.db.lock().map_err(text)
    }
}

/// The tables open now, by directory. supdb locks a store's directory, so
/// two opens of one table in the server have to be one open here.
fn open_tables() -> &'static Mutex<HashMap<PathBuf, Weak<Table>>> {
    static TABLES: OnceLock<Mutex<HashMap<PathBuf, Weak<Table>>>> = OnceLock::new();
    TABLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_open(tables: &HashMap<PathBuf, Weak<Table>>, dir: &Path) -> bool {
    tables.get(dir).and_then(Weak::upgrade).is_some()
}

fn create(dir: &Path) -> Res<()> {
    let db = Db::create(dir, options()?).map_err(text)?;
    db.close().map_err(text)
}

fn parse_counts(value: &[u8]) -> HashMap<u8, (u64, u64)> {
    let word = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
    value
        .chunks_exact(COUNT_BYTES)
        .map(|c| (c[0], (word(&c[1..9]), word(&c[9..17]))))
        .collect()
}

fn open(dir: &Path) -> Res<Arc<Table>> {
    let mut tables = open_tables().lock().map_err(text)?;
    if let Some(table) = tables.get(dir).and_then(Weak::upgrade) {
        return Ok(table);
    }
    let db = Db::open(dir, options()?).map_err(text)?;
    let mut counts = HashMap::new();
    db.read_all(COUNTS_KEY, |v| counts = parse_counts(v)).map_err(text)?;
    let table = Arc::new(Table {
        dir: dir.to_path_buf(),
        db: Mutex::new(db),
        counts: RwLock::new(counts),
        uncounted: AtomicU64::new(0),
    });
    tables.insert(dir.to_path_buf(), Arc::downgrade(&table));
    Ok(table)
}

fn close(table: Arc<Table>) -> Res<()> {
    // Under the map's lock, so that an open of the same directory either
    // finds this table alive or finds it gone, its store closed.
    let mut tables = open_tables().lock().map_err(text)?;
    match Arc::try_unwrap(table) {
        Ok(last) => {
            tables.remove(&last.dir);
            let mut db = last.db.into_inner().map_err(text)?;
            if last.uncounted.load(Ordering::Relaxed) > 0 {
                keep_counts(&mut db, &*last.counts.read().map_err(text)?);
            }
            db.commit().map_err(text)?;
            db.close().map_err(text)
        }
        Err(_still_open) => Ok(()),
    }
}

fn drop_dir(dir: &Path) -> Res<()> {
    let tables = open_tables().lock().map_err(text)?;
    if is_open(&tables, dir) {
        return Err(format!("{} is open", dir.display()));
    }
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

fn rename(from: &Path, to: &Path) -> Res<()> {
    let tables = open_tables().lock().map_err(text)?;
    for dir in [from, to] {
        if is_open(&tables, dir) {
            return Err(format!("{} is open", dir.display()));
        }
    }
    std::fs::rename(from, to).map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}

fn put(table: &Table, key: &[u8], row: &[u8], mut index_keys: &[u8]) -> Res<c_int> {
    let mut db = table.db()?;
    if db.count(key).map_err(text)? > 0 {
        return Ok(DUPLICATE);
    }
    db.append(key, row);
    let mut counts = table.counts.write().map_err(text)?;
    let rows = counts.entry(key[0]).or_default();
    *rows = (rows.0 + 1, rows.1 + 1);
    while let [lo, hi, rest @ ..] = index_keys {
        let n = usize::from(u16::from_le_bytes([*lo, *hi]));
        if n == 0 || rest.len() < n {
            return Err("an index key cut short".to_string());
        }
        db.append(&rest[..n], key);
        counts.entry(rest[0]).or_default().1 += 1;
        index_keys = &rest[n..];
    }
    table.uncounted.fetch_add(1, Ordering::Relaxed);
    Ok(OK)
}

/// Stage the counts under their key in the store.
fn keep_counts(db: &mut Db, counts: &HashMap<u8, (u64, u64)>) {
    let mut value = Vec::with_capacity(counts.len() * COUNT_BYTES);
    for (tag, (keys, values)) in counts {
        value.push(*tag);
        value.extend_from_slice(&keys.to_le_bytes());
        value.extend_from_slice(&values.to_le_bytes());
    }
    db.put(COUNTS_KEY, &value);
}

/// Keys and values under each of `tags`, by a walk of the whole store.
fn count_tags(db: &Db, tags: &[u8]) -> Res<HashMap<u8, (u64, u64)>> {
    const PAGE: usize = 1 << 16;
    let mut counts: HashMap<u8, (u64, u64)> = tags.iter().map(|t| (*t, (0, 0))).collect();
    let mut from = vec![0u8];
    let mut last: Vec<u8> = Vec::new();
    loop {
        let keys = db
            .scan(&from, PAGE, |k, _v| {
                if let Some(c) = counts.get_mut(&k[0]) {
                    if last != k {
                        last.clear();
                        last.extend_from_slice(k);
                        c.0 += 1;
                    }
                    c.1 += 1;
                } else if last != k {
                    last.clear();
                    last.extend_from_slice(k);
                }
            })
            .map_err(text)?;
        if keys < PAGE {
            return Ok(counts);
        }
        from.clear();
        from.extend_from_slice(&last);
        from.push(0);
    }
}

fn settle(table: &Table, tags: &[u8]) -> Res<()> {
    let mut db = table.db()?;
    db.commit().map_err(text)?;
    db.flush().map_err(text)?;
    db.settle().map_err(text)?;
    let counts = count_tags(&db, tags)?;
    keep_counts(&mut db, &counts);
    db.commit().map_err(text)?;
    db.flush().map_err(text)?;
    db.settle().map_err(text)?;
    // Under `zpages=always` the compact form is built here; under the
    // other two this does nothing.
    db.zpages_settle().map_err(text)?;
    *table.counts.write().map_err(text)? = counts;
    table.uncounted.store(0, Ordering::Relaxed);
    Ok(())
}

/// One entry of a cursor's page: where its key and its value lie in the
/// page's bytes.
#[derive(Clone, Copy)]
struct Entry {
    key: (usize, usize),
    value: (usize, usize),
}

/// A reading handle and its one cursor.
pub struct Reader {
    r: supdb::Reader,
    /// The page: the bytes of its keys and values, and its entries.
    page: Vec<u8>,
    entries: Vec<Entry>,
    at: usize,
    tag: u8,
    /// Where the page after this one starts, or None at the cursor's end.
    next_from: Option<Vec<u8>>,
    /// Keys to ask for in the next page.
    ask: usize,
    /// Keys still wanted, where the scan was promised a bound.
    promised: Option<u64>,
    // Last, so the store outlives the handle that reads it.
    _table: Arc<Table>,
}

impl Reader {
    fn get(&self, key: &[u8], out: &mut [u8]) -> Res<Option<usize>> {
        let mut found = None;
        let mut too_long = 0;
        self.r
            .read_all(key, |v| {
                if found.is_none() && too_long == 0 {
                    if v.len() <= out.len() {
                        out[..v.len()].copy_from_slice(v);
                        found = Some(v.len());
                    } else {
                        too_long = v.len();
                    }
                }
            })
            .map_err(text)?;
        if too_long > 0 {
            return Err(format!("a value of {too_long} bytes for room of {}", out.len()));
        }
        Ok(found)
    }

    fn clear(&mut self, tag: u8) {
        self.page.clear();
        self.entries.clear();
        self.at = 0;
        self.tag = tag;
        self.next_from = None;
        self.promised = None;
    }

    fn seek(&mut self, from: &[u8], max_keys: u64) -> Res<()> {
        let Some(tag) = from.first() else {
            return Err("a seek with no tag".to_string());
        };
        self.clear(*tag);
        self.next_from = Some(from.to_vec());
        if max_keys > 0 {
            self.promised = Some(max_keys);
            self.ask = max_keys.min(MAX_PROMISED_PAGE) as usize;
        } else {
            self.ask = FIRST_PAGE;
        }
        Ok(())
    }

    fn seek_key(&mut self, key: &[u8]) -> Res<()> {
        self.clear(key.first().copied().unwrap_or(0));
        let (page, entries) = (&mut self.page, &mut self.entries);
        page.extend_from_slice(key);
        let k = (0, key.len());
        self.r
            .read_all(key, |v| {
                let at = page.len();
                page.extend_from_slice(v);
                entries.push(Entry { key: k, value: (at, v.len()) });
            })
            .map_err(text)?;
        Ok(())
    }

    /// Read the next page, if there is one.
    fn turn(&mut self) -> Res<()> {
        let Some(from) = self.next_from.take() else {
            return Ok(());
        };
        self.page.clear();
        self.entries.clear();
        self.at = 0;
        let (tag, ask) = (self.tag, self.ask);
        let (page, entries) = (&mut self.page, &mut self.entries);
        let mut last: Option<(usize, usize)> = None;
        let mut past = false;
        let keys = self
            .r
            .scan(&from, ask, |k, v| {
                if past || k.first() != Some(&tag) {
                    past = true;
                    return;
                }
                let key = match last {
                    Some((at, len)) if &page[at..at + len] == k => (at, len),
                    _ => {
                        let at = page.len();
                        page.extend_from_slice(k);
                        last = Some((at, k.len()));
                        (at, k.len())
                    }
                };
                let at = page.len();
                page.extend_from_slice(v);
                entries.push(Entry { key, value: (at, v.len()) });
            })
            .map_err(text)?;
        if past || keys < ask {
            return Ok(());
        }
        let left = self.promised.map(|n| n.saturating_sub(keys as u64));
        if left == Some(0) {
            return Ok(());
        }
        if let Some((at, len)) = last {
            // The least key above the last one read.
            let mut next = self.page[at..at + len].to_vec();
            next.push(0);
            self.next_from = Some(next);
        }
        match left {
            Some(n) => {
                self.promised = Some(n);
                self.ask = n.min(MAX_PROMISED_PAGE) as usize;
            }
            None => self.ask = (ask * 4).min(MAX_PAGE),
        }
        Ok(())
    }

    fn next(&mut self) -> Res<Option<Entry>> {
        if self.at == self.entries.len() {
            // A page can come back with keys of the next tag only, or
            // empty short of its limit: either way the cursor has ended.
            self.turn()?;
        }
        let entry = self.entries.get(self.at).copied();
        self.at += entry.is_some() as usize;
        Ok(entry)
    }
}

/// What supdb counts about its compact form and the reads around it, as
/// the server shows them: the names are supdb's own (`supdb::db::ZCounts`,
/// which supdb keeps for its tests and may change). Summed over the tables
/// open now, so `gate` and `phase` mean something with one table open.
type Stat = (&'static str, fn(&supdb::db::ZCounts) -> u64);
const STATS: &[Stat] = &[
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

fn stats(out: &mut [u64]) -> Res<()> {
    out.fill(0);
    let tables: Vec<Arc<Table>> =
        open_tables().lock().map_err(text)?.values().filter_map(Weak::upgrade).collect();
    for table in tables {
        let counts = table.db()?.reader().map_err(text)?.zpage_counts();
        for (slot, (_, read)) in out.iter_mut().zip(STATS) {
            *slot += read(&counts);
        }
    }
    Ok(())
}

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
        if name.is_null() || value.is_null() {
            return Err("a null option".to_string());
        }
        let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_str().map_err(text)?;
        let value = unsafe { std::ffi::CStr::from_ptr(value) }.to_str().map_err(text)?;
        set_option(name, value).map(|()| OK)
    })
}

#[no_mangle]
pub extern "C" fn mysup_stat_count() -> usize {
    STATS.len()
}

/// The name of counter `i`, static and NUL-terminated, or null past the
/// last.
#[no_mangle]
pub extern "C" fn mysup_stat_name(i: usize) -> *const c_char {
    STATS.get(i).map_or(std::ptr::null(), |(name, _)| name.as_ptr().cast())
}

/// # Safety
/// `out` must be valid for `n` words.
#[no_mangle]
pub unsafe extern "C" fn mysup_stats(out: *mut u64, n: usize) -> c_int {
    guard(|| {
        if n == 0 {
            return Ok(OK);
        }
        stats(unsafe { std::slice::from_raw_parts_mut(out, n) }).map(|()| OK)
    })
}

/// # Safety
/// `dir` must be valid for `dir_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_create(dir: *const c_char, dir_len: usize) -> c_int {
    guard(|| create(&unsafe { path_of(dir, dir_len) }?).map(|()| OK))
}

/// # Safety
/// `dir` must be valid for `dir_len` bytes and `out` for a write.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_open(
    dir: *const c_char,
    dir_len: usize,
    out: *mut *const Table,
) -> c_int {
    guard(|| {
        let table = open(&unsafe { path_of(dir, dir_len) }?)?;
        unsafe { *out = Arc::into_raw(table) };
        Ok(OK)
    })
}

/// # Safety
/// `table` must be one `mysup_table_open` handed out, closed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_close(table: *const Table) {
    if !table.is_null() {
        let _ = guard(|| close(unsafe { Arc::from_raw(table) }).map(|()| OK));
    }
}

/// # Safety
/// `dir` must be valid for `dir_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_drop(dir: *const c_char, dir_len: usize) -> c_int {
    guard(|| drop_dir(&unsafe { path_of(dir, dir_len) }?).map(|()| OK))
}

/// # Safety
/// `from` and `to` must be valid for their lengths.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_rename(
    from: *const c_char,
    from_len: usize,
    to: *const c_char,
    to_len: usize,
) -> c_int {
    guard(|| {
        let (from, to) = unsafe { (path_of(from, from_len)?, path_of(to, to_len)?) };
        rename(&from, &to).map(|()| OK)
    })
}

/// # Safety
/// `table` must be open, and each pointer valid for its length.
#[no_mangle]
pub unsafe extern "C" fn mysup_put(
    table: *const Table,
    key: *const u8,
    key_len: usize,
    row: *const u8,
    row_len: usize,
    index_keys: *const u8,
    index_keys_len: usize,
) -> c_int {
    guard(|| unsafe {
        put(&*table, bytes(key, key_len), bytes(row, row_len), bytes(index_keys, index_keys_len))
    })
}

/// # Safety
/// `table` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_commit(table: *const Table) -> c_int {
    guard(|| unsafe { &*table }.db()?.commit().map(|()| OK).map_err(text))
}

/// # Safety
/// `table` must be open and `tags` valid for `n` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_settle(table: *const Table, tags: *const u8, n: usize) -> c_int {
    guard(|| unsafe { settle(&*table, bytes(tags, n)) }.map(|()| OK))
}

/// # Safety
/// `table` must be open, and `keys` and `values` valid for a write.
#[no_mangle]
pub unsafe extern "C" fn mysup_counts(
    table: *const Table,
    tag: u8,
    keys: *mut u64,
    values: *mut u64,
) -> c_int {
    guard(|| {
        let counts = unsafe { &*table }.counts.read().map_err(text)?;
        let (k, v) = counts.get(&tag).copied().unwrap_or((0, 0));
        unsafe {
            *keys = k;
            *values = v;
        }
        Ok(OK)
    })
}

/// # Safety
/// `table` must be open and `out` valid for a write.
#[no_mangle]
pub unsafe extern "C" fn mysup_reader_open(table: *const Table, out: *mut *mut Reader) -> c_int {
    guard(|| {
        // A reference of the reader's own, beside the caller's.
        let table = unsafe {
            Arc::increment_strong_count(table);
            Arc::from_raw(table)
        };
        let r = table.db()?.reader().map_err(text)?;
        let reader = Reader {
            r,
            page: Vec::new(),
            entries: Vec::new(),
            at: 0,
            tag: 0,
            next_from: None,
            ask: FIRST_PAGE,
            promised: None,
            _table: table,
        };
        unsafe { *out = Box::into_raw(Box::new(reader)) };
        Ok(OK)
    })
}

/// # Safety
/// `reader` must be one `mysup_reader_open` handed out, closed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_reader_close(reader: *mut Reader) {
    if !reader.is_null() {
        let _ = guard(|| {
            let reader = unsafe { Box::from_raw(reader) };
            let Reader { r, _table: table, .. } = *reader;
            drop(r);
            close(table).map(|()| OK)
        });
    }
}

/// # Safety
/// `reader` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_begin(reader: *mut Reader) {
    let _ = guard(|| {
        unsafe { &*reader }.r.snapshot();
        Ok(OK)
    });
}

/// # Safety
/// `reader` must be open.
#[no_mangle]
pub unsafe extern "C" fn mysup_end(reader: *mut Reader) {
    let _ = guard(|| {
        unsafe { &*reader }.r.release();
        Ok(OK)
    });
}

/// # Safety
/// `reader` must be open, and each pointer valid for its length.
#[no_mangle]
pub unsafe extern "C" fn mysup_get(
    reader: *mut Reader,
    key: *const u8,
    key_len: usize,
    out: *mut u8,
    cap: usize,
    out_len: *mut usize,
) -> c_int {
    guard(|| unsafe {
        let room = if cap == 0 { &mut [][..] } else { std::slice::from_raw_parts_mut(out, cap) };
        Ok(match (*reader).get(bytes(key, key_len), room)? {
            Some(n) => {
                *out_len = n;
                FOUND
            }
            None => OK,
        })
    })
}

/// # Safety
/// `reader` must be open, `key` valid for `key_len` and `count` for a write.
#[no_mangle]
pub unsafe extern "C" fn mysup_count(
    reader: *mut Reader,
    key: *const u8,
    key_len: usize,
    count: *mut u64,
) -> c_int {
    guard(|| unsafe {
        *count = (*reader).r.count(bytes(key, key_len)).map_err(text)?;
        Ok(OK)
    })
}

/// # Safety
/// `reader` must be open and `from` valid for `from_len`.
#[no_mangle]
pub unsafe extern "C" fn mysup_seek(
    reader: *mut Reader,
    from: *const u8,
    from_len: usize,
    max_keys: u64,
) -> c_int {
    guard(|| unsafe { (*reader).seek(bytes(from, from_len), max_keys) }.map(|()| OK))
}

/// # Safety
/// `reader` must be open and `key` valid for `key_len`.
#[no_mangle]
pub unsafe extern "C" fn mysup_seek_key(
    reader: *mut Reader,
    key: *const u8,
    key_len: usize,
) -> c_int {
    guard(|| unsafe { (*reader).seek_key(bytes(key, key_len)) }.map(|()| OK))
}

/// # Safety
/// `reader` must be open, and the four outputs valid for a write.
#[no_mangle]
pub unsafe extern "C" fn mysup_next(
    reader: *mut Reader,
    key: *mut *const u8,
    key_len: *mut usize,
    value: *mut *const u8,
    value_len: *mut usize,
) -> c_int {
    guard(|| unsafe {
        let reader = &mut *reader;
        let Some(e) = reader.next()? else {
            return Ok(OK);
        };
        let base = reader.page.as_ptr();
        *key = base.add(e.key.0);
        *key_len = e.key.1;
        *value = base.add(e.value.0);
        *value_len = e.value.1;
        Ok(FOUND)
    })
}

#[cfg(test)]
mod tests;
