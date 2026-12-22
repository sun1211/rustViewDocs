//! The PDF open path: parse the file (decrypting when needed) and build the handle.
// Ported: $SRC packages/engine-ts/src/pdf/open.ts

use std::sync::Arc;

use vd_contracts::{EngineError, OpenLimits, PdfHandle};

/// Opens PDF bytes.
pub fn open_pdf(bytes: Arc<[u8]>, password: Option<&str>, limits: &OpenLimits) -> Result<Box<dyn PdfHandle>, EngineError> {
    todo!()
}
