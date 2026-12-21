//! Finding the Rust sources a check reads.

use std::path::{Path, PathBuf};

/// Top folders that hold workspace crates (ARCHITECTURE Appendix A). `apps/` also holds the TypeScript apps, which
/// have no `.rs` files, so they cost a directory walk only.
pub const SOURCE_ROOTS: &[&str] = &["crates", "engine", "libs", "features", "apps", "tools", "xtask"];

/// Every `.rs` file under `root`'s source folders, sorted so the output of a check is stable.
pub fn rust_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    // Only folders that exist: a fixture tree in a test has some of them
    for top in SOURCE_ROOTS.iter().map(|top| root.join(top)).filter(|path| path.is_dir()) {
        walk(&top, &mut found)?;
    }
    found.sort();
    Ok(found)
}

/// Adds the `.rs` files below `dir`, skipping build output and third-party packages.
fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        // One entry at a time: recurse into folders, keep Rust files
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        // A symlink is not followed: node_modules links back into the repository
        if entry.file_type()?.is_dir() {
            if name != "target" && name != "node_modules" {
                walk(&path, found)?;
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
    Ok(())
}
