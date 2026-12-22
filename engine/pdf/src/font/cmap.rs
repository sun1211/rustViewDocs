//! CMaps (ISO 32000-2 §9.7.5): codespace ranges, code to CID mappings and ToUnicode maps.
// Ported: $SRC packages/engine-ts/src/pdf/font/cmap.ts

use vd_contracts::EngineError;

/// A parsed CMap.
#[derive(Clone, Debug)]
pub struct CMap {
    /// Writing mode 1.
    pub vertical: bool,
}

impl CMap {
    /// The next character code at `i`: its value and how many bytes it used (at least 1).
    #[must_use]
    pub fn next(&self, _bytes: &[u8], _i: usize) -> (u32, usize) {
        todo!()
    }

    /// CID for a code of the given byte length (0 when unmapped).
    #[must_use]
    pub fn cid(&self, _code: u32, _len: usize) -> i64 {
        todo!()
    }

    /// Unicode text for a code (ToUnicode maps).
    #[must_use]
    pub fn unicode(&self, _code: u32) -> Option<String> {
        todo!()
    }
}

#[must_use]
pub fn identity_cmap(_vertical: bool) -> CMap {
    todo!()
}

#[must_use]
pub fn predefined_cmap(_name: &str) -> Option<CMap> {
    todo!()
}

/// Parses a CMap program.
///
/// # Errors
/// Corrupt data nested too deeply.
pub fn parse_cmap(_data: &[u8]) -> Result<CMap, EngineError> {
    todo!()
}
