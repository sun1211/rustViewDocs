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
        todo!()
    }

    /// Adds a font of the bundled pack.
    pub fn add_bundled(&self, font: FontFile) {
        todo!()
    }

    pub fn calls(&self) -> Vec<FontCall> {
        todo!()
    }
}

impl FontProvider for FakeFontProvider {
    fn system_families(&self) -> Result<Vec<String>> {
        todo!()
    }

    fn font_bytes(&self, family: &str, style: FontStyle) -> Result<Option<Vec<u8>>> {
        todo!()
    }

    fn bundled_fonts(&self) -> Result<Vec<FontFile>> {
        todo!()
    }
}
