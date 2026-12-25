//! What only the whole engine shows: passwords, damage, pictures and memory across the kinds of documents.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use vd_contracts::{
    Bitmap, CancelToken, CivilDateTime, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest, FontFile,
    FontStyle, PageRenderRequest, PagedHandle, Secret, SheetHandle, SheetPicture, SlideRenderRequest,
};
use vd_engine::RustEngine;
use vd_formats::{LimitsProfile, limits_for};
use vd_test_support::fixtures;

fn corpus(path: &str) -> Vec<u8> {
    std::fs::read(fixtures().join("corpus").join(path)).unwrap()
}

fn open_as(
    engine: &RustEngine,
    name: &str,
    bytes: &[u8],
    password: Option<&str>,
) -> Result<EngineDocument, EngineError> {
    let today = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
    let (limits, password) = (limits_for(LimitsProfile::Desktop), password.map(Secret::new));
    // The name only helps when the bytes do not say what they are
    engine.open(
        EngineOpenRequest { name: name.into(), bytes: bytes.into(), password, limits, today },
        &CancelToken::default(),
    )
}

/// A paged document of the corpus.
fn paged(engine: &RustEngine, path: &str, password: Option<&str>) -> Result<Box<dyn PagedHandle>, EngineError> {
    // Word and PDF only, as far as these tests need it
    Ok(match open_as(engine, path, &corpus(path), password)? {
        EngineDocument::Word(handle) => handle,
        EngineDocument::Pdf(handle) => handle,
        _ => panic!("{path} has no pages"),
    })
}

fn sheet(engine: &RustEngine, path: &str, password: Option<&str>) -> Result<Box<dyn SheetHandle>, EngineError> {
    // Any of the workbook formats
    match open_as(engine, path, &corpus(path), password)? {
        EngineDocument::Sheet(handle) => Ok(handle),
        _ => panic!("{path} is no workbook"),
    }
}

fn draw(handle: &dyn PagedHandle, page: u32, scale: f64) -> Bitmap {
    handle.render(&PageRenderRequest { page, scale }, &CancelToken::default()).unwrap()
}

/// Red, green and blue at a part of the width and height.
fn color_at(bitmap: &Bitmap, across: f64, down: f64) -> [u32; 3] {
    let at = |size: u32, part: f64| (f64::from(size) * part) as usize;
    let first = (at(bitmap.height, down) * bitmap.width as usize + at(bitmap.width, across)) * 4;
    [0, 1, 2].map(|part| u32::from(bitmap.rgba[first + part]))
}

// Ported: $SRC packages/engine-ts/test/formats.test.ts "[F-WORD-22] [F-SHEET-12] Agile-encrypted packages need the right password"
#[test]
fn f_word_22_f_sheet_12_encrypted_packages_need_the_right_password() {
    let engine = RustEngine::new();
    let word = "word/a-b8e5df86.docx";
    // None, a wrong one, then the right one
    assert!(matches!(paged(&engine, word, None), Err(EngineError::NeedsPassword)));
    assert!(matches!(paged(&engine, word, Some("nope")), Err(EngineError::WrongPassword)));
    let opened = paged(&engine, word, Some("s3cret")).unwrap();
    assert!(opened.info().encrypted && opened.text(None).contains("Quarterly Report"));
    // The same encryption wraps workbooks
    let book = "sheet/b-d9864113.xlsx";
    assert!(matches!(sheet(&engine, book, None), Err(EngineError::NeedsPassword)));
    assert!(matches!(sheet(&engine, book, Some("s3cret")), Err(EngineError::WrongPassword)));
    let opened = sheet(&engine, book, Some("pw")).unwrap();
    assert!(opened.info().encrypted);
    assert_eq!(opened.sheets()[0].name, "Data");
}

// Ported: $SRC packages/engine-ts/test/hostile.test.ts "turns every truncation of valid files into typed errors only"
#[test]
fn f_core_03_every_truncation_is_a_typed_error() {
    let engine = RustEngine::new();
    for path in ["word/a-ab5c44b9.docx", "sheet/a-2efae2b8.xlsx"] {
        // A package of each family
        let full = corpus(path);
        // Without its directory at the end a package cannot be read at all
        for cut in [0, 1, 4, 22, 100, full.len() / 3, full.len() - 30] {
            let error = open_as(&engine, path, &full[..cut], None).err().unwrap();
            let typed = matches!(error, EngineError::CorruptDocument { .. } | EngineError::UnsupportedFormat { .. });
            assert!(typed, "{path} cut at {cut}: {error:?}");
        }
    }
}

// Ported: $SRC packages/engine-ts/test/hostile.test.ts "ignores out-of-grid cells and does not follow relationships outside the package"
#[test]
fn f_core_03_cells_outside_the_grid_and_parts_outside_the_package_are_ignored() {
    let engine = RustEngine::new();
    // Row 9,999,999 and column ZZZZ
    let book = sheet(&engine, "sheet/a-55961b84.xlsx", None).unwrap();
    let used = book.geometry(0).unwrap();
    assert_eq!((used.used_rows, used.used_cols), (1, 1));
    // The main part is said to be "../../etc/passwd": the usual one is read
    assert_eq!(paged(&engine, "word/a-fa1e57aa.docx", None).unwrap().text(None), "hi");
}

// Ported: $SRC packages/engine-ts/test/photo-fixtures.test.ts "builds a photo document of every kind that the engine opens and draws"
#[test]
fn a_photo_document_of_every_kind_opens_and_is_drawn() {
    let engine = RustEngine::new();
    let word = paged(&engine, "word/p-68830679.docx", None).unwrap();
    assert_eq!(word.page_count(), 3);
    // A picture, not paper white, in the middle of the page
    assert!(color_at(&draw(&*word, 0, 1.0), 0.5, 1.0 / 3.0).iter().sum::<u32>() < 700);
    let path = "slides/p-dcbd1049.pptx";
    let EngineDocument::Slides(deck) = open_as(&engine, path, &corpus(path), None).unwrap() else { panic!("no deck") };
    assert_eq!(deck.slide_count(), 4);
    // The photo of the master shows on a slide that has none of its own
    let request = SlideRenderRequest { slide: 2, scale: 0.2, step: None };
    let slide = deck.render(&request, &CancelToken::default()).unwrap();
    assert!(color_at(&slide, 0.0, 0.0).iter().sum::<u32>() < 750);
    // A scan as JPEG and one as plain compressed pixels
    for path in ["pdf/p-0c91dffe.pdf", "pdf/p-e5c0e322.pdf"] {
        let scan = paged(&engine, path, None).unwrap();
        assert_eq!(scan.page_count(), 2);
        assert!(color_at(&draw(&*scan, 1, 0.5), 0.5, 0.5)[0] < 255, "{path}");
    }
}

// Ported: $SRC packages/engine-ts/test/picture-cache.test.ts "[F-PERF-11] closing a document gives back its pictures at once and leaves the other documents' pictures alone"
#[test]
fn f_perf_11_closing_a_document_gives_back_its_pictures_only() {
    let engine = RustEngine::new();
    let word = paged(&engine, "word/a-1e61b2ba.docx", None).unwrap();
    let pdf = paged(&engine, "pdf/b-fd69bf06.pdf", None).unwrap();
    // Two pages at two scales, so full and reduced pictures are kept
    draw(&*word, 0, 1.0);
    draw(&*word, 1, 0.3);
    let of_word = engine.picture_bytes();
    draw(&*pdf, 0, 0.5);
    assert!(of_word > 0 && engine.picture_bytes() > of_word);
    // Exactly the share of the closed one goes
    drop(pdf);
    assert_eq!(engine.picture_bytes(), of_word);
    drop(word);
    assert_eq!(engine.picture_bytes(), 0);
}

// $SRC has no case for these two; the soak of P10-02 found that they kept their pictures
#[test]
fn closing_slides_or_a_workbook_gives_back_its_pictures() {
    let engine = RustEngine::new();
    let path = "slides/p-dcbd1049.pptx";
    // Opened again and again, as in a day of use
    for _ in 0..2 {
        let EngineDocument::Slides(deck) = open_as(&engine, path, &corpus(path), None).unwrap() else {
            panic!("no deck")
        };
        deck.render(&SlideRenderRequest { slide: 0, scale: 0.2, step: None }, &CancelToken::default()).unwrap();
        // Kept while it is open, gone after it
        assert!(engine.picture_bytes() > 0);
        drop(deck);
        assert_eq!(engine.picture_bytes(), 0, "slides");
    }
    let book = sheet(&engine, "sheet/a-2efae2b8.xlsx", None).unwrap();
    // Its first picture
    book.picture(0, SheetPicture::Image(0), 1.0, &CancelToken::default()).unwrap();
    assert!(engine.picture_bytes() > 0);
    drop(book);
    assert_eq!(engine.picture_bytes(), 0, "workbook");
}

#[test]
fn an_idle_app_gets_back_the_pictures_word_and_excel_files_keep() {
    let engine = RustEngine::new();
    // A group with a picture, which is read when the page is drawn
    let word = paged(&engine, "word/shapes-faaad2ec.docx", None).unwrap();
    let before = draw(&*word, 0, 1.0);
    let of_word = engine.media_bytes();
    let book = sheet(&engine, "sheet/a-2efae2b8.xlsx", None).unwrap();
    book.objects(0).unwrap();
    assert!(of_word > 0 && engine.media_bytes() > of_word, "{of_word}, then {}", engine.media_bytes());
    // Closing one forgets it, releasing empties the others
    drop(book);
    assert_eq!(engine.media_bytes(), of_word);
    engine.release_memory();
    assert_eq!((engine.media_bytes(), engine.picture_bytes()), (0, 0));
    assert!(draw(&*word, 0, 1.0).rgba == before.rgba);
}

/// A font of the pack under any id.
fn font(id: &str, file: &str) -> FontFile {
    let bytes = std::fs::read(fixtures().join("../assets/fonts").join(file)).unwrap().into();
    FontFile { id: id.into(), family: "Pack".into(), style: FontStyle::Regular, bytes }
}

#[test]
fn a_font_is_registered_once_for_each_id() {
    let engine = RustEngine::new();
    // Told by who still holds the bytes
    let first = font("a", "files/Caladea-Bold.ttf");
    let held = Arc::downgrade(&first.bytes);
    engine.register_fonts(&[first]).unwrap();
    // Another file under the same id changes nothing and is not kept
    let second = font("a", "files/Caladea-BoldItalic.ttf");
    let again = Arc::downgrade(&second.bytes);
    engine.register_fonts(&[second]).unwrap();
    assert!(held.strong_count() > 0);
    assert_eq!(again.strong_count(), 0);
    // Bytes that are no font are not kept either, and their id stays free
    let broken = FontFile { id: "b".into(), family: "Pack".into(), style: FontStyle::Bold, bytes: vec![0; 64].into() };
    let bytes = Arc::downgrade(&broken.bytes);
    engine.register_fonts(&[broken]).unwrap();
    assert_eq!(bytes.strong_count(), 0);
    let good = font("b", "files/Caladea-BoldItalic.ttf");
    let bytes = Arc::downgrade(&good.bytes);
    engine.register_fonts(&[good]).unwrap();
    assert!(bytes.strong_count() > 0);
}
