//! Vector paths: anchors with handles to the engine's path type, bounds, and the helpers lowering and live objects share.
// Ported: $SRC packages/engine-ts/src/vector/paths.ts
// Engine: $VECTORCRAFT geom::path (SubPath::segment, PathData::to_bezpath)

use vd_engine_pdf::geometry::{Matrix, PdfPath, Verb, apply_matrix};

use crate::model::{BoxPt, VAnchor, VPath, VSubPath};

/// `Math.min`: NaN wins.
pub(crate) fn low(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// `Math.max`: NaN wins.
pub(crate) fn high(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// Whether a segment has no handles (a straight line).
fn is_straight(a: &VAnchor, b: &VAnchor) -> bool {
    a.ox == a.x && a.oy == a.y && b.ix == b.x && b.iy == b.y
}

/// The pairs of neighbouring anchors; a closed subpath adds the segment back to the start.
pub(crate) fn segments(sp: &VSubPath) -> impl Iterator<Item = (&VAnchor, &VAnchor)> {
    let n = sp.anchors.len();
    let count = if sp.closed { n } else { n.saturating_sub(1) };
    sp.anchors.iter().zip(sp.anchors.iter().cycle().skip(1)).take(count)
}

/// Adds one subpath to a path, moving every point through `m`.
fn add_sub_path(out: &mut PdfPath, sp: &VSubPath, m: &Matrix) {
    // An empty subpath adds nothing
    let Some(first) = sp.anchors.first() else { return };
    let (x, y) = apply_matrix(m, first.x, first.y);
    out.move_to(x, y);
    for (a, b) in segments(sp) {
        let (x, y) = apply_matrix(m, b.x, b.y);
        if is_straight(a, b) {
            out.line_to(x, y);
            continue;
        }
        // The first anchor's outgoing handle and the second's incoming one
        let (c1, c2) = (apply_matrix(m, a.ox, a.oy), apply_matrix(m, b.ix, b.iy));
        out.curve_to(c1.0, c1.1, c2.0, c2.1, x, y);
    }
    if sp.closed {
        out.close();
    }
}

/// The path under a matrix (document space to page space).
#[must_use]
pub fn to_pdf_path(p: &VPath, m: &Matrix) -> PdfPath {
    let mut out = PdfPath::default();
    // Subpaths follow one another in one path
    for sp in &p.subpaths {
        add_sub_path(&mut out, sp, m);
    }
    out
}

/// Bounds of a path (anchors and sampled curve points) under a matrix; `None` when empty.
#[must_use]
pub fn path_bounds(p: &VPath, m: &Matrix) -> Option<BoxPt> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    // Comparisons, not min and max: a NaN leaves the box as it is
    let mut add = |x: f64, y: f64| {
        // Measured after the matrix
        let (px, py) = apply_matrix(m, x, y);
        let [x0, y0, x1, y1] = &mut b;
        if px < *x0 {
            *x0 = px;
        }
        if px > *x1 {
            *x1 = px;
        }
        if py < *y0 {
            *y0 = py;
        }
        if py > *y1 {
            *y1 = py;
        }
    };
    // Anchors, and curves by sampling
    for sp in &p.subpaths {
        if let Some(first) = sp.anchors.first() {
            add(first.x, first.y);
        }
        for (a, b) in segments(sp) {
            if is_straight(a, b) {
                add(b.x, b.y);
                continue;
            }
            // Twelve points along the cubic
            for k in 1..=12u32 {
                let (x, y) = cubic_at(a, b, f64::from(k) / 12.0);
                add(x, y);
            }
        }
    }
    let [x0, y0, x1, y1] = b;
    // No point seen leaves the box inside out
    (x0 <= x1 && y0 <= y1).then_some(b)
}

/// The point at `t` of the cubic between two anchors.
pub(crate) fn cubic_at(a: &VAnchor, b: &VAnchor, t: f64) -> (f64, f64) {
    // Bernstein form
    let u = 1.0 - t;
    (
        u * u * u * a.x + 3.0 * u * u * t * a.ox + 3.0 * u * t * t * b.ix + t * t * t * b.x,
        u * u * u * a.y + 3.0 * u * u * t * a.oy + 3.0 * u * t * t * b.iy + t * t * t * b.y,
    )
}

/// A path with every point (anchors and handles) moved by `f`.
#[must_use]
pub fn map_path(p: &VPath, f: impl Fn(f64, f64) -> (f64, f64)) -> VPath {
    // Handles move with their point, so curves bend with it
    let anchor = |a: &VAnchor| {
        let ((x, y), (ix, iy), (ox, oy)) = (f(a.x, a.y), f(a.ix, a.iy), f(a.ox, a.oy));
        VAnchor { x, y, ix, iy, ox, oy }
    };
    let sub = |sp: &VSubPath| VSubPath { closed: sp.closed, anchors: sp.anchors.iter().map(anchor).collect() };
    VPath { subpaths: p.subpaths.iter().map(sub).collect() }
}

/// A closing segment: a last anchor on the start point is merged into the first, its incoming handle moving there.
fn close_sub_path(cur: &mut VSubPath) {
    cur.closed = true;
    // One anchor has no closing segment to merge
    if cur.anchors.len() < 2 {
        return;
    }
    let (Some(&first), Some(&end)) = (cur.anchors.first(), cur.anchors.last()) else { return };
    // Outlines repeat the start point before closing
    if (end.x - first.x).abs() < 1e-9 && (end.y - first.y).abs() < 1e-9 {
        cur.anchors.pop();
        if let Some(start) = cur.anchors.first_mut() {
            (start.ix, start.iy) = (end.ix, end.iy);
        }
    }
}

/// A display-list path as anchors with handles (glyph outlines become paths a warp can bend).
#[must_use]
pub fn from_pdf_path(p: &PdfPath) -> VPath {
    let mut subpaths: Vec<VSubPath> = Vec::new();
    // Coordinates come in pairs, taken in verb order
    let mut points = p.coords().as_chunks::<2>().0.iter().map(|&[x, y]| (x, y));
    let mut next = || points.next().unwrap_or_default();
    // An anchor without handles
    let plain = |(x, y): (f64, f64)| VAnchor { x, y, ix: x, iy: y, ox: x, oy: y };
    for verb in p.verbs() {
        // A move starts a subpath, a line adds a plain anchor, a curve sets the handles of both its ends
        match verb {
            Verb::Move => subpaths.push(VSubPath { anchors: vec![plain(next())], closed: false }),
            Verb::Line => {
                let at = next();
                if let Some(cur) = subpaths.last_mut() {
                    cur.anchors.push(plain(at));
                }
            }
            Verb::Curve => {
                let (c1, c2, to) = (next(), next(), next());
                if let Some(cur) = subpaths.last_mut() {
                    if let Some(last) = cur.anchors.last_mut() {
                        (last.ox, last.oy) = c1;
                    }
                    cur.anchors.push(VAnchor { ix: c2.0, iy: c2.1, ..plain(to) });
                }
            }
            // Closing merges a repeated start point
            Verb::Close => {
                if let Some(cur) = subpaths.last_mut() {
                    close_sub_path(cur);
                }
            }
        }
    }
    VPath { subpaths }
}

/// Union of two optional boxes.
#[must_use]
pub fn union_box(a: Option<BoxPt>, b: Option<BoxPt>) -> Option<BoxPt> {
    // A missing box leaves the other as it is
    match (a, b) {
        (Some([a0, a1, a2, a3]), Some([b0, b1, b2, b3])) => {
            Some([low(a0, b0), low(a1, b1), high(a2, b2), high(a3, b3)])
        }
        (a, b) => a.or(b),
    }
}
