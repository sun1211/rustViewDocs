//! Paths from outside: a command line, a drop, a second start of the app.
// Ported: $SRC apps/desktop/src/main/file-gateway.ts (filterOpenablePaths)

use std::path::Path;

use vd_formats::format_for_extension;

/// Most files one drop or command line opens.
const MAX_PATHS: usize = 64;

/// The paths that are absolute and end like a document, at most 64. Formats the viewer knows but does not read pass, so
/// the user is told what to do about them.
#[must_use]
pub fn openable_paths(paths: &[String]) -> Vec<String> {
    let is_openable = |path: &&String| {
        let path = Path::new(path);
        // A path from the root of a drive counts as absolute, as in `$SRC`; one relative to a folder never does
        path.has_root() && path.extension().is_some_and(|ext| is_known(&ext.to_string_lossy()))
    };
    paths.iter().filter(is_openable).take(MAX_PATHS).cloned().collect()
}

fn is_known(extension: &str) -> bool {
    format_for_extension(&format!(".{extension}")).is_some()
}

/// The last part of a path: all of it that is ever shown.
pub(crate) fn name_of(path: &str) -> String {
    Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned()
}
