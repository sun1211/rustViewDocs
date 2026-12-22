//! Records opened URLs (`$SRC` `FakeLinkLauncher`).

use std::sync::Mutex;

use super::lock;
use crate::{LinkLauncher, Result};

#[derive(Default)]
pub struct FakeLinkLauncher {
    opened: Mutex<Vec<String>>,
}

impl FakeLinkLauncher {
    pub fn opened(&self) -> Vec<String> {
        lock(&self.opened).clone()
    }
}

impl LinkLauncher for FakeLinkLauncher {
    fn open(&self, url: &str) -> Result<()> {
        lock(&self.opened).push(url.to_owned());
        Ok(())
    }
}
