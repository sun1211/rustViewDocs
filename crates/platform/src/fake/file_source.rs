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
    todo!()
}

impl FakeFileSource {
    /// Puts a file in the source; its id is also its path.
    pub fn add(&self, id: &str, name: &str, bytes: &[u8]) -> OpenedFile {
        todo!()
    }

    /// The file disappears, as when it is deleted on disk.
    pub fn vanish(&self, id: &str) {
        todo!()
    }

    /// Plays one change of the file to its watchers.
    pub fn touch(&self, id: &str) {
        todo!()
    }

    pub fn calls(&self) -> Vec<FileCall> {
        todo!()
    }
}

impl FileSource for FakeFileSource {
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

struct Unsubscribe {
    listeners: Listeners,
    key: u64,
}

impl Drop for Unsubscribe {
    fn drop(&mut self) {
        todo!()
    }
}
