//! The bundled OFL pack and the system fonts by file name (`$SRC` `node/fonts.ts`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use vd_contracts::{EngineError, FontFile, FontStyle};

use crate::{FontProvider, Result};

/// `$SRC`: the folder walk stops below this depth.
const MAX_DEPTH: u32 = 4;
/// `$SRC`: the walk stops once this many families were found.
const MAX_FAMILIES: usize = 5000;

/// Per-OS font folders as data (`$SRC` `SYSTEM_FONT_DIRS`); `os` is `std::env::consts::OS`.
#[must_use]
pub fn system_font_dirs(os: &str) -> &'static [&'static str] {
    todo!()
}

/// Family → one file per style (at most four, so a list is enough).
type FontIndex = BTreeMap<String, Vec<(FontStyle, PathBuf)>>;

pub struct PackFontProvider {
    pack_dir: PathBuf,
    system_dirs: Vec<PathBuf>,
    /// The folders are scanned once, on first use.
    index: OnceLock<FontIndex>,
}

#[derive(Deserialize)]
struct Manifest {
    fonts: Vec<ManifestFont>,
}

#[derive(Deserialize)]
struct ManifestFont {
    file: String,
    family: String,
    style: FontStyle,
    sha256: String,
}

impl PackFontProvider {
    /// A provider over the pack folder and the given system font folders.
    #[must_use]
    pub fn new(pack_dir: PathBuf, system_dirs: Vec<PathBuf>) -> Self {
        todo!()
    }

    /// The folders of the running OS, with `~` as the home folder.
    #[must_use]
    pub fn for_this_os(pack_dir: PathBuf) -> Self {
        todo!()
    }

    fn index(&self) -> &FontIndex {
        todo!()
    }
}

/// Adds the TrueType files under `dir`, bounded in depth and count so a huge folder cannot stall start-up.
fn walk(dir: &Path, depth: u32, index: &mut FontIndex) {
    todo!()
}

/// "arial bold italic" or "arial-bold-italic" → family "arial", bold italic. `stem` is lower case.
/// Why: like `$SRC`, only whole style words leave the family, so "arial-bolditalic" keeps "bolditalic".
fn parse_name(stem: &str) -> (String, FontStyle) {
    todo!()
}

fn hex_sha256(bytes: &[u8]) -> String {
    todo!()
}

impl FontProvider for PackFontProvider {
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
