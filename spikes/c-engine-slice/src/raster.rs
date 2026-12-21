//! Port of `$SRC` `raster/canvas.ts`: anti-aliased polygon fill by signed area accumulation, strokes, rectangles
//! and alpha masks into straight-alpha RGBA. The `f32` accumulation and `f64` sums match the TypeScript types.

use crate::math;
use crate::path::Polyline;

/// Colour with channels 0..255 and alpha 0..1.
#[derive(Clone, Copy, Debug)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// Largest accumulation buffer one fill may use.
const MAX_ACC: usize = 64 * 1024 * 1024;

/// "#rgb", "#rrggbb" or "#rrggbbaa"; a bad channel is 0.
pub fn parse_color(c: &str, opacity: f64) -> Rgba {
    let mut h: Vec<char> = c.strip_prefix('#').unwrap_or(c).chars().collect();
    if h.len() == 3 {
        h = h.iter().flat_map(|x| [*x, *x]).collect();
    }
    let v = |i: usize| {
        let pair: String = h.iter().skip(i).take(2).collect();
        u8::from_str_radix(&pair, 16).map_or(0.0, f64::from)
    };
    let a = if h.len() >= 8 { v(6) / 255.0 } else { 1.0 };
    Rgba { r: v(0), g: v(2), b: v(4), a: a * opacity }
}

/// RGBA pixels, source-over in straight alpha.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    acc: Vec<f32>,
}

impl Canvas {
    pub fn new(width: usize, height: usize, background: Option<Rgba>) -> Self {
        let mut c = Self { width, height, rgba: vec![0; width * height * 4], acc: Vec::new() };
        // One pixel through the normal blend, then copied over the whole canvas
        if let Some(bg) = background
            && !c.rgba.is_empty()
        {
            c.blend(0, bg, 1.0);
            let first = [c.rgba[0], c.rgba[1], c.rgba[2], c.rgba[3]];
            for p in c.rgba.as_chunks_mut::<4>().0 {
                p.copy_from_slice(&first);
            }
        }
        c
    }

    /// Composites `c` onto the pixel at byte offset `i` with coverage `cov`.
    fn blend(&mut self, i: usize, c: Rgba, cov: f64) {
        let sa = c.a * cov;
        // A transparent or not-a-number alpha paints nothing
        if sa.is_nan() || sa <= 0.0 {
            return;
        }
        let d = &mut self.rgba[i..i + 4];
        // `as u8` is safe here: every value is a rounded mix of channels already in 0..255
        let put = |v: f64| math::round(v) as u8;
        if sa == 1.0 {
            d.copy_from_slice(&[put(c.r), put(c.g), put(c.b), 255]);
            return;
        }
        let da = f64::from(d[3]) / 255.0;
        let oa = sa + da * (1.0 - sa);
        let k = da * (1.0 - sa);
        d[0] = put((c.r * sa + f64::from(d[0]) * k) / oa);
        d[1] = put((c.g * sa + f64::from(d[1]) * k) / oa);
        d[2] = put((c.b * sa + f64::from(d[2]) * k) / oa);
        d[3] = put(oa * 255.0);
    }

    /// A colour through an 8-bit coverage mask placed at (x0, y0).
    pub fn draw_mask(&mut self, mask: &[u8], mw: usize, mh: usize, x0: i64, y0: i64, c: Rgba) {
        for y in 0..mh {
            let py = y0 + y as i64;
            if py < 0 || py >= self.height as i64 {
                continue;
            }
            for x in 0..mw {
                let (a, px) = (mask[y * mw + x], x0 + x as i64);
                if a > 0 && px >= 0 && px < self.width as i64 {
                    self.blend((py as usize * self.width + px as usize) * 4, c, f64::from(a) / 255.0);
                }
            }
        }
    }

    /// Axis-aligned rectangle with fractional edges.
    pub fn fill_rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, paint: &dyn Fn(f64, f64) -> Rgba) {
        let (xa, xb) = (x0.max(0.0), x1.min(self.width as f64));
        let (ya, yb) = (y0.max(0.0), y1.min(self.height as f64));
        if xb <= xa || yb <= ya {
            return;
        }
        for y in ya.floor() as usize..yb.ceil() as usize {
            let cy = yb.min(y as f64 + 1.0) - ya.max(y as f64);
            for x in xa.floor() as usize..xb.ceil() as usize {
                let cx = xb.min(x as f64 + 1.0) - xa.max(x as f64);
                self.blend((y * self.width + x) * 4, paint(x as f64 + 0.5, y as f64 + 0.5), cx * cy);
            }
        }
    }

    /// Fills closed polylines; overlapping coverage is clamped to 1.
    pub fn fill(&mut self, polys: &[Polyline], paint: &dyn Fn(f64, f64) -> Rgba) {
        // Bounding box clipped to the canvas
        let b = bounds(polys);
        if !(b.x1 > b.x0 && b.y1 > b.y0) {
            return;
        }
        let (bx, by) = (b.x0.floor().max(0.0), b.y0.floor().max(0.0));
        let bw = (self.width as f64).min(b.x1.ceil()) - bx;
        let bh = (self.height as f64).min(b.y1.ceil()) - by;
        if bw <= 0.0 || bh <= 0.0 {
            return;
        }
        let (bwu, bhu) = (bw as usize, bh as usize);
        let stride = bwu + 2;
        if stride * bhu > MAX_ACC {
            return;
        }
        if self.acc.len() < stride * bhu {
            self.acc = vec![0.0; stride * bhu];
        }
        let mut a = std::mem::take(&mut self.acc);
        a[..stride * bhu].fill(0.0);
        // Signed area of every edge; polylines close implicitly
        for p in polys {
            let n = p.pts.len() / 2;
            for i in 0..n {
                let j = (i + 1) % n;
                draw_line(
                    &mut a,
                    stride,
                    bw,
                    bh,
                    p.pts[i * 2] - bx,
                    p.pts[i * 2 + 1] - by,
                    p.pts[j * 2] - bx,
                    p.pts[j * 2 + 1] - by,
                );
            }
        }
        let (bxu, byu) = (bx as usize, by as usize);
        for y in 0..bhu {
            let mut s = 0.0f64;
            for x in 0..bwu {
                s += f64::from(a[y * stride + x]);
                let cov = s.abs().min(1.0);
                if cov > 0.002 {
                    let c = paint((x + bxu) as f64 + 0.5, (y + byu) as f64 + 0.5);
                    self.blend(((y + byu) * self.width + x + bxu) * 4, c, cov);
                }
            }
        }
        self.acc = a;
    }

    /// Strokes polylines as segment quads with square caps.
    pub fn stroke(&mut self, polys: &[Polyline], width: f64, paint: &dyn Fn(f64, f64) -> Rgba) {
        let hw = width.max(0.5) / 2.0;
        let mut quads = Vec::new();
        for p in polys {
            let mut pts = p.pts.clone();
            if p.closed {
                pts.extend_from_slice(&p.pts[..2]);
            }
            for i in (0..pts.len().saturating_sub(3)).step_by(2) {
                let (x0, y0, x1, y1) = (pts[i], pts[i + 1], pts[i + 2], pts[i + 3]);
                let len = math::hypot(x1 - x0, y1 - y0);
                if len < 1e-6 {
                    continue;
                }
                let (ux, uy) = ((x1 - x0) / len, (y1 - y0) / len);
                let (nx, ny) = (-uy * hw, ux * hw);
                let (ax, ay, bx, by) = (x0 - ux * hw, y0 - uy * hw, x1 + ux * hw, y1 + uy * hw);
                quads.push(Polyline {
                    pts: vec![ax + nx, ay + ny, bx + nx, by + ny, bx - nx, by - ny, ax - nx, ay - ny],
                    closed: true,
                });
            }
        }
        if !quads.is_empty() {
            self.fill(&quads, paint);
        }
    }
}

/// Device bounding box of polylines.
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

pub fn bounds(polys: &[Polyline]) -> Bounds {
    let mut b = Bounds { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    for p in polys {
        for q in p.pts.as_chunks::<2>().0 {
            b.x0 = b.x0.min(q[0]);
            b.x1 = b.x1.max(q[0]);
            b.y0 = b.y0.min(q[1]);
            b.y1 = b.y1.max(q[1]);
        }
    }
    b
}

/// Signed area of one edge (font-rs `draw_line`); coordinates are local to the buffer.
#[allow(clippy::too_many_arguments)]
fn draw_line(a: &mut [f32], stride: usize, w: f64, h: f64, mut x0: f64, mut y0: f64, mut x1: f64, mut y1: f64) {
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
    x0 = w.min(x0.max(0.0));
    x1 = w.min(x1.max(0.0));
    let dxdy = (x1 - x0) / (y1 - y0);
    let mut x = x0;
    let ystart = y0.floor().max(0.0);
    if y0 < 0.0 {
        x -= y0 * dxdy;
    }
    // `a[i] += v` in JavaScript adds in f64 and then rounds to f32
    let mut add = |i: usize, v: f64| a[i] = (f64::from(a[i]) + v) as f32;
    let mut y = ystart;
    while y < h.min(y1.ceil()) {
        let line = y as usize * stride;
        let dy = (y + 1.0).min(y1) - y.max(y0);
        let xnext = x + dxdy * dy;
        let d = dy * dir;
        let (xa, xb) = (x.min(xnext), x.max(xnext));
        let (xaf, xbc) = (xa.floor(), xb.ceil());
        let (xai, xbi) = (xaf as i64, xbc as i64);
        let at = |k: i64| line + k as usize;
        if xbi <= xai + 1 {
            let xmf = 0.5 * (x + xnext) - xaf;
            add(at(xai), d - d * xmf);
            add(at(xai + 1), d * xmf);
        } else {
            let s = 1.0 / (xb - xa);
            let xa0 = xa - xaf;
            let a0 = 0.5 * s * (1.0 - xa0) * (1.0 - xa0);
            let xb1 = xb - xbc + 1.0;
            let am = 0.5 * s * xb1 * xb1;
            add(at(xai), d * a0);
            if xbi == xai + 2 {
                add(at(xai + 1), d * (1.0 - a0 - am));
            } else {
                let a1 = s * (1.5 - xa0);
                add(at(xai + 1), d * (a1 - a0));
                for xi in xai + 2..xbi - 1 {
                    add(at(xi), d * s);
                }
                let a2 = a1 + (xbi - xai - 3) as f64 * s;
                add(at(xbi - 1), d * (1.0 - a2 - am));
            }
            add(at(xbi), d * am);
        }
        x = xnext;
        y += 1.0;
    }
}
