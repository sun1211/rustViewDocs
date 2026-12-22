//! Helpers of the recorded-case tests: the cases `$SRC` answered and their bytes.
// Test code: a broken fixture should stop the test at once; each test binary uses only some helpers
#![allow(clippy::unwrap_used, dead_code)]

use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn data(name: &str) -> PathBuf {
    // Fixtures sit beside the tests
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

/// Standard base64, which is how the generator writes bytes; not worth a dependency in a test.
fn base64(text: &str) -> Vec<u8> {
    // Letters, digits, plus and slash are the 64 values
    // Padding ends the text
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0);
    // Six bits a character, a byte taken whenever eight have gathered
    for c in text.bytes().take_while(|&c| c != b'=') {
        buffer = (buffer << 6) | u32::from(value(c));
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

/// Every case of a data file: one JSON object a line.
pub fn load(name: &str) -> Vec<Value> {
    let file = std::fs::read_to_string(data(name)).unwrap();
    file.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// Every case of the image sample.
pub fn cases() -> Vec<Value> {
    load("images.jsonl")
}

/// A base64 field of a case.
pub fn field_bytes(case: &Value, field: &str) -> Vec<u8> {
    base64(case[field].as_str().unwrap())
}
