//! Hostile and huge Figma files: every limit at its value and one past it, loops in references, instances that multiply
//! and cancelling.
// Written for P3-07: the limits of the container, the message decoder, geometry, text and the scene
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::figma::*;
use common::{BLUE, RED, WHITE, at, design, limits, near, refused, render, with};
use serde_json::{Value, json};
use vd_contracts::{Bitmap, CancelToken, DesignHandle, EngineError, OpenLimits, WarningCode};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_design::figma::kiwi::{KeepField, decode_message, decode_schema, value_budget};
use vd_engine_design::{DesignDeps, open_design};

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

fn over(value: u64, max: u64) -> EngineError {
    EngineError::Limit { limit: "maxPartBytes".into(), value: Some(value), max: Some(max) }
}

fn geom(blob: u32) -> Value {
    json!([{ "windingRule": "NONZERO", "commandsBlob": blob }])
}

/// Blob 0 the screen, blob 1 a 40 × 40 square.
fn blobs() -> Vec<Vec<u8>> {
    vec![rect_path(200.0, 200.0), rect_path(40.0, 40.0)]
}

/// The white 200 × 200 screen, id 10.
fn screen() -> Value {
    let fields = json!({ "fillPaints": [common::figma::solid(255, 255, 255)], "fillGeometry": geom(0) });
    boxed_at(10, 1, "FRAME", [0.0, 0.0, 200.0, 200.0], "!", fields)
}

/// A 40 × 40 square at (x, 10).
fn square(id: u32, parent: u32, x: f64, position: &str, fill: Value, extra: Value) -> Value {
    let fields = with(json!({ "fillPaints": [fill], "fillGeometry": geom(1) }), extra);
    boxed_at(id, parent, "ROUNDED_RECTANGLE", [x, 10.0, 40.0, 40.0], position, fields)
}

fn red() -> Value {
    common::figma::solid(255, 0, 0)
}

/// The handle of a document: the screen and `nodes`.
fn open(nodes: &[Value], blobs: &[Vec<u8>]) -> Box<dyn DesignHandle> {
    let all: Vec<Value> = std::iter::once(screen()).chain(nodes.iter().cloned()).collect();
    design(&canvas_bytes(&one_canvas(&all, blobs)))
}

fn first(h: &dyn DesignHandle) -> Bitmap {
    render(h, 0, 1.0)
}

fn noted(h: &dyn DesignHandle) -> u32 {
    common::count_of(h, WarningCode::FeatureNotSupported)
}

fn shows(b: &Bitmap, x: u32, color: common::Rgb) -> bool {
    near(at(b, x, 30), color, 3)
}

// ---- the decoder ------------------------------------------------------------------------------------------------

/// A schema of `n` definitions, each a message without fields, the first named `Message`.
fn empty_defs(n: usize) -> Vec<u8> {
    // Name, kind, no fields
    let mut out = Vec::new();
    var_uint(&mut out, n as u64);
    for i in 0..n {
        // Only the first has the name a decoder asks for
        string(&mut out, if i == 0 { "Message" } else { "d" });
        out.extend([2, 0]);
    }
    out
}

/// A schema of messages with the given numbers of `uint` fields.
fn wide_defs(counts: &[u32]) -> Vec<u8> {
    let mut out = Vec::new();
    var_uint(&mut out, counts.len() as u64);
    // Each definition has its own ids
    for &n in counts {
        string(&mut out, "Message");
        out.push(2);
        var_uint(&mut out, u64::from(n));
        // Name "f", type uint (!3 = -4, written 7), not an array, ids from 1
        for i in 0..n {
            out.extend([b'f', 0, 7, 0]);
            var_uint(&mut out, u64::from(i) + 1);
        }
    }
    out
}

fn schema_error(data: &[u8]) -> Option<EngineError> {
    decode_schema(data).err()
}

#[test]
fn f_fig_18_bounds_schema_definitions_and_fields() {
    let too_many = |n: &str| Some(corrupt(&format!("kiwi: too many {n}")));
    assert_eq!(schema_error(&empty_defs(10_000)), None);
    assert_eq!(schema_error(&empty_defs(10_001)), too_many("definitions"));
    // More definitions than bytes left is refused before any is read
    assert_eq!(schema_error(&[5, 0]), too_many("definitions"));
    assert_eq!(schema_error(&wide_defs(&[10_000])), None);
    assert_eq!(schema_error(&wide_defs(&[10_001])), too_many("fields"));
    // Twenty full definitions, then one field more in all
    let full = [10_000; 20];
    assert_eq!(schema_error(&wide_defs(&full)), None);
    assert_eq!(schema_error(&wide_defs(&[&full[..], &[1]].concat())), too_many("fields"));
}

#[test]
fn f_fig_18_reports_every_kind_of_damaged_schema() {
    let one = |kind: u8, fields: &[u8]| {
        let mut out = vec![1];
        string(&mut out, "Message");
        out.push(kind);
        out.extend_from_slice(fields);
        schema_error(&out)
    };
    assert_eq!(one(3, &[0]), Some(corrupt("kiwi: unknown definition kind 3")));
    // Type !8 = -9 (written 17) is no built-in, type 1 (written 2) no definition
    assert_eq!(one(2, &[1, b'f', 0, 17, 0, 1]), Some(corrupt("kiwi: unknown type -9")));
    assert_eq!(one(2, &[1, b'f', 0, 2, 0, 1]), Some(corrupt("kiwi: field f names a missing definition")));
    let twice = [2, b'f', 0, 7, 0, 1, b'g', 0, 7, 0, 1];
    assert_eq!(one(2, &twice), Some(corrupt("kiwi: duplicate field id 1 in Message")));
    // A fifth varint byte with more than four bits, or one more byte after it
    assert_eq!(schema_error(&[0xff, 0xff, 0xff, 0xff, 0x10]), Some(corrupt("kiwi: u32 varint overflow")));
    assert_eq!(schema_error(&[0x80, 0x80, 0x80, 0x80, 0x81]), Some(corrupt("kiwi: u32 varint overflow")));
    assert_eq!(schema_error(&[]), Some(corrupt("kiwi: unexpected end of data")));
}

#[test]
fn f_fig_18_bounds_message_nesting_and_reads_the_wide_integers() {
    // A message inside a message, `deep` times
    let nest = [Def { name: "Message", kind: 2, fields: "a:Message" }];
    let schema = decode_schema(&schema_bytes(&nest)).unwrap();
    let cancel = CancelToken::default();
    let nested = |deep: usize| [vec![1; deep], vec![0; deep + 1]].concat();
    // Built and skipped alike
    for keep in [true, false] {
        let drop_all = |_: &str, _: &str| false;
        let filter: Option<KeepField<'_>> = if keep { None } else { Some(&drop_all) };
        let read = |deep| decode_message(&schema, "Message", &nested(deep), 1000, filter, &cancel).err();
        assert_eq!(read(64), None, "{keep}");
        assert_eq!(read(65), Some(corrupt("kiwi: nested too deeply")), "{keep}");
    }
    // The built-ins after `string` are int64 (!6, written 13) and uint64 (!7, written 15)
    let mut bytes = vec![1];
    string(&mut bytes, "Message");
    bytes.extend([2, 2, b'i', 0, 13, 0, 1, b'u', 0, 15, 0, 2]);
    let schema = decode_schema(&bytes).unwrap();
    let mut message = vec![1, 3, 2];
    message.extend([0xff; 8]);
    message.extend([0xff, 0]);
    let m = decode_message(&schema, "Message", &message, 100, None, &cancel).unwrap();
    use vd_engine_design::figma::kiwi::Value as Kiwi;
    assert_eq!(m.get("i"), Some(&Kiwi::Num(-2.0)));
    assert_eq!(m.get("u"), Some(&Kiwi::Num(18_446_744_073_709_551_615.0)));
}

#[test]
fn f_fig_19_notes_what_a_screen_meets_before_any_is_drawn() {
    // A screen that is an instance without a main: known as soon as the file is open, even past the page limit
    // Notes of screens past the second count too, though only one is shown
    let second = boxed_at(19, 1, "FRAME", [0.0, 0.0, 40.0, 40.0], "#", json!({}));
    let nodes = [screen(), second, boxed_at(20, 1, "INSTANCE", [0.0, 0.0, 40.0, 40.0], "$", json!({}))];
    let bytes = canvas_bytes(&one_canvas(&nodes, &blobs()));
    assert_eq!(noted(design(&bytes).as_ref()), 1);
    let one_page = OpenLimits { max_pages: 1, ..limits() };
    let h = common::try_design(&bytes, one_page).unwrap();
    assert_eq!((h.page_count(), noted(h.as_ref())), (1, 1));
}

#[test]
fn f_fig_18_refuses_unknown_fields_and_roots_and_bounds_values() {
    let schema = decode_schema(&schema_bytes(DEFS)).unwrap();
    let cancel = CancelToken::default();
    let read = |root: &str, data: &[u8]| decode_message(&schema, root, data, 1000, None, &cancel).err();
    assert_eq!(read("Message", &[9, 0]), Some(corrupt("kiwi: Message has no field 9")));
    // An absent definition and one that is no message
    for root in ["Nothing", "GUID"] {
        assert_eq!(read(root, &[0]), Some(corrupt(&format!("kiwi: the schema has no {root} message"))));
    }
    // The budget follows the packed size between its floor and ceiling
    assert_eq!(value_budget(0), 20_000_000);
    assert_eq!(value_budget(5_000_000), 20_000_000);
    assert_eq!(value_budget(6_000_000), 24_000_000);
    assert_eq!(value_budget(u64::MAX), 134_217_728);
}

#[test]
fn f_fig_18_stops_on_a_cancelled_token() {
    let cancel = CancelToken::default();
    cancel.cancel();
    let pictures = Arc::new(Mutex::new(PictureCache::new(1 << 20)));
    let deps = DesignDeps { fonts: Arc::new(FontDb::new()), pictures };
    // Through the reader
    let bytes = canvas_bytes(&one_canvas(&[screen()], &blobs()));
    let found = open_design(bytes, &limits(), deps, &cancel).err();
    assert_eq!(found, Some(EngineError::Cancelled));
    // The decoder looks at the token while it reads a long array
    let schema = decode_schema(&schema_bytes(DEFS)).unwrap();
    let message = assemble(&vec![vec![0]; 100_000], &[]);
    let found = decode_message(&schema, "Message", &message, 1_000_000, None, &cancel).err();
    assert_eq!(found, Some(EngineError::Cancelled));
}

// ---- the container ----------------------------------------------------------------------------------------------

fn good() -> (Vec<u8>, Vec<u8>) {
    let all = [screen(), square(20, 10, 10.0, "!", red(), json!({}))];
    (schema_bytes(DEFS), message_bytes(&one_canvas(&all, &blobs())))
}

/// A canvas of the good schema chunk and `message` as the second chunk.
fn second(message: &[u8]) -> Vec<u8> {
    canvas_of("fig-kiwi", &[&deflate(&good().0), message])
}

fn draws_red(bytes: &[u8]) {
    assert!(shows(&first(design(bytes).as_ref()), 30, RED));
}

#[test]
fn f_fig_18_reads_at_most_sixteen_chunks() {
    let (schema, message) = good();
    let (schema, message) = (deflate(&schema), deflate(&message));
    // Fourteen chunks nobody reads follow the two that are
    let mut chunks: Vec<&[u8]> = vec![&schema, &message];
    chunks.extend(std::iter::repeat_n(&[7u8][..], 14));
    let sixteen = canvas_of("fig-kiwi", &chunks);
    draws_red(&sixteen);
    // What follows the sixteenth is not looked at; a cut length among them is
    draws_red(&[sixteen, vec![0xff; 6]].concat());
    let fifteen = canvas_of("fig-kiwi", &chunks[..15]);
    assert_eq!(refused(&[fifteen, vec![0xff; 6]].concat(), limits()), corrupt("truncated chunk"));
}

#[test]
fn f_fig_18_bounds_the_schema_at_sixteen_mebibytes() {
    let (mut schema, message) = good();
    let message = deflate(&message);
    // Bytes after the last definition are not read
    schema.resize(16 << 20, 0);
    draws_red(&canvas_of("fig-kiwi", &[&deflate(&schema), &message]));
    // One byte more
    schema.push(0);
    let long = canvas_of("fig-kiwi", &[&deflate(&schema), &message]);
    assert_eq!(refused(&long, limits()), over(16_777_217, 16_777_216));
}

#[test]
fn f_fig_18_bounds_each_kind_of_chunk_at_the_part_limit() {
    let (_, message) = good();
    let n = message.len() as u64;
    // The same message in three wrappings
    let zlib = miniz_oxide::deflate::compress_to_vec_zlib(&message, 6);
    // Deflate, zlib and zstd: exactly the limit opens, one byte less does not
    for chunk in [deflate(&message), zlib, zstd_raw(&message)] {
        let bytes = second(&chunk);
        let at_limit = OpenLimits { max_part_bytes: n, ..limits() };
        assert!(vd_engine_design_opens(&bytes, at_limit));
        let below = OpenLimits { max_part_bytes: n - 1, ..limits() };
        assert_eq!(refused(&bytes, below), over(n, n - 1));
    }
}

fn vd_engine_design_opens(bytes: &[u8], limits: OpenLimits) -> bool {
    common::try_design(bytes, limits).is_ok()
}

#[test]
fn f_fig_18_reads_zlib_frames_and_trailing_bytes_as_v1_does() {
    let (_, message) = good();
    let zlib = miniz_oxide::deflate::compress_to_vec_zlib(&message, 6);
    draws_red(&second(&zlib));
    // Bytes after a deflate stream are ignored; the zlib checksum is not read
    draws_red(&second(&[deflate(&message), vec![1, 2, 3]].concat()));
    let mut wrong_sum = zlib.clone();
    *wrong_sum.last_mut().unwrap() ^= 1;
    draws_red(&second(&wrong_sum));
    let damaged = corrupt("damaged deflate chunk");
    // A preset dictionary, a wrong check field, another method, a window past 32 KiB, a cut stream
    let header = |a: u8, b: u8| [&[a, b][..], &zlib[2..]].concat();
    for bad in [header(0x78, 0x20), header(0x78, 0x02), header(0x79, 0x18), header(0x88, 0x1c)] {
        assert_eq!(refused(&second(&bad), limits()), damaged, "{:?}", &bad[..2]);
    }
    let packed = deflate(&message);
    assert_eq!(refused(&second(&packed[..packed.len() / 2]), limits()), damaged);
    // Nothing at all is an empty message, which the decoder refuses
    assert_eq!(refused(&second(&[]), limits()), corrupt("kiwi: unexpected end of data"));
}

#[test]
fn f_fig_18_reads_zstd_frames_one_after_another() {
    let (_, message) = good();
    let (head, tail) = message.split_at(100);
    let two = [zstd_raw(head), zstd_raw(tail)].concat();
    draws_red(&second(&two));
    // A skippable frame between them is passed over
    let skip = [&[0x50, 0x2a, 0x4d, 0x18, 3, 0, 0, 0][..], &[9, 9, 9]].concat();
    draws_red(&second(&[zstd_raw(head), skip, zstd_raw(tail)].concat()));
    let damaged = corrupt("damaged zstd chunk");
    // One to four bytes left over, a skippable frame longer than the rest, a cut block
    for extra in 1..=4 {
        assert_eq!(refused(&second(&[two.clone(), vec![0; extra]].concat()), limits()), damaged);
    }
    let long_skip = [zstd_raw(&message), vec![0x50, 0x2a, 0x4d, 0x18, 9, 0, 0, 0, 1]].concat();
    assert_eq!(refused(&second(&long_skip), limits()), damaged);
    let whole = zstd_raw(&message);
    assert_eq!(refused(&second(&whole[..whole.len() - 1]), limits()), damaged);
    // A window larger than any part: 256 MiB
    let wide = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x90, 1, 0, 0];
    let small = OpenLimits { max_part_bytes: 1_000_000, ..limits() };
    assert_eq!(refused(&second(&wide), small), over(268_435_456, 1_000_000));
}

#[test]
fn f_fig_18_takes_the_name_from_meta_json_when_it_reads() {
    // The same canvas under each meta.json
    let canvas = canvas_bytes(&one_canvas(&[screen()], &blobs()));
    let title = |meta: &[u8]| {
        let parts: [(&str, &[u8]); 2] = [("canvas.fig", &canvas), ("meta.json", meta)];
        design(&common::zip(&parts, true)).info().title.clone()
    };
    assert_eq!(title(br#"{"file_name":"  Home  "}"#), Some("Home".to_owned()));
    // Blank, not a string, absent, not JSON, not an object
    for meta in [&br#"{"file_name":"  "}"#[..], br#"{"file_name":7}"#, b"{}", b"{ not json", b"[]"] {
        assert_eq!(title(meta), None, "{}", String::from_utf8_lossy(meta));
    }
}

#[test]
fn f_fig_18_bounds_the_number_of_node_changes() {
    // Changes with no field at all are skipped, but counted
    let message = |n: usize| canvas_message(&assemble(&vec![vec![0]; n], &[]));
    assert_eq!(design(&message(2_000_000)).page_count(), 0);
    assert_eq!(refused(&message(2_000_001), limits()), corrupt("too many nodes"));
}

// ---- outlines and text ------------------------------------------------------------------------------------------

/// A 10 × 10 square drawn by `commands` path commands.
fn long_path(commands: usize) -> Vec<u8> {
    let mut out = rect_path(10.0, 10.0);
    // The rectangle has five commands; lines back to the start fill up to the count
    out.truncate(out.len() - 1);
    // Each adds one command
    for _ in 5..commands {
        out.push(2);
        out.extend([0f32.to_le_bytes(), 0f32.to_le_bytes()].concat());
    }
    out.push(0);
    out
}

/// What the 40 × 40 node shows where only its whole box reaches: an outline within its cap is 10 × 10, one past it is
/// dropped and an empty list of outlines draws the box.
fn outline_shows(entries: Value, extra: &[Vec<u8>], color: common::Rgb) -> bool {
    // The stored outlines replace the box
    let kids = [square(20, 10, 10.0, "!", red(), json!({ "fillGeometry": entries }))];
    let h = open(&kids, &[blobs(), extra.to_vec()].concat());
    let b = first(h.as_ref());
    assert!(shows_at(&b, 15, 15, RED), "the corner is inside both");
    shows(&b, 30, color)
}

fn shows_at(b: &Bitmap, x: u32, y: u32, color: common::Rgb) -> bool {
    near(at(b, x, y), color, 3)
}

#[test]
fn f_fig_19_bounds_the_commands_of_an_outline() {
    for (commands, want) in [(200_000, WHITE), (200_001, RED)] {
        assert!(outline_shows(geom(2), &[long_path(commands)], want), "{commands}");
    }
}

#[test]
fn f_fig_19_bounds_the_outlines_of_a_node() {
    for (before, want) in [(255, WHITE), (256, RED)] {
        // Outlines of blob 9, which does not exist, still count towards the cap
        let mut entries = vec![json!({ "commandsBlob": 9 }); before];
        entries.push(json!({ "commandsBlob": 2 }));
        assert!(outline_shows(json!(entries), &[rect_path(10.0, 10.0)], want), "{before}");
    }
}

/// A text node with a stored layout.
fn text_of(id: u32, characters: &str, derived: Value) -> Value {
    let fields = json!({ "fillPaints": [common::figma::solid(0, 0, 0)], "fontSize": 20,
        "textData": { "characters": characters }, "derivedTextData": derived });
    boxed_at(id, 10, "TEXT", [0.0, 0.0, 190.0, 190.0], "!", fields)
}

fn glyph(blob: u32, x: f64) -> Value {
    json!({ "commandsBlob": blob, "position": { "x": x, "y": 40 }, "fontSize": 40 })
}

fn baseline(first: u32, end: u32) -> Value {
    json!({ "position": { "x": 0, "y": 25 }, "width": 7, "lineY": 0, "lineHeight": 30, "firstCharacter": first,
        "endCharacter": end })
}

fn runs(node: Value, blobs: &[Vec<u8>]) -> Vec<(String, Vec<f64>)> {
    open(&[node], blobs).text_runs(0).into_iter().map(|r| (r.text, r.edges_pt)).collect()
}

/// The blobs and a unit square glyph (blob 2).
fn with_glyph() -> Vec<Vec<u8>> {
    [blobs(), vec![rect_path(1.0, 1.0)]].concat()
}

#[test]
fn f_fig_20_bounds_the_glyphs_of_a_text() {
    for (before, inked) in [(49_999, true), (50_000, false)] {
        // Glyphs outside the screen, then one inside it
        let mut glyphs = vec![glyph(2, -500.0); before];
        glyphs.push(glyph(2, 100.0));
        // Only the last glyph can leave ink
        let h = open(&[text_of(20, "a", json!({ "glyphs": glyphs }))], &with_glyph());
        let b = first(h.as_ref());
        assert_eq!(near(at(&b, 120, 20), common::BLACK, 3), inked, "{before}");
    }
}

#[test]
fn f_fig_20_bounds_the_lines_of_a_text() {
    // Every baseline restates the one character
    for (n, shown) in [(5_000, 5_000), (5_001, 5_000)] {
        let derived = json!({ "glyphs": [glyph(2, 0.0)], "baselines": vec![baseline(0, 1); n] });
        assert_eq!(runs(text_of(20, "a", derived), &with_glyph()).len(), shown);
    }
}

#[test]
fn f_fig_20_bounds_the_units_of_all_lines_and_the_units_looked_through() {
    // Ten lines of 100,000 units are the most shown
    let long = "a".repeat(100_000);
    let derived = json!({ "glyphs": [glyph(2, 0.0)], "baselines": vec![baseline(0, 100_000); 11] });
    assert_eq!(runs(text_of(20, &long, derived), &with_glyph()).len(), 10);
    // Lines of spaces show nothing, and are still looked through: the last line is past the cap after four
    let spaces = format!("{}x", " ".repeat(1_000_000));
    for (blank, shown) in [(3, 1), (4, 0)] {
        let mut lines = vec![baseline(0, 1_000_000); blank];
        lines.push(baseline(1_000_000, 1_000_001));
        let derived = json!({ "glyphs": [glyph(2, 0.0)], "baselines": lines });
        assert_eq!(runs(text_of(20, &spaces, derived), &with_glyph()).len(), shown, "{blank}");
    }
}

#[test]
fn f_fig_20_bounds_the_path_of_a_stored_text() {
    // Ten glyphs of 200,000 verbs are the most one path holds
    let blobs = [blobs(), vec![long_path(200_000), rect_path(1.0, 1.0)]].concat();
    for (extra, stored) in [(0, true), (1, false)] {
        let mut glyphs = vec![glyph(2, -5000.0); 10];
        glyphs.extend(std::iter::repeat_n(glyph(3, -5000.0), extra));
        let derived = json!({ "glyphs": glyphs, "baselines": [baseline(0, 1)] });
        let h = open(&[text_of(20, "a", derived)], &blobs);
        let found = h.text_runs(0);
        // The stored line is 7 points wide; laid out by the engine it is as wide as the letter
        assert_eq!(found[0].edges_pt == [0.0, 7.0], stored, "{extra}: {:?}", found[0].edges_pt);
        assert_eq!(noted(h.as_ref()) > 0, !stored);
    }
}

#[test]
fn f_fig_20_bounds_the_stored_outlines_of_the_whole_file() {
    let blobs = [blobs(), vec![long_path(200_000)]].concat();
    // Each text holds 2,000,000 verbs; sixteen fit in 32,000,000
    let derived = json!({ "glyphs": vec![glyph(2, -5000.0); 10], "baselines": [baseline(0, 1)] });
    // One text on a screen of its own: a screen has a budget of geometry too
    let mut nodes = Vec::new();
    for i in 0..18 {
        let place = format!("{i:02}");
        nodes.push(boxed_at(100 + i, 1, "FRAME", [0.0, 0.0, 50.0, 50.0], &place, json!({})));
        nodes.push(with(
            text_of(200 + i, "a", derived.clone()),
            json!({ "parentIndex":
            { "guid": g(100 + i), "position": "!" } }),
        ));
    }
    let h = design(&canvas_bytes(&one_canvas(&nodes, &blobs)));
    let stored: Vec<bool> = (0..18).map(|page| h.text_runs(page)[0].edges_pt == [0.0, 7.0]).collect();
    assert_eq!(stored, [[true; 16].as_slice(), &[false; 2]].concat());
}

// ---- the scene --------------------------------------------------------------------------------------------------

/// A main component (40) with `children`, placed away from the screen.
fn main_of(id: u32, position: &str) -> Value {
    boxed_at(id, 1, "SYMBOL", [300.0, 0.0, 40.0, 40.0], position, json!({}))
}

fn instance(id: u32, parent: u32, main: u32, x: f64, position: &str, extra: Value) -> Value {
    let fields = with(json!({ "symbolData": { "symbolID": g(main) }, "frameMaskDisabled": true }), extra);
    boxed_at(id, parent, "INSTANCE", [x, 0.0, 40.0, 40.0], position, fields)
}

#[test]
fn f_fig_19_bounds_the_nodes_made() {
    // The screen, `hidden` squares and one red square: the red one is the node `hidden + 2`
    let file = |hidden: u32| {
        let template = |id: u32| {
            json!({ "guid": g(id), "type": "ROUNDED_RECTANGLE", "visible": false,
                "parentIndex": { "guid": g(10), "position": "a" } })
        };
        // The document, its canvas, the screen and the red square last among the siblings
        let mut nodes = vec![
            node_bytes(&node(0, None, "DOCUMENT", "!", json!({}))),
            node_bytes(&node(1, Some(0), "CANVAS", "!", json!({}))),
            node_bytes(&screen()),
            node_bytes(&square(20, 10, 10.0, "z", red(), json!({}))),
        ];
        // One hidden square written once, then copied with its own id (all ids of this range take three bytes)
        let sample = node_bytes(&template(20_000));
        let id = [0xa0, 0x9c, 0x01];
        let cut = sample.windows(3).position(|w| w == id).unwrap();
        nodes.extend((0..hidden).map(|i| {
            let mut one = sample.clone();
            let mut bytes = Vec::new();
            var_uint(&mut bytes, u64::from(20_000 + i));
            one.splice(cut..cut + 3, bytes);
            one
        }));
        canvas_message(&assemble(&nodes, &blobs()))
    };
    // Ids: the screen is 1, its children follow
    for (hidden, want, notes) in [(399_998, RED, 0), (399_999, WHITE, 1)] {
        let h = design(&file(hidden));
        assert!(shows(&first(h.as_ref()), 30, want), "{hidden}");
        assert_eq!(noted(h.as_ref()), notes, "{hidden}");
    }
}

#[test]
fn f_fig_21_stops_instances_that_multiply() {
    // Twelve mains, each holding ten instances of the next: a million million layers in all
    let mut nodes: Vec<Value> = vec![instance(20, 10, 100, 0.0, "!", json!({}))];
    for level in 0..12 {
        nodes.push(main_of(100 + level, "\""));
        nodes.extend((0..10).map(|i| instance(1000 + level * 10 + i, 100 + level, 101 + level, 0.0, "!", json!({}))));
    }
    nodes.push(main_of(112, "\""));
    nodes.push(square(41, 112, 0.0, "!", red(), json!({})));
    // It opens and draws the first copies
    let h = open(&nodes, &blobs());
    let b = first(h.as_ref());
    assert!(shows(&b, 20, RED));
    assert!(noted(h.as_ref()) > 0);
}

#[test]
fn f_fig_19_ends_parent_loops() {
    // A main that is its own parent, and two layers that are each other's parent
    let selfish = json!({ "parentIndex": { "guid": g(40), "position": "!" } });
    let main = with(main_of(40, "\""), selfish);
    // Neither is below a canvas
    let pair = [
        boxed_at(50, 51, "FRAME", [0.0, 0.0, 10.0, 10.0], "!", json!({})),
        boxed_at(51, 50, "FRAME", [0.0, 0.0, 10.0, 10.0], "!", json!({})),
    ];
    let nodes = [instance(20, 10, 40, 10.0, "!", json!({})), main, square(41, 40, 0.0, "z", red(), json!({}))];
    let h = open(&[&nodes[..], &pair].concat(), &blobs());
    assert!(shows(&first(h.as_ref()), 30, RED));
}

#[test]
fn f_fig_19_looks_through_sections_to_a_depth() {
    // A frame inside `deep` sections
    for (deep, screens, width) in [(64, 1, 100.0), (65, 1, 400.0)] {
        let section = |i: u32| {
            let parent = if i == 0 { 1 } else { 100 + i - 1 };
            boxed_at(100 + i, parent, "SECTION", [0.0, 0.0, 400.0, 300.0], "!", json!({}))
        };
        let mut nodes: Vec<Value> = (0..deep).map(section).collect();
        nodes.push(boxed_at(20, 100 + deep - 1, "FRAME", [0.0, 0.0, 100.0, 80.0], "!", json!({})));
        let h = design(&canvas_bytes(&one_canvas(&nodes, &[])));
        // One level too deep, the section itself is the screen
        assert_eq!(h.page_count(), screens, "{deep}");
        assert_eq!(h.page_size(0).unwrap().w, width, "{deep}");
    }
}

/// An instance overriding the fill of a layer by its old key, in a main with `chain` groups besides.
fn keyed(chain: u32) -> Vec<Value> {
    // The override names the key 900, the layer has id 41
    let row = json!({ "guidPath": { "guids": [g(900)] }, "fillPaints": [common::figma::solid(0, 0, 255)] });
    let overrides = json!({ "symbolData": { "symbolID": g(40), "symbolOverrides": [row] } });
    let mut nodes = vec![
        with(instance(20, 10, 40, 10.0, "!", json!({})), overrides),
        main_of(40, "\""),
        // Last among the children, so it is walked before the chain
        square(41, 40, 0.0, "z", red(), json!({ "overrideKey": g(900) })),
    ];
    // The chain is below the main, hidden
    for i in 0..chain {
        let parent = if i == 0 { 40 } else { 100 + i - 1 };
        nodes.push(node(100 + i, Some(parent), "FRAME", "\"", json!({ "visible": false })));
    }
    nodes
}

#[test]
fn f_fig_21_forgets_old_keys_of_a_main_nested_too_deep() {
    // Blue when the key is known, red when not
    for (chain, want) in [(64, BLUE), (65, RED)] {
        let h = open(&keyed(chain), &blobs());
        assert!(shows(&first(h.as_ref()), 30, want), "{chain}");
    }
}

#[test]
fn f_fig_21_bounds_the_rows_of_an_instance() {
    // Rows for a layer that is not there, then the one that counts
    let row = |id: u32| json!({ "guidPath": { "guids": [g(id)] }, "fillPaints": [common::figma::solid(0, 0, 255)] });
    // The 200,000th row is read, the next is not
    for (before, want) in [(199_999, BLUE), (200_000, RED)] {
        let mut rows = vec![row(999); before];
        rows.push(row(41));
        let overrides = json!({ "symbolData": { "symbolID": g(40), "symbolOverrides": rows } });
        let nodes = [
            with(instance(20, 10, 40, 10.0, "!", json!({})), overrides),
            main_of(40, "\""),
            square(41, 40, 0.0, "!", red(), json!({})),
        ];
        let h = open(&nodes, &blobs());
        assert!(shows(&first(h.as_ref()), 30, want), "{before}");
    }
}

#[test]
fn f_fig_21_bounds_the_work_of_expanding_instances() {
    // Each instance nested in main 50 looks through every path written for the outer instance; the last one shows the
    // red square
    let rows: Vec<Value> = (0..100_000).map(|i| json!({ "guidPath": { "guids": [g(999), g(i)] } })).collect();
    let file = |nested: u32| {
        let overrides = json!({ "symbolData": { "symbolID": g(50), "symbolOverrides": rows } });
        let mut nodes = vec![
            with(instance(20, 10, 50, 0.0, "!", json!({})), overrides),
            main_of(40, "\""),
            main_of(50, "#"),
            main_of(60, "$"),
            square(61, 60, 0.0, "!", red(), json!({})),
            instance(30, 50, 60, 100.0, "z", json!({})),
        ];
        nodes.extend((0..nested).map(|i| instance(1000 + i, 50, 40, 0.0, "!", json!({}))));
        open(&nodes, &blobs())
    };
    // 200,000 steps for each: 400 nested instances are under the budget, 2,000 past it
    let under = file(400);
    assert!(shows(&first(under.as_ref()), 120, RED));
    assert_eq!(noted(under.as_ref()), 0);
    let past = file(2_000);
    assert!(shows(&first(past.as_ref()), 120, WHITE));
    assert!(noted(past.as_ref()) > 0);
}

#[test]
fn f_fig_21_bounds_what_is_kept_for_layers_not_made_yet() {
    // An instance with 10,000 property values hands them to each instance nested in its main, and all of them are
    // made before any of their layers
    let values: Vec<Value> =
        (0..10_000).map(|i| json!({ "defID": g(1_000 + i), "value": { "boolValue": true } })).collect();
    let file = |screens: u32, nested: u32| {
        let mut nodes = vec![
            node(0, None, "DOCUMENT", "!", json!({})),
            node(1, Some(0), "CANVAS", "!", json!({})),
            main_of(40, "x"),
            square(41, 40, 0.0, "!", red(), json!({})),
            main_of(50, "y"),
        ];
        nodes.extend((0..nested).map(|i| instance(1_000 + i, 50, 40, 0.0, "!", json!({}))));
        for i in 0..screens {
            let place = format!("{i:02}");
            nodes.push(boxed_at(10 + i, 1, "FRAME", [0.0, 0.0, 200.0, 200.0], &place, json!({})));
            let set = json!({ "componentPropAssignments": values });
            nodes.push(instance(20 + i, 10 + i, 50, 0.0, "!", set));
        }
        design(&canvas_bytes(&msg(&nodes, &blobs())))
    };
    // 2,000,000 values: the outer instance and 199 nested ones
    for (nested, notes) in [(199, 0), (200, 1)] {
        let h = file(1, nested);
        assert!(shows_at(&render(h.as_ref(), 0, 1.0), 15, 15, RED), "{nested}");
        assert_eq!(noted(h.as_ref()), notes, "{nested}");
    }
    // What a drawn screen kept is given back: two screens of 150 are not one of 300
    let h = file(2, 150);
    for page in 0..2 {
        assert!(shows_at(&render(h.as_ref(), page, 1.0), 15, 15, RED), "{page}");
    }
    assert_eq!(noted(h.as_ref()), 0);
}

#[test]
fn f_fig_21_bounds_what_the_made_nodes_hold() {
    // Each instance copies a square of 64 gradients of 511 stops: 32,768 entries
    let stops = vec![json!({ "color": col(255, 0, 0), "position": 0 }); 511];
    let paints = vec![json!({ "type": "GRADIENT_LINEAR", "stops": stops }); 64];
    // The screen (492), the main that is a screen too (1), 488 instances with their squares (32,769 each), the red
    // square (2) and an eighth of the padding's name. The last square made is one of those off the screen
    let file = |eighths: usize| {
        let mut nodes = vec![main_of(40, "\""), square(41, 40, 0.0, "!", red(), json!({ "fillPaints": paints }))];
        nodes[1].as_object_mut().unwrap().remove("fillGeometry");
        nodes.extend((0..488).map(|i| instance(1000 + i, 10, 40, -500.0, "!", json!({}))));
        let name = "n".repeat(eighths * 8);
        nodes.push(node(30, Some(10), "ROUNDED_RECTANGLE", "y", json!({ "name": name })));
        nodes.push(square(31, 10, 100.0, "z", red(), json!({})));
        open(&nodes, &blobs())
    };
    for (eighths, notes) in [(8_233, 0), (8_234, 1)] {
        let h = file(eighths);
        assert!(shows(&first(h.as_ref()), 120, RED), "{eighths}");
        assert_eq!(noted(h.as_ref()), notes, "{eighths}");
    }
}

#[test]
fn f_fig_21_bounds_property_references_and_values() {
    let refer = |id: u32| json!({ "defID": g(id), "componentPropNodeField": "VISIBLE" });
    // Each value switches the layer off
    let off = |id: u32| json!({ "defID": g(id), "value": { "boolValue": false } });
    let hidden = |refs: Vec<Value>, values: Vec<Value>| {
        let nodes = [
            instance(20, 10, 40, 10.0, "!", json!({ "componentPropAssignments": values })),
            main_of(40, "\""),
            square(41, 40, 0.0, "!", red(), json!({ "componentPropRefs": refs })),
        ];
        shows(&first(open(&nodes, &blobs()).as_ref()), 30, WHITE)
    };
    // The reference that counts is the 64th, then the 65th
    // Unset references before the one that is set
    for (before, applies) in [(63, true), (64, false)] {
        let mut refs = vec![refer(999); before];
        refs.push(refer(500));
        assert_eq!(hidden(refs, vec![off(500)]), applies, "refs {before}");
    }
    // 10,000 values are kept
    for (before, applies) in [(9_999, true), (10_000, false)] {
        let mut values: Vec<Value> = (0..before as u32).map(|i| off(1_000 + i)).collect();
        values.push(off(500));
        assert_eq!(hidden(vec![refer(500)], values), applies, "values {before}");
    }
}

#[test]
fn f_fig_21_follows_property_copies_to_a_depth() {
    for (copies, applies) in [(65, true), (66, false)] {
        // Definition 1000 + i copies 1000 + i + 1; the layer refers to the first, the instance sets the last
        let defs: Vec<Value> =
            (0..copies).map(|i| json!({ "id": g(1000 + i), "parentPropDefId": g(1000 + i + 1) })).collect();
        let refers = json!({ "componentPropRefs": [{ "defID": g(1000), "componentPropNodeField": "VISIBLE" }],
            "componentPropDefs": defs });
        // Only the original is set
        let value = json!([{ "defID": g(1000 + copies), "value": { "boolValue": false } }]);
        let nodes = [
            instance(20, 10, 40, 10.0, "!", json!({ "componentPropAssignments": value })),
            main_of(40, "\""),
            square(41, 40, 0.0, "!", red(), refers),
        ];
        let white = shows(&first(open(&nodes, &blobs()).as_ref()), 30, WHITE);
        assert_eq!(white, applies, "{copies}");
    }
}

#[test]
fn f_fig_18_refuses_a_match_that_reaches_before_the_output() {
    // One fixed-code block: a match of length 3 at distance 1 with nothing written yet, then the end
    let early = [0x03, 0x02, 0x00];
    assert_eq!(refused(&second(&early), limits()), corrupt("damaged deflate chunk"));
}
