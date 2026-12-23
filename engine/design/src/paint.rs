//! Gradients as display-list shadings: through the unit handle frame of the node's box (from, to, width), sampled by a
//! lookup table.
// Ported: $SRC packages/engine-ts/src/design/paint.ts
// Engine: $FIGCRAFT render::paint (prepare, handle_frame), color::sample_sorted

use std::sync::Arc;

use vd_engine_base::js;
use vd_engine_pdf::display::FunctionShading;

use crate::model::{DColor, GradientKind};

/// Entries of a gradient's colour table.
const LUT: usize = 1024;

/// Colour (0..255) and alpha as the table holds them.
type Entry = [f32; 4];

/// The stops of one paint sorted by position, with its opacity and, for the first gradients of a screen, the table.
pub(crate) struct Ramp {
    stops: Vec<(f64, DColor)>,
    opacity: f64,
    table: Option<Vec<Entry>>,
}

impl Ramp {
    /// `keep` makes the table now; without it each colour is worked out as it is painted, with the same result.
    pub(crate) fn new(stops: &[(f64, DColor)], opacity: f64, keep: bool) -> Self {
        let mut stops = stops.to_vec();
        // A stable sort: stops at one position keep the file's order
        stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut ramp = Self { stops, opacity, table: None };
        ramp.table = keep.then(|| (0..LUT).map(|i| ramp.entry(i)).collect());
        ramp
    }

    /// The colour at `t`: the ends hold, between two stops each channel is mixed.
    fn sample(&self, t: f64) -> [f64; 4] {
        // No stops is transparent
        let as_bytes = |c: DColor| [c.r * 255.0, c.g * 255.0, c.b * 255.0, c.a];
        let (Some(first), Some(last)) = (self.stops.first(), self.stops.last()) else { return [0.0; 4] };
        if t <= first.0 {
            return as_bytes(first.1);
        }
        if t >= last.0 {
            return as_bytes(last.1);
        }
        // The first pair whose right stop is at or past t
        let right = self.stops.partition_point(|s| s.0 < t).max(1);
        let pair = self.stops.get(right.saturating_sub(1)).zip(self.stops.get(right));
        let Some((&(p, a), &(q, b))) = pair else { return as_bytes(last.1) };
        let u = (t - p) / (q - p).max(1e-9);
        let mix = |x: f64, y: f64| x + (y - x) * u;
        [mix(a.r, b.r) * 255.0, mix(a.g, b.g) * 255.0, mix(a.b, b.b) * 255.0, mix(a.a, b.a)]
    }

    /// One entry of the table: single precision, the alpha with the paint's opacity.
    fn entry(&self, i: usize) -> Entry {
        let [r, g, b, a] = self.sample(i as f64 / (LUT - 1) as f64);
        [r as f32, g as f32, b as f32, (a * self.opacity) as f32]
    }

    /// The colour and alpha of the entry nearest `t`.
    fn at(&self, t: f64) -> ([f64; 3], f64) {
        // A position that is not finite takes the first entry
        let i = if t.is_finite() { js::round(t * (LUT - 1) as f64).clamp(0.0, (LUT - 1) as f64) as usize } else { 0 };
        let kept = self.table.as_ref().and_then(|table| table.get(i).copied());
        let [r, g, b, a] = kept.unwrap_or_else(|| self.entry(i));
        ([f64::from(r), f64::from(g), f64::from(b)], f64::from(a))
    }
}

/// A shading in the node's space (units, y down) for a gradient on a `w` × `h` box. A frame of no size paints the last
/// stop.
pub(crate) fn gradient_shading(
    ramp: Arc<Ramp>,
    kind: GradientKind,
    [from, to, width]: [(f64, f64); 3],
    (w, h): (f64, f64),
) -> FunctionShading {
    // The handle frame: unit (u, v) = from + u · (to − from) + v · (width − from), the handles in fractions of the box
    let (fx, fy) = (from.0 * w, from.1 * h);
    let (ux, uy) = (to.0 * w - fx, to.1 * h - fy);
    let (vx, vy) = (width.0 * w - fx, width.1 * h - fy);
    let det = ux * vy - uy * vx;
    let shading = |color_at| FunctionShading { color_at, bbox: None, background: None };
    // The frame has no area when the handles coincide or are in line
    if det.abs() < 1e-12 {
        return shading(Box::new(move |_, _| ramp.at(1.0)));
    }
    // The inverse of the frame applied to a node-space point
    let unit = move |x: f64, y: f64| {
        let (px, py) = (x - fx, y - fy);
        ((px * vy - py * vx) / det, (-px * uy + py * ux) / det)
    };
    // Linear along u, radial by distance, angular by turn, diamond by the sum of the axes
    match kind {
        GradientKind::Linear => shading(Box::new(move |x, y| ramp.at(unit(x, y).0))),
        GradientKind::Radial => shading(Box::new(move |x, y| {
            let (u, v) = unit(x, y);
            ramp.at(js::hypot(u, v))
        })),
        GradientKind::Angular => shading(Box::new(move |x, y| {
            let (u, v) = unit(x, y);
            ramp.at(((js::atan2(v, u) / (2.0 * std::f64::consts::PI)) + 1.0) % 1.0)
        })),
        GradientKind::Diamond => shading(Box::new(move |x, y| {
            let (u, v) = unit(x, y);
            ramp.at(u.abs() + v.abs())
        })),
    }
}
