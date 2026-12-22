//! A string-keyed map that keeps insertion order, like the JavaScript `Map` the index of `$SRC` is built on: the order
//! decides which vocabulary words a capped scan sees and in which order weighted scores are summed.

use std::collections::HashMap;

/// Entries in the order they were first inserted; a removed key that returns goes to the end.
#[derive(Clone, Debug)]
pub(crate) struct OrderedMap<V> {
    at: HashMap<String, usize>,
    slots: Vec<Option<(String, V)>>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self { at: HashMap::new(), slots: Vec::new() }
    }
}

impl<V> OrderedMap<V> {
    pub(crate) fn len(&self) -> usize {
        self.at.len()
    }

    /// Where `key` sits; stable until the map is changed.
    pub(crate) fn slot_of(&self, key: &str) -> Option<usize> {
        self.at.get(key).copied()
    }

    pub(crate) fn slot(&self, slot: usize) -> Option<(&str, &V)> {
        self.slots.get(slot)?.as_ref().map(|(k, v)| (k.as_str(), v))
    }

    pub(crate) fn get(&self, key: &str) -> Option<&V> {
        self.slot(self.slot_of(key)?).map(|(_, v)| v)
    }

    /// The value of `key`, inserted at the end with its default when new.
    pub(crate) fn entry(&mut self, key: &str) -> Option<&mut V>
    where
        V: Default,
    {
        // A known key keeps its slot, so updating a value never changes the order
        let slot = match self.at.get(key) {
            Some(&slot) => slot,
            // A new key is appended: the index and the slot list are updated together
            None => {
                self.at.insert(key.to_owned(), self.slots.len());
                self.slots.push(Some((key.to_owned(), V::default())));
                self.slots.len() - 1
            }
        };
        self.slots.get_mut(slot)?.as_mut().map(|(_, v)| v)
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<V> {
        // The slot is emptied, not shifted out, so the other slot numbers stay valid
        let slot = self.at.remove(key)?;
        let removed = self.slots.get_mut(slot)?.take().map(|(_, v)| v);
        // Once holes outnumber entries, close them up (keeping the order) so scans stay proportional to the size
        if self.slots.len() > 2 * self.at.len() {
            self.slots.retain(Option::is_some);
            for (i, (k, _)) in self.slots.iter().flatten().enumerate() {
                if let Some(at) = self.at.get_mut(k) {
                    *at = i;
                }
            }
        }
        removed
    }

    /// Entries with their slot numbers, in insertion order.
    pub(crate) fn slots(&self) -> impl Iterator<Item = (usize, &str, &V)> {
        self.slots.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|(k, v)| (i, k.as_str(), v)))
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        self.slots().map(|(_, k, v)| (k, v))
    }
}
