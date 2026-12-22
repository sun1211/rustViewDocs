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
        todo!()
    }

    fn data(&self) -> MutexGuard<'_, Map<String, Value>> {
        todo!()
    }

    /// Writes a temp file and renames it over the target, so a failed write leaves the old file whole.
    fn flush(&self, data: &Map<String, Value>) -> Result<()> {
        todo!()
    }
}

impl KeyValueStore for JsonKeyValueStore {
    fn get(&self, key: &str) -> Option<String> {
        todo!()
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        todo!()
    }

    fn delete(&self, key: &str) -> Result<()> {
        todo!()
    }
}
