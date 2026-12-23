//! The writer of `VectorCraft` documents the tests use, and the helpers to open and probe them.
// Ported: $SRC packages/engine-ts/test/fixtures/vector.ts, test/helpers.ts
// Test code: a broken fixture should stop the test at once, and each test file uses its own part of this
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use serde_json::{Value, json};
use vd_contracts::{
    Bitmap, CancelToken, CivilDateTime, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest, FindHit,
    FindOptions, FontFile, OpenLimits, PageRenderRequest, TextRun, VectorHandle, Warning, WarningCode,
};
use vd_engine::RustEngine;
use vd_engine_vector::model::{VDocument, VKind, VNode};
use vd_engine_vector::read_vector_file;
use vd_formats::{LimitsProfile, limits_for};

/// Desktop limits used by the tests.
pub fn limits() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

/// The engine with the bundled font pack, built once per test process.
pub fn engine() -> &'static RustEngine {
    static ENGINE: OnceLock<RustEngine> = OnceLock::new();
    // The same pack the app ships
    ENGINE.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let list: Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
        // One manifest entry as the engine takes it
        let file = |entry: &Value| {
            let name = entry["file"].as_str().unwrap().to_owned();
            let style = serde_json::from_value(entry["style"].clone()).unwrap();
            let bytes = std::fs::read(root.join(&name)).unwrap().into();
            FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
        };
        let files: Vec<FontFile> = list["fonts"].as_array().unwrap().iter().map(file).collect();
        // All fonts in one batch
        let engine = RustEngine::new();
        engine.register_fonts(&files).unwrap();
        engine
    })
}

/// Opens bytes through the engine.
pub fn open_with(name: &str, bytes: &[u8], limits: OpenLimits) -> Result<EngineDocument, EngineError> {
    let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    let request = EngineOpenRequest { name: name.to_owned(), bytes: Arc::from(bytes), password: None, limits, today };
    engine().open(request, &CancelToken::default())
}

/// The vector handle of bytes, or the error.
pub fn try_vector(bytes: &[u8], limits: OpenLimits) -> Result<Box<dyn VectorHandle>, EngineError> {
    // Every file here is vector art
    match open_with("a.vectorcraft", bytes, limits)? {
        EngineDocument::Vector(handle) => Ok(handle),
        _ => panic!("not a vector document"),
    }
}

/// The vector handle of bytes that must open.
pub fn vector(bytes: &[u8]) -> Box<dyn VectorHandle> {
    try_vector(bytes, limits()).unwrap()
}

/// The error class of bytes that must be refused.
pub fn refused(bytes: &[u8]) -> String {
    // Only the class is compared
    match try_vector(bytes, limits()) {
        Ok(_) => panic!("opened"),
        Err(e) => e.class_name().to_owned(),
    }
}

/// The artboard `page` at `scale`.
pub fn render(h: &dyn VectorHandle, page: u32, scale: f64) -> Bitmap {
    h.render(&PageRenderRequest { page, scale }, &CancelToken::default()).unwrap()
}

/// Every hit of `query`.
pub fn find(h: &dyn VectorHandle, query: &str, match_case: bool) -> Vec<FindHit> {
    let options = FindOptions { match_case, whole_word: false, max_results: None };
    h.find(query, &options, &CancelToken::default()).unwrap()
}

/// The text of each run of the first artboard.
pub fn lines(h: &dyn VectorHandle) -> Vec<String> {
    h.text_runs(0).into_iter().map(|r: TextRun| r.text).collect()
}

/// True when a warning of `code` is reported.
pub fn warned(h: &dyn VectorHandle, code: WarningCode) -> bool {
    h.warnings().iter().any(|w: &Warning| w.code == code)
}

/// How many distinct things are reported under `code`.
pub fn count_of(h: &dyn VectorHandle, code: WarningCode) -> u32 {
    h.warnings().iter().find(|w| w.code == code).map_or(0, |w| w.count)
}

pub type Rgb = [u8; 3];
pub const WHITE: Rgb = [255, 255, 255];
pub const RED: Rgb = [255, 0, 0];
pub const GREEN: Rgb = [0, 255, 0];
pub const BLUE: Rgb = [0, 0, 255];
pub const BLACK: Rgb = [0, 0, 0];

/// RGB of the device pixel at (x, y).
pub fn at(b: &Bitmap, x: u32, y: u32) -> Rgb {
    let i = (y * b.width + x) as usize * 4;
    [b.rgba[i], b.rgba[i + 1], b.rgba[i + 2]]
}

/// True when each channel is within `tol` of the expectation.
pub fn near(a: Rgb, e: Rgb, tol: u8) -> bool {
    a.iter().zip(e).all(|(v, w)| v.abs_diff(w) <= tol)
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// A display colour from 0..255 bytes.
pub fn rgb(r: u8, g: u8, b: u8) -> Value {
    json!({ "model": "rgb", "r": f64::from(r) / 255.0, "g": f64::from(g) / 255.0, "b": f64::from(b) / 255.0 })
}

/// `base` with the members of `extra` added.
pub fn with(mut base: Value, extra: Value) -> Value {
    // Members of `extra` win
    if let (Value::Object(into), Value::Object(from)) = (&mut base, extra) {
        into.extend(from);
    }
    base
}

pub fn solid(color: Value) -> Value {
    json!({ "type": "solid", "color": color })
}

pub fn none() -> Value {
    json!({ "type": "none" })
}

pub fn fill(paint: Value) -> Value {
    json!({ "kind": "fill", "paint": paint })
}

pub fn stroke(paint: Value, width: f64) -> Value {
    json!({ "kind": "stroke", "paint": paint, "width": width })
}

/// A fill of an RGB colour.
pub fn colour(r: u8, g: u8, b: u8) -> Value {
    fill(solid(rgb(r, g, b)))
}

pub fn red() -> Value {
    colour(255, 0, 0)
}

pub fn blue() -> Value {
    colour(0, 0, 255)
}

/// Anchors without handles from points.
pub fn poly(points: &[(f64, f64)], closed: bool) -> Value {
    let anchors: Vec<Value> = points.iter().map(|p| json!({ "p": [p.0, p.1] })).collect();
    json!({ "subpaths": [{ "anchors": anchors, "closed": closed }] })
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], true)
}

/// A circle approximated by four Bézier segments.
pub fn circle(cx: f64, cy: f64, r: f64) -> Value {
    let k = 0.552_284_749_8 * r;
    // Each anchor with its incoming and outgoing handle
    let anchor = |p: [f64; 2], i: [f64; 2], o: [f64; 2]| json!({ "p": p, "in": i, "out": o });
    // Right, bottom, left, top
    json!({ "subpaths": [{ "closed": true, "anchors": [
        anchor([cx + r, cy], [cx + r, cy - k], [cx + r, cy + k]),
        anchor([cx, cy + r], [cx + k, cy + r], [cx - k, cy + r]),
        anchor([cx - r, cy], [cx - r, cy + k], [cx - r, cy - k]),
        anchor([cx, cy - r], [cx - k, cy - r], [cx + k, cy - r]),
    ] }] })
}

/// A node with the given kind object and appearance items.
pub fn node(kind: Value, items: &[Value]) -> Value {
    json!({ "id": id(), "appearance": { "items": items }, "kind": kind })
}

pub fn path(p: Value, items: &[Value]) -> Value {
    node(json!({ "type": "path", "path": p }), items)
}

/// A rectangle node.
pub fn boxed(x0: f64, y0: f64, x1: f64, y1: f64, items: &[Value]) -> Value {
    path(rect(x0, y0, x1, y1), items)
}

pub fn group(children: &[Value]) -> Value {
    node(json!({ "type": "group", "children": children, "clip": false }), &[])
}

/// A clip group: the first child is the clipping path.
pub fn clip_group(clip: Value, children: &[Value]) -> Value {
    let all: Vec<Value> = std::iter::once(clip).chain(children.iter().cloned()).collect();
    node(json!({ "type": "group", "children": all, "clip": true }), &[])
}

pub fn layer_kind(children: &[Value], kind: Value) -> Value {
    let base = json!({ "type": "layer", "color": { "Preset": 0 }, "template": false, "printable": true, "children": children });
    node(with(base, kind), &[])
}

pub fn layer(children: &[Value]) -> Value {
    layer_kind(children, json!({}))
}

/// A text node: point text, one run.
pub fn styled_text(x: f64, y: f64, s: &str, size: f64, color: Value, style: Value) -> Value {
    // The style the writer gives, then the case's changes
    let base = json!({
        "font_family": "Liberation Sans", "font_style": "Regular", "size": size, "tracking": 0, "baseline_shift": 0,
        "h_scale": 100, "v_scale": 100, "rotation": 0, "fill": solid(color), "stroke": none(), "stroke_width": 0,
        "underline": false, "strikethrough": false, "all_caps": false,
    });
    let kind = json!({
        "type": "text", "kind": { "kind": "point" }, "xf": [1, 0, 0, 1, x, y],
        "runs": [{ "text": s, "style": with(base, style) }], "para": { "justify": "Left" },
    });
    // No appearance items: the runs carry the paint
    node(kind, &[])
}

/// Black point text.
pub fn text(x: f64, y: f64, s: &str, size: f64) -> Value {
    styled_text(x, y, s, size, rgb(0, 0, 0), json!({}))
}

/// A gradient fill paint over `(offset, colour, opacity)` stops.
pub fn gradient(kind: &str, stops: &[(f64, Value, f64)], angle: f64) -> Value {
    let stops: Vec<Value> = stops
        // One object per stop, midpoint in the middle
        .iter()
        .map(
            |(offset, color, opacity)| json!({ "offset": offset, "color": color, "opacity": opacity, "midpoint": 0.5 }),
        )
        .collect();
    // The kind is named as the file names it
    json!({ "type": "gradient", "gradient": { "kind": kind, "stops": stops }, "angle": angle })
}

pub fn artboard(x0: f64, y0: f64, x1: f64, y1: f64, name: &str) -> Value {
    json!({ "id": id(), "name": name, "rect": { "x0": x0, "y0": y0, "x1": x1, "y1": y1 } })
}

pub fn effect(name: &str, params: Value) -> Value {
    json!({ "id": name, "params": params, "visible": true })
}

/// The JSON of a document: one 200 × 200 artboard unless `extra` says otherwise. `extra` members replace those of
/// `document`, except `format`, `version` and `images`, which replace the header's.
pub fn doc(layers: &[Value], extra: Value) -> Value {
    let mut root =
        json!({ "format": "vectorcraft", "version": 4, "generator": "VectorCraft test writer", "images": {} });
    let mut document = json!({
        "version": 1, "title": "", "units": "Points", "color_mode": "Rgb",
        "artboards": [artboard(0.0, 0.0, 200.0, 200.0, "Artboard 1")], "layers": layers, "symbols": [], "patterns": [],
    });
    // Header members go to the header, the rest to the document
    if let Value::Object(members) = extra {
        for (key, value) in members {
            let header = matches!(key.as_str(), "format" | "version" | "images");
            (if header { &mut root } else { &mut document })[key] = value;
        }
    }
    // The finished document joins the header
    root["document"] = document;
    root
}

/// A document as bytes.
pub fn bytes(doc: &Value) -> Vec<u8> {
    serde_json::to_vec(doc).unwrap()
}

/// A one-layer document as bytes.
pub fn of(nodes: &[Value], extra: Value) -> Vec<u8> {
    bytes(&doc(&[layer(nodes)], extra))
}

/// The handle of a one-layer document.
pub fn open(nodes: &[Value]) -> Box<dyn VectorHandle> {
    vector(&of(nodes, json!({})))
}

/// The first artboard of a one-layer document at scale 1.
pub fn draw_with(nodes: &[Value], extra: Value) -> Bitmap {
    render(vector(&of(nodes, extra)).as_ref(), 0, 1.0)
}

pub fn draw(nodes: &[Value]) -> Bitmap {
    draw_with(nodes, json!({}))
}

/// The marker before the binary data of a version 4 file.
pub const MARKER: &[u8] = b"\0VCBLOB\n";

fn crc32(data: &[u8]) -> u32 {
    let mut c = u32::MAX;
    // The reflected polynomial, bit by bit
    for byte in data {
        c ^= u32::from(*byte);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    // Inverted at the end
    !c
}

/// One gzip member of `data`.
pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    // Deflate stream, then the CRC and the length
    out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
    out.extend(crc32(data).to_le_bytes());
    out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    out
}

/// A PNG (8-bit RGBA, unfiltered) of `w` × `h` pixels coloured by `pixel`.
pub fn png(w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut raw = Vec::new();
    // Scanlines each start with filter byte 0
    for y in 0..h {
        raw.push(0);
        (0..w).for_each(|x| raw.extend(pixel(x, y)));
    }
    // Width, height, 8 bits, RGBA
    let mut header = [w.to_be_bytes(), h.to_be_bytes()].concat();
    header.extend([8, 6, 0, 0, 0]);
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    // Length, type, data, CRC over type and data
    let zipped = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    for (kind, data) in [(b"IHDR", header), (b"IDAT", zipped), (b"IEND", Vec::new())] {
        out.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        let body = [kind.as_slice(), &data].concat();
        out.extend(&body);
        out.extend(crc32(&body).to_be_bytes());
    }
    out
}

/// The standard base64 of bytes.
pub fn b64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    // Three bytes to four characters, the missing ones padded
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        // A short last chunk ends in "=" signs
        for i in 0..4 {
            let used = i <= chunk.len();
            out.push(if used { char::from(TABLE[(n >> (18 - 6 * i) & 63) as usize]) } else { '=' });
        }
    }
    out
}

/// The document read by the reader alone.
pub fn read(data: &[u8]) -> VDocument {
    read_vector_file(data, &limits()).unwrap()
}

/// The nodes of the first layer of a one-layer document.
pub fn nodes_of(nodes: &[Value]) -> Vec<VNode> {
    let found = read(&of(nodes, json!({})));
    // A one-layer document
    match &found.layers[0].kind {
        VKind::Layer { children, .. } => children.to_vec(),
        other => panic!("not a layer: {}", other.tag()),
    }
}
