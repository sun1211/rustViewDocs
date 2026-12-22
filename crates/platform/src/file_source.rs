//! Read-only file access (`$SRC` `interfaces/platform.ts` `FileSource`). There is deliberately no write method.

use std::path::Path;

use vd_contracts::CancelToken;

use crate::Result;

/// A document file. `id` is the path and never leaves the process (logs redact it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedFile {
    pub id: String,
    pub name: String,
    pub size: u64,
}

/// Called once per burst of changes of a watched file.
pub type ChangeListener = Box<dyn Fn() + Send + Sync>;

/// Watches for as long as it lives; dropping it unsubscribes.
#[must_use = "dropping the handle stops the watch"]
pub struct WatchHandle {
    _guard: Box<dyn Send>,
}

impl WatchHandle {
    /// A handle that stops the watch when `guard` is dropped.
    pub fn new(guard: impl Send + 'static) -> Self {
        Self { _guard: Box::new(guard) }
    }
}

pub trait FileSource: Send + Sync {
    /// Name and current size of a regular file; anything else is `NotFound`.
    fn describe(&self, path: &Path) -> Result<OpenedFile>;
    /// The whole file. A file over `max_bytes` is a `Limit` error and is not read.
    fn read(&self, file: &OpenedFile, max_bytes: u64, cancel: &CancelToken) -> Result<Vec<u8>>;
    /// Tells `listener` when the file changes on disk. A file that cannot be watched is silent, as in `$SRC`.
    fn watch(&self, file: &OpenedFile, listener: ChangeListener) -> WatchHandle;
}
