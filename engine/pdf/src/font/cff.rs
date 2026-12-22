//! CFF font programs.
// Ported: $SRC packages/engine-ts/src/pdf/font/cff.ts

use crate::geometry::PdfPath;

/// A structurally invalid program; callers skip the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CffFormatError(pub &'static str);

/// A parsed font. Outlines are in font units, y up.
pub struct CffFont {
    font_matrix: [f64; 6],
}

impl CffFont {
    #[must_use]
    pub fn num_glyphs(&self) -> usize {
        todo!()
    }
    #[must_use]
    pub fn is_cid(&self) -> bool {
        todo!()
    }
    #[must_use]
    pub fn font_matrix(&self) -> [f64; 6] {
        self.font_matrix
    }
    #[must_use]
    pub fn glyph_name(&self, _gid: i64) -> Option<String> {
        todo!()
    }
    #[must_use]
    pub fn gid_by_name(&self, _name: &str) -> Option<i64> {
        todo!()
    }
    #[must_use]
    pub fn gid_by_cid(&self, _cid: i64) -> Option<i64> {
        todo!()
    }
    #[must_use]
    pub fn encoding_gid(&self, _code: u32) -> i64 {
        todo!()
    }
    #[must_use]
    pub fn outline(&self, _gid: i64) -> Option<PdfPath> {
        todo!()
    }
    #[must_use]
    pub fn width(&self, _gid: i64) -> Option<f64> {
        todo!()
    }
}

/// Parses a CFF font program.
///
/// # Errors
/// [`CffFormatError`] for a damaged structure.
pub fn parse_cff(_bytes: &[u8]) -> Result<CffFont, CffFormatError> {
    todo!()
}
