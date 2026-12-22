//! Power events a test plays by hand.

use std::sync::{Arc, Mutex};

use super::lock;
use crate::{Power, PowerEvent, PowerListener, Result};

#[derive(Default)]
pub struct FakePower {
    listeners: Mutex<Vec<Arc<PowerListener>>>,
    idle_seconds: Mutex<u64>,
    idle_reads: Mutex<usize>,
}

impl FakePower {
    pub fn emit(&self, event: PowerEvent) {
        // Called outside the lock, so a listener may subscribe
        let listeners = lock(&self.listeners).clone();
        for listener in listeners {
            listener(event);
        }
    }

    pub fn set_idle_seconds(&self, seconds: u64) {
        *lock(&self.idle_seconds) = seconds;
    }

    pub fn subscriptions(&self) -> usize {
        lock(&self.listeners).len()
    }

    pub fn idle_reads(&self) -> usize {
        *lock(&self.idle_reads)
    }
}

impl Power for FakePower {
    fn subscribe(&self, listener: PowerListener) -> Result<()> {
        lock(&self.listeners).push(Arc::new(listener));
        Ok(())
    }

    fn idle_seconds(&self) -> Result<u64> {
        *lock(&self.idle_reads) += 1;
        Ok(*lock(&self.idle_seconds))
    }
}
