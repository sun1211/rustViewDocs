//! The older and the text formats of Word documents (`$SRC` `test/formats`, `test/crypto/legacy`). The inputs are the
//! files of the frozen corpus, which the builders of `$SRC` wrote.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

// The probes shared with the reader tests; not every one is used here
#[allow(dead_code)]
#[path = "common/docx.rs"]
mod docx;

use std::path::Path;

use docx::*;
use vd_contracts::{EngineError, LinkTarget, WarningCode, WordHandle};
use vd_engine_base::image::PictureCache;
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, ImageCache};
use vd_engine_office::formats::doc::read_doc;
use vd_engine_office::formats::html::read_html;
use vd_engine_office::formats::markdown::read_markdown;
use vd_engine_office::formats::odt::read_odt;
use vd_engine_office::formats::rtf::read_rtf;
use vd_engine_office::formats::text::read_text;
use vd_engine_office::word::handle::WordDeps;
use vd_engine_office::word::model::{Block, Inline, RunStyle, WordModel};
use vd_engine_office::word::open_model;

fn corpus(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/word").join(name);
    std::fs::read(path).unwrap()
}

/// Lays a model out, as the engine does after reading.
fn handle(model: WordModel) -> Box<dyn WordHandle> {
    let images = ImageCache::new(std::sync::Arc::new(PictureCache::new(DEFAULT_PICTURE_BYTES).into()), true);
    open_model(model, WordDeps { fonts: fonts(), images, max_pages: desktop().max_pages, encrypted: false })
}

fn doc(bytes: Vec<u8>, password: Option<&str>) -> Result<WordModel, EngineError> {
    let cf = CompoundFile::parse(bytes, desktop().max_part_bytes)?;
    read_doc(&cf, password)
}

fn odt(name: &str) -> WordModel {
    read_odt(&mut OpcPackage::open(corpus(name), desktop()).unwrap()).unwrap()
}

/// Every run of every page.
fn lines(h: &dyn WordHandle) -> Vec<String> {
    (0..h.page_count()).flat_map(|page| texts(h, page)).collect()
}

fn has(found: &[String], wanted: &[&str]) {
    for text in wanted {
        assert!(found.iter().any(|t| t == text), "no {text:?} in {found:?}");
    }
}

// v1.0: [F-WORD-24]
#[test]
fn formats_odt_headings_spans_lists_links_tables_and_spaces() {
    let h = handle(odt("a-4b3d165a.odt"));
    // The outline, a bold span with a double space, a bullet and two cells
    assert_eq!(h.outline()[0].title, "ODT Heading");
    has(&lines(h.as_ref()), &["Plain and bold text  here.", "•\tFirst", "c1", "c2"]);
    let linked =
        |l: &vd_contracts::LinkRegion| matches!(&l.target, LinkTarget::Url { url } if url == "https://example.net/");
    assert!(h.links(0).iter().any(linked));
}

// v1.0: [F-WORD-24]
#[test]
fn formats_rtf_fonts_colours_escapes_tables_and_metadata() {
    // The title comes from the info group; \u escapes become é and €
    let h = handle(read_rtf(&corpus("a-9ca2f18a.rtf")));
    assert_eq!(h.info().title.as_deref(), Some("RTF Title"));
    has(
        &lines(h.as_ref()),
        &["RTF Heading", "Normal italic and red text café €.", "Cell one", "Cell two", "After table"],
    );
}

// v1.0: [F-WORD-24]
#[test]
fn formats_html_structure_entities_links_and_no_scripts() {
    let h = handle(read_html(&corpus("a-a18a64b6.html")));
    assert_eq!(h.info().title.as_deref(), Some("HTML Title"));
    let found = lines(h.as_ref());
    has(&found, &["HTML Heading", "Some bold and italic & red text.", "•\tOne", "H", "V"]);
    // What a script holds never reaches the text
    assert!(!found.join(" ").contains("alert"), "{found:?}");
}

// v1.0: [F-WORD-24]
#[test]
fn formats_markdown_and_plain_text() {
    let markdown = handle(read_markdown(&corpus("a-6807a048.md")));
    assert_eq!(markdown.outline()[0].title, "MD Heading");
    has(&lines(markdown.as_ref()), &["Some bold and italic and code.", "1.\tfirst", "quoted", "code block"]);
    // Plain text keeps its tabs
    let plain = handle(read_text(b"Plain text line one\nline\ttwo\n"));
    has(&lines(plain.as_ref()), &["Plain text line one", "line\ttwo"]);
}

// v1.0: [F-WORD-23]
#[test]
fn formats_doc_piece_table_text_and_paragraphs() {
    let h = handle(doc(corpus("a-1645b5cf.doc"), None).unwrap());
    // Paragraphs end at carriage returns
    assert_eq!(h.info().source_format, "doc");
    has(&lines(h.as_ref()), &["First legacy paragraph", "Second one"]);
}

#[test]
fn formats_doc_refuses_a_presentation() {
    // An OLE file with a "PowerPoint Document" stream has no Word text
    let found = doc(corpus("a-d4b0c0a4.doc"), None).map(|_| ());
    assert!(matches!(found, Err(EngineError::CorruptDocument { .. })), "{found:?}");
}

// v1.0: [F-WORD-23]
#[test]
fn formats_doc_style_sheet_and_font_table_drive_headings_and_fonts() {
    let h = handle(doc(corpus("s-4d0cf7d7.doc"), None).unwrap());
    // "heading 1" by its name: larger, and in the outline
    assert!(run_of(h.as_ref(), "Big heading").h > run_of(h.as_ref(), "Body text").h);
    assert_eq!(h.outline()[0].title, "Big heading");
    // The body's font comes from the font table
    assert!(h.missing_fonts().iter().any(|f| f == "Arial"), "{:?}", h.missing_fonts());
}

// v1.0: [F-WORD-23]
#[test]
fn formats_doc_inline_pictures_from_the_data_stream() {
    // A PNG, then a compressed EMF, each 72 pt square at the margin
    for (name, at) in [("p-9c107436.doc", 36.0), ("e-9908447d.doc", 15.0)] {
        let h = handle(doc(corpus(name), None).unwrap());
        let b = render(h.as_ref(), 0, 1.0);
        assert!(near(pixel(&b, 72.0 + at, 72.0 + at), [255, 0, 0], 40), "{name}");
        assert!(!codes(&h.warnings()).iter().any(|c| c == "image-skipped"), "{name}");
    }
}

/// An encrypted file opens only with its password.
fn opens_only_with(name: &str, password: &str, body: &str) {
    // Without a password it asks, with a wrong one it says so
    let bytes = corpus(name);
    assert_eq!(doc(bytes.clone(), None).map(|_| ()), Err(EngineError::NeedsPassword), "{name}");
    assert_eq!(doc(bytes.clone(), Some("nope")).map(|_| ()), Err(EngineError::WrongPassword), "{name}");
    let h = handle(doc(bytes, Some(password)).unwrap());
    assert!(lines(h.as_ref()).iter().any(|t| t.contains(body)), "{name}");
    assert!(h.info().encrypted, "{name}");
}

#[test]
fn formats_doc_rc4_opens_only_with_the_password() {
    opens_only_with("a-06eb7e98.doc", "pa55", "Secret legacy text");
}

#[test]
fn formats_doc_cryptoapi_opens_only_with_the_password() {
    opens_only_with("a-163f6d22.doc", "pa55", "Secret legacy text");
}

#[test]
fn formats_doc_cryptoapi40_opens_only_with_the_password() {
    opens_only_with("a-5a326680.doc", "pa55", "Secret legacy text");
}

#[test]
fn formats_doc_xor_obfuscation_opens_only_with_the_password() {
    // The verifier is checked before anything is decrypted
    let bytes = corpus("a-3849ba6b.doc");
    assert_eq!(doc(bytes.clone(), Some("wrong")).map(|_| ()), Err(EngineError::WrongPassword));
    let h = handle(doc(bytes, Some("abc")).unwrap());
    assert!(lines(h.as_ref()).iter().any(|t| t.contains("Obfuscated body")));
}

#[test]
fn formats_html_runs_and_fetches_nothing() {
    // A script, a remote picture, a remote style sheet and a handler attribute
    let page =
        b"<p>before</p><script>document.write('ran')</script><img src=\"http://example.com/x.png\" alt=\"logo\">\
        <link href=\"http://example.com/a.css\"><style>p { color: red }</style><p onclick=\"ran()\">after</p>";
    let h = handle(read_html(page));
    // The picture is only its alternative text; no script or style text appears
    has(&lines(h.as_ref()), &["before", "[logo]", "after"]);
    assert!(!lines(h.as_ref()).join(" ").contains("ran"));
    assert!(h.links(0).is_empty());
}

#[test]
fn formats_rtf_stops_at_the_group_limit() {
    // Text, then groups nested past the cap, one close, and text that is no longer read
    let file = format!("{{\\rtf1 kept\\par{}}}lost", "{".repeat(20_000));
    let h = handle(read_rtf(file.as_bytes()));
    assert_eq!(lines(h.as_ref()), ["kept"]);
    // Braces that never close cost nothing either
    assert!(!lines(handle(read_rtf("{".repeat(1_000_000).as_bytes())).as_ref()).iter().any(|t| !t.is_empty()));
}

#[test]
fn formats_readers_take_empty_and_cut_off_files() {
    // The text formats always give a document
    for read in [read_rtf, read_html, read_markdown, read_text] {
        assert!(handle(read(b"")).page_count() >= 1);
    }
    // A cut in the middle of every construct
    for cut in [
        "{\\rtf1 \\'",
        "{\\fonttbl{\\f0 A",
        "<p",
        "<a href=\"x",
        "<!-- never",
        "&#x",
        "```",
        "[a](",
        "| a |\n|---|",
        "`",
    ] {
        for read in [read_rtf, read_html, read_markdown] {
            assert!(handle(read(cut.as_bytes())).page_count() >= 1, "{cut}");
        }
    }
    // The binary formats report damage
    let whole = corpus("a-1645b5cf.doc");
    for length in [0, 1, 512, whole.len() / 2] {
        let found = doc(whole[..length].to_vec(), None).map(|_| ());
        assert!(matches!(found, Err(EngineError::CorruptDocument { .. })), "{length}: {found:?}");
    }
}

#[test]
fn formats_readers_bound_deep_and_repeated_markup() {
    // Styles, lists and tables nested far past any real page
    let deep = format!("{}x{}", "<b><ul><li><table><tr><td>".repeat(20_000), "</b></td></tr></table>".repeat(10));
    assert!(handle(read_html(deep.as_bytes())).page_count() >= 1);
    // Tags and comments that never end are looked at a bounded number of times
    assert!(handle(read_html("<a ".repeat(200_000).as_bytes())).page_count() >= 1);
    assert!(handle(read_html("<a x /y ".repeat(100_000).as_bytes())).page_count() >= 1);
    assert!(handle(read_markdown("`".repeat(100_000).as_bytes())).page_count() >= 1);
    assert!(handle(read_markdown("[".repeat(100_000).as_bytes())).page_count() >= 1);
}

/// The paragraphs that lie directly in the body, as (text, the model's inlines).
fn paragraphs(model: &WordModel) -> Vec<&[Inline]> {
    model.blocks.iter().filter_map(body_inlines).collect()
}

fn body_inlines(block: &Block) -> Option<&[Inline]> {
    // Tables and other blocks are passed over
    match block {
        Block::Para(p) => Some(p.inlines.as_slice()),
        _ => None,
    }
}

/// The run holding exactly `wanted`: its style and link.
fn run<'m>(model: &'m WordModel, wanted: &str) -> (&'m RunStyle, Option<&'m str>) {
    // Only body paragraphs are searched
    let found = paragraphs(model).into_iter().flatten().find_map(|i| match i {
        Inline::Text { text, style, link } if text == wanted => Some((style.as_ref(), link.as_deref())),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no run {wanted:?}"))
}

#[test]
fn formats_markdown_numbers_lists_spans_code_and_builds_tables() {
    // Items written with the same number still count up
    let h = handle(read_markdown(b"1. a\n1. b\n1. c\n"));
    has(&lines(h.as_ref()), &["1.\ta", "2.\tb", "3.\tc"]);
    // Only what lies between a pair of backticks is code: the text after the closing one is not
    let spans = read_markdown(b"x `a` b `c` y");
    assert_ne!(run(&spans, "a").0.font, run(&spans, "x ").0.font);
    assert_eq!(run(&spans, " b ").0.font, run(&spans, "x ").0.font);
    let table = read_markdown(b"| h | v |\n|---|---|\n| 1 | 2 |\n");
    let rows = table.blocks.iter().find_map(|b| match b {
        Block::Table(t) => Some(t.rows.len()),
        _ => None,
    });
    assert_eq!(rows, Some(2));
}

#[test]
fn formats_html_links_and_ordered_lists() {
    let model = read_html(b"<p><a href=\"https://example.net/\">there</a></p>");
    assert_eq!(run(&model, "there").1, Some("https://example.net/"));
    // The list counts from the stated number
    let h = handle(read_html(b"<ol start=\"3\"><li>c</li><li>d</li></ol>"));
    has(&lines(h.as_ref()), &["3.\tc", "4.\td"]);
}

#[test]
fn formats_odt_span_styles_apply_to_their_text_only() {
    let model = odt("a-4b3d165a.odt");
    assert!(run(&model, "bold").0.bold);
    assert!(!run(&model, "Plain and ").0.bold);
}

// Found by fuzzing: 4,608 bytes whose pieces name the same bytes over and over gave 32 million characters, 24 seconds
#[test]
fn formats_doc_has_no_more_characters_than_the_file_has_bytes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/fuzz/doc-repeated-pieces.doc");
    let model = doc(std::fs::read(path).unwrap(), None).unwrap();
    // Most of the text is zeros, which nobody sees. The picture marks between them show how often it was read: 72 times
    // without a limit, 3 times until there is a character for every byte
    assert_eq!(model.warnings, [(WarningCode::ImageSkipped, 3)]);
}
