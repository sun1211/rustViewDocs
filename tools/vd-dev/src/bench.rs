//! The time of each phase of "open a document and show its first page", and a digest of what the user would see: an
//! optimisation must leave every digest as it was.
// Ported: $SRC apps/desktop/e2e/{bench-engine,digest-engine}.mjs

use std::path::{Path, PathBuf};
use std::time::Instant;

use sha2::{Digest, Sha256};
use vd_contracts::{CellRange, EngineError};
use vd_engine::RustEngine;

use crate::document::{self, Document};

/// The median of five, as v1.0.
pub const RUNS: usize = 5;
/// 150 % zoom on a screen with two pixels per point.
const RETINA: f64 = 3.0;
/// `THUMBNAIL_SCALE` of `render-service.ts`: a page is then about 120 px wide.
const THUMBNAIL: f64 = 0.2;
/// The digest looks at so many pages: the text of the first 30, the pixels of the first 12, sharp and small.
const TEXT_PAGES: u32 = 30;
const PIXEL_PAGES: u32 = 12;
const PIXEL_SCALES: [f64; 2] = [2.5, 0.4];

/// The files of a folder and those below it, by name.
fn files(folder: &Path) -> Result<Vec<PathBuf>, EngineError> {
    let failed = |error: std::io::Error| EngineError::Storage { message: error.kind().to_string() };
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        // Folders are walked in the same way
        if path.is_dir() { found.extend(files(&path)?) } else { found.push(path) }
    }
    // The system gives them in any order
    found.sort();
    Ok(found)
}

/// What a step returns, and its milliseconds.
fn timed<T>(step: impl FnOnce() -> Result<T, EngineError>) -> Result<(T, f64), EngineError> {
    let start = Instant::now();
    let done = step()?;
    Ok((done, start.elapsed().as_secs_f64() * 1000.0))
}

/// The phases of one document, in the order in which the app goes through them.
fn phases(engine: &RustEngine, path: &Path) -> Result<Vec<(&'static str, f64)>, EngineError> {
    // Read, recognised, parsed and laid out: the number of pages is part of it
    let (document, open) = timed(|| {
        let document = document::open_with(engine, path, None)?;
        document.count();
        Ok(document)
    })?;
    let mut times = vec![("open", open)];
    if let Document::Sheet(book) = &document {
        times.push(("geometry", timed(|| book.geometry(0))?.1));
        // What a large window shows
        let range = CellRange { first_row: 0, first_col: 0, last_row: 60, last_col: 20 };
        times.push(("window", timed(|| book.window(0, range))?.1));
        return Ok(times);
    }
    let count = document.count();
    times.push(("sizes", timed(|| (0..count).map(|page| document.size(page)).collect::<Result<Vec<_>, _>>())?.1));
    times.push(("render", timed(|| document.render(0, RETINA))?.1));
    times.push(("content", timed(|| Ok(document.content(0)))?.1));
    times.push(("thumb", timed(|| document.render(0, THUMBNAIL))?.1));
    // One more page: what each costs from here on
    times.push(("render2", timed(|| document.render(1.min(count.saturating_sub(1)), RETINA))?.1));
    Ok(times)
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or_default()
}

/// One line per phase: `docx 1 page: open`, a tab, and the median in milliseconds.
pub fn bench(folder: &Path, runs: usize) -> Result<String, EngineError> {
    let paths = files(folder)?;
    let mut all: Vec<(String, Vec<f64>)> = Vec::new();
    // The first run makes the lines
    let mut add = |name: String, time: f64| match all.iter_mut().find(|(known, _)| *known == name) {
        Some((_, times)) => times.push(time),
        None => all.push((name, vec![time])),
    };
    for _ in 0..runs.max(1) {
        // A new engine each time: the first document after a start is what the user waits for
        let (fonts, read) = timed(document::fonts)?;
        let (engine, register) = timed(|| document::engine(&fonts))?;
        // The names of v1.0
        add("boot: read font pack".to_owned(), read);
        add("boot: createViewer (register fonts)".to_owned(), register);
        for path in &paths {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            for (phase, time) in phases(&engine, path)? {
                add(format!("{name}: {phase}"), time);
            }
        }
    }
    // In the order in which the first run came to them
    let lines = all.into_iter().map(|(name, times)| format!("{name}\t{:.3}", median(times)));
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

/// What a document shows, in one hash. Every number is written in full, so that the smallest change is seen.
fn look(document: &Document) -> Result<Sha256, EngineError> {
    let mut hash = Sha256::new();
    if let Document::Sheet(book) = document {
        // The beginning of each sheet, with its geometry and the styles
        hash.update(format!("{:?}", book.styles()));
        for (sheet, _) in (0_u32..).zip(book.sheets()) {
            let range = CellRange { first_row: 0, first_col: 0, last_row: 80, last_col: 30 };
            hash.update(format!("{:?}{:?}", book.geometry(sheet)?, book.window(sheet, range)?));
        }
        return Ok(hash);
    }
    let count = document.count();
    hash.update(count.to_le_bytes());
    for page in 0..count.min(TEXT_PAGES) {
        hash.update(format!("{:?}{:?}", document.size(page)?, document.content(page)));
    }
    // The pixels as they are, sharp and as a thumbnail
    for (page, scale) in (0..count.min(PIXEL_PAGES)).flat_map(|page| PIXEL_SCALES.map(|scale| (page, scale))) {
        if let Some(bitmap) = document.render(page, scale)? {
            hash.update(format!("{}x{}", bitmap.width, bitmap.height));
            hash.update(&bitmap.rgba);
        }
    }
    // All of the text, also of the pages that were not looked at
    hash.update(document.text());
    Ok(hash)
}

/// One line per file: its name, a tab, and the beginning of its hash, or how it was refused.
pub fn digest(folder: &Path) -> Result<String, EngineError> {
    let engine = document::engine(&document::fonts()?)?;
    let mut lines = Vec::new();
    for path in files(folder)? {
        // A damaged file has a digest too: the key of its error
        let shown = document::open_with(&engine, &path, None).and_then(|document| look(&document));
        let shown = match shown {
            Ok(hash) => hash.finalize().iter().take(8).map(|byte| format!("{byte:02x}")).collect(),
            Err(error) => crate::output::error(&error),
        };
        // Written the same on every system, so that two lists can be compared
        let name = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        lines.push(format!("{name}\t{shown}"));
    }
    Ok(lines.join("\n"))
}
