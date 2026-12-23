//! Bookmarks (ISO 32000-2 §12.3.3): the /Outlines tree as outline items that point at pages.
// Ported: $SRC packages/engine-ts/src/pdf/outline.ts

use vd_contracts::{EngineError, OutlineItem};

use crate::document::PdfDocument;
use crate::page::Destinations;

/// Bookmarks one document may list, and the nesting depth followed.
const MAX_ITEMS: usize = 20_000;
const MAX_DEPTH: u32 = 32;

/// Reads the bookmark tree of the document.
///
/// # Errors
/// A typed error from loading an object of the tree.
pub fn read_outline(doc: &PdfDocument, dests: &Destinations) -> Result<Vec<OutlineItem>, EngineError> {
    todo!()
}
