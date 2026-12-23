//! `cargo xtask oracle`: adds up what the oracle tests of the engine crates compared. The tests compare; this makes sure
//! that together they saw every file of the corpus, and says how close the pictures are.

use std::collections::BTreeSet;

/// The lines the tests print (`crates/test-support/src/oracle.rs`).
const FILE_LINE: &str = "oracle file: ";
const PICTURE_LINE: &str = "oracle picture: ";

/// What the tests compared.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Corpus files, each once.
    pub files: BTreeSet<String>,
    pub pictures: usize,
    /// The largest share of different pixels, in percent, and the picture that has it.
    pub worst: (f64, String),
}

/// Reads the output of the tests.
#[must_use]
pub fn read(output: &str) -> Report {
    let mut report = Report::default();
    // The runner may indent what a test printed
    for line in output.lines().map(str::trim) {
        if let Some(file) = line.strip_prefix(FILE_LINE) {
            report.files.insert(file.to_owned());
        }
        let picture = line.strip_prefix(PICTURE_LINE).and_then(|rest| rest.split_once("% "));
        if let Some((percent, name)) = picture {
            report.pictures += 1;
            // A share that cannot be read is no pass
            let percent = percent.parse().unwrap_or(f64::INFINITY);
            if percent > report.worst.0 {
                report.worst = (percent, name.to_owned());
            }
        }
    }
    report
}

/// The files of the manifest (`fixtures/corpus/MANIFEST.md`) that no test compared.
#[must_use]
pub fn missing(manifest: &str, report: &Report) -> Vec<String> {
    // Rows of the table: "| <kind>/<name> | … |"; the head and the rule have no folder
    let named = manifest.lines().filter_map(|line| line.strip_prefix("| ")?.split(" |").next());
    named.filter(|file| file.contains('/') && !report.files.contains(*file)).map(str::to_owned).collect()
}
