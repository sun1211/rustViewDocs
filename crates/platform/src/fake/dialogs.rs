//! A picker with scripted answers.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

use super::lock;
use crate::{Dialogs, PickRequest, Result};

#[derive(Default)]
pub struct FakeDialogs {
    answers: Mutex<VecDeque<Option<Vec<PathBuf>>>>,
    calls: Mutex<Vec<PickRequest>>,
}

impl FakeDialogs {
    /// The answer of a later pick, first in first out; with none left the user "cancels".
    pub fn answer(&self, paths: Option<Vec<PathBuf>>) {
        lock(&self.answers).push_back(paths);
    }

    pub fn calls(&self) -> Vec<PickRequest> {
        lock(&self.calls).clone()
    }
}

impl Dialogs for FakeDialogs {
    fn pick_files(&self, request: &PickRequest) -> Result<Option<Vec<PathBuf>>> {
        lock(&self.calls).push(request.clone());
        Ok(lock(&self.answers).pop_front().flatten())
    }
}
