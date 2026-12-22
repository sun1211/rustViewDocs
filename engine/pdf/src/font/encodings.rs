//! Character encodings and glyph names (ISO 32000-2 Annex D, Adobe glyph naming).
// Ported: $SRC packages/engine-ts/src/pdf/font/encodings.ts

use std::borrow::Cow;

/// An encoding: character code to glyph name, `None` for unmapped codes.
pub type Encoding = [Option<Cow<'static, str>>; 256];

#[must_use]
pub fn standard_encoding() -> Encoding {
    todo!()
}

#[must_use]
pub fn base_encoding_by_name(_name: &str) -> Option<Encoding> {
    todo!()
}

#[must_use]
pub fn cff_standard_string(_sid: usize) -> Option<&'static str> {
    todo!()
}

#[must_use]
pub fn glyph_name_to_unicode(_name: &str) -> Option<String> {
    todo!()
}

#[must_use]
pub fn unicode_to_glyph_name(_cp: u32) -> String {
    todo!()
}

#[must_use]
pub fn symbol_unicode(_code: u32) -> Option<char> {
    todo!()
}

#[must_use]
pub fn dingbats_unicode(_code: u32) -> Option<char> {
    todo!()
}
