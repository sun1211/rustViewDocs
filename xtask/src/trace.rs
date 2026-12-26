//! `cargo xtask trace`: port of `$SRC` `tools/check-trace.mjs` for the desktop scope (ARCHITECTURE §17.2 rule 6):
//! every `[F-…]` id that a `$SRC` desktop-scope test names has a Rust test.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use crate::files::rust_files;

/// The pinned `$SRC` commit (release v1.0.0).
pub const SRC: &str = "7ee47e8";
/// Where the desktop-scope tests of `$SRC` live.
const SRC_TESTS: &[&str] = &[
    "packages/core/test",
    "packages/engine-ts/test",
    "packages/ui-dom/test",
    "packages/react/test",
    "packages/protocol/test",
    "packages/node/test",
    "apps/desktop/test",
    "apps/desktop/e2e",
    // The shell inside VS Code, which is not the desktop app (README §6)
    ":!packages/ui-dom/test/embedded.test.tsx",
];

/// The text of `git show` at the pin.
pub fn at_pin(root: &Path, args: &[&str]) -> Result<String, String> {
    let output =
        Command::new("git").current_dir(root).args(args).output().map_err(|e| format!("cannot run git: {e}"))?;
    // An empty answer would make a report without cases
    if !output.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The text of a `$SRC` file. The TypeScript apps are not in the tree any more, only in the history.
pub fn source_file(root: &Path, path: &str) -> Result<String, String> {
    at_pin(root, &["show", &format!("{SRC}:{path}")])
}

/// The ids written as `[F-AREA-n]` in a text; mobile and native ids are out of scope (README §6).
pub fn ids_in(text: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    // Every `[F-AREA-n]`: the split leaves `AREA-n]…` at the start of each part
    for part in text.split("[F-").skip(1) {
        let Some((id, _)) = part.split_once(']') else { continue };
        let Some((area, number)) = id.split_once('-') else { continue };
        let valid = !area.is_empty()
            && area.chars().all(|c| c.is_ascii_uppercase())
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit());
        // `MOB` and `NATIVE` belong to the mobile app
        if valid && area != "MOB" && area != "NATIVE" {
            ids.insert(format!("F-{id}"));
        }
    }
    ids
}

/// Whether a Rust source names the id, as `[F-DESK-4]` or as a test name `f_desk_4_…`.
fn names(source: &str, id: &str) -> bool {
    let snake = format!("fn {}_", id.to_ascii_lowercase().replace('-', "_"));
    source.contains(&format!("[{id}]")) || source.contains(&snake)
}

/// The ids of the `$SRC` desktop-scope tests, read at the pin.
pub fn source_ids(root: &Path) -> Result<BTreeSet<String>, String> {
    // git reads the pinned commit, so later edits of this branch cannot move the expected ids
    let output = Command::new("git")
        .current_dir(root)
        .args(["grep", "-ohE", r"\[F-[A-Z]+-[0-9]+\]", SRC, "--"])
        .args(SRC_TESTS)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    // git grep exits 1 for "no match" and above 1 for a real failure; both would make the check vacuous
    if !output.status.success() {
        return Err(format!("git grep at {SRC} failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(ids_in(&String::from_utf8_lossy(&output.stdout)))
}

/// The total number of ids and those no Rust test names. The checker's own tests are not evidence.
pub fn missing(root: &Path) -> Result<(usize, Vec<String>), String> {
    // All Rust sources in one string: an id is covered when any of them names it
    let ids = source_ids(root)?;
    let mut sources = String::new();
    for path in rust_files(root).map_err(|e| e.to_string())? {
        if !path.starts_with(root.join("xtask")) {
            sources.push_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?);
        }
    }
    // What no source names is what is still to port
    let total = ids.len();
    Ok((total, ids.into_iter().filter(|id| !names(&sources, id)).collect()))
}
