//! Reading `VectorCraft` files (F-VEC-01, 02, 18): plain JSON, gzip, the three file versions, the old format name, the
//! header checks and typed errors, detection, and the document properties and outline the handle reports.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::*;
use serde_json::{Value, json};
use vd_contracts::{DocumentEngine, DocumentKind, OutlineKind, OutlineTarget};

/// A small document: one red box.
fn small(extra: Value) -> Vec<u8> {
    of(&[boxed(10.0, 10.0, 50.0, 50.0, &[red()])], extra)
}

// Ported: packages/engine-ts/test/vector-read.test.ts "F-VEC-01 opening files > [F-VEC-01] opens plain JSON and gzip-compressed JSON, and the old format name"
#[test]
fn f_vec_01_opens_plain_json_gzip_json_and_the_old_format_name() {
    // The same document three ways: plain, gzip (told apart by its magic bytes) and under the name `drawcraft`
    for data in [small(json!({})), gzip(&small(json!({}))), small(json!({ "format": "drawcraft", "version": 1 }))] {
        let h = vector(&data);
        // The same information each way
        let info = h.info();
        assert_eq!(info.kind, DocumentKind::Vector);
        assert_eq!((info.source_format.as_str(), info.encrypted), ("vectorcraft", false));
        assert_eq!(h.page_count(), 1);
    }
}

// Ported: packages/engine-ts/test/vector-read.test.ts "F-VEC-01 opening files > [F-VEC-01] reads file versions 1 to 4 and refuses a newer one with a typed error"
#[test]
fn f_vec_01_reads_versions_1_to_4_and_refuses_a_newer_one() {
    for version in [1, 2, 3, 4] {
        assert_eq!(vector(&small(json!({ "version": version }))).page_count(), 1, "{version}");
    }
    // A version above 4 is "too new"; a byte-order mark and an unknown field are harmless
    assert_eq!(refused(&small(json!({ "version": 5 }))), "UnsupportedFormatError");
    let bom = [vec![0xef, 0xbb, 0xbf], small(json!({ "future_field": { "a": [1, 2, 3] } }))].concat();
    assert_eq!(vector(&bom).page_count(), 1);
}

// Ported: packages/engine-ts/test/vector-read.test.ts "F-VEC-01 opening files > [F-VEC-01] rejects data that is not a VectorCraft document with a typed error"
#[test]
fn f_vec_01_rejects_data_that_is_not_a_vectorcraft_document() {
    // Not JSON, JSON of another kind, a header without a document, an array, damaged gzip
    let cases: [&[u8]; 5] = [
        b"{ not json",
        br#"{"format":"geojson","document":{}}"#,
        br#"{"format":"vectorcraft","version":4}"#,
        b"[1,2,3]",
        &[0x1f, 0x8b, 8, 0, 1, 2, 3, 4, 5, 6],
    ];
    // Each ends in the same typed error
    for data in cases {
        assert_eq!(refused(data), "CorruptDocumentError", "{data:?}");
    }
}

// Ported: packages/engine-ts/test/vector-read.test.ts "F-VEC-01 opening files > [F-VEC-01] reports the document properties (title, artboards, generator) in the handle's info"
#[test]
fn f_vec_01_reports_title_artboards_and_generator() {
    let boards = json!([artboard(0.0, 0.0, 100.0, 50.0, "Front"), artboard(0.0, 100.0, 100.0, 150.0, "Back")]);
    let h = vector(&small(json!({ "title": "  Poster  ", "artboards": boards })));
    // The title is trimmed, the artboards name the outline entries
    assert_eq!(h.info().title.as_deref(), Some("Poster"));
    assert_eq!(h.page_count(), 2);
    let outline: Vec<_> = h.outline().into_iter().map(|o| (o.title, o.level, o.target, o.children.len())).collect();
    let page = |index| OutlineTarget { kind: OutlineKind::Page, index };
    assert_eq!(outline, [("Front".to_owned(), 1, page(0), 0), ("Back".to_owned(), 1, page(1), 0)]);
    // The reader keeps the header fields
    let d = read(&small(json!({ "title": "T" })));
    assert_eq!((d.title.as_str(), d.generator.as_str(), d.units.as_str()), ("T", "VectorCraft test writer", "Points"));
    assert!((d.version - 4.0).abs() < f64::EPSILON);
}

// Ported: packages/engine-ts/test/vector-read.test.ts "F-VEC-02 detection by content > [F-VEC-02] detects a VectorCraft document by its JSON header or by gzip with the extension, whatever the name"
#[test]
fn f_vec_02_detects_by_json_header_or_gzip_with_the_extension() {
    // Content wins over the extension; gzip needs the extension
    let detect = |data: &[u8], name: &str| serde_json::to_value(engine().detect(data, name)).unwrap();
    let vector = json!({ "kind": "vector", "format": "vectorcraft", "encrypted": false });
    assert_eq!(detect(&small(json!({})), "anything.bin"), vector);
    assert_eq!(detect(&small(json!({ "format": "drawcraft" })), "old.drawcraft"), vector);
    // Gzip is told apart by the extension
    let zipped = gzip(&small(json!({})));
    assert_eq!(detect(&zipped, "a.vectorcraft"), vector);
    assert_eq!(detect(&zipped, "a.bin"), Value::Null);
    assert_eq!(detect(br#"{"format":"geojson"}"#, "a.json"), Value::Null);
}

// Written for P3-05: the optional gzip header fields (RFC 1952: extra 4, name 8, comment 16, header check 2)
#[test]
fn f_vec_01_opens_gzip_with_every_optional_header_field() {
    let plain = gzip(&small(json!({})));
    let fields: [(u8, &[u8]); 5] = [
        (4, &[3, 0, 9, 9, 9]),
        (8, b"name\0"),
        (16, b"comment\0"),
        (2, &[1, 2]),
        // All together, in the order of the format
        (30, b"\x03\0\x09\x09\x09name\0comment\0\x01\x02"),
    ];
    // The fields lie between the ten fixed bytes and the data
    for (flags, extra) in fields {
        let mut data = [&plain[..10], extra, &plain[10..]].concat();
        data[3] = flags;
        assert_eq!(vector(&data).page_count(), 1, "{flags}");
    }
}
