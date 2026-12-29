//! A queue whose jobs are done in groups. Whoever finds nobody at work leads:
//! it takes what has queued up, does all of it at once, and answers everybody.
//! Those who come meanwhile are the next group, and one of them leads it.
//!
//! A job can be put into the queue by one call and waited for by another, later
//! and from another thread. Until its owner waits it is done with the others all
//! the same, but nobody counts on its owner to lead.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

/// Jobs in a group, at most, and their sizes together.
const JOBS: usize = 256;
const SIZE: usize = 16 << 20;

/// Where somebody waits for the answer to a job. It can be used again and
/// again, for one job at a time.
pub struct Seat<R> {
    state: Mutex<State<R>>,
    wake: Condvar,
}

enum State<R> {
    /// No job, or one whose owner has not come to wait yet.
    Away,
    Waits,
    /// Nobody is at work, and this one is to be.
    Leads,
    Done(R),
}

impl<R> Default for Seat<R> {
    fn default() -> Seat<R> {
        Seat { state: Mutex::new(State::Away), wake: Condvar::new() }
    }
}

impl<R> Seat<R> {
    /// Put the answer there. Whether somebody waits for it, and is to be woken.
    fn answer(&self, answer: R) -> bool {
        let was = std::mem::replace(&mut *self.state.lock().unwrap(), State::Done(answer));
        matches!(was, State::Waits)
    }

    /// Have it lead, if it waits. It is to be woken then.
    fn call(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        let waits = matches!(*state, State::Waits);
        if waits {
            *state = State::Leads;
        }
        waits
    }

    /// The answer, if it is there. If not, from here on somebody `waits` for it
    /// or, for now, does not.
    fn take(&self, waits: bool) -> Option<R> {
        let mut state = self.state.lock().unwrap();
        let next = if waits { State::Waits } else { State::Away };
        match std::mem::replace(&mut *state, next) {
            State::Done(answer) => {
                *state = State::Away;
                Some(answer)
            }
            _ => None,
        }
    }

    /// Wait for an answer, or for none: then it is to lead.
    fn wait(&self) -> Option<R> {
        let mut state = self.state.lock().unwrap();
        loop {
            match std::mem::replace(&mut *state, State::Away) {
                State::Done(answer) => return Some(answer),
                State::Leads => return None,
                State::Waits => *state = State::Waits,
                State::Away => unreachable!("a seat nobody waits in"),
            }
            state = self.wake.wait(state).unwrap();
        }
    }
}

struct Line<J, R> {
    jobs: VecDeque<(J, usize, Arc<Seat<R>>)>,
    /// Somebody is at work, or was told to lead.
    busy: bool,
}

pub struct Queue<J, R> {
    line: Mutex<Line<J, R>>,
}

impl<J, R> Default for Queue<J, R> {
    fn default() -> Queue<J, R> {
        Queue { line: Mutex::new(Line { jobs: VecDeque::new(), busy: false }) }
    }
}

/// Where whoever does a group's work puts the answers, by the jobs' places in
/// the group: each once, and any of them before the others are done.
///
/// To wake somebody takes longer than to commit for them. So it is done last,
/// when the next group is under way, or where the work says so.
pub struct Answers<R> {
    seats: Vec<Option<Arc<Seat<R>>>>,
    /// Those who have their answers and sleep.
    asleep: Vec<Arc<Seat<R>>>,
}

impl<R> Answers<R> {
    pub fn give(&mut self, i: usize, answer: R) {
        let seat = self.seats[i].take().expect("a job is answered once");
        if seat.answer(answer) {
            self.asleep.push(seat);
        }
    }

    /// Wake those who have their answers. For work that goes on for long.
    pub fn wake(&mut self) {
        for seat in self.asleep.drain(..) {
            seat.wake.notify_one();
        }
    }
}

impl<J, R> Queue<J, R> {
    /// Put a job behind those that are there. Somebody has to `finish` it, by
    /// the same seat, and does not have to hurry. A job as large as `usize`
    /// holds is a group of its own.
    pub fn put(&self, seat: &Arc<Seat<R>>, job: J, size: usize) {
        self.line.lock().unwrap().jobs.push_back((job, size, seat.clone()));
    }

    /// Have the job that was put with this seat done, by this thread or another,
    /// and get its answer. `work` does a group's, in the queue's order. It is not
    /// to panic: those behind would wait for ever.
    pub fn finish(&self, seat: &Arc<Seat<R>>, work: impl Fn(Vec<J>, &mut Answers<R>)) -> R {
        loop {
            // In nobody's way.
            if let Some(answer) = seat.take(false) {
                return answer;
            }
            let mut line = self.line.lock().unwrap();
            // Under the line's lock: whoever looks there for one who waits finds
            // this one, and nobody is told to lead twice.
            if let Some(answer) = seat.take(line.busy) {
                return answer;
            }
            if line.busy {
                drop(line);
                if let Some(answer) = seat.wait() {
                    return answer;
                }
                line = self.line.lock().unwrap();
            }
            line.busy = true;
            let (jobs, seats) = line.group();
            drop(line);
            let seats = seats.into_iter().map(Some).collect();
            let mut answers = Answers { seats, asleep: Vec::new() };
            if !jobs.is_empty() {
                work(jobs, &mut answers);
                assert!(answers.seats.iter().all(|s| s.is_none()), "a job without an answer");
            }
            // One of those who wait leads next. Of a job whose owner is away
            // nothing is known but that it will come: it finds nobody at work
            // then, and so does whoever comes before it.
            let mut line = self.line.lock().unwrap();
            let next = line.jobs.iter().map(|job| &job.2).find(|seat| seat.call()).cloned();
            line.busy = next.is_some();
            drop(line);
            if let Some(next) = next {
                next.wake.notify_one();
            }
            answers.wake();
        }
    }

    /// Both at once.
    #[cfg(test)]
    pub fn run(
        &self,
        seat: &Arc<Seat<R>>,
        job: J,
        size: usize,
        work: impl Fn(Vec<J>, &mut Answers<R>),
    ) -> R {
        self.put(seat, job, size);
        self.finish(seat, work)
    }

    /// Whether a thread died with the queue in its hands.
    pub fn poisoned(&self) -> bool {
        self.line.is_poisoned()
    }
}

impl<J, R> Line<J, R> {
    /// Take the next group from the front.
    fn group(&mut self) -> (Vec<J>, Vec<Arc<Seat<R>>>) {
        let (mut jobs, mut seats, mut total) = (Vec::new(), Vec::new(), 0usize);
        while let Some((_, size, _)) = self.jobs.front() {
            total = total.saturating_add(*size);
            if !jobs.is_empty() && (total > SIZE || jobs.len() == JOBS) {
                break;
            }
            let (job, _, seat) = self.jobs.pop_front().unwrap();
            jobs.push(job);
            seats.push(seat);
        }
        (jobs, seats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn a_group_is_in_the_order_of_the_queue_and_of_a_bounded_size() {
        let mut line: Line<u32, ()> = Line { jobs: VecDeque::new(), busy: false };
        let mut next = 0;
        let mut add = |line: &mut Line<u32, ()>, sizes: &[usize]| {
            for size in sizes {
                line.jobs.push_back((next, *size, Arc::default()));
                next += 1;
            }
        };
        add(&mut line, &[1, SIZE - 1, 1, usize::MAX, 1, SIZE + 9, usize::MAX, usize::MAX, 0]);
        let mut groups = Vec::new();
        while !line.jobs.is_empty() {
            let (jobs, seats) = line.group();
            assert_eq!(jobs.len(), seats.len());
            groups.push(jobs);
        }
        let expected: [&[u32]; 8] = [&[0, 1], &[2], &[3], &[4], &[5], &[6], &[7], &[8]];
        assert_eq!(groups, expected);
        add(&mut line, &[1; JOBS + 3]);
        assert_eq!((line.group().0.len(), line.group().0.len()), (JOBS, 3));
    }

    #[test]
    fn each_job_is_done_once_and_answered_to_its_owner() {
        const EACH: u64 = 3_000;
        let queue: Queue<u64, u64> = Queue::default();
        let (at_work, groups, largest) =
            (AtomicBool::new(false), AtomicU64::new(0), AtomicU64::new(0));
        let done = Mutex::new(Vec::new());
        thread::scope(|s| {
            for who in 0..8 {
                let (queue, at_work, done) = (&queue, &at_work, &done);
                let (groups, largest) = (&groups, &largest);
                s.spawn(move || {
                    let seat = Arc::default();
                    for i in 0..EACH {
                        let job = who * EACH + i;
                        let answer = queue.run(&seat, job, 1, |jobs, answers| {
                            assert!(!at_work.swap(true, Ordering::SeqCst), "two at once");
                            groups.fetch_add(1, Ordering::Relaxed);
                            largest.fetch_max(jobs.len() as u64, Ordering::Relaxed);
                            if jobs[0] % 50 == 0 {
                                thread::sleep(Duration::from_micros(50));
                            }
                            done.lock().unwrap().extend(&jobs);
                            at_work.store(false, Ordering::SeqCst);
                            for (i, j) in jobs.into_iter().enumerate() {
                                answers.give(i, j * 2 + 1);
                            }
                        });
                        assert_eq!(answer, job * 2 + 1);
                    }
                });
            }
        });
        let done = done.into_inner().unwrap();
        assert_eq!(done.len() as u64, 8 * EACH);
        // Each thread's own in the order it asked for them.
        for who in 0..8 {
            let own: Vec<u64> = done.iter().copied().filter(|j| j / EACH == who).collect();
            assert!(own.windows(2).all(|w| w[1] == w[0] + 1) && own.len() as u64 == EACH);
        }
        assert!(largest.into_inner() > 1, "nothing was ever done together");
        assert!(groups.into_inner() < 8 * EACH && !queue.poisoned());
        assert!(!queue.line.lock().unwrap().busy);
    }

    /// Jobs put in one order by one thread and waited for in another by others,
    /// as a server's binary log has it, beside jobs that are waited for at once.
    #[test]
    fn a_job_put_now_and_waited_for_later_is_done_in_its_place() {
        const ROUNDS: u64 = 400;
        const FEW: u64 = 6;
        let queue: Queue<u64, u64> = Queue::default();
        let (done, own) = (Mutex::new(Vec::new()), AtomicU64::new(0));
        let work = |jobs: Vec<u64>, answers: &mut Answers<u64>| {
            done.lock().unwrap().extend(&jobs);
            // The last first, and some long before the others.
            for (i, j) in jobs.iter().enumerate().rev() {
                answers.give(i, j + 1);
                if j % 97 == 0 {
                    thread::sleep(Duration::from_micros(30));
                }
            }
        };
        let stop = AtomicBool::new(false);
        thread::scope(|s| {
            let beside = s.spawn(|| {
                let seat = Arc::default();
                while !stop.load(Ordering::Relaxed) {
                    let job = 1 << 40 | own.fetch_add(1, Ordering::Relaxed);
                    assert_eq!(queue.run(&seat, job, 1, work), job + 1);
                }
            });
            for round in 0..ROUNDS {
                let seats: Vec<Arc<Seat<u64>>> = (0..FEW).map(|_| Arc::default()).collect();
                for (i, seat) in seats.iter().enumerate() {
                    queue.put(seat, round * FEW + i as u64, 1);
                }
                thread::scope(|s| {
                    for (i, seat) in seats.iter().enumerate().rev() {
                        let queue = &queue;
                        s.spawn(move || {
                            let job = round * FEW + i as u64;
                            assert_eq!(queue.finish(seat, work), job + 1);
                        });
                    }
                });
            }
            stop.store(true, Ordering::Relaxed);
            beside.join().unwrap();
        });
        let done = done.into_inner().unwrap();
        let put: Vec<u64> = done.iter().copied().filter(|j| *j < 1 << 40).collect();
        assert!(put.iter().copied().eq(0..ROUNDS * FEW), "in the order they were put");
        assert_eq!(done.len() as u64, ROUNDS * FEW + own.into_inner());
        assert!(!queue.line.lock().unwrap().busy);
    }
}
