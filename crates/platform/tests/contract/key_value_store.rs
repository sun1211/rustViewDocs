//! `KeyValueStore`: the contract over both, then the v1.0 `settings.json` behaviour of the file store.

use std::path::Path;
// Only the Unix test for a full disk starts a process
#[cfg(unix)]
use std::process::Command;

use vd_contracts::EngineError;
use vd_platform::KeyValueStore;
use vd_platform::fake::{MemoryKeyValueStore, StoreCall};
use vd_platform::native::JsonKeyValueStore;

use crate::TempDir;

/// Written by v1.0.0 itself (P0-06).
const V1_SETTINGS: &str = include_str!("../../../../fixtures/data/v1.0/dev/settings.json");

fn round_trips_values(store: &dyn KeyValueStore) {
    assert_eq!(store.get("missing"), None);
    // The last write wins; delete removes
    store.set("k", "v1").unwrap();
    store.set("k", "v2").unwrap();
    assert_eq!(store.get("k").as_deref(), Some("v2"));
    store.delete("k").unwrap();
    assert_eq!(store.get("k"), None);
}

// Ported: packages/core/test/testing/contracts.test.ts "KeyValueStore contract > [F-CORE-11] round-trips values and returns undefined for missing keys"
#[test]
fn f_core_11_round_trips_values_and_returns_none_for_missing_keys_in_memory() {
    let store = MemoryKeyValueStore::default();
    round_trips_values(&store);
    // Every operation was recorded
    assert_eq!(store.calls()[0], StoreCall::Get("missing".into()));
    assert_eq!(store.calls().len(), 6);
}

// Ported: packages/node/test/adapters.test.ts "KeyValueStore contract > [F-CORE-11] round-trips values and returns undefined for missing keys"
#[test]
fn f_core_11_round_trips_values_and_returns_none_for_missing_keys_on_disk() {
    let dir = TempDir::new();
    round_trips_values(&JsonKeyValueStore::new(dir.path().join("settings.json")));
}

fn json(file: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

// Ported: packages/node/test/adapters.test.ts "[F-CORE-11] node adapters > persists key-value data atomically and survives a corrupt file"
#[test]
fn f_core_11_persists_key_value_data_atomically_and_survives_a_corrupt_file() {
    let dir = TempDir::new();
    let file = dir.path().join("s.json");
    // A write lands as JSON and leaves no temp file
    JsonKeyValueStore::new(file.clone()).set("k", "v").unwrap();
    assert_eq!(json(&file), serde_json::json!({ "k": "v" }));
    assert!(!dir.path().join(format!("s.json.{}.tmp", std::process::id())).exists());
    // A damaged file reads as empty
    std::fs::write(&file, "{not json").unwrap();
    assert_eq!(JsonKeyValueStore::new(file).get("k"), None);
}

#[test]
fn a_v1_settings_file_is_read_and_written_back_byte_for_byte() {
    let dir = TempDir::new();
    let file = dir.path().join("settings.json");
    std::fs::write(&file, V1_SETTINGS).unwrap();
    let store = JsonKeyValueStore::new(file.clone());
    // The inner text comes out untouched
    let inner = store.get("settings.json").unwrap();
    assert!(inner.starts_with(r#"{"version":1,"view":{"zoom":1,"layout":"single","paper":"dark","#));
    // Writing it back must not change one byte
    store.set("settings.json", &inner).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), V1_SETTINGS);
}

#[test]
fn a_v1_settings_file_keeps_its_outer_and_inner_unknown_keys() {
    let dir = TempDir::new();
    let file = dir.path().join("settings.json");
    // The real file with one unknown key inside the inner text and two beside it
    let with_inner = V1_SETTINGS.replace(r#"{\"version\":1,"#, r#"{\"version\":1,\"futureInner\":[1],"#);
    let body = with_inner.strip_suffix("\n}").unwrap();
    let input = format!("{body},\n  \"futureText\": \"kept\",\n  \"futureObject\": {{\n    \"a\": 1\n  }}\n}}");
    std::fs::write(&file, &input).unwrap();

    let store = JsonKeyValueStore::new(file.clone());
    let inner = store.get("settings.json").unwrap();
    assert!(inner.starts_with(r#"{"version":1,"futureInner":[1],"view":"#));
    assert_eq!(store.get("futureText").as_deref(), Some("kept"));
    // Not a string: unknown to `get`, but still in the file
    assert_eq!(store.get("futureObject"), None);
    store.set("settings.json", &inner).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), input);

    // A changed value leaves the unknown keys alone
    store.set("settings.json", r#"{"version":1,"futureInner":[1]}"#).unwrap();
    let written = json(&file);
    assert_eq!(written["settings.json"], r#"{"version":1,"futureInner":[1]}"#);
    assert_eq!(written["futureText"], "kept");
    assert_eq!(written["futureObject"], serde_json::json!({ "a": 1 }));
}

#[test]
fn delete_keeps_the_order_of_the_other_keys_and_unicode_survives() {
    let dir = TempDir::new();
    let file = dir.path().join("s.json");
    let store = JsonKeyValueStore::new(file.clone());
    for (key, value) in [("a", "1"), ("b", "é 文"), ("c", "3"), ("d", "4")] {
        store.set(key, value).unwrap();
    }
    // Removing the first key must not reorder the rest
    store.delete("a").unwrap();
    // Order b, c, d, two-space indentation
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\n  \"b\": \"é 文\",\n  \"c\": \"3\",\n  \"d\": \"4\"\n}");
}

#[test]
fn a_missing_empty_or_non_object_file_starts_empty() {
    let dir = TempDir::new();
    // No file at all
    assert_eq!(JsonKeyValueStore::new(dir.path().join("none.json")).get("k"), None);
    // Empty, an array, a number
    for text in ["", "[\"k\"]", "7"] {
        let file = dir.path().join("s.json");
        std::fs::write(&file, text).unwrap();
        assert_eq!(JsonKeyValueStore::new(file).get("k"), None, "{text:?}");
    }
}

#[test]
fn a_store_that_cannot_be_written_says_storage() {
    let dir = TempDir::new();
    // The folder of the store is a file, so nothing can be created in it
    std::fs::write(dir.path().join("blocked"), "").unwrap();
    let store = JsonKeyValueStore::new(dir.path().join("blocked").join("s.json"));
    let storage = Err(EngineError::Storage { message: "could not write settings".into() });
    assert_eq!(store.set("k", "v"), storage);
    assert_eq!(store.delete("k"), storage);
}

// The file size limit stops the write after some kilobytes: a real failure part way, also as root
#[cfg(unix)]
#[test]
fn a_write_that_fails_midway_leaves_the_old_file() {
    let dir = TempDir::new();
    let file = dir.path().join("settings.json");
    std::fs::write(&file, V1_SETTINGS).unwrap();
    // `trap` makes the signal ignored, so the write returns an error instead of ending the process
    // 8 blocks allow a few KiB of the 64 KiB
    let output = Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 8; exec \"$0\" \"$@\""])
        .arg(env!("CARGO_BIN_EXE_vd-platform-engine-stub"))
        .arg("--write-settings")
        .arg(&file)
        .arg("65536")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), r#"Storage { message: "could not write settings" }"#);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), V1_SETTINGS);
    // The failure was part way: the temp file holds some of the new text
    let partial: Vec<u64> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .map(|e| e.metadata().unwrap().len())
        .collect();
    assert!(matches!(partial[..], [length] if length > 0 && length < 65536), "{partial:?}");
}
