//! Row locks: who holds a key, and who waits for it.
//!
//! A lock is shared or exclusive, and is of a whole key. Those who wait stand
//! in a queue, and a request that could be granted beside the holders still
//! goes behind them: so a writer gets its turn whatever comes after it. Only
//! whoever raises a shared lock of its own to an exclusive one goes in front,
//! since everybody in the queue waits for it anyway.
//!
//! A wait that closes a cycle of waits is found as it begins. A wait can close
//! one only as it begins: whatever else happens to the table lets somebody go
//! on. So waits begin one at a time, under `graph`, and nothing else needs
//! that.
//!
//! The order of the mutexes is `graph`, a shard, an owner's own.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::BuildHasherDefault;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::key::{hash, Key, KeyHash};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Mode {
    Shared,
    Exclusive,
}

/// How a lock came to be held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    New,
    /// It was held shared, and is exclusive now.
    Raised,
    /// It was held as much as was asked.
    Had,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    Timeout,
    /// The wait was part of a cycle, and this one was chosen to give way.
    Deadlock,
    Killed,
}

/// What a client is about to wait for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum For {
    Row,
    Commit,
}

/// Whoever a wait is made for. Nothing of the lock table is held while any of
/// these runs, but for `waits_for`.
pub trait Client: Send {
    fn killed(&self) -> bool {
        false
    }
    fn wait_begins(&self, _: For) {}
    fn wait_ends(&self, _: For) {}
    /// What others know its session by: not 0, if there is one.
    fn session(&self) -> usize {
        0
    }
    /// Whether it is to be told whom it waits for.
    fn wants_to_know(&self) -> bool {
        false
    }
    /// It waits for this session, which does not end while this runs: the part of
    /// the lock table with the key is held for that, so this must not come back
    /// here.
    fn waits_for(&self, _: usize) {}
}

/// How a request may wait.
pub struct Patience<'a> {
    pub most: Duration,
    /// What is lost if this one has to give way in a cycle.
    pub weight: u64,
    pub client: &'a dyn Client,
}

/// Somebody who holds locks: a transaction.
pub struct Owner {
    id: u64,
    /// The session it is of, or 0.
    session: Mutex<usize>,
    sleep: Mutex<Sleep>,
    wake: Condvar,
}

/// What an owner is told while it waits.
#[derive(Default)]
struct Sleep {
    waits: bool,
    granted: bool,
    doomed: bool,
    /// To look whether its client was killed.
    stirred: bool,
}

impl Owner {
    /// `id` is nobody else's.
    pub fn new(id: u64) -> Owner {
        Owner { id, session: Mutex::new(0), sleep: Mutex::default(), wake: Condvar::new() }
    }

    pub fn another(session: usize) -> Owner {
        static OWNERS: AtomicU64 = AtomicU64::new(1);
        let owner = Owner::new(OWNERS.fetch_add(1, Ordering::Relaxed));
        *owner.session.lock().unwrap() = session;
        owner
    }

    /// Its session ends, and it does not. When this returns nobody uses the
    /// session any more.
    pub fn leave(&self) {
        *self.session.lock().unwrap() = 0;
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    fn sleep(&self) -> MutexGuard<'_, Sleep> {
        self.sleep.lock().unwrap()
    }

    /// Have it look whether its client was killed, if it waits or when it next
    /// does. From any thread.
    pub fn stir(&self) {
        self.sleep().stirred = true;
        self.wake.notify_all();
    }

    pub fn waits(&self) -> bool {
        self.sleep().waits
    }

    fn tell(&self, what: impl FnOnce(&mut Sleep)) {
        what(&mut self.sleep());
        self.wake.notify_all();
    }
}

struct Lock {
    /// Of every holder. An exclusive lock has one.
    mode: Mode,
    first: Arc<Owner>,
    more: Vec<Arc<Owner>>,
    queue: VecDeque<Waiter>,
}

struct Waiter {
    owner: Arc<Owner>,
    mode: Mode,
}

impl Lock {
    fn holders(&self) -> impl Iterator<Item = &Arc<Owner>> {
        std::iter::once(&self.first).chain(&self.more)
    }

    fn held_by(&self, owner: &Owner) -> bool {
        self.holders().any(|h| h.id == owner.id)
    }

    fn alone(&self, owner: &Owner) -> bool {
        self.more.is_empty() && self.first.id == owner.id
    }

    /// Give the lock to those in front of the queue, as many as can have it.
    fn grant(&mut self) {
        while let Some(next) = self.queue.front() {
            if self.held_by(&next.owner) {
                if !self.alone(&next.owner) {
                    return;
                }
                self.mode = Mode::Exclusive;
            } else {
                if self.mode == Mode::Exclusive || next.mode == Mode::Exclusive {
                    return;
                }
                self.more.push(next.owner.clone());
            }
            let next = self.queue.pop_front().unwrap();
            next.owner.tell(|s| s.granted = true);
        }
    }
}

type Shard = HashMap<Key, Lock, BuildHasherDefault<KeyHash>>;

/// Somebody who waits, as the search for a cycle needs it.
struct Wait {
    key: Key,
    weight: u64,
    owner: Arc<Owner>,
}

#[derive(Default)]
pub struct Counts {
    pub waits: AtomicU64,
    pub wait_micros: AtomicU64,
    pub timeouts: AtomicU64,
    pub deadlocks: AtomicU64,
}

pub struct Locks {
    shards: Vec<Mutex<Shard>>,
    /// Those who wait, by their numbers.
    graph: Mutex<HashMap<u64, Wait>>,
    pub counts: Counts,
}

/// Room a shard keeps once it is empty.
const ROOM: usize = 1 << 10;

impl Locks {
    /// `shards` is a power of two.
    pub fn new(shards: usize) -> Locks {
        assert!(shards.is_power_of_two());
        Locks {
            shards: (0..shards).map(|_| Mutex::default()).collect(),
            graph: Mutex::default(),
            counts: Counts::default(),
        }
    }

    fn shard(&self, key: &[u8]) -> MutexGuard<'_, Shard> {
        // A shard's map goes by the low bits.
        let at = (hash(key) >> 40) as usize & (self.shards.len() - 1);
        self.shards[at].lock().unwrap()
    }

    /// Keys locked.
    pub fn held(&self) -> usize {
        self.shards.iter().map(|s| s.lock().unwrap().len()).sum()
    }

    /// Whether a thread died with a part of the table in its hands.
    pub fn poisoned(&self) -> bool {
        self.graph.is_poisoned() || self.shards.iter().any(|s| s.is_poisoned())
    }

    /// Lock a key, and wait for that if there is `patience`.
    pub fn take(
        &self,
        owner: &Arc<Owner>,
        key: &[u8],
        mode: Mode,
        patience: &Patience,
    ) -> Result<Taken, Refused> {
        if let Some(taken) = at_once(&mut self.shard(key), owner, key, mode) {
            return Ok(taken);
        }
        race!();
        if patience.most.is_zero() {
            return Err(Refused::Timeout);
        }
        let raises = match self.stand_in_line(owner, key, mode, patience.weight) {
            Ok(taken) => return Ok(taken),
            Err(raises) => raises,
        };
        let began = Instant::now();
        self.counts.waits.fetch_add(1, Ordering::Relaxed);
        patience.client.wait_begins(For::Row);
        race!();
        let end = self.wait(owner, key, began, patience);
        race!();
        let granted = end.is_ok() || !self.leave(owner, key);
        race!();
        self.graph.lock().unwrap().remove(&owner.id);
        race!();
        *owner.sleep() = Sleep::default();
        patience.client.wait_ends(For::Row);
        let waited = began.elapsed().as_micros() as u64;
        self.counts.wait_micros.fetch_add(waited, Ordering::Relaxed);
        if granted {
            return Ok(if raises { Taken::Raised } else { Taken::New });
        }
        let count = match end {
            Err(Refused::Timeout) => &self.counts.timeouts,
            Err(Refused::Deadlock) => &self.counts.deadlocks,
            _ => return Err(Refused::Killed),
        };
        count.fetch_add(1, Ordering::Relaxed);
        Err(end.unwrap_err())
    }

    /// Begin a wait, unless the lock has come free. Answers whether it is to
    /// raise a lock that is held.
    fn stand_in_line(
        &self,
        owner: &Arc<Owner>,
        key: &[u8],
        mode: Mode,
        weight: u64,
    ) -> Result<Taken, bool> {
        let mut graph = self.graph.lock().unwrap();
        let mut shard = self.shard(key);
        if let Some(taken) = at_once(&mut shard, owner, key, mode) {
            return Ok(taken);
        }
        let lock = shard.get_mut(key).unwrap();
        let raises = lock.held_by(owner);
        *owner.sleep() = Sleep { waits: true, stirred: true, ..Sleep::default() };
        let waiter = Waiter { owner: owner.clone(), mode };
        if raises {
            // Those in the queue wait for this one too now, and are to say so.
            lock.queue.iter().for_each(|w| w.owner.tell(|s| s.stirred = true));
            lock.queue.push_front(waiter);
        } else {
            lock.queue.push_back(waiter);
        }
        drop(shard);
        graph.insert(owner.id, Wait { key: Key::new(key), weight, owner: owner.clone() });
        self.break_cycles(&mut graph, owner.id);
        Err(raises)
    }

    /// Sleep until the lock is granted, or there is no more waiting for it.
    fn wait(
        &self,
        owner: &Owner,
        key: &[u8],
        began: Instant,
        patience: &Patience,
    ) -> Result<(), Refused> {
        let mut sleep = owner.sleep();
        loop {
            if sleep.granted {
                return Ok(());
            }
            if sleep.doomed {
                return Err(Refused::Deadlock);
            }
            if std::mem::take(&mut sleep.stirred) {
                drop(sleep);
                if patience.client.killed() {
                    return Err(Refused::Killed);
                }
                if patience.client.wants_to_know() {
                    self.tell_of(owner, key, patience.client);
                }
                sleep = owner.sleep();
                continue;
            }
            let left = patience.most.saturating_sub(began.elapsed());
            if left.is_zero() {
                return Err(Refused::Timeout);
            }
            sleep = owner.wake.wait_timeout(sleep, left).unwrap().0;
        }
    }

    /// Tell a client of everybody who has the lock or is to have it before
    /// `owner`.
    fn tell_of(&self, owner: &Owner, key: &[u8], client: &dyn Client) {
        let shard = self.shard(key);
        let Some(lock) = shard.get(key) else {
            return;
        };
        let Some(at) = lock.queue.iter().position(|w| w.owner.id == owner.id) else {
            return;
        };
        let before = lock.queue.iter().take(at).map(|w| &w.owner);
        for other in lock.holders().chain(before).filter(|o| o.id != owner.id) {
            // Its locks go before its session does, unless it has left it.
            let session = other.session.lock().unwrap();
            if *session != 0 {
                client.waits_for(*session);
            }
        }
    }

    /// Take a waiter out of its queue. False where it was granted the lock in
    /// the meantime.
    fn leave(&self, owner: &Owner, key: &[u8]) -> bool {
        let mut shard = self.shard(key);
        let Some(lock) = shard.get_mut(key) else {
            return true;
        };
        let Some(at) = lock.queue.iter().position(|w| w.owner.id == owner.id) else {
            return false;
        };
        lock.queue.remove(at);
        // Those behind may have waited for nothing else.
        lock.grant();
        true
    }

    pub fn release(&self, owner: &Owner, key: &[u8]) {
        let mut shard = self.shard(key);
        let Some(lock) = shard.get_mut(key) else {
            debug_assert!(false, "a lock let go that nobody holds");
            return;
        };
        if lock.first.id == owner.id {
            match lock.more.pop() {
                Some(other) => lock.first = other,
                None => match lock.queue.pop_front() {
                    None => {
                        shard.remove(key);
                        if shard.is_empty() && shard.capacity() > ROOM {
                            shard.shrink_to(ROOM);
                        }
                        return;
                    }
                    Some(next) => {
                        lock.first = next.owner.clone();
                        lock.mode = next.mode;
                        next.owner.tell(|s| s.granted = true);
                    }
                },
            }
        } else {
            let at = lock.more.iter().position(|h| h.id == owner.id);
            debug_assert!(at.is_some(), "a lock let go by who does not hold it");
            at.map(|at| lock.more.swap_remove(at));
        }
        lock.grant();
    }

    /// Make an exclusive lock a shared one, for others to have it as well.
    pub fn lower(&self, owner: &Owner, key: &[u8]) {
        let mut shard = self.shard(key);
        let Some(lock) = shard.get_mut(key) else {
            debug_assert!(false, "a lock lowered that nobody holds");
            return;
        };
        debug_assert!(lock.alone(owner), "a lock lowered by who does not hold it");
        lock.mode = Mode::Shared;
        lock.grant();
    }

    /// `start` has just begun to wait. While that closes a cycle, have the
    /// lightest of it give way: of several the one whose wait closed it.
    fn break_cycles(&self, graph: &mut HashMap<u64, Wait>, start: u64) {
        while let Some(cycle) = self.cycle(graph, start) {
            let weight = |id: &u64| (graph[id].weight, *id != start);
            let victim = *cycle.iter().min_by_key(|id| weight(id)).unwrap();
            graph.remove(&victim).unwrap().owner.tell(|s| s.doomed = true);
            if victim == start {
                return;
            }
        }
    }

    /// The owners of a cycle of waits that `start` is part of.
    ///
    /// A waiter is taken to wait for the holders of the lock and not for those
    /// before it in the queue. Those wait for the same holders, and for
    /// nothing else: so what is reached is the same.
    fn cycle(&self, graph: &HashMap<u64, Wait>, start: u64) -> Option<Vec<u64>> {
        let mut path: Vec<(u64, Vec<u64>)> = vec![(start, self.waited_for(&graph[&start], start))];
        let mut seen = HashSet::from([start]);
        while let Some((_, next)) = path.last_mut() {
            let Some(id) = next.pop() else {
                path.pop();
                continue;
            };
            if id == start {
                return Some(path.iter().map(|p| p.0).collect());
            }
            if let (true, Some(wait)) = (seen.insert(id), graph.get(&id)) {
                path.push((id, self.waited_for(wait, id)));
            }
        }
        None
    }

    /// The holders of the lock that `id` waits for, if it still does.
    fn waited_for(&self, wait: &Wait, id: u64) -> Vec<u64> {
        let shard = self.shard(&wait.key);
        match shard.get(&wait.key[..]) {
            Some(lock) if lock.queue.iter().any(|w| w.owner.id == id) => {
                lock.holders().map(|h| h.id).filter(|h| *h != id).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// Take a lock that is free for it, or say that it is not.
fn at_once(shard: &mut Shard, owner: &Arc<Owner>, key: &[u8], mode: Mode) -> Option<Taken> {
    let Some(lock) = shard.get_mut(key) else {
        let lock = Lock { mode, first: owner.clone(), more: Vec::new(), queue: VecDeque::new() };
        shard.insert(Key::new(key), lock);
        return Some(Taken::New);
    };
    if lock.held_by(owner) {
        if lock.mode >= mode {
            return Some(Taken::Had);
        }
        if lock.alone(owner) {
            lock.mode = Mode::Exclusive;
            return Some(Taken::Raised);
        }
    } else if (lock.mode, mode) == (Mode::Shared, Mode::Shared) && lock.queue.is_empty() {
        lock.more.push(owner.clone());
        return Some(Taken::New);
    }
    None
}

#[cfg(test)]
mod tests;
