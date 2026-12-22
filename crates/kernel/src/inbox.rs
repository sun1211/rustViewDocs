//! The one door for other threads: platform events, job completions and the control channel post commands here, and
//! the UI thread runs them (ARCHITECTURE §8, §10).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use vd_contracts::Origin;

use crate::command::CommandRequest;
use crate::jobs::JobTicket;
use crate::sync::lock;

pub(crate) struct Mail {
    pub request: CommandRequest,
    pub origin: Origin,
    /// Set on a job's completion: it counts only while the job is still the current one of its key.
    pub ticket: Option<JobTicket>,
}

/// Cheap to clone and to hand to any thread.
#[derive(Clone)]
pub struct Inbox {
    mail: Arc<Mutex<VecDeque<Mail>>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Inbox {
    pub(crate) fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { mail: Arc::default(), wake }
    }

    /// Queues a command and wakes the app.
    pub fn post(&self, request: CommandRequest, origin: Origin) {
        self.deliver(Mail { request, origin, ticket: None });
    }

    pub(crate) fn deliver(&self, mail: Mail) {
        lock(&self.mail).push_back(mail);
        // Outside the lock: the callback may look at the kernel
        self.wake();
    }

    pub(crate) fn wake(&self) {
        (self.wake)();
    }

    pub(crate) fn take(&self) -> VecDeque<Mail> {
        std::mem::take(&mut *lock(&self.mail))
    }

    pub(crate) fn is_empty(&self) -> bool {
        lock(&self.mail).is_empty()
    }
}
