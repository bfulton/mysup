//! supdb alone on sysbench's rows.
//!
//! Loads the table sysbench loads into a supdb store, with no MySQL
//! anywhere, and then makes the calls a storage engine would make for
//! each of sysbench's read queries, in a loop, on reader threads. What a
//! call costs here is a floor under what an engine built on supdb would
//! cost inside the server: the engine's own work of turning a record into
//! the server's row comes on top.
//!
//!     supdbrows load   DIR ROWS LAYOUT ZPAGES
//!     supdbrows verify DIR ROWS LAYOUT ZPAGES
//!     supdbrows run    DIR ROWS LAYOUT ZPAGES OP THREADS WARM SECONDS SEED SNAPSHOT [BLOCKSTAT]
//!
//! LAYOUT   one: one store, the rows under `p`+id and the index on k
//!               under `k`+k; two: a store for each
//! ZPAGES   auto, off or always: `supdb::ZPages`, the compact second form
//! OP       see `Op`
//! SNAPSHOT 1 holds a snapshot around each query, as a statement that
//!          reads consistently would; 0 reads whatever is committed
//!
//! `run` prints one JSON object: its counts for each measured second.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use supdb::{Db, Options, Reader, SyncPolicy, ZPages};

/// A row without its key: k INT, c CHAR(120), pad CHAR(60).
const ROW: usize = 4 + 120 + 60;
const LOAD_SEED: u64 = 20_261_126;
const COMMIT_EVERY: u32 = 10_000;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }
    /// Uniform in lo..=hi.
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The row's k: uniform in 1..=rows, as sysbench draws it, and a function
/// of the id so the index can be loaded in a pass of its own.
fn k_of(id: u32, rows: u32) -> u32 {
    1 + (mix(LOAD_SEED ^ (u64::from(id) << 20)) % u64::from(rows)) as u32
}

/// sysbench's c and pad: groups of eleven random digits joined by dashes.
fn groups(rng: &mut Rng, n: usize, out: &mut [u8]) {
    let mut i = 0;
    for g in 0..n {
        if g > 0 {
            out[i] = b'-';
            i += 1;
        }
        for _ in 0..11 {
            out[i] = b'0' + (rng.next() % 10) as u8;
            i += 1;
        }
    }
    for b in &mut out[i..] {
        *b = b' ';
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    One,
    Two,
}

/// A key as the layout spells it: the id or the k, big-endian so byte
/// order is numeric order, behind a letter where one store holds both.
#[derive(Clone, Copy)]
struct Keys {
    layout: Layout,
}

impl Keys {
    fn row(self, id: u32, buf: &mut [u8; 5]) -> &[u8] {
        self.key(b'p', id, buf)
    }
    fn k(self, k: u32, buf: &mut [u8; 5]) -> &[u8] {
        self.key(b'k', k, buf)
    }
    fn key(self, tag: u8, n: u32, buf: &mut [u8; 5]) -> &[u8] {
        buf[0] = tag;
        buf[1..5].copy_from_slice(&n.to_be_bytes());
        match self.layout {
            Layout::One => &buf[..],
            Layout::Two => &buf[1..],
        }
    }
    /// The k of an index key a scan handed over, or None for a key that
    /// is not the index's.
    fn k_from(self, key: &[u8]) -> Option<u32> {
        let n = match self.layout {
            Layout::One if key.len() == 5 && key[0] == b'k' => &key[1..],
            Layout::Two if key.len() == 4 => key,
            _ => return None,
        };
        Some(u32::from_be_bytes([n[0], n[1], n[2], n[3]]))
    }
}

fn options(zpages: &str, load: bool) -> Options {
    let mut o = Options::default();
    o.zpages = match zpages {
        "auto" => ZPages::Auto,
        "off" => ZPages::Off,
        "always" => ZPages::Always,
        other => panic!("zpages {other}"),
    };
    if load {
        // Nothing is promised of a load until its flush, which is at its end.
        o.sync = SyncPolicy::Explicit;
    }
    // One option tried beside the defaults: the bytes a scan must expect to
    // walk before the kernel's readahead is asked for it.
    if let Ok(v) = std::env::var("SUPDBROWS_SCAN_READAHEAD_BYTES") {
        o.scan_readahead_bytes = v.parse().unwrap();
    }
    // And another: the advice the store gives the kernel for its mappings.
    match std::env::var("SUPDBROWS_READ_ADVICE").as_deref() {
        Ok("normal") => o.read_advice = supdb::ReadAdvice::Normal,
        Ok("random") => o.read_advice = supdb::ReadAdvice::Random,
        Ok(other) => panic!("read advice {other}"),
        Err(_) => {}
    }
    o
}

fn layout_of(s: &str) -> Layout {
    match s {
        "one" => Layout::One,
        "two" => Layout::Two,
        other => panic!("layout {other}"),
    }
}

fn load(dir: &Path, rows: u32, layout: Layout, zpages: &str) {
    let keys = Keys { layout };
    let t0 = Instant::now();
    let mut pk = Db::create(&dir.join("pk"), options(zpages, true)).unwrap();
    let mut rng = Rng(LOAD_SEED);
    let mut row = [0u8; ROW];
    let mut kb = [0u8; 5];
    // The rows, in id order: an ordered load, as sysbench's prepare is.
    for id in 1..=rows {
        row[0..4].copy_from_slice(&k_of(id, rows).to_be_bytes());
        groups(&mut rng, 10, &mut row[4..124]);
        groups(&mut rng, 5, &mut row[124..184]);
        pk.append(keys.row(id, &mut kb), &row);
        if id % COMMIT_EVERY == 0 {
            pk.commit().unwrap();
        }
    }
    pk.commit().unwrap();
    let rows_s = t0.elapsed().as_secs_f64();
    // The index on k, a value per row under its k: keys in no order.
    let t1 = Instant::now();
    let mut two = match layout {
        Layout::One => None,
        Layout::Two => Some(Db::create(&dir.join("k"), options(zpages, true)).unwrap()),
    };
    for id in 1..=rows {
        let db = two.as_mut().unwrap_or(&mut pk);
        db.append(keys.k(k_of(id, rows), &mut kb), &id.to_be_bytes());
        if id % COMMIT_EVERY == 0 {
            db.commit().unwrap();
        }
    }
    two.as_mut().unwrap_or(&mut pk).commit().unwrap();
    let index_s = t1.elapsed().as_secs_f64();
    // To rest: everything sealed into segments and the merges done.
    let t2 = Instant::now();
    for db in std::iter::once(&mut pk).chain(two.as_mut()) {
        db.flush().unwrap();
        db.settle().unwrap();
        if zpages == "always" {
            db.zpages_settle().unwrap();
        }
    }
    let settle_s = t2.elapsed().as_secs_f64();
    pk.close().unwrap();
    if let Some(db) = two {
        db.close().unwrap();
    }
    println!(
        "{{\"rows\": {rows}, \"rows_s\": {rows_s:.2}, \"index_s\": {index_s:.2}, \
         \"settle_s\": {settle_s:.2}}}"
    );
}

/// What a storage engine is asked for by each of sysbench's queries.
#[derive(Clone, Copy, PartialEq)]
enum Op {
    /// oltp_point_select: one row by id, its c copied out.
    Point,
    /// SUM(k) over 100 rows by id.
    Sum100,
    /// c of 100 rows by id.
    Range100,
    /// oltp_read_only's reads: ten rows by id and four ranges of 100.
    ReadOnly,
    /// select_random_points: for ten values of k, the ids under each and
    /// then each id's whole row.
    KPoints,
    /// The same ten values counted and nothing read: what an estimate of
    /// the rows under each would cost by `count`.
    KCount,
    /// select_random_ranges: for ten ranges of six values of k, the index
    /// entries in each, counted.
    KRanges,
}

fn op_of(s: &str) -> Op {
    match s {
        "point" => Op::Point,
        "sum100" => Op::Sum100,
        "range100" => Op::Range100,
        "readonly" => Op::ReadOnly,
        "kpoints" => Op::KPoints,
        "kcount" => Op::KCount,
        "kranges" => Op::KRanges,
        other => panic!("op {other}"),
    }
}

#[repr(align(128))]
#[derive(Default)]
struct Count {
    queries: AtomicU64,
    rows: AtomicU64,
    sink: AtomicU64,
}

struct Worker {
    rows: u32,
    keys: Keys,
    pk: Reader,
    /// The index's reader where it has a store of its own.
    k: Option<Reader>,
    rng: Rng,
    out: [u8; ROW],
    ids: Vec<u32>,
    handed: u64,
    sink: u64,
}

impl Worker {
    fn index(&self) -> &Reader {
        self.k.as_ref().unwrap_or(&self.pk)
    }

    fn point(&mut self, whole: bool) {
        let id = self.rng.range(1, self.rows);
        self.fetch(id, whole);
    }

    /// One row by id, copied out as the server would want it: c alone,
    /// or the whole row.
    fn fetch(&mut self, id: u32, whole: bool) {
        let mut kb = [0u8; 5];
        let out = &mut self.out;
        let n = self
            .pk
            .read_all(self.keys.row(id, &mut kb), |v| {
                if whole {
                    out.copy_from_slice(v);
                } else {
                    out[4..124].copy_from_slice(&v[4..124]);
                }
            })
            .unwrap();
        self.handed += n;
        self.sink = self.sink.wrapping_add(u64::from(out[5]));
    }

    fn range(&mut self, sum: bool) {
        let from = self.rng.range(1, self.rows - 99);
        let mut kb = [0u8; 5];
        let out = &mut self.out;
        let mut total = 0u64;
        let n = self
            .pk
            .scan(self.keys.row(from, &mut kb), 100, |_key, v| {
                if sum {
                    total += u64::from(u32::from_be_bytes([v[0], v[1], v[2], v[3]]));
                } else {
                    out[4..124].copy_from_slice(&v[4..124]);
                }
            })
            .unwrap();
        self.handed += n as u64;
        self.sink = self
            .sink
            .wrapping_add(total)
            .wrapping_add(u64::from(out[5]));
    }

    fn k_points(&mut self) {
        for _ in 0..10 {
            let k = self.rng.range(1, self.rows);
            let mut kb = [0u8; 5];
            let mut ids = std::mem::take(&mut self.ids);
            ids.clear();
            self.index()
                .read_all(self.keys.k(k, &mut kb), |v| {
                    ids.push(u32::from_be_bytes([v[0], v[1], v[2], v[3]]));
                })
                .unwrap();
            for &id in &ids {
                self.fetch(id, true);
            }
            self.ids = ids;
        }
    }

    fn k_count(&mut self) {
        for _ in 0..10 {
            let k = self.rng.range(1, self.rows);
            let mut kb = [0u8; 5];
            let n = self.index().count(self.keys.k(k, &mut kb)).unwrap();
            self.handed += n;
            self.sink = self.sink.wrapping_add(n);
        }
    }

    fn k_ranges(&mut self) {
        for _ in 0..10 {
            let lo = self.rng.range(1, self.rows - 5);
            let hi = lo + 5;
            let keys = self.keys;
            let mut kb = [0u8; 5];
            let mut found = 0u64;
            // A scan has no upper bound to give, only a count of keys: six
            // is the most a range of six values of k can hold.
            self.index()
                .scan(keys.k(lo, &mut kb), 6, |key, _id| {
                    if keys.k_from(key).is_some_and(|k| k <= hi) {
                        found += 1;
                    }
                })
                .unwrap();
            self.handed += found;
            self.sink = self.sink.wrapping_add(found);
        }
    }

    fn query(&mut self, op: Op) {
        match op {
            Op::Point => self.point(false),
            Op::Sum100 => self.range(true),
            Op::Range100 => self.range(false),
            Op::ReadOnly => {
                for _ in 0..10 {
                    self.point(false);
                }
                self.range(false);
                self.range(true);
                self.range(false);
                self.range(false);
            }
            Op::KPoints => self.k_points(),
            Op::KCount => self.k_count(),
            Op::KRanges => self.k_ranges(),
        }
    }
}

/// What was loaded is what is read: every sampled row holds its id's k,
/// the index holds the id under that k, and a scan hands ids over in order.
fn verify(dir: &Path, rows: u32, layout: Layout, zpages: &str) {
    let keys = Keys { layout };
    let pk = Db::open(&dir.join("pk"), options(zpages, false)).unwrap();
    let two =
        (layout == Layout::Two).then(|| Db::open(&dir.join("k"), options(zpages, false)).unwrap());
    let r = pk.reader().unwrap();
    let kr = two.as_ref().map(|db| db.reader().unwrap());
    let index = kr.as_ref().unwrap_or(&r);
    let mut rng = Rng(1);
    let mut kb = [0u8; 5];
    let samples = rows.min(200_000);
    for _ in 0..samples {
        let id = rng.range(1, rows);
        let mut k = 0u32;
        let n = r
            .read_all(keys.row(id, &mut kb), |v| {
                assert_eq!(v.len(), ROW);
                assert!(v[4..15].iter().all(u8::is_ascii_digit) && v[15] == b'-');
                k = u32::from_be_bytes([v[0], v[1], v[2], v[3]]);
            })
            .unwrap();
        assert_eq!((n, k), (1, k_of(id, rows)), "row {id}");
        let mut found = false;
        index
            .read_all(keys.k(k, &mut kb), |v| found |= v == id.to_be_bytes())
            .unwrap();
        assert!(found, "index lacks id {id} under k {k}");
    }
    let from = rng.range(1, rows - 99);
    let mut next = from;
    let n = r
        .scan(keys.row(from, &mut kb), 100, |key, _v| {
            assert_eq!(key[key.len() - 4..], next.to_be_bytes());
            next += 1;
        })
        .unwrap();
    assert_eq!(n, 100);
    let mut entries = 0u64;
    let all = index
        .scan(keys.k(1, &mut kb), rows as usize, |key, _v| {
            if keys.k_from(key).is_some() {
                entries += 1;
            }
        })
        .unwrap();
    assert_eq!(entries, u64::from(rows), "index entries, over {all} keys");
    println!("{{\"verified_rows\": {samples}, \"index_entries\": {entries}}}");
}

fn cpu_ns() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock id is the process's own and ts is ours.
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

/// (user ns, system ns, major faults, minor faults) of the process.
fn usage() -> [u64; 4] {
    // SAFETY: getrusage fills the struct it is handed.
    let ru = unsafe {
        let mut ru: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut ru);
        ru
    };
    let ns = |t: libc::timeval| t.tv_sec as u64 * 1_000_000_000 + t.tv_usec as u64 * 1000;
    [
        ns(ru.ru_utime),
        ns(ru.ru_stime),
        ru.ru_majflt as u64,
        ru.ru_minflt as u64,
    ]
}

/// (reads, sectors read, ms in reads) of a block device's stat file.
fn block(stat: Option<&str>) -> [u64; 3] {
    let Some(path) = stat else { return [0; 3] };
    let text = std::fs::read_to_string(path).unwrap();
    let f: Vec<u64> = text
        .split_whitespace()
        .map(|x| x.parse().unwrap())
        .collect();
    [f[0], f[2], f[3]]
}

fn list(xs: &[u64]) -> String {
    let parts: Vec<String> = xs.iter().map(u64::to_string).collect();
    format!("[{}]", parts.join(", "))
}

#[allow(clippy::too_many_arguments)]
fn run(
    dir: &Path,
    rows: u32,
    layout: Layout,
    zpages: &str,
    op: Op,
    threads: usize,
    warm: u64,
    seconds: u64,
    seed: u64,
    snapshot: bool,
    blockstat: Option<&str>,
) {
    let keys = Keys { layout };
    let pk = Db::open(&dir.join("pk"), options(zpages, false)).unwrap();
    let needs_index = matches!(op, Op::KPoints | Op::KCount | Op::KRanges);
    let two = (layout == Layout::Two && needs_index)
        .then(|| Db::open(&dir.join("k"), options(zpages, false)).unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let counts: Arc<Vec<Count>> = Arc::new((0..threads).map(|_| Count::default()).collect());
    let mut handles = Vec::new();
    for t in 0..threads {
        let mut w = Worker {
            rows,
            keys,
            pk: pk.reader().unwrap(),
            k: two.as_ref().map(|db| db.reader().unwrap()),
            rng: Rng(mix(seed ^ ((t as u64 + 1) << 32))),
            out: [0u8; ROW],
            ids: Vec::new(),
            handed: 0,
            sink: 0,
        };
        let stop = stop.clone();
        let counts = counts.clone();
        handles.push(std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if snapshot {
                    w.pk.snapshot();
                    if let Some(k) = &w.k {
                        k.snapshot();
                    }
                }
                w.query(op);
                if snapshot {
                    w.pk.release();
                    if let Some(k) = &w.k {
                        k.release();
                    }
                }
                let c = &counts[t];
                c.queries.fetch_add(1, Ordering::Relaxed);
                c.rows.store(w.handed, Ordering::Relaxed);
                c.sink.store(w.sink, Ordering::Relaxed);
            }
        }));
    }
    let total = |f: fn(&Count) -> &AtomicU64| -> u64 {
        counts.iter().map(|c| f(c).load(Ordering::Relaxed)).sum()
    };
    let queries = || total(|c| &c.queries);
    // The warm-up, a line a second on stderr: the store decides what to
    // build from how its reads go, and this is where that shows.
    let mut last = queries();
    for s in 0..warm {
        std::thread::sleep(Duration::from_secs(1));
        let now = queries();
        eprintln!("warm {s}: {} queries/s", now - last);
        last = now;
    }
    let (q0, r0, c0, u0, b0) = (
        queries(),
        total(|c| &c.rows),
        cpu_ns(),
        usage(),
        block(blockstat),
    );
    let t0 = Instant::now();
    let (mut qs, mut cs, mut ws) = (Vec::new(), Vec::new(), Vec::new());
    let (mut ql, mut cl, mut tl) = (q0, c0, t0);
    for _ in 0..seconds {
        std::thread::sleep(Duration::from_secs(1));
        let (q, c, t) = (queries(), cpu_ns(), Instant::now());
        qs.push(q - ql);
        cs.push(c - cl);
        ws.push((t - tl).as_nanos() as u64);
        (ql, cl, tl) = (q, c, t);
    }
    let wall = t0.elapsed().as_nanos() as u64;
    let (q1, r1, c1, u1, b1) = (
        queries(),
        total(|c| &c.rows),
        cpu_ns(),
        usage(),
        block(blockstat),
    );
    stop.store(true, Ordering::Relaxed);
    for h in handles {
        h.join().unwrap();
    }
    let d = |a: &[u64], b: &[u64], i: usize| a[i] - b[i];
    println!(
        "{{\"queries\": {}, \"rows_handed\": {}, \"wall_ns\": {wall}, \"cpu_ns\": {}, \
         \"user_ns\": {}, \"system_ns\": {}, \"major_faults\": {}, \"minor_faults\": {}, \
         \"read_ios\": {}, \"read_sectors\": {}, \"read_ms\": {}, \
         \"queries_by_second\": {}, \"cpu_ns_by_second\": {}, \"wall_ns_by_second\": {}, \
         \"sink\": {}}}",
        q1 - q0,
        r1 - r0,
        c1 - c0,
        d(&u1, &u0, 0),
        d(&u1, &u0, 1),
        d(&u1, &u0, 2),
        d(&u1, &u0, 3),
        d(&b1, &b0, 0),
        d(&b1, &b0, 1),
        d(&b1, &b0, 2),
        list(&qs),
        list(&cs),
        list(&ws),
        total(|c| &c.sink),
    );
    drop(two);
    drop(pk);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize| -> u64 { a[i].parse().unwrap() };
    match a.get(1).map(String::as_str) {
        Some("load") => load(Path::new(&a[2]), num(3) as u32, layout_of(&a[4]), &a[5]),
        Some("verify") => verify(Path::new(&a[2]), num(3) as u32, layout_of(&a[4]), &a[5]),
        Some("run") => run(
            Path::new(&a[2]),
            num(3) as u32,
            layout_of(&a[4]),
            &a[5],
            op_of(&a[6]),
            num(7) as usize,
            num(8),
            num(9),
            num(10),
            num(11) == 1,
            a.get(12).map(String::as_str),
        ),
        _ => {
            eprintln!("usage: supdbrows load|verify DIR ROWS LAYOUT ZPAGES");
            eprintln!(
                "       supdbrows run DIR ROWS LAYOUT ZPAGES OP THREADS WARM SECONDS SEED \
                 SNAPSHOT [BLOCKSTAT]"
            );
            std::process::exit(2);
        }
    }
}
