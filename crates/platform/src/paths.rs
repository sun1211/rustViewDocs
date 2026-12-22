//! The folders and files the app knows about.

use std::path::PathBuf;

use crate::Result;

pub trait Paths: Send + Sync {
    /// The folder of `settings.json` and the logs; debug and e2e builds never get the real one (§13).
    fn data_dir(&self) -> Result<PathBuf>;
    fn temp_dir(&self) -> PathBuf;
    /// The running executable, which is also the engine host.
    fn executable(&self) -> Result<PathBuf>;
}
