//! PDF fonts (ISO 32000-2 §9): a loaded font splits a string into glyphs and gives each glyph's outline in em units.
// Ported: $SRC packages/engine-ts/src/pdf/font/font.ts

pub mod cff;
pub mod cmap;
pub mod encodings;
pub mod type1;

use std::sync::Arc;

use vd_contracts::EngineError;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::fonts::truetype::Outline;

use crate::document::PdfDocument;
use crate::geometry::{Matrix, PdfPath};
use crate::objects::{PdfDict, PdfStream};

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
    pub code: u32,
    /// Advance in 1/1000 of the text-space unit.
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
}

impl Type3Info {
    /// The glyph procedure stream for a code, if the font defines one.
    ///
    /// # Errors
    /// A typed error from loading the object.
    pub fn proc(&self, _doc: &PdfDocument, _code: u32) -> Result<Option<Arc<PdfStream>>, EngineError> {
        todo!()
    }
}

/// A loaded font.
pub struct PdfFont {
    pub vertical: bool,
    /// Base font name without the subset prefix.
    pub name: String,
    pub embedded: bool,
    /// The name to report as missing: neither embedded nor one of the standard 14.
    pub missing: Option<String>,
    pub ascent: f64,
    pub descent: f64,
    pub type3: Option<Type3Info>,
}

impl PdfFont {
    /// Splits a shown string into glyphs.
    #[must_use]
    pub fn decode(&self, _bytes: &[u8]) -> Vec<PdfGlyph> {
        todo!()
    }

    /// The glyph's outline in em units, y up; `None` for blank glyphs.
    #[must_use]
    pub fn outline(&self, _glyph: &PdfGlyph) -> Option<Arc<PdfPath>> {
        todo!()
    }
}

/// Loads a font dictionary; `None` for a subtype that cannot be used.
///
/// # Errors
/// A typed error from loading the font's objects.
pub fn load_font(_doc: &PdfDocument, _fonts: &Arc<FontDb>, _dict: &PdfDict) -> Result<Option<PdfFont>, EngineError> {
    todo!()
}

/// Converts a TrueType outline into a path in em units, slanted by `shear`.
#[must_use]
pub fn outline_to_path(_outline: &Outline, _units_per_em: u16, _shear: f64) -> Option<PdfPath> {
    todo!()
}
