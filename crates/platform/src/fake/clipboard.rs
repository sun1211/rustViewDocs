//! A clipboard that can be read back (`$SRC` `FakeClipboard`).

use std::sync::Mutex;

use super::lock;
use crate::{Clipboard, Result};

#[derive(Default)]
pub struct FakeClipboard {
    writes: Mutex<Vec<String>>,
}

impl FakeClipboard {
    /// What the clipboard holds now.
    pub fn text(&self) -> String {
        lock(&self.writes).last().cloned().unwrap_or_default()
    }

    pub fn writes(&self) -> Vec<String> {
        lock(&self.writes).clone()
    }
}

impl Clipboard for FakeClipboard {
    fn write_text(&self, text: &str) -> Result<()> {
        lock(&self.writes).push(text.to_owned());
        Ok(())
    }
}
