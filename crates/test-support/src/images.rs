//! PNG files and the pixel compares: `$SRC` `testing/compare-images.ts` and the D5 bar of ARCHITECTURE §17.3.

use crate::{FixtureError, read};
use std::path::Path;
use vd_contracts::Bitmap;

/// A pixel counts as different when a channel differs by more than this (D5).
pub const D5_LEVELS: u8 = 2;

/// The result of comparing two bitmaps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageDiff {
    pub same_size: bool,
    pub different_pixels: u64,
    pub total_pixels: u64,
    pub max_channel_delta: u8,
    /// The pixel with the largest difference, when any pixel differs at all.
    pub worst: Option<(u32, u32)>,
}

impl ImageDiff {
    /// Different pixels as a percentage.
    #[must_use]
    pub fn percent(&self) -> f64 {
        if self.total_pixels == 0 { 0.0 } else { self.different_pixels as f64 * 100.0 / self.total_pixels as f64 }
    }

    /// D5: same size and at most 0.1 % of the pixels different. Integers, so the boundary is exact.
    #[must_use]
    pub fn within_d5(&self) -> bool {
        self.same_size && self.different_pixels.saturating_mul(1000) <= self.total_pixels
    }
}

impl std::fmt::Display for ImageDiff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The text of a failed oracle test: how much differs, by how much and where
        // Sizes that differ have no percentage worth printing
        if !self.same_size {
            return f.write_str("different sizes");
        }
        write!(f, "{:.4} % of pixels differ, largest channel difference {}", self.percent(), self.max_channel_delta)?;
        match self.worst {
            Some((x, y)) => write!(f, " at ({x}, {y})"),
            None => Ok(()),
        }
    }
}

/// Counts the pixels that have a channel differing by more than `threshold`. Different sizes are not compared:
/// every pixel of `a` counts as different.
#[must_use]
pub fn compare_images(a: &Bitmap, b: &Bitmap, threshold: u8) -> ImageDiff {
    let total_pixels = u64::from(a.width) * u64::from(a.height);
    // A short buffer counts as a different size, so nothing is compared past its end
    if (a.width, a.height, a.rgba.len()) != (b.width, b.height, b.rgba.len()) {
        return ImageDiff {
            same_size: false,
            different_pixels: total_pixels,
            total_pixels,
            max_channel_delta: 255,
            worst: None,
        };
    }
    let mut diff = ImageDiff { same_size: true, different_pixels: 0, total_pixels, max_channel_delta: 0, worst: None };
    for (i, (p, q)) in a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0).enumerate() {
        // The largest channel difference of this pixel
        let delta = p.iter().zip(q).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
        diff.different_pixels += u64::from(delta > threshold);
        // Remember the first pixel that reaches the largest difference
        if delta > diff.max_channel_delta {
            diff.max_channel_delta = delta;
            let i = i as u64;
            let width = u64::from(a.width.max(1));
            diff.worst = Some(((i % width) as u32, (i / width) as u32));
        }
    }
    diff
}

/// Reads any PNG as RGBA with 8 bits per channel.
pub fn read_png(path: &Path) -> Result<Bitmap, FixtureError> {
    let bad = |reason: String| FixtureError::Bad { path: path.to_owned(), reason };
    let mut decoder = png::Decoder::new(std::io::Cursor::new(read(path)?));
    // Palettes and low bit depths become 8-bit channels; 16-bit is cut to 8
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| bad(e.to_string()))?;
    // The decoder knows the size from the header; an overflow gives None
    let size = reader.output_buffer_size().ok_or_else(|| bad("image too large".into()))?;
    let mut buffer = vec![0; size];
    let info = reader.next_frame(&mut buffer).map_err(|e| bad(e.to_string()))?;
    buffer.truncate(info.buffer_size());
    // Spread every layout to four channels; a missing alpha is opaque
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => buffer.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
        png::ColorType::Grayscale => buffer.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buffer.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect(),
        png::ColorType::Indexed => return Err(bad("palette was not expanded".into())),
    };
    Ok(Bitmap { width: info.width, height: info.height, rgba: rgba.into() })
}

/// Writes a bitmap as an RGBA PNG.
pub fn write_png(path: &Path, bitmap: &Bitmap) -> Result<(), FixtureError> {
    let bad = |reason: String| FixtureError::Bad { path: path.to_owned(), reason };
    // Used to keep the failing picture next to the expected one
    // `finish` reports a failed write that dropping the writer would hide
    let file = std::fs::File::create(path).map_err(|source| FixtureError::Io { path: path.to_owned(), source })?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), bitmap.width, bitmap.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| bad(e.to_string()))?;
    writer.write_image_data(&bitmap.rgba).map_err(|e| bad(e.to_string()))?;
    writer.finish().map_err(|e| bad(e.to_string()))
}
