//! Matrices and paths for the PDF interpreter. All matrices are PDF-style [a b c d e f] with x' = a·x + c·y + e,
//! y' = b·x + d·y + f. A path stores verbs over one coordinate array; the rasteriser flattens them at the render scale.
// Ported: $SRC packages/engine-ts/src/pdf/geometry.ts
// Engine: $PDFCRAFT hayro-interpret interpret/path.rs (kurbo BezPath), util.rs (Affine)

use vd_engine_base::js;
use vd_engine_base::raster::path::Polyline;

/// A PDF transformation matrix [a, b, c, d, e, f].
pub type Matrix = [f64; 6];

/// The identity matrix.
pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// The product `m · n`: apply `m` first, then `n` (PDF's row-vector convention: p' = p · m · n).
#[must_use]
pub fn multiply(m: &Matrix, n: &Matrix) -> Matrix {
    let [a, b, c, d, e, f] = *m;
    let [na, nb, nc, nd, ne, nf] = *n;
    [a * na + b * nc, a * nb + b * nd, c * na + d * nc, c * nb + d * nd, e * na + f * nc + ne, e * nb + f * nd + nf]
}

/// Applies a matrix to a point.
#[must_use]
pub fn apply_matrix(m: &Matrix, x: f64, y: f64) -> (f64, f64) {
    let [a, b, c, d, e, f] = *m;
    (a * x + c * y + e, b * x + d * y + f)
}

/// The inverse, `None` when the matrix is collapsed.
#[must_use]
pub fn invert_matrix(m: &Matrix) -> Option<Matrix> {
    let [a, b, c, d, e, f] = *m;
    // A zero or non-finite determinant has no inverse
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    Some([d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det])
}

/// Mean scale factor (square root of the absolute determinant): the width a stroke gets under the matrix.
#[must_use]
pub fn mean_scale(m: &Matrix) -> f64 {
    let [a, b, c, d, ..] = *m;
    let s = (a * d - b * c).abs().sqrt();
    if s.is_finite() { s } else { 1.0 }
}

/// A path verb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Move,
    Line,
    Curve,
    Close,
}

/// Most verbs one path may hold (a hostile page could draw a billion segments).
pub const MAX_PATH_VERBS: usize = 2_000_000;

/// A path: verbs plus their coordinates (move and line take 2, curve 6, close 0).
#[derive(Clone, Debug, Default)]
pub struct PdfPath {
    verbs: Vec<Verb>,
    coords: Vec<f64>,
}

/// Whether two coordinates of a rectangle's edge count as equal.
const RECT_EPSILON: f64 = 1e-6;

impl PdfPath {
    /// Adds a verb and its points, up to the cap.
    fn push(&mut self, verb: Verb, points: &[f64]) {
        // Verbs past the cap are dropped with their points
        if self.verbs.len() < MAX_PATH_VERBS {
            self.verbs.push(verb);
            self.coords.extend_from_slice(points);
        }
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        self.push(Verb::Move, &[x, y]);
    }

    pub fn line_to(&mut self, x: f64, y: f64) {
        self.push(Verb::Line, &[x, y]);
    }

    /// Adds a cubic Bézier.
    pub fn curve_to(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64) {
        self.push(Verb::Curve, &[x1, y1, x2, y2, x3, y3]);
    }

    /// Closes the current subpath.
    pub fn close(&mut self) {
        self.push(Verb::Close, &[]);
    }

    #[must_use]
    pub fn verbs(&self) -> &[Verb] {
        &self.verbs
    }

    #[must_use]
    pub fn coords(&self) -> &[f64] {
        &self.coords
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    /// The points as pairs.
    fn points(&self) -> impl Iterator<Item = (f64, f64)> {
        self.coords.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y))
    }

    /// A copy with every point transformed by `m`.
    #[must_use]
    pub fn transform(&self, m: &Matrix) -> Self {
        let coords = self.points().flat_map(|(x, y)| <[f64; 2]>::from(apply_matrix(m, x, y))).collect();
        Self { verbs: self.verbs.clone(), coords }
    }

    /// Appends every subpath of `other`; verbs past the path limit are left out.
    pub fn append(&mut self, other: &Self) {
        let mut points = other.points();
        // Verbs and points were pushed together, so the points never run out early
        for verb in &other.verbs {
            // The next point of the other path
            let mut next = || points.next().unwrap_or_default();
            match verb {
                Verb::Move => {
                    let (x, y) = next();
                    self.move_to(x, y);
                }
                Verb::Line => {
                    let (x, y) = next();
                    self.line_to(x, y);
                }
                // A cubic takes three points
                Verb::Curve => {
                    let ((x1, y1), (x2, y2), (x, y)) = (next(), next(), next());
                    self.curve_to(x1, y1, x2, y2, x, y);
                }
                Verb::Close => self.close(),
            }
        }
    }

    /// Axis-aligned bounds of all points (control points included, which bound the curves): [x0, y0, x1, y1].
    #[must_use]
    pub fn bounds(&self) -> Option<[f64; 4]> {
        // An empty path has no bounds
        if self.coords.is_empty() {
            return None;
        }
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for (x, y) in self.points() {
            let [x0, y0, x1, y1] = &mut b;
            // Comparisons, not min and max: a NaN leaves the bounds as they are, as in $SRC
            if x < *x0 {
                *x0 = x;
            }
            if x > *x1 {
                *x1 = x;
            }
            if y < *y0 {
                *y0 = y;
            }
            if y > *y1 {
                *y1 = y;
            }
        }
        // Any infinity left over means there is no usable box
        b.iter().sum::<f64>().is_finite().then_some(b)
    }

    /// The box, when the path is one axis-aligned rectangle (a `re` operator, or four lines forming one).
    #[must_use]
    pub fn as_rect(&self) -> Option<[f64; 4]> {
        // Accept M L L L (L) Z with 4 or 5 points
        let count = |v: Verb| self.verbs.iter().filter(|&&x| x == v).count();
        let lines = count(Verb::Line);
        let one_move = self.verbs.first() == Some(&Verb::Move) && count(Verb::Move) == 1;
        if !one_move || count(Verb::Curve) > 0 || !(3..=4).contains(&lines) {
            return None;
        }
        let mut points: Vec<(f64, f64)> = self.points().collect();
        // Closing point repeated: drop it
        if points.len() == 5 && points.first() == points.last() {
            points.pop();
        }
        // Exactly four distinct corners are left
        let corners: [(f64, f64); 4] = points.as_slice().try_into().ok()?;
        // Each edge is horizontal (ends share y) or vertical (ends share x), alternating
        let next = corners.iter().cycle().skip(1);
        let edges: Vec<Option<bool>> = corners
            .iter()
            .zip(next)
            .map(|(a, b)| {
                if (a.1 - b.1).abs() < RECT_EPSILON {
                    Some(true)
                } else if (a.0 - b.0).abs() < RECT_EPSILON {
                    Some(false)
                } else {
                    None
                }
            })
            .collect();
        let first_slanted = edges.first().is_none_or(Option::is_none);
        if first_slanted || edges.windows(2).any(|w| w.first() == w.last()) {
            return None;
        }
        // The box is the extreme of the four corners
        let xs = corners.map(|p| p.0);
        let ys = corners.map(|p| p.1);
        let low = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
        let high = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
        Some([low(xs), low(ys), high(xs), high(ys)])
    }

    /// Flattens to polylines in device space: `m` maps the path to device pixels; curves are subdivided by their
    /// device-space length. Open subpaths are returned with `closed: false` (fills close them implicitly).
    #[must_use]
    pub fn flatten(&self, m: &Matrix) -> Vec<Polyline> {
        let mut out = Vec::new();
        let mut cur: Vec<f64> = Vec::new();
        let (mut cx, mut cy, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
        let mut points = self.points().map(|(x, y)| apply_matrix(m, x, y));
        // Verbs and points were pushed together, so the points never run out early
        let mut next = || points.next().unwrap_or((0.0, 0.0));
        // A polyline needs at least two points to draw anything (a closed one may be a single point)
        let flush = |cur: &mut Vec<f64>, out: &mut Vec<Polyline>, closed: bool| {
            let pts = std::mem::take(cur);
            if pts.len() >= 4 || (closed && pts.len() >= 2) {
                out.push(Polyline { pts, closed });
            }
        };
        // Walk the verbs; every point goes through the matrix as it is emitted
        for verb in &self.verbs {
            match verb {
                Verb::Move => {
                    flush(&mut cur, &mut out, false);
                    (cx, cy) = next();
                    (sx, sy) = (cx, cy);
                    cur.extend([cx, cy]);
                }
                Verb::Line => {
                    let (x, y) = next();
                    // A segment after a close starts a new subpath at the current point
                    if cur.is_empty() {
                        cur.extend([cx, cy]);
                    }
                    cur.extend([x, y]);
                    (cx, cy) = (x, y);
                }
                Verb::Curve => {
                    let ((x1, y1), (x2, y2), (x3, y3)) = (next(), next(), next());
                    if cur.is_empty() {
                        cur.extend([cx, cy]);
                    }
                    flatten_curve(&mut cur, [(cx, cy), (x1, y1), (x2, y2), (x3, y3)]);
                    (cx, cy) = (x3, y3);
                }
                // The subpath ends and the current point returns to its start
                Verb::Close => {
                    flush(&mut cur, &mut out, true);
                    (cx, cy) = (sx, sy);
                }
            }
        }
        // The last subpath may still be open
        flush(&mut cur, &mut out, false);
        out
    }
}

/// Appends the points of one cubic (without its start).
fn flatten_curve(out: &mut Vec<f64>, [(cx, cy), (x1, y1), (x2, y2), (x3, y3)]: [(f64, f64); 4]) {
    // About one segment per 3 device pixels of control-polygon length, bounded so a hostile curve stays cheap
    let len = js::hypot(x1 - cx, y1 - cy) + js::hypot(x2 - x1, y2 - y1) + js::hypot(x3 - x2, y3 - y2);
    let steps = (len / 3.0).ceil().clamp(2.0, 48.0);
    // A NaN length gives no steps, as the JavaScript loop would
    let n = if steps.is_nan() { 0 } else { steps as u32 };
    for k in 1..=n {
        let s = f64::from(k) / steps;
        let u = 1.0 - s;
        out.push(u * u * u * cx + 3.0 * u * u * s * x1 + 3.0 * u * s * s * x2 + s * s * s * x3);
        out.push(u * u * u * cy + 3.0 * u * u * s * y1 + 3.0 * u * s * s * y2 + s * s * s * y3);
    }
}
