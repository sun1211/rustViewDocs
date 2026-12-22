//! Values in memory (`$SRC` `MemoryKeyValueStore`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::lock;
use crate::{KeyValueStore, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreCall {
    Get(String),
    Set(String, String),
    Delete(String),
}

#[derive(Default)]
pub struct MemoryKeyValueStore {
    data: Mutex<BTreeMap<String, String>>,
    calls: Mutex<Vec<StoreCall>>,
}

impl MemoryKeyValueStore {
    pub fn calls(&self) -> Vec<StoreCall> {
        todo!()
    }
}

impl KeyValueStore for MemoryKeyValueStore {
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
