//! The engine as the app uses it: `.txt` and `.docx` against the v1.0 export, and what it refuses.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use vd_contracts::{
    AreaRenderRequest, CancelToken, CellRange, CellView, CivilDateTime, DocumentEngine, EngineDocument, EngineError,
    EngineOpenRequest, FindOptions, FontFile, OpenLimits, PageRenderRequest, PagedHandle, PdfHandle, RectPt, Secret,
    SheetHandle, ShowStartOptions, SlideRenderRequest, SlidesHandle, WordHandle,
};
use vd_engine::RustEngine;
use vd_formats::{LimitsProfile, limits_for};
use vd_test_support::corpus::{CorpusFile, manifest};
use vd_test_support::oracle::{Oracle, differences};

/// PDF files of the corpus, and the pictures the export holds for them.
const PDF_FILES: usize = 615;
const PDF_PICTURES: usize = 1370;
/// The export of those files that hold a document: text pages, links pages, outlines, searches and queries.
const PDF_PARTS: PdfParts = PdfParts { text: 549, links: 549, outlines: 438, finds: 1314 };

/// Text parts of the export that were compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PdfParts {
    text: usize,
    links: usize,
    outlines: usize,
    finds: usize,
}

#[path = "../../office/tests/common/objects.rs"]
mod objects;

use objects::exported;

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
    let mut wanted = request(name, &bytes, desktop());
    wanted.password = file.password.as_deref().map(Secret::new);
    let handle = match engine.open(wanted, &CancelToken::default()) {
        Ok(EngineDocument::Word(handle)) => handle,
        other => return vec![format!("{}: did not open: {:?}", file.path, other.map(|_| "not a Word document"))],
    };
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
    let mut info = json!({
        "kind": "word",
        "count": handle.page_count(),
        "sizes": sizes,
        "info": handle.info(),
        "warnings": handle.warnings(),
        "missingFonts": handle.missing_fonts(),
    });
    // v1.0 detects from the first 64 KiB and records nothing when that head names no format
    if let Some(detected) = engine.detect(&bytes[..bytes.len().min(65_536)], name) {
        info["detected"] = json!(detected);
    }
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
                // For the step record: the worst pictures
                println!("pixels {} {what}: {}%", file.path, diff.percent());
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
        println!("pixels {} {what}: {}%", file.path, diff.percent());
        if !diff.within_d5() {
            out.push(format!("{} {what}: {}% differ", file.path, diff.percent()));
        }
    }
    // An export without pictures would compare nothing
    assert!(pictures >= 2, "{}: only {pictures} pictures in the export", file.path);
    out
}

#[test]
fn oracle_text_every_txt_file_matches_v1() {
    let engine = engine();
    let found: Vec<String> = text_files().iter().flat_map(|f| compare(&engine, f)).collect();
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
}

fn word_files() -> Vec<CorpusFile> {
    let endings = [".docx", ".docm", ".dotx", ".dotm", ".doc", ".dot", ".rtf", ".odt", ".html", ".md"];
    manifest().unwrap().into_iter().filter(|f| endings.iter().any(|e| f.path.ends_with(e))).collect()
}

#[test]
fn oracle_word_every_word_file_matches_v1() {
    // Every Word file of the corpus, the older and the text formats included
    let engine = engine();
    let mut found = Vec::new();
    let (mut compared, mut refused) = (Vec::new(), 0);
    // Files v1.0 read as something else are not Word files here either
    for file in word_files() {
        let recorded = Oracle::of(&file).json("info.json").unwrap();
        let bytes = file.bytes().unwrap();
        // v1.0 refused it: the same class of error, without a password as in the export
        if let Some(class) = recorded["error"].as_str() {
            let mut wanted = request(file.file_name(), &bytes, desktop());
            wanted.password = file.password.as_deref().map(Secret::new);
            let got = engine.open(wanted, &CancelToken::default());
            let got = got.err().map(|e| e.class_name().to_owned());
            if got.as_deref() != Some(class) {
                found.push(format!("{}: v1.0 {class}, here {got:?}", file.path));
            }
            refused += 1;
        } else if recorded["kind"] == "word" {
            found.extend(compare(&engine, &file));
            compared.push(file.path.clone());
        }
    }
    // The files covered, for the step record
    println!("compared {} and refused {refused}:\n{}", compared.len(), compared.join("\n"));
    assert!(compared.len() > 20 && refused > 5, "{} compared, {refused} refused", compared.len());
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
}

/// What differs between one PDF's text layer and the export: runs and links of each exported page, bookmarks and the
/// three searches.
fn compare_pdf_text(file: &CorpusFile, oracle: &Oracle, handle: &dyn PdfHandle) -> (PdfParts, Vec<String>) {
    // Each part is counted, so a comparison that did not happen is seen
    let mut parts = PdfParts::default();
    let mut found = Vec::new();
    let mut check = |what: &str, got: Value| {
        for d in differences(&oracle.json(what).unwrap(), &got) {
            found.push(format!("{} {what}: {d}", file.path));
        }
    };
    // In the order the export asked: text and links page by page
    // The export holds the first pages only
    for i in 0..handle.page_count() {
        if oracle.has(&format!("text/{i}.json")) {
            check(&format!("text/{i}.json"), json!(handle.text_runs(i)));
            parts.text += 1;
        }
        if oracle.has(&format!("links/{i}.json")) {
            check(&format!("links/{i}.json"), json!(handle.links(i)));
            parts.links += 1;
        }
    }
    // Then the bookmarks
    check("outline.json", json!(handle.outline()));
    parts.outlines += 1;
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
            let mut answered = q.clone();
            answered["hits"] = json!(hits);
            parts.finds += 1;
            answered
        })
        .collect();
    check("find.json", json!(finds));
    (parts, found)
}

/// What differs between one PDF here and in the export: page sizes, info, warnings, missing fonts, text, links,
/// bookmarks, searches and pixels.
fn compare_pdf(engine: &RustEngine, file: &CorpusFile) -> (usize, PdfParts, Vec<String>) {
    let oracle = Oracle::of(file);
    let recorded = oracle.json("info.json").unwrap();
    let bytes = file.bytes().unwrap();
    let mut wanted = request(file.file_name(), &bytes, desktop());
    wanted.password = file.password.as_deref().map(Secret::new);
    // Opened as the export opened it, with the password of the corpus list
    let cancel = CancelToken::default();
    let opened = engine.open(wanted, &cancel);
    // v1.0 refused it: the same class of error
    if let Some(class) = recorded["error"].as_str() {
        let got = opened.err().map(|e| e.class_name().to_owned());
        let same = got.as_deref() == Some(class);
        let found = (!same).then(|| format!("{}: v1.0 {class}, here {got:?}", file.path));
        return (0, PdfParts::default(), found.into_iter().collect());
    }
    let handle = match opened {
        Ok(EngineDocument::Pdf(handle)) => handle,
        other => {
            let found = format!("{}: not opened as a PDF: {:?}", file.path, other.err());
            return (0, PdfParts::default(), vec![found]);
        }
    };
    // What is known right after opening comes first, as in the export
    let count = handle.page_count();
    // The export records at most this many sizes, right after opening
    let sizes: Vec<Value> = (0..count.min(1000)).map(|i| json!(handle.page_size(i).unwrap())).collect();
    let info = json!({
        "kind": "pdf",
        "count": count,
        "sizes": sizes,
        "info": handle.info(),
        "warnings": handle.warnings(),
        "missingFonts": handle.missing_fonts(),
    });
    // Detection is compared by its own test
    let mut expected = recorded;
    expected.as_object_mut().unwrap().remove("detected");
    let mut found: Vec<String> =
        differences(&expected, &info).iter().map(|d| format!("{} info.json: {d}", file.path)).collect();
    let (parts, text) = compare_pdf_text(file, &oracle, handle.as_ref());
    found.extend(text);
    // Each picture counts, whether it matches or not
    let mut pictures = 0;
    let mut check = |what: &str, got: Result<vd_contracts::Bitmap, EngineError>| {
        pictures += 1;
        match got.map(|b| oracle.image(what, &b)) {
            Ok(Ok(diff)) if diff.within_d5() => {}
            Ok(Ok(diff)) => found.push(format!("{} {what}: {}% differ", file.path, diff.percent())),
            Ok(Err(e)) => found.push(format!("{} {what}: {e}", file.path)),
            Err(e) => found.push(format!("{} {what}: {e}", file.path)),
        }
    };
    // The first three pages at both scales, and one tile of the first page
    for page in 0..count.min(3) {
        for scale in [1u32, 2] {
            let what = format!("pixels/{page}@{scale}.png");
            if oracle.has(&what) {
                let request = PageRenderRequest { page, scale: f64::from(scale) };
                check(&what, handle.render(&request, &cancel));
            }
        }
    }
    // The tile is the top left sixteenth of the page
    if oracle.has("pixels/0@4-tile.png") {
        let size = handle.page_size(0).unwrap();
        let area = RectPt { x: 0.0, y: 0.0, w: size.w / 4.0, h: size.h / 4.0 };
        check("pixels/0@4-tile.png", handle.render_area(&AreaRenderRequest { page: 0, scale: 4.0, area }, &cancel));
    }
    (pictures, parts, found)
}

#[test]
fn oracle_pdf_every_pdf_matches_v1() {
    // Every PDF of the corpus, shared between a few threads: a handle stays on the thread that opened it
    let engine = engine();
    let files: Vec<CorpusFile> = manifest().unwrap().into_iter().filter(|f| f.path.ends_with(".pdf")).collect();
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(4);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                // Each worker takes the next file until there are none
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = compare_pdf(&engine, file);
                    results.lock().unwrap().push(result);
                }
            });
        }
    });
    let results = results.into_inner().unwrap();
    let pictures: usize = results.iter().map(|r| r.0).sum();
    // The parts compared are added up over the files
    let sum = |a: PdfParts, b: PdfParts| PdfParts {
        text: a.text + b.text,
        links: a.links + b.links,
        outlines: a.outlines + b.outlines,
        finds: a.finds + b.finds,
    };
    let parts = results.iter().map(|r| r.1).fold(PdfParts::default(), sum);
    let mut found: Vec<String> = results.into_iter().flat_map(|r| r.2).collect();
    found.sort();
    // The files and pictures covered, for the step record
    println!("{} PDF files, {pictures} pictures, {parts:?} compared", files.len());
    assert_eq!((files.len(), pictures, parts), (PDF_FILES, PDF_PICTURES, PDF_PARTS));
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
}

/// What differs between one deck here and in the export; the same parts v1.0 recorded.
fn compare_deck(file: &CorpusFile, oracle: &Oracle, mut deck: Box<dyn SlidesHandle>) -> Vec<String> {
    // Every JSON part is compared the same way
    let mut out = Vec::new();
    let count = deck.slide_count();
    let size = deck.slide_size();
    // Recorded right after opening, before any slide was drawn
    let sizes: Vec<Value> = (0..count.min(1000)).map(|_| json!({ "w": size.w, "h": size.h })).collect();
    // The info part is compared without the detection, which needs the head
    let info = json!({
        "kind": "slides",
        "count": count,
        "sizes": sizes,
        "info": deck.info(),
        "warnings": deck.warnings(),
        "missingFonts": deck.missing_fonts(),
    });
    // Text layer and links of each exported slide
    let mut recorded = oracle.json("info.json").unwrap();
    recorded.as_object_mut().unwrap().remove("detected");
    for d in differences(&recorded, &info) {
        out.push(format!("{} info.json: {d}", file.path));
    }
    let mut check = |what: &str, got: Value| {
        for d in differences(&oracle.json(what).unwrap(), &got) {
            // The same queries, asked of this deck
            out.push(format!("{} {what}: {d}", file.path));
        }
    };
    for i in 0..count {
        if oracle.has(&format!("text/{i}.json")) {
            check(&format!("text/{i}.json"), json!(deck.text_runs(i)));
            check(&format!("links/{i}.json"), json!(deck.links(i)));
        }
    }
    check("outline.json", json!(deck.outline()));
    let cancel = CancelToken::default();
    // Pixels within the D5 bar
    let queries = oracle.json("find.json").unwrap();
    let finds: Vec<Value> = queries
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            let match_case = q["matchCase"].as_bool().unwrap_or(false);
            let options = FindOptions { match_case, whole_word: false, max_results: None };
            let mut found = q.clone();
            found["hits"] = json!(deck.find(q["query"].as_str().unwrap(), &options, &cancel).unwrap());
            // Animated steps and frame times come from the show
            found
        })
        .collect();
    check("find.json", json!(finds));
    // The first slides, fully built, at both scales
    let mut pictures = Vec::new();
    for i in 0..count.min(3) {
        for scale in [1u32, 2] {
            let what = format!("pixels/{i}@{scale}.png");
            if oracle.has(&what) {
                let request = SlideRenderRequest { slide: i, scale: f64::from(scale), step: None };
                let diff = oracle.image(&what, &deck.render(&request, &cancel).unwrap()).unwrap();
                println!("pixels {} {what}: {}%", file.path, diff.percent());
                if !diff.within_d5() {
                    pictures.push(format!("{} {what}: {}% differ", file.path, diff.percent()));
                }
            }
        }
    }
    // Every click of the first three slides, as the export walked the show
    if oracle.has("show.json") {
        let slides: Vec<_> = (0..count.min(3)).map(|i| deck.slide_info(i).unwrap()).collect();
        // A differing picture is reported after the data, which explains it
        let show = deck.show();
        let steps = match show.start(&ShowStartOptions::default()) {
            Ok(first) => {
                let mut steps = vec![first];
                for _ in 0..200 {
                    match show.next() {
                        Some(step) if step.slide < 3 => steps.push(step),
                        _ => break,
                    }
                }
                steps
            }
            Err(e) => return vec![format!("{}: the show did not start: {e:?}", file.path)],
        };
        check("show.json", json!({ "customShows": show.custom_shows(), "steps": steps, "slides": slides }));
    }
    out.extend(pictures);
    out
}

fn slide_files() -> Vec<CorpusFile> {
    manifest().unwrap().into_iter().filter(|f| f.path.starts_with("slides/")).collect()
}

#[test]
fn oracle_slides_every_deck_matches_v1() {
    // Every deck of the corpus, the refused ones included
    let engine = engine();
    let mut found = Vec::new();
    let (mut compared, mut refused) = (0, 0);
    for file in slide_files() {
        let oracle = Oracle::of(&file);
        let recorded = oracle.json("info.json").unwrap();
        // Encrypted decks open with the manifest password
        let bytes = file.bytes().unwrap();
        let mut wanted = request(file.file_name(), &bytes, desktop());
        wanted.password = file.password.as_deref().map(Secret::new);
        let got = engine.open(wanted, &CancelToken::default());
        // v1.0 refused it: the same class of error
        if let Some(class) = recorded["error"].as_str() {
            let got = got.err().map(|e| e.class_name().to_owned());
            if got.as_deref() != Some(class) {
                found.push(format!("{}: v1.0 {class}, here {got:?}", file.path));
            }
            // A file v1.0 opened must open here
            refused += 1;
        } else {
            match got {
                Ok(EngineDocument::Slides(deck)) => found.extend(compare_deck(&file, &oracle, deck)),
                other => found.push(format!("{}: did not open: {:?}", file.path, other.map(|_| "not slides"))),
            }
            compared += 1;
        }
    }
    println!("compared {compared} and refused {refused}");
    assert!(compared > 20, "{compared} compared, {refused} refused");
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
}

/// Every corpus file v1.0 opened as a workbook, and every one in `sheet/` it refused.
fn sheet_files() -> Vec<CorpusFile> {
    // Workbooks with other extensions live in other folders
    let is_sheet = |f: &CorpusFile| {
        let recorded = Oracle::of(f).json("info.json").unwrap();
        recorded["kind"] == "sheet" || (f.path.starts_with("sheet/") && recorded["error"].is_string())
    };
    manifest().unwrap().into_iter().filter(|f| !f.path.starts_with("images/")).filter(is_sheet).collect()
}

/// The first rows and columns, as the export took them.
const EXPORTED: CellRange = CellRange { first_row: 0, first_col: 0, last_row: 199, last_col: 25 };

/// One open workbook against its export.
fn compare_book(file: &CorpusFile, oracle: &Oracle, book: &dyn SheetHandle) -> Vec<String> {
    let mut found = Vec::new();
    // One difference per export file is enough to point at
    let mut check = |name: &str, want: Option<Value>, got: Value| {
        let Some(want) = want else { return };
        if let Some(first) = differences(&want, &got).into_iter().next() {
            found.push(format!("{}: {name}: {first}", file.path));
        }
    };
    // A call v1.0 saw fail is not compared
    let recorded = |name: &str| oracle.json(name).ok().filter(|v| v["error"].is_null());
    // The workbook as a whole
    let info = oracle.json("info.json").unwrap();
    check("info", Some(info["info"].clone()), json!(book.info()));
    check("count", Some(info["count"].clone()), json!(book.sheets().len()));
    check("sheets", recorded("sheets.json"), json!(book.sheets()));
    check("styles", recorded("styles.json"), json!(book.styles()));
    // The export covered at most five sheets
    for index in 0..u32::try_from(book.sheets().len().min(5)).unwrap() {
        let geometry = book.geometry(index).unwrap();
        check(&format!("geometry/{index}"), recorded(&format!("geometry/{index}.json")), json!(geometry));
        let cells = book.window(index, EXPORTED).unwrap();
        check(&format!("window/{index}"), recorded(&format!("window/{index}.json")), json!(cells));
        let infos: Vec<_> = cells.iter().take(20).map(|c| book.cell_info(index, c.row, c.col).unwrap()).collect();
        check(&format!("cells/{index}"), recorded(&format!("cells/{index}.json")), json!(infos));
        let objects = book.objects(index).unwrap();
        let want = recorded(&format!("objects/{index}.json")).map(exported);
        check(&format!("objects/{index}"), want, exported(json!(objects)));
    }
    check("outline", recorded("outline.json"), json!(book.outline()));
    // The searches the export ran
    for query in recorded("find.json").iter().flat_map(|f| f.as_array()).flatten() {
        let match_case = query["matchCase"].as_bool().unwrap_or(false);
        let options = FindOptions { match_case, ..FindOptions::default() };
        let text = query["query"].as_str().unwrap();
        let hits = book.find(text, &options, &CancelToken::default()).unwrap();
        check(&format!("find {text:?}"), Some(query["hits"].clone()), json!(hits));
    }
    // Sheets read after opening add their warnings, as v1.0's did by the end of its export
    found
}

#[test]
fn oracle_sheet_every_workbook_matches_v1() {
    let engine = engine();
    let mut found = Vec::new();
    let (mut compared, mut refused) = (0, 0);
    // Each with the manifest password
    for file in sheet_files() {
        let oracle = Oracle::of(&file);
        let recorded = oracle.json("info.json").unwrap();
        let bytes = file.bytes().unwrap();
        let mut wanted = request(file.file_name(), &bytes, desktop());
        wanted.password = file.password.as_deref().map(Secret::new);
        // Refusals are part of the behaviour
        let got = engine.open(wanted, &CancelToken::default());
        // v1.0 refused it: the same class of error
        if let Some(class) = recorded["error"].as_str() {
            let got = got.err().map(|e| e.class_name().to_owned());
            if got.as_deref() != Some(class) {
                found.push(format!("{}: v1.0 {class}, here {got:?}", file.path));
            }
            refused += 1;
        } else {
            // An opened workbook is compared in full
            match got {
                Ok(EngineDocument::Sheet(book)) => {
                    let warnings = json!(book.warnings());
                    found.extend(
                        differences(&recorded["warnings"], &warnings)
                            .into_iter()
                            .take(1)
                            .map(|d| format!("{}: warnings: {d}", file.path)),
                    );
                    found.extend(compare_book(&file, &oracle, book.as_ref()));
                }
                other => found.push(format!("{}: did not open: {:?}", file.path, other.err())),
            }
            compared += 1;
        }
    }
    // The count guards against an empty comparison
    println!("compared {compared} and refused {refused}");
    assert!(compared > 20, "{compared} compared, {refused} refused");
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
}

#[test]
fn oracle_sheet_recalculated_cells_match_v1() {
    // What v1.0 shows for the same files after a recalculation, recorded at the time the oracle was
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../office/tests/data/objects.json");
    let recorded: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let recorded = recorded["recalculated"].as_array().unwrap();
    let engine = engine();
    let (mut found, mut compared) = (Vec::new(), 0);
    for file in manifest().unwrap().into_iter().filter(|f| f.path.starts_with("sheet/")) {
        let bytes = file.bytes().unwrap();
        let mut wanted = request(file.file_name(), &bytes, desktop());
        wanted.password = file.password.as_deref().map(Secret::new);
        wanted.today = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
        let opened = engine.open(wanted, &CancelToken::default());
        // What v1.0 refused is refused here too, so there is nothing to recalculate
        let Some(want) = recorded.iter().find(|r| r["file"] == json!(file.path)) else {
            assert!(opened.is_err(), "{}", file.path);
            continue;
        };
        let Ok(EngineDocument::Sheet(mut book)) = opened else { panic!("{} did not open", file.path) };
        // The recorder took up to five sheets, as the oracle did
        let sheets = want["sheets"].as_array().unwrap();
        let windows = |book: &dyn SheetHandle| -> Vec<Vec<CellView>> {
            (0_u32..).zip(sheets).map(|(i, _)| book.window(i, EXPORTED).unwrap()).collect()
        };
        let before = windows(book.as_ref());
        book.recalc(None, &CancelToken::default()).unwrap();
        // The cells that are not as they were, and those that are gone
        for (i, ((after, before), want)) in windows(book.as_ref()).iter().zip(&before).zip(sheets).enumerate() {
            let same = |a: &CellView, b: &CellView| (a.row, a.col) == (b.row, b.col);
            // Both lists run by row and column
            let changed: Vec<_> = after.iter().filter(|c| before.iter().find(|b| same(b, c)) != Some(c)).collect();
            let gone = before.iter().filter(|b| !after.iter().any(|c| same(b, c)));
            let gone: Vec<_> = gone.map(|c| format!("{},{}", c.row, c.col)).collect();
            let got = json!({ "cells": after.len(), "changed": changed, "gone": gone });
            found.extend(differences(want, &got).into_iter().map(|d| format!("{}, sheet {i}: {d}", file.path)));
        }
        compared += 1;
    }
    assert_eq!(compared, recorded.len());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Vector files of the corpus: those the export opened and those it refused.
const VECTOR_FILES: (usize, usize) = (249, 17);

/// What differs between one vector or design file here and in the export, with whether it opened and the pictures
/// compared.
fn compare_paged(engine: &RustEngine, file: &CorpusFile) -> (usize, bool, Vec<String>) {
    let oracle = Oracle::of(file);
    let recorded = oracle.json("info.json").unwrap();
    let bytes = file.bytes().unwrap();
    let name = file.file_name();
    let cancel = CancelToken::default();
    let opened = engine.open(request(name, &bytes, desktop()), &cancel);
    let mut out = Vec::new();
    // v1.0 refused it: the same class of error, and the same detection
    if let Some(class) = recorded["error"].as_str() {
        let got = opened.err().map(|e| e.class_name().to_owned());
        if got.as_deref() != Some(class) {
            out.push(format!("{}: v1.0 {class}, here {got:?}", file.path));
        }
        if let Some(wanted) = recorded.get("detected") {
            let got = json!(engine.detect(&bytes[..bytes.len().min(65_536)], name));
            out.extend(differences(wanted, &got).iter().map(|d| format!("{} detected: {d}", file.path)));
        }
        return (0, false, out);
    }
    // Opened in v1.0, so it must open here
    let (kind, handle): (&str, Box<dyn PagedHandle>) = match opened {
        Ok(EngineDocument::Vector(handle)) => ("vector", handle),
        Ok(EngineDocument::Design(handle)) => ("design", handle),
        other => return (0, false, vec![format!("{}: not opened as art: {:?}", file.path, other.err())]),
    };
    let mut check = |what: &str, got: Value| {
        for d in differences(&oracle.json(what).unwrap(), &got) {
            out.push(format!("{} {what}: {d}", file.path));
        }
    };
    // Sizes, info, warnings and detection, as the export recorded them right after opening
    let count = handle.page_count();
    // One size per artboard, as the export lists them
    let sizes: Vec<Value> = (0..count.min(1000)).map(|i| json!(handle.page_size(i).unwrap())).collect();
    let mut info = json!({
        "kind": kind,
        "count": count,
        "sizes": sizes,
        "info": handle.info(),
        "warnings": handle.warnings(),
        "missingFonts": handle.missing_fonts(),
    });
    if let Some(detected) = engine.detect(&bytes[..bytes.len().min(65_536)], name) {
        info["detected"] = json!(detected);
    }
    check("info.json", info);
    // Text runs and links of every page the export holds
    for i in 0..count.min(1000) {
        if oracle.has(&format!("text/{i}.json")) {
            check(&format!("text/{i}.json"), json!(handle.text_runs(i)));
        }
        if oracle.has(&format!("links/{i}.json")) {
            check(&format!("links/{i}.json"), json!(handle.links(i)));
        }
    }
    check("outline.json", json!(handle.outline()));
    // The same queries, asked of this handle
    let queries = oracle.json("find.json").unwrap();
    // Each recorded query is asked again
    let finds: Vec<Value> = queries
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            let match_case = q["matchCase"].as_bool().unwrap_or(false);
            let options = FindOptions { match_case, whole_word: false, max_results: None };
            let hits = handle.find(q["query"].as_str().unwrap(), &options, &cancel).unwrap();
            let mut found = q.clone();
            found["hits"] = json!(hits);
            found
        })
        .collect();
    check("find.json", json!(finds));
    // Each picture counts, whether it matches or not
    // Pixels last
    let mut pictures = 0;
    let mut picture = |what: &str, got: Result<vd_contracts::Bitmap, EngineError>| {
        pictures += 1;
        match got.map(|b| oracle.image(what, &b)) {
            Ok(Ok(diff)) if diff.within_d5() => {}
            Ok(Ok(diff)) => out.push(format!("{} {what}: {}% differ", file.path, diff.percent())),
            Ok(Err(e)) => out.push(format!("{} {what}: {e}", file.path)),
            Err(e) => out.push(format!("{} {what}: {e}", file.path)),
        }
    };
    // The first pages at both scales
    for page in 0..count.min(3) {
        for scale in [1u32, 2] {
            let what = format!("pixels/{page}@{scale}.png");
            if oracle.has(&what) {
                let request = PageRenderRequest { page, scale: f64::from(scale) };
                picture(&what, handle.render(&request, &cancel));
            }
        }
    }
    // The tile is the top left sixteenth of the first page
    if oracle.has("pixels/0@4-tile.png") {
        let size = handle.page_size(0).unwrap();
        let area = RectPt { x: 0.0, y: 0.0, w: size.w / 4.0, h: size.h / 4.0 };
        picture("pixels/0@4-tile.png", handle.render_area(&AreaRenderRequest { page: 0, scale: 4.0, area }, &cancel));
    }
    (pictures, true, out)
}

/// Compares each file with the export, shared between a few threads: a handle stays on the thread that opened it.
/// Returns the pictures compared, the files opened and what differs.
fn compare_all(files: &[CorpusFile]) -> (usize, usize, Vec<String>) {
    // One engine for all
    let engine = engine();
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(4);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                // Each worker takes the next file until there are none
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = compare_paged(&engine, file);
                    results.lock().unwrap().push(result);
                }
            });
        }
    });
    // Totals over the files, differences in file order
    let results = results.into_inner().unwrap();
    let pictures: usize = results.iter().map(|r| r.0).sum();
    let opened = results.iter().filter(|r| r.1).count();
    let mut found: Vec<String> = results.into_iter().flat_map(|r| r.2).collect();
    found.sort();
    (pictures, opened, found)
}

#[test]
fn oracle_vector_every_vector_file_matches_v1() {
    // Every vector file of the corpus
    let ends = |p: &str| p.ends_with(".vectorcraft") || p.ends_with(".drawcraft");
    let files: Vec<CorpusFile> = manifest().unwrap().into_iter().filter(|f| ends(&f.path)).collect();
    let (pictures, opened, found) = compare_all(&files);
    // The files and pictures covered, for the step record
    println!("{} vector files, {opened} opened, {pictures} pictures compared", files.len());
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
    assert_eq!((opened, files.len() - opened), VECTOR_FILES);
}

/// `FigCraft` files of the corpus (those the export opened and those it refused), and the Figma files not read yet.
const DESIGN_FILES: (usize, usize) = (191, 15);
const FIGMA_FILES: usize = 28;

#[test]
fn oracle_design_every_figcraft_file_matches_v1() {
    // Every FigCraft file; the Figma files are only counted
    let all = manifest().unwrap();
    let files: Vec<CorpusFile> = all.iter().filter(|f| f.path.ends_with(".figcraft")).cloned().collect();
    let figma = all.iter().filter(|f| f.path.ends_with(".fig")).count();
    let (pictures, opened, found) = compare_all(&files);
    // The files and pictures covered, for the step record
    println!("{} FigCraft files, {opened} opened, {pictures} pictures compared, {figma} .fig left out", files.len());
    assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
    assert_eq!(((opened, files.len() - opened), figma), (DESIGN_FILES, FIGMA_FILES));
}

#[test]
fn engine_refuses_formats_without_a_reader() {
    let engine = engine();
    // One file of every other kind in the corpus: a typed error, never a panic
    let mut seen = 0;
    // Detection agrees: nothing unfinished is offered
    for file in manifest().unwrap().iter().filter(|f| !f.path.ends_with(".txt")) {
        if word_files().iter().chain(&slide_files()).chain(&sheet_files()).any(|w| w.path == file.path) {
            continue;
        }
        // PDF, vector art and FigCraft have readers now; their own tests cover them
        if [".pdf", ".vectorcraft", ".drawcraft", ".figcraft"].iter().any(|e| file.path.ends_with(e)) {
            continue;
        }
        let bytes = file.bytes().unwrap();
        let found = open(&engine, file.file_name(), &bytes, desktop());
        // An encrypted package is unwrapped before its kind can be refused, so it asks for the password first
        let damaged = Oracle::of(file).json("info.json").unwrap()["error"] == "CorruptDocumentError";
        let refused = match found {
            Err(EngineError::UnsupportedFormat { .. } | EngineError::NeedsPassword) => true,
            // A damaged old binary file is named as damage, as v1.0 did
            Err(EngineError::CorruptDocument { .. }) => damaged,
            _ => false,
        };
        assert!(refused, "{}", file.path);
        // A damaged archive named for a design goes to the FigCraft reader, which names the damage
        let found = engine.detect(&bytes, file.file_name()).map(|d| d.format);
        let expected = (file.path == "design/a-0d02d842.fig").then(|| "figcraft".to_owned());
        assert_eq!(found, expected, "{}", file.path);
        seen += 1;
    }
    // What is left without a reader, the 28 Figma files among it
    assert_eq!(seen, 79);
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
    assert_eq!(error("a.fig", b"fig-kiwi\x0f\0\0\0"), ("fig".to_owned(), false));
    assert_eq!(error("a.bin", &[0, 1, 2, 3]), ("unknown".to_owned(), false));
    assert_eq!(error("a.zip", b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"), ("zip".to_owned(), false));
    // An old binary container says that converting the file would help
    let old = manifest().unwrap().into_iter().find(|f| f.path == "slides/a-0a406ff9.ppt").unwrap();
    assert!(error("a.ppt", &old.bytes().unwrap()).1);
    // A container cut to its signature is damage
    let cut = open(&engine, "a.ppt", &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1], desktop()).map(|_| ());
    assert!(matches!(cut, Err(EngineError::CorruptDocument { .. })), "{cut:?}");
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

fn corpus_deck(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/slides");
    std::fs::read(root.join(name)).unwrap()
}

fn open_deck(engine: &RustEngine, wanted: EngineOpenRequest) -> Result<Box<dyn SlidesHandle>, EngineError> {
    // Every file these tests open is a presentation
    match engine.open(wanted, &CancelToken::default())? {
        EngineDocument::Slides(handle) => Ok(handle),
        _ => panic!("not a presentation"),
    }
}

fn slide_pixels(deck: &dyn SlidesHandle, slide: u32) -> Vec<u8> {
    let request = SlideRenderRequest { slide, scale: 0.5, step: None };
    deck.render(&request, &CancelToken::default()).unwrap().rgba.to_vec()
}

// `picture-cache.test.ts` 9
#[test]
fn slides_release_memory_drops_media_of_open_decks_and_forgets_closed_ones() {
    let engine = engine();
    let open = |name: &str| open_deck(&engine, request("d.pptx", &corpus_deck(name), desktop())).unwrap();
    let (deck, other) = (open("d-d76dc6e4.pptx"), open("e-df7e6b6c.pptx"));
    let before: Vec<Vec<u8>> = (0..3).map(|i| slide_pixels(&*deck, i)).collect();
    let deck_only = engine.media_bytes();
    slide_pixels(&*other, 0);
    assert!(deck_only > 0 && engine.media_bytes() > deck_only);
    // Closing a document forgets its package
    drop(other);
    assert_eq!(engine.media_bytes(), deck_only);
    engine.release_memory();
    assert_eq!((engine.media_bytes(), engine.picture_bytes()), (0, 0));
    // Everything is read and decoded again with the same result
    for (i, wanted) in (0..).zip(&before) {
        assert!(slide_pixels(&*deck, i) == *wanted, "slide {i}");
    }
}

#[test]
fn slides_encrypted_deck_opens_with_its_password_only() {
    let engine = engine();
    let locked = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/pitch-encrypted.pptx")).unwrap();
    let with = |password: Option<&str>| {
        let mut wanted = request("p.pptx", &locked, desktop());
        wanted.password = password.map(Secret::new);
        open_deck(&engine, wanted)
    };
    // No password asks for one, a wrong one is refused
    assert!(matches!(with(None), Err(EngineError::NeedsPassword)));
    assert!(matches!(with(Some("wrong")), Err(EngineError::NeedsPassword | EngineError::WrongPassword)));
    // The right one gives the same deck as the unencrypted file
    let opened = with(Some("s3cret")).unwrap();
    let plain = open_deck(&engine, request("p.pptx", &corpus_deck("Pitch deck-2f55b89b.pptx"), desktop())).unwrap();
    assert!(opened.info().encrypted && !plain.info().encrypted);
    assert_eq!(opened.slide_count(), plain.slide_count());
    assert!(slide_pixels(&*opened, 0) == slide_pixels(&*plain, 0));
}

#[test]
fn slides_file_size_limit_is_exact_and_damaged_files_are_typed_errors() {
    let engine = engine();
    let bytes = corpus_deck("Pitch deck-2f55b89b.pptx");
    let size = bytes.len() as u64;
    let under = |max: u64, data: &[u8]| {
        open_deck(&engine, request("p.pptx", data, OpenLimits { max_file_bytes: max, ..desktop() }))
    };
    // At the limit it opens, one byte under it does not
    assert!(under(size, &bytes).is_ok());
    assert!(matches!(under(size - 1, &bytes), Err(EngineError::Limit { max: Some(m), .. }) if m == size - 1));
    // A file cut anywhere gives a typed answer, never a panic
    for cut in [0, 1, 4, size as usize / 2, size as usize - 1] {
        let found = under(size, &bytes[..cut]);
        let typed =
            matches!(found, Ok(_) | Err(EngineError::CorruptDocument { .. } | EngineError::UnsupportedFormat { .. }));
        assert!(typed, "{cut}: {:?}", found.err());
    }
}
