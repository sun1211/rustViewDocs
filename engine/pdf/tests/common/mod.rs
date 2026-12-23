//! What the text, hostile and syntax tests share: the bundled fonts, a writer for small files and the files v1.0
//! recorded.
// Each test binary takes the helpers it needs
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use miniz_oxide::deflate::compress_to_vec_zlib;
use serde_json::Value;
use vd_contracts::{DocumentEngine, EngineError, FontFile, OpenLimits, PdfHandle};
use vd_engine::RustEngine;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_pdf::{PdfDeps, open_pdf_with};
use vd_formats::{LimitsProfile, limits_for};

/// The bundled font files.
fn font_files() -> Vec<FontFile> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let list: Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    // One entry of the manifest per face
    let file = |entry: &Value| {
        let name = entry["file"].as_str().unwrap().to_owned();
        let style = serde_json::from_value(entry["style"].clone()).unwrap();
        let bytes = std::fs::read(root.join(&name)).unwrap().into();
        FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
    };
    // Each face under its family and style
    list["fonts"].as_array().unwrap().iter().map(file).collect()
}

/// The bundled font pack, as the app registers it.
pub fn pack() -> Arc<FontDb> {
    let mut db = FontDb::new();
    db.add(&font_files());
    Arc::new(db)
}

/// The engine with the pack registered: it detects the format first, as the app does.
pub fn engine() -> RustEngine {
    let engine = RustEngine::new();
    engine.register_fonts(&font_files()).unwrap();
    engine
}

pub fn desktop() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

/// Opens with desktop limits and the font pack.
pub fn try_open(bytes: Vec<u8>) -> Result<Box<dyn PdfHandle>, EngineError> {
    let deps = PdfDeps { fonts: pack(), ..PdfDeps::default() };
    open_pdf_with(bytes.into(), None, &desktop(), deps)
}

pub fn open(bytes: Vec<u8>) -> Box<dyn PdfHandle> {
    try_open(bytes).unwrap()
}

pub fn unhex(v: &Value) -> Vec<u8> {
    let s = v.as_str().unwrap();
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// What v1.0 answered (`data/text.json`, written by `data/generate-text.ts`).
pub fn recorded() -> Value {
    serde_json::from_str(include_str!("../data/text.json")).unwrap()
}

/// A file of v1.0's `simplePdf` (`data/variants.json`, written by `data/generate-variants.ts`).
pub fn variant(name: &str) -> Vec<u8> {
    // The manifest lists every face
    let files: BTreeMap<String, Value> = serde_json::from_str(include_str!("../data/variants.json")).unwrap();
    unhex(&files[name])
}

/// A stream object: `dict` entries and `data`, with its /Length.
pub fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    // /Length is written from the data
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A Flate-compressed stream object.
pub fn flate(dict: &str, data: &[u8]) -> Vec<u8> {
    stream(&format!("{dict} /Filter /FlateDecode"), &compress_to_vec_zlib(data, 6))
}

pub fn text(body: &str) -> Vec<u8> {
    body.as_bytes().to_vec()
}

/// A PDF of the numbered objects with a classic cross-reference table; object 1 is the catalog.
pub fn pdf(objects: &BTreeMap<u32, Vec<u8>>) -> Vec<u8> {
    // Numbers not listed are free entries
    let size = objects.keys().max().unwrap() + 1;
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = format!("xref\n0 {size}\n0000000000 65535 f \n");
    let mut offsets = BTreeMap::new();
    for (num, body) in objects {
        offsets.insert(*num, out.len());
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    // The table follows the last object
    for num in 1..size {
        match offsets.get(&num) {
            Some(o) => table.push_str(&format!("{o:010} 00000 n \n")),
            None => table.push_str("0000000000 00000 f \n"),
        }
    }
    // startxref names the table
    let at = out.len();
    table.push_str(&format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n"));
    out.extend_from_slice(table.as_bytes());
    out
}

/// Pages (object 10 + i, content 100 + i) showing `texts` in Helvetica (object 5). `root` adds catalog entries,
/// `entry` page entries and `extra` objects.
pub fn pages(texts: &[&str], extra: &[(u32, &str)], root: &str, entry: impl Fn(usize) -> String) -> Vec<u8> {
    // One kid per text, in order
    let kids: Vec<String> = (0..texts.len()).map(|i| format!("{} 0 R", 10 + i)).collect();
    let tree = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), texts.len());
    let mut objects = BTreeMap::new();
    objects.insert(1, text(&format!("<< /Type /Catalog /Pages 2 0 R {root} >>")));
    objects.insert(2, text(&tree));
    objects.insert(5, text("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"));
    // The caller's objects join the fixed ones
    objects.extend(extra.iter().map(|&(n, body)| (n, text(body))));
    // One page and one content stream per text
    for (i, content) in (0u32..).zip(texts) {
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents {} 0 R /Resources << /Font << /F1 5 0 R >> >> {} >>",
            100 + i,
            entry(i as usize)
        );
        objects.insert(10 + i, text(&page));
        objects.insert(100 + i, flate("", content.as_bytes()));
    }
    pdf(&objects)
}

/// A text line at (x, y) in Helvetica of `size`.
pub fn line(x: f64, y: f64, s: &str) -> String {
    format!("BT /F1 20 Tf {x} {y} Td ({s}) Tj ET\n")
}

/// One 200 × 200 page with `content`, `resources`, extra objects (from 6) and page entries.
pub fn page_with(content: &[u8], resources: &str, extra: Vec<(u32, Vec<u8>)>, entries: &str) -> Vec<u8> {
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << {resources} >> {entries} >>"
    );
    // The catalog, a one-page tree and the content
    let mut objects = BTreeMap::new();
    objects.insert(1, text("<< /Type /Catalog /Pages 2 0 R >>"));
    objects.insert(2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"));
    objects.insert(3, text(&page));
    objects.insert(4, stream("", content));
    // A caller's object takes the place of the default with its number
    objects.extend(extra);
    pdf(&objects)
}
