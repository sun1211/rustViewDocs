//! Type 1 font programs.
// Ported: $SRC packages/engine-ts/src/pdf/font/type1.ts

use crate::geometry::PdfPath;

/// A structurally invalid program; callers skip the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Type1FormatError(pub &'static str);

/// A parsed font. Outlines are in font units, y up.
pub struct Type1Font {
    font_matrix: [f64; 6],
}

impl Type1Font {
    #[must_use]
    pub fn font_matrix(&self) -> [f64; 6] {
        self.font_matrix
    }
    #[must_use]
    pub fn encoding(&self) -> &super::encodings::Encoding {
        todo!()
    }
    #[must_use]
    pub fn has(&self, _name: &str) -> bool {
        todo!()
    }
    #[must_use]
    pub fn outline(&self, _name: &str) -> Option<PdfPath> {
        todo!()
    }
    #[must_use]
    pub fn width(&self, _name: &str) -> Option<f64> {
        todo!()
    }
}

/// Parses a Type 1 program (PFA, PFB or the raw `/FontFile` stream).
///
/// # Errors
/// [`Type1FormatError`] for a damaged structure.
pub fn parse_type1(_bytes: &[u8]) -> Result<Type1Font, Type1FormatError> {
    todo!()
}
