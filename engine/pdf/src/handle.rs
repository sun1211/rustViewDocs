//! The `PdfHandle` over an open document: info, warnings and page sizes. Rendering and text come later.
// Ported: $SRC packages/engine-ts/src/pdf/handle.ts

use vd_contracts::{EngineError, PdfHandle};

use crate::document::PdfDocument;

/// Creates the handle; a document with no pages is damaged.
pub(crate) fn create_pdf_handle(doc: PdfDocument) -> Result<Box<dyn PdfHandle>, EngineError> {
    todo!()
}
