//! Reads what v1.0's engine said and drew (`fixtures/oracle`, ARCHITECTURE §17.3) and compares it at the D5 bar:
//! strings, booleans, counts and keys equal, numbers within 1e-6, images by `images::compare_images`.

use crate::corpus::CorpusFile;
use crate::images::{D5_LEVELS, ImageDiff, compare_images, read_png};
use crate::{FixtureError, fixtures, read};
use serde_json::Value;
use std::path::PathBuf;
use vd_contracts::Bitmap;

/// How far a number may be from the oracle's.
pub const NUMBER_TOLERANCE: f64 = 1e-6;

/// What a test prints for each file and picture it compared; `cargo xtask oracle` adds them up.
pub const FILE_LINE: &str = "oracle file:";
pub const PICTURE_LINE: &str = "oracle picture:";

/// Tells `cargo xtask oracle` that a corpus file (`<kind>/<name>`) was compared.
pub fn compared(path: &str) {
    println!("{FILE_LINE} {path}");
}

/// Tells it how far a picture is from the oracle's.
pub fn compared_picture(path: &str, percent: f64) {
    println!("{PICTURE_LINE} {percent}% {path}");
}

/// The oracle folder of one corpus file.
pub struct Oracle {
    folder: PathBuf,
}

impl Oracle {
    #[must_use]
    pub fn of(file: &CorpusFile) -> Self {
        Self { folder: fixtures().join("oracle").join(file.folder()).join(file.file_name()) }
    }

    #[must_use]
    pub fn has(&self, relative: &str) -> bool {
        self.folder.join(relative).is_file()
    }

    /// A JSON answer such as `info.json` or `text/0.json`.
    pub fn json(&self, relative: &str) -> Result<Value, FixtureError> {
        let path = self.folder.join(relative);
        serde_json::from_slice(&read(&path)?).map_err(|e| FixtureError::Bad { path, reason: e.to_string() })
    }

    /// Compares a bitmap with one the oracle drew, at the D5 bar.
    pub fn image(&self, relative: &str, actual: &Bitmap) -> Result<ImageDiff, FixtureError> {
        let path = self.folder.join(relative);
        let diff = compare_images(&read_png(&path)?, actual, D5_LEVELS);
        // Bitmaps of two sizes have no share of different pixels
        compared_picture(&path.to_string_lossy(), if diff.same_size { diff.percent() } else { 100.0 });
        Ok(diff)
    }
}

/// The differences between two JSON answers, one line each with its path; empty means equal.
#[must_use]
pub fn differences(expected: &Value, actual: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk("$", expected, actual, &mut out);
    out
}

fn walk(path: &str, expected: &Value, actual: &Value, out: &mut Vec<String>) {
    match (expected, actual) {
        // Numbers may differ in the last digits: maths and printing are not the same everywhere
        (Value::Number(a), Value::Number(b)) => {
            let near = a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| (a - b).abs() <= NUMBER_TOLERANCE);
            if !near {
                out.push(format!("{path}: {a} expected, {b} found"));
            }
        }
        // A wrong length is reported once; the common items are still compared
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: {} items expected, {} found", a.len(), b.len()));
            }
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                walk(&format!("{path}[{i}]"), a, b, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            // Keys of either side, each once: a missing and an extra key are both differences
            for key in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
                match (a.get(key), b.get(key)) {
                    (Some(a), Some(b)) => walk(&format!("{path}.{key}"), a, b, out),
                    (Some(_), None) => out.push(format!("{path}.{key}: missing")),
                    _ => out.push(format!("{path}.{key}: not expected")),
                }
            }
        }
        // Paths only: the values can be document text, and test fixtures are the only text that reaches here
        (a, b) if a != b => out.push(format!("{path}: {a} expected, {b} found")),
        _ => {}
    }
}
