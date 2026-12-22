//! Device-independent bitmaps inside metafile records.

use super::bytes::Bytes;

/// Largest bitmap in pixels.
const MAX_PIXELS: u64 = 40_000_000;

const ROP_SRCAND: u32 = 0x0088_00c6;
const ROP_SRCPAINT: u32 = 0x00ee_0086;
const ROP_SRCINVERT: u32 = 0x0066_0046;
pub(super) const ROP_SRCCOPY: u32 = 0x00cc_0020;

/// A decoded bitmap, rows top down.
pub(super) struct Rgba {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) px: Vec<u8>,
}

/// How a bitmap meets the paper.
#[derive(Clone, Copy)]
pub(super) enum Blend {
    Rop(u32),
    Alpha { constant: u8, per_pixel: bool },
}

/// The fields of a `BITMAPINFOHEADER`.
struct Header {
    width: u32,
    height: u32,
    top_down: bool,
    bpp: u16,
    masks: [u32; 3],
    palette_at: usize,
    palette_len: usize,
}

/// `None` for compressed or unsupported bitmaps.
fn header(info: Bytes) -> Option<Header> {
    // A negative height means the rows are stored top down
    // BITFIELDS masks follow a 40-byte header
    // A colour count of 0 means all of the depth
    let (size, width, height) = (info.u32(0)?, info.i32(4)?, info.i32(8)?);
    let (bpp, compression, used) = (info.u16(14)?, info.u32(16)?, info.u32(32)?);
    let depth = matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32);
    if size < 40 || width <= 0 || height == 0 || !depth || !matches!(compression, 0 | 3) {
        return None;
    }
    // BI_BITFIELDS masks, else 5-5-5 for 16 bits and 8-8-8 otherwise
    let masks = match compression {
        3 => [40, 44, 48].map(|at| info.u32(at).unwrap_or(0)),
        _ if bpp == 16 => [0x7c00, 0x03e0, 0x001f],
        _ => [0x00ff_0000, 0x0000_ff00, 0x0000_00ff],
    };
    let palette_len = if bpp <= 8 {
        let all = 1u32 << bpp;
        if used == 0 { all } else { used.min(all) }
    } else {
        used.min(256)
    };
    let extra = if compression == 3 && size == 40 { 12 } else { 0 };
    Some(Header {
        width: width.unsigned_abs(),
        height: height.unsigned_abs(),
        top_down: height < 0,
        bpp,
        masks,
        palette_at: (size as usize).saturating_add(extra),
        palette_len: palette_len as usize,
    })
}

/// The bytes of a bitmap's header, masks and palette, so the bits follow them.
pub(super) fn info_len(dib: Bytes) -> Option<usize> {
    // Only for bitmaps that can be decoded
    header(dib).map(|h| h.palette_at.saturating_add(h.palette_len.saturating_mul(4)))
}

/// One channel of a masked pixel value, scaled to 8 bits.
fn field(value: u32, mask: u32) -> u8 {
    // An empty mask gives nothing
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = f64::from(mask >> shift);
    (f64::from((value & mask) >> shift) * 255.0 / max + 0.5).floor() as u8
}

impl Header {
    /// Pixel `x` of a stored row as RGBA.
    fn pixel(&self, row: &[u8], x: usize, palette: &[u8], keep_alpha: bool) -> [u8; 4] {
        // Palette entries are stored blue first
        // Missing bytes and entries read as zero
        // Only 32 bits can carry alpha
        let byte = |i: usize| row.get(i).copied().unwrap_or(0);
        let indexed = |i: usize| {
            let at = i.saturating_mul(4);
            let channel = |c: usize| palette.get(at.saturating_add(c)).copied().unwrap_or(0);
            [channel(2), channel(1), channel(0), 255]
        };
        // Indexed depths use the palette, 24 bits are BGR, 16 and 32 use the masks
        match self.bpp {
            1 => indexed(usize::from((byte(x >> 3) >> (7u32.saturating_sub((x & 7) as u32))) & 1)),
            4 => indexed(usize::from(if x & 1 != 0 { byte(x >> 1) & 15 } else { byte(x >> 1) >> 4 })),
            8 => indexed(usize::from(byte(x))),
            24 => {
                let at = x.saturating_mul(3);
                [byte(at.saturating_add(2)), byte(at.saturating_add(1)), byte(at), 255]
            }
            16 => {
                let at = x.saturating_mul(2);
                let value = u32::from(u16::from_le_bytes([byte(at), byte(at.saturating_add(1))]));
                let [r, g, b] = self.masks.map(|mask| field(value, mask));
                [r, g, b, 255]
            }
            _ => {
                let at = x.saturating_mul(4);
                let value = u32::from_le_bytes([0, 1, 2, 3].map(|i| byte(at.saturating_add(i))));
                let [r, g, b] = self.masks.map(|mask| field(value, mask));
                [r, g, b, if keep_alpha { (value >> 24) as u8 } else { 255 }]
            }
        }
    }
}

/// Decodes the part of a bitmap that `source` = `[x, y, w, h]` selects, with the part of `target` it fills. A source
/// size that is not positive means the whole bitmap; clipping shrinks and shifts the target by the same ratio.
pub(super) fn decode(
    info: Bytes,
    bits: Bytes,
    keep_alpha: bool,
    source: [i64; 4],
    target: [f64; 4],
) -> Option<(Rgba, [f64; 4])> {
    // The source rectangle is clipped to the bitmap
    // The target shrinks by the same ratio
    // Rows are read in the order they are stored
    let header = header(info)?;
    let pixels = u64::from(header.width).saturating_mul(u64::from(header.height));
    if pixels > MAX_PIXELS {
        return None;
    }
    let (width, height) = (i64::from(header.width), i64::from(header.height));
    // Rows are padded to four bytes; the bits must cover every row
    let stride = (header.width as usize)
        .saturating_mul(usize::from(header.bpp))
        .saturating_add(31)
        .div_euclid(32)
        .saturating_mul(4);
    let data = bits.slice(0, stride.saturating_mul(header.height as usize))?;
    let palette = info.slice(header.palette_at, header.palette_len.saturating_mul(4))?;
    let [sx, sy, sw, sh] = if source[2] > 0 && source[3] > 0 { source } else { [0, 0, width, height] };
    // Bottom-up bitmaps count y from the bottom
    let top = if header.top_down { sy } else { height.saturating_sub(sy).saturating_sub(sh) };
    let (x0, x1) = (sx.max(0), sx.saturating_add(sw).min(width));
    let (r0, r1) = (top.max(0), top.saturating_add(sh).min(height));
    if x1 <= x0 || r1 <= r0 {
        return None;
    }
    let [dx, dy, dw, dh] = target;
    let (kx, ky) = (dw / sw as f64, dh / sh as f64);
    let out_rect = [
        dx + x0.saturating_sub(sx) as f64 * kx,
        dy + r0.saturating_sub(top) as f64 * ky,
        x1.saturating_sub(x0) as f64 * kx,
        r1.saturating_sub(r0) as f64 * ky,
    ];
    // Only the clipped columns and rows are decoded
    let (out_w, out_h) = (x1.saturating_sub(x0) as usize, r1.saturating_sub(r0) as usize);
    let mut px = vec![0u8; out_w.saturating_mul(out_h).saturating_mul(4)];
    for (line, y) in px.chunks_exact_mut(out_w.saturating_mul(4)).zip(r0..r1) {
        let stored = if header.top_down { y } else { height.saturating_sub(1).saturating_sub(y) } as usize;
        let start = stored.saturating_mul(stride).min(data.0.len());
        let row = data.0.get(start..).unwrap_or_default();
        for (out, x) in line.as_chunks_mut::<4>().0.iter_mut().zip(x0..x1) {
            *out = header.pixel(row, x as usize, palette.0, keep_alpha);
        }
    }
    Some((Rgba { width: out_w as u32, height: out_h as u32, px }, out_rect))
}

impl Rgba {
    /// Applies a blend as over white paper: `SRCAND` drops white pixels, `SRCPAINT` and `SRCINVERT` black ones, and
    /// alpha blends unpremultiply and scale alpha.
    pub(super) fn prepare(&mut self, blend: Blend) {
        // Raster operations make pixels that would not change the paper clear
        // The colour of a clear pixel is kept
        for pixel in self.px.as_chunks_mut::<4>().0 {
            let [r, g, b, a] = pixel;
            match blend {
                Blend::Rop(rop) => {
                    let white = *r == 255 && *g == 255 && *b == 255;
                    let black = *r == 0 && *g == 0 && *b == 0;
                    if (rop == ROP_SRCAND && white) || (matches!(rop, ROP_SRCPAINT | ROP_SRCINVERT) && black) {
                        *a = 0;
                    }
                }
                Blend::Alpha { constant, per_pixel } => {
                    // Straighten premultiplied colour, then apply the constant alpha
                    if per_pixel && *a > 0 && *a < 255 {
                        let alpha = f64::from(*a);
                        for c in [r, g, b] {
                            *c = (f64::from(*c) * 255.0 / alpha + 0.5).floor().min(255.0) as u8;
                        }
                    }
                    *a = (u32::from(*a).saturating_mul(u32::from(constant)) / 255) as u8;
                }
            }
        }
    }

    /// Mirrors left to right and top to bottom.
    pub(super) fn flip(&mut self, horizontal: bool, vertical: bool) {
        // Each row in place
        let row = (self.width as usize).saturating_mul(4).max(4);
        if horizontal {
            for line in self.px.chunks_exact_mut(row) {
                line.as_chunks_mut::<4>().0.reverse();
            }
        }
        // Reversing all pixels swaps the rows and also mirrors each, which is then undone
        if vertical {
            let pixels = self.px.as_chunks_mut::<4>().0;
            pixels.reverse();
            for line in self.px.chunks_exact_mut(row) {
                line.as_chunks_mut::<4>().0.reverse();
            }
        }
    }
}
