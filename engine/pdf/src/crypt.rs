//! The standard security handler, revisions 2–6 (ISO 32000-2 §7.6). Read side only.
// Ported: $SRC packages/engine-ts/src/pdf/crypt.ts

use vd_contracts::EngineError;

use crate::objects::PdfDict;

/// A handler that has authenticated a password.
pub struct SecurityHandler {
    file_key: Vec<u8>,
}

impl SecurityHandler {
    /// Authenticates `password` against the `/Encrypt` dictionary.
    pub fn open(dict: &PdfDict, id0: &[u8], password: Option<&str>) -> Result<Self, EngineError> {
        todo!()
    }
    #[must_use]
    pub fn decrypt_string(&self, num: i64, gen_num: i64, data: &[u8]) -> Vec<u8> {
        todo!()
    }
    #[must_use]
    pub fn decrypt_stream(&self, num: i64, gen_num: i64, data: &[u8]) -> Vec<u8> {
        todo!()
    }
}
