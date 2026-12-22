//! Tile plan for high zoom: only the visible part of a page is rendered, in fixed tiles (`$SRC`
//! `render-plan/tiles.ts`).

use vd_contracts::RectPt;

/// Tile edge in device pixels.
pub const TILE_PX: f64 = 512.0;

/// The tiles (in page points) that cover the visible part of a page at `scale` device px per point.
#[must_use]
pub fn plan_tiles(page_width_pt: f64, page_height_pt: f64, visible: RectPt, scale: f64) -> Vec<RectPt> {
    // A scale that is not a positive number has no tile size, and a walk with it would not end
    if !(scale.is_finite() && scale > 0.0) {
        return Vec::new();
    }
    // A tile is TILE_PX device pixels on a side, so it shrinks in points as the scale grows
    let t = TILE_PX / scale;
    // Clip the visible rectangle to the page
    let (x0, y0) = (visible.x.max(0.0), visible.y.max(0.0));
    let x1 = page_width_pt.min(visible.x + visible.w);
    let y1 = page_height_pt.min(visible.y + visible.h);
    let mut out = Vec::new();
    if x1 <= x0 || y1 <= y0 {
        return out;
    }
    // Snapped to the tile grid, so tiles are reused while scrolling
    let mut ty = (y0 / t).floor();
    while ty * t < y1 {
        let mut tx = (x0 / t).floor();
        while tx * t < x1 {
            // The last tile of a row or column ends at the page edge
            let (x, y) = (tx * t, ty * t);
            out.push(RectPt { x, y, w: t.min(page_width_pt - x), h: t.min(page_height_pt - y) });
            tx += 1.0;
        }
        ty += 1.0;
    }
    out
}

/// True when a whole-page bitmap would exceed the side limit and tiles are needed.
#[must_use]
pub fn needs_tiles(page_width_pt: f64, page_height_pt: f64, scale: f64, max_bitmap_side: u32) -> bool {
    // The engine rounds up, so the check does too
    let max = f64::from(max_bitmap_side);
    (page_width_pt * scale).ceil() > max || (page_height_pt * scale).ceil() > max
}
