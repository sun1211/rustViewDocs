//! The corpus loader and the oracle reader against the frozen fixtures.
// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use vd_test_support::{corpus, oracle::Oracle};

#[test]
fn every_manifest_file_can_be_read() {
    let files = corpus::manifest().unwrap();
    assert!(files.len() > 1000, "{}", files.len());
    for file in &files {
        // A file is empty only when its name says so: e3b0c442 begins the SHA-256 of no bytes
        assert_eq!(file.bytes().unwrap().is_empty(), file.path.contains("-e3b0c442"), "{}", file.path);
    }
}

#[test]
fn passwords_come_from_the_manifest() {
    let files = corpus::manifest().unwrap();
    let encrypted = files.iter().find(|f| f.path == "pdf/a-041c3f0b-p321.pdf").unwrap();
    assert_eq!(encrypted.password.as_deref(), Some("secret"));
}

#[test]
fn the_oracle_of_a_file_is_readable() {
    let files = corpus::manifest().unwrap();
    let with_oracle = files.iter().filter(|f| Oracle::of(f).has("info.json")).count();
    assert!(with_oracle > 1000, "{with_oracle} of {}", files.len());
}
