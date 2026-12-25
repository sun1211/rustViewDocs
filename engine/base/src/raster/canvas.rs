//! Anti-aliased polygon fill by signed area accumulation, strokes, pictures and masks into straight-alpha RGBA
//! (`$SRC` `raster/canvas.ts`). The `f32` accumulation and `f64` sums match the TypeScript types.

// Pixel loops over sizes that are checked first: indexes stay inside the buffers they were computed from
// A negated comparison is how NaN is turned away, as the TypeScript does it
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::neg_cmp_op_on_partial_ord)]

use vd_contracts::Bitmap;

use super::path::Polyline;
use super::reduce::{ReducedCopies, reduce_box};
use super::{jmax, jmin};
use crate::js;

/// Colour with channels 0..255 and alpha 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// Colour at a device pixel centre.
pub type Paint<'a> = dyn Fn(f64, f64) -> Rgba + 'a;

/// Largest accumulation buffer one fill may use.
const MAX_ACC: f64 = (64 * 1024 * 1024) as f64;
/// Largest canvas, in pixels (512 MiB of colour).
pub const MAX_CANVAS_PIXELS: usize = 128 * 1024 * 1024;
/// Most dashes one polyline may be cut into; `$SRC` has no limit and a line of huge length hangs it.
const MAX_DASHES: usize = 100_000;

/// "#rgb", "#rrggbb" or "#rrggbbaa"; a bad channel is 0.
#[must_use]
pub fn parse_color(c: &str, opacity: f64) -> Rgba {
    let mut h: Vec<char> = c.strip_prefix('#').unwrap_or(c).chars().collect();
    if h.len() == 3 {
        h = h.iter().flat_map(|&x| [x, x]).collect();
    }
    // As `parseInt`: the leading hex digits of the pair
    let channel = |i: usize| {
        let digits = h.iter().skip(i).take(2).map_while(|c| c.to_digit(16));
        f64::from(digits.fold(0, |value, d| value * 16 + d))
    };
    // Alpha comes from the eight digit form, times the caller's opacity
    let a = if h.len() >= 8 { channel(6) / 255.0 } else { 1.0 };
    Rgba { r: channel(0), g: channel(2), b: channel(4), a: a * opacity }
}

/// Coverage over a box of device pixels: clip paths and soft masks.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub x0: i64,
    pub y0: i64,
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

/// Painting is kept inside this box of device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// A separable blend function of backdrop and source, all 0..1.
pub type BlendFn = fn(f64, f64) -> f64;

/// How a picture is placed by [`Canvas::draw_image`].
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Fractions cut from the left, top, right and bottom of the source.
    pub crop: [f64; 4],
    pub opacity: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl Placement {
    /// The whole picture, opaque, in a box.
    #[must_use]
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h, crop: [0.0; 4], opacity: 1.0, flip_h: false, flip_v: false }
    }
}

/// The part of the canvas a polygon fill accumulated.
#[derive(Clone, Copy)]
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    stride: usize,
}

/// RGBA pixels, source-over in straight alpha.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    acc: Vec<f32>,
    pub clip_box: Option<ClipBox>,
    pub clip_mask: Option<Mask>,
    pub blend_fn: Option<BlendFn>,
}

/// The colour of the pixel before and its bytes. Most shapes have one colour, so it is rounded once and not for each pixel.
#[derive(Default)]
struct LastColour(Option<(Rgba, [u8; 4])>);

impl LastColour {
    /// The bytes of an opaque colour, as [`Canvas::blend_rgba`] stores them.
    fn bytes(&mut self, c: Rgba) -> [u8; 4] {
        match self.0 {
            // A NaN is never the same, so it is worked out again
            Some((last, bytes)) if last == c => bytes,
            _ => {
                // Kept for the pixels after it
                let bytes = opaque(c.r, c.g, c.b);
                self.0 = Some((c, bytes));
                bytes
            }
        }
    }
}

/// The bytes of an opaque pixel; `Uint8Array` wraps what is stored in it.
fn opaque(r: f64, g: f64, b: f64) -> [u8; 4] {
    let put = |v: f64| js::to_u8(js::round(v));
    [put(r), put(g), put(b), 255]
}

/// Coverage of one integrated row value: non-zero clamps the area, even-odd folds it so a double cover cancels.
fn coverage(sum: f64, even_odd: bool) -> f64 {
    if even_odd { (sum - 2.0 * js::round(sum / 2.0)).abs() } else { jmin(1.0, sum.abs()) }
}

impl Canvas {
    /// A canvas filled with `background`. A size above [`MAX_CANVAS_PIXELS`] gives an empty canvas.
    #[must_use]
    pub fn new(width: usize, height: usize, background: Option<Rgba>) -> Self {
        let pixels = width.checked_mul(height).filter(|&p| p <= MAX_CANVAS_PIXELS);
        let (width, height) = if pixels.is_some() { (width, height) } else { (0, 0) };
        // Starts transparent black
        let rgba = vec![0; width * height * 4];
        let mut c = Self { width, height, rgba, acc: Vec::new(), clip_box: None, clip_mask: None, blend_fn: None };
        // One pixel through the normal blend, copied over the whole canvas: the same bytes, much faster
        if let Some(background) = background
            && !c.rgba.is_empty()
        {
            c.blend(0, background, 1.0);
            let first = c.rgba.first_chunk::<4>().copied().unwrap_or_default();
            c.rgba.as_chunks_mut::<4>().0.fill(first);
        }
        c
    }

    /// No clip and no blend function: an opaque colour replaces the pixel.
    fn is_plain(&self) -> bool {
        self.clip_box.is_none() && self.clip_mask.is_none() && self.blend_fn.is_none()
    }

    /// [`Self::blend`] on a canvas that `is_plain` says something about, with the last colour at hand.
    fn blend_next(&mut self, index: usize, c: Rgba, cov: f64, is_plain: bool, last: &mut LastColour) {
        // Only what replaces the pixel; everything else is mixed with it
        if is_plain && c.a * cov == 1.0 {
            if let Some(d) = self.rgba.get_mut(index..).and_then(|rest| rest.first_chunk_mut::<4>()) {
                *d = last.bytes(c);
            }
            return;
        }
        // Clips, translucent colours and the soft edge of a shape
        self.blend(index, c, cov);
    }

    fn blend(&mut self, index: usize, c: Rgba, cov: f64) {
        self.blend_rgba(index, c.r, c.g, c.b, c.a * cov);
    }

    /// Source-over of one colour onto the pixel at byte offset `i`, honouring the clips and the blend function. Every
    /// paint goes through here.
    fn blend_rgba(&mut self, i: usize, r: f64, g: f64, b: f64, alpha: f64) {
        let mut sa = alpha;
        // Nothing to do when transparent; a NaN goes on, as in `$SRC`
        if sa <= 0.0 {
            return;
        }
        if self.clip_box.is_some() || self.clip_mask.is_some() {
            let pixel = i / 4;
            let (x, y) = (pixel % self.width.max(1), pixel / self.width.max(1));
            if let Some(cb) = self.clip_box {
                let (x, y) = (x as f64, y as f64);
                if x < cb.x0 || x >= cb.x1 || y < cb.y0 || y >= cb.y1 {
                    return;
                }
            }
            // The mask scales the coverage; outside its box nothing is painted
            if let Some(mask) = &self.clip_mask {
                let inside = |at: usize, from: i64, size: usize| {
                    let offset = i64::try_from(at).ok()?.checked_sub(from)?;
                    usize::try_from(offset).ok().filter(|&o| o < size)
                };
                let (Some(mx), Some(my)) = (inside(x, mask.x0, mask.w), inside(y, mask.y0, mask.h)) else { return };
                sa *= f64::from(mask.data.get(my * mask.w + mx).copied().unwrap_or(0)) / 255.0;
                if sa <= 0.0 {
                    return;
                }
            }
        }
        let blend_fn = self.blend_fn;
        let Some(d) = self.rgba.get_mut(i..).and_then(|rest| rest.first_chunk_mut::<4>()) else { return };
        // `Uint8Array` wraps what is stored in it
        let put = |v: f64| js::to_u8(js::round(v));
        // An opaque source replaces the backdrop: the general formula gives the same bytes
        if sa == 1.0 && blend_fn.is_none() {
            *d = opaque(r, g, b);
            return;
        }
        let [dr, dg, db, da] = d.map(f64::from);
        let da = da / 255.0;
        let (mut r, mut g, mut b) = (r, g, b);
        // A blend function mixes the source with the backdrop, weighted by the backdrop's alpha
        if let Some(mix) = blend_fn
            && da > 0.0
        {
            r = (1.0 - da) * r + da * 255.0 * mix(dr / 255.0, r / 255.0);
            g = (1.0 - da) * g + da * 255.0 * mix(dg / 255.0, g / 255.0);
            b = (1.0 - da) * b + da * 255.0 * mix(db / 255.0, b / 255.0);
        }
        let oa = sa + da * (1.0 - sa);
        // Colours mixed by their weight in the result, then the combined alpha
        let k = da * (1.0 - sa);
        *d = [put((r * sa + dr * k) / oa), put((g * sa + dg * k) / oa), put((b * sa + db * k) / oa), put(oa * 255.0)];
    }

    /// Composites a `w` × `h` layer at (x0, y0) with `opacity`, through the clips like any paint.
    pub fn draw_layer(&mut self, rgba: &[u8], x0: i64, y0: i64, w: usize, h: usize, opacity: f64) {
        // The part of the layer inside the canvas
        let range = |from: i64, size: usize, limit: usize| {
            let start = usize::try_from(-from).unwrap_or(0);
            let end = usize::try_from(limit as i64 - from).unwrap_or(0).min(size);
            start..end.max(start)
        };
        // Transparent pixels are skipped
        for y in range(y0, h, self.height) {
            for x in range(x0, w, self.width) {
                let Some(&[r, g, b, a]) = rgba.get((y * w + x) * 4..).and_then(|rest| rest.first_chunk::<4>()) else {
                    continue;
                };
                if a == 0 {
                    continue;
                }
                // Byte offset on the canvas
                let at = ((y as i64 + y0) as usize * self.width + (x as i64 + x0) as usize) * 4;
                let alpha = (f64::from(a) / 255.0) * opacity;
                self.blend_rgba(at, f64::from(r), f64::from(g), f64::from(b), alpha);
            }
        }
    }

    /// Accumulates the signed area of every edge over the clipped bounding box; `None` when nothing can be covered.
    fn accumulate(&mut self, polys: &[Polyline]) -> Option<Area> {
        let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
        let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        // First the box of every point
        for p in polys {
            for &[x, y] in p.pts.as_chunks::<2>().0 {
                // Plain comparisons, so a NaN leaves the box alone
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
        if !(max_x > min_x && max_y > min_y) {
            return None;
        }
        // Clipped to the canvas
        let (bx, by) = (min_x.floor().max(0.0), min_y.floor().max(0.0));
        let bw = (self.width as f64).min(max_x.ceil()) - bx;
        let bh = (self.height as f64).min(max_y.ceil()) - by;
        if !(bw > 0.0 && bh > 0.0) || (bw + 2.0) * bh > MAX_ACC {
            return None;
        }
        let area = Area { x: bx as usize, y: by as usize, w: bw as usize, h: bh as usize, stride: bw as usize + 2 };
        // The buffer is reused, zeroed for this box
        let size = area.stride * area.h;
        if self.acc.len() < size {
            self.acc = vec![0.0; size];
        }
        self.acc.iter_mut().take(size).for_each(|v| *v = 0.0);
        let buffer = Rows { stride: area.stride, w: bw, h: bh };
        for p in polys {
            let points = p.pts.as_chunks::<2>().0;
            // Polylines close implicitly: the last point joins the first
            for (&[x0, y0], &[x1, y1]) in points.iter().zip(points.iter().cycle().skip(1)) {
                buffer.line(&mut self.acc, (x0 - bx, y0 - by), (x1 - bx, y1 - by));
            }
        }
        Some(area)
    }

    /// Calls `paint` with every covered pixel of the accumulated area.
    fn integrate(&mut self, area: Area, even_odd: bool, mut paint: impl FnMut(&mut Self, usize, usize, f64)) {
        // Taken out so the callback may borrow the canvas
        let acc = std::mem::take(&mut self.acc);
        for y in 0..area.h {
            let mut sum = 0.0;
            let row = acc.get(y * area.stride..y * area.stride + area.w).unwrap_or_default();
            // The running sum of a row is the signed coverage
            for (x, &v) in row.iter().enumerate() {
                sum += f64::from(v);
                paint(self, x, y, coverage(sum, even_odd));
            }
        }
        self.acc = acc;
    }

    /// Fills closed polylines. Overlapping coverage is clamped; `even_odd` makes overlaps cancel.
    pub fn fill_polylines(&mut self, polys: &[Polyline], paint: &Paint, even_odd: bool) {
        let Some(area) = self.accumulate(polys) else { return };
        let (is_plain, mut last) = (self.is_plain(), LastColour::default());
        // Very faint coverage is not painted
        self.integrate(area, even_odd, |canvas, x, y, cov| {
            // The paint is asked at the pixel centre
            if cov > 0.002 {
                let colour = paint((x + area.x) as f64 + 0.5, (y + area.y) as f64 + 0.5);
                let at = ((y + area.y) * canvas.width + x + area.x) * 4;
                canvas.blend_next(at, colour, cov, is_plain, &mut last);
            }
        });
    }

    /// The coverage of closed polylines over their clipped bounding box, for clip paths.
    #[must_use]
    pub fn coverage_mask(&mut self, polys: &[Polyline], even_odd: bool) -> Option<Mask> {
        // The same accumulation as a fill
        let area = self.accumulate(polys)?;
        let mut data = vec![0; area.w * area.h];
        // Coverage becomes a byte
        self.integrate(area, even_odd, |_, x, y, cov| {
            if let Some(to) = data.get_mut(y * area.w + x) {
                *to = js::to_u8(js::round(255.0 * cov));
            }
        });
        Some(Mask { x0: area.x as i64, y0: area.y as i64, w: area.w, h: area.h, data })
    }

    /// A triangle with a colour at each corner and no edge anti-aliasing: mesh shadings.
    pub fn fill_triangle(&mut self, corners: [(f64, f64); 3], colours: [[f64; 3]; 3], opacity: f64) {
        let [(x0, y0), (x1, y1), (x2, y2)] = corners;
        let [c0, c1, c2] = colours;
        // The bounding box, clipped to the canvas
        let low = |a: f64, b: f64, c: f64| jmax(0.0, jmin(jmin(a, b), c).floor());
        let high = |a: f64, b: f64, c: f64, size: usize| jmin(size as f64 - 1.0, jmax(jmax(a, b), c).ceil());
        let (min_x, max_x) = (low(x0, x1, x2), high(x0, x1, x2, self.width));
        let (min_y, max_y) = (low(y0, y1, y2), high(y0, y1, y2, self.height));
        let det = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
        if det.abs() < 1e-9 || !det.is_finite() {
            return;
        }
        // A small negative tolerance closes the seams between neighbours
        let eps = -0.0005;
        // An empty or NaN range gives no pixels
        let span = |from: f64, to: f64| if to >= from { from as usize..to as usize + 1 } else { 0..0 };
        for y in span(min_y, max_y) {
            for x in span(min_x, max_x) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                // Barycentric coordinates of the pixel centre
                let l0 = ((y1 - y2) * (px - x2) + (x2 - x1) * (py - y2)) / det;
                let l1 = ((y2 - y0) * (px - x2) + (x0 - x2) * (py - y2)) / det;
                let l2 = 1.0 - l0 - l1;
                if l0 < eps || l1 < eps || l2 < eps {
                    continue;
                }
                let [r, g, b] = [0, 1, 2].map(|i| {
                    let pick = |c: [f64; 3]| c.get(i).copied().unwrap_or(0.0);
                    l0 * pick(c0) + l1 * pick(c1) + l2 * pick(c2)
                });
                self.blend((y * self.width + x) * 4, Rgba { r, g, b, a: opacity }, 1.0);
            }
        }
    }

    /// A colour through an 8-bit coverage mask placed at (x0, y0): shadows.
    pub fn draw_mask(&mut self, mask: &[u8], mw: usize, mh: usize, x0: i64, y0: i64, c: Rgba) {
        for y in 0..mh {
            // Rows and columns outside the canvas are skipped
            let Some(py) = usize::try_from(y0 + y as i64).ok().filter(|&p| p < self.height) else { continue };
            for x in 0..mw {
                // Zero coverage blends nothing
                let a = mask.get(y * mw + x).copied().unwrap_or(0);
                let px = usize::try_from(x0 + x as i64).ok().filter(|&p| p < self.width);
                if let Some(px) = px.filter(|_| a > 0) {
                    self.blend((py * self.width + px) * 4, c, f64::from(a) / 255.0);
                }
            }
        }
    }

    /// An axis-aligned rectangle with fractional edges (backgrounds, cells, underlines).
    pub fn fill_rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, paint: &Paint) {
        let (xa, xb) = (jmax(0.0, x0), jmin(self.width as f64, x1));
        let (ya, yb) = (jmax(0.0, y0), jmin(self.height as f64, y1));
        if !(xb > xa && yb > ya) {
            return;
        }
        let (is_plain, mut last) = (self.is_plain(), LastColour::default());
        // Every pixel the rectangle touches
        for y in ya.floor() as usize..yb.ceil() as usize {
            // How much of the pixel row the rectangle covers, times the same for the column
            let cy = yb.min(y as f64 + 1.0) - ya.max(y as f64);
            for x in xa.floor() as usize..xb.ceil() as usize {
                let cx = xb.min(x as f64 + 1.0) - xa.max(x as f64);
                let colour = paint(x as f64 + 0.5, y as f64 + 0.5);
                self.blend_next((y * self.width + x) * 4, colour, cx * cy, is_plain, &mut last);
            }
        }
    }

    /// Strokes polylines as segment quads with square caps; joins are covered by the cap overlap.
    pub fn stroke_polylines(&mut self, polys: &[Polyline], width: f64, paint: &Paint, dash: Option<&[f64]>) {
        let hw = jmax(0.5, width) / 2.0;
        let mut quads = Vec::new();
        for p in polys {
            // A closed line returns to its first point
            let mut points = p.pts.clone();
            if p.closed {
                points.extend(p.pts.iter().take(2));
            }
            // A dash pattern cuts the line into pieces first
            let pieces = match dash {
                Some(pattern) => dash_polyline(&points, pattern),
                None => vec![points],
            };
            for piece in &pieces {
                let pairs = piece.as_chunks::<2>().0;
                for (&[x0, y0], &[x1, y1]) in pairs.iter().zip(pairs.iter().skip(1)) {
                    let len = js::hypot(x1 - x0, y1 - y0);
                    if len < 1e-6 {
                        continue;
                    }
                    // Unit direction and normal, the ends extended by half the width
                    let (ux, uy) = ((x1 - x0) / len, (y1 - y0) / len);
                    let (nx, ny) = (-uy * hw, ux * hw);
                    let (ax, ay, bx, by) = (x0 - ux * hw, y0 - uy * hw, x1 + ux * hw, y1 + uy * hw);
                    let pts = vec![ax + nx, ay + ny, bx + nx, by + ny, bx - nx, by - ny, ax - nx, ay - ny];
                    quads.push(Polyline { pts, closed: true });
                }
            }
        }
        // Quads of one direction overlap at joins; the clamped coverage does not darken them twice
        if !quads.is_empty() {
            self.fill_polylines(&quads, paint, false);
        }
    }

    /// Draws a picture into a device box with bilinear sampling. `cache` keeps the block-reduced copy of a picture
    /// drawn much smaller than it is.
    pub fn draw_image(&mut self, picture: &Bitmap, to: Placement, cache: Option<&dyn ReducedCopies>) {
        let (dx, dy, dw, dh) = (to.x, to.y, to.w, to.h);
        let needed = picture.width as usize * picture.height as usize * 4;
        if !(dw > 0.0 && dh > 0.0) || picture.width == 0 || picture.height == 0 || picture.rgba.len() < needed {
            return;
        }
        let [l, t, r, b] = to.crop;
        let (width, height) = (f64::from(picture.width), f64::from(picture.height));
        // The source window in picture pixels after cropping
        let (mut sx, mut sy) = (l * width, t * height);
        let mut sw = jmax(1e-6, (1.0 - l - r) * width);
        let mut sh = jmax(1e-6, (1.0 - t - b) * height);
        // A crop that is not a number paints nothing
        if (sw / dw).is_nan() || (sh / dh).is_nan() {
            return;
        }
        // Drawn much smaller, the picture is averaged down by whole factors first
        let reduced = reduce_box(picture, sw / dw, sh / dh, cache);
        if let Some(reduced) = &reduced {
            let (kx, ky) = (f64::from(reduced.width) / width, f64::from(reduced.height) / height);
            sx *= kx;
            sw *= kx;
            sy *= ky;
            sh *= ky;
        }
        let picture = reduced.as_ref().unwrap_or(picture);
        let (x0, x1) = (dx.floor().max(0.0), jmin(self.width as f64, (dx + dw).ceil()));
        let (y0, y1) = (dy.floor().max(0.0), jmin(self.height as f64, (dy + dh).ceil()));
        if !(x1 > x0 && y1 > y0) {
            return;
        }
        // The sample position depends on the column alone or the row alone, so each is worked out once
        let columns = samples(x0 as usize..x1 as usize, (dx, dw), (sx, sw), to.flip_h, picture.width as usize);
        let rows = samples(y0 as usize..y1 as usize, (dy, dh), (sy, sh), to.flip_v, picture.height as usize);
        let plain = to.opacity == 1.0 && self.is_plain();
        for (row, y) in rows.iter().zip(y0 as usize..) {
            // A row without a valid weight paints nothing
            if row.weight.is_nan() {
                continue;
            }
            for (column, x) in columns.iter().zip(x0 as usize..) {
                if column.weight.is_nan() {
                    continue;
                }
                self.sample(picture, (column, row), (y * self.width + x) * 4, to.opacity, plain);
            }
        }
    }

    /// The bilinear mix of the four neighbours, painted on the pixel at `i`.
    fn sample(&mut self, picture: &Bitmap, at: (&Sample, &Sample), i: usize, opacity: f64, plain: bool) {
        let (column, row) = at;
        let width = picture.width as usize;
        // The four neighbours as numbers
        let pixel = |x: usize, y: usize| {
            let from = (y * width + x) * 4;
            let found = picture.rgba.get(from..).and_then(|rest| rest.first_chunk::<4>());
            found.copied().unwrap_or_default().map(f64::from)
        };
        // Top pair, then bottom pair
        let [p00, p10, p01, p11] = [
            pixel(column.first, row.first),
            pixel(column.second, row.first),
            pixel(column.first, row.second),
            pixel(column.second, row.second),
        ];
        let (fx, fy) = (column.weight, row.weight);
        let (ifx, ify) = (1.0 - fx, 1.0 - fy);
        let mix = |c: usize| {
            let get = |p: [f64; 4]| p.get(c).copied().unwrap_or(0.0);
            (get(p00) * ifx + get(p10) * fx) * ify + (get(p01) * ifx + get(p11) * fx) * fy
        };
        // Alpha first: a transparent sample costs nothing more
        let a = mix(3) / 255.0;
        if !(a > 0.0) {
            return;
        }
        let (r, g, b) = (mix(0), mix(1), mix(2));
        // An opaque sample on a plain canvas replaces the pixel
        if plain && a == 1.0 {
            if let Some(d) = self.rgba.get_mut(i..).and_then(|rest| rest.first_chunk_mut::<4>()) {
                *d = opaque(r, g, b);
            }
            return;
        }
        self.blend_rgba(i, r, g, b, a * opacity);
    }
}

/// The two source pixels a destination column or row reads, and the weight of the second.
#[derive(Clone, Copy)]
struct Sample {
    first: usize,
    second: usize,
    weight: f64,
}

/// The samples of the destination positions of one axis: `to` is the box's start and size, `from` the source window.
fn samples(range: std::ops::Range<usize>, to: (f64, f64), from: (f64, f64), flip: bool, size: usize) -> Vec<Sample> {
    let last = size as f64 - 1.0;
    let sample = |p: usize| {
        // The destination pixel centre mapped back into the source window, mirrored when flipped
        let fraction = (p as f64 + 0.5 - to.0) / to.1;
        let u = from.0 + if flip { 1.0 - fraction } else { fraction } * from.1 - 0.5;
        // Neighbours of the unclamped cell, then clamped
        let f = u.floor();
        let clamp = |v: f64| jmin(last, jmax(0.0, v)) as usize;
        Sample { first: clamp(f), second: clamp(f + 1.0), weight: jmin(1.0, jmax(0.0, u - f)) }
    };
    range.map(sample).collect()
}

/// Splits a polyline into dashes; the pattern is on and off lengths in device pixels.
fn dash_polyline(pts: &[f64], pattern: &[f64]) -> Vec<Vec<f64>> {
    let points = pts.as_chunks::<2>().0;
    let start = points.first().copied().unwrap_or_default();
    // A missing length counts as 1
    let length = |i: usize| pattern.get(i).copied().unwrap_or(1.0);
    let mut out = Vec::new();
    let (mut index, mut left, mut on, mut steps) = (0usize, length(0), true, 0usize);
    let mut current = start.to_vec();
    // Walk the segments
    for (&[mut x0, mut y0], &[x1, y1]) in points.iter().zip(points.iter().skip(1)) {
        // Length still to walk on this segment
        let mut segment = js::hypot(x1 - x0, y1 - y0);
        // Switch on and off each time the dash length runs out
        while segment > left && steps < MAX_DASHES {
            let f = left / segment;
            x0 += (x1 - x0) * f;
            y0 += (y1 - y0) * f;
            segment -= left;
            if on {
                current.extend([x0, y0]);
                out.push(std::mem::take(&mut current));
            }
            current = vec![x0, y0];
            on = !on;
            index = (index + 1) % pattern.len().max(1);
            left = length(index);
            steps += 1;
        }
        left -= segment;
        if on {
            current.extend([x1, y1]);
        } else {
            current = vec![x1, y1];
        }
    }
    // A last dash long enough to draw is kept
    if on && current.len() >= 4 {
        out.push(current);
    }
    out
}

/// The shape of the accumulation buffer.
struct Rows {
    stride: usize,
    w: f64,
    h: f64,
}

impl Rows {
    /// Adds the signed area of one edge (font-rs `draw_line`); coordinates are local to the buffer.
    fn line(&self, a: &mut [f32], from: (f64, f64), to: (f64, f64)) {
        let ((mut x0, mut y0), (mut x1, mut y1)) = (from, to);
        // Horizontal edges add no coverage
        if y0 == y1 {
            return;
        }
        // Downward edges add coverage, upward edges subtract
        let mut dir = 1.0;
        if y0 > y1 {
            dir = -1.0;
            std::mem::swap(&mut x0, &mut x1);
            std::mem::swap(&mut y0, &mut y1);
        }
        // Clamped to the box: area left of it integrates into the first column
        x0 = jmin(self.w, jmax(0.0, x0));
        x1 = jmin(self.w, jmax(0.0, x1));
        let dxdy = (x1 - x0) / (y1 - y0);
        let mut x = x0;
        let mut y = jmax(0.0, y0.floor());
        if y0 < 0.0 {
            x -= y0 * dxdy;
        }
        let end = jmin(self.h, y1.ceil());
        // `a[i] += v` in JavaScript adds in f64 and then rounds to f32; a write outside the array is dropped
        let mut add = |i: i64, v: f64| {
            if let Some(cell) = usize::try_from(i).ok().and_then(|i| a.get_mut(i)) {
                *cell = (f64::from(*cell) + v) as f32;
            }
        };
        // One row of the buffer at a time
        while y < end {
            let line = y as i64 * self.stride as i64;
            let dy = jmin(y + 1.0, y1) - jmax(y, y0);
            let xnext = x + dxdy * dy;
            let d = dy * dir;
            let (xa, xb) = (jmin(x, xnext), jmax(x, xnext));
            let (xaf, xbc) = (xa.floor(), xb.ceil());
            let (xai, xbi) = (xaf as i64, xbc as i64);
            if xbi <= xai + 1 {
                // The edge stays within one column on this row
                let xmf = 0.5 * (x + xnext) - xaf;
                add(line + xai, d - d * xmf);
                add(line + xai + 1, d * xmf);
            } else {
                // It crosses columns: a triangle at the start, a constant run, a triangle at the end
                let s = 1.0 / (xb - xa);
                let xa0 = xa - xaf;
                let a0 = 0.5 * s * (1.0 - xa0) * (1.0 - xa0);
                let xb1 = xb - xbc + 1.0;
                let am = 0.5 * s * xb1 * xb1;
                add(line + xai, d * a0);
                if xbi == xai + 2 {
                    add(line + xai + 1, d * (1.0 - a0 - am));
                } else {
                    let a1 = s * (1.5 - xa0);
                    add(line + xai + 1, d * (a1 - a0));
                    for xi in xai + 2..xbi - 1 {
                        add(line + xi, d * s);
                    }
                    let a2 = a1 + (xbi - xai - 3) as f64 * s;
                    add(line + xbi - 1, d * (1.0 - a2 - am));
                }
                add(line + xbi, d * am);
            }
            x = xnext;
            y += 1.0;
        }
    }
}
