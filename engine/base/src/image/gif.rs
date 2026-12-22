//! GIF: the first frame only (`$SRC` `image/gif.ts`). One difference: `$SRC` builds each new LZW entry from the last
//! pixel of the current run instead of its first, which draws wrong pixels; this follows the format.

use vd_contracts::Bitmap;

use super::{le, picture};

/// Codes are at most 12 bits.
const TABLE: usize = 4096;

pub(super) fn decode(bytes: &[u8], max_pixels: u64) -> Option<Bitmap> {
    // Header and logical screen size
    if bytes.len() < 13 || !bytes.starts_with(b"GIF") {
        return None;
    }
    let (width, height) = (le(bytes, 6, 2) as usize, le(bytes, 8, 2) as usize);
    if width == 0 || height == 0 || (width as u64).saturating_mul(height as u64) > max_pixels {
        return None;
    }
    let mut at = 13usize;
    let mut global: &[u8] = &[];
    let screen_flags = le(bytes, 10, 1);
    // The global colour table follows the screen descriptor when flagged
    if screen_flags & 0x80 != 0 {
        global = table_at(bytes, at, screen_flags);
        at = at.saturating_add(table_len(screen_flags));
    }
    let mut transparent = None;
    // Extensions come first; the first image ends the walk
    while let Some(&block) = bytes.get(at) {
        at = at.saturating_add(1);
        match block {
            0x21 => at = extension(bytes, at, &mut transparent),
            0x2c => return frame(bytes, at, (width, height), global, transparent, max_pixels),
            _ => break,
        }
    }
    None
}

/// The bytes a colour table of these flags takes.
fn table_len(flags: u32) -> usize {
    // Three bytes for each of 2^(n+1) colours
    3usize << ((flags & 7).saturating_add(1))
}

fn table_at(bytes: &[u8], at: usize, flags: u32) -> &[u8] {
    // A table cut off by the end of the file keeps what there is
    let from = at.min(bytes.len());
    bytes.get(from..from.saturating_add(table_len(flags)).min(bytes.len())).unwrap_or_default()
}

/// Skips an extension, noting the transparent index of a graphic control extension; returns where it ends.
fn extension(bytes: &[u8], mut at: usize, transparent: &mut Option<u8>) -> usize {
    // Only the transparency of a frame is used
    let label = bytes.get(at).copied();
    at = at.saturating_add(1);
    if label == Some(0xf9) && le(bytes, at.saturating_add(1), 1) & 1 != 0 {
        *transparent = bytes.get(at.saturating_add(4)).copied();
    }
    // Sub-blocks, each with its length, up to a zero
    while let Some(&len) = bytes.get(at).filter(|&&len| len > 0) {
        at = at.saturating_add(usize::from(len)).saturating_add(1);
    }
    at.saturating_add(1)
}

/// The image at `at`, painted into a canvas of the screen size.
fn frame(
    bytes: &[u8],
    mut at: usize,
    screen: (usize, usize),
    global: &[u8],
    transparent: Option<u8>,
    max_pixels: u64,
) -> Option<Bitmap> {
    // Position and size of the frame, then its flags
    // A local colour table replaces the global one
    // Indices are painted over a clear canvas; what falls outside is dropped
    let field = |i: usize| le(bytes, at.saturating_add(i), 2) as usize;
    let (left, top, frame_w, frame_h) = (field(0), field(2), field(4), field(6));
    let flags = le(bytes, at.saturating_add(8), 1);
    at = at.saturating_add(9);
    // A frame larger than the budget is refused: `$SRC` would walk billions of pixels outside the screen
    let pixels = frame_w.saturating_mul(frame_h);
    if pixels as u64 > max_pixels {
        return None;
    }
    let mut colours = global;
    if flags & 0x80 != 0 {
        colours = table_at(bytes, at, flags);
        at = at.saturating_add(table_len(flags));
    }
    let min_code = bytes.get(at).copied().unwrap_or(2);
    at = at.saturating_add(1);
    // The image data is split into sub-blocks; bytes missing at the end read as zero
    let mut data = Vec::new();
    while let Some(&len) = bytes.get(at).filter(|&&len| len > 0) {
        let len = usize::from(len);
        data.extend((1..=len).map(|i| bytes.get(at.saturating_add(i)).copied().unwrap_or(0)));
        at = at.saturating_add(len).saturating_add(1);
    }
    let indices = lzw(&data, min_code, pixels);
    let (width, height) = screen;
    let mut out = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
    // Interlaced frames store their rows in four passes
    let order = if flags & 0x40 != 0 { interlace_order(frame_h) } else { (0..frame_h).collect() };
    for (r, row) in order.into_iter().enumerate() {
        let y = row.saturating_add(top);
        for x in 0..frame_w {
            let index = indices.get(r.saturating_mul(frame_w).saturating_add(x)).copied().unwrap_or(0);
            let xx = x.saturating_add(left);
            if xx >= width || y >= height || Some(index) == transparent {
                continue;
            }
            let base = usize::from(index).saturating_mul(3);
            let colour = |i: usize| colours.get(base.saturating_add(i)).copied().unwrap_or(0);
            let start = y.saturating_mul(width).saturating_add(xx).saturating_mul(4);
            if let Some(pixel) = out.get_mut(start..start.saturating_add(4)) {
                pixel.copy_from_slice(&[colour(0), colour(1), colour(2), 255]);
            }
        }
    }
    Some(picture(width, height, out))
}

/// Row order of an interlaced frame: every 8th from 0, every 8th from 4, every 4th from 2, every 2nd from 1.
fn interlace_order(height: usize) -> Vec<usize> {
    // Four passes over the rows
    [(0, 8), (4, 8), (2, 4), (1, 2)].into_iter().flat_map(|(start, step)| (start..height).step_by(step)).collect()
}

/// The dictionary of the decompression: each entry is a shorter entry followed by one pixel.
struct Dictionary {
    prefix: [u16; TABLE],
    suffix: [u8; TABLE],
    first: [u8; TABLE],
}

/// "No shorter entry": a single pixel.
const ROOT: u16 = u16::MAX;

impl Dictionary {
    /// Appends the pixels of `code` to `stack`, last pixel first.
    fn unwind(&self, code: usize, stack: &mut Vec<u8>) {
        // Entries point at shorter entries, so the walk goes backwards
        let mut at = code;
        // Bounded, so a looping table cannot hang
        while stack.len() < TABLE {
            stack.push(self.suffix.get(at).copied().unwrap_or(0));
            match self.prefix.get(at) {
                Some(&next) if next != ROOT => at = usize::from(next),
                _ => break,
            }
        }
    }

    /// The entry `next` = the entry `previous` followed by `pixel`.
    fn add(&mut self, next: usize, previous: usize, pixel: u8) {
        // An entry past the table is dropped
        // The first pixel is carried along for the next repeat
        let first = self.first.get(previous).copied().unwrap_or(0);
        if let (Some(p), Some(s), Some(f)) =
            (self.prefix.get_mut(next), self.suffix.get_mut(next), self.first.get_mut(next))
        {
            (*p, *s, *f) = (u16::try_from(previous).unwrap_or(ROOT), pixel, first);
        }
    }
}

/// LZW with codes that grow from `min_code` + 1 bits to 12, giving at most `max` pixel indices.
fn lzw(data: &[u8], min_code: u8, max: usize) -> Vec<u8> {
    // Single pixels are the first entries
    // A clear code starts the table again
    // The table grows the code width as it fills
    let mut out = vec![0u8; max];
    // The format allows 2 to 8; codes past 11 bits leave no room in the table
    if min_code > 11 {
        return out;
    }
    let clear = 1usize << min_code;
    let (end, first_size) = (clear.saturating_add(1), u32::from(min_code).saturating_add(1));
    let mut table = Box::new(Dictionary { prefix: [0; TABLE], suffix: [0; TABLE], first: [0; TABLE] });
    for (k, (prefix, (suffix, first))) in
        table.prefix.iter_mut().zip(table.suffix.iter_mut().zip(table.first.iter_mut())).enumerate().take(clear)
    {
        (*prefix, *suffix, *first) = (ROOT, k as u8, k as u8);
    }
    let (mut size, mut next, mut previous) = (first_size, end.saturating_add(1), None::<usize>);
    let (mut written, mut bits, mut buffer, mut input) = (0usize, 0u32, 0u32, data.iter());
    let mut stack = Vec::with_capacity(TABLE);
    while written < max {
        // Codes are packed least significant bit first
        while bits < size {
            let Some(&byte) = input.next() else { break };
            buffer |= u32::from(byte) << bits;
            bits = bits.saturating_add(8);
        }
        if bits < size {
            break;
        }
        let code = (buffer & 1u32.wrapping_shl(size).wrapping_sub(1)) as usize;
        buffer >>= size;
        bits = bits.saturating_sub(size);
        if code == clear {
            (size, next, previous) = (first_size, end.saturating_add(1), None);
            continue;
        }
        if code == end {
            break;
        }
        stack.clear();
        // A code one past the table repeats the previous entry and its first pixel
        if code >= next {
            let Some(previous) = previous else { break };
            stack.push(table.first.get(previous).copied().unwrap_or(0));
            table.unwind(previous, &mut stack);
        } else {
            table.unwind(code, &mut stack);
        }
        // The stack holds the run backwards: its top is the first pixel
        let head = stack.last().copied().unwrap_or(0);
        for (to, &pixel) in out.iter_mut().skip(written).zip(stack.iter().rev()) {
            *to = pixel;
        }
        written = written.saturating_add(stack.len()).min(max);
        if let Some(previous) = previous.filter(|_| next < TABLE) {
            table.add(next, previous, head);
            next = next.saturating_add(1);
            if next == 1 << size && size < 12 {
                size = size.saturating_add(1);
            }
        }
        previous = Some(code);
    }
    out
}
