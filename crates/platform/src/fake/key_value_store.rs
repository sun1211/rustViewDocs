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
        lock(&self.calls).clone()
    }
}

impl KeyValueStore for MemoryKeyValueStore {
    fn get(&self, key: &str) -> Option<String> {
        lock(&self.calls).push(StoreCall::Get(key.to_owned()));
        lock(&self.data).get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        lock(&self.calls).push(StoreCall::Set(key.to_owned(), value.to_owned()));
        lock(&self.data).insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        lock(&self.calls).push(StoreCall::Delete(key.to_owned()));
        lock(&self.data).remove(key);
        Ok(())
    }
}
