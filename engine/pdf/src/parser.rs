//! PDF lexer and object parser (ISO 32000-2 §7.2–7.3).
// Ported: $SRC packages/engine-ts/src/pdf/parser.ts

use std::sync::Arc;

use vd_contracts::EngineError;

use crate::objects::PdfObj;

/// Containers nest at most this deep.
pub const MAX_NESTING: u32 = 128;

/// Reads PDF syntax from a byte window.
pub struct Lexer<'a> {
    pub pos: usize,
    data: &'a [u8],
    end: usize,
}

impl<'a> Lexer<'a> {
    #[must_use]
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        todo!()
    }
    /// Reads one object; `refs` turns `N G R` into a reference.
    pub fn read_object(&mut self, refs: bool) -> Result<PdfObj, EngineError> {
        todo!()
    }
}

/// An indirect object read from the file.
pub struct IndirectObject {
    pub num: i64,
    pub gen_num: i64,
    pub obj: PdfObj,
}

/// Reads `N G obj … endobj` at `offset`.
pub fn read_indirect_object(
    data: &Arc<[u8]>,
    offset: usize,
    resolve_length: &dyn Fn(&PdfObj) -> Result<Option<f64>, EngineError>,
) -> Result<Option<IndirectObject>, EngineError> {
    todo!()
}
