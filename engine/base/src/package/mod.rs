//! Containers of documents (`$SRC` `package/*`): bounded XML, the OPC ZIP package and the compound file.

pub mod cfb;
pub mod opc;
pub mod xml;

use vd_contracts::EngineError;

/// Damaged input; `reason` never holds document content.
pub(crate) fn corrupt(reason: &str) -> EngineError {
    // One place builds the error, so every reader reports damage the same way
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

/// A named limit was hit.
pub(crate) fn limit(name: &str, value: Option<u64>, max: Option<u64>) -> EngineError {
    // The name is the field of `OpenLimits`, spelled as `$SRC` spells it
    EngineError::Limit { limit: name.to_owned(), value, max }
}

/// Little-endian 16 bits at `at`; bytes past the end read as zero.
pub(crate) fn u16_at(bytes: &[u8], at: usize) -> u32 {
    let byte = |i: usize| u32::from(bytes.get(at.saturating_add(i)).copied().unwrap_or(0));
    byte(0) | (byte(1) << 8)
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    // Two halves, low first
    u16_at(bytes, at) | (u16_at(bytes, at.saturating_add(2)) << 16)
}
