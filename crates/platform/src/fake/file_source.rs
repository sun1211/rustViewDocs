//! Files in memory (`$SRC` `MemoryFileSource`).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use vd_contracts::{CancelToken, EngineError};

use super::lock;
use crate::{ChangeListener, FileSource, OpenedFile, Result, WatchHandle};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileCall {
    Describe(String),
    Read(String),
    Watch(String),
}

type Listeners = Arc<Mutex<BTreeMap<u64, (String, Arc<ChangeListener>)>>>;

#[derive(Default)]
pub struct FakeFileSource {
    /// Id → name and bytes.
    files: Mutex<BTreeMap<String, (String, Vec<u8>)>>,
    listeners: Listeners,
    next_listener: Mutex<u64>,
    calls: Mutex<Vec<FileCall>>,
}

fn not_found() -> EngineError {
    EngineError::NotFound { what: "file".into() }
}

impl FakeFileSource {
    /// Puts a file in the source; its id is also its path.
    pub fn add(&self, id: &str, name: &str, bytes: &[u8]) -> OpenedFile {
        lock(&self.files).insert(id.to_owned(), (name.to_owned(), bytes.to_vec()));
        OpenedFile { id: id.to_owned(), name: name.to_owned(), size: bytes.len() as u64 }
    }

    /// The file disappears, as when it is deleted on disk.
    pub fn vanish(&self, id: &str) {
        lock(&self.files).remove(id);
    }

    /// Plays one change of the file to its watchers.
    pub fn touch(&self, id: &str) {
        // Listeners are called outside the lock, so one may subscribe again
        let found: Vec<_> = lock(&self.listeners).values().filter(|(f, _)| f == id).map(|(_, l)| l.clone()).collect();
        for listener in found {
            listener();
        }
    }

    pub fn calls(&self) -> Vec<FileCall> {
        lock(&self.calls).clone()
    }
}

impl FileSource for FakeFileSource {
    fn describe(&self, path: &Path) -> Result<OpenedFile> {
        let id = path.to_string_lossy().into_owned();
        lock(&self.calls).push(FileCall::Describe(id.clone()));
        // The size is the current one, like a real stat
        let files = lock(&self.files);
        let (name, bytes) = files.get(&id).ok_or_else(not_found)?;
        Ok(OpenedFile { id: id.clone(), name: name.clone(), size: bytes.len() as u64 })
    }

    fn read(&self, file: &OpenedFile, max_bytes: u64, cancel: &CancelToken) -> Result<Vec<u8>> {
        lock(&self.calls).push(FileCall::Read(file.id.clone()));
        // Same order as the native source: cancel, existence, size
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let files = lock(&self.files);
        let (_, bytes) = files.get(&file.id).ok_or_else(not_found)?;
        let size = bytes.len() as u64;
        // At the limit is allowed, one byte over is not
        if size > max_bytes {
            return Err(EngineError::Limit { limit: "maxFileBytes".into(), value: Some(size), max: Some(max_bytes) });
        }
        Ok(bytes.clone())
    }

    fn watch(&self, file: &OpenedFile, listener: ChangeListener) -> WatchHandle {
        lock(&self.calls).push(FileCall::Watch(file.id.clone()));
        let mut next = lock(&self.next_listener);
        *next += 1;
        let key = *next;
        lock(&self.listeners).insert(key, (file.id.clone(), Arc::new(listener)));
        // Dropping the handle removes only this listener
        WatchHandle::new(Unsubscribe { listeners: self.listeners.clone(), key })
    }
}

struct Unsubscribe {
    listeners: Listeners,
    key: u64,
}

impl Drop for Unsubscribe {
    fn drop(&mut self) {
        lock(&self.listeners).remove(&self.key);
    }
}
