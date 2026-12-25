//! The one door for other threads: platform events, job completions and the control channel post commands here, and
//! the UI thread runs them (ARCHITECTURE §8, §10).

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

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
    /// Told with every mail.
    arrived: Arc<Condvar>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Inbox {
    pub(crate) fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self { mail: Arc::default(), arrived: Arc::default(), wake }
    }

    /// Queues a command and wakes the app.
    pub fn post(&self, request: CommandRequest, origin: Origin) {
        self.deliver(Mail { request, origin, ticket: None });
    }

    pub(crate) fn deliver(&self, mail: Mail) {
        lock(&self.mail).push_back(mail);
        self.arrived.notify_all();
        // Outside the lock: the callback may look at the kernel
        self.wake();
    }

    pub(crate) fn wake(&self) {
        (self.wake)();
    }

    pub(crate) fn take(&self) -> VecDeque<Mail> {
        std::mem::take(&mut *lock(&self.mail))
    }

    /// Whether there is mail, at the latest after `limit`.
    pub(crate) fn wait(&self, limit: Duration) -> bool {
        let mail = lock(&self.mail);
        // A panic in another thread leaves the queue whole
        let waited = self.arrived.wait_timeout_while(mail, limit, |mail| mail.is_empty());
        let (mail, _) = waited.unwrap_or_else(std::sync::PoisonError::into_inner);
        !mail.is_empty()
    }

    pub(crate) fn is_empty(&self) -> bool {
        lock(&self.mail).is_empty()
    }
}
