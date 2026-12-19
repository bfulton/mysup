//! MySup's core: supdb, and everything of the engine that needs no MySQL
//! header. `include/mysup_core.h` is the whole of what the plugin sees.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use supdb::{Db, Options};

const OK: c_int = 0;
const ERR: c_int = -1;
const ABI_VERSION: u32 = 1;
/// Kept beside the dependency in Cargo.toml; a test holds the two together.
const SUPDB_REV: &str = "bbe924ffb6bca4faad9d91171db55bc74babf6c4\0";

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn fail(message: String) -> c_int {
    LAST_ERROR.with(|e| *e.borrow_mut() = message);
    ERR
}

/// Run a call's body and answer for it: its error, or a panic's, becomes
/// `ERR` with the reason kept for `mysup_last_error`.
fn guard(body: impl FnOnce() -> Result<(), String>) -> c_int {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) => OK,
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

/// # Safety
/// `ptr` must be valid for `len` bytes.
unsafe fn path_of(ptr: *const c_char, len: usize) -> Result<PathBuf, String> {
    if ptr.is_null() {
        return Err("a null path".to_string());
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) };
    std::str::from_utf8(bytes)
        .map(PathBuf::from)
        .map_err(|_| "a path that is not UTF-8".to_string())
}

/// An open table: one supdb store.
pub struct Table {
    dir: PathBuf,
    // The writer's handle. M1 reads through readers made from it.
    _db: Mutex<Db>,
}

/// The tables open now, by directory. supdb locks a store's directory, so
/// two opens of one table in the server have to be one open here.
fn open_tables() -> &'static Mutex<HashMap<PathBuf, Weak<Table>>> {
    static TABLES: OnceLock<Mutex<HashMap<PathBuf, Weak<Table>>>> = OnceLock::new();
    TABLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn create(dir: &Path) -> Result<(), String> {
    let db = Db::create(dir, Options::default()).map_err(|e| e.to_string())?;
    db.close().map_err(|e| e.to_string())
}

fn open(dir: &Path) -> Result<Arc<Table>, String> {
    let mut tables = open_tables().lock().map_err(|e| e.to_string())?;
    if let Some(table) = tables.get(dir).and_then(Weak::upgrade) {
        return Ok(table);
    }
    let db = Db::open(dir, Options::default()).map_err(|e| e.to_string())?;
    let table = Arc::new(Table { dir: dir.to_path_buf(), _db: Mutex::new(db) });
    tables.insert(dir.to_path_buf(), Arc::downgrade(&table));
    Ok(table)
}

fn close(table: Arc<Table>) {
    // Under the map's lock, so that an open of the same directory either
    // finds this table alive or finds it gone, store closed.
    let mut tables = open_tables().lock().unwrap_or_else(|e| e.into_inner());
    if Arc::strong_count(&table) == 1 {
        tables.remove(&table.dir);
    }
    drop(table);
}

fn drop_dir(dir: &Path) -> Result<(), String> {
    let tables = open_tables().lock().map_err(|e| e.to_string())?;
    if tables.get(dir).and_then(Weak::upgrade).is_some() {
        return Err(format!("{} is open", dir.display()));
    }
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

#[no_mangle]
pub extern "C" fn mysup_abi_version() -> u32 {
    ABI_VERSION
}

#[no_mangle]
pub extern "C" fn mysup_supdb_rev() -> *const c_char {
    SUPDB_REV.as_ptr().cast()
}

/// # Safety
/// `dir` must be valid for `dir_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_create(dir: *const c_char, dir_len: usize) -> c_int {
    guard(|| create(&unsafe { path_of(dir, dir_len) }?))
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
        if out.is_null() {
            return Err("nowhere to put the table".to_string());
        }
        let table = open(&unsafe { path_of(dir, dir_len) }?)?;
        unsafe { *out = Arc::into_raw(table) };
        Ok(())
    })
}

/// # Safety
/// `table` must be one `mysup_table_open` handed out, closed once.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_close(table: *const Table) {
    if table.is_null() {
        return;
    }
    let _ = guard(|| {
        close(unsafe { Arc::from_raw(table) });
        Ok(())
    });
}

/// # Safety
/// `dir` must be valid for `dir_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn mysup_table_drop(dir: *const c_char, dir_len: usize) -> c_int {
    guard(|| drop_dir(&unsafe { path_of(dir, dir_len) }?))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mysup-core-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn c(dir: &Path) -> (*const c_char, usize) {
        let s = dir.to_str().unwrap();
        (s.as_ptr().cast(), s.len())
    }

    fn last_error() -> String {
        let mut buf = [0u8; 512];
        let n = unsafe { mysup_last_error(buf.as_mut_ptr().cast(), buf.len()) };
        String::from_utf8_lossy(&buf[..n.min(buf.len() - 1)]).into_owned()
    }

    #[test]
    fn a_table_is_created_opened_twice_as_one_and_dropped_once_closed() {
        let dir = scratch("life");
        let (p, n) = c(&dir);
        unsafe {
            assert_eq!(mysup_table_create(p, n), OK, "{}", last_error());
            let (mut a, mut b) = (std::ptr::null(), std::ptr::null());
            assert_eq!(mysup_table_open(p, n, &mut a), OK, "{}", last_error());
            assert_eq!(mysup_table_open(p, n, &mut b), OK, "{}", last_error());
            assert_eq!(a, b, "two opens of one directory are one table");
            assert_eq!(mysup_table_drop(p, n), ERR);
            assert!(last_error().ends_with("is open"), "{}", last_error());
            mysup_table_close(a);
            assert_eq!(mysup_table_drop(p, n), ERR, "still open by the other");
            mysup_table_close(b);
            assert_eq!(mysup_table_drop(p, n), OK, "{}", last_error());
            assert!(!dir.exists());
            assert_eq!(mysup_table_drop(p, n), OK, "a table that is gone is dropped");
        }
    }

    #[test]
    fn an_error_is_answered_with_its_reason() {
        let dir = scratch("absent");
        let (p, n) = c(&dir);
        let mut t = std::ptr::null();
        assert_eq!(unsafe { mysup_table_open(p, n, &mut t) }, ERR);
        assert!(t.is_null());
        assert!(!last_error().is_empty());
    }

    #[test]
    fn a_panic_does_not_cross() {
        assert_eq!(guard(|| panic!("on purpose")), ERR);
        assert_eq!(last_error(), "mysup core panicked: on purpose");
    }

    #[test]
    fn the_rev_is_the_dependency_s() {
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains(SUPDB_REV.trim_end_matches('\0')));
        assert_eq!(mysup_abi_version(), ABI_VERSION);
    }
}
