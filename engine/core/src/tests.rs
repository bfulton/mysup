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

/// A table of rows under tag 1 by a 4-byte id, each with an entry under
/// tag 2 by its id modulo `groups`.
struct Fixture {
    dir: PathBuf,
    table: *const Table,
    reader: *mut Reader,
}

fn row_key(id: u32) -> [u8; 5] {
    let b = id.to_be_bytes();
    [1, b[0], b[1], b[2], b[3]]
}

fn group_key(g: u32) -> [u8; 5] {
    let b = g.to_be_bytes();
    [2, b[0], b[1], b[2], b[3]]
}

impl Fixture {
    fn new(name: &str, rows: u32, groups: u32) -> Fixture {
        let dir = scratch(name);
        let (p, n) = c(&dir);
        let mut table = std::ptr::null();
        let mut reader = std::ptr::null_mut();
        unsafe {
            assert_eq!(mysup_table_create(p, n), OK, "{}", last_error());
            assert_eq!(mysup_table_open(p, n, &mut table), OK, "{}", last_error());
            for id in 1..=rows {
                assert_eq!(put_row(table, id, groups), OK, "{}", last_error());
            }
            assert_eq!(mysup_commit(table), OK, "{}", last_error());
            assert_eq!(mysup_reader_open(table, &mut reader), OK, "{}", last_error());
        }
        Fixture { dir, table, reader }
    }

    /// Every entry from `from` on, as (key, value).
    fn walk(&self, from: &[u8], max_keys: u64) -> Vec<(Vec<u8>, Vec<u8>)> {
        unsafe {
            assert_eq!(mysup_seek(self.reader, from.as_ptr(), from.len(), max_keys), OK);
            self.rest()
        }
    }

    fn rest(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut out = Vec::new();
        unsafe {
            loop {
                let (mut k, mut kl, mut v, mut vl) = (std::ptr::null(), 0, std::ptr::null(), 0);
                match mysup_next(self.reader, &mut k, &mut kl, &mut v, &mut vl) {
                    FOUND => out.push((bytes(k, kl).to_vec(), bytes(v, vl).to_vec())),
                    OK => return out,
                    _ => panic!("{}", last_error()),
                }
            }
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe {
            mysup_reader_close(self.reader);
            mysup_table_close(self.table);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

unsafe fn put_row(table: *const Table, id: u32, groups: u32) -> c_int {
    let key = row_key(id);
    let row = format!("row {id}");
    let g = group_key(id % groups);
    let mut index = vec![g.len() as u8, 0];
    index.extend_from_slice(&g);
    unsafe {
        mysup_put(table, key.as_ptr(), key.len(), row.as_ptr(), row.len(), index.as_ptr(), index.len())
    }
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
        let moved = scratch("life-moved");
        let (q, m) = c(&moved);
        assert_eq!(mysup_table_rename(p, n, q, m), OK, "{}", last_error());
        assert!(!dir.exists() && moved.exists());
        assert_eq!(mysup_table_drop(q, m), OK, "{}", last_error());
        assert!(!moved.exists());
        assert_eq!(mysup_table_drop(q, m), OK, "a table that is gone is dropped");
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

#[test]
fn a_row_is_got_by_its_key_and_a_second_put_of_it_is_refused() {
    let f = Fixture::new("get", 10, 3);
    let mut out = [0u8; 16];
    let mut n = 0;
    unsafe {
        let k = row_key(7);
        assert_eq!(mysup_get(f.reader, k.as_ptr(), 5, out.as_mut_ptr(), 16, &mut n), FOUND);
        assert_eq!(&out[..n], b"row 7");
        let k = row_key(11);
        assert_eq!(mysup_get(f.reader, k.as_ptr(), 5, out.as_mut_ptr(), 16, &mut n), OK);
        let k = row_key(7);
        assert_eq!(mysup_get(f.reader, k.as_ptr(), 5, out.as_mut_ptr(), 2, &mut n), ERR);
        assert_eq!(put_row(f.table, 7, 3), DUPLICATE);
        let (mut keys, mut rows) = (0, 0);
        assert_eq!(mysup_counts(f.table, 1, &mut keys, &mut rows), OK);
        assert_eq!((keys, rows), (10, 10), "a refused put is not counted");
    }
}

#[test]
fn a_scan_walks_one_tag_in_key_order_across_pages() {
    // More rows than the largest page, so the walk turns pages.
    let rows = (MAX_PAGE * 3 + 5) as u32;
    let f = Fixture::new("scan", rows, 7);
    let got = f.walk(&row_key(1), 0);
    assert_eq!(got.len(), rows as usize);
    for (i, (key, value)) in got.iter().enumerate() {
        assert_eq!(key[..], row_key(i as u32 + 1));
        assert_eq!(value, format!("row {}", i + 1).as_bytes());
    }
    // From the middle, and it stops where tag 1 does.
    assert_eq!(f.walk(&row_key(rows - 2), 0).len(), 3);
    assert_eq!(f.walk(&row_key(rows + 1), 0).len(), 0);
    // The other tag: seven keys, each holding the keys of its rows, in
    // the order they were put.
    let groups = f.walk(&[2], 0);
    assert_eq!(groups.len(), rows as usize);
    assert_eq!(groups[0].0[..], group_key(0));
    assert_eq!(groups[0].1[..], row_key(7));
    assert_eq!(groups[1].1[..], row_key(14));
    assert_eq!(groups.last().unwrap().0[..], group_key(6));
}

#[test]
fn a_promised_scan_reads_its_keys_and_ends() {
    let f = Fixture::new("promise", 50, 5);
    let got = f.walk(&row_key(10), 4);
    assert_eq!(got.iter().map(|(k, _)| k[4]).collect::<Vec<_>>(), [10, 11, 12, 13]);
    // A promise of more keys than there are.
    assert_eq!(f.walk(&row_key(49), 100).len(), 2);
    // Keys, not entries: two keys of tag 2 hold twenty entries.
    assert_eq!(f.walk(&group_key(3), 2).len(), 20);
}

#[test]
fn a_seek_of_one_key_holds_that_key_s_entries_alone() {
    let f = Fixture::new("key", 20, 4);
    unsafe {
        let k = group_key(1);
        assert_eq!(mysup_seek_key(f.reader, k.as_ptr(), k.len()), OK);
        let got = f.rest();
        assert_eq!(got.iter().map(|(_, v)| v[4]).collect::<Vec<_>>(), [1, 5, 9, 13, 17]);
        assert!(got.iter().all(|(key, _)| key[..] == k));
        let k = group_key(9);
        assert_eq!(mysup_seek_key(f.reader, k.as_ptr(), k.len()), OK);
        assert!(f.rest().is_empty());
        let mut n = 0;
        let k = group_key(2);
        assert_eq!(mysup_count(f.reader, k.as_ptr(), k.len(), &mut n), OK);
        assert_eq!(n, 5);
    }
}

#[test]
fn a_settle_counts_what_the_store_holds_and_the_counts_outlast_a_close() {
    let f = Fixture::new("counts", 100, 8);
    let (p, n) = c(&f.dir);
    let (mut keys, mut values) = (9, 9);
    unsafe {
        // Before a settle the rows are known, and an index's entries,
        // but not how many keys they lie under.
        assert_eq!(mysup_counts(f.table, 1, &mut keys, &mut values), OK);
        assert_eq!((keys, values), (100, 100));
        assert_eq!(mysup_counts(f.table, 2, &mut keys, &mut values), OK);
        assert_eq!((keys, values), (0, 100));
        assert_eq!(mysup_settle(f.table, [1u8, 2].as_ptr(), 2), OK, "{}", last_error());
        assert_eq!(mysup_counts(f.table, 1, &mut keys, &mut values), OK);
        assert_eq!((keys, values), (100, 100));
        assert_eq!(mysup_counts(f.table, 2, &mut keys, &mut values), OK);
        assert_eq!((keys, values), (8, 100));
        // The counts' own key is no row and no index entry.
        assert_eq!(f.walk(&row_key(1), 0).len(), 100);
        assert_eq!(f.walk(&[2], 0).len(), 100);
        // Close everything, open again.
        mysup_reader_close(f.reader);
        mysup_table_close(f.table);
        let mut table = std::ptr::null();
        assert_eq!(mysup_table_open(p, n, &mut table), OK, "{}", last_error());
        assert_eq!(mysup_counts(table, 2, &mut keys, &mut values), OK);
        assert_eq!((keys, values), (8, 100));
        let mut reader = std::ptr::null_mut();
        assert_eq!(mysup_reader_open(table, &mut reader), OK);
        let f = std::mem::ManuallyDrop::new(f);
        let again = Fixture { dir: f.dir.clone(), table, reader };
        assert_eq!(again.walk(&row_key(1), 0).len(), 100);
    }
}

#[test]
fn the_rows_are_counted_through_a_close_with_no_settle() {
    let dir = scratch("uncounted");
    {
        let f = Fixture::new("uncounted", 30, 4);
        unsafe {
            mysup_reader_close(f.reader);
            mysup_table_close(f.table);
        }
        std::mem::forget(f);
    }
    let (p, n) = c(&dir);
    let mut table = std::ptr::null();
    let (mut keys, mut rows) = (0, 0);
    unsafe {
        assert_eq!(mysup_table_open(p, n, &mut table), OK, "{}", last_error());
        assert_eq!(mysup_counts(table, 1, &mut keys, &mut rows), OK);
        assert_eq!((keys, rows), (30, 30));
        mysup_table_close(table);
        assert_eq!(mysup_table_drop(p, n), OK);
    }
}

#[test]
fn a_reader_holds_one_state_between_begin_and_end() {
    let f = Fixture::new("snapshot", 5, 2);
    unsafe {
        mysup_begin(f.reader);
        assert_eq!(put_row(f.table, 6, 2), OK);
        assert_eq!(mysup_commit(f.table), OK);
        assert_eq!(f.walk(&row_key(1), 0).len(), 5, "the state it began with");
        mysup_end(f.reader);
        assert_eq!(f.walk(&row_key(1), 0).len(), 6, "what is committed now");
    }
}
