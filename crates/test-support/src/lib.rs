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
