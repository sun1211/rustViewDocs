//! The engine as the app uses it: `.txt` against the v1.0 export, and what it refuses.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use vd_contracts::{
    AreaRenderRequest, CancelToken, CivilDateTime, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest,
    FindOptions, FontFile, OpenLimits, PageRenderRequest, RectPt, WordHandle,
};
use vd_engine::RustEngine;
use vd_formats::{LimitsProfile, limits_for};
use vd_test_support::corpus::{CorpusFile, manifest};
use vd_test_support::oracle::{Oracle, differences};

/// The engine with the bundled font pack, as the app registers it.
fn engine() -> RustEngine {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    // The same pack and manifest the app ships
    let list: Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let file = |entry: &Value| {
        let name = entry["file"].as_str().unwrap().to_owned();
        let style = serde_json::from_value(entry["style"].clone()).unwrap();
        let bytes = std::fs::read(root.join(&name)).unwrap().into();
        FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
    };
    let files: Vec<FontFile> = list["fonts"].as_array().unwrap().iter().map(file).collect();
    let engine = RustEngine::new();
    // In two calls: a later batch adds to the earlier one and substitutes keep working
    let (first, rest) = files.split_at(files.len() / 2);
    engine.register_fonts(first).unwrap();
    engine.register_fonts(rest).unwrap();
    engine
}

fn request(name: &str, bytes: &[u8], limits: OpenLimits) -> EngineOpenRequest {
    let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    EngineOpenRequest { name: name.to_owned(), bytes: Arc::from(bytes), password: None, limits, today }
}

fn desktop() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

fn open(engine: &RustEngine, name: &str, bytes: &[u8], limits: OpenLimits) -> Result<Box<dyn WordHandle>, EngineError> {
    // Every file these tests open is a Word-kind one
    match engine.open(request(name, bytes, limits), &CancelToken::default())? {
        EngineDocument::Word(handle) => Ok(handle),
        _ => panic!("not a Word document"),
    }
}

fn text_files() -> Vec<CorpusFile> {
    let found: Vec<_> = manifest().unwrap().into_iter().filter(|f| f.path.ends_with(".txt")).collect();
    assert!(found.len() >= 3, "{} .txt files", found.len());
    found
}

/// What differs between one `.txt` file here and in the export.
fn compare(engine: &RustEngine, file: &CorpusFile) -> Vec<String> {
    // What v1.0 answered for this file
    let oracle = Oracle::of(file);
    let bytes = file.bytes().unwrap();
    let name = file.file_name();
    let handle = open(engine, name, &bytes, desktop()).unwrap();
    let mut out = Vec::new();
    // Every JSON part is compared the same way
    let mut check = |what: &str, got: Value| {
        for d in differences(&oracle.json(what).unwrap(), &got) {
            out.push(format!("{} {what}: {d}", file.path));
        }
    };
    // Page geometry, warnings and detection
    let sizes: Vec<Value> = (0..handle.page_count())
        .map(|i| {
            let s = handle.page_size(i).unwrap();
            json!({ "w": s.w, "h": s.h })
        })
        .collect();
    let info = json!({
        "detected": engine.detect(&bytes, name),
        "kind": "word",
        "count": handle.page_count(),
        "sizes": sizes,
        "info": handle.info(),
        "warnings": handle.warnings(),
        "missingFonts": handle.missing_fonts(),
    });
    check("info.json", info);
    // Text layer and links of each exported page
    let mut all_text = 0;
    for i in 0..handle.page_count().min(5) {
        if oracle.has(&format!("text/{i}.json")) {
            check(&format!("text/{i}.json"), json!(handle.text_runs(i)));
            check(&format!("links/{i}.json"), json!(handle.links(i)));
            all_text += 1;
        }
    }
    assert!(all_text > 0, "{}: no text pages in the export", file.path);
    // Plain text has no headings: the export says so too
    check("outline.json", json!(handle.outline()));
    // The same queries, asked of this handle
    let finds: Vec<Value> = oracle
        .json("find.json")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            let match_case = q["matchCase"].as_bool().unwrap_or(false);
            let options = FindOptions { match_case, whole_word: false, max_results: None };
            let hits = handle.find(q["query"].as_str().unwrap(), &options, &CancelToken::default()).unwrap();
            let mut found = q.clone();
            found["hits"] = json!(hits);
            found
        })
        .collect();
    check("find.json", json!(finds));
    // Pixels: the whole pages at both scales and the zoomed tile
    // Rendered pages within the D5 bar
    let mut pictures = 0;
    let cancel = CancelToken::default();
    for i in 0..handle.page_count().min(3) {
        for scale in [1u32, 2] {
            let what = format!("pixels/{i}@{scale}.png");
            if oracle.has(&what) {
                let request = PageRenderRequest { page: i, scale: f64::from(scale) };
                let diff = oracle.image(&what, &handle.render(&request, &cancel).unwrap()).unwrap();
                pictures += 1;
                if !diff.within_d5() {
                    out.push(format!("{} {what}: {}% differ", file.path, diff.percent()));
                }
            }
        }
    }
    // The zoomed tile goes through the area path
    let what = "pixels/0@4-tile.png";
    if oracle.has(what) {
        let size = handle.page_size(0).unwrap();
        let area = RectPt { x: 0.0, y: 0.0, w: size.w / 4.0, h: size.h / 4.0 };
        let request = AreaRenderRequest { page: 0, scale: 4.0, area };
        let diff = oracle.image(what, &handle.render_area(&request, &cancel).unwrap()).unwrap();
        pictures += 1;
        if !diff.within_d5() {
            out.push(format!("{} {what}: {}% differ", file.path, diff.percent()));
        }
    }
    // An export without pictures would compare nothing
    assert!(pictures >= 3, "{}: only {pictures} pictures in the export", file.path);
    out
}

#[test]
fn oracle_text_every_txt_file_matches_v1() {
    let engine = engine();
    let found: Vec<String> = text_files().iter().flat_map(|f| compare(&engine, f)).collect();
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
}

#[test]
fn engine_refuses_formats_without_a_reader() {
    let engine = engine();
    // One file of every other kind in the corpus: a typed error, never a panic
    let mut seen = 0;
    // Detection agrees: nothing unfinished is offered
    for file in manifest().unwrap().iter().filter(|f| !f.path.ends_with(".txt")) {
        let bytes = file.bytes().unwrap();
        let found = open(&engine, file.file_name(), &bytes, desktop());
        assert!(matches!(found, Err(EngineError::UnsupportedFormat { .. })), "{}", file.path);
        assert_eq!(engine.detect(&bytes, file.file_name()), None, "{}", file.path);
        seen += 1;
    }
    assert!(seen > 100, "{seen}");
}

#[test]
fn engine_names_the_format_it_cannot_read() {
    let engine = engine();
    // The error carries the format name for the message
    let error = |name: &str, bytes: &[u8]| match open(&engine, name, bytes, desktop()) {
        Err(EngineError::UnsupportedFormat { format, legacy }) => (format, legacy),
        other => panic!("{other:?}", other = other.map(|_| ())),
    };
    // Recognised, unrecognised and empty-container files
    assert_eq!(error("a.pdf", b"%PDF-1.7\n"), ("pdf".to_owned(), false));
    assert_eq!(error("a.bin", &[0, 1, 2, 3]), ("unknown".to_owned(), false));
    assert_eq!(error("a.zip", b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"), ("zip".to_owned(), false));
    // An old binary container says that converting the file would help
    assert!(error("a.doc", &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]).1);
}

#[test]
fn engine_applies_the_file_limit_and_the_cancel_token() {
    let engine = engine();
    // At the limit opens, one byte over does not
    let limits = OpenLimits { max_file_bytes: 4, ..desktop() };
    assert!(open(&engine, "a.txt", b"four", limits).is_ok());
    let over = open(&engine, "a.txt", b"five!", limits).map(|_| ());
    assert_eq!(over, Err(EngineError::Limit { limit: "maxFileBytes".into(), value: Some(5), max: Some(4) }));
    // A cancelled request is not parsed
    let cancel = CancelToken::default();
    cancel.cancel();
    let cancelled = engine.open(request("a.txt", b"text", desktop()), &cancel).map(|_| ());
    assert_eq!(cancelled, Err(EngineError::Cancelled));
}

#[test]
fn engine_cuts_a_long_text_at_the_page_limit_and_says_so() {
    let engine = engine();
    // More lines than two pages hold
    let text = "line\n".repeat(500);
    let handle = open(&engine, "a.txt", text.as_bytes(), OpenLimits { max_pages: 2, ..desktop() }).unwrap();
    assert_eq!(handle.page_count(), 2);
    let codes: Vec<String> = handle.warnings().iter().map(|w| json!(w.code).as_str().unwrap().to_owned()).collect();
    assert_eq!(codes, ["pages-truncated", "fonts-substituted"]);
}

#[test]
fn engine_handle_checks_pages_and_render_requests() {
    let engine = engine();
    let handle = open(&engine, "a.txt", b"Hello", desktop()).unwrap();
    // A page that is not there
    assert!(matches!(handle.page_size(1), Err(EngineError::Validation { .. })));
    let cancel = CancelToken::default();
    let at = |page, scale| handle.render(&PageRenderRequest { page, scale }, &cancel).map(|_| ());
    assert!(matches!(at(9, 1.0), Err(EngineError::Validation { .. })));
    assert_eq!(at(0, 1e6), Err(EngineError::OutOfMemory));
    // Absurd scales and cancellation are typed errors
    cancel.cancel();
    assert_eq!(at(0, 1.0), Err(EngineError::Cancelled));
    assert!(handle.text_runs(9).is_empty() && handle.links(9).is_empty());
}
