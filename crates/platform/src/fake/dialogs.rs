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
        todo!()
    }

    pub fn calls(&self) -> Vec<PickRequest> {
        todo!()
    }
}

impl Dialogs for FakeDialogs {
    fn pick_files(&self, request: &PickRequest) -> Result<Option<Vec<PathBuf>>> {
        todo!()
    }
}
