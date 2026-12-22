//! `KeyValueStore` in one JSON file (`$SRC` `node/key-value-store.ts`): the outer level of v1.0's
//! `settings.json` (§13). The inner JSON text is a value like any other and is not parsed here.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value};
use vd_contracts::EngineError;

use crate::{KeyValueStore, Result};

pub struct JsonKeyValueStore {
    file: PathBuf,
    /// Every outer key as read, strings or not, so that a write keeps what this version does not know.
    data: Mutex<Map<String, Value>>,
}

impl JsonKeyValueStore {
    /// Loads `file`; a missing or damaged file starts empty, so start-up is never blocked.
    #[must_use]
    pub fn new(file: PathBuf) -> Self {
        // Bad UTF-8 is replaced, as Node's decoder does
        let text = std::fs::read(&file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let data = text.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { file, data: Mutex::new(data) }
    }

    fn data(&self) -> MutexGuard<'_, Map<String, Value>> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes a temp file and renames it over the target, so a failed write leaves the old file whole.
    fn flush(&self, data: &Map<String, Value>) -> Result<()> {
        // One temp file per process, on the same volume as the target so the rename is atomic
        let mut temp = self.file.clone().into_os_string();
        temp.push(format!(".{}.tmp", std::process::id()));
        let write = || -> std::io::Result<()> {
            if let Some(folder) = self.file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            // Two-space indentation, as `$SRC` `JSON.stringify(data, undefined, 2)`
            std::fs::write(&temp, serde_json::to_vec_pretty(data)?)?;
            std::fs::rename(&temp, &self.file)
        };
        write().map_err(|_| EngineError::Storage { message: "could not write settings".into() })
    }
}

impl KeyValueStore for JsonKeyValueStore {
    fn get(&self, key: &str) -> Option<String> {
        self.data().get(key).and_then(Value::as_str).map(str::to_owned)
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        // The lock is held across the write, so two writers cannot share the temp file
        let mut data = self.data();
        data.insert(key.to_owned(), Value::String(value.to_owned()));
        self.flush(&data)
    }

    fn delete(&self, key: &str) -> Result<()> {
        // `shift_remove` keeps the order of the keys that stay
        let mut data = self.data();
        data.shift_remove(key);
        self.flush(&data)
    }
}
