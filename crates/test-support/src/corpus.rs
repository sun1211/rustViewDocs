//! The frozen corpus (`fixtures/corpus/MANIFEST.md`).

use crate::{FixtureError, fixtures, read};
use std::path::PathBuf;

/// One corpus file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusFile {
    /// Path below the corpus folder: `<kind>/<name>`.
    pub path: String,
    /// The name the file had in the `$SRC` test that built it.
    pub original_name: String,
    /// Test data of the v1.0 builders.
    pub password: Option<String>,
}

impl CorpusFile {
    /// The kind folder the file is in.
    #[must_use]
    pub fn folder(&self) -> &str {
        self.path.split('/').next().unwrap_or_default()
    }

    /// The file name inside its folder.
    #[must_use]
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or_default()
    }

    pub fn bytes(&self) -> Result<Vec<u8>, FixtureError> {
        read(&fixtures().join("corpus").join(&self.path))
    }
}

/// Every file the manifest lists, in its order.
pub fn manifest() -> Result<Vec<CorpusFile>, FixtureError> {
    let path: PathBuf = fixtures().join("corpus/MANIFEST.md");
    let text =
        String::from_utf8(read(&path)?).map_err(|e| FixtureError::Bad { path: path.clone(), reason: e.to_string() })?;
    // The manifest is the list of record: a file on disk that it does not name is not used
    let mut files = Vec::new();
    // Table rows after the header and its rule; a cell holding "|" is written "\|"
    for row in text.lines().filter(|l| l.starts_with("| ")).skip(1) {
        let cells: Vec<String> =
            row.replace("\\|", "\u{0}").split('|').map(|c| c.trim().replace('\u{0}', "|")).collect();
        let (Some(file), Some(original), Some(password)) = (cells.get(1), cells.get(2), cells.get(3)) else {
            return Err(FixtureError::Bad { path, reason: format!("short row: {row}") });
        };
        if file.starts_with("---") {
            continue;
        }
        // An empty password cell means the file needs none
        files.push(CorpusFile {
            path: file.clone(),
            original_name: original.clone(),
            password: (!password.is_empty()).then(|| password.clone()),
        });
    }
    Ok(files)
}
