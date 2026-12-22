//! The open-file picker (`$SRC` `main/file-gateway.ts` `pickFiles`). Only the UI layer calls it.

use std::path::PathBuf;

use crate::Result;

/// What the picker offers; the extensions come from the format table, without dots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickRequest {
    pub extensions: Vec<String>,
    pub multiple: bool,
}

pub trait Dialogs: Send + Sync {
    /// The chosen paths; `None` when the user cancelled.
    fn pick_files(&self, request: &PickRequest) -> Result<Option<Vec<PathBuf>>>;
}
