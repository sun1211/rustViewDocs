//! Bitmap cache keys (`$SRC` `services/render-service.ts`, `key`).

use vd_contracts::RectPt;

/// Document, page, exact scale, tile and view hash (paper, markup and mode change the pixels); `step` is a slide's
/// click step. The key starts with `"<doc>:"`, so one document's entries can be dropped by prefix.
#[must_use]
pub fn cache_key(
    doc_id: &str,
    index: u32,
    scale: f64,
    view_hash: &str,
    tile: Option<&RectPt>,
    step: Option<u32>,
) -> String {
    todo!()
}
