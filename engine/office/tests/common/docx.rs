//! `.docx` fixtures built in memory, the handle they open into, and pixel probes (`$SRC` `test/fixtures/ooxml.ts`,
//! `test/helpers.ts`).

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use vd_contracts::{
    Bitmap, CancelToken, FontFile, OpenLimits, PageRenderRequest, RectPt, Warning, WordHandle, WordMode, WordView,
};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, ImageCache};
use vd_engine_office::word::docx::read_docx;
use vd_engine_office::word::handle::WordDeps;
use vd_engine_office::word::open_model;
use vd_formats::{LimitsProfile, limits_for};

pub const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
    xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A 1×1 bluish PNG.
pub const PNG: [u8; 70] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196,
    137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 218, 99, 100, 96, 248, 95, 15, 0, 2, 135, 1, 128, 235, 71, 186, 146, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// A stored ZIP; checksums are zero because nothing reads them.
pub fn zip(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let put = |out: &mut Vec<u8>, values: &[(usize, usize)]| {
        // Little-endian fields of the given width
        for &(value, width) in values {
            out.extend_from_slice(&value.to_le_bytes()[..width]);
        }
    };
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in parts {
        let offset = out.len();
        // Local header, name, data
        put(&mut out, &[(0x0403_4b50, 4), (20, 2), (0x800, 2), (0, 2), (0, 4), (0, 4)]);
        put(&mut out, &[(data.len(), 4), (data.len(), 4), (name.len(), 2), (0, 2)]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        // Its central directory entry
        put(&mut directory, &[(0x0201_4b50, 4), (20, 2), (20, 2), (0x800, 2), (0, 2), (0, 4), (0, 4)]);
        put(&mut directory, &[(data.len(), 4), (data.len(), 4), (name.len(), 2), (0, 4), (0, 4), (0, 4)]);
        put(&mut directory, &[(offset, 4)]);
        directory.extend_from_slice(name.as_bytes());
    }
    let (at, length) = (out.len(), directory.len());
    out.extend_from_slice(&directory);
    put(&mut out, &[(0x0605_4b50, 4), (0, 4), (parts.len(), 2), (parts.len(), 2), (length, 4), (at, 4), (0, 2)]);
    out
}

/// A relationships part; an entry marked external is a web address.
pub fn rels(items: &[(&str, &str, &str, bool)]) -> String {
    // One element per relationship, wrapped in the part
    let one = |&(id, kind, target, external): &(&str, &str, &str, bool)| {
        let mode = if external { " TargetMode=\"External\"" } else { "" };
        format!("<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{target}\"{mode}/>")
    };
    // Joined inside the root element
    let all: String = items.iter().map(one).collect();
    format!(
        "{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{all}</Relationships>"
    )
}

/// Parts and relationships of a test package.
#[derive(Default)]
pub struct Pack<'a> {
    pub body: String,
    /// Extra children of the last `sectPr`.
    pub sect: &'a str,
    /// Right margin in twips; 1440 unless set.
    pub right: Option<u32>,
    /// Parts added to the document; one with a standard name replaces it.
    pub parts: Vec<(&'a str, Vec<u8>)>,
    pub rels: Vec<(&'a str, &'a str, &'a str, bool)>,
}

impl Pack<'_> {
    /// The package bytes: US Letter, one-inch margins.
    pub fn bytes(&self) -> Vec<u8> {
        // The three parts every document has
        let Self { body, sect, .. } = self;
        let right = self.right.unwrap_or(1440);
        let document = format!(
            "{X}<w:document {NS}><w:body>{body}<w:sectPr>{sect}<w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar \
             w:top=\"1440\" w:right=\"{right}\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" \
             w:footer=\"720\"/></w:sectPr></w:body></w:document>"
        );
        // Joined into the archive
        let mut parts = vec![
            ("_rels/.rels", rels(&[("rId1", "officeDocument", "word/document.xml", false)]).into_bytes()),
            ("word/document.xml", document.into_bytes()),
            ("word/_rels/document.xml.rels", rels(&self.rels).into_bytes()),
        ];
        // A given part replaces a standard one of the same name
        parts.retain(|(name, _)| !self.parts.iter().any(|(own, _)| own == name));
        parts.extend(self.parts.iter().cloned());
        zip(&parts)
    }
}

/// The bundled font pack.
pub fn pack_fonts() -> Vec<FontFile> {
    // The same manifest the app ships
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let list: Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let file = |entry: &Value| {
        let name = entry["file"].as_str().unwrap().to_owned();
        let style = serde_json::from_value(entry["style"].clone()).unwrap();
        let bytes = std::fs::read(root.join(&name)).unwrap().into();
        FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
    };
    // Every face of the pack
    list["fonts"].as_array().unwrap().iter().map(file).collect()
}

/// A database of the whole pack.
pub fn fonts() -> Arc<FontDb> {
    let mut db = FontDb::new();
    db.add(&pack_fonts());
    Arc::new(db)
}

pub fn desktop() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

/// Opens package bytes over `fonts`.
pub fn open_with(bytes: Vec<u8>, fonts: Arc<FontDb>) -> Box<dyn WordHandle> {
    // The same steps the engine takes for a package
    let limits = desktop();
    let mut package = OpcPackage::open(bytes, limits).unwrap();
    let model = read_docx(&mut package, &limits).unwrap();
    let pictures = Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES)));
    let images = ImageCache::new(pictures, true);
    open_model(model, WordDeps { fonts, images, max_pages: limits.max_pages, encrypted: false })
}

pub fn open(bytes: Vec<u8>) -> Box<dyn WordHandle> {
    open_with(bytes, fonts())
}

/// A paragraph of text with optional paragraph and run properties.
pub fn para(text: &str, ppr: &str, rpr: &str) -> String {
    let ppr = if ppr.is_empty() { String::new() } else { format!("<w:pPr>{ppr}</w:pPr>") };
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    format!("<w:p>{ppr}<w:r>{rpr}<w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>")
}

/// A page rendered at `scale` pixels per point.
pub fn render(handle: &dyn WordHandle, page: u32, scale: f64) -> Bitmap {
    handle.render(&PageRenderRequest { page, scale }, &CancelToken::default()).unwrap()
}

/// RGB of the pixel holding (x, y).
pub fn pixel(b: &Bitmap, x: f64, y: f64) -> [u8; 3] {
    let at = (y.floor() as usize * b.width as usize + x.floor() as usize) * 4;
    [b.rgba[at], b.rgba[at + 1], b.rgba[at + 2]]
}

/// True when every channel is within `tolerance` of the colour.
pub fn near(found: [u8; 3], wanted: [u8; 3], tolerance: u8) -> bool {
    found.iter().zip(wanted).all(|(f, w)| f.abs_diff(w) < tolerance)
}

/// How many pixels of a box, in points, pass `test`.
pub fn count(b: &Bitmap, scale: f64, area: RectPt, test: impl Fn([u8; 3]) -> bool) -> usize {
    // Whole pixels of the box
    let span = |from: f64, size: f64| (from * scale).round() as usize..((from + size) * scale).round() as usize;
    let mut found = 0;
    // Every pixel of it is tested once
    for y in span(area.y, area.h) {
        for x in span(area.x, area.w) {
            found += usize::from(test(pixel(b, x as f64, y as f64)));
        }
    }
    found
}

pub const WHITE: [u8; 3] = [255, 255, 255];

/// The texts of a page's runs.
pub fn texts(handle: &dyn WordHandle, page: u32) -> Vec<String> {
    handle.text_runs(page).into_iter().map(|r| r.text).collect()
}

/// The box of the run with exactly this text.
pub fn run_of(handle: &dyn WordHandle, text: &str) -> RectPt {
    let runs = handle.text_runs(0);
    let found = runs.iter().find(|r| r.text == text);
    found.unwrap_or_else(|| panic!("no run {text:?} in {:?}", texts(handle, 0))).rect
}

/// A view in print mode unless stated.
pub fn view(mode: WordMode, markup: bool, field_codes: bool, dark: bool) -> WordView {
    let paper = if dark { vd_contracts::PaperTheme::Dark } else { vd_contracts::PaperTheme::Light };
    WordView { mode, markup, field_codes, paper, web_width_pt: None }
}

/// The warning codes as the app names them.
pub fn codes(warnings: &[Warning]) -> Vec<String> {
    warnings.iter().map(|w| serde_json::to_value(w.code).unwrap().as_str().unwrap().to_owned()).collect()
}
