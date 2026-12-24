//! Records what was played, and whether the copies are still there.

use std::sync::Mutex;

use super::lock;
use crate::{MediaPlayer, Result};

#[derive(Default)]
pub struct FakeMediaPlayer {
    /// Type and size of each copy that is still there.
    copies: Mutex<Vec<(String, usize)>>,
    played: Mutex<usize>,
}

impl FakeMediaPlayer {
    pub fn copies(&self) -> Vec<(String, usize)> {
        lock(&self.copies).clone()
    }

    /// How often something was played.
    pub fn played(&self) -> usize {
        *lock(&self.played)
    }
}

impl MediaPlayer for FakeMediaPlayer {
    fn play(&self, mime: &str, bytes: &[u8]) -> Result<()> {
        *lock(&self.played) += 1;
        lock(&self.copies).push((mime.to_owned(), bytes.len()));
        Ok(())
    }

    fn clear(&self) -> Result<()> {
        lock(&self.copies).clear();
        Ok(())
    }
}
