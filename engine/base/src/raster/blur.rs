//! Gaussian blur of pixel layers as three box passes per axis, on premultiplied planes so colour does not bleed from
//! transparent pixels (`$SRC` `raster/blur.ts`). Outside a layer counts as transparent.

// Pixel loops over sizes that are checked first: indexes stay inside the buffers they were computed from
// A negated comparison is how NaN is turned away, as the TypeScript does it
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::neg_cmp_op_on_partial_ord)]

use super::jmin;
use crate::js;

/// Most pixels one blur may touch; a larger layer is left unblurred.
pub const MAX_BLUR_PIXELS: usize = 16 * 1024 * 1024;

/// Sizes of the three boxes that together approximate a Gaussian of `sigma`.
fn box_sizes(sigma: f64) -> [f64; 3] {
    // The ideal width for three passes, then the odd integers below and above it
    let ideal = ((12.0 * sigma * sigma) / 3.0 + 1.0).sqrt();
    let mut lower = ideal.floor();
    if lower % 2.0 == 0.0 {
        lower -= 1.0;
    }
    let upper = lower + 2.0;
    // How many of the three take the smaller width
    let m = js::round((12.0 * sigma * sigma - 3.0 * lower * lower - 12.0 * lower - 9.0) / (-4.0 * lower - 4.0));
    [0.0, 1.0, 2.0].map(|i| if m > i { lower } else { upper })
}

/// Where the lines of a pass lie in the plane.
#[derive(Clone, Copy)]
struct Lines {
    count: usize,
    length: usize,
    line_step: usize,
    stride: usize,
}

/// One box pass of radius `r` over rows or columns, zero outside.
fn box_pass(src: &[f32], dst: &mut [f32], lines: Lines, r: usize) {
    let scale = 1.0 / (2.0 * r as f64 + 1.0);
    let at = |i: usize| f64::from(src.get(i).copied().unwrap_or(0.0));
    // Each line is independent
    for line in 0..lines.count {
        let base = line * lines.line_step;
        // The window starts covering [-r, r] around index 0: indexes below 0 add nothing
        let mut sum = 0.0;
        for i in 0..lines.length.min(r.saturating_add(1)) {
            sum += at(base + i * lines.stride);
        }
        // Slide: add the sample entering, drop the one leaving
        for i in 0..lines.length {
            if let Some(out) = dst.get_mut(base + i * lines.stride) {
                *out = (sum * scale) as f32;
            }
            if let Some(enter) = i.checked_add(r + 1).filter(|&e| e < lines.length) {
                sum += at(base + enter * lines.stride);
            }
            if let Some(leave) = i.checked_sub(r) {
                sum -= at(base + leave * lines.stride);
            }
        }
    }
}

/// Blurs a `w` × `h` plane in place with a Gaussian of `sigma` pixels.
pub fn blur_plane(plane: &mut [f32], w: usize, h: usize, sigma: f64) {
    // A sigma below a twentieth of a pixel changes nothing visible
    let pixels = w.saturating_mul(h);
    if !(sigma > 0.05) || pixels == 0 || pixels > MAX_BLUR_PIXELS {
        return;
    }
    let mut scratch = vec![0.0; plane.len()];
    let rows = Lines { count: h, length: w, line_step: w, stride: 1 };
    let columns = Lines { count: w, length: h, line_step: 1, stride: w };
    // Each box is a row pass into the scratch plane and a column pass back
    for size in box_sizes(jmin(sigma, 1e4)) {
        let r = ((size - 1.0) / 2.0).max(0.0) as usize;
        box_pass(plane, &mut scratch, rows, r);
        box_pass(&scratch, plane, columns, r);
    }
}

/// The alpha channel of straight RGBA as a plane of 0..1.
#[must_use]
pub fn alpha_plane(rgba: &[u8], w: usize, h: usize) -> Vec<f32> {
    let alpha = |i: usize| rgba.get(i * 4 + 3).copied().unwrap_or(0);
    (0..w.saturating_mul(h)).map(|i| (f64::from(alpha(i)) / 255.0) as f32).collect()
}

/// Straight-alpha RGBA blurred with a Gaussian of `sigma` pixels.
#[must_use]
pub fn blur_rgba(rgba: &[u8], w: usize, h: usize, sigma: f64) -> Vec<u8> {
    let n = w.saturating_mul(h);
    if !(sigma > 0.05) || n == 0 || n > MAX_BLUR_PIXELS {
        return rgba.to_vec();
    }
    // Premultiplied planes, so transparent pixels carry no colour into the blur
    let mut planes = [vec![0.0f32; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]];
    // Channels scaled by alpha
    for (i, &[r, g, b, a]) in rgba.as_chunks::<4>().0.iter().take(n).enumerate() {
        let a = f64::from(a) / 255.0;
        let values = [f64::from(r) / 255.0 * a, f64::from(g) / 255.0 * a, f64::from(b) / 255.0 * a, a];
        for (plane, value) in planes.iter_mut().zip(values) {
            if let Some(to) = plane.get_mut(i) {
                *to = value as f32;
            }
        }
    }
    // The four planes are blurred alike
    for plane in &mut planes {
        blur_plane(plane, w, h, sigma);
    }
    // Back to straight alpha
    let mut out = vec![0; n * 4];
    for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let [r, g, b, a] = [0, 1, 2, 3].map(|c| planes.get(c).and_then(|p| p.get(i)).map_or(0.0, |&v| f64::from(v)));
        if a <= 1.0 / 512.0 {
            continue;
        }
        let colour = |v: f64| js::to_u8(jmin(255.0, js::round((v / a) * 255.0)));
        *pixel = [colour(r), colour(g), colour(b), js::to_u8(jmin(255.0, js::round(a * 255.0)))];
    }
    out
}

/// One direction of [`morph`].
fn extreme(src: &[f32], w: usize, h: usize, k: usize, grow: bool, horizontal: bool) -> Vec<f32> {
    // Outside the plane counts as empty when growing and full when shrinking
    let edge: f32 = if grow { 0.0 } else { 1.0 };
    let pick = |a: f32, b: f32| if grow { a.max(b) } else { a.min(b) };
    // Each output is the extreme of its window
    let mut out = Vec::with_capacity(src.len());
    for y in 0..h {
        for x in 0..w {
            let (at, limit) = if horizontal { (x, w) } else { (y, h) };
            let window = (0..=2 * k).map(|d| {
                let i = (at + d).checked_sub(k).filter(|&i| i < limit);
                let index = i.map(|i| if horizontal { y * w + i } else { i * w + x });
                index.and_then(|i| src.get(i)).copied().unwrap_or(edge)
            });
            out.push(window.fold(if grow { 0.0 } else { 1.0 }, pick));
        }
    }
    out
}

/// The plane grown (positive `r`, a maximum filter) or shrunk (negative) by `r` pixels with a square window.
#[must_use]
pub fn morph(plane: Vec<f32>, w: usize, h: usize, r: f64) -> Vec<f32> {
    let k = jmin(64.0, js::round(r.abs()));
    // Nothing to do, also for NaN
    if !(k >= 1.0) || w == 0 || h == 0 {
        return plane;
    }
    // Two separable passes: across, then down
    let k = k as usize;
    let across = extreme(&plane, w, h, k, r > 0.0, true);
    extreme(&across, w, h, k, r > 0.0, false)
}
