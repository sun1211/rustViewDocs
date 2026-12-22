//! System fonts and the bundled pack (`$SRC` `node/fonts.ts`).

use vd_contracts::{FontFile, FontStyle};

use crate::Result;

pub trait FontProvider: Send + Sync {
    /// Lower-case family names found in the system font folders.
    fn system_families(&self) -> Result<Vec<String>>;
    /// The bytes of one system font; `None` when there is no such face or it cannot be read.
    fn font_bytes(&self, family: &str, style: FontStyle) -> Result<Option<Vec<u8>>>;
    /// The bundled pack; a file whose SHA-256 differs from the manifest is left out.
    fn bundled_fonts(&self) -> Result<Vec<FontFile>>;
}
