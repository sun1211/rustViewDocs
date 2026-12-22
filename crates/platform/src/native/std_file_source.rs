//! `FileSource` over the file system (`$SRC` `node/file-source.ts`). Files are only ever opened read-only.

use std::fs::{File, Metadata};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use vd_contracts::{CancelToken, EngineError};

use crate::{ChangeListener, FileSource, OpenedFile, Result, WatchHandle};

/// Ported: `$SRC` waits 300 ms after the last event, because editors write in several steps.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// Read in pieces of this size, so a cancel is seen during a large file.
const CHUNK_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, Default)]
pub struct StdFileSource;

/// Maps OS errors to typed errors without the path (`$SRC` `mapFsError`).
fn map_fs_error(error: &std::io::Error) -> EngineError {
    todo!()
}

fn not_found() -> EngineError {
    todo!()
}

/// The metadata of a regular file; folders, devices and pipes are never opened.
fn regular_file(path: &Path) -> Result<Metadata> {
    todo!()
}

fn over_limit(size: u64, max: u64) -> EngineError {
    todo!()
}

impl FileSource for StdFileSource {
    fn describe(&self, path: &Path) -> Result<OpenedFile> {
        todo!()
    }

    fn read(&self, file: &OpenedFile, max_bytes: u64, cancel: &CancelToken) -> Result<Vec<u8>> {
        todo!()
    }

    fn watch(&self, file: &OpenedFile, listener: ChangeListener) -> WatchHandle {
        todo!()
    }
}

/// Calls `listener` once, `DEBOUNCE` after the last event of a burst; ends when the watcher is gone.
fn debounce(events: &Receiver<()>, is_stopped: &AtomicBool, listener: &ChangeListener) {
    todo!()
}

/// Keeps the OS watcher alive; dropping it unsubscribes.
struct Watch {
    _watcher: Option<RecommendedWatcher>,
    is_stopped: Arc<AtomicBool>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        todo!()
    }
}
