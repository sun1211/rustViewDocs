//! BMP: uncompressed 24- and 32-bit bitmaps, the forms Office embeds (`$SRC` `image/bmp.ts`).

use vd_contracts::Bitmap;

use super::{le, picture};

pub(super) fn decode(bytes: &[u8], max_pixels: u64) -> Option<Bitmap> {
    // "BM" and a BITMAPINFOHEADER
    if bytes.len() < 54 || !bytes.starts_with(b"BM") {
        return None;
    }
    let offset = le(bytes, 10, 4) as usize;
    let (width, height_raw) = (le(bytes, 18, 4) as i32, le(bytes, 22, 4) as i32);
    let (bpp, compression) = (le(bytes, 28, 2), le(bytes, 30, 4));
    let height = height_raw.unsigned_abs() as usize;
    let width = usize::try_from(width).ok().filter(|&w| w > 0 && height > 0)?;
    // Only BI_RGB, and BI_BITFIELDS assumed to be BGRA
    let supported = matches!(bpp, 24 | 32) && matches!(compression, 0 | 3);
    if !supported || (width as u64).saturating_mul(height as u64) > max_pixels {
        return None;
    }
    let step = if bpp == 32 { 4 } else { 3 };
    // Rows are padded to four bytes
    let stride = width.saturating_mul(bpp as usize).div_ceil(32).saturating_mul(4);
    let has_alpha = bpp == 32 && compression == 3;
    let mut out = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
    for (y, row) in out.chunks_exact_mut(width.saturating_mul(4)).enumerate() {
        // A positive height means the rows are stored bottom up
        let stored = if height_raw > 0 { height.saturating_sub(1).saturating_sub(y) } else { y };
        let start = offset.saturating_add(stored.saturating_mul(stride));
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let at = start.saturating_add(x.saturating_mul(step));
            let byte = |i: usize, missing: u8| bytes.get(at.saturating_add(i)).copied().unwrap_or(missing);
            let alpha = if has_alpha { byte(3, 255) } else { 255 };
            *pixel = [byte(2, 0), byte(1, 0), byte(0, 0), alpha];
        }
    }
    Some(picture(width, height, out))
}
