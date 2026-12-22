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
        todo!()
    }
}

impl SingleInstance for FakeSingleInstance {
    fn acquire(&self, args: &[String], on_args: ArgsListener) -> Result<InstanceRole> {
        todo!()
    }
}
