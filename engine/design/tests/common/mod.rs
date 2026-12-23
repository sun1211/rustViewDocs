//! The writer of `FigCraft` documents the tests use, and the helpers to open and probe them.
// Ported: $SRC packages/engine-ts/test/fixtures/design.ts, test/helpers.ts
// Test code: a broken fixture should stop the test at once, and each test file uses its own part of this
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::{Arc, OnceLock};

use serde_json::{Map, Value, json};
use vd_contracts::{
    Bitmap, CancelToken, CivilDateTime, DesignHandle, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest,
    FontFile, OpenLimits, PageRenderRequest, Warning, WarningCode,
};
use vd_engine::RustEngine;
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
        let engine = RustEngine::new();
        engine.register_fonts(&fonts()).unwrap();
        engine
    })
}

/// The files of the bundled font pack.
pub fn fonts() -> Vec<FontFile> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let list: Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    // One manifest entry as the engine takes it
    let file = |entry: &Value| {
        let name = entry["file"].as_str().unwrap().to_owned();
        let style = serde_json::from_value(entry["style"].clone()).unwrap();
        let bytes = std::fs::read(root.join(&name)).unwrap().into();
        FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
    };
    // In the order of the manifest
    list["fonts"].as_array().unwrap().iter().map(file).collect()
}

/// Opens bytes through the engine.
pub fn open_with(name: &str, bytes: &[u8], limits: OpenLimits) -> Result<EngineDocument, EngineError> {
    let today = CivilDateTime { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    let request = EngineOpenRequest { name: name.to_owned(), bytes: Arc::from(bytes), password: None, limits, today };
    engine().open(request, &CancelToken::default())
}

/// The design handle of bytes, or the error.
pub fn try_design(bytes: &[u8], limits: OpenLimits) -> Result<Box<dyn DesignHandle>, EngineError> {
    // Every file here is a design
    match open_with("a.figcraft", bytes, limits)? {
        EngineDocument::Design(handle) => Ok(handle),
        _ => panic!("not a design document"),
    }
}

/// The design handle of bytes that must open.
pub fn design(bytes: &[u8]) -> Box<dyn DesignHandle> {
    try_design(bytes, limits()).unwrap()
}

/// The error of bytes that must be refused.
pub fn refused(bytes: &[u8], limits: OpenLimits) -> EngineError {
    // Opening is the failure under test
    match try_design(bytes, limits) {
        Ok(_) => panic!("opened"),
        Err(e) => e,
    }
}

/// The screen `page` at `scale`.
pub fn render(h: &dyn DesignHandle, page: u32, scale: f64) -> Bitmap {
    h.render(&PageRenderRequest { page, scale }, &CancelToken::default()).unwrap()
}

/// How many distinct things are reported under `code`.
pub fn count_of(h: &dyn DesignHandle, code: WarningCode) -> u32 {
    h.warnings().iter().find(|w: &&Warning| w.code == code).map_or(0, |w| w.count)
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

/// A node spec: its type, its properties and its children.
#[derive(Clone)]
pub struct Spec {
    pub node_type: String,
    pub props: Value,
    pub children: Vec<Spec>,
}

/// `base` with the members of `extra` added.
pub fn with(mut base: Value, extra: Value) -> Value {
    // Members of `extra` win
    if let (Value::Object(into), Value::Object(from)) = (&mut base, extra) {
        into.extend(from);
    }
    base
}

pub fn fig(node_type: &str, props: Value, children: &[Spec]) -> Spec {
    Spec { node_type: node_type.to_owned(), props, children: children.to_vec() }
}

/// A transform that moves a node to (x, y).
pub fn moved(x: f64, y: f64) -> Value {
    json!([1, 0, 0, 1, x, y])
}

/// A colour from 0..255 bytes.
pub fn rgba(r: u8, g: u8, b: u8, a: f64) -> Value {
    json!({ "r": f64::from(r) / 255.0, "g": f64::from(g) / 255.0, "b": f64::from(b) / 255.0, "a": a })
}

/// A solid paint.
pub fn solid(r: u8, g: u8, b: u8) -> Value {
    json!({ "type": "solid", "color": rgba(r, g, b, 1.0), "opacity": 1, "visible": true, "blend": "normal" })
}

/// A gradient paint over `stops` ([position, colour]).
pub fn gradient(kind: &str, stops: &[(f64, Value)], from: [f64; 2], to: [f64; 2], width: [f64; 2]) -> Value {
    let stops: Vec<Value> = stops.iter().map(|(p, c)| json!({ "position": p, "color": c })).collect();
    json!({ "type": "gradient", "kind": kind, "stops": stops, "from": from, "to": to, "width": width, "opacity": 1,
        "visible": true, "blend": "normal" })
}

/// A box node of a type with a position and size.
pub fn boxed(node_type: &str, [x, y, w, h]: [f64; 4], props: Value, children: &[Spec]) -> Spec {
    fig(node_type, with(json!({ "transform": moved(x, y), "width": w, "height": h }), props), children)
}

/// A rectangle with a fill.
pub fn rect(at: [f64; 4], fill: Value, props: Value) -> Spec {
    boxed("rectangle", at, with(json!({ "fills": [fill] }), props), &[])
}

/// A frame.
pub fn frame(at: [f64; 4], props: Value, children: &[Spec]) -> Spec {
    boxed("frame", at, props, children)
}

/// A text node with one style.
pub fn text_node(at: [f64; 4], characters: &str, size: f64, fill: Value, extra: Value, style: Value) -> Spec {
    // The style a new text has in the editor
    let base = json!({ "font_family": "Inter", "font_style": "Regular", "font_size": size,
        "line_height": { "unit": "percent", "value": 120 }, "letter_spacing": { "unit": "percent", "value": 0 },
        "decoration": "none", "case": "original" });
    let props = json!({ "characters": characters, "fills": [fill], "style": with(base, style) });
    boxed("text", at, with(props, extra), &[])
}

/// A stroke record.
pub fn stroke_of(weight: f64, align: &str, extra: Value) -> Value {
    let base = json!({ "weight": weight, "align": align, "cap_start": "none", "cap_end": "none", "join": "miter",
        "miter_limit": 4, "dashes": [] });
    with(base, extra)
}

/// A drop shadow effect.
pub fn drop_shadow(color: Value, dx: f64, dy: f64, radius: f64, extra: Value) -> Value {
    let base = json!({ "type": "dropShadow", "color": color, "offset": [dx, dy], "radius": radius, "spread": 0,
        "blend": "normal", "show_behind": false, "visible": true });
    with(base, extra)
}

/// A page spec: a name, a canvas colour and its top-level nodes.
pub fn page(name: &str, background: Value, children: &[Spec]) -> Spec {
    fig("page", json!({ "name": name, "background": background, "width": 0, "height": 0 }), children)
}

/// The usual dark canvas page.
pub fn canvas(children: &[Spec]) -> Spec {
    page("Page 1", rgba(30, 30, 30, 1.0), children)
}

/// Adds a node and its subtree to the table; returns its id.
fn add(nodes: &mut Map<String, Value>, next: &mut u64, spec: &Spec, parent: Option<u64>) -> u64 {
    let id = *next;
    *next += 1;
    let kids: Vec<u64> = spec.children.iter().map(|c| add(nodes, next, c, Some(id))).collect();
    // The defaults come first, so the spec's own members win
    let name = spec.props.get("name").and_then(Value::as_str).unwrap_or(&spec.node_type);
    let mut node = json!({ "id": id, "name": name, "type": spec.node_type, "transform": [1, 0, 0, 1, 0, 0],
        "width": 0, "height": 0 });
    // A node names its parent and its children
    if let Some(p) = parent {
        node["parent"] = json!(p);
    }
    if !kids.is_empty() {
        node["children"] = json!(kids);
    }
    nodes.insert(id.to_string(), with(node, spec.props.clone()));
    id
}

/// The `document.json` object of pages of node specs (ids are assigned in order; a page comes before its nodes).
pub fn fig_doc(pages: &[Spec]) -> Value {
    // Ids start at 1
    let mut nodes = Map::new();
    let mut next = 1;
    let ids: Vec<u64> = pages.iter().map(|p| add(&mut nodes, &mut next, p, None)).collect();
    json!({ "format": "figcraft", "version": 1, "name": "Test design", "pages": ids, "nodes": nodes })
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffff_u32;
    // The reversed polynomial, a bit at a time
    for byte in data {
        c ^= u32::from(*byte);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    // Inverted at the end
    !c
}

/// A ZIP of the members; `deflate` packs them.
pub fn zip(parts: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
    let put = |out: &mut Vec<u8>, values: &[(usize, usize)]| {
        // Little-endian fields of the given width
        for &(value, width) in values {
            out.extend_from_slice(&value.to_le_bytes()[..width]);
        }
    };
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in parts {
        let offset = out.len();
        let packed = if deflate { miniz_oxide::deflate::compress_to_vec(data, 9) } else { data.to_vec() };
        let (method, sum) = (if deflate { 8 } else { 0 }, crc32(data) as usize);
        // Local header, name, data
        put(&mut out, &[(0x0403_4b50, 4), (20, 2), (0x800, 2), (method, 2), (0, 4), (sum, 4)]);
        put(&mut out, &[(packed.len(), 4), (data.len(), 4), (name.len(), 2), (0, 2)]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        // Its central directory entry
        put(&mut directory, &[(0x0201_4b50, 4), (20, 2), (20, 2), (0x800, 2), (method, 2), (0, 4), (sum, 4)]);
        put(&mut directory, &[(packed.len(), 4), (data.len(), 4), (name.len(), 2), (0, 4), (0, 4), (0, 4)]);
        put(&mut directory, &[(offset, 4)]);
        directory.extend_from_slice(name.as_bytes());
    }
    let (at, length) = (out.len(), directory.len());
    out.extend_from_slice(&directory);
    put(&mut out, &[(0x0605_4b50, 4), (0, 4), (parts.len(), 2), (parts.len(), 2), (length, 4), (at, 4), (0, 2)]);
    out
}

/// A document as the `.figcraft` zip (`document.json` plus images).
pub fn archive(doc: &Value, images: &[(&str, &[u8])]) -> Vec<u8> {
    // The members the app writes
    let json = serde_json::to_vec(doc).unwrap();
    let names: Vec<String> = images.iter().map(|i| format!("images/{}", i.0)).collect();
    let mut parts: Vec<(&str, &[u8])> = vec![("document.json", &json), ("thumbnail.png", &[137, 80, 78, 71])];
    parts.extend(names.iter().zip(images).map(|(n, i)| (n.as_str(), i.1)));
    zip(&parts, true)
}

/// A document as bytes, zipped.
pub fn fig_bytes(doc: &Value) -> Vec<u8> {
    archive(doc, &[])
}

/// The bare JSON of a document.
pub fn bare(doc: &Value) -> Vec<u8> {
    serde_json::to_vec(doc).unwrap()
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

pub mod figma;
