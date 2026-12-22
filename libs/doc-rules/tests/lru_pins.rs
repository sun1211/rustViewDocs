//! Ported from `$SRC` packages/core/test/features/lru-pins.test.ts.

use vd_doc_rules::lru::LruCache;

/// A cache of byte vectors sized by their length.
fn cache(budget: u64) -> LruCache<Vec<u8>> {
    LruCache::new(budget, |v| v.len() as u64)
}

fn bytes(n: usize) -> Vec<u8> {
    vec![0; n]
}

fn has<const N: usize>(c: &LruCache<Vec<u8>>, keys: [&str; N]) -> [bool; N] {
    keys.map(|k| c.has(k))
}

#[test]
fn trim_to_keeps_pinned_entries_and_drops_the_rest_oldest_first() {
    // [F-PERF-14] three entries; the oldest is pinned
    let mut c = cache(1000);
    ["a", "b", "c"].iter().for_each(|k| c.set(k, bytes(100)));
    c.pin("a");
    // Trimming to nothing leaves exactly the pinned one
    c.trim_to(0.0);
    assert_eq!(has(&c, ["a", "b", "c"]), [true, false, false]);
    assert_eq!(c.bytes(), 100);
    c.unpin("a");
    c.trim_to(0.0);
    assert_eq!((c.len(), c.bytes()), (0, 0));
}

#[test]
fn eviction_skips_pinned_entries_and_stops_when_only_they_are_left() {
    // [F-PERF-14] the budget holds three; the first is pinned, so a fourth evicts the second
    let mut c = cache(300);
    ["a", "b", "c"].iter().for_each(|k| c.set(k, bytes(100)));
    c.pin("a");
    c.set("d", bytes(100));
    assert_eq!(has(&c, ["a", "b", "c", "d"]), [true, false, true, true]);
    // Everything pinned: the cache goes over its budget rather than drop what is on screen
    c.pin("c");
    c.pin("d");
    c.set("e", bytes(100));
    assert_eq!(has(&c, ["a", "c", "d"]), [true, true, true]);
    assert!(c.bytes() <= 400);
}

#[test]
fn pins_are_counted() {
    // [F-PERF-14] two holders of one key both have to release it
    let mut c = cache(1000);
    c.set("a", bytes(50));
    c.pin("a");
    c.pin("a");
    c.unpin("a");
    c.trim_to(0.0);
    assert!(c.has("a"));
    c.unpin("a");
    c.trim_to(0.0);
    assert!(!c.has("a"));
    // An unpin without a pin is harmless
    c.unpin("never-pinned");
    assert!(c.is_empty());
}

#[test]
fn delete_removes_one_key_and_its_bytes() {
    // [F-PERF-13] exact keys matter where one key begins another
    let mut c = cache(1000);
    c.set("doc:1", bytes(10));
    c.set("doc:12", bytes(20));
    // "doc:1" goes, "doc:12" stays
    c.delete("doc:1");
    assert_eq!((has(&c, ["doc:1", "doc:12"]), c.bytes()), ([false, true], 20));
    c.delete("doc:1");
    assert_eq!(c.bytes(), 20);
}

#[test]
fn reading_an_entry_keeps_it_longer_and_a_value_over_the_budget_is_refused() {
    // "a" is read, so "b" is now the oldest
    let mut c = cache(200);
    c.set("a", bytes(100));
    c.set("b", bytes(100));
    assert!(c.get("a").is_some());
    c.set("c", bytes(100));
    assert_eq!(has(&c, ["a", "b", "c"]), [true, false, true]);
    // One byte more than the whole budget
    c.set("huge", bytes(201));
    assert_eq!((c.has("huge"), c.bytes()), (false, 200));
    c.delete_prefix("a");
    assert_eq!((c.has("a"), c.bytes()), (false, 100));
}
