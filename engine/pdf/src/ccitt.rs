//! CCITT fax decoding (ITU-T T.4, T.6).
// Ported: $SRC packages/engine-ts/src/pdf/ccitt.ts

/// Parameters of the filter (ISO 32000-2 Table 11).
#[derive(Clone, Copy, Debug)]
pub struct CcittParams {
    pub k: f64,
    pub columns: f64,
    pub rows: f64,
    pub black_is_1: bool,
    pub byte_align: bool,
}

/// Decodes into packed 1-bit rows, or `None` when nothing could be decoded.
#[must_use]
pub fn decode_ccitt(data: &[u8], p: &CcittParams, expected_rows: f64) -> Option<Vec<u8>> {
    todo!()
}
