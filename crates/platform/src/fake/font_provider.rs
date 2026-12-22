//! Fonts in memory.

use std::sync::Mutex;

use vd_contracts::{FontFile, FontStyle};

use super::lock;
use crate::{FontProvider, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontCall {
    Families,
    Bytes(String, FontStyle),
    Bundled,
}

#[derive(Default)]
pub struct FakeFontProvider {
    system: Mutex<Vec<FontFile>>,
    bundled: Mutex<Vec<FontFile>>,
    calls: Mutex<Vec<FontCall>>,
}

impl FakeFontProvider {
    /// Adds an installed font; the family is matched without case.
    pub fn add_system(&self, font: FontFile) {
        lock(&self.system).push(font);
    }

    /// Adds a font of the bundled pack.
    pub fn add_bundled(&self, font: FontFile) {
        lock(&self.bundled).push(font);
    }

    pub fn calls(&self) -> Vec<FontCall> {
        lock(&self.calls).clone()
    }
}

impl FontProvider for FakeFontProvider {
    fn system_families(&self) -> Result<Vec<String>> {
        lock(&self.calls).push(FontCall::Families);
        // Lower case, sorted, once each, as the native index
        let mut families: Vec<String> = lock(&self.system).iter().map(|f| f.family.to_lowercase()).collect();
        families.sort();
        families.dedup();
        Ok(families)
    }

    fn font_bytes(&self, family: &str, style: FontStyle) -> Result<Option<Vec<u8>>> {
        lock(&self.calls).push(FontCall::Bytes(family.to_owned(), style));
        // Family without case, style exact
        let wanted = family.to_lowercase();
        let system = lock(&self.system);
        let found = system.iter().find(|f| f.family.to_lowercase() == wanted && f.style == style);
        Ok(found.map(|f| f.bytes.to_vec()))
    }

    fn bundled_fonts(&self) -> Result<Vec<FontFile>> {
        lock(&self.calls).push(FontCall::Bundled);
        Ok(lock(&self.bundled).clone())
    }
}
