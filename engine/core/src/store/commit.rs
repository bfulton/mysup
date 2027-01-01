//! The commits. Whoever leads the queue makes them here, a group at a time.
//!
//! supdb is told when to sync, and most of a group's jobs wait for that. One does
//! not: the word to commit a transaction that was prepared, where the server has
//! it in a log of its own that is on the device. It is answered as soon as others
//! can see what it did. If the store then fails before the next sync, the
//! transaction's record is there again, and whoever opens the store anew makes the
//! commit once more before anybody reads.
//!
//! What is written can be read before it is synced. If the sync fails and the
//! commit cannot be made in another way, somebody may have read what never was. So
//! from then on every transaction that began before is refused, unless it was
//! prepared.

use super::alter::{Build, Fed, Records};
use super::log::{Word, Writing};
use super::*;

pub(super) enum Write {
    Put(Vec<u8>, Vec<u8>),
    /// The same of a value whose last eight bytes are to be the number of the
    /// commit it is made in.
    PutNumbered(Vec<u8>, Vec<u8>),
    Delete(Vec<u8>),
}

impl Write {
    pub fn size(&self) -> usize {
        match self {
            Write::Put(_, value) | Write::PutNumbered(_, value) => value.len() + 64,
            Write::Delete(_) => 64,
        }
    }
}

pub(super) enum Job {
    Commit(Box<Work>),
    /// Written down, to be committed when somebody says so.
    Prepare {
        slot: u32,
        sequence: u64,
        name: Vec<u8>,
        own: bool,
        /// What its commit will take of the disk.
        room: u64,
        work: Box<Work>,
    },
    /// The word on one that was prepared: to commit it, or to forget it. `sync`
    /// where nobody but the store will know of it.
    Decide {
        record: Record,
        work: Box<Work>,
        commit: bool,
        sync: bool,
    },
    /// An event group for the server's log, by itself, or a file of that begins.
    Log(Box<Entry>),
    /// What nobody sees but the store. On the device when it is answered if it is to
    /// `sync`. `since` is of the pieces it names (`log::Loose`).
    Aside {
        writes: Vec<Write>,
        sync: bool,
        since: Option<u64>,
    },
    Write(Vec<Write>),
    /// The same of what must not fail for want of room. By itself, so that no
    /// other job takes the room it is given.
    Must(Vec<Write>),
    /// A step in making new indexes of a table.
    Build(Arc<Build>, Step),
    /// Nothing but a place in the line: when it is answered, all before it is
    /// done, and on the device if it is to `sync`.
    Reach {
        sync: bool,
    },
    /// What is in supdb's memory on its way to the files. What comes of it the next
    /// commit hears.
    Flush,
    /// Everything written out and merged.
    Settle,
    Close,
}

pub(super) enum Step {
    /// The indexes are among the dropped ones, and from here on every commit feeds
    /// them.
    Begin(Vec<Write>),
    /// Runs of rows that were read since.
    Runs(Records),
    /// They are the table's.
    Enter(Vec<Write>),
    /// Nothing comes of it.
    End,
}

impl Job {
    pub fn size(&self) -> usize {
        match self {
            Job::Commit(work) | Job::Prepare { work, .. } | Job::Decide { work, .. } => {
                work.buffer.size() + work.log.as_ref().map_or(0, |entry| entry.size())
            }
            Job::Log(entry) => entry.size(),
            Job::Aside { writes, .. } => writes.iter().map(Write::size).sum(),
            Job::Write(writes) | Job::Build(_, Step::Begin(writes) | Step::Enter(writes)) => {
                writes.len() * 64
            }
            Job::Build(_, Step::Runs(runs)) => runs.size(),
            Job::Build(_, Step::End) => 0,
            Job::Reach { .. } => 0,
            // Not in one group with commits, which would wait for it.
            Job::Must(_) | Job::Flush | Job::Settle | Job::Close => usize::MAX,
        }
    }

    /// Whether others see a difference when it is done.
    fn shows(&self) -> bool {
        match self {
            Job::Commit(_) | Job::Write(_) | Job::Must(_) | Job::Build(_, Step::Enter(_)) => true,
            Job::Decide { commit, .. } => *commit,
            _ => false,
        }
    }

    fn writes(&self) -> bool {
        let unseen = matches!(
            self,
            Job::Prepare { .. }
                | Job::Decide { .. }
                | Job::Build(..)
                | Job::Log(_)
                | Job::Aside { .. }
        );
        self.shows() || unseen
    }

    /// What it writes to the server's log.
    fn entry(&self) -> Option<&Entry> {
        match self {
            Job::Commit(work) | Job::Decide { work, commit: true, .. } => work.log.as_deref(),
            Job::Log(entry) => Some(entry),
            _ => None,
        }
    }

    /// Whether its answer says that it is on the device.
    fn syncs(&self) -> bool {
        match self {
            Job::Decide { sync, .. } | Job::Reach { sync } | Job::Aside { sync, .. } => *sync,
            // Lost, they are lost with the build.
            Job::Build(_, Step::Runs(_)) => false,
            _ => true,
        }
    }

    /// What had been undone (`Store::undone`) when what the job relies on was written,
    /// which is not on the device yet.
    fn relies(&self) -> Option<u64> {
        match self {
            Job::Aside { since, .. } => *since,
            _ => self.entry().and_then(|entry| entry.since),
        }
    }

    /// Whether somebody was told that it would be done.
    fn decides(&self) -> bool {
        let given = |entry: &Entry| matches!(entry.word, Word::Given(_));
        matches!(self, Job::Decide { .. }) || self.entry().is_some_and(given)
    }

    /// Whether what is kept of the disk is for it, too.
    fn least(&self) -> bool {
        let done = |entry: &Entry| matches!(entry.word, Word::Done);
        self.decides() || matches!(self, Job::Must(_)) || self.entry().is_some_and(done)
    }

    /// The room that it takes, of one that somebody was told of.
    fn room(&self) -> u64 {
        match self {
            Job::Decide { record, commit: true, .. } => record.room,
            Job::Commit(work) if self.decides() => work.buffer.to_write() + self.size() as u64,
            _ => 0,
        }
    }

    /// What was lost for good when its transaction began.
    fn began(&self) -> Option<u64> {
        match self {
            Job::Commit(work) | Job::Prepare { work, .. } => Some(work.began),
            _ => None,
        }
    }

    /// Why the indexes it is about are given up.
    fn spoiled(&self) -> Option<String> {
        match self {
            Job::Build(build, _) => build.spoiled(),
            _ => None,
        }
    }

    fn into_work(self) -> Option<Box<Work>> {
        match self {
            Job::Commit(work) | Job::Prepare { work, .. } | Job::Decide { work, .. } => Some(work),
            _ => None,
        }
    }
}

pub struct Answer {
    /// The commit's number.
    pub number: Res<u64>,
    /// A transaction's work, for its room.
    pub work: Option<Box<Work>>,
    /// Of one that was prepared: in how many parts it lies there.
    pub(super) parts: u32,
    /// Jobs that were in the group.
    pub(super) group: usize,
}

/// A word that was answered and may be lost if the store fails.
struct Owed {
    record: Record,
    commit: bool,
}

pub(super) struct Writer {
    /// None once closed.
    pub db: Option<Db>,
    /// The number of the last group.
    pub group: u64,
    /// And of the last one that was committed.
    made: u64,
    log: Writing,
    owed: Vec<Owed>,
    /// Indexes that are being made.
    builds: Vec<Fed>,
    run: Run,
    record: Vec<u8>,
    /// When a failure was logged last.
    said: Option<Instant>,
    pub reserve: Reserve,
}

impl Writer {
    pub fn new(db: Db, last: &Last, reserve: Reserve) -> Writer {
        Writer {
            db: Some(db),
            group: last.group,
            made: last.group,
            log: Writing::new(last.log),
            owed: Vec::new(),
            builds: Vec::new(),
            run: Run::default(),
            record: Vec::new(),
            said: None,
            reserve,
        }
    }

    /// Give up every index that is being made.
    fn spoil(&mut self, why: &str) {
        for fed in self.builds.drain(..) {
            fed.build.spoil(why);
        }
    }

    /// What a group's commits are to the indexes that are being made. Before any of
    /// it is staged: it is told by what the store has now.
    fn feed(&mut self, group: &Group) -> Records {
        let mut records = Records::default();
        let db = self.db.as_ref().unwrap();
        self.builds.retain_mut(|fed| {
            let table = fed.build.table();
            for job in group.left() {
                let (Job::Commit(work) | Job::Decide { work, commit: true, .. }) = job else {
                    continue;
                };
                if !work.tables.iter().any(|t| t.primary().id == table) {
                    continue;
                }
                // What it has put into the records so far does no harm: nobody will
                // read the index.
                if let Err(why) = fed.feed(db, &work.buffer, &mut records) {
                    fed.build.spoil(&why);
                    return false;
                }
            }
            true
        });
        records
    }

    /// Every word that was answered is on the device.
    fn paid(&mut self) {
        for owed in self.owed.drain(..) {
            self.reserve.keep(owed.record.room);
        }
    }
}

/// What a group does to the counts of one table.
struct Tally {
    table: Arc<Table>,
    by: i64,
    value: Vec<u8>,
    next: u64,
}

/// The rows more that a group's jobs leave in each table.
fn moved<'a>(jobs: impl Iterator<Item = &'a Job>) -> Vec<(Arc<Table>, i64)> {
    let mut all: Vec<(Arc<Table>, i64)> = Vec::new();
    for job in jobs {
        let (work, commits) = match job {
            Job::Commit(work) => (work, true),
            // Its rows are not there yet, but the AUTO_INCREMENT values in them
            // are given.
            Job::Prepare { work, .. } => (work, false),
            Job::Decide { work, commit, .. } => (work, *commit),
            _ => continue,
        };
        for table in &work.tables {
            let by = if commits { work.buffer.moved(table.primary().id) } else { 0 };
            match all.iter_mut().find(|t| t.0.primary().id == table.primary().id) {
                Some(one) => one.1 += by,
                None => all.push((table.clone(), by)),
            }
        }
    }
    all
}

/// The counts to write with a group's rows.
fn tallies<'a>(jobs: impl Iterator<Item = &'a Job>) -> Vec<Tally> {
    let tally = |(table, by): (Arc<Table>, i64)| {
        let (value, next) = table.tally(by)?;
        Some(Tally { table, by, value, next })
    };
    moved(jobs).into_iter().filter_map(tally).collect()
}

pub(super) fn stage(number: u64, db: &mut Db, writes: &[Write]) {
    for write in writes {
        match write {
            Write::Put(key, value) => db.put(key, value),
            Write::PutNumbered(key, value) => {
                let head = &value[..value.len() - 8];
                db.put(key, &[head, &number.to_le_bytes()].concat());
            }
            Write::Delete(key) => db.delete(key),
        }
    }
}

/// Write a run anew as one record, where that is worth it. A run that cannot
/// be read stays as it is, for its readers to say so.
pub(super) fn fold(
    db: &mut Db,
    run: &mut Run,
    record: &mut Vec<u8>,
    key: &[u8],
    width: usize,
) -> bool {
    run.begin(width);
    let mut good = true;
    if db.read_all(key, |r| good &= run.push(r)).is_err() || !good || !run.wants_fold() {
        return false;
    }
    run.finish();
    if run.folded(record) {
        db.put(key, record);
    } else {
        db.delete(key);
    }
    true
}

/// A group that is being done: each job until it has its answer.
struct Group<'a> {
    jobs: Vec<Option<Job>>,
    parts: Vec<u32>,
    answers: &'a mut Answers<Answer>,
    /// Others could see what those that are left had done, and it is gone.
    seen_and_lost: bool,
}

impl<'a> Group<'a> {
    fn new(jobs: Vec<Job>, answers: &'a mut Answers<Answer>) -> Group<'a> {
        let parts = vec![0; jobs.len()];
        let jobs = jobs.into_iter().map(Some).collect();
        Group { jobs, parts, answers, seen_and_lost: false }
    }

    fn left(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().flatten()
    }

    fn any(&self, which: fn(&Job) -> bool) -> bool {
        self.left().any(which)
    }

    /// Answer each job as `which` says, if it does.
    fn answer_each(&mut self, mut which: impl FnMut(&Job) -> Option<Res<u64>>) {
        let group = self.jobs.len();
        for (i, slot) in self.jobs.iter_mut().enumerate() {
            let Some(number) = slot.as_ref().and_then(&mut which) else {
                continue;
            };
            let work = slot.take().and_then(Job::into_work);
            self.answers.give(i, Answer { number, work, parts: self.parts[i], group });
        }
    }

    /// Answer those `which` says, and let `also` see them.
    fn answer(
        &mut self,
        number: &Res<u64>,
        which: impl Fn(&Job) -> bool,
        mut also: impl FnMut(&Job),
    ) {
        let group = self.jobs.len();
        for (i, job) in self.jobs.iter_mut().enumerate() {
            if let Some(job) = job.take_if(|job| which(job)) {
                also(&job);
                let (number, parts) = (number.clone(), self.parts[i]);
                self.answers.give(i, Answer { number, work: job.into_work(), parts, group });
            }
        }
    }
}

const LOST: &str = "the store failed after this transaction had begun, and what it may have \
                    read was lost";

const ROOM: &str = "the disk has no room for the transaction's changes once more, and so its \
                    commit cannot be promised";

/// Why the store could not be opened again just now.
struct Failed {
    /// Whether it is worth another try.
    passes: bool,
    why: String,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed { passes: false, why }
    }
}

impl Store {
    /// Do a group's jobs. In one thread at a time.
    pub(super) fn lead(&self, jobs: Vec<Job>, answers: &mut Answers<Answer>) {
        let mut writer = self.writer.lock().unwrap();
        let writer = &mut *writer;
        let mut group = Group::new(jobs, answers);
        if group.any(|job| matches!(job, Job::Flush | Job::Settle | Job::Close)) {
            let done = self.rest(writer, group.jobs[0].as_ref().unwrap());
            let done = done.map(|()| self.committed());
            group.answer(&done, |_| true, |_| {});
            return;
        }
        let refills = group.any(|job| matches!(job, Job::Write(_) | Job::Must(_)));
        let gave = self.write_group(writer, group);
        if refills || gave || !writer.reserve.is_whole() {
            writer.reserve.fill();
        }
        self.log.roomy.store(writer.reserve.is_whole(), Ordering::Relaxed);
    }

    /// Make a group's commit, and answer everybody. Whether room was taken from
    /// the reserve for it.
    fn write_group(&self, writer: &mut Writer, mut group: Group) -> bool {
        let lost = self.lost.load(Ordering::Relaxed);
        let before = |job: &Job| job.began().is_some_and(|began| began != lost);
        self.lose(writer, &mut group, before);
        group.answer_each(|job| match job {
            Job::Prepare { room, .. } if !writer.reserve.promise(*room) => Some(Err(ROOM.into())),
            _ => None,
        });
        let unpromised = |writer: &mut Writer, job: &Job| {
            if let Job::Prepare { room, .. } = job {
                writer.reserve.keep(*room);
            }
        };
        group.answer_each(|job| match job {
            Job::Build(build, Step::End) => {
                writer.builds.retain(|fed| !Arc::ptr_eq(&fed.build, build));
                Some(Ok(0))
            }
            _ => None,
        });
        let (mut tries, mut gave) = (0, false);
        let mut until = None;
        loop {
            group.answer_each(|job| job.spoiled().map(Err));
            // Each time, as the last try may have ended with that.
            let now = self.undone();
            let gone = |job: &Job| job.relies().is_some_and(|since| since != now);
            self.lose(writer, &mut group, gone);
            if group.left().next().is_none() {
                break;
            }
            if writer.db.is_none() {
                group.answer(&Err(CLOSED.to_string()), |_| true, |job| self.unlogged(writer, job));
                break;
            }
            let Err(e) = self.try_group(writer, &mut group) else {
                continue;
            };
            tries += 1;
            group.answers.wake();
            self.say(writer, &format!("a commit failed, try {tries} of {TRIES}: {e}"));
            // Not at the cost of anybody's commit.
            writer.spoil(&format!("a commit failed: {e}"));
            // Not for those who can be told that it failed.
            let needed = group.left().map(Job::room).sum();
            if group.left().all(Job::least) && writer.reserve.give(&e, needed) {
                gave = true;
                continue;
            }
            if tries < TRIES {
                continue;
            }
            let least = group.left().all(Job::least);
            // Those that are left are made yet.
            let refused = |job: &Job| if least { !job.decides() } else { !job.least() };
            if group.seen_and_lost && group.left().any(|job| refused(job) && job.shows()) {
                self.lost.fetch_add(1, Ordering::Relaxed);
            }
            let failed = Err(format!("the commit failed: {e}"));
            let also = |job: &Job| {
                unpromised(writer, job);
                self.unlogged(writer, job);
            };
            group.answer(&failed, refused, also);
            if !least {
                tries = 0;
                continue;
            }
            if !group.any(Job::decides) {
                break;
            }
            // The server has their transactions in its log. If this cannot be done
            // now, the next start is to do it.
            let now = Instant::now();
            if now >= *until.get_or_insert(now + OPENING) {
                let what = format!("a transaction that has to be committed cannot be: {e}");
                self.host.die(&what);
                group.answer(&Err(what), |_| true, |_| {});
                break;
            }
            std::thread::sleep(BREATH);
        }
        gave
    }

    /// Refuse those of whom something is gone. One that somebody was told of cannot be:
    /// the server is to begin again from what there is.
    fn lose(&self, writer: &mut Writer, group: &mut Group, which: impl Fn(&Job) -> bool) {
        if group.left().any(|job| which(job) && job.decides()) {
            self.host.die("a transaction that others may have built on is lost");
        }
        group.answer(&Err(LOST.to_string()), which, |job| self.unlogged(writer, job));
    }

    /// What a job would have written to the log is not to be.
    fn unlogged(&self, writer: &mut Writer, job: &Job) {
        if let Some(entry) = job.entry() {
            writer.log.failed(entry, &self.log);
        }
    }

    /// One commit of supdb's for what is left of the group, and those answered
    /// whom it is enough for. Where it fails, nothing of what is left is there.
    fn try_group(&self, writer: &mut Writer, group: &mut Group) -> supdb::Result<()> {
        #[cfg(test)]
        if let Some(ask) = *self.faults.lock().unwrap() {
            ask(writer.db.as_mut().unwrap());
        }
        let mut number = self.committed.load(Ordering::Relaxed);
        let writes = group.any(Job::writes);
        if writes {
            number += u64::from(group.any(Job::shows));
            let tallies = tallies(group.left());
            let done = self.stage_group(writer, group, number, &tallies);
            let mut synced = false;
            if let Err(e) = done {
                // Of any other kind it is known: nothing of the group is there.
                if e.kind() != ErrorKind::Kept || self.reopen(writer, &e) != Some(writer.group) {
                    return Err(e);
                }
                synced = true;
            }
            writer.made = writer.group;
            writer.log.done(&self.log);
            race!();
            // Before anybody lets a lock go.
            self.committed.store(number, Ordering::Release);
            race!();
            self.groups.fetch_add(1, Ordering::Relaxed);
            let shown = group.left().filter(|job| job.shows()).count();
            self.grouped.fetch_add(shown as u64, Ordering::Relaxed);
            for tally in tallies {
                tally.table.tallied(tally.by, tally.next);
            }
            if synced {
                self.log_reached(writer);
                self.answer_done(writer, group, number, |_| true);
                return Ok(());
            }
        }
        self.answer_done(writer, group, number, |job| !job.syncs());
        race!();
        if group.left().next().is_none() {
            return Ok(());
        }
        group.answers.wake();
        let mut tries = 0;
        while let Err(e) = writer.db.as_mut().unwrap().sync() {
            // It may have been about something else. The group's commit is there
            // and is not to be made again.
            tries += 1;
            if e.kind() != ErrorKind::Kept && tries < TRIES {
                self.say(writer, &format!("a sync failed, try {tries} of {TRIES}: {e}"));
                continue;
            }
            if self.reopen(writer, &e) == Some(writer.group) {
                break;
            }
            for (table, by) in moved(group.left()) {
                table.untallied(by);
            }
            group.seen_and_lost = true;
            return Err(e);
        }
        self.syncs.fetch_add(1, Ordering::Relaxed);
        writer.paid();
        self.log_reached(writer);
        self.answer_done(writer, group, number, |_| true);
        Ok(())
    }

    /// All that is written to the log is on the device.
    fn log_reached(&self, writer: &mut Writer) {
        writer.log.paid();
        if writer.log.tail.is_some_and(|tail| self.log.reached(tail.next)) {
            self.host.log_grew();
        }
    }

    /// Answer jobs that are done.
    fn answer_done(
        &self,
        writer: &mut Writer,
        group: &mut Group,
        number: u64,
        which: impl Fn(&Job) -> bool,
    ) {
        group.answer(&Ok(number), which, |job| match job {
            Job::Decide { record, commit, sync, .. } => {
                if *sync {
                    writer.reserve.keep(record.room);
                } else {
                    writer.owed.push(Owed { record: *record, commit: *commit });
                }
                self.slots.give_back(record.slot);
            }
            Job::Build(build, Step::Begin(_)) => writer.builds.push(Fed::new(build.clone())),
            Job::Build(build, Step::Enter(_)) => {
                writer.builds.retain(|fed| !Arc::ptr_eq(&fed.build, build));
            }
            _ => {}
        });
    }

    fn stage_group(
        &self,
        writer: &mut Writer,
        group: &mut Group,
        number: u64,
        tallies: &[Tally],
    ) -> supdb::Result<()> {
        writer.group += 1;
        let fed = if writer.builds.is_empty() { Records::default() } else { writer.feed(group) };
        let db = writer.db.as_mut().unwrap();
        for (run, record) in fed.iter() {
            db.append(run, record);
        }
        let log = writer.log.stage(db, group.left().filter_map(Job::entry), &self.log);
        db.put(dict::LAST, &Last { number, group: writer.group, log }.encode());
        for tally in tallies {
            db.put(&dict::tally_key(tally.table.primary().id), &tally.value);
        }
        for (job, parts) in group.jobs.iter_mut().zip(&mut group.parts) {
            match job {
                Some(Job::Commit(work)) => work.buffer.stage(number, db),
                Some(Job::Prepare { slot, sequence, name, own, work, .. }) => {
                    *parts = prepared::write(db, *slot, *sequence, name, *own, work);
                }
                Some(Job::Decide { record, work, commit, .. }) => {
                    if *commit {
                        work.buffer.stage(number, db);
                    }
                    record.delete(db);
                }
                Some(
                    Job::Write(writes)
                    | Job::Must(writes)
                    | Job::Aside { writes, .. }
                    | Job::Build(_, Step::Begin(writes) | Step::Enter(writes)),
                ) => stage(number, db, writes),
                Some(Job::Build(build, Step::Runs(runs))) => {
                    // Not there where feeding it has just failed.
                    if let Some(fed) = writer.builds.iter().find(|f| Arc::ptr_eq(&f.build, build)) {
                        if let Err(why) = fed.put(db, &mut writer.run, &mut writer.record, runs) {
                            build.spoil(&why);
                        }
                    }
                }
                Some(Job::Build(_, Step::End)) => {}
                Some(Job::Log(_) | Job::Reach { .. } | Job::Flush | Job::Settle | Job::Close)
                | None => {}
            }
        }
        // After every change of the group: a fold is of the run as it is then.
        let folds = group.left().flat_map(|job| match job {
            Job::Commit(work) | Job::Decide { work, commit: true, .. } => &work.folds[..],
            _ => &[],
        });
        let mut folds: Vec<&(Key, usize)> = folds.collect();
        folds.sort_unstable();
        folds.dedup();
        for (run, width) in folds {
            if fold(db, &mut writer.run, &mut writer.record, run, *width) {
                self.folds.fetch_add(1, Ordering::Relaxed);
            }
        }
        race!();
        db.commit()
    }

    /// Open the store again under the running server. Answers the last group that
    /// is there: whether one in doubt is, only this can tell. And that is on the
    /// device then, with every word that was answered. So where this fails, nobody
    /// may be told anything, and the server must not go on.
    fn reopen(&self, writer: &mut Writer, after: &supdb::Error) -> Option<u64> {
        self.say(writer, &format!("the store is opened again, as it failed: {after}"));
        // Runs that were answered may be gone.
        writer.spoil(&format!("the store failed and was opened again: {after}"));
        // Until this is let go no handle gets a reader.
        let mut readers = self.readers.lock().unwrap();
        readers.take_back();
        self.reopened.fetch_add(1, Ordering::Relaxed);
        drop(writer.db.take());
        // Whatever the store had of them may be lost.
        for table in self.names().tables.values() {
            table.forget_saved();
        }
        let until = Instant::now() + OPENING;
        let opened = loop {
            match self.open_again(writer) {
                Err(Failed { passes: true, .. }) if Instant::now() < until => {}
                other => break other,
            }
            std::thread::sleep(BREATH);
        };
        writer.reserve.fill();
        match opened {
            Ok((there, reader, db)) => {
                if there < writer.made {
                    writer.log.undone();
                }
                writer.made = there;
                readers.template = Some(reader);
                writer.db = Some(db);
                writer.paid();
                Some(there)
            }
            Err(Failed { why, .. }) => {
                self.host.die(&format!("the store failed and cannot be opened again: {why}"));
                None
            }
        }
    }

    /// Take the word to commit a record for one that is not on the device.
    #[cfg(test)]
    pub fn owe(&self, record: Record) {
        let mut writer = self.writer.lock().unwrap();
        writer.reserve.promised(record.room);
        writer.owed.push(Owed { record, commit: true });
    }

    /// The store opened, every word that was answered in it, and all of that on
    /// the device.
    fn open_again(&self, writer: &mut Writer) -> Result<(u64, Reader, Db), Failed> {
        let Writer { reserve, owed, log, made, .. } = writer;
        let needed = owed.iter().filter(|o| o.commit).map(|o| o.record.room).sum();
        let mut failed = |e: supdb::Error| {
            reserve.give(&e, needed);
            let passes = matches!(e.kind(), ErrorKind::Locked | ErrorKind::Io | ErrorKind::Kept);
            Failed { passes, why: text(e) }
        };
        let mut db = Db::open(&self.dir, self.options.clone()).map_err(&mut failed)?;
        let last = last_of(&db)?.ok_or("no commit number".to_string())?;
        // Those that were staged with a group that is not there are not, either.
        log.tail = last.log;
        if last.group < *made {
            let undone = self.undone.fetch_add(1, Ordering::Relaxed) + 1;
            let read = self.log.read_again(&db, undone);
            read.ok_or("the binary log's records are damaged".to_string())?;
            self.purge.log();
        }
        let there = last.group;
        let number = self.committed.load(Ordering::Relaxed) + 1;
        let (mut again, mut shows, mut tables) = (false, false, Vec::new());
        for Owed { record, commit } in owed.iter() {
            let parts: Vec<Vec<u8>> =
                under(&db, &dict::slot_prefix(record.slot))?.into_iter().map(|p| p.1).collect();
            // Of a later one, or none.
            if parts.first().and_then(|p| prepared::sequence_of(p)) != Some(record.sequence) {
                continue;
            }
            if *commit {
                let read = prepared::read(record.slot, &parts);
                let mut read = read.ok_or("a prepared transaction is damaged".to_string())?;
                read.work.buffer.stage(number, &mut db);
                tables.append(&mut read.tables);
                shows = true;
            }
            record.delete(&mut db);
            again = true;
        }
        if again {
            for table in self.names().tables.values() {
                let id = table.primary().id;
                if let Some((value, _)) = table.tally(0).filter(|_| tables.contains(&id)) {
                    db.put(&dict::tally_key(id), &value);
                }
            }
            // The group's number stays, for whoever asks what is there.
            db.put(dict::LAST, &Last { number, ..last }.encode());
            db.commit().map_err(&mut failed)?;
        }
        // What was read came from the kernel's memory perhaps, and not from the
        // device.
        db.sync().map_err(&mut failed)?;
        let reader = db.reader().map_err(&mut failed)?;
        if shows {
            self.committed.store(number, Ordering::Release);
        }
        Ok((there, reader, db))
    }

    /// Log a failure, unless one was logged just now.
    fn say(&self, writer: &mut Writer, message: &str) {
        if writer.said.is_none_or(|said| said.elapsed() >= SAY_EVERY) {
            writer.said = Some(Instant::now());
            self.host.log(Level::Warning, message);
        }
    }

    fn rest(&self, writer: &mut Writer, job: &Job) -> Res<()> {
        if let Job::Close = job {
            // Not supdb's `close`, which is a `flush` first, with all the merging that
            // comes of that (`Store::open`), and waits for it.
            let mut db = writer.db.take().ok_or(CLOSED)?;
            return db.seal().and_then(|()| db.settle()).map_err(text);
        }
        let db = writer.db.as_mut().ok_or(CLOSED)?;
        let mut settle = || {
            if let Job::Flush = job {
                return db.seal();
            }
            db.flush()?;
            db.settle()?;
            // Under `zpages=always` the compact form is built here; under the
            // other two this does nothing.
            db.zpages_settle()
        };
        let Err(e) = settle() else {
            if let Job::Settle = job {
                // On the device, with everything else.
                writer.paid();
            }
            return Ok(());
        };
        if e.kind() == ErrorKind::Kept {
            self.reopen(writer, &e);
        }
        Err(text(e))
    }
}
