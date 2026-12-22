//! Stream filters (ISO 32000-2 §7.4).
// Ported: $SRC packages/engine-ts/src/pdf/filters.ts

use std::sync::Arc;

use vd_contracts::EngineError;

use crate::objects::{PdfDict, PdfObj, PdfStream};

/// Resolves a reference to its object.
pub type Resolve<'a> = dyn Fn(&PdfObj) -> Result<PdfObj, EngineError> + 'a;

/// Filters that produce pixels; the chain ends at one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFilter {
    Dct,
    Jpx,
    Jbig2,
    CcittFax,
}

/// An image codec left for the image decoder.
#[derive(Clone, Debug)]
pub struct ImageCodec {
    pub filter: ImageFilter,
    pub parms: Option<Arc<PdfDict>>,
}

/// Bytes a filter produced; `partial` when it hit damaged data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub data: Vec<u8>,
    pub partial: bool,
}

/// The result of running a stream's filter chain.
#[derive(Clone, Debug)]
pub struct DecodedStream {
    pub data: Vec<u8>,
    pub image: Option<ImageCodec>,
    pub partial: bool,
}

/// Runs the whole chain of a stream, each output bounded by `max_output`.
pub fn decode_stream(stream: &PdfStream, resolve: &Resolve, max_output: usize) -> Result<DecodedStream, EngineError> {
    todo!()
}

/// zlib/deflate decoding that keeps the bytes decoded before an error.
pub fn inflate(data: &[u8], max: usize) -> Result<Decoded, EngineError> {
    todo!()
}

/// LZW decoding.
pub fn lzw_decode(data: &[u8], early: bool, max: usize) -> Result<Decoded, EngineError> {
    todo!()
}
