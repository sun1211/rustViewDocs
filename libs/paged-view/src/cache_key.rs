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
    // Tiles differ by their corner; one decimal of a point is finer than any tile
    let tile = tile.map(|t| format!("@{:.1},{:.1}", t.x, t.y)).unwrap_or_default();
    // Steps of one slide are different pictures
    let step = step.map(|s| format!("#{s}")).unwrap_or_default();
    format!("{doc_id}:{index}:{scale:.6}:{view_hash}{tile}{step}")
}
