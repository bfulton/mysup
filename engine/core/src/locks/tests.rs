use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::thread;

use super::*;
use crate::testing::{longer, Calm, Dice};
use Mode::{Exclusive as X, Shared as S};

const LONG: Duration = Duration::from_secs(20);

fn owners(n: u64) -> Vec<Arc<Owner>> {
    (1..=n).map(|id| Arc::new(Owner::new(id))).collect()
}

fn now(locks: &Locks, owner: &Arc<Owner>, key: &[u8], mode: Mode) -> Result<Taken, Refused> {
    locks.take(owner, key, mode, &Patience { most: Duration::ZERO, weight: 0, client: &Calm })
}

fn wait(
    locks: &Locks,
    owner: &Arc<Owner>,
    key: &[u8],
    mode: Mode,
    weight: u64,
) -> Result<Taken, Refused> {
    locks.take(owner, key, mode, &Patience { most: LONG, weight, client: &Calm })
}

fn waits(owner: &Owner) {
    let began = Instant::now();
    while !owner.waits() {
        assert!(began.elapsed() < LONG, "owner {} never came to wait", owner.id);
        thread::yield_now();
    }
}

#[test]
fn shared_goes_with_shared_and_with_nothing_else() {
    let locks = Locks::new(4);
    let o = owners(3);
    assert_eq!(now(&locks, &o[0], b"a", S), Ok(Taken::New));
    assert_eq!(now(&locks, &o[1], b"a", S), Ok(Taken::New));
    assert_eq!(now(&locks, &o[1], b"a", S), Ok(Taken::Had));
    assert_eq!(now(&locks, &o[2], b"a", X), Err(Refused::Timeout));
    assert_eq!(now(&locks, &o[1], b"a", X), Err(Refused::Timeout), "another reads");
    locks.release(&o[0], b"a");
    assert_eq!(now(&locks, &o[1], b"a", X), Ok(Taken::Raised));
    assert_eq!(now(&locks, &o[1], b"a", X), Ok(Taken::Had));
    assert_eq!(now(&locks, &o[1], b"a", S), Ok(Taken::Had), "and it stays exclusive");
    assert_eq!(now(&locks, &o[0], b"a", S), Err(Refused::Timeout));
    assert_eq!(now(&locks, &o[0], b"b", X), Ok(Taken::New), "another key");
    assert_eq!(locks.held(), 2);
    locks.release(&o[1], b"a");
    locks.release(&o[0], b"b");
    assert_eq!(locks.held(), 0);
    // Whichever of the holders goes, the others stay.
    for goes in 0..3 {
        for o in &o {
            now(&locks, o, b"a", S).unwrap();
        }
        locks.release(&o[goes], b"a");
        assert_eq!(now(&locks, &o[(goes + 1) % 3], b"a", X), Err(Refused::Timeout));
        locks.release(&o[(goes + 2) % 3], b"a");
        assert_eq!(now(&locks, &o[(goes + 1) % 3], b"a", X), Ok(Taken::Raised));
        locks.release(&o[(goes + 1) % 3], b"a");
        assert_eq!(locks.held(), 0);
    }
}

/// Whoever waits is told of everybody who is before it: those who hold the lock,
/// those who came first, and whoever goes in front later; and not of itself, nor
/// of one whose session is over.
#[test]
fn a_waiter_knows_whom_it_waits_for() {
    struct Asks(Mutex<Vec<usize>>);
    impl Client for &Asks {
        fn wants_to_know(&self) -> bool {
            true
        }
        fn waits_for(&self, other: usize) {
            self.0.lock().unwrap().push(other);
        }
    }
    let locks = Locks::new(4);
    let o: Vec<_> = (0..6).map(|i| Arc::new(Owner::another(100 + i))).collect();
    let told: Vec<_> = (0..6).map(|_| Asks(Mutex::default())).collect();
    let knows = |i: usize, whom: &[usize]| {
        let began = Instant::now();
        loop {
            let mut now = told[i].0.lock().unwrap().clone();
            now.sort_unstable();
            now.dedup();
            if now == whom {
                return;
            }
            assert!(began.elapsed() < LONG, "{i} knows of {now:?} and not {whom:?}");
            thread::yield_now();
        }
    };
    // 0, 1 and 5 read, and 5 has no session any more.
    for i in [0, 1, 5] {
        now(&locks, &o[i], b"k", S).unwrap();
    }
    o[5].leave();
    let ask = |i: usize, mode: Mode, taken: Taken| {
        let patience = Patience { most: LONG, weight: 0, client: &&told[i] };
        assert_eq!(locks.take(&o[i], b"k", mode, &patience), Ok(taken));
        locks.release(&o[i], b"k");
    };
    thread::scope(|s| {
        s.spawn(|| ask(2, X, Taken::New));
        waits(&o[2]);
        knows(2, &[100, 101]);
        s.spawn(|| ask(3, S, Taken::New));
        waits(&o[3]);
        knows(3, &[100, 101, 102]);
        // 1 raises its lock, and has it before the two.
        s.spawn(|| ask(1, X, Taken::Raised));
        waits(&o[1]);
        knows(1, &[100]);
        locks.release(&o[0], b"k");
        locks.release(&o[5], b"k");
    });
    knows(2, &[100, 101]);
    assert_eq!(locks.held(), 0);
    // Where a reader waits, one who goes in front of it is news to it.
    told.iter().for_each(|t| t.0.lock().unwrap().clear());
    now(&locks, &o[0], b"k", S).unwrap();
    now(&locks, &o[1], b"k", S).unwrap();
    thread::scope(|s| {
        s.spawn(|| ask(2, X, Taken::New));
        knows(2, &[100, 101]);
        told[2].0.lock().unwrap().clear();
        s.spawn(|| ask(1, X, Taken::Raised));
        knows(2, &[100, 101]);
        locks.release(&o[0], b"k");
    });
}

/// Have each of these ask in turn for one key that `o[0]` holds, let it go,
/// and see who gets it and in what order: each lets go of it once told to.
fn order(first: Mode, asks: &[Mode]) -> Vec<Vec<usize>> {
    let locks = Locks::new(1);
    let o = owners(asks.len() as u64 + 1);
    now(&locks, &o[0], b"k", first).unwrap();
    let (got, gets) = mpsc::channel();
    thread::scope(|s| {
        let mut go: Vec<Option<mpsc::Sender<()>>> = vec![None];
        for (i, mode) in asks.iter().enumerate() {
            let (send, goes) = mpsc::channel();
            go.push(Some(send));
            let (locks, me, got) = (&locks, &o[i + 1], got.clone());
            s.spawn(move || {
                assert_eq!(wait(locks, me, b"k", *mode, 0), Ok(Taken::New));
                got.send(i + 1).unwrap();
                goes.recv().unwrap();
                locks.release(me, b"k");
            });
            waits(&o[i + 1]);
        }
        locks.release(&o[0], b"k");
        let mut rounds = Vec::new();
        let mut left = asks.len();
        while left > 0 {
            let mut round = vec![gets.recv_timeout(LONG).unwrap()];
            while let Ok(more) = gets.recv_timeout(Duration::from_millis(30)) {
                round.push(more);
            }
            round.sort();
            left -= round.len();
            for who in &round {
                go[*who].take().unwrap().send(()).unwrap();
            }
            rounds.push(round);
        }
        rounds
    })
}

#[test]
fn a_lock_goes_to_who_asked_first() {
    assert_eq!(order(X, &[X, X, X]), [[1], [2], [3]]);
    assert_eq!(order(X, &[S, S, X, S, S]), [vec![1, 2], vec![3], vec![4, 5]]);
}

#[test]
fn a_shared_lock_is_not_kept_from_a_writer_by_later_readers() {
    assert_eq!(order(S, &[X, S, S]), [vec![1], vec![2, 3]]);
}

#[test]
fn whoever_raises_a_lock_passes_those_who_wait() {
    let locks = Locks::new(1);
    let o = owners(3);
    now(&locks, &o[0], b"k", S).unwrap();
    now(&locks, &o[1], b"k", S).unwrap();
    thread::scope(|s| {
        s.spawn(|| {
            assert_eq!(wait(&locks, &o[2], b"k", X, 0), Ok(Taken::New));
            locks.release(&o[2], b"k");
        });
        waits(&o[2]);
        s.spawn(|| {
            assert_eq!(wait(&locks, &o[0], b"k", X, 0), Ok(Taken::Raised));
            assert!(o[2].waits());
            locks.release(&o[0], b"k");
        });
        waits(&o[0]);
        locks.release(&o[1], b"k");
    });
    assert_eq!(locks.held(), 0);
}

#[test]
fn two_that_raise_one_lock_are_a_deadlock() {
    for lighter in [0, 1] {
        let locks = Locks::new(1);
        let o = owners(2);
        now(&locks, &o[0], b"k", S).unwrap();
        now(&locks, &o[1], b"k", S).unwrap();
        thread::scope(|s| {
            let raise = |who: usize| {
                let (locks, o) = (&locks, &o);
                move || {
                    let got = wait(locks, &o[who], b"k", X, 5 - u64::from(who == lighter));
                    locks.release(&o[who], b"k");
                    got
                }
            };
            let first = s.spawn(raise(0));
            waits(&o[0]);
            let second = s.spawn(raise(1));
            let got = [first.join().unwrap(), second.join().unwrap()];
            assert_eq!(got[lighter], Err(Refused::Deadlock));
            assert_eq!(got[1 - lighter], Ok(Taken::Raised));
        });
        assert_eq!((locks.held(), locks.counts.deadlocks.load(Ordering::Relaxed)), (0, 1));
    }
}

/// A lock made shared goes to those in front who want it shared, and not past a
/// writer.
#[test]
fn a_lowered_lock_is_for_others_too() {
    let locks = Locks::new(1);
    let o = owners(4);
    now(&locks, &o[0], b"k", X).unwrap();
    thread::scope(|s| {
        let ask = |who: usize, mode: Mode| {
            let (locks, o) = (&locks, &o);
            let one = s.spawn(move || wait(locks, &o[who], b"k", mode, 0));
            waits(&o[who]);
            one
        };
        let (first, writer, last) = (ask(1, S), ask(2, X), ask(3, S));
        locks.lower(&o[0], b"k");
        assert_eq!(first.join().unwrap(), Ok(Taken::New));
        assert!(o[2].waits() && o[3].waits());
        assert_eq!(now(&locks, &o[0], b"k", S), Ok(Taken::Had));
        locks.release(&o[0], b"k");
        assert!(o[2].waits());
        locks.release(&o[1], b"k");
        assert_eq!(writer.join().unwrap(), Ok(Taken::New));
        locks.release(&o[2], b"k");
        assert_eq!(last.join().unwrap(), Ok(Taken::New));
        locks.release(&o[3], b"k");
    });
    assert_eq!(locks.held(), 0);
}

#[test]
fn a_wait_ends_when_its_time_is_up() {
    let locks = Locks::new(1);
    let o = owners(4);
    now(&locks, &o[0], b"k", S).unwrap();
    let most = Duration::from_millis(60);
    let began = Instant::now();
    thread::scope(|s| {
        s.spawn(|| {
            let patience = Patience { most, weight: 0, client: &Calm };
            assert_eq!(locks.take(&o[1], b"k", X, &patience), Err(Refused::Timeout));
            assert!(began.elapsed() >= most);
        });
        waits(&o[1]);
        // It waits behind the writer, and for nothing else: so it goes on when
        // that one gives up.
        assert_eq!(wait(&locks, &o[2], b"k", S, 0), Ok(Taken::New));
        assert!(began.elapsed() < LONG / 2);
    });
    assert_eq!(locks.counts.timeouts.load(Ordering::Relaxed), 1);
    assert!(locks.graph.lock().unwrap().is_empty() && !o[1].waits());
    locks.release(&o[0], b"k");
    locks.release(&o[2], b"k");
    assert_eq!(locks.held(), 0);
    // For ever is a time too.
    now(&locks, &o[0], b"k", X).unwrap();
    thread::scope(|s| {
        s.spawn(|| {
            let patience = Patience { most: Duration::MAX, weight: 0, client: &Calm };
            assert_eq!(locks.take(&o[3], b"k", X, &patience), Ok(Taken::New));
        });
        waits(&o[3]);
        locks.release(&o[0], b"k");
    });
}

struct Victim(AtomicBool);

impl Client for Victim {
    fn killed(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[test]
fn a_kill_ends_a_wait_whenever_it_comes() {
    let locks = Locks::new(1);
    let o = owners(2);
    now(&locks, &o[0], b"k", X).unwrap();
    for round in 0..300 * longer() {
        let victim = Victim(AtomicBool::new(false));
        thread::scope(|s| {
            s.spawn(|| {
                // Before the wait, as it begins, and in it.
                for _ in 0..round % 60 * 20 {
                    std::hint::spin_loop();
                }
                if round % 3 == 0 {
                    waits(&o[1]);
                }
                victim.0.store(true, Ordering::Release);
                o[1].stir();
            });
            let patience = Patience { most: LONG, weight: 0, client: &victim };
            let began = Instant::now();
            assert_eq!(locks.take(&o[1], b"k", X, &patience), Err(Refused::Killed));
            assert!(began.elapsed() < LONG / 2);
        });
    }
    // A stir without a kill is nothing.
    thread::scope(|s| {
        s.spawn(|| {
            waits(&o[1]);
            o[1].stir();
            locks.release(&o[0], b"k");
        });
        assert_eq!(wait(&locks, &o[1], b"k", X, 0), Ok(Taken::New));
    });
}

#[test]
fn a_ring_of_waits_is_broken_at_its_lightest() {
    const N: usize = 5;
    // The wait that closes the ring is the last one's.
    for (weights, victim) in [([9, 9, 3, 9, 9], 2), ([9, 9, 9, 9, 9], 4), ([1, 1, 9, 9, 9], 9)] {
        let locks = Locks::new(8);
        let o = owners(N as u64);
        let key = |i: usize| [b'k', (i % N) as u8];
        for (i, owner) in o.iter().enumerate() {
            now(&locks, owner, &key(i), X).unwrap();
        }
        thread::scope(|s| {
            let asks: Vec<_> = (0..N)
                .map(|i| {
                    let (locks, me) = (&locks, &o[i]);
                    let ask = s.spawn(move || {
                        let got = wait(locks, me, &key(i + 1), X, weights[i]);
                        if got.is_ok() {
                            locks.release(me, &key(i + 1));
                        }
                        locks.release(me, &key(i));
                        got
                    });
                    if i + 1 < N {
                        waits(me);
                    }
                    ask
                })
                .collect();
            let got: Vec<_> = asks.into_iter().map(|a| a.join().unwrap()).collect();
            let lost: Vec<usize> = (0..N).filter(|i| got[*i] == Err(Refused::Deadlock)).collect();
            assert_eq!(lost.len(), 1, "{got:?}");
            assert!(lost[0] == victim || victim == 9 && lost[0] < 2, "{lost:?} of {weights:?}");
            assert_eq!(got.iter().filter(|g| g.is_ok()).count(), N - 1);
        });
        assert_eq!(locks.held(), 0);
    }
}

/// c waits for a only because b, who wants to write, asked before it.
#[test]
fn a_cycle_through_the_queue_is_found() {
    let locks = Locks::new(8);
    let o = owners(3);
    let [a, b, c] = [&o[0], &o[1], &o[2]];
    now(&locks, a, b"k", S).unwrap();
    now(&locks, c, b"m", X).unwrap();
    thread::scope(|s| {
        s.spawn(|| {
            assert_eq!(wait(&locks, b, b"k", X, 9), Ok(Taken::New));
            locks.release(b, b"k");
        });
        waits(b);
        s.spawn(|| {
            assert_eq!(wait(&locks, c, b"k", S, 9), Ok(Taken::New));
            locks.release(c, b"k");
            locks.release(c, b"m");
        });
        waits(c);
        assert_eq!(wait(&locks, a, b"m", X, 1), Err(Refused::Deadlock));
        locks.release(a, b"k");
    });
    assert_eq!(locks.held(), 0);
}

/// Threads lock a few of very few keys in any order. What a lock is for holds
/// all the time, every wait ends, and nothing is left behind.
#[test]
fn a_crowd_on_few_locks() {
    const KEYS: u64 = 6;
    let locks = Locks::new(2);
    // Under each key: readers, or 1,000 for a writer.
    let inside: Vec<AtomicU64> = (0..KEYS).map(|_| AtomicU64::new(0)).collect();
    let (got, deadlocks) = (AtomicU64::new(0), AtomicU64::new(0));
    thread::scope(|s| {
        for who in 0..8 {
            let (locks, inside, got, deadlocks) = (&locks, &inside, &got, &deadlocks);
            s.spawn(move || {
                let me = Arc::new(Owner::new(who + 1));
                let mut dice = Dice::new(who + 77);
                for _ in 0..1_500 * longer() {
                    let mut mine: Vec<(u64, Mode)> = Vec::new();
                    for _ in 0..1 + dice.roll(4) {
                        let key = dice.roll(KEYS);
                        let mode = if dice.one_in(2) { S } else { X };
                        let before = mine.iter().position(|m| m.0 == key);
                        let taken = match wait(locks, &me, &[key as u8], mode, mine.len() as u64) {
                            Ok(taken) => taken,
                            Err(Refused::Deadlock) => {
                                deadlocks.fetch_add(1, Ordering::Relaxed);
                                break;
                            }
                            Err(other) => panic!("{other:?}"),
                        };
                        let at = &inside[key as usize];
                        let was = match (taken, before) {
                            (Taken::New, None) => {
                                mine.push((key, mode));
                                at.fetch_add(if mode == S { 1 } else { 1_000 }, Ordering::SeqCst)
                            }
                            (Taken::Raised, Some(i)) => {
                                mine[i].1 = X;
                                at.fetch_add(999, Ordering::SeqCst) - 1
                            }
                            (Taken::Had, Some(i)) => {
                                assert!(mine[i].1 >= mode);
                                continue;
                            }
                            other => panic!("{other:?}"),
                        };
                        let mode = if taken == Taken::Raised { X } else { mode };
                        assert!(was == 0 || mode == S && was < 1_000, "{was} inside, for {mode:?}");
                        got.fetch_add(1, Ordering::Relaxed);
                        // For somebody else, however few run at once.
                        if dice.one_in(8) {
                            thread::yield_now();
                        }
                    }
                    for (key, mode) in mine {
                        inside[key as usize]
                            .fetch_sub(if mode == S { 1 } else { 1_000 }, Ordering::SeqCst);
                        locks.release(&me, &[key as u8]);
                    }
                }
            });
        }
    });
    assert_eq!(locks.held(), 0);
    assert!(locks.graph.lock().unwrap().is_empty() && !locks.poisoned());
    let deadlocks = deadlocks.into_inner();
    assert_eq!(deadlocks, locks.counts.deadlocks.load(Ordering::Relaxed));
    assert!(deadlocks > 10 && got.into_inner() > 5_000, "{deadlocks} deadlocks");
}
