//! A queue whose jobs are done in groups. Whoever finds nobody at work leads:
//! it takes what has queued up, does all of it at once, and answers everybody.
//! Those who come meanwhile are the next group, and the first of them leads it.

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
    Empty,
    Waits,
    /// It is first in the queue, and nobody is at work.
    Leads,
    Done(R),
}

impl<R> Default for Seat<R> {
    fn default() -> Seat<R> {
        Seat { state: Mutex::new(State::Empty), wake: Condvar::new() }
    }
}

impl<R> Seat<R> {
    fn set(&self, state: State<R>) {
        *self.state.lock().unwrap() = state;
        self.wake.notify_one();
    }

    /// Wait for an answer, or for none: then it is to lead.
    fn wait(&self) -> Option<R> {
        let mut state = self.state.lock().unwrap();
        loop {
            match std::mem::replace(&mut *state, State::Empty) {
                State::Done(answer) => return Some(answer),
                State::Leads => return None,
                State::Waits => *state = State::Waits,
                State::Empty => unreachable!("a seat nobody waits in"),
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

impl<J, R> Queue<J, R> {
    /// Have a job done, by this thread or another. `work` does a group's, in
    /// the queue's order, and answers each of them in the same. It is not to
    /// panic: those behind would wait for ever. A job as large as `usize` holds
    /// is a group of its own.
    pub fn run(
        &self,
        seat: &Arc<Seat<R>>,
        job: J,
        size: impl FnOnce(&J) -> usize,
        work: impl FnOnce(Vec<J>) -> Vec<R>,
    ) -> R {
        let size = size(&job);
        let mut line = self.line.lock().unwrap();
        line.jobs.push_back((job, size, seat.clone()));
        if line.busy {
            // Before anybody can find it in the queue.
            *seat.state.lock().unwrap() = State::Waits;
            drop(line);
            if let Some(answer) = seat.wait() {
                return answer;
            }
            line = self.line.lock().unwrap();
        }
        line.busy = true;
        let (jobs, seats) = line.group();
        drop(line);
        debug_assert!(Arc::ptr_eq(&seats[0], seat), "whoever leads is the first");
        let answers = work(jobs);
        assert_eq!(answers.len(), seats.len());
        // The next group first: it can start while the answers go round. Not
        // under the lock, which whoever is woken wants at once.
        let mut line = self.line.lock().unwrap();
        let next = line.jobs.front().map(|(_, _, seat)| seat.clone());
        line.busy = next.is_some();
        drop(line);
        if let Some(next) = next {
            next.set(State::Leads);
        }
        let mut answers = answers.into_iter();
        let own = answers.next().unwrap();
        for (seat, answer) in seats[1..].iter().zip(answers) {
            seat.set(State::Done(answer));
        }
        own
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
                        let answer = queue.run(
                            &seat,
                            job,
                            |_| 1,
                            |jobs| {
                                assert!(!at_work.swap(true, Ordering::SeqCst), "two at once");
                                groups.fetch_add(1, Ordering::Relaxed);
                                largest.fetch_max(jobs.len() as u64, Ordering::Relaxed);
                                if jobs[0] % 50 == 0 {
                                    thread::sleep(Duration::from_micros(50));
                                }
                                done.lock().unwrap().extend(&jobs);
                                at_work.store(false, Ordering::SeqCst);
                                jobs.into_iter().map(|j| j * 2 + 1).collect()
                            },
                        );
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
}
