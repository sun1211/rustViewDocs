//! Averaging a picture in whole blocks before it is drawn much smaller than it is (`$SRC` `raster/reduce.ts`):
//! sampling a large picture at its output pixels skips most of it and shows as speckle.

// Pixel loops over sizes that are checked first: indexes stay inside the buffers they were computed from
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::sync::Arc;

use vd_contracts::Bitmap;

use super::jmax;
use crate::js;

/// Most source pixels one reduction reads; larger pictures are not reduced.
const MAX_SOURCE_PIXELS: u64 = 128 * 1024 * 1024;

/// Where the reduced copies of one picture are kept between draws: the engine's picture cache.
pub trait ReducedCopies {
    /// The copy for this factor pair, made with `make` when there is none.
    fn reduced(&self, bx: u32, by: u32, make: &dyn Fn() -> Bitmap) -> Bitmap;
}

/// The picture averaged in blocks of `fx` × `fy` pixels, weighted by alpha so transparent pixels do not darken the
/// edges. `None` when no reduction applies. The result is `floor(width / fx)` × `floor(height / fy)`.
#[must_use]
pub fn reduce_box(picture: &Bitmap, fx: f64, fy: f64, cache: Option<&dyn ReducedCopies>) -> Option<Bitmap> {
    let (bx, by) = (jmax(1.0, fx.floor()), jmax(1.0, fy.floor()));
    let (width, height) = (f64::from(picture.width), f64::from(picture.height));
    // Nothing to do for factors below two, tiny pictures or absurd sizes
    let small = bx == 1.0 && by == 1.0;
    let pixels = u64::from(picture.width) * u64::from(picture.height);
    if small || pixels > MAX_SOURCE_PIXELS || !(width >= bx && height >= by) {
        return None;
    }
    // The cache, when there is one, keeps the copy
    let (bx, by) = (js::to_u32(bx), js::to_u32(by));
    let make = || average_blocks(picture, bx, by);
    Some(match cache {
        Some(cache) => cache.reduced(bx, by, &make),
        None => make(),
    })
}

/// Each output pixel is the alpha-weighted mean of a `bx` × `by` block of the source.
fn average_blocks(picture: &Bitmap, bx: u32, by: u32) -> Bitmap {
    let (width, height) = (picture.width / bx.max(1), picture.height / by.max(1));
    let (bw, bh, source_width) = (bx as usize, by as usize, picture.width as usize);
    let mut out = vec![0u8; width as usize * height as usize * 4];
    let area = f64::from(bx) * f64::from(by);
    // One output pixel for each block
    for (index, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (index % (width as usize).max(1), index / (width as usize).max(1));
        // Integer sums, exact in `f64` as well
        let (mut r, mut g, mut b, mut a) = (0u64, 0u64, 0u64, 0u64);
        // Row by row through the block
        for j in 0..bh {
            let from = ((y * bh + j) * source_width + x * bw) * 4;
            let row = picture.rgba.get(from..from + bw * 4).unwrap_or_default();
            for &[sr, sg, sb, sa] in row.as_chunks::<4>().0 {
                let weight = u64::from(sa);
                r += u64::from(sr) * weight;
                g += u64::from(sg) * weight;
                b += u64::from(sb) * weight;
                a += weight;
            }
        }
        // Colours weighted by alpha; the alpha is the plain average
        let put = |sum: u64| js::to_u8(js::round(sum as f64 / a as f64));
        if a > 0 {
            pixel[..3].copy_from_slice(&[put(r), put(g), put(b)]);
        }
        if let Some(alpha) = pixel.last_mut() {
            *alpha = js::to_u8(js::round(a as f64 / area));
        }
    }
    Bitmap { width, height, rgba: Arc::from(out) }
}
