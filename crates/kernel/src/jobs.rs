//! The Io and Cpu pools (ARCHITECTURE §7.2, §10). A job ends with exactly one completion or is cancelled (I9).
//!
//! Latest wins: a job with a key replaces the one before it. The older one is skipped when it still waits; when it
//! runs, its cancel token is set and its completion is thrown away on arrival, because its ticket is no longer the
//! current one of the key.

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use vd_contracts::{CancelToken, DocumentEngine, Origin};
use vd_platform::{LogLevel, Platform};

use crate::command::CommandRequest;
use crate::inbox::{Inbox, Mail};
use crate::sync::lock;

/// Threads of the Io pool: a few, because they mostly wait for the disk and the engine process.
const IO_THREADS: usize = 4;
/// Threads of the Cpu pool: search and sheet work, next to the UI thread and the engine process.
const CPU_THREADS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pool {
    /// File reads, engine requests, settings writes.
    Io,
    /// Index building, ranking, filtering, band shaping.
    Cpu,
}

/// What a job is about, for example `render/3/12`: at most one job per key counts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct JobKey(pub String);

/// How far a job is, as far as it says so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Default)]
pub struct ProgressCell {
    done: AtomicU64,
    total: AtomicU64,
}

impl ProgressCell {
    pub fn set(&self, progress: Progress) {
        self.total.store(progress.total, Ordering::SeqCst);
        self.done.store(progress.done, Ordering::SeqCst);
    }

    fn get(&self) -> Progress {
        Progress { done: self.done.load(Ordering::SeqCst), total: self.total.load(Ordering::SeqCst) }
    }
}

/// What a job may use; its inputs were copied when it was requested, the store is out of reach.
pub struct JobEnv<'a> {
    pub platform: &'a Platform,
    pub engine: &'a dyn DocumentEngine,
    pub cancel: &'a CancelToken,
    pub progress: &'a ProgressCell,
}

type Run = Box<dyn FnOnce(&JobEnv<'_>) -> CommandRequest + Send>;

pub struct JobSpec {
    pub pool: Pool,
    pub key: Option<JobKey>,
    /// For the log: no content.
    pub name: &'static str,
    /// Returns the completion command, also when the work failed.
    pub run: Run,
}

pub(crate) enum JobOp {
    Start(JobSpec),
    Cancel(JobKey),
}

/// Tells one run of a key from the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JobTicket {
    id: u64,
    key: Option<JobKey>,
}

/// A job that is neither cancelled nor accepted yet.
struct Live {
    cancel: CancelToken,
    progress: Arc<ProgressCell>,
}

struct Queued {
    ticket: JobTicket,
    name: &'static str,
    cancel: CancelToken,
    progress: Arc<ProgressCell>,
    run: Run,
}

enum Task {
    Job(Queued),
    /// Run what waits in the effect queue.
    Effects,
}

#[derive(Default)]
struct Table {
    io: VecDeque<Task>,
    cpu: VecDeque<Task>,
    live: HashMap<u64, Live>,
    /// The current job of each key.
    current: HashMap<JobKey, u64>,
    last_id: u64,
    /// Tasks that wait or run, cancelled ones included.
    pending: usize,
    closed: bool,
}

impl Table {
    fn queue(&mut self, pool: Pool) -> &mut VecDeque<Task> {
        match pool {
            // Separate queues: long index work must not hold up a page
            Pool::Io => &mut self.io,
            Pool::Cpu => &mut self.cpu,
        }
    }

    fn cancel(&mut self, key: &JobKey) {
        // Forgetting the key is what drops a completion that is already on its way
        if let Some(live) = self.current.remove(key).and_then(|id| self.live.remove(&id)) {
            live.cancel.cancel();
        }
    }

    fn start(&mut self, spec: JobSpec) {
        // Latest wins
        if let Some(key) = &spec.key {
            self.cancel(key);
        }
        self.last_id += 1;
        let ticket = JobTicket { id: self.last_id, key: spec.key };
        if let Some(key) = &ticket.key {
            self.current.insert(key.clone(), ticket.id);
        }
        // The table keeps the token and the progress; the queue keeps the work
        let (cancel, progress) = (CancelToken::default(), Arc::new(ProgressCell::default()));
        self.live.insert(ticket.id, Live { cancel: cancel.clone(), progress: progress.clone() });
        self.pending += 1;
        self.queue(spec.pool).push_back(Task::Job(Queued { ticket, name: spec.name, cancel, progress, run: spec.run }));
    }

    /// Ends a job; `false` when it was cancelled or replaced before.
    fn finish(&mut self, ticket: &JobTicket) -> bool {
        let was_live = self.live.remove(&ticket.id).is_some();
        // Only a live job is still the current one of its key
        if let (true, Some(key)) = (was_live, &ticket.key) {
            self.current.remove(key);
        }
        was_live
    }
}

pub(crate) struct Services {
    pub platform: Platform,
    pub engine: Arc<dyn DocumentEngine>,
    pub effects: crate::effects::EffectQueue,
    pub inbox: Inbox,
}

struct Shared {
    table: Mutex<Table>,
    work: Condvar,
    services: Arc<Services>,
}

pub(crate) struct Jobs(Arc<Shared>);

impl Jobs {
    pub(crate) fn new(services: Arc<Services>) -> std::io::Result<Self> {
        let jobs = Self(Arc::new(Shared { table: Mutex::default(), work: Condvar::new(), services }));
        // Named threads show up in a profiler and in a crash report
        for (pool, count, name) in [(Pool::Io, IO_THREADS, "vd-io"), (Pool::Cpu, CPU_THREADS, "vd-cpu")] {
            for _ in 0..count {
                // A failed spawn drops `jobs`, which ends the threads that did start
                let shared = jobs.0.clone();
                thread::Builder::new().name(name.to_owned()).spawn(move || work(&shared, pool))?;
            }
        }
        Ok(jobs)
    }

    /// Applies the requests of one command at once, so of several jobs with one key only the last ever starts.
    pub(crate) fn apply(&self, ops: Vec<JobOp>) {
        // Most commands ask for no job; they need no lock
        if ops.is_empty() {
            return;
        }
        let mut table = lock(&self.0.table);
        for op in ops {
            match op {
                JobOp::Start(spec) => table.start(spec),
                JobOp::Cancel(key) => table.cancel(&key),
            }
        }
        // Both pools share one condition, so everyone looks for work
        self.0.work.notify_all();
    }

    pub(crate) fn run_effects(&self) {
        let mut table = lock(&self.0.table);
        // Counted like a job, so the kernel is not settled before the write is done
        table.pending += 1;
        table.io.push_back(Task::Effects);
        self.0.work.notify_all();
    }

    /// Whether a completion still counts; asked once, when it is about to run.
    pub(crate) fn accept(&self, ticket: &JobTicket) -> bool {
        lock(&self.0.table).finish(ticket)
    }

    pub(crate) fn progress(&self, key: &JobKey) -> Option<Progress> {
        let table = lock(&self.0.table);
        table.current.get(key).and_then(|id| table.live.get(id)).map(|live| live.progress.get())
    }

    pub(crate) fn is_idle(&self) -> bool {
        lock(&self.0.table).pending == 0
    }
}

impl Drop for Jobs {
    /// Cancels everything and lets the threads end on their own: the app must not wait for a slow disk to quit.
    fn drop(&mut self) {
        let mut table = lock(&self.0.table);
        // Closed first: a waiting thread that wakes up finds nothing to start
        table.closed = true;
        // Forgotten and cancelled: a completion that still comes reaches nobody
        table.current.clear();
        for (_, live) in table.live.drain() {
            live.cancel.cancel();
        }
        self.0.work.notify_all();
    }
}

/// The loop of one pool thread.
fn work(shared: &Shared, pool: Pool) {
    while let Some(task) = next_task(shared, pool) {
        match task {
            // The table is unlocked here: other threads go on taking work
            Task::Job(job) => run_job(shared, job),
            Task::Effects => shared.services.effects.drain(&shared.services.platform),
        }
        // After the completion was posted, so "nothing pending" and "inbox empty" together mean settled
        lock(&shared.table).pending -= 1;
        shared.services.inbox.wake();
    }
}

/// Waits for a task; `None` when the kernel is gone.
fn next_task(shared: &Shared, pool: Pool) -> Option<Task> {
    let mut table = lock(&shared.table);
    loop {
        // Closing wins over waiting work: its results would reach nobody
        if table.closed {
            return None;
        }
        if let Some(task) = table.queue(pool).pop_front() {
            return Some(task);
        }
        // Woken by any change, so the queue is looked at again
        table = shared.work.wait(table).unwrap_or_else(PoisonError::into_inner);
    }
}

fn run_job(shared: &Shared, job: Queued) {
    // Replaced or cancelled while it waited: it never starts
    if job.cancel.is_cancelled() {
        return;
    }
    let services = &shared.services;
    let engine = &*services.engine;
    let env = JobEnv { platform: &services.platform, engine, cancel: &job.cancel, progress: &job.progress };
    // A panicking job must not take a pool thread, and with it the whole app, down
    let run = job.run;
    if let Ok(request) = catch_unwind(AssertUnwindSafe(|| run(&env))) {
        services.inbox.deliver(Mail { request, origin: Origin::Job, ticket: Some(job.ticket) });
        return;
    }
    // No completion exists, so the job ends as a cancelled one; the panic text may hold content and is not logged
    lock(&shared.table).finish(&job.ticket);
    services.platform.log.write(LogLevel::Error, &format!("job {} panicked", job.name));
}
