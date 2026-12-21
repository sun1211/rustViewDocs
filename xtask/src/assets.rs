//! `cargo xtask assets`: port of `$SRC` `tools/check-assets.mjs` for the Rust `assets/` folder (RULES §2.1 rule 10):
//! every bundled file has an `ATTRIBUTION.md` row with its path and SHA-256.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Files below `dir`, sorted.
fn files_below(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    // Walk one folder level; the sort below makes the report order stable
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        // Sub-folders group fonts and icons
        if path.is_dir() {
            found.extend(files_below(&path)?);
        } else {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// The number of files checked and the problems found. No `assets/` folder means nothing is bundled yet.
pub fn check(assets: &Path) -> std::io::Result<(usize, Vec<String>)> {
    if !assets.is_dir() {
        return Ok((0, Vec::new()));
    }
    // A missing attribution file makes every bundled file a problem
    let attribution = std::fs::read_to_string(assets.join("ATTRIBUTION.md")).unwrap_or_default();
    let (mut checked, mut problems) = (0, Vec::new());
    for path in files_below(assets)? {
        let name = path.strip_prefix(assets).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        // The attribution file is the list itself
        if name == "ATTRIBUTION.md" || name.ends_with(".DS_Store") {
            continue;
        }
        checked += 1;
        let hash: String = Sha256::digest(std::fs::read(&path)?).iter().map(|b| format!("{b:02x}")).collect();
        // One row must name both, so a changed file cannot keep its old row
        if !attribution.lines().any(|row| row.contains(&name) && row.contains(&hash)) {
            problems.push(format!("{name}: no ATTRIBUTION.md row with SHA-256 {hash}"));
        }
    }
    Ok((checked, problems))
}
