//! Loading a font dictionary into glyphs and outlines: the second half of `font.ts`.
// Ported: $SRC packages/engine-ts/src/pdf/font/font.ts
// Engine: hayro-interpret font/{mod,cid,true_type,type1,type3,standard_font,blob}.rs

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use vd_contracts::{EngineError, WarningCode};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::fonts::truetype::{Font, Outline, Point};
use vd_engine_base::js;

use super::cff::{CffFont, parse_cff};
use super::cmap::{CMap, identity_cmap, parse_cmap, predefined_cmap};
use super::encodings::{
    Encoding, base_encoding_by_name, dingbats_unicode, empty_encoding, glyph_name_to_unicode, standard_encoding,
    symbol_unicode,
};
use super::type1::{Type1Font, parse_type1};
use crate::document::PdfDocument;
use crate::filters::decode_stream;
use crate::geometry::{Matrix, PdfPath};
use crate::objects::{PdfDict, PdfObj, PdfStream, entry};

/// Largest embedded font program accepted.
const MAX_FONT_BYTES: usize = 64 * 1024 * 1024;
/// Largest ToUnicode stream, encoding CMap stream and `CIDToGIDMap` accepted.
const MAX_TO_UNICODE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CMAP_BYTES: usize = 8 * 1024 * 1024;
const MAX_CID_MAP_BYTES: usize = 4 * 1024 * 1024;
/// Entries of `/W` and `/W2`.
const MAX_WIDTHS: usize = 200_000;
const MAX_VERTICAL_WIDTHS: usize = 100_000;
/// Widths written by all entries of `/W` or `/W2` together; `$SRC` has no such limit and repeats ranges forever.
const MAX_WIDTH_WRITES: usize = 1 << 20;
/// Path verbs one font keeps cached; glyphs past it are built again when asked for.
const MAX_CACHED_VERBS: usize = 4_000_000;

/// Vertical writing: the position vector and vertical advance, in 1/1000.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VerticalMetrics {
    pub vx: f64,
    pub vy: f64,
    pub w1: f64,
}

/// One glyph of a shown string.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfGlyph {
    /// The character code (simple fonts: the byte; composite: the code of the CMap's codespace).
    pub code: u32,
    /// Advance in 1/1000 of the text-space unit (Type 3 widths are scaled by the font matrix).
    pub width: f64,
    /// Text for extraction, empty when unknown.
    pub unicode: Arc<str>,
    /// The single-byte code 32, the only one word spacing applies to.
    pub is_space: bool,
    /// Glyph key used by `outline` (CID for composite fonts, the code otherwise).
    pub key: i64,
    pub vertical: Option<VerticalMetrics>,
}

/// What the interpreter needs from a Type 3 font.
pub struct Type3Info {
    pub matrix: Matrix,
    pub resources: Option<Arc<PdfDict>>,
    names: Box<Encoding>,
    procs: Option<Arc<PdfDict>>,
}

impl Type3Info {
    /// The glyph procedure stream for a code, if the font defines one.
    ///
    /// # Errors
    /// A typed error from loading the object.
    pub fn proc(&self, doc: &PdfDocument, code: u32) -> Result<Option<Arc<PdfStream>>, EngineError> {
        let name = self.names.get(code as usize).and_then(Option::as_deref);
        let Some((name, procs)) = name.zip(self.procs.as_deref()) else { return Ok(None) };
        // Anything but a stream is no procedure
        Ok(match doc.resolve(entry(procs, name))? {
            PdfObj::Stream(s) => Some(s),
            _ => None,
        })
    }
}

/// Converts a `TrueType` outline (quadratic contours with on/off points) into a path in em units, slanted by `shear`.
#[must_use]
pub fn outline_to_path(outline: &Outline, units_per_em: u16, shear: f64) -> Option<PdfPath> {
    let k = 1.0 / f64::from(units_per_em);
    let mut path = PdfPath::default();
    // Font units become em fractions
    let place = |x: f64, y: f64| ((x + shear * y) * k, y * k);
    // A contour of one point draws nothing
    for contour in outline.iter().filter(|c| c.len() >= 2) {
        add_contour(&mut path, contour, &place);
    }
    Some(path).filter(|p| !p.is_empty())
}

/// One contour: it starts at an on-curve point, or at the midpoint of the first and last off-curve ones.
fn add_contour(path: &mut PdfPath, c: &[Point], place: &impl Fn(f64, f64) -> (f64, f64)) {
    let on = c.iter().position(|p| p.on);
    // Pick where the contour starts
    let start = match on.and_then(|i| c.get(i)) {
        Some(p) => (p.x, p.y),
        None => c.first().zip(c.last()).map_or((0.0, 0.0), |(a, b)| ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)),
    };
    let (x, y) = place(start.0, start.1);
    path.move_to(x, y);
    let mut current = start;
    // A quadratic segment as a cubic: controls two thirds of the way to the quadratic control point
    let quad = |path: &mut PdfPath, current: &mut (f64, f64), (qx, qy): (f64, f64), (ex, ey): (f64, f64)| {
        let (cx, cy) = *current;
        let (x1, y1) = place(cx + (2.0 / 3.0) * (qx - cx), cy + (2.0 / 3.0) * (qy - cy));
        let (x2, y2) = place(ex + (2.0 / 3.0) * (qx - ex), ey + (2.0 / 3.0) * (qy - ey));
        let (x3, y3) = place(ex, ey);
        path.curve_to(x1, y1, x2, y2, x3, y3);
        *current = (ex, ey);
    };
    // Walk the other points once, from the one after the start
    let (skip, count) = on.map_or((0, c.len()), |i| (i.saturating_add(1), c.len().saturating_sub(1)));
    // An off-curve point waits for the next point to become a quadratic segment
    let mut pending: Option<(f64, f64)> = None;
    for p in c.iter().cycle().skip(skip).take(count) {
        if p.on {
            if let Some(q) = pending.take() {
                quad(path, &mut current, q, (p.x, p.y));
            } else {
                let (x, y) = place(p.x, p.y);
                path.line_to(x, y);
                current = (p.x, p.y);
            }
        } else {
            // Two off-curve points in a row imply an on-curve point midway
            if let Some(q) = pending {
                quad(path, &mut current, q, ((q.0 + p.x) / 2.0, (q.1 + p.y) / 2.0));
            }
            pending = Some((p.x, p.y));
        }
    }
    if let Some(q) = pending {
        quad(path, &mut current, q, start);
    }
    path.close();
}

/// Outlines by glyph key, up to a total size.
#[derive(Default)]
struct PathCache {
    map: HashMap<i64, Option<Arc<PdfPath>>>,
    verbs: usize,
}

impl PathCache {
    fn get(&mut self, key: i64, make: impl FnOnce() -> Option<PdfPath>) -> Option<Arc<PdfPath>> {
        // Blank glyphs are remembered too
        if let Some(hit) = self.map.get(&key) {
            return hit.clone();
        }
        let path = make().map(Arc::new);
        // A hostile font could fill memory with large glyphs: past the budget nothing is kept
        let size = path.as_ref().map_or(0, |p| p.verbs().len());
        if self.verbs.saturating_add(size) <= MAX_CACHED_VERBS {
            self.verbs = self.verbs.saturating_add(size);
            self.map.insert(key, path.clone());
        }
        path
    }
}

/// An embedded font program of any supported kind.
enum Program {
    TrueType(Box<Font>),
    Cff(Box<CffFont>),
    Type1(Box<Type1Font>),
}

/// The kind of font program, by its first bytes.
#[derive(Clone, Copy)]
enum Kind {
    Cff,
    Sfnt,
    Type1,
}

fn sniff(b: &[u8]) -> Option<Kind> {
    // CFF header, sfnt version tags, or PostScript / PFB for Type 1
    match b.first_chunk::<4>()? {
        [1, 0, size, _] if *size >= 4 => Some(Kind::Cff),
        [0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf" => Some(Kind::Sfnt),
        [0x80, ..] | [b'%', b'!', ..] => Some(Kind::Type1),
        _ => None,
    }
}

/// The bytes of an sfnt table.
fn sfnt_table<'a>(b: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    // A header too short for the directory has no tables
    let count = usize::from(u16::from_be_bytes(*b.get(4..)?.first_chunk()?));
    if b.len() < 12 {
        return None;
    }
    // 16 bytes per table after the 12-byte header; the walk is capped
    for record in b.get(12..)?.as_chunks::<16>().0.iter().take(count.min(200)) {
        let [t0, t1, t2, t3, _, _, _, _, o0, o1, o2, o3, l0, l1, l2, l3] = *record;
        if [t0, t1, t2, t3] == *tag {
            let offset = u32::from_be_bytes([o0, o1, o2, o3]) as usize;
            let len = u32::from_be_bytes([l0, l1, l2, l3]) as usize;
            return b.get(offset..offset.saturating_add(len));
        }
    }
    None
}

/// Parses one program; `None` for a damaged one.
fn parse_program(kind: Kind, bytes: Vec<u8>) -> Option<Program> {
    // A parse error drops the program
    match kind {
        Kind::Cff => parse_cff(&bytes).ok().map(|f| Program::Cff(Box::new(f))),
        Kind::Type1 => parse_type1(&bytes).ok().map(|f| Program::Type1(Box::new(f))),
        // OpenType with a CFF table has no glyf outlines: the CFF program is used
        Kind::Sfnt => match sfnt_table(&bytes, b"CFF ") {
            Some(table) => parse_cff(table).ok().map(|f| Program::Cff(Box::new(f))),
            None => Font::parse(bytes.into(), true).ok().map(|f| Program::TrueType(Box::new(f))),
        },
    }
}

/// The decoded bytes of a stream, at most `max`; empty when the chain ends in an image codec.
fn stream_bytes(doc: &PdfDocument, stream: &PdfStream, max: usize) -> Result<Vec<u8>, EngineError> {
    let max = max.min(doc.limits().max_stream_bytes);
    let decoded = decode_stream(stream, &|o| doc.resolve(o), max)?;
    Ok(if decoded.image.is_some() { Vec::new() } else { decoded.data })
}

/// Reads the embedded program named by the font descriptor.
fn load_program(doc: &PdfDocument, descriptor: Option<&PdfDict>) -> Result<Option<Program>, EngineError> {
    let Some(descriptor) = descriptor else { return Ok(None) };
    // The key names the kind of program; the first one that reads is used
    for key in ["FontFile", "FontFile2", "FontFile3"] {
        let PdfObj::Stream(s) = doc.resolve(entry(descriptor, key))? else { continue };
        let Ok(bytes) = stream_bytes(doc, &s, MAX_FONT_BYTES) else { continue };
        let Some(kind) = sniff(&bytes) else { continue };
        match parse_program(kind, bytes) {
            Some(program) => return Ok(Some(program)),
            // A damaged program is dropped: the font is drawn with a substitute
            None => doc.warn(WarningCode::FontNotLoaded),
        }
    }
    Ok(None)
}

/// A number of a dictionary that may be absent.
fn number_in(doc: &PdfDocument, d: Option<&PdfDict>, key: &str) -> Result<Option<f64>, EngineError> {
    d.map_or(Ok(None), |d| doc.num(d, key))
}

/// The family, weight and style that stand in for a font that is not embedded.
struct Substitution {
    family: &'static str,
    is_bold: bool,
    is_italic: bool,
}

/// JavaScript's `\s` among the one-byte characters of a name.
fn is_blank(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}')
}

/// The name without white space, commas, underscores and dashes, in lower case.
fn plain_name(name: &str) -> String {
    name.chars().filter(|&c| !(is_blank(c) || matches!(c, ',' | '_' | '-'))).collect::<String>().to_lowercase()
}

/// Chooses the substitute from the base font name and the descriptor.
fn substitute_face(
    doc: &PdfDocument,
    name: &str,
    flags: i32,
    descriptor: Option<&PdfDict>,
) -> Result<Substitution, EngineError> {
    // All tests are on the name without separators
    let n = plain_name(name);
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    // Style words in the name, then the descriptor flags and weight
    let weight = number_in(doc, descriptor, "FontWeight")?.unwrap_or(400.0);
    let is_bold = has(&["bold", "black", "heavy", "demi"]) || flags & 0x40000 != 0 || weight >= 600.0;
    let is_italic = has(&["italic", "oblique", "ital", "slanted"])
        || flags & 0x40 != 0
        || number_in(doc, descriptor, "ItalicAngle")?.unwrap_or(0.0) != 0.0;
    // Monospace, serif and sans classes pick the metric-compatible pack face
    let is_mono = has(&["courier", "mono", "consolas", "typewriter", "lucidaconsole"]) || flags & 1 != 0;
    let serif_words =
        ["times", "serif", "georgia", "garamond", "palatino", "cambria", "bookantiqua", "century", "minion", "roman"];
    let is_serif = has(&serif_words) && !n.contains("sans");
    let family = if is_mono {
        "Liberation Mono"
    } else if is_serif || (flags & 2 != 0 && !has(&["arial", "helvetica", "sans"])) {
        "Liberation Serif"
    } else {
        "Liberation Sans"
    };
    Ok(Substitution { family, is_bold, is_italic })
}

/// A glyph borrowed from the pack: its outline in em units and its advance in 1/1000.
struct Borrowed {
    path: Option<PdfPath>,
    advance: f64,
}

/// The pack's glyph for a character.
fn substitute_glyph(fonts: &FontDb, face: &Substitution, cp: u32) -> Option<Borrowed> {
    let resolved = fonts.resolve(face.family, face.is_bold, face.is_italic)?;
    let mut font = resolved.font;
    let mut glyph = font.glyph_id(cp);
    // A character the face lacks may exist in another pack face (symbols, math)
    if glyph == 0
        && let Some(other) = fonts.glyph_fallback(cp, &font, face.is_bold, face.is_italic)
    {
        (font, glyph) = (other.font, other.glyph);
    }
    if glyph == 0 && cp != 0x20 && cp != 0xa0 {
        return None;
    }
    // A face without an italic style is slanted by about 11 degrees
    let shear = if resolved.synthetic_italic { 0.2 } else { 0.0 };
    let path = font.outline(glyph).and_then(|o| outline_to_path(&o, font.units_per_em, shear));
    Some(Borrowed { path, advance: f64::from(font.advance(glyph)) / f64::from(font.units_per_em) * 1000.0 })
}

/// A borrowed glyph stretched so its advance matches the PDF's width (bounded: a wild ratio means a wrong font).
fn stretched(borrowed: Borrowed, width: f64) -> Option<PdfPath> {
    let path = borrowed.path?;
    let k = if borrowed.advance > 0.0 && width > 0.0 { (width / borrowed.advance).clamp(0.5, 2.0) } else { 1.0 };
    Some(if k == 1.0 { path } else { path.transform(&[k, 0.0, 0.0, 1.0, 0.0, 0.0]) })
}

/// `/FirstChar`, `/Widths` and `/MissingWidth` of a simple font.
struct SimpleWidths {
    first: f64,
    widths: Option<Vec<PdfObj>>,
    missing: Option<f64>,
}

impl SimpleWidths {
    fn read(doc: &PdfDocument, d: &PdfDict, descriptor: Option<&PdfDict>) -> Result<Self, EngineError> {
        // The array is resolved one level, so referenced numbers work
        Ok(Self {
            first: doc.num(d, "FirstChar")?.unwrap_or(0.0),
            widths: doc.array(d, "Widths")?,
            missing: number_in(doc, descriptor, "MissingWidth")?,
        })
    }

    /// `None` when the font has no `/Widths` at all.
    fn width(&self, code: u32) -> Option<f64> {
        let widths = self.widths.as_ref()?;
        let index = f64::from(code) - self.first;
        let found = (index >= 0.0 && index.fract() == 0.0).then(|| widths.get(index as usize)).flatten();
        // Codes outside the table use the missing width
        Some(found.and_then(PdfObj::number).or(self.missing).unwrap_or(0.0))
    }
}

/// The encoding of a simple font: the base, then `/Differences`. The flag says the file stated an encoding.
fn build_encoding(
    doc: &PdfDocument,
    d: &PdfDict,
    builtin: Option<Encoding>,
    is_symbolic: bool,
) -> Result<(Encoding, bool), EngineError> {
    // The flag records that the file stated a base or differences
    let mut base = None;
    let mut explicit = false;
    let mut differences = None;
    // /Encoding is a name, or a dictionary with /BaseEncoding and /Differences
    match doc.resolve(entry(d, "Encoding"))? {
        PdfObj::Name(name) => {
            base = base_encoding_by_name(&name);
            explicit = base.is_some();
        }
        PdfObj::Dict(enc) => {
            if let Some(name) = doc.name(&enc, "BaseEncoding")? {
                base = base_encoding_by_name(&name);
                explicit = base.is_some();
            }
            differences = doc.array(&enc, "Differences")?;
            explicit |= differences.is_some();
        }
        _ => {}
    }
    // Without a base: the font's own, else Standard (symbolic fonts stay empty so cmap lookups decide)
    let mut names =
        base.or(builtin).unwrap_or_else(|| if is_symbolic { empty_encoding() } else { standard_encoding() });
    // Differences start at code 0 until a number says otherwise
    let mut code = 0_i64;
    // A number sets the next code; each name after it takes that code and advances
    for e in differences.iter().flatten() {
        match e {
            PdfObj::Num(n) => code = *n as i64,
            PdfObj::Name(name) => {
                if let Some(slot) = usize::try_from(code).ok().and_then(|c| names.get_mut(c)) {
                    *slot = Some(name.to_string().into());
                    code = code.saturating_add(1);
                }
            }
            _ => {}
        }
    }
    Ok((names, explicit))
}

/// The `ToUnicode` `CMap` of a font dictionary; a damaged one is ignored.
fn to_unicode(doc: &PdfDocument, d: &PdfDict) -> Result<Option<CMap>, EngineError> {
    let PdfObj::Stream(s) = doc.resolve(entry(d, "ToUnicode"))? else { return Ok(None) };
    Ok(stream_bytes(doc, &s, MAX_TO_UNICODE_BYTES).and_then(|bytes| parse_cmap(&bytes)).ok())
}

/// A simple font: one byte per glyph. What is asked per code is worked out once.
struct Simple {
    fonts: Arc<FontDb>,
    program: Option<Program>,
    widths: SimpleWidths,
    to_unicode: Option<CMap>,
    face: Substitution,
    names: Encoding,
    explicit: bool,
    is_symbolic: bool,
    is_symbol_font: bool,
    is_dingbats: bool,
    glyphs: [OnceCell<(f64, Arc<str>)>; 256],
}

impl Simple {
    fn name(&self, code: u8) -> Option<&str> {
        self.names.get(usize::from(code)).and_then(Option::as_deref)
    }

    /// The text a code stands for: `ToUnicode`, then the glyph name, then the symbol fonts' own tables.
    fn unicode(&self, code: u8) -> String {
        // ToUnicode is the file's own statement of what each code means
        if let Some(text) = self.to_unicode.as_ref().and_then(|m| m.unicode(u32::from(code))) {
            return text;
        }
        if let Some(text) = self.name(code).filter(|n| !n.is_empty()).and_then(glyph_name_to_unicode) {
            return text;
        }
        // Symbol and ZapfDingbats have built-in encodings that glyph names cannot express
        let symbol = self.is_symbol_font.then(|| symbol_unicode(u32::from(code))).flatten();
        let symbol = symbol.or_else(|| self.is_dingbats.then(|| dingbats_unicode(u32::from(code))).flatten());
        if let Some(c) = symbol {
            return c.to_string();
        }
        // With no encoding information at all, printable ASCII codes stand for themselves
        let is_plain = !self.explicit && (32..127).contains(&code);
        if is_plain { char::from(code).to_string() } else { String::new() }
    }

    /// The pack's glyph for a code of a font that is not embedded.
    fn borrowed(&self, code: u8) -> Option<Borrowed> {
        let cp = u32::from(self.unicode(code).chars().next()?);
        substitute_glyph(&self.fonts, &self.face, cp)
    }

    /// The glyph in an embedded `TrueType` program (ISO 32000-2 §9.6.5.4).
    fn true_type_glyph(&self, font: &Font, code: u8) -> u16 {
        // Which cmap answers depends on the symbolic flag and the encoding
        let code_point = u32::from(code);
        let mut glyph = 0;
        // Non-symbolic fonts, or ones with an explicit encoding, go through glyph names and the Unicode cmap
        if !self.is_symbolic || self.explicit {
            let text = self.name(code).filter(|n| !n.is_empty()).and_then(glyph_name_to_unicode);
            if let Some(c) = text.as_deref().and_then(|t| t.chars().next()) {
                let cp = u32::from(c);
                glyph = [(3, 1), (0, 3), (3, 10)]
                    .into_iter()
                    .map(|(p, e)| font.cmap_lookup(p, e, cp))
                    .find(|&g| g != 0)
                    .unwrap_or(0);
            }
            if glyph == 0 {
                glyph = font.cmap_lookup(1, 0, code_point);
            }
        }
        if glyph != 0 {
            return glyph;
        }
        // Symbolic: the (3,0) table with the usual private-use offsets, then (1,0)
        let symbol = [0, 0xf000, 0xf100, 0xf200_u32]
            .into_iter()
            .map(|offset| font.cmap_lookup(3, 0, code_point.saturating_add(offset)))
            .find(|&g| g != 0);
        glyph = symbol.unwrap_or_else(|| font.cmap_lookup(1, 0, code_point));
        // With none of those tables the code is the glyph id
        let has_table = [(3, 0), (1, 0), (3, 1)].into_iter().any(|(p, e)| font.has_cmap(p, e));
        if glyph == 0 && !has_table && u16::from(code) < font.num_glyphs {
            glyph = u16::from(code);
        }
        glyph
    }

    /// The outline of a code in the embedded program.
    fn embedded_path(&self, program: &Program, code: u8) -> Option<PdfPath> {
        // The program kind decides how a code finds its outline
        match program {
            Program::TrueType(font) => {
                let outline = font.outline(self.true_type_glyph(font, code))?;
                outline_to_path(&outline, font.units_per_em, 0.0)
            }
            Program::Cff(font) => {
                // By name through the charset; else the font's own encoding
                let gid = self
                    .name(code)
                    .and_then(|n| font.gid_by_name(n))
                    .or_else(|| font.is_cid().then(|| font.gid_by_cid(i64::from(code))).flatten())
                    .unwrap_or_else(|| font.encoding_gid(u32::from(code)));
                Some(font.outline(gid)?.transform(&font.font_matrix()))
            }
            // Type 1 finds glyphs by name, from /Encoding or its own
            Program::Type1(font) => {
                let own = || font.encoding().get(usize::from(code)).and_then(Option::as_deref);
                let name = self.name(code).or_else(own).filter(|n| !n.is_empty())?;
                Some(font.outline(name)?.transform(&font.font_matrix()))
            }
        }
    }

    /// `/Widths`, else the program's own advance, else the substitute's.
    fn width(&self, code: u8) -> f64 {
        // /Widths is what the document was laid out with
        if let Some(width) = self.widths.width(u32::from(code)) {
            return width;
        }
        // Program advances are in font units; bring them to 1/1000
        match &self.program {
            Some(Program::TrueType(font)) => {
                let advance = font.advance(self.true_type_glyph(font, code));
                f64::from(advance) / f64::from(font.units_per_em) * 1000.0
            }
            Some(Program::Cff(font)) => {
                let gid = match self.name(code) {
                    Some(name) => font.gid_by_name(name),
                    None => Some(font.encoding_gid(u32::from(code))),
                };
                let [scale, ..] = font.font_matrix();
                gid.and_then(|g| font.width(g)).map_or(0.0, |w| w * scale * 1000.0)
            }
            Some(Program::Type1(font)) => {
                let own = || font.encoding().get(usize::from(code)).and_then(Option::as_deref);
                let name = self.name(code).or_else(own).filter(|n| !n.is_empty());
                let [scale, ..] = font.font_matrix();
                name.and_then(|n| font.width(n)).map_or(0.0, |w| w * scale * 1000.0)
            }
            // With nothing else, the pack's glyph; 500 when it has none
            None => self.borrowed(code).map_or(500.0, |b| b.advance),
        }
    }

    fn glyph(&self, code: u8) -> PdfGlyph {
        let known = self.glyphs.get(usize::from(code)).map(|cell| {
            // Width and text are the same every time a code appears
            cell.get_or_init(|| (self.width(code), self.unicode(code).into())).clone()
        });
        let (width, unicode) = known.unwrap_or_else(|| (0.0, "".into()));
        PdfGlyph { code: u32::from(code), key: i64::from(code), width, unicode, is_space: code == 32, vertical: None }
    }

    fn outline(&self, glyph: &PdfGlyph) -> Option<PdfPath> {
        // Embedded program first, else a stretched pack glyph
        let code = u8::try_from(glyph.code).ok()?;
        match &self.program {
            Some(program) => self.embedded_path(program, code),
            None => stretched(self.borrowed(code)?, glyph.width),
        }
    }
}

/// A Type 3 font's metrics; its glyphs are content streams the interpreter runs.
struct Procedures {
    widths: SimpleWidths,
    to_unicode: Option<CMap>,
}

/// A Type 0 font with its CID-keyed descendant.
struct Composite {
    fonts: Arc<FontDb>,
    program: Option<Program>,
    to_unicode: Option<CMap>,
    cmap: CMap,
    default_width: f64,
    widths: HashMap<u64, f64>,
    default_vertical: [f64; 2],
    vertical: HashMap<u64, [f64; 3]>,
    cid_map: Option<Vec<u8>>,
    face: Substitution,
    /// Glyph to character, from a `TrueType` program's own cmap.
    reverse: OnceCell<HashMap<u16, u32>>,
}

/// The key of a CID or of a number in `/W`: equal numbers give equal keys.
fn width_key(n: f64) -> u64 {
    // Adding zero turns -0 into 0
    (n + 0.0).to_bits()
}

impl Composite {
    /// The glyph of a CID in the embedded program.
    fn glyph_of(&self, cid: i64) -> i64 {
        // CFF programs map CIDs through their charset; CIDToGIDMap is for TrueType
        if let Some(Program::Cff(font)) = &self.program {
            return font.gid_by_cid(cid).unwrap_or(0);
        }
        let Some(map) = &self.cid_map else { return cid };
        let pair = usize::try_from(cid).ok().and_then(|c| map.get(c.checked_mul(2)?..)?.first_chunk::<2>());
        pair.map_or(0, |&p| i64::from(u16::from_be_bytes(p)))
    }

    /// Without `ToUnicode`, a `TrueType` program's Unicode cmap is read backwards.
    fn reverse_unicode(&self, gid: i64) -> Option<char> {
        let Some(Program::TrueType(font)) = &self.program else { return None };
        let map = self.reverse.get_or_init(|| {
            let mut map = HashMap::new();
            // The Basic Multilingual Plane once; the first character of each glyph wins
            for cp in 0x20..0xfffe_u32 {
                if map.len() >= usize::from(font.num_glyphs) {
                    break;
                }
                // The chosen cmap first, then the (3,1) table
                let found = Some(font.glyph_id(cp)).filter(|&g| g != 0);
                let glyph = found.unwrap_or_else(|| font.cmap_lookup(3, 1, cp));
                if glyph != 0 {
                    map.entry(glyph).or_insert(cp);
                }
            }
            map
        });
        // A glyph the cmap does not reach has no known character
        char::from_u32(*map.get(&u16::try_from(gid).ok()?)?)
    }

    /// The `CMap` splits the string into codes and maps each to a CID; widths come from `/W` by CID.
    fn decode(&self, bytes: &[u8]) -> Vec<PdfGlyph> {
        // One glyph per code
        let mut out = Vec::new();
        let mut i = 0_usize;
        while i < bytes.len() {
            let (code, len) = self.cmap.next(bytes, i);
            i = i.saturating_add(len.max(1));
            let cid = self.cmap.cid(code, len);
            let width = self.widths.get(&width_key(cid as f64)).copied().unwrap_or(self.default_width);
            let mapped = self.to_unicode.as_ref().and_then(|m| m.unicode(code));
            let unicode = mapped.unwrap_or_else(|| {
                let found = self.program.as_ref().and_then(|_| self.reverse_unicode(self.glyph_of(cid)));
                found.map(String::from).unwrap_or_default()
            });
            // Vertical writing: the CID's own metrics, else half the width and /DW2
            let vertical = self.cmap.vertical.then(|| {
                let [vy, w1] = self.default_vertical;
                let own = self.vertical.get(&width_key(cid as f64));
                own.map_or(VerticalMetrics { vx: width / 2.0, vy, w1 }, |&[w1, vx, vy]| VerticalMetrics { vx, vy, w1 })
            });
            // Only a one-byte 32 takes word spacing
            let is_space = len == 1 && code == 32;
            out.push(PdfGlyph { code, key: cid, width, unicode: unicode.into(), is_space, vertical });
        }
        out
    }

    fn outline(&self, glyph: &PdfGlyph) -> Option<PdfPath> {
        // Embedded programs draw by CID through their glyph ids
        match &self.program {
            Some(Program::TrueType(font)) => {
                let gid = u16::try_from(self.glyph_of(glyph.key)).ok()?;
                outline_to_path(font.outline(gid)?.as_ref(), font.units_per_em, 0.0)
            }
            Some(Program::Cff(font)) => Some(font.outline(self.glyph_of(glyph.key))?.transform(&font.font_matrix())),
            // A Type 1 program or none: the text is drawn from the pack (CJK has no bundled face and stays blank)
            _ => {
                let cp = u32::from(glyph.unicode.chars().next()?);
                stretched(substitute_glyph(&self.fonts, &self.face, cp)?, glyph.width)
            }
        }
    }
}

/// The `/W` array: `c [w …]` and `c1 c2 w`.
fn read_widths(doc: &PdfDocument, array: &[PdfObj]) -> Result<HashMap<u64, f64>, EngineError> {
    let mut out = HashMap::new();
    // The budget counts every width written
    let mut budget = MAX_WIDTH_WRITES;
    let mut i = 0_usize;
    while i < array.len() && out.len() < MAX_WIDTHS && budget > 0 {
        let at = |k: usize| array.get(i.saturating_add(k));
        let Some(first) = at(0).and_then(PdfObj::number) else {
            i = i.saturating_add(1);
            continue;
        };
        // An array lists widths; two numbers and a width give a range
        if let Some(list) = at(1).and_then(PdfObj::as_array) {
            // One width per CID from the first
            for (k, w) in list.iter().enumerate().take(budget) {
                if let Some(v) = doc.resolve(w)?.number() {
                    out.insert(width_key(first + k as f64), v);
                }
            }
            budget = budget.saturating_sub(list.len());
            i = i.saturating_add(2);
        } else {
            let (last, width) = (at(1).and_then(PdfObj::number), at(2).and_then(PdfObj::number));
            if let Some((last, width)) = last.zip(width) {
                // A range is at most 70,000 long
                let mut cid = first;
                while cid <= last && cid - first < 70_000.0 && budget > 0 {
                    out.insert(width_key(cid), width);
                    cid += 1.0;
                    budget = budget.saturating_sub(1);
                }
            }
            i = i.saturating_add(3);
        }
    }
    Ok(out)
}

/// The `/W2` array: `c [w1 vx vy …]` and `c1 c2 w1 vx vy`. `$SRC` swaps vx and vy (README §4, L2).
fn read_vertical(array: &[PdfObj]) -> HashMap<u64, [f64; 3]> {
    let mut out = HashMap::new();
    // The budget counts every entry written
    let mut budget = MAX_WIDTH_WRITES;
    let mut i = 0_usize;
    // Anything that is not a number reads as 0
    let number = |o: Option<&PdfObj>| o.and_then(PdfObj::number).unwrap_or(0.0);
    while i < array.len() && out.len() < MAX_VERTICAL_WIDTHS && budget > 0 {
        let at = |k: usize| array.get(i.saturating_add(k));
        let Some(first) = at(0).and_then(PdfObj::number) else {
            i = i.saturating_add(1);
            continue;
        };
        // An array lists metrics; two numbers and three metrics give a range
        if let Some(list) = at(1).and_then(PdfObj::as_array) {
            // Three numbers per CID
            for (k, three) in list.as_chunks::<3>().0.iter().enumerate().take(budget) {
                out.insert(width_key(first + k as f64), three.each_ref().map(|o| number(Some(o))));
            }
            budget = budget.saturating_sub(list.len() / 3);
            i = i.saturating_add(2);
        } else {
            if let Some(last) = at(1).and_then(PdfObj::number) {
                let metrics = [number(at(2)), number(at(3)), number(at(4))];
                let mut cid = first;
                while cid <= last && cid - first < 70_000.0 && budget > 0 {
                    out.insert(width_key(cid), metrics);
                    cid += 1.0;
                    budget = budget.saturating_sub(1);
                }
            }
            i = i.saturating_add(5);
        }
    }
    out
}

/// How a loaded font reads strings.
enum Loaded {
    Simple(Box<Simple>),
    Type3(Procedures),
    Composite(Box<Composite>),
}

/// A loaded font.
pub struct PdfFont {
    pub vertical: bool,
    /// Base font name without the subset prefix.
    pub name: String,
    /// True when the font program is embedded in the file.
    pub embedded: bool,
    /// The name to report as missing: neither embedded nor one of the standard 14.
    pub missing: Option<String>,
    /// Ascent and descent in 1/1000 em (for text boxes).
    pub ascent: f64,
    pub descent: f64,
    pub type3: Option<Type3Info>,
    loaded: Loaded,
    paths: RefCell<PathCache>,
}

impl PdfFont {
    /// Splits a shown string into glyphs.
    #[must_use]
    pub fn decode(&self, bytes: &[u8]) -> Vec<PdfGlyph> {
        // Simple and Type 3 fonts read one byte per glyph
        match &self.loaded {
            Loaded::Simple(font) => bytes.iter().map(|&code| font.glyph(code)).collect(),
            Loaded::Composite(font) => font.decode(bytes),
            Loaded::Type3(font) => bytes.iter().map(|&code| self.type3_glyph(font, code)).collect(),
        }
    }

    /// Glyph-space widths become text space through the font matrix, then 1/1000.
    fn type3_glyph(&self, font: &Procedures, code: u8) -> PdfGlyph {
        // The matrix's first number is the horizontal scale
        let info = self.type3.as_ref();
        let scale = info.map_or(0.001, |t| t.matrix.first().copied().unwrap_or(0.001));
        let width = font.widths.width(u32::from(code)).unwrap_or(0.0) * scale * 1000.0;
        // ToUnicode, else the glyph name
        let mapped = font.to_unicode.as_ref().and_then(|m| m.unicode(u32::from(code)));
        let unicode = mapped.or_else(|| {
            let name = info?.names.get(usize::from(code))?.as_deref()?;
            glyph_name_to_unicode(name)
        });
        // Type 3 fonts are horizontal only
        PdfGlyph {
            code: u32::from(code),
            key: i64::from(code),
            width,
            unicode: unicode.unwrap_or_default().into(),
            is_space: code == 32,
            vertical: None,
        }
    }

    /// The glyph's outline in em units (1 = font size), y up; `None` for blank glyphs.
    #[must_use]
    pub fn outline(&self, glyph: &PdfGlyph) -> Option<Arc<PdfPath>> {
        // Outlines are in em units and reused at every size
        let mut paths = self.paths.borrow_mut();
        match &self.loaded {
            Loaded::Simple(font) => paths.get(i64::from(glyph.code), || font.outline(glyph)),
            Loaded::Composite(font) => paths.get(glyph.key, || font.outline(glyph)),
            Loaded::Type3(_) => None,
        }
    }
}

/// Strips the six-letter subset prefix (`ABCDEF+Name`).
fn strip_subset(name: &str) -> &str {
    // Six capitals and a plus sign
    let is_subset = name.as_bytes().first_chunk::<7>().is_some_and(|p| {
        let [a, b, c, d, e, f, plus] = *p;
        plus == b'+' && [a, b, c, d, e, f].iter().all(u8::is_ascii_uppercase)
    });
    if is_subset { name.get(7..).unwrap_or(name) } else { name }
}

/// Whether a plain name is one of the standard 14 families.
fn is_standard(plain: &str) -> bool {
    let families = ["helvetica", "arial", "times", "courier", "symbol", "zapfdingbats"];
    families.iter().any(|f| plain.starts_with(f))
}

/// Type 1, `MMType1` and `TrueType` fonts.
fn load_simple(
    doc: &PdfDocument,
    fonts: &Arc<FontDb>,
    d: &PdfDict,
    name: String,
    is_true_type: bool,
) -> Result<PdfFont, EngineError> {
    let descriptor = doc.dict(entry(d, "FontDescriptor"))?;
    let descriptor = descriptor.as_deref();
    // Flag 4 is Symbolic, flag 32 is Nonsymbolic
    let flags = js::to_i32(number_in(doc, descriptor, "Flags")?.unwrap_or(0.0));
    let is_symbolic = flags & 4 != 0 && flags & 32 == 0;
    // The program, the metrics and the text map
    let program = load_program(doc, descriptor)?;
    let widths = SimpleWidths::read(doc, d, descriptor)?;
    let to_unicode = to_unicode(doc, d)?;
    let face = substitute_face(doc, &name, flags, descriptor)?;
    let plain = plain_name(&name);
    let (is_symbol_font, is_dingbats) = (plain.starts_with("symbol"), plain.contains("dingbats"));
    // The font's own encoding is the base when /Encoding gives none
    let builtin = match &program {
        Some(Program::Type1(font)) => Some(font.encoding().clone()),
        Some(Program::Cff(font)) if !font.is_cid() => Some(std::array::from_fn(|code| {
            let gid = font.encoding_gid(u32::try_from(code).unwrap_or(0));
            (gid > 0).then(|| font.glyph_name(gid)).flatten().map(Into::into)
        })),
        _ => None,
    };
    // Symbolic TrueType and the symbol fonts start from no names
    let empty_base = (is_symbolic && is_true_type) || is_symbol_font || is_dingbats;
    let (names, explicit) = build_encoding(doc, d, builtin, empty_base)?;
    // Only a substituted, non-standard font is reported
    let embedded = program.is_some();
    let missing =
        (!embedded && !is_standard(&plain)).then(|| if name.is_empty() { "unnamed".to_owned() } else { name.clone() });
    // Text box heights, with the usual defaults
    let (ascent, descent) = (
        number_in(doc, descriptor, "Ascent")?.unwrap_or(800.0),
        number_in(doc, descriptor, "Descent")?.unwrap_or(-200.0),
    );
    // Per-code answers fill in as codes are met
    let simple = Simple {
        fonts: fonts.clone(),
        program,
        widths,
        to_unicode,
        face,
        names,
        explicit,
        is_symbolic,
        is_symbol_font,
        is_dingbats,
        glyphs: std::array::from_fn(|_| OnceCell::new()),
    };
    Ok(PdfFont {
        vertical: false,
        name,
        embedded,
        missing,
        ascent,
        descent,
        type3: None,
        loaded: Loaded::Simple(Box::new(simple)),
        paths: RefCell::default(),
    })
}

/// Type 3 fonts: glyphs are content streams under `/CharProcs`, named through `/Differences`.
fn load_type3(doc: &PdfDocument, d: &PdfDict, name: String) -> Result<PdfFont, EngineError> {
    // Glyph space is defined by the font's own matrix
    let matrix = doc.array(d, "FontMatrix")?.and_then(|m| {
        let numbers: Vec<f64> = m.iter().map(|x| x.number().unwrap_or(0.0)).collect();
        Matrix::try_from(numbers).ok()
    });
    // Names come from /Differences over an empty base
    let procs = doc.dict(entry(d, "CharProcs"))?;
    let (names, _) = build_encoding(doc, d, None, true)?;
    // Widths and text mapping as for simple fonts
    let widths = SimpleWidths::read(doc, d, None)?;
    let to_unicode = to_unicode(doc, d)?;
    // The interpreter runs the procedures, so the font only hands over what they need
    let info = Type3Info {
        matrix: matrix.unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]),
        resources: doc.dict(entry(d, "Resources"))?,
        names: Box::new(names),
        procs,
    };
    Ok(PdfFont {
        vertical: false,
        name,
        embedded: true,
        missing: None,
        ascent: 800.0,
        descent: -200.0,
        type3: Some(info),
        loaded: Loaded::Type3(Procedures { widths, to_unicode }),
        paths: RefCell::default(),
    })
}

/// The encoding `CMap` of a Type 0 font: a name or an embedded stream; Identity when it cannot be used.
fn encoding_cmap(doc: &PdfDocument, d: &PdfDict) -> Result<CMap, EngineError> {
    Ok(match doc.resolve(entry(d, "Encoding"))? {
        PdfObj::Name(name) => predefined_cmap(&name).unwrap_or_else(|| {
            // The predefined CJK CMaps are not shipped
            doc.warn(WarningCode::FeatureNotSupported);
            identity_cmap(name.ends_with("-V"))
        }),
        // An embedded CMap; its dictionary may say vertical too
        PdfObj::Stream(s) => {
            let parsed = stream_bytes(doc, &s, MAX_CMAP_BYTES).and_then(|bytes| parse_cmap(&bytes));
            let is_vertical = doc.num(&s.dict, "WMode")? == Some(1.0);
            parsed.map_or_else(
                |_| identity_cmap(false),
                |mut cmap| {
                    cmap.vertical |= is_vertical;
                    cmap
                },
            )
        }
        // No usable /Encoding
        _ => identity_cmap(false),
    })
}

/// Type 0 composite fonts with one CID-keyed descendant.
fn load_type0(
    doc: &PdfDocument,
    fonts: &Arc<FontDb>,
    d: &PdfDict,
    name: String,
) -> Result<Option<PdfFont>, EngineError> {
    // Exactly the first descendant carries the descriptor and widths
    let descendants = doc.array(d, "DescendantFonts")?;
    let Some(desc) = descendants.as_ref().and_then(|a| a.first()).and_then(PdfObj::as_dict) else { return Ok(None) };
    // Flags and program come from the descendant's descriptor
    let descriptor = doc.dict(entry(desc, "FontDescriptor"))?;
    let descriptor = descriptor.as_deref();
    let flags = js::to_i32(number_in(doc, descriptor, "Flags")?.unwrap_or(0.0));
    // The embedded program and the text and code maps
    let program = load_program(doc, descriptor)?;
    let to_unicode = to_unicode(doc, d)?;
    let cmap = encoding_cmap(doc, d)?;
    // Widths: /DW and /W; vertical metrics: /DW2 and, when writing downwards, /W2
    let default_width = doc.num(desc, "DW")?.unwrap_or(1000.0);
    let widths = read_widths(doc, &doc.array(desc, "W")?.unwrap_or_default())?;
    let dw2 = doc.array(desc, "DW2")?;
    let dw2_at = |i: usize, fallback: f64| {
        let found = dw2.as_ref().map(|a| a.get(i).map(|x| x.number().unwrap_or(0.0)));
        found.flatten().unwrap_or(fallback)
    };
    let default_vertical = [dw2_at(0, 880.0), dw2_at(1, -1000.0)];
    let w2 = doc.array(desc, "W2")?.filter(|_| cmap.vertical);
    let vertical = w2.map(|a| read_vertical(&a)).unwrap_or_default();
    // CIDToGIDMap: Identity (a name) or a stream of 16-bit glyph ids
    let cid_map = match doc.resolve(entry(desc, "CIDToGIDMap"))? {
        PdfObj::Stream(s) => Some(stream_bytes(doc, &s, MAX_CID_MAP_BYTES)?),
        _ => None,
    };
    // What stands in when nothing is embedded
    let face = substitute_face(doc, &name, flags, descriptor)?;
    let embedded = program.is_some();
    let missing = (!embedded).then(|| if name.is_empty() { "unnamed".to_owned() } else { name.clone() });
    let (ascent, descent) = (
        number_in(doc, descriptor, "Ascent")?.unwrap_or(880.0),
        number_in(doc, descriptor, "Descent")?.unwrap_or(-120.0),
    );
    // Everything the glyphs need is kept
    let is_vertical = cmap.vertical;
    let composite = Composite {
        fonts: fonts.clone(),
        program,
        to_unicode,
        cmap,
        default_width,
        widths,
        default_vertical,
        vertical,
        cid_map,
        face,
        reverse: OnceCell::new(),
    };
    Ok(Some(PdfFont {
        vertical: is_vertical,
        name,
        embedded,
        missing,
        ascent,
        descent,
        type3: None,
        loaded: Loaded::Composite(Box::new(composite)),
        paths: RefCell::default(),
    }))
}

/// Loads a font dictionary; `None` for a subtype that cannot be used (its text is then skipped).
///
/// # Errors
/// A typed error from loading the font's objects.
pub fn load_font(doc: &PdfDocument, fonts: &Arc<FontDb>, dict: &PdfDict) -> Result<Option<PdfFont>, EngineError> {
    let subtype = doc.name(dict, "Subtype")?;
    // The subset prefix is dropped so names compare and report cleanly
    let name = strip_subset(&doc.name(dict, "BaseFont")?.unwrap_or_default()).to_owned();
    // The subtype selects the loader
    match subtype.as_deref() {
        Some("Type0") => load_type0(doc, fonts, dict, name),
        Some("Type3") => load_type3(doc, dict, name).map(Some),
        Some(kind @ ("Type1" | "MMType1" | "TrueType")) => {
            load_simple(doc, fonts, dict, name, kind == "TrueType").map(Some)
        }
        _ => Ok(None),
    }
}
