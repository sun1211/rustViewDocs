//! Image decoding with a pixel budget checked before anything is allocated (`$SRC` `image/*`).

mod bmp;
mod gif;
mod jpeg;
mod metafile;
mod picture_cache;
mod png;

use std::sync::Arc;

pub use jpeg::JpegScale;
pub use metafile::{
    MetaItem, MetaPicture, TextAlign, TextRun, VerticalAlign, is_metafile, metafile_items, parse_metafile,
};
pub use picture_cache::{Owner, PictureCache, Scope};
pub use png::encode_png;
use vd_contracts::Bitmap;

/// Largest image (pixels) decoded for display.
pub const MAX_IMAGE_PIXELS: u64 = 40_000_000;

/// The smallest painter block (source pixels per device pixel) at which a picture is decoded reduced: thumbnails and
/// overviews. A page-sized draw is zoomed in and out, and decoding again for each step costs more than it saves.
pub const MIN_REDUCED_BLOCK: f64 = 8.0;

/// A decoded picture of `width` × `height` straight-alpha RGBA pixels.
pub(crate) fn picture(width: usize, height: usize, rgba: Vec<u8>) -> Bitmap {
    // Every caller has checked the size against the pixel budget, so both fit
    let narrow = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    Bitmap { width: narrow(width), height: narrow(height), rgba: Arc::from(rgba) }
}

/// Big-endian number of `len` bytes at `at`; bytes past the end read as zero.
pub(crate) fn be(bytes: &[u8], at: usize, len: usize) -> u32 {
    let byte = |i: usize| bytes.get(at.saturating_add(i)).copied().unwrap_or(0);
    (0..len).fold(0, |value, i| (value << 8) | u32::from(byte(i)))
}

/// Little-endian number of `len` bytes at `at`; bytes past the end read as zero.
pub(crate) fn le(bytes: &[u8], at: usize, len: usize) -> u32 {
    // The same, least significant first
    let byte = |i: usize| bytes.get(at.saturating_add(i)).copied().unwrap_or(0);
    (0..len).rev().fold(0, |value, i| (value << 8) | u32::from(byte(i)))
}

/// Decodes by content signature, because the type named in a file can be wrong. Only a JPEG can be reduced.
/// `None` when the bytes are not a supported picture, are damaged or are above `max_pixels`.
#[must_use]
pub fn decode_image(bytes: &[u8], max_pixels: u64, scale: JpegScale) -> Option<Bitmap> {
    // Each decoder checks the pixel budget itself
    // PNG, JPEG, GIF, BMP
    match bytes {
        [0x89, 0x50, ..] => png::decode(bytes, max_pixels),
        [0xff, 0xd8, ..] => jpeg::decode(bytes, max_pixels, scale),
        [0x47, 0x49, ..] => gif::decode(bytes, max_pixels),
        [0x42, 0x4d, ..] => bmp::decode(bytes, max_pixels),
        _ => None,
    }
}

/// Width and height without decoding, for pictures whose size a document does not store.
#[must_use]
pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    // The IHDR of a PNG, the screen of a GIF
    match bytes {
        [0x89, 0x50, ..] if bytes.len() > 24 => Some((be(bytes, 16, 4), be(bytes, 20, 4))),
        [0x47, 0x49, ..] if bytes.len() > 10 => Some((le(bytes, 6, 2), le(bytes, 8, 2))),
        [0xff, 0xd8, ..] => jpeg_size(bytes),
        _ => None,
    }
}

/// Walks to the first frame header of a JPEG.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    // Segments are skipped by their length
    let mut at = 2usize;
    while at.saturating_add(9) < bytes.len() {
        if bytes.get(at) != Some(&0xff) {
            at = at.saturating_add(1);
            continue;
        }
        let marker = bytes.get(at.saturating_add(1)).copied().unwrap_or(0);
        // C4, C8 and CC are tables, not frames
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return Some((be(bytes, at.saturating_add(7), 2), be(bytes, at.saturating_add(5), 2)));
        }
        at = at.saturating_add(2).saturating_add(be(bytes, at.saturating_add(2), 2) as usize);
    }
    None
}

/// The reduction for a picture drawn into `device_w` × `device_h` device pixels, over the part a crop (left, top,
/// right, bottom) leaves visible. 1 for anything that is not a JPEG or cannot be sized.
#[must_use]
pub fn reduction_for(bytes: &[u8], device_w: f64, device_h: f64, crop: [f64; 4]) -> JpegScale {
    // A crop hides part of the source, so less has to show
    if !bytes.starts_with(&[0xff, 0xd8]) || device_w.is_nan() || device_h.is_nan() {
        return JpegScale::Full;
    }
    let Some((w, h)) = image_size(bytes).filter(|_| device_w > 0.0 && device_h > 0.0) else { return JpegScale::Full };
    let [left, top, right, bottom] = crop;
    // Source pixels per device pixel along each axis
    let fx = f64::from(w) * (1.0 - left - right).max(0.0) / device_w;
    let fy = f64::from(h) * (1.0 - top - bottom).max(0.0) / device_h;
    reduction_of(fx, fy)
}

/// The largest of 8, 4 and 2 that divides the painter's block size on both axes, so that a reduced decode followed by
/// the painter's own averaging is the same filter; 1 when none does or the block is under [`MIN_REDUCED_BLOCK`].
#[must_use]
pub fn reduction_of(fx: f64, fy: f64) -> JpegScale {
    // Whole source pixels per device pixel
    let (bx, by) = (fx.floor(), fy.floor());
    // Page-sized draws are never reduced
    if bx < MIN_REDUCED_BLOCK || by < MIN_REDUCED_BLOCK {
        return JpegScale::Full;
    }
    let divides = |d: f64| bx % d == 0.0 && by % d == 0.0;
    match () {
        () if divides(8.0) => JpegScale::Eighth,
        () if divides(4.0) => JpegScale::Quarter,
        () if divides(2.0) => JpegScale::Half,
        () => JpegScale::Full,
    }
}
