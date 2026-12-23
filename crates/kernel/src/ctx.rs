//! What a running command sees: the draft of the state and a record of what it asks for.

use std::time::Duration;

use vd_contracts::{DocId, Origin};

use crate::command::CommandRequest;
use crate::effects::Effect;
use crate::error::CommandError;
use crate::install::{Event, EventBox};
use crate::jobs::{JobKey, JobOp, JobSpec};
use crate::scheduler::TimerOp;
use crate::store::{Slice, State};

/// Everything here is dropped when the command fails, and carried out after the commit when it succeeds.
#[derive(Default)]
pub(crate) struct Requests {
    pub events: Vec<EventBox>,
    pub effects: Vec<Effect>,
    pub jobs: Vec<JobOp>,
    pub timers: Vec<TimerOp>,
    pub follow_ups: Vec<CommandRequest>,
}

/// No platform, engine or clock is reachable from here, so a command cannot do I/O (I6).
pub struct Ctx<'a> {
    pub(crate) state: &'a mut State,
    pub(crate) feature: &'static str,
    pub(crate) origin: Origin,
    pub(crate) requests: Requests,
}

impl Ctx<'_> {
    #[must_use]
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// Reads an app slice, also a shared one of another feature.
    pub fn slice<T: Slice>(&self) -> Result<&T, CommandError> {
        self.state.app.require()
    }

    /// Writes an app slice of the command's own feature.
    pub fn slice_mut<T: Slice>(&mut self) -> Result<&mut T, CommandError> {
        self.state.app.get_mut(self.feature)
    }

    /// Opens a document with a fresh copy of every document slice.
    pub fn create_document(&mut self) -> DocId {
        self.state.create_document()
    }

    /// Drops a document with its slices; `false` when it was closed already.
    pub fn close_document(&mut self, id: DocId) -> bool {
        self.state.close_document(id)
    }

    /// Reads a slice of a document; `Failed` with "not found" when the document is closed.
    pub fn document<T: Slice>(&self, id: DocId) -> Result<&T, CommandError> {
        self.state.document(id)
    }

    /// Writes a document slice of the command's own feature.
    pub fn document_mut<T: Slice>(&mut self, id: DocId) -> Result<&mut T, CommandError> {
        self.state.document_mut(id, self.feature)
    }

    pub fn emit<E: Event>(&mut self, event: E) {
        self.requests.events.push(Box::new(event));
    }

    pub fn effect(&mut self, effect: Effect) {
        self.requests.effects.push(effect);
    }

    /// Starts a job; one with the same key that has not ended is cancelled (latest wins).
    pub fn start_job(&mut self, job: JobSpec) {
        self.requests.jobs.push(JobOp::Start(job));
    }

    /// Cancels the job with this key; its completion will not arrive.
    pub fn cancel_job(&mut self, key: &JobKey) {
        self.requests.jobs.push(JobOp::Cancel(key.clone()));
    }

    /// Runs a command after `delay`; a timer with the same key is replaced.
    pub fn schedule(&mut self, key: &str, delay: Duration, request: CommandRequest) {
        self.requests.timers.push(TimerOp::Set { key: key.to_owned(), delay, request });
    }

    pub fn cancel_timer(&mut self, key: &str) {
        self.requests.timers.push(TimerOp::Cancel(key.to_owned()));
    }

    /// Stops the clock of a timer; it keeps the time it has left.
    pub fn pause_timer(&mut self, key: &str) {
        self.requests.timers.push(TimerOp::Pause(key.to_owned()));
    }

    /// Lets a paused timer go on with the time it had left.
    pub fn resume_timer(&mut self, key: &str) {
        self.requests.timers.push(TimerOp::Resume(key.to_owned()));
    }

    /// Runs another command after this one is committed.
    pub fn enqueue(&mut self, request: CommandRequest) {
        self.requests.follow_ups.push(request);
    }
}
