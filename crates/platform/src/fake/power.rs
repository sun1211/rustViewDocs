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
        todo!()
    }

    pub fn set_idle_seconds(&self, seconds: u64) {
        todo!()
    }

    pub fn subscriptions(&self) -> usize {
        todo!()
    }

    pub fn idle_reads(&self) -> usize {
        todo!()
    }
}

impl Power for FakePower {
    fn subscribe(&self, listener: PowerListener) -> Result<()> {
        todo!()
    }

    fn idle_seconds(&self) -> Result<u64> {
        todo!()
    }
}
