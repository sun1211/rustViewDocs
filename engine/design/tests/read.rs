//! Reading `FigCraft` files (F-FIG-01, 02, 03, 14): the zip and the bare JSON, header checks and typed errors,
//! detection by content, screens as pages, the outline and the document properties.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use serde_json::{Value, json};
use vd_contracts::{
    CancelToken, DocumentEngine, DocumentKind, EngineDetection, EngineError, OutlineItem, OutlineKind, OutlineTarget,
    RectPt, SizePt, TextRun,
};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_design::{DesignDeps, open_design};

fn small() -> Value {
    let home = frame([0.0, 0.0, 100.0, 80.0], json!({ "name": "Home", "fills": [solid(255, 0, 0)] }), &[]);
    fig_doc(&[canvas(&[home])])
}

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

// Ported: packages/engine-ts/test/design-read.test.ts "F-FIG-01 opening files > [F-FIG-01] opens a .figcraft zip and the bare document.json"
#[test]
fn f_fig_01_opens_the_zip_and_the_bare_json() {
    // The same document two ways: the archive the app saves and the JSON alone
    for bytes in [fig_bytes(&small()), bare(&small())] {
        let h = design(&bytes);
        let info = h.info();
        // What the handle says of the file
        assert_eq!((h.kind(), info.kind), (DocumentKind::Design, DocumentKind::Design));
        assert_eq!((info.source_format.as_str(), info.encrypted), ("figcraft", false));
        assert_eq!(info.title.as_deref(), Some("Test design"));
        assert_eq!(h.page_count(), 1);
    }
}

// Ported: packages/engine-ts/test/design-read.test.ts "F-FIG-01 opening files > [F-FIG-01] refuses a newer version and data that is not a FigCraft document, with typed errors"
#[test]
fn f_fig_01_refuses_a_newer_version_and_other_data() {
    let newer = |version: f64| fig_bytes(&with(small(), json!({ "version": version })));
    let unsupported = |name: &str| EngineError::UnsupportedFormat { format: name.to_owned(), legacy: false };
    // Version 1 is the newest; anything above it is named in the error
    assert!(try_design(&newer(1.0), limits()).is_ok());
    assert_eq!(refused(&newer(2.0), limits()), unsupported("figcraft v2"));
    assert_eq!(refused(&newer(1.001), limits()), unsupported("figcraft v1.001"));
    // Each kind of damage has its own reason
    let no_doc = zip(&[("other.txt", b"hello")], true);
    assert_eq!(refused(&no_doc, limits()), corrupt("no document.json"));
    assert_eq!(refused(br#"{"format":"geojson","nodes":{}}"#, limits()), corrupt("not a FigCraft file"));
    assert_eq!(refused(br#"{"format":"figcraft","version":1}"#, limits()), corrupt("no nodes"));
    assert_eq!(refused(br#"{"format":"figcraft","nodes":[]}"#, limits()), corrupt("no nodes"));
    assert_eq!(refused(b"{ not json", limits()), corrupt("not a FigCraft file"));
    assert!(matches!(refused(&[0x50, 0x4b, 3, 4, 1, 2, 3, 4], limits()), EngineError::CorruptDocument { .. }));
    assert_eq!(refused(b"", limits()), unsupported("unknown"));
}

// A Figma canvas goes to the Figma reader, bare or inside an archive; one with no chunks is damaged
#[test]
fn f_fig_01_hands_canvas_files_to_the_figma_reader() {
    // A canvas with a header and no chunks
    let in_zip = zip(&[("canvas.fig", b"fig-kiwi\x0f\0\0\0")], false);
    let no_chunks = corrupt("canvas.fig needs a schema and a message chunk");
    assert_eq!(refused(b"fig-kiwi\x0f\0\0\0", limits()), no_chunks);
    assert_eq!(refused(&in_zip, limits()), no_chunks);
}

// A byte-order mark before the JSON is dropped, in the archive and alone
#[test]
fn f_fig_01_drops_a_byte_order_mark() {
    let marked = [b"\xef\xbb\xbf".as_slice(), &bare(&small())].concat();
    assert_eq!(design(&zip(&[("document.json", &marked)], true)).page_count(), 1);
}

// Ported: packages/engine-ts/test/design-read.test.ts "F-FIG-02 detection by content > [F-FIG-02] detects a FigCraft zip by its document.json and bare JSON by its header, whatever the name"
#[test]
fn f_fig_02_detects_by_content_whatever_the_name() {
    let found = Some(EngineDetection { kind: DocumentKind::Design, format: "figcraft".into(), encrypted: false });
    // Content wins over the extension
    assert_eq!(engine().detect(&fig_bytes(&small()), "anything.bin"), found);
    assert_eq!(engine().detect(&bare(&small()), "x.json"), found);
    assert_eq!(engine().detect(br#"{"format":"geojson"}"#, "a.json"), None);
}

// Ported: packages/engine-ts/test/design-read.test.ts "F-FIG-03 screens > [F-FIG-03] makes one page per top-level node of every document page, sized to its box, over the page's canvas colour"
#[test]
fn f_fig_03_makes_one_page_per_top_level_node() {
    // Two document pages, three screens: a slice, a hidden node and an empty node are not screens
    let f = |at: [f64; 4], props: Value| frame(at, props, &[]);
    let app = page(
        "App",
        rgba(10, 20, 30, 1.0),
        &[
            f([0.0, 0.0, 300.0, 100.0], json!({ "name": "Wide" })),
            f([400.0, 0.0, 100.0, 200.0], json!({ "name": "Tall" })),
            boxed("slice", [0.0, 300.0, 50.0, 50.0], json!({}), &[]),
            f([0.0, 500.0, 50.0, 50.0], json!({ "visible": false })),
            f([0.0, 600.0, 0.0, 40.0], json!({})),
        ],
    );
    let card = f([0.0, 0.0, 120.0, 120.0], json!({ "name": "Card" }));
    let h = design(&fig_bytes(&fig_doc(&[app, page("Specs", rgba(255, 255, 255, 1.0), &[card])])));
    // The three that are screens, in order
    assert_eq!(h.page_count(), 3);
    assert_eq!(h.page_size(0).unwrap(), SizePt { w: 300.0, h: 100.0 });
    assert_eq!(h.page_size(1).unwrap(), SizePt { w: 100.0, h: 200.0 });
    let b = render(h.as_ref(), 0, 1.0);
    assert_eq!((b.width, b.height), (300, 100));
    // The empty frame shows the canvas colour of its page
    assert_eq!(at(&b, 0, 0), [10, 20, 30]);
    assert_eq!(at(&render(h.as_ref(), 2, 1.0), 0, 0), WHITE);
}

// Ported: packages/engine-ts/test/design-read.test.ts "F-FIG-03 screens > [F-FIG-03] puts a screen with a position on the canvas at the origin of its page, and finds its bounds under a rotation"
#[test]
fn f_fig_03_puts_a_turned_screen_at_the_origin() {
    // A quarter turn at (1100, 500): the page is as wide as the frame is tall, and the frame fills it
    let props = json!({ "transform": [0, 1, -1, 0, 1100, 500], "width": 100, "height": 60,
        "fills": [solid(255, 0, 0)] });
    let h = design(&fig_bytes(&fig_doc(&[canvas(&[fig("frame", props, &[])])])));
    assert_eq!(h.page_size(0).unwrap(), SizePt { w: 60.0, h: 100.0 });
    let b = render(h.as_ref(), 0, 1.0);
    assert_eq!(at(&b, 30, 50), RED);
}

fn entry(title: &str, level: u32, index: u32, children: Vec<OutlineItem>) -> OutlineItem {
    let target = OutlineTarget { kind: OutlineKind::Page, index };
    OutlineItem { title: title.to_owned(), level, target, children }
}

// Ported: packages/engine-ts/test/design-read.test.ts "F-FIG-14 outline and properties > [F-FIG-14] lists the document pages with their screens, and reports the document name"
#[test]
fn f_fig_14_lists_pages_with_their_screens() {
    // Page entries jump to their first screen, screen entries to their own page
    let named = |name: &str, x: f64| frame([x, 0.0, 10.0, 10.0], json!({ "name": name }), &[]);
    let white = rgba(255, 255, 255, 1.0);
    let doc = fig_doc(&[
        page("App", white.clone(), &[named("Home", 0.0), named("Detail", 20.0)]),
        page("Specs", white, &[named("Card", 0.0)]),
    ]);
    // Two pages, three screens
    let h = design(&fig_bytes(&doc));
    let app = entry("App", 1, 0, vec![entry("Home", 2, 0, vec![]), entry("Detail", 2, 1, vec![])]);
    let specs = entry("Specs", 1, 2, vec![entry("Card", 2, 2, vec![])]);
    assert_eq!(h.outline(), [app, specs]);
    assert_eq!(h.info().title.as_deref(), Some("Test design"));
}

// Names that are empty get a stand-in; a blank document name is no title
#[test]
fn f_fig_14_names_what_has_no_name() {
    let unnamed = frame([0.0, 0.0, 10.0, 10.0], json!({ "name": "" }), &[]);
    let doc = fig_doc(&[page("", rgba(0, 0, 0, 1.0), &[unnamed.clone(), unnamed])]);
    let h = design(&fig_bytes(&with(doc, json!({ "name": " \n " }))));
    // A page without a name is not grouped: each screen has a page entry of its own
    let one = |i: u32| entry("Page", 1, i, vec![entry(&format!("Screen {}", i + 1), 2, i, vec![])]);
    assert_eq!(h.outline(), [one(0), one(1)]);
    assert_eq!(h.info().title, None);
}

// The reader takes a canvas by its magic, and an archive by its canvas even when it also holds a document
#[test]
fn f_fig_01_reader_takes_a_canvas_it_is_given() {
    // The reader is called directly
    let open = |bytes: Vec<u8>| {
        let pictures = Arc::new(Mutex::new(PictureCache::new(1 << 20)));
        let deps = DesignDeps { fonts: Arc::new(FontDb::new()), pictures };
        open_design(bytes, &limits(), deps, &CancelToken::default()).err()
    };
    let no_header = corrupt("canvas.fig has no header");
    // Bare, and in an archive that also holds a document
    let no_chunks = corrupt("canvas.fig needs a schema and a message chunk");
    assert_eq!(open(b"fig-kiwi\x0f\0\0\0".to_vec()), Some(no_chunks));
    let both = zip(&[("canvas.fig", b"fig-"), ("document.json", &bare(&small()))], false);
    assert_eq!(open(both.clone()), Some(no_header.clone()));
    assert_eq!(refused(&both, limits()), no_header);
}

// The text of the whole document: a blank line between screens, none for a screen without text
#[test]
fn f_fig_13_joins_the_text_of_the_screens_that_have_some() {
    // One screen with the given text
    let screen = |text: &str| {
        let style = json!({});
        let words = text_node([0.0, 0.0, 90.0, 40.0], text, 10.0, solid(0, 0, 0), json!({}), style);
        frame([0.0, 0.0, 100.0, 50.0], json!({}), &[words])
    };
    // And one without any
    let empty = frame([0.0, 0.0, 100.0, 50.0], json!({}), &[]);
    let h = design(&fig_bytes(&fig_doc(&[canvas(&[screen("one\ntwo"), empty, screen("three")])])));
    assert_eq!(h.text(None), "one\ntwo\n\nthree");
}

// Without any font a character advances half the size and an automatic line is 1.2 sizes high (values from v1.0)
#[test]
fn f_fig_11_lays_text_out_without_fonts() {
    // A text of two lines
    let style = json!({ "line_height": { "unit": "auto", "value": 0 } });
    let words = text_node([5.0, 5.0, 90.0, 90.0], "ab\ncd", 10.0, solid(0, 0, 0), json!({}), style);
    let screen = frame([0.0, 0.0, 100.0, 100.0], json!({}), &[words]);
    let pictures = Arc::new(Mutex::new(PictureCache::new(1 << 20)));
    let deps = DesignDeps { fonts: Arc::new(FontDb::new()), pictures };
    let bytes = fig_bytes(&fig_doc(&[canvas(&[screen])]));
    let h = open_design(bytes, &limits(), deps, &CancelToken::default()).unwrap();
    // Two characters of 5 points each
    let line = |y: f64, text: &str| {
        let rect = RectPt { x: 5.0, y, w: 10.0, h: 12.0 };
        TextRun { rect, turn: None, text: text.to_owned(), edges_pt: vec![5.0, 10.0, 15.0] }
    };
    assert_eq!(h.text_runs(0), [line(5.0, "ab"), line(17.0, "cd")]);
}

// Written for P3-06: of records that claim one id the last counts, number keys first and by value, as v1.0 reads them
#[test]
fn f_fig_01_takes_the_last_record_of_an_id_in_key_order() {
    let record = |w: u32| format!(r#"{{"id":70,"type":"frame","width":{w},"height":10}}"#);
    let page = r#""1":{"id":1,"type":"page","children":[70]}"#;
    // Written as 10000 then 9000: the one under 10000 counts, unless a name follows
    let numbers = format!(r#""10000":{},"9000":{}"#, record(20), record(10));
    let named = format!(r#""name":{},{numbers}"#, record(30));
    // The width tells which record was taken
    for (records, width) in [(numbers, 20.0), (named, 30.0)] {
        let text = format!(r#"{{"format":"figcraft","version":1,"pages":[1],"nodes":{{{records},{page}}}}}"#);
        assert_eq!(design(text.as_bytes()).page_size(0).unwrap().w, width, "{text}");
    }
}
