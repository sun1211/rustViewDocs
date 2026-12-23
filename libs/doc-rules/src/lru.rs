//! A least-recently-used cache with a byte budget and pins (`$SRC` `features/render-plan/lru-cache.ts`).

use std::collections::{BTreeMap, HashMap};

#[derive(Clone)]
struct Entry<V> {
    value: V,
    bytes: u64,
    /// When the key was last used; also its place in `order`.
    stamp: u64,
}

/// Values larger than the whole budget are never stored.
#[derive(Clone)]
pub struct LruCache<V> {
    entries: HashMap<String, Entry<V>>,
    /// Oldest first.
    order: BTreeMap<u64, String>,
    /// Keys that must stay (a bitmap on screen), with how many holders pinned each.
    pins: HashMap<String, u32>,
    used: u64,
    clock: u64,
    max_bytes: u64,
    size_of: fn(&V) -> u64,
}

impl<V> LruCache<V> {
    #[must_use]
    // The budget is fixed for the life of the cache
    // Sizes come from the caller, which knows what a value holds
    pub fn new(max_bytes: u64, size_of: fn(&V) -> u64) -> Self {
        // The budget is fixed for the life of the cache
        // Sizes come from the caller, which knows what a value holds
        Self {
            entries: HashMap::new(),
            order: BTreeMap::new(),
            pins: HashMap::new(),
            used: 0,
            clock: 0,
            max_bytes,
            size_of,
        }
    }

    /// The value, which becomes the most recently used.
    pub fn get(&mut self, key: &str) -> Option<&V> {
        // A miss changes nothing
        let entry = self.entries.get_mut(key)?;
        self.clock = self.clock.saturating_add(1);
        // Move the key to the newest end of the order
        if let Some(name) = self.order.remove(&entry.stamp) {
            self.order.insert(self.clock, name);
        }
        entry.stamp = self.clock;
        Some(&entry.value)
    }

    /// The value; recency does not change.
    #[must_use]
    pub fn peek(&self, key: &str) -> Option<&V> {
        self.entries.get(key).map(|entry| &entry.value)
    }

    /// Cached? Recency does not change.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Stores a value and evicts the least recently used entries until the budget holds.
    pub fn set(&mut self, key: &str, value: V) {
        // Replacing a key releases its old bytes first
        self.delete(key);
        let bytes = (self.size_of)(&value);
        // A value above the budget would evict everything for nothing
        if bytes > self.max_bytes {
            return;
        }
        self.clock = self.clock.saturating_add(1);
        self.entries.insert(key.to_owned(), Entry { value, bytes, stamp: self.clock });
        self.order.insert(self.clock, key.to_owned());
        self.used = self.used.saturating_add(bytes);
        self.evict_to(self.max_bytes);
    }

    /// Removes one key, pinned or not; an absent key is ignored.
    pub fn delete(&mut self, key: &str) {
        // Bytes and the place in the order go together with the entry
        if let Some(entry) = self.entries.remove(key) {
            self.used = self.used.saturating_sub(entry.bytes);
            self.order.remove(&entry.stamp);
        }
    }

    /// Keeps `key` while pinned. Pins count: two holders both have to unpin.
    pub fn pin(&mut self, key: &str) {
        let count = self.pins.entry(key.to_owned()).or_insert(0);
        *count = count.saturating_add(1);
    }

    /// Releases one pin; without a pin nothing happens.
    pub fn unpin(&mut self, key: &str) {
        // The last release removes the key, so the map holds pinned keys only
        match self.pins.get_mut(key) {
            Some(count) if *count > 1 => *count = count.saturating_sub(1),
            _ => {
                self.pins.remove(key);
            }
        }
    }

    /// Evicts oldest first, skipping pinned keys, until `target` bytes or only pinned entries are left.
    fn evict_to(&mut self, target: u64) {
        while self.used > target {
            // Only the key being removed is copied; the pinned ones before it are passed over
            let Some(key) = self.order.values().find(|k| !self.pins.contains_key(*k)).cloned() else { break };
            self.delete(&key);
        }
    }

    /// Drops every key starting with `prefix`, for example one document.
    pub fn delete_prefix(&mut self, prefix: &str) {
        // Collected first: the map cannot change while it is walked
        let keys: Vec<String> = self.entries.keys().filter(|k| k.starts_with(prefix)).cloned().collect();
        for key in keys {
            self.delete(&key);
        }
    }

    /// Shrinks to a fraction of the budget (memory pressure). Pinned entries stay, so it may remain above.
    pub fn trim_to(&mut self, fraction: f64) {
        // `as` turns NaN into 0 and clamps the rest into range
        let target = (self.max_bytes as f64 * fraction.clamp(0.0, 1.0)) as u64;
        self.evict_to(target);
    }

    /// Bytes held.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.used
    }

    /// Entries held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
