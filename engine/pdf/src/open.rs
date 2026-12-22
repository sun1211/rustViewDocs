//! The PDF open path: parse the file (decrypting with the password when needed) and build the handle.
// Ported: $SRC packages/engine-ts/src/pdf/open.ts
// Engine: $PDFCRAFT cos::Document::open_with_password and hayro-syntax Pdf::new_with_password

use std::sync::Arc;

use vd_contracts::{EngineError, OpenLimits, PdfHandle};

use crate::document::{PdfDocument, pdf_limits};
use crate::handle::create_pdf_handle;

/// Opens PDF bytes. The password is used to read the structure and nowhere else.
pub fn open_pdf(
    bytes: Arc<[u8]>,
    password: Option<&str>,
    limits: &OpenLimits,
) -> Result<Box<dyn PdfHandle>, EngineError> {
    create_pdf_handle(PdfDocument::open(bytes, password, pdf_limits(limits))?)
}
