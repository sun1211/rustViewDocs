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

/// Per-OS font folders as data (`$SRC` `SYSTEM_FONT_DIRS`, and on Windows the fonts one user installed); `os` is `std::env::consts::OS`.
#[must_use]
pub fn system_font_dirs(os: &str) -> &'static [&'static str] {
    // An OS without a list has no system fonts
    match os {
        "macos" => &["/System/Library/Fonts", "/Library/Fonts", "~/Library/Fonts"],
        "windows" => &["C:\\Windows\\Fonts", "~/AppData/Local/Microsoft/Windows/Fonts"],
        "linux" => &["/usr/share/fonts", "/usr/local/share/fonts", "~/.fonts", "~/.local/share/fonts"],
        _ => &[],
    }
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
        Self { pack_dir, system_dirs, index: OnceLock::new() }
    }

    /// The folders of the running OS, with `~` as the home folder.
    #[must_use]
    pub fn for_this_os(pack_dir: PathBuf) -> Self {
        let home = dirs::home_dir().unwrap_or_default();
        // Only a leading `~/` is a home reference
        let expand = |dir: &&str| dir.strip_prefix("~/").map_or_else(|| PathBuf::from(dir), |rest| home.join(rest));
        Self::new(pack_dir, system_font_dirs(std::env::consts::OS).iter().map(expand).collect())
    }

    fn index(&self) -> &FontIndex {
        self.index.get_or_init(|| {
            // Folders in order, so the first face found for a family and style wins
            let mut index = FontIndex::new();
            // Missing folders contribute nothing
            for dir in &self.system_dirs {
                walk(dir, 0, &mut index);
            }
            index
        })
    }
}

/// Adds the TrueType files under `dir`, bounded in depth and count so a huge folder cannot stall start-up.
fn walk(dir: &Path, depth: u32, index: &mut FontIndex) {
    if depth > MAX_DEPTH || index.len() > MAX_FAMILIES {
        return;
    }
    // An unreadable folder is skipped
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    // Node lists a folder sorted by name; "first wins" depends on it
    paths.sort();
    for path in paths {
        // `metadata` follows links, as `statSync` does
        let Ok(metadata) = std::fs::metadata(&path) else { continue };
        if metadata.is_dir() {
            walk(&path, depth + 1, index);
            continue;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        let Some(stem) = lower.strip_suffix(".ttf") else { continue };
        let (family, style) = parse_name(stem);
        let styles = index.entry(family).or_default();
        if !styles.iter().any(|(s, _)| *s == style) {
            styles.push((style, path));
        }
    }
}

/// "arial bold italic" or "arial-bold-italic" → family "arial", bold italic. `stem` is lower case.
/// Why: like `$SRC`, only whole style words leave the family, so "arial-bolditalic" keeps "bolditalic".
fn parse_name(stem: &str) -> (String, FontStyle) {
    let base = stem.replace(['-', '_'], " ");
    // The style is found anywhere in the name, as `$SRC`'s unanchored patterns do
    let is_bold = base.contains("bold");
    let is_italic = base.contains("italic") || base.contains("oblique");
    let style = match (is_bold, is_italic) {
        (true, true) => FontStyle::BoldItalic,
        (true, false) => FontStyle::Bold,
        (false, true) => FontStyle::Italic,
        (false, false) => FontStyle::Regular,
    };
    // Words are runs of ASCII letters, digits and `_`, as JavaScript's `\b` sees them
    let is_word = |c: char| c.is_ascii_alphanumeric();
    // Rebuild the name from the runs that stay
    let mut family = String::new();
    let mut rest = base.as_str();
    while let Some(first) = rest.chars().next() {
        let in_word = is_word(first);
        let end = rest.find(|c| is_word(c) != in_word).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        if !(in_word && matches!(run, "bold" | "italic" | "oblique" | "regular" | "book" | "roman")) {
            family.push_str(run);
        }
        rest = tail;
    }
    (family.trim().to_owned(), style)
}

fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl FontProvider for PackFontProvider {
    fn system_families(&self) -> Result<Vec<String>> {
        Ok(self.index().keys().cloned().collect())
    }

    fn font_bytes(&self, family: &str, style: FontStyle) -> Result<Option<Vec<u8>>> {
        // Families are stored lower case
        let styles = self.index().get(&family.to_lowercase());
        let path = styles.and_then(|s| s.iter().find(|(have, _)| *have == style));
        Ok(path.and_then(|(_, p)| std::fs::read(p).ok()))
    }

    fn bundled_fonts(&self) -> Result<Vec<FontFile>> {
        let missing = |_| EngineError::NotFound { what: "font pack".into() };
        // The manifest lists each file with its family, style and SHA-256
        let text = std::fs::read(self.pack_dir.join("manifest.json")).map_err(missing)?;
        let invalid = |_| EngineError::Storage { message: "the font manifest is not valid".into() };
        let manifest: Manifest = serde_json::from_slice(&text).map_err(invalid)?;
        let mut fonts = Vec::new();
        for font in manifest.fonts {
            let bytes = std::fs::read(self.pack_dir.join(&font.file)).map_err(missing)?;
            // Integrity: a file that differs from the manifest is never registered with the engine
            if hex_sha256(&bytes) != font.sha256 {
                continue;
            }
            let id = format!("pack:{}", font.file);
            fonts.push(FontFile { id, family: font.family, style: font.style, bytes: bytes.into() });
        }
        Ok(fonts)
    }
}
