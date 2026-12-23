//! Gradients of vector art as shading functions: stop and midpoint sampling (padded at both ends), the fit of an unplaced
//! gradient to the object's box at an angle, linear and radial geometry (aspect squash, focal point).
// Ported: $SRC packages/engine-ts/src/vector/gradient.ts
// Engine: $VECTORCRAFT color::gradient (Gradient::sample, GradientGeom::{fit, radial_squash}), render::paint::set_paint

use std::sync::Arc;

use vd_engine_base::js;
use vd_engine_pdf::display::{ColorAt, FunctionShading, Rgb};

use crate::color::{Rgb01, mix_colors};
use crate::model::{BoxPt, GradientKind, VGeom, VGradient, VStop};
use crate::paths::high;

/// Entries of the colour lookup table of a gradient.
pub const LUT: u32 = 2048;

/// The colour and opacity at `t` between two stops, through the first one's midpoint.
fn between(a: &VStop, b: &VStop, t: f64, perceptual: bool) -> (Rgb01, f64) {
    let span = high(1e-6, b.offset - a.offset);
    let u = (t - a.offset) / span;
    let m = a.midpoint.clamp(0.01, 0.99);
    // `mid` maps to the half-way mix
    let v = if u < m { (0.5 * u) / m } else { 0.5 + (0.5 * (u - m)) / (1.0 - m) };
    (mix_colors(a.color, b.color, v, perceptual), a.opacity + (b.opacity - a.opacity) * v)
}

/// The stops by offset; equal offsets keep their order and make a hard edge.
#[must_use]
pub fn sorted_stops(stops: &[VStop]) -> Arc<[VStop]> {
    let mut out = stops.to_vec();
    out.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
    out.into()
}

/// The colour and opacity at `t` over stops already sorted: before the first and after the last the end colours hold.
#[must_use]
pub fn sample_sorted(stops: &[VStop], t: f64, perceptual: bool) -> (Rgb01, f64) {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else { return ([0.0; 3], 1.0) };
    // Before the first stop (and for NaN) its colour holds
    if t.is_nan() || t <= first.offset {
        return (first.color, first.opacity);
    }
    // The first pair whose end offset reaches t, found by halving
    let end = stops.partition_point(|s| s.offset < t).max(1);
    match (stops.get(end.saturating_sub(1)), stops.get(end)) {
        (Some(a), Some(b)) => between(a, b, t, perceptual),
        _ => (last.color, last.opacity),
    }
}

/// One table entry: red, green and blue in 0..255 and alpha 0..1, held as 32-bit floats.
fn entry_at(stops: &[VStop], i: u32, perceptual: bool) -> [f32; 4] {
    let (c, a) = sample_sorted(stops, f64::from(i) / f64::from(LUT - 1), perceptual);
    let [r, g, b] = c.map(|x| (x * 255.0) as f32);
    [r, g, b, a as f32]
}

/// The whole lookup table.
#[must_use]
pub fn table(stops: &[VStop], perceptual: bool) -> Vec<[f32; 4]> {
    (0..LUT).map(|i| entry_at(stops, i, perceptual)).collect()
}

/// Sorted stops with their table when one is kept; without it each entry is computed as asked, with the same result.
#[derive(Clone)]
pub struct Ramp {
    pub stops: Arc<[VStop]>,
    pub table: Option<Arc<Vec<[f32; 4]>>>,
    pub perceptual: bool,
}

impl Ramp {
    /// Colour and coverage at `t`, padded at both ends.
    fn at(&self, t: f64) -> (Rgb, f64) {
        let last = f64::from(LUT - 1);
        // The nearest table entry, ends padded
        let i = if t.is_finite() { js::round(t * last).clamp(0.0, last) as u32 } else { 0 };
        let entry = match &self.table {
            Some(table) => table.get(i as usize).copied().unwrap_or_default(),
            None => entry_at(&self.stops, i, self.perceptual),
        };
        let [r, g, b, a] = entry;
        // The display list takes whole levels
        let rgb = [r, g, b].map(|x| js::round(f64::from(x)).clamp(0.0, 255.0) as u8);
        (rgb, f64::from(a))
    }
}

/// The placement of an unplaced gradient over a box: a linear one spans it through the centre along `angle` degrees.
#[must_use]
pub fn fit_geom(kind: GradientKind, [x0, y0, x1, y1]: BoxPt, angle: f64) -> VGeom {
    let (w, h, cx, cy) = (x1 - x0, y1 - y0, (x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // Counter-clockwise degrees with y down
    let a = (angle * std::f64::consts::PI) / 180.0;
    let (dx, dy) = (js::cos(a), -js::sin(a));
    if kind == GradientKind::Radial {
        let r = high(w, h) / 2.0;
        return VGeom { sx: cx, sy: cy, ex: cx + dx * r, ey: cy + dy * r, aspect: 1.0, focal: None };
    }
    // The box corners projected on the direction cover the box
    let half = (w * dx.abs() + h * dy.abs()) / 2.0;
    VGeom { sx: cx - dx * half, sy: cy - dy * half, ex: cx + dx * half, ey: cy + dy * half, aspect: 1.0, focal: None }
}

fn shading(color_at: ColorAt) -> FunctionShading {
    FunctionShading { color_at, bbox: None, background: None }
}

/// The colour function of a radial gradient with a focal point: the ray from the focal point through the pixel meets the
/// unit circle at distance d, and t is |pixel − focal| / d.
fn focal_at(ramp: Ramp, local: impl Fn(f64, f64) -> (f64, f64) + Send + Sync + 'static, focal: (f64, f64)) -> ColorAt {
    let (fx, fy) = local(focal.0, focal.1);
    // The focal point is kept inside the circle
    let fr = js::hypot(fx, fy);
    let k = if fr > 0.99 { 0.99 / fr } else { 1.0 };
    let (f0, f1) = (fx * k, fy * k);
    Box::new(move |x, y| {
        let (a, b) = local(x, y);
        let (dx, dy) = (a - f0, b - f1);
        // On the focal point itself the first colour shows
        let dd = js::hypot(dx, dy);
        if dd < 1e-12 {
            return ramp.at(0.0);
        }
        // Where the ray from the focal point leaves the unit circle
        let (ex, ey) = (dx / dd, dy / dd);
        let (half_b, c) = (f0 * ex + f1 * ey, f0 * f0 + f1 * f1 - 1.0);
        let d = -half_b + high(0.0, half_b * half_b - c).sqrt();
        ramp.at(if d > 1e-12 { dd / d } else { 1.0 })
    })
}

/// A shading function (in the object's own space) for a gradient with the given placement; the ends pad.
#[must_use]
pub fn gradient_shading(kind: GradientKind, ramp: Ramp, geom: VGeom) -> FunctionShading {
    let (sx, sy, vx, vy) = (geom.sx, geom.sy, geom.ex - geom.sx, geom.ey - geom.sy);
    let len = js::hypot(vx, vy);
    // A gradient without extent paints its last colour
    if len < 1e-9 {
        return shading(Box::new(move |_, _| ramp.at(1.0)));
    }
    if kind != GradientKind::Radial {
        // Linear: the projection of the point on the vector, as a fraction of its length
        return shading(Box::new(move |x, y| ramp.at(((x - sx) * vx + (y - sy) * vy) / (len * len))));
    }
    let (ux, uy, aspect) = (vx / len, vy / len, high(1e-3, geom.aspect));
    // Coordinates along and across the vector, the squashed axis stretched back
    let local = move |x: f64, y: f64| {
        let (px, py) = (x - sx, y - sy);
        ((px * ux + py * uy) / len, (-px * uy + py * ux) / (len * aspect))
    };
    match geom.focal {
        Some(focal) => shading(focal_at(ramp, local, focal)),
        None => shading(Box::new(move |x, y| {
            let (a, b) = local(x, y);
            ramp.at(js::hypot(a, b))
        })),
    }
}

/// The ramp of a gradient, with its table when `keep` is true.
#[must_use]
pub fn ramp_of(g: &VGradient, keep: bool) -> Ramp {
    let stops = sorted_stops(&g.stops);
    let table = keep.then(|| Arc::new(table(&stops, g.perceptual)));
    Ramp { stops, table, perceptual: g.perceptual }
}
