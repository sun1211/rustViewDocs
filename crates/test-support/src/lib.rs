//! Test: test kernel, corpus and oracle compare.

pub mod contract;
pub mod corpus;
pub mod documents;
pub mod images;
pub mod kernel;
pub mod oracle;

use std::path::PathBuf;

/// The repository's `fixtures/` folder.
#[must_use]
pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// The text of a file of v1.0, the TypeScript app that this one was ported from. It is only in the history, so a clone
/// needs all of it.
pub fn v1_file(path: &str) -> Result<String, FixtureError> {
    let bad = |reason: String| FixtureError::Bad { path: path.into(), reason };
    // The pin of the plan (`$SRC`)
    let output = std::process::Command::new("git")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["show", &format!("7ee47e8:{path}")])
        .output()
        .map_err(|error| bad(error.to_string()))?;
    // An empty text would let a comparison pass
    if !output.status.success() {
        return Err(bad(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
    }
    String::from_utf8(output.stdout).map_err(|error| bad(error.to_string()))
}

/// Why a fixture could not be used. Tests fail on it; nothing is skipped.
#[derive(Debug, thiserror::Error)]
pub enum FixtureError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{path}: {reason}")]
    Bad { path: PathBuf, reason: String },
}

pub(crate) fn read(path: &std::path::Path) -> Result<Vec<u8>, FixtureError> {
    std::fs::read(path).map_err(|source| FixtureError::Io { path: path.to_owned(), source })
}
