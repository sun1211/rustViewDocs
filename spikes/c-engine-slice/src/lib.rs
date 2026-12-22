//! Spike C (card P0-04): the part of `$SRC` `scene/render-scene.ts` that draws rectangles, paths and text, with
//! outer shadows, gradients, underlines and strikethrough. Deleted by P10-07.

pub mod font;
pub mod math;
pub mod path;
pub mod raster;

use font::{FontDb, Point};
use math::Source;
use path::{Polyline, Transform};
use raster::{Canvas, Rgba, bounds, parse_color};
use serde_json::Value;

/// A drawn scene.
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Why a scene was not drawn.
#[derive(Debug, PartialEq, Eq)]
pub enum SceneError {
    /// An item type or field outside the spike's scope.
    Unsupported(String),
    /// A missing field or a bitmap over the limit.
    Invalid(String),
}

/// Largest bitmap drawn, in pixels.
const MAX_PIXELS: f64 = 16.0 * 1024.0 * 1024.0;
/// Largest shadow mask that is still blurred.
const MAX_SHADOW_PIXELS: usize = 8_000_000;

/// Draws a scene (the JSON of `fixtures/oracle/scenes/*.json`) at `scale` device pixels per point.
pub fn render(scene: &Value, scale: f64, fonts: &FontDb, maths: Source) -> Result<Bitmap, SceneError> {
    let (w, h) = (num(scene, "width")?, num(scene, "height")?);
    // Size in device pixels, rounded up; checked before allocating
    let (w, h) = ((w * scale).ceil().max(1.0), (h * scale).ceil().max(1.0));
    if (w * h).is_nan() || w * h > MAX_PIXELS {
        return Err(SceneError::Invalid("size".into()));
    }
    let mut canvas = Canvas::new(w as usize, h as usize, Some(parse_color("#ffffff", 1.0)));
    let t = Transform { a: scale, b: 0.0, c: 0.0, d: scale, e: 0.0, f: 0.0 };
    for it in scene["items"].as_array().ok_or_else(|| SceneError::Invalid("items".into()))? {
        // Effects and fields this spike does not draw are refused rather than ignored
        for key in ["glow", "softEdge", "reflection", "clip", "rotate", "stretch", "tracking", "dash", "radius"] {
            if !it[key].is_null() {
                return Err(SceneError::Unsupported(key.into()));
            }
        }
        match it["type"].as_str() {
            Some("rect") => rect(&mut canvas, it, &t, maths)?,
            Some("path") => path_item(&mut canvas, it, &t, maths)?,
            Some("text") => text(&mut canvas, it, &t, fonts)?,
            other => return Err(SceneError::Unsupported(format!("item {other:?}"))),
        }
    }
    Ok(Bitmap { width: canvas.width, height: canvas.height, rgba: canvas.rgba })
}

fn num(v: &Value, key: &str) -> Result<f64, SceneError> {
    v[key].as_f64().ok_or_else(|| SceneError::Invalid(key.into()))
}
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, SceneError> {
    v[key].as_str().ok_or_else(|| SceneError::Invalid(key.into()))
}

/// A colour or a linear gradient through the box of the shape.
fn paint_of(p: &Value, b: &raster::Bounds, maths: Source) -> Result<Box<dyn Fn(f64, f64) -> Rgba>, SceneError> {
    if let Some(c) = p.as_str() {
        let c = parse_color(c, 1.0);
        return Ok(Box::new(move |_, _| c));
    }
    let mut stops = Vec::new();
    for s in p["stops"].as_array().ok_or_else(|| SceneError::Invalid("stops".into()))? {
        stops.push((num(s, "pos")?, parse_color(string(s, "color")?, 1.0)));
    }
    if stops.is_empty() {
        return Err(SceneError::Invalid("stops".into()));
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The gradient axis through the box centre at the given angle
    let rad = (num(p, "angle")? * std::f64::consts::PI) / 180.0;
    let (cos, sin) = (maths.cos(rad), maths.sin(rad));
    let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    let half = (((b.x1 - b.x0) * cos).abs() + ((b.y1 - b.y0) * sin).abs()) / 2.0;
    let half = if half == 0.0 { 1.0 } else { half };
    Ok(Box::new(move |x, y| {
        let t = (((x - cx) * cos + (y - cy) * sin) / (2.0 * half) + 0.5).clamp(0.0, 1.0);
        let mut i = 0;
        while i + 1 < stops.len() && stops[i + 1].0 < t {
            i += 1;
        }
        let (a, b) = (stops[i], stops[(i + 1).min(stops.len() - 1)]);
        let k = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
        let mix = |u: f64, v: f64| u + (v - u) * k;
        Rgba { r: mix(a.1.r, b.1.r), g: mix(a.1.g, b.1.g), b: mix(a.1.b, b.1.b), a: mix(a.1.a, b.1.a) }
    }))
}

fn rect(c: &mut Canvas, it: &Value, t: &Transform, maths: Source) -> Result<(), SceneError> {
    let (x, y, w, h) = (num(it, "x")?, num(it, "y")?, num(it, "w")?, num(it, "h")?);
    let polys = path::flatten(&format!("M{x} {y} L{} {y} L{} {} L{x} {} Z", x + w, x + w, y + h, y + h), t);
    let (fill, stroke, shadow) = (&it["fill"], it["stroke"].as_str(), &it["shadow"]);
    if !shadow.is_null() && (!fill.is_null() || stroke.is_some()) {
        draw_shadow(c, &polys, shadow, t)?;
    }
    if !fill.is_null() {
        // A plain filled box is filled on whole pixels, so neighbours leave no seam
        let crisp = stroke.is_none() && shadow.is_null();
        let paint = paint_of(fill, &bounds(&polys), maths)?;
        if crisp {
            let (x0, y0) = (math::round(t.a * x + t.e), math::round(t.d * y + t.f));
            let (mut x1, mut y1) = (math::round(t.a * (x + w) + t.e), math::round(t.d * (y + h) + t.f));
            // A box that would vanish keeps one pixel
            if x1 == x0 && w > 0.0 {
                x1 = x0 + 1.0;
            }
            if y1 == y0 && h > 0.0 {
                y1 = y0 + 1.0;
            }
            c.fill(&[Polyline { pts: vec![x0, y0, x1, y0, x1, y1, x0, y1], closed: true }], &paint);
        } else {
            c.fill(&polys, &paint);
        }
    }
    if let Some(s) = stroke {
        let closed: Vec<Polyline> = polys.iter().map(|p| Polyline { pts: p.pts.clone(), closed: true }).collect();
        let color = parse_color(s, 1.0);
        c.stroke(&closed, stroke_width(it, t), &|_, _| color);
    }
    Ok(())
}

fn stroke_width(it: &Value, t: &Transform) -> f64 {
    (it["strokeWidth"].as_f64().unwrap_or(1.0) * t.x_scale()).max(0.5)
}

fn path_item(c: &mut Canvas, it: &Value, t: &Transform, maths: Source) -> Result<(), SceneError> {
    let polys = path::flatten(string(it, "d")?, t);
    let area: Vec<Polyline> = polys.iter().filter(|p| p.pts.len() >= 6).cloned().collect();
    let fill = &it["fill"];
    if !it["shadow"].is_null() && !fill.is_null() {
        draw_shadow(c, &area, &it["shadow"], t)?;
    }
    if !fill.is_null() {
        c.fill(&area, &paint_of(fill, &bounds(&polys), maths)?);
    }
    if let Some(s) = it["stroke"].as_str() {
        let color = parse_color(s, 1.0);
        c.stroke(&polys, stroke_width(it, t), &|_, _| color);
    }
    Ok(())
}

/// Outer shadow: the shape's coverage, offset and box-blurred three times, in the shadow colour under the shape.
fn draw_shadow(c: &mut Canvas, polys: &[Polyline], sh: &Value, t: &Transform) -> Result<(), SceneError> {
    if polys.is_empty() {
        return Ok(());
    }
    let (dx, dy, blur) = (num(sh, "dx")?, num(sh, "dy")?, num(sh, "blur")?);
    let color = parse_color(string(sh, "color")?, 1.0);
    let (ox, oy) = (t.a * dx + t.c * dy, t.b * dx + t.d * dy);
    let mut r = math::round((blur * t.x_scale()) / 3.0).clamp(0.0, 1000.0) as i64;
    let bb = bounds(polys);
    // The mask covers the shifted shape plus the blur margin, clipped to the canvas
    let x0 = ((bb.x0 + ox).floor() as i64 - 3 * r - 1).max(0);
    let y0 = ((bb.y0 + oy).floor() as i64 - 3 * r - 1).max(0);
    let x1 = ((bb.x1 + ox).ceil() as i64 + 3 * r + 1).min(c.width as i64);
    let y1 = ((bb.y1 + oy).ceil() as i64 + 3 * r + 1).min(c.height as i64);
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let (mw, mh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if mw * mh > MAX_SHADOW_PIXELS {
        r = 0;
    }
    let mut scratch = Canvas::new(mw, mh, None);
    let shifted: Vec<Polyline> = polys
        .iter()
        .map(|p| Polyline {
            pts: p
                .pts
                .iter()
                .enumerate()
                .map(|(i, v)| if i % 2 == 0 { v + ox - x0 as f64 } else { v + oy - y0 as f64 })
                .collect(),
            closed: p.closed,
        })
        .collect();
    let solid = Rgba { r: 255.0, g: 255.0, b: 255.0, a: 1.0 };
    scratch.fill(&shifted, &|_, _| solid);
    let mut a: Vec<f32> = scratch.rgba.as_chunks::<4>().0.iter().map(|p| f32::from(p[3])).collect();
    blur_alpha(&mut a, mw, mh, r as usize);
    let mask: Vec<u8> = a.iter().map(|v| math::round(f64::from(*v)).min(255.0) as u8).collect();
    c.draw_mask(&mask, mw, mh, x0, y0, color);
    Ok(())
}

/// Three box passes on each axis with clamped edges (about a Gaussian of sigma r).
fn blur_alpha(a: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    let mut tmp = vec![0.0f32; w.max(h)];
    let d = (2 * r + 1) as f64;
    // One line of `n` samples, `step` apart, starting at `o`
    let mut pass = |a: &mut [f32], o: usize, n: usize, step: usize| {
        let at = |a: &[f32], k: usize| f64::from(a[o + k.min(n - 1) * step]);
        let mut sum = 0.0f64;
        for k in 0..=2 * r {
            sum += at(a, k.saturating_sub(r));
        }
        for (i, out) in tmp.iter_mut().enumerate().take(n) {
            *out = (sum / d) as f32;
            sum += at(a, i + r + 1) - at(a, i.saturating_sub(r));
        }
        for i in 0..n {
            a[o + i * step] = tmp[i];
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            pass(a, y * w, w, 1);
        }
        for x in 0..w {
            pass(a, x, h, w);
        }
    }
}

/// Text glyph by glyph from the outlines, then underline and strikethrough.
fn text(c: &mut Canvas, it: &Value, t: &Transform, fonts: &FontDb) -> Result<(), SceneError> {
    let (ix, iy, content) = (num(it, "x")?, num(it, "y")?, string(it, "text")?);
    let spec = &it["font"];
    let (family, size) = (string(spec, "family")?, num(spec, "size")?);
    let (bold, italic) = (spec["bold"] == true, spec["italic"] == true);
    let font = fonts.resolve(family, bold, italic).ok_or_else(|| SceneError::Unsupported(format!("face {family}")))?;
    let color = parse_color(string(it, "color")?, 1.0);
    let paint = move |_: f64, _: f64| color;
    let k = size / font.units_per_em;
    // Width in font units with kerning, for the anchor and the decorations
    let (mut units, mut prev) = (0.0, None);
    for ch in content.chars() {
        let g = font.glyph_id(u32::from(ch));
        if let Some(p) = prev {
            units += font.kerning(p, g);
        }
        units += font.advance(g);
        prev = Some(g);
    }
    let width = units * k;
    let mut x = match it["anchor"].as_str() {
        Some("middle") => ix - width / 2.0,
        Some("end") => ix - width,
        _ => ix,
    };
    let start = x;
    // The baseline moves onto a whole device pixel
    let base = iy + (math::round(iy * t.d + t.f) - (iy * t.d + t.f)) / t.d;
    let mut polys = Vec::new();
    let mut prev = None;
    for ch in content.chars() {
        let g = font.glyph_id(u32::from(ch));
        if let Some(p) = prev {
            x += font.kerning(p, g) * k;
        }
        let gt = t.compose(&Transform { a: k, b: 0.0, c: 0.0, d: -k, e: x, f: base });
        if let Some(outline) = font.outline(g) {
            outline_polys(&outline, &gt, &mut polys);
        }
        x += font.advance(g) * k;
        prev = Some(g);
    }
    c.fill(&polys, &paint);
    // Decorations are thin shapes under or through the run
    let thick = (size * 0.06 * t.d).max(1.0);
    let px = |v: f64| v * t.a + t.e;
    if it["underline"] == true {
        let y = (iy + size * 0.12) * t.d + t.f;
        let (xa, xb) = (px(start), px(start + width));
        match it["underlineStyle"].as_str().unwrap_or("single") {
            "single" => c.fill_rect(xa, y, xb, y + thick, &paint),
            "wavy" => {
                // A zigzag with one period every four bar widths
                let (period, amp) = ((thick * 4.0).max(3.0), thick.max(1.0));
                let mut pts = Vec::new();
                let (mut wx, mut n) = (xa, 0u32);
                while wx <= xb + 0.01 && n < 20_000 {
                    pts.extend([wx.min(xb), y + if n % 2 == 1 { amp } else { 0.0 }]);
                    wx += period / 2.0;
                    n += 1;
                }
                if pts.len() >= 4 {
                    c.stroke(&[Polyline { pts, closed: false }], thick, &paint);
                }
            }
            other => return Err(SceneError::Unsupported(format!("underline {other}"))),
        }
    }
    if it["strike"] == true {
        let y = (iy - size * 0.3) * t.d + t.f;
        c.fill_rect(px(start), y, px(start + width), y + thick, &paint);
    }
    Ok(())
}

/// Quadratic contours to polylines, with implied on-curve points between two off-curve points.
fn outline_polys(contours: &[Vec<Point>], t: &Transform, out: &mut Vec<Polyline>) {
    for ct in contours {
        if ct.len() < 2 {
            continue;
        }
        // Start at an on-curve point, or between the first two off-curve points
        let start = ct.iter().position(|p| p.on);
        let n = ct.len();
        let pt = |i: usize| ct[(start.unwrap_or(0) + i) % n];
        let first = if start.is_some() {
            pt(0)
        } else {
            Point { x: (ct[0].x + ct[1].x) / 2.0, y: (ct[0].y + ct[1].y) / 2.0, on: true }
        };
        let mut poly = Vec::new();
        let mut put = |x: f64, y: f64| {
            let (a, b) = t.apply(x, y);
            poly.extend([a, b]);
        };
        put(first.x, first.y);
        let (mut cx, mut cy) = (first.x, first.y);
        let mut i = usize::from(start.is_some());
        while i <= n {
            let p = if i == n { first } else { pt(i) };
            if p.on {
                put(p.x, p.y);
                (cx, cy) = (p.x, p.y);
                i += 1;
                continue;
            }
            let nx = if i + 1 >= n { first } else { pt(i + 1) };
            let (ex, ey) = if nx.on { (nx.x, nx.y) } else { ((p.x + nx.x) / 2.0, (p.y + nx.y) / 2.0) };
            // Four fixed steps per quadratic (glyphs are small)
            for s in 1..=4 {
                let u = f64::from(s) / 4.0;
                let v = 1.0 - u;
                put(v * v * cx + 2.0 * v * u * p.x + u * u * ex, v * v * cy + 2.0 * v * u * p.y + u * u * ey);
            }
            (cx, cy) = (ex, ey);
            i += if nx.on { 2 } else { 1 };
        }
        out.push(Polyline { pts: poly, closed: true });
    }
}
