//! The documents of the v1.0 end-to-end tests, by the names its harness gives them.
// Ported: $SRC apps/desktop/e2e/lib/fixtures.mjs (the files are frozen in `fixtures/corpus`)

use std::path::{Path, PathBuf};

use vd_test_support::corpus::{CorpusFile, manifest};

use crate::Result;

/// Key and file name. Two keys that v1.0 made with the same bytes have two files here as well.
const NAMES: &[(&str, &str)] = &[
    ("report", "Quarterly report.docx"),
    ("features", "Review draft.docx"),
    ("photoReport", "Photo report.docx"),
    ("photoLong", "Photo long.docx"),
    ("photoPng", "Photo png.docx"),
    ("photoDeck", "Photo deck.pptx"),
    ("scanPdf", "Scan.pdf"),
    ("scanFlate", "Scan flate.pdf"),
    ("long", "Long report.docx"),
    ("tall", "Tall sheet.xlsx"),
    ("stale", "Stale values.xlsx"),
    ("longText", "Long text.xlsx"),
    ("guide", "Style guide.docx"),
    ("budget", "Budget 2026.xlsx"),
    ("sheetFeatures", "Chart and links.xlsx"),
    ("calc", "Calculator.xlsx"),
    ("deck", "Pitch deck.pptx"),
    ("secret", "Secret.docx"),
    ("manual", "Field manual.pdf"),
    ("poster", "Field poster.vectorcraft"),
    ("design", "Trail app.figcraft"),
    ("figma", "Wallet screens.fig"),
    ("designBare", "Bare design.figcraft"),
    ("designBroken", "Broken.figcraft"),
    ("designNewer", "Newer.figcraft"),
    ("designAsDocx", "Actually a design.docx"),
    ("vecPacked", "Packed art.vectorcraft"),
    ("vecOld", "Old art.drawcraft"),
    ("vecBroken", "Broken.vectorcraft"),
    ("vecNewer", "Newer.vectorcraft"),
    ("vecAsDocx", "Actually vector.docx"),
    ("pdfSecret", "Secret.pdf"),
    ("pdfRepaired", "Repaired.pdf"),
    ("pdfBroken", "Broken.pdf"),
    ("pdfAsDocx", "Actually a PDF.docx"),
    ("broken", "Broken.docx"),
    ("empty", "Empty.docx"),
    ("legacy", "Old deck.ppt"),
    ("renamed", "Actually a workbook.docx"),
    ("text", "Notes.txt"),
    ("markdown", "Readme.md"),
    ("html", "Page.html"),
    ("rtf", "Memo.rtf"),
    ("csv", "Data.csv"),
    ("tsv", "Data.tsv"),
];

/// Copies with their real names in a folder of this run: a test may change or delete them.
pub struct Fixtures {
    dir: PathBuf,
}

impl Fixtures {
    pub fn prepare(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        // The corpus has numbers in its names, a test needs the real ones
        let files = manifest().map_err(|error| error.to_string())?;
        for (key, name) in NAMES {
            // The one file without bytes is not in the corpus
            let bytes = if *key == "empty" { Vec::new() } else { find(&files, name)? };
            std::fs::write(dir.join(name), bytes).map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(Self { dir: dir.to_path_buf() })
    }

    /// Every name as a user sees it.
    pub(crate) fn names() -> impl Iterator<Item = &'static str> {
        NAMES.iter().map(|(_, name)| *name)
    }

    /// The document that v1.0 calls `key`.
    pub fn path(&self, key: &str) -> Result<PathBuf> {
        let name = NAMES.iter().find(|(known, _)| *known == key).ok_or_else(|| format!("no fixture {key}"))?.1;
        Ok(self.dir.join(name))
    }
}

fn find(files: &[CorpusFile], name: &str) -> Result<Vec<u8>> {
    let file =
        files.iter().find(|file| file.original_name == name).ok_or_else(|| format!("no {name} in the corpus"))?;
    file.bytes().map_err(|error| error.to_string())
}
