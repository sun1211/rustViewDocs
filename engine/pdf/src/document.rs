//! The PDF file reader (ISO 32000-2 §7.5): cross-reference data, object streams, decryption and repair.
// Ported: $SRC packages/engine-ts/src/pdf/document.ts

use std::sync::Arc;

use vd_contracts::{EngineError, OpenLimits, Warning};

use crate::filters::DecodedStream;
use crate::objects::{PdfDict, PdfObj, PdfStream};

/// Hostile-input limits of the PDF reader.
#[derive(Clone, Copy, Debug)]
pub struct PdfLimits {
    pub max_stream_bytes: usize,
    pub max_objects: usize,
    pub max_pages: u32,
    pub max_image_pixels: u64,
    pub max_operators: u64,
    pub max_page_bytes: usize,
}

/// Maps the shared open limits to the PDF reader's limits.
#[must_use]
pub fn pdf_limits(l: &OpenLimits) -> PdfLimits {
    todo!()
}

/// An open PDF: object access, stream decoding, warnings.
pub struct PdfDocument {
    data: Arc<[u8]>,
    limits: PdfLimits,
}

impl PdfDocument {
    pub fn open(data: Arc<[u8]>, password: Option<&str>, limits: PdfLimits) -> Result<Self, EngineError> {
        todo!()
    }
    #[must_use]
    pub fn warnings(&self) -> Vec<Warning> {
        todo!()
    }
    pub fn get(&self, num: i64) -> Result<PdfObj, EngineError> {
        todo!()
    }
    pub fn resolve(&self, o: &PdfObj) -> Result<PdfObj, EngineError> {
        todo!()
    }
    pub fn dict(&self, o: &PdfObj) -> Result<Option<Arc<PdfDict>>, EngineError> {
        todo!()
    }
    pub fn decode(&self, stream: &PdfStream) -> Result<DecodedStream, EngineError> {
        todo!()
    }
    #[must_use]
    pub fn object_count(&self) -> usize {
        todo!()
    }
}
