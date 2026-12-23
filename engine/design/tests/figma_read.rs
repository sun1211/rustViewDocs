//! Reading Figma `.fig` files: the zip and the bare canvas, deflate and zstd chunks, the kiwi decoder, the info of the
//! document, and typed errors for damaged, hostile and foreign data.
// Ported: $SRC packages/engine-ts/test/figma-read.test.ts
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::figma::*;
use common::{design, limits, open_with, refused, zip};
use serde_json::{Value, json};
use vd_contracts::{CancelToken, DocumentKind, EngineDocument, EngineError, OpenLimits};
use vd_engine_design::figma::kiwi::{KeepField, Value as Kiwi, decode_message, decode_schema};

/// One red frame of 100 × 80 points.
fn one() -> Value {
    // Named, so the outline shows it
    let frame = boxed_at(
        10,
        1,
        "FRAME",
        [0.0, 0.0, 100.0, 80.0],
        "!",
        json!({ "name": "Home", "fillPaints": [solid(255, 0, 0)] }),
    );
    // On the only canvas
    one_canvas(&[frame], &[])
}

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

fn over(value: u64, max: u64) -> EngineError {
    EngineError::Limit { limit: "maxPartBytes".into(), value: Some(value), max: Some(max) }
}

/// A canvas of already packed chunks in an archive.
fn packed(schema: &[u8], message: &[u8]) -> Vec<u8> {
    archive_of(&canvas_of("fig-kiwi", &[schema, message]), "Test file", &[])
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 opening Figma files > [F-FIG-18] opens a .fig archive with deflate chunks, and with zstd chunks"
#[test]
fn f_fig_18_opens_an_archive_with_deflate_or_zstd_chunks() {
    // The writer makes raw zstd blocks
    let zstd = packed(&zstd_raw(&schema_bytes(DEFS)), &zstd_raw(&message_bytes(&one())));
    // The same document packed both ways opens to one screen named by meta.json
    for bytes in [archive_of(&canvas_bytes(&one()), "Test file", &[]), zstd] {
        let h = design(&bytes);
        let info = h.info();
        assert_eq!((info.kind, info.source_format.as_str()), (DocumentKind::Design, "fig"));
        assert_eq!((info.encrypted, info.title.as_deref()), (false, Some("Test file")));
        assert_eq!(h.page_count(), 1);
        assert_eq!(json!(h.page_size(0).unwrap()), json!({ "w": 100.0, "h": 80.0 }));
    }
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 opening Figma files > [F-FIG-18] opens a bare canvas, and finds the content under any name"
#[test]
fn f_fig_18_opens_a_bare_canvas_and_any_name() {
    let bare_canvas = design(&canvas_bytes(&one()));
    // The clipboard's canvas has no archive around it, so no name
    assert_eq!((bare_canvas.page_count(), bare_canvas.info().title.clone()), (1, None));
    // A Figma archive under a .docx name is still found by its content
    let Ok(EngineDocument::Design(h)) = open_with("report.docx", &fig_zip(&one()), limits()) else {
        panic!("not opened as a design");
    };
    assert_eq!((h.page_count(), h.info().source_format.as_str()), (1, "fig"));
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 opening Figma files > [F-FIG-18] refuses a FigJam whiteboard and a canvas with no schema or message, with typed errors"
#[test]
fn f_fig_18_refuses_a_whiteboard_and_cut_canvases() {
    let schema = deflate(&schema_bytes(DEFS));
    let message = deflate(&message_bytes(&one()));
    // A whiteboard is another product's file
    let jam = EngineError::UnsupportedFormat { format: "FigJam whiteboard".into(), legacy: false };
    assert_eq!(refused(&canvas_of("fig-jam.", &[&schema, &message]), limits()), jam);
    let whole = canvas_bytes(&one());
    let needs = corrupt("canvas.fig needs a schema and a message chunk");
    assert_eq!(refused(&whole[..12], limits()), needs);
    // Shorter than the header the engine does not know it for a Figma file
    let unknown = EngineError::UnsupportedFormat { format: "unknown".into(), legacy: false };
    assert_eq!(refused(&whole[..11], limits()), unknown);
    // In an archive the reader names it
    let short = archive_of(&whole[..11], "x", &[]);
    assert_eq!(refused(&short, limits()), corrupt("canvas.fig has no header"));
    // A chunk that claims more bytes than the file has, and a length cut in two
    assert_eq!(refused(&whole[..40], limits()), corrupt("truncated chunk"));
    assert_eq!(refused(&whole[..14], limits()), corrupt("truncated chunk"));
    // An archive with neither a canvas nor a document
    let none = zip(&[("meta.json", b"{}")], true);
    assert!(open_with("a.fig", &none, limits()).is_err());
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 opening Figma files > [F-FIG-18] reports garbage chunks, a hostile schema and a message that lies about its arrays as damaged"
#[test]
fn f_fig_18_reports_garbage_and_lies_as_damaged() {
    let message = message_bytes(&one());
    let bad = |schema: &[u8], raw: &[u8]| refused(&archive_of(&canvas_raw(schema, raw), "x", &[]), limits());
    // A schema of five bytes of nonsense, and one claiming a million definitions
    assert_eq!(bad(&[1, 2, 3, 4, 5], &message), corrupt("kiwi: unterminated string"));
    assert_eq!(bad(&[0xff, 0xff, 0x3f], &message), corrupt("kiwi: too many definitions"));
    // An array count beyond the data
    let lies = bad(&schema_bytes(DEFS), &[2, 0xff, 0xff, 0xff, 0x07]);
    assert_eq!(lies, corrupt("kiwi: array longer than the data"));
    // Chunks that are neither zstd nor deflate
    let garbage = [7u8; 40];
    assert_eq!(refused(&packed(&garbage, &garbage), limits()), corrupt("damaged deflate chunk"));
    let cut_zstd = &zstd_raw(&message)[..20];
    let schema = zstd_raw(&schema_bytes(DEFS));
    assert_eq!(refused(&packed(&schema, cut_zstd), limits()), corrupt("damaged zstd chunk"));
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 opening Figma files > [F-FIG-18] stops a chunk that inflates past the part limit"
#[test]
fn f_fig_18_stops_a_chunk_past_the_part_limit() {
    let big = msg(&[node(0, None, "DOCUMENT", "!", json!({}))], &[vec![0; 100_000]]);
    let small = OpenLimits { max_part_bytes: 20_000, ..limits() };
    // Refused while it unpacks: the decoder stops at the first window past the limit
    assert_eq!(refused(&fig_zip(&big), small), over(32_768, 20_000));
}

// The card's extra test: a length of kiwi data that runs past the end of the buffer, for each kind of length
#[test]
fn f_fig_18_refuses_a_kiwi_length_past_the_buffer() {
    let open = |raw: &[u8]| refused(&canvas_raw(&schema_bytes(DEFS), raw), limits());
    // `blobs` (field 3) claims one blob (2) of 100 bytes (1) and holds three
    let blob = [3, 1, 1, 100, 1, 2, 3];
    assert_eq!(open(&blob), corrupt("kiwi: array longer than the data"));
    // One byte more than is left is already past
    assert_eq!(open(&[3, 1, 1, 4, 1, 2, 3]), corrupt("kiwi: array longer than the data"));
    // As many bytes as are left is not past the end: the message then ends without its zero tag
    assert_eq!(open(&[3, 1, 1, 3, 1, 2, 3]), corrupt("kiwi: unexpected end of data"));
    // An array of node changes longer than the rest
    assert_eq!(open(&[2, 5, 0, 0]), corrupt("kiwi: array longer than the data"));
    // A string with no end: one node change with a name (field 5)
    assert_eq!(open(&[2, 1, 5, b'a', b'b']), corrupt("kiwi: unterminated string"));
    // A chunk length past the canvas
    let mut canvas = canvas_bytes(&one());
    canvas[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(refused(&canvas, limits()), corrupt("truncated chunk"));
}

/// A frame with a 128 KiB window and `blocks` runs of 128 KiB of zeros, four bytes each.
fn zstd_bomb(blocks: u32) -> Vec<u8> {
    // Magic, no content size, window descriptor
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x38];
    for i in 0..blocks {
        zstd_block(&mut out, i + 1 == blocks, 1, 131_072);
        out.push(0);
    }
    out
}

// The card's extra test: a few kilobytes that unpack to gigabytes are stopped at the limit, as the message and as the
// schema
#[test]
fn f_fig_18_stops_a_zstd_bomb() {
    // 40,000 blocks are 5 GiB
    let bomb = zstd_bomb(40_000);
    assert!(bomb.len() < 200_000);
    let small = OpenLimits { max_part_bytes: 1_000_000, ..limits() };
    let schema = zstd_raw(&schema_bytes(DEFS));
    assert_eq!(refused(&packed(&schema, &bomb), small), over(1_048_576, 1_000_000));
    // The schema has a cap of its own
    let message = deflate(&message_bytes(&one()));
    assert_eq!(refused(&packed(&bomb, &message), limits()), over(16_908_288, 16_777_216));
    // A deflate bomb stops the same way
    let zeros = deflate(&vec![0; 4_000_000]);
    assert_eq!(refused(&packed(&schema, &zeros), small), over(1_015_808, 1_000_000));
}

fn bytes_of(v: &Kiwi) -> Vec<u8> {
    // Anything else is a fault of the test
    match v {
        Kiwi::Bytes(b) => b.to_vec(),
        other => panic!("not bytes: {other:?}"),
    }
}

/// The decoded value as JSON.
fn json_of(v: &Kiwi) -> Value {
    // Value by value
    match v {
        Kiwi::Bool(b) => json!(b),
        Kiwi::Num(n) => json!(n),
        Kiwi::Str(s) => json!(&**s),
        Kiwi::Bytes(b) => json!(b.to_vec()),
        Kiwi::List(l) => Value::Array(l.iter().map(json_of).collect()),
        // Objects by their field names
        Kiwi::Obj(o) => {
            let member = |k: &str| (k.to_owned(), json_of(o.get(k).unwrap()));
            Value::Object(o.names().map(member).collect())
        }
    }
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 the kiwi decoder > [F-FIG-18] decodes integers, floats, strings, enums, structs, arrays and bytes as the writer wrote them"
#[test]
fn f_fig_18_decodes_every_field_kind() {
    // Negative, fractional and nested values
    let text = node(
        7,
        Some(3),
        "TEXT",
        "!",
        json!({ "name": "héllo", "opacity": 0.25, "fontSize": -1.5,
        "size": { "x": 12, "y": 0 }, "overrideLevel": -7,
        "textData": { "characters": "ab", "characterStyleIDs": [0, 5, 300] } }),
    );
    let bytes = message_bytes(&msg(&[text], &[vec![9, 8, 7]]));
    // Nothing left out
    let schema = decode_schema(&schema_bytes(DEFS)).unwrap();
    let m = decode_message(&schema, "Message", &bytes, 1_000_000, None, &CancelToken::default()).unwrap();
    assert_eq!(m.get("type").map(json_of), Some(json!("NODE_CHANGES")));
    let Some(Kiwi::List(changes)) = m.get("nodeChanges") else { panic!("no changes") };
    // Every field the writer wrote, with numbers as doubles
    let got = json_of(&changes[0]);
    for (key, want) in [
        ("guid", json!({ "sessionID": 1.0, "localID": 7.0 })),
        ("type", json!("TEXT")),
        ("name", json!("héllo")),
        ("opacity", json!(0.25)),
        ("fontSize", json!(-1.5)),
        ("size", json!({ "x": 12.0, "y": 0.0 })),
        ("overrideLevel", json!(-7.0)),
        ("textData", json!({ "characters": "ab", "characterStyleIDs": [0.0, 5.0, 300.0] })),
    ] {
        assert_eq!(got[key], want, "{key}");
    }
    // A byte array comes back as bytes
    let Some(Kiwi::List(blobs)) = m.get("blobs") else { panic!("no blobs") };
    assert_eq!(bytes_of(blobs[0].get("bytes").unwrap()), [9, 8, 7]);
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 the kiwi decoder > [F-FIG-18] skips fields the caller does not keep without building them"
#[test]
fn f_fig_18_skips_fields_it_does_not_keep() {
    let frame = boxed_at(7, 3, "FRAME", [5.0, 6.0, 10.0, 20.0], "!", json!({ "name": "gone" }));
    let bytes = message_bytes(&msg(&[frame], &[]));
    let schema = decode_schema(&schema_bytes(DEFS)).unwrap();
    // `keep` drops the name and the transform; what stays is intact
    let keep = |def: &str, field: &str| !(def == "NodeChange" && (field == "name" || field == "transform"));
    let cancel = CancelToken::default();
    let m = decode_message(&schema, "Message", &bytes, 1_000_000, Some(&keep), &cancel).unwrap();
    let Some(Kiwi::List(changes)) = m.get("nodeChanges") else { panic!("no changes") };
    assert_eq!((changes[0].get("name"), changes[0].get("transform")), (None, None));
    assert_eq!(changes[0].get("size").map(json_of), Some(json!({ "x": 10.0, "y": 20.0 })));
    // A dropped value is not built, so it costs no value of the budget: the whole message costs more
    let cost = |keep: Option<KeepField<'_>>| {
        (1..1000).find(|&n| decode_message(&schema, "Message", &bytes, n, keep, &cancel).is_ok())
    };
    assert!(cost(Some(&keep)) < cost(None));
}

// Ported: packages/engine-ts/test/figma-read.test.ts "F-FIG-18 the kiwi decoder > [F-FIG-18] keeps a field named __proto__ as plain data, and refuses messages past the value budget"
#[test]
fn f_fig_18_keeps_any_field_name_and_the_value_budget() {
    // A schema may name a field anything
    let defs = [Def { name: "Message", kind: 2, fields: "__proto__:uint list:uint[]" }];
    let schema = decode_schema(&schema_bytes(&defs)).unwrap();
    let bytes = [1, 5, 2, 3, 1, 2, 3, 0];
    let cancel = CancelToken::default();
    let read = |budget| decode_message(&schema, "Message", &bytes, budget, None, &cancel);
    let m = read(1000).unwrap();
    assert_eq!(json_of(&m), json!({ "__proto__": 5.0, "list": [1.0, 2.0, 3.0] }));
    // The message, the number, the array and its three elements: six values
    assert_eq!(read(6).map(|_| ()), Ok(()));
    assert_eq!(read(5).map(|_| ()), Err(corrupt("kiwi: too many values")));
    assert_eq!(read(2).map(|_| ()), Err(corrupt("kiwi: too many values")));
}
