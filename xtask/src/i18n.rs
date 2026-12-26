//! `cargo xtask i18n`: every key of a `$SRC` catalog exists in the Rust catalog of the same name (ARCHITECTURE §14).

use std::path::Path;

use serde_json::Value;

/// The `$SRC` catalogs the desktop uses (`mobile.json` is mobile only).
pub const CATALOGS: &[&str] = &["errors", "search", "ui", "viewer", "warnings"];
/// Where the Rust catalogs live.
pub const RUST_DIR: &str = "assets/i18n/en";
/// Where the `$SRC` catalogs live, at the pin.
pub const SOURCE_DIR: &str = "packages/i18n/catalogs/en";

/// Dotted paths of every leaf key.
fn keys(value: &Value, prefix: &str, out: &mut Vec<String>) {
    // Objects nest; any other value is a leaf, and its path is the key
    match value.as_object() {
        Some(map) => map.iter().for_each(|(k, v)| keys(v, &format!("{prefix}.{k}"), out)),
        None => out.push(prefix.to_owned()),
    }
}

/// The keys in the text of one catalog.
fn read_keys(text: &str, name: &str) -> Result<Vec<String>, String> {
    // A damaged catalog is an error, never an empty key list
    let value: Value = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
    let mut out = Vec::new();
    keys(&value, name, &mut out);
    Ok(out)
}

/// The number of keys compared and the missing ones. `source` gives the text of a `$SRC` file.
pub fn check(root: &Path, source: impl Fn(&str) -> Result<String, String>) -> Result<(usize, Vec<String>), String> {
    // Compare catalog by catalog; the count shows the check was not empty
    let (mut count, mut missing) = (0, Vec::new());
    for name in CATALOGS {
        let source = read_keys(&source(&format!("{SOURCE_DIR}/{name}.json"))?, name)?;
        // A missing catalog is an error as well
        let path = root.join(RUST_DIR).join(format!("{name}.json"));
        let rust = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rust = read_keys(&rust, name)?;
        count += source.len();
        // Report every missing key, not only the first
        missing.extend(source.into_iter().filter(|key| !rust.contains(key)));
    }
    Ok((count, missing))
}
