//! `FileSource` over the file system (`$SRC` `node/file-source.ts`). Files are only ever opened read-only.

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime};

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
    match error.kind() {
        ErrorKind::PermissionDenied => EngineError::Permission,
        // Everything else, missing included, is "not found", as in `$SRC`
        _ => not_found(),
    }
}

fn not_found() -> EngineError {
    EngineError::NotFound { what: "file".into() }
}

/// The metadata of a regular file; folders, devices and pipes are never opened.
fn regular_file(path: &Path) -> Result<Metadata> {
    let metadata = std::fs::metadata(path).map_err(|e| map_fs_error(&e))?;
    // Opening a pipe would block for ever, so this is checked before any open
    if metadata.is_file() { Ok(metadata) } else { Err(not_found()) }
}

fn over_limit(size: u64, max: u64) -> EngineError {
    EngineError::Limit { limit: "maxFileBytes".into(), value: Some(size), max: Some(max) }
}

impl FileSource for StdFileSource {
    fn describe(&self, path: &Path) -> Result<OpenedFile> {
        // The size comes from the metadata, so limits apply before reading
        let size = regular_file(path)?.len();
        // The id is the path as text; a path that is not UTF-8 could not be opened again from it
        let id = path.to_str().ok_or_else(|| EngineError::Validation { field: "path".into() })?;
        let name = path.file_name().ok_or_else(not_found)?.to_string_lossy().into_owned();
        Ok(OpenedFile { id: id.to_owned(), name, size })
    }

    fn read(&self, file: &OpenedFile, max_bytes: u64, cancel: &CancelToken) -> Result<Vec<u8>> {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // The size is checked before anything is opened or allocated
        let size = regular_file(Path::new(&file.id))?.len();
        if size > max_bytes {
            return Err(over_limit(size, max_bytes));
        }
        // `File::open` is read-only: no write path exists here
        let mut handle = File::open(&file.id).map_err(|e| map_fs_error(&e))?;
        let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
        loop {
            let read = (&mut handle).take(CHUNK_BYTES).read_to_end(&mut bytes).map_err(|e| map_fs_error(&e))?;
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            // The file can grow after the check, so the bytes read are bounded too
            let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            if length > max_bytes {
                return Err(over_limit(length, max_bytes));
            }
            if read == 0 {
                return Ok(bytes);
            }
        }
    }

    fn watch(&self, file: &OpenedFile, listener: ChangeListener) -> WatchHandle {
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (send, receive) = channel();
        let Target { path, name } = Target::of(Path::new(&file.id));
        let events = send.clone();
        // Reading the file raises access events on Linux; only changes count
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok_and(|e| !matches!(e.kind, EventKind::Access(_)) && is_about(&e.paths, name.as_deref())) {
                // A closed channel means the watch was dropped
                events.send(()).ok();
            }
        });
        // `$SRC`: a file that cannot be watched is quietly silent
        let watcher = watcher.ok().and_then(|mut w| w.watch(&path, RecursiveMode::NonRecursive).ok().map(|()| w));
        if cfg!(target_os = "linux") && watcher.is_none() {
            // The number of watches is limited there, and other programs can have used them all
            let (path, is_stopped) = (PathBuf::from(&file.id), Arc::clone(&is_stopped));
            // Looked at here: the thread may start late, and what changed by then would count as seen
            let before = look(&path);
            std::thread::spawn(move || poll(&path, before, &is_stopped, &send));
        }
        let flag = Arc::clone(&is_stopped);
        std::thread::spawn(move || debounce(&receive, &flag, &listener));
        WatchHandle::new(Watch { _watcher: watcher, is_stopped })
    }
}

/// What is watched for a document.
struct Target {
    path: PathBuf,
    /// The document in it, when `path` is its folder.
    name: Option<OsString>,
}

impl Target {
    fn of(file: &Path) -> Self {
        // On Linux a watch belongs to the file and not to its name: after a save by a rename it would be about the file that
        // is gone. The other systems look at the folder by themselves
        let real = if cfg!(target_os = "linux") { file.canonicalize().ok() } else { None };
        let in_folder = real.as_deref().and_then(|real| Some((real.parent()?, real.file_name()?)));
        match in_folder {
            Some((folder, name)) => Self { path: folder.to_path_buf(), name: Some(name.to_owned()) },
            None => Self { path: watchable(file), name: None },
        }
    }
}

/// Whether an event is about the document; `name` is `None` when nothing else is watched.
fn is_about(paths: &[PathBuf], name: Option<&OsStr>) -> bool {
    name.is_none_or(|name| paths.iter().any(|path| path.file_name() == Some(name)))
}

/// What tells one version of a file from the next: its time, its size and its number.
type Look = Option<(Option<SystemTime>, u64, u64)>;

/// A file that is away for a moment is `None`, which is a change too. A new file under the same name has another number,
/// whatever its time says.
fn look(path: &Path) -> Look {
    std::fs::metadata(path).ok().map(|now| (now.modified().ok(), now.len(), number_of(&now)))
}

/// Looks at the file again and again.
fn poll(path: &Path, mut before: Look, is_stopped: &AtomicBool, changes: &Sender<()>) {
    const PAUSE: Duration = Duration::from_secs(2);
    // Ends within one pause after the watch was dropped
    while !is_stopped.load(Ordering::SeqCst) {
        std::thread::sleep(PAUSE);
        let now = look(path);
        // Nobody listens any more once the watch is dropped
        if now != before {
            changes.send(()).ok();
        }
        before = now;
    }
}

#[cfg(unix)]
fn number_of(metadata: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(metadata)
}

#[cfg(not(unix))]
fn number_of(_metadata: &Metadata) -> u64 {
    0
}

/// `notify` opens the folder itself, without the help that `std::fs` gives long paths on Windows.
fn watchable(path: &Path) -> PathBuf {
    /// Windows' own limit for a folder, in characters.
    const MAX_FOLDER: usize = 248;
    let is_long = cfg!(windows) && path.as_os_str().len() >= MAX_FOLDER;
    // The full form has no limit; a path that has none is watched as it is
    let full = if is_long { path.canonicalize().ok() } else { None };
    full.unwrap_or_else(|| path.to_path_buf())
}

/// Calls `listener` once, `DEBOUNCE` after the last event of a burst; ends when the watcher is gone.
fn debounce(events: &Receiver<()>, is_stopped: &AtomicBool, listener: &ChangeListener) {
    // Waits without waking up while nothing happens
    while events.recv().is_ok() {
        // Each further event restarts the wait
        loop {
            match events.recv_timeout(DEBOUNCE) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        // An unsubscribe during the wait cancels the pending call, as `$SRC` clears its timer
        if is_stopped.load(Ordering::SeqCst) {
            return;
        }
        listener();
    }
}

/// Keeps the OS watcher alive; dropping it unsubscribes.
struct Watch {
    _watcher: Option<RecommendedWatcher>,
    is_stopped: Arc<AtomicBool>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::SeqCst);
    }
}
