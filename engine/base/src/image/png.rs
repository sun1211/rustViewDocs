//! PNG: all colour types, bit depths 1 to 16, Adam7 interlace, `tRNS` (`$SRC` `image/png.ts`). Checksums are not
//! verified, so a damaged file still shows what it can.

use vd_contracts::Bitmap;

use super::{be, picture};
use crate::deflate::inflate;

const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// The passes of an image: first column, first row, column step, row step.
const ADAM7: [[usize; 4]; 7] =
    [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]];

/// What the chunks say.
#[derive(Default)]
struct Chunks<'a> {
    width: usize,
    height: usize,
    depth: u8,
    colour: u8,
    interlace: u8,
    palette: &'a [u8],
    trns: Option<&'a [u8]>,
    data: Vec<u8>,
}

/// Walks the chunks: length, type, data, checksum.
fn read_chunks(bytes: &[u8]) -> Chunks<'_> {
    // A chunk cut off by the end keeps what there is
    // The header, palette, transparency and data are used
    // Data chunks are joined into one stream
    let mut chunks = Chunks::default();
    let mut at = 8usize;
    while at.saturating_add(8) <= bytes.len() {
        let len = be(bytes, at, 4) as usize;
        let from = at.saturating_add(8);
        let data = bytes.get(from..from.saturating_add(len).min(bytes.len())).unwrap_or_default();
        let byte = |i: usize| bytes.get(at.saturating_add(i)).copied().unwrap_or(0);
        match bytes.get(at.saturating_add(4)..from) {
            Some(b"IHDR") => {
                chunks.width = be(bytes, from, 4) as usize;
                chunks.height = be(bytes, at.saturating_add(12), 4) as usize;
                (chunks.depth, chunks.colour, chunks.interlace) = (byte(16), byte(17), byte(20));
            }
            Some(b"PLTE") => chunks.palette = data,
            Some(b"tRNS") => chunks.trns = Some(data),
            Some(b"IDAT") => chunks.data.extend_from_slice(data),
            Some(b"IEND") => break,
            _ => {}
        }
        at = at.saturating_add(12).saturating_add(len);
    }
    chunks
}

/// `unzlibSync` of `fflate`: the header is checked, the last four bytes (the checksum) are dropped.
fn unzlib(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let (&method, &flags) = (data.first()?, data.get(1)?);
    let header = u32::from(u16::from_be_bytes([method, flags]));
    // Deflate with a window of at most 32 KiB, and the check bits of RFC 1950
    if method & 15 != 8 || method >> 4 > 7 || !header.is_multiple_of(31) {
        return None;
    }
    // A preset dictionary is never given to the decoder, so such a stream cannot be read
    if flags & 32 != 0 {
        return None;
    }
    inflate(data.get(2..data.len().saturating_sub(4))?, size)
}

/// One pass: its place in the picture and the size of its own rows.
struct Pass {
    x0: usize,
    y0: usize,
    dx: usize,
    dy: usize,
    width: usize,
    height: usize,
    /// Bytes in one row, without the filter byte.
    stride: usize,
}

fn passes(chunks: &Chunks, channels: usize) -> Vec<Pass> {
    // Empty passes have no rows at all
    // Without interlace there is one pass over every pixel
    let layout: &[[usize; 4]] = if chunks.interlace == 0 { &[[0, 0, 1, 1]] } else { &ADAM7 };
    let bits = channels.saturating_mul(usize::from(chunks.depth));
    layout
        .iter()
        .filter_map(|&[x0, y0, dx, dy]| {
            let width = chunks.width.saturating_sub(x0).div_ceil(dx);
            let height = chunks.height.saturating_sub(y0).div_ceil(dy);
            let stride = width.saturating_mul(bits).div_ceil(8);
            (width > 0 && height > 0).then_some(Pass { x0, y0, dx, dy, width, height, stride })
        })
        .collect()
}

/// Reverses a row filter in place: none, sub, up, average, Paeth.
fn unfilter(line: &mut [u8], previous: &[u8], bpp: usize, filter: u8) {
    // Each byte is predicted from its neighbours
    for i in 0..line.len() {
        // The bytes to the left, above and above left; missing ones are zero
        let at = |row: &[u8], i: Option<usize>| i.and_then(|i| row.get(i)).copied().unwrap_or(0);
        let left = i.checked_sub(bpp);
        let (a, up, c) = (at(line, left), at(previous, Some(i)), at(previous, left));
        let guess = match filter {
            1 => a,
            2 => up,
            3 => a.midpoint(up),
            4 => paeth(a, up, c),
            _ => 0,
        };
        if let Some(byte) = line.get_mut(i) {
            *byte = byte.wrapping_add(guess);
        }
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    // The neighbour closest to a + b - c; ties go to the left, then above
    let p = i16::from(a).saturating_add(i16::from(b)).saturating_sub(i16::from(c));
    // How far each neighbour is from that estimate
    let distance = |v: u8| p.abs_diff(i16::from(v));
    let (pa, pb, pc) = (distance(a), distance(b), distance(c));
    match () {
        () if pa <= pb && pa <= pc => a,
        () if pb <= pc => b,
        () => c,
    }
}

/// One unfiltered row and how to read it.
struct Row<'a> {
    line: &'a [u8],
    chunks: &'a Chunks<'a>,
}

impl Row<'_> {
    fn byte(&self, i: usize) -> u8 {
        // Past the end of a row reads as zero
        self.line.get(i).copied().unwrap_or(0)
    }

    /// The raw value of sample `n` at a depth below 8, packed most significant first.
    fn packed(&self, n: usize) -> u32 {
        let depth = usize::from(self.chunks.depth);
        let per = 8usize.checked_div(depth).unwrap_or(0);
        // A depth of 16 has no packed samples; `$SRC` reads zero there
        let Some(index) = n.checked_div(per) else { return 0 };
        let shift = 8usize.saturating_sub(depth.saturating_mul(n.checked_rem(per).unwrap_or(0).saturating_add(1)));
        (u32::from(self.byte(index)) >> shift) & 1u32.wrapping_shl(depth as u32).wrapping_sub(1)
    }

    /// Sample `n` scaled to 0..255.
    fn sample(&self, n: usize) -> u8 {
        // Depths below 8 are stretched to the full range
        match self.chunks.depth {
            8 => self.byte(n),
            // The high byte
            16 => self.byte(n.saturating_mul(2)),
            depth => {
                let max = f64::from(1u32.wrapping_shl(u32::from(depth)).wrapping_sub(1));
                (f64::from(self.packed(n)) * 255.0 / max + 0.5).floor() as u8
            }
        }
    }

    /// Pixel `x` of the row as RGBA.
    fn pixel(&self, x: usize) -> [u8; 4] {
        // A palette index is not scaled
        // Grey with a transparent value is all or nothing
        // Grey, RGB, palette, grey with alpha, RGBA; `tRNS` supplies alpha
        let channel = |i: usize, per: usize| self.sample(x.saturating_mul(per).saturating_add(i));
        match self.chunks.colour {
            0 => {
                let grey = channel(0, 1);
                [grey, grey, grey, self.grey_alpha(grey)]
            }
            2 => [channel(0, 3), channel(1, 3), channel(2, 3), 255],
            3 => {
                let index = if self.chunks.depth == 8 { u32::from(self.byte(x)) } else { self.packed(x) } as usize;
                let base = index.saturating_mul(3);
                let colour = |i: usize| self.chunks.palette.get(base.saturating_add(i)).copied().unwrap_or(0);
                let alpha = self.chunks.trns.and_then(|t| t.get(index)).copied().unwrap_or(255);
                [colour(0), colour(1), colour(2), alpha]
            }
            4 => {
                let grey = channel(0, 2);
                [grey, grey, grey, channel(1, 2)]
            }
            _ => [channel(0, 4), channel(1, 4), channel(2, 4), channel(3, 4)],
        }
    }

    /// The transparent grey of `tRNS`. `$SRC` compares with the high byte below depth 16 as well.
    fn grey_alpha(&self, grey: u8) -> u8 {
        // Without the chunk every grey is opaque
        match self.chunks.trns {
            Some(trns) if trns.len() >= 2 && trns.first() == Some(&grey) => 0,
            _ => 255,
        }
    }
}

pub(super) fn decode(bytes: &[u8], max_pixels: u64) -> Option<Bitmap> {
    // Filters work on whole bytes, at least one apart
    // Each pass is filtered on its own
    // Signature and the smallest possible file
    if bytes.len() < 33 || !bytes.starts_with(&SIGNATURE) {
        return None;
    }
    let chunks = read_chunks(bytes);
    let (width, height) = (chunks.width, chunks.height);
    // The size is checked before anything is allocated
    let pixels = (width as u64).saturating_mul(height as u64);
    if width == 0 || height == 0 || pixels > max_pixels || !matches!(chunks.depth, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let channels = match chunks.colour {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return None,
    };
    let passes = passes(&chunks, channels);
    // Exactly the bytes the passes need, so a compression bomb cannot grow past them
    let needed =
        passes.iter().fold(0usize, |sum, p| sum.saturating_add(p.stride.saturating_add(1).saturating_mul(p.height)));
    let raw = unzlib(&chunks.data, needed)?;
    let mut out = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
    let bpp = (channels.saturating_mul(usize::from(chunks.depth)) >> 3).max(1);
    let mut at = 0usize;
    for pass in passes {
        let mut previous = vec![0u8; pass.stride];
        for y in 0..pass.height {
            let end = at.saturating_add(1).saturating_add(pass.stride);
            // Short data keeps the rows drawn so far
            let Some(row) = raw.get(at..end) else { return Some(picture(width, height, out)) };
            let (&filter, data) = row.split_first()?;
            at = end;
            let mut line = data.to_vec();
            unfilter(&mut line, &previous, bpp, filter);
            write_row(&mut out, &Row { line: &line, chunks: &chunks }, &pass, y);
            previous = line;
        }
    }
    Some(picture(width, height, out))
}

/// Puts the pixels of one row of a pass into the picture.
fn write_row(out: &mut [u8], row: &Row, pass: &Pass, y: usize) {
    // Pixels outside the picture are dropped
    // The pass says where its pixels land
    let line_start = pass.y0.saturating_add(y.saturating_mul(pass.dy)).saturating_mul(row.chunks.width);
    for x in 0..pass.width {
        let at = line_start.saturating_add(pass.x0).saturating_add(x.saturating_mul(pass.dx)).saturating_mul(4);
        if let Some(pixel) = out.get_mut(at..at.saturating_add(4)) {
            pixel.copy_from_slice(&row.pixel(x));
        }
    }
}

/// Appends a chunk: length, type, data and a checksum over type and data.
fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend(u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    // The checksum covers the type and the data, not the length
    out.extend(kind);
    out.extend(data);
    // CRC-32, bit by bit: the pictures are small
    let crc = kind.iter().chain(data).fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 })
    });
    out.extend((!crc).to_be_bytes());
}

/// Encodes a bitmap as an 8-bit RGBA PNG.
#[must_use]
pub fn encode_png(bitmap: &Bitmap) -> Vec<u8> {
    // Every row starts with filter type 0, none
    let stride = (bitmap.width as usize).saturating_mul(4).max(1);
    let rows: Vec<u8> = bitmap.rgba.chunks(stride).flat_map(|row| std::iter::once(&0).chain(row)).copied().collect();
    let mut header = [bitmap.width.to_be_bytes(), bitmap.height.to_be_bytes()].concat();
    // 8 bits, RGBA, the standard compression and filters, no interlace
    header.extend([8, 6, 0, 0, 0]);
    let mut out = SIGNATURE.to_vec();
    push_chunk(&mut out, b"IHDR", &header);
    push_chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&rows, 6));
    push_chunk(&mut out, b"IEND", &[]);
    out
}
