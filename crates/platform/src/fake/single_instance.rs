//! The first launch of this fake holds the lock; later ones hand their arguments to it.

use std::sync::{Arc, Mutex};

use super::lock;
use crate::{ArgsListener, InstanceRole, Result, SingleInstance};

#[derive(Default)]
pub struct FakeSingleInstance {
    holder: Mutex<Option<Arc<ArgsListener>>>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl FakeSingleInstance {
    /// The arguments of every launch.
    pub fn calls(&self) -> Vec<Vec<String>> {
        lock(&self.calls).clone()
    }
}

impl SingleInstance for FakeSingleInstance {
    fn acquire(&self, args: &[String], on_args: ArgsListener) -> Result<InstanceRole> {
        lock(&self.calls).push(args.to_vec());
        let holder = lock(&self.holder).clone();
        let Some(holder) = holder else {
            // Nobody holds the lock yet
            *lock(&self.holder) = Some(Arc::new(on_args));
            return Ok(InstanceRole::Primary);
        };
        // A later launch: hand over and report it
        holder(args.to_vec());
        Ok(InstanceRole::Secondary)
    }
}
