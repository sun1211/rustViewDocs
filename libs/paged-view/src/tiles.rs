//! Tile plan for high zoom: only the visible part of a page is rendered, in fixed tiles (`$SRC`
//! `render-plan/tiles.ts`).

use vd_contracts::RectPt;

/// Tile edge in device pixels.
pub const TILE_PX: f64 = 512.0;

/// The tiles (in page points) that cover the visible part of a page at `scale` device px per point.
#[must_use]
pub fn plan_tiles(page_width_pt: f64, page_height_pt: f64, visible: RectPt, scale: f64) -> Vec<RectPt> {
    todo!()
}

/// True when a whole-page bitmap would exceed the side limit and tiles are needed.
#[must_use]
pub fn needs_tiles(page_width_pt: f64, page_height_pt: f64, scale: f64, max_bitmap_side: u32) -> bool {
    todo!()
}
