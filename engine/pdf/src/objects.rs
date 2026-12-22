//! PDF object model (ISO 32000-2 §7.3).
// Ported: $SRC packages/engine-ts/src/pdf/objects.ts

use std::sync::Arc;

use indexmap::IndexMap;

/// A dictionary: names (without slash) to objects, in file order.
pub type PdfDict = IndexMap<String, PdfObj>;

/// An indirect reference (`12 0 R`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfRef {
    pub num: i64,
    pub gen_num: i64,
}

/// Bytes shared with the buffer they were cut from.
#[derive(Clone, Debug)]
pub struct Bytes {
    buf: Arc<[u8]>,
    start: usize,
    end: usize,
}

/// A stream: its dictionary and its still-encoded bytes.
#[derive(Clone, Debug)]
pub struct PdfStream {
    pub dict: Arc<PdfDict>,
    pub raw: Bytes,
    pub num: i64,
    pub gen_num: i64,
}

/// Any PDF object. Names and keywords keep one character per byte.
#[derive(Clone, Debug, Default)]
pub enum PdfObj {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Name(Arc<str>),
    String(Arc<[u8]>),
    Ref(PdfRef),
    Stream(Arc<PdfStream>),
    Keyword(Arc<str>),
    Array(Arc<[PdfObj]>),
    Dict(Arc<PdfDict>),
}

/// Decodes a string object as a PDF text string.
#[must_use]
pub fn text_of(bytes: &[u8]) -> String {
    todo!()
}
