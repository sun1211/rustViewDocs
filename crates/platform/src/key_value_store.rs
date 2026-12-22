//! Small persistent storage of string values (`$SRC` `interfaces/platform.ts` `KeyValueStore`).

use crate::Result;

pub trait KeyValueStore: Send + Sync {
    /// The value of `key`; `None` when it is missing or not a string.
    fn get(&self, key: &str) -> Option<String>;
    /// Stores and persists a value; `Storage` when it cannot be written.
    fn set(&self, key: &str, value: &str) -> Result<()>;
    /// Removes a key and persists; `Storage` when it cannot be written.
    fn delete(&self, key: &str) -> Result<()>;
}
