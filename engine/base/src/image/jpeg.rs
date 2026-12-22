//! JPEG: baseline and progressive Huffman, 1, 3 or 4 components (YCbCr, grey, Adobe CMYK and YCCK), restart markers
//! (`$SRC` `image/jpeg.ts`). Damaged files are read as `$SRC` reads them: bytes past the end are zero, and writes
//! outside a buffer are dropped.
// Every quantity here is bounded before it is used: sides by 65,535, pixels by the budget, sampling factors by 15, bit
// counts by 32; values a file controls freely use wrapping arithmetic. Indexing stays checked.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use vd_contracts::Bitmap;

use super::picture;
use crate::js;

/// Where each of the 64 coefficients of a block goes, in the order they are stored.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

/// The sizes a JPEG can be decoded at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JpegScale {
    #[default]
    Full,
    Half,
    Quarter,
    Eighth,
}

impl JpegScale {
    /// The divisor of each side: 1, 2, 4 or 8.
    #[must_use]
    pub fn denominator(self) -> usize {
        // Each step halves both sides
        match self {
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
            Self::Eighth => 8,
        }
    }
}

/// A Huffman table.
struct Huff {
    /// `length << 16 | code` to symbol: the definition of the code.
    lookup: HashMap<u32, u8>,
    /// For the next 9 bits: `length << 8 | symbol`, or 0 when the code is longer.
    fast: [u16; 512],
}

fn build_huff(counts: &[u8], symbols: &[u8]) -> Huff {
    // Canonical Huffman: codes of one length are consecutive
    let mut lookup = HashMap::new();
    let (mut code, mut k) = (0u32, 0usize);
    for (len, &count) in (1u32..=16).zip(counts.iter().chain(std::iter::repeat(&0))) {
        for _ in 0..count {
            // A table with too many codes overflows its length, as the 32-bit arithmetic of `$SRC` does
            lookup.insert((len << 16) | code, symbols.get(k).copied().unwrap_or(0));
            (code, k) = (code.wrapping_add(1), k.saturating_add(1));
        }
        code = code.wrapping_shl(1);
    }
    let mut fast = [0u16; 512];
    // The 9-bit table is read off the map, shortest code first, so it can only say what the map says
    for len in 1u32..=9 {
        let spare = 9u32.saturating_sub(len);
        for c in 0..(1u32 << len) {
            let Some(&symbol) = lookup.get(&((len << 16) | c)) else { continue };
            let from = (c << spare) as usize;
            let entry = ((len as u16) << 8) | u16::from(symbol);
            for slot in fast.iter_mut().skip(from).take(1 << spare).filter(|slot| **slot == 0) {
                *slot = entry;
            }
        }
    }
    Huff { lookup, fast }
}

struct Component {
    id: Option<u8>,
    h: usize,
    v: usize,
    tq: Option<u8>,
    /// Blocks per row and column, padded to whole MCUs.
    bw: usize,
    bh: usize,
    blocks: Vec<i16>,
    pred: i64,
    dc: Option<usize>,
    ac: Option<usize>,
    eobrun: i64,
}

/// The entropy-coded bits: a `0xFF00` pair is one `0xFF`, and a marker or the end gives zeros from then on.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u32,
    count: u32,
}

impl Bits<'_> {
    /// Takes whole bytes while there is room. It never reads past a marker.
    fn fill(&mut self) {
        // A stuffed zero is skipped, the 0xFF before it is data
        while self.count <= 16 {
            let Some(&byte) = self.data.get(self.at) else { return };
            if byte == 0xff {
                if self.data.get(self.at.saturating_add(1)) != Some(&0) {
                    return;
                }
                self.at = self.at.saturating_add(1);
            }
            self.at = self.at.saturating_add(1);
            // Consumed bits are dropped before a byte is shifted in
            self.buffer = ((self.buffer & ((1 << self.count) - 1)) << 8) | u32::from(byte);
            self.count = self.count.saturating_add(8);
        }
    }

    fn bit(&mut self) -> u32 {
        // Most significant bit first
        // At a marker or the end the stream reads as zeros
        if self.count == 0 {
            self.fill();
            if self.count == 0 {
                return 0;
            }
        }
        self.count = self.count.saturating_sub(1);
        (self.buffer >> self.count) & 1
    }

    /// The next `n` bits as a number.
    fn receive(&mut self, n: u32) -> i32 {
        // At once when enough bits are buffered
        if n <= 16 {
            if self.count < n {
                self.fill();
            }
            if let Some(rest) = self.count.checked_sub(n) {
                self.count = rest;
                return ((self.buffer >> rest) & ((1 << n) - 1)) as i32;
            }
        }
        // Longer counts (a damaged table) and the tail before a marker go bit by bit
        (0..n).fold(0i32, |v, _| v.wrapping_shl(1) | self.bit() as i32)
    }

    fn huff(&mut self, table: Option<&Huff>) -> u32 {
        // A missing table decodes as 0
        let Some(table) = table else { return 0 };
        if self.count < 9 {
            self.fill();
        }
        // Short codes are looked up at once when 9 real bits are there
        if self.count >= 9 {
            let window = (self.buffer >> (self.count - 9)) & 511;
            let entry = table.fast.get(window as usize).copied().unwrap_or(0);
            if entry != 0 {
                self.count = self.count.saturating_sub(u32::from(entry >> 8));
                return u32::from(entry & 255);
            }
        }
        let mut code = 0u32;
        for len in 1u32..=16 {
            code = (code << 1) | self.bit();
            if let Some(&symbol) = table.lookup.get(&((len << 16) | code)) {
                return u32::from(symbol);
            }
        }
        // A bad code decodes as 0
        0
    }
}

/// The signed value of the `n` bits `v`.
fn extend(v: i32, n: u32) -> i64 {
    // The top bit off means a negative value
    // Shifts wrap at 32 as in `$SRC`
    let half = 1i32.wrapping_shl(n.wrapping_sub(1));
    if n != 0 && v < half {
        i64::from(v) - i64::from(1i32.wrapping_shl(n)) + 1
    } else if n != 0 {
        i64::from(v)
    } else {
        0
    }
}

/// What the scan header says.
struct Scan {
    ss: usize,
    se: usize,
    ah: u8,
    al: u32,
    progressive: bool,
}

/// Where coefficient `k` of the block at `off` lives; `None` outside the block table or the component.
fn slot(off: usize, k: usize) -> Option<usize> {
    ZIGZAG.get(k).map(|&z| off.saturating_add(usize::from(z)))
}

fn put(blocks: &mut [i16], at: Option<usize>, value: i16) {
    // Writes outside are dropped
    if let Some(to) = at.and_then(|i| blocks.get_mut(i)) {
        *to = value;
    }
}

/// The tables of one component during a scan.
#[derive(Clone, Copy)]
struct Tables<'a> {
    dc: Option<&'a Huff>,
    ac: Option<&'a Huff>,
}

fn baseline_block(bits: &mut Bits, c: &mut Component, tables: Tables, off: usize) {
    // Each AC pair is a run of zeros and the size of the value that follows
    // The DC difference, then run-length AC coefficients
    let t = bits.huff(tables.dc);
    c.pred = c.pred.wrapping_add(extend(bits.receive(t), t));
    put(&mut c.blocks, Some(off), c.pred as i16);
    let mut k = 1usize;
    while k < 64 {
        let rs = bits.huff(tables.ac);
        let (s, r) = (rs & 15, (rs >> 4) as usize);
        // Size 0: end of block, or 16 zeros
        if s == 0 {
            if r < 15 {
                break;
            }
            k = k.saturating_add(16);
            continue;
        }
        k = k.saturating_add(r);
        if k > 63 {
            break;
        }
        let value = extend(bits.receive(s), s);
        put(&mut c.blocks, slot(off, k), value as i16);
        k = k.saturating_add(1);
    }
}

fn dc_block(bits: &mut Bits, c: &mut Component, tables: Tables, scan: &Scan, off: usize) {
    // Refinement passes carry no Huffman code
    // The first pass stores the shifted value, refinements add one bit
    if scan.ah == 0 {
        let t = bits.huff(tables.dc);
        c.pred = c.pred.wrapping_add(extend(bits.receive(t), t));
        put(&mut c.blocks, Some(off), (c.pred as i32).wrapping_shl(scan.al) as i16);
    } else if bits.bit() != 0
        && let Some(value) = c.blocks.get_mut(off)
    {
        *value |= 1i32.wrapping_shl(scan.al) as i16;
    }
}

/// The first pass of a progressive AC band, with end-of-band runs.
fn ac_first(bits: &mut Bits, c: &mut Component, tables: Tables, scan: &Scan, off: usize) {
    // A run of 16 zeros continues the band
    // Values are scaled by the point transform of the pass
    if c.eobrun > 0 {
        c.eobrun -= 1;
        return;
    }
    let mut k = scan.ss;
    while k <= scan.se {
        let rs = bits.huff(tables.ac);
        let (s, r) = (rs & 15, rs >> 4);
        // Size 0 is an end of band or 16 zeros
        if s == 0 {
            if r < 15 {
                // This block is the first of the run
                let extra = if r != 0 { i64::from(bits.receive(r)) } else { 0 };
                c.eobrun = i64::from(1u32 << r) - 1 + extra;
                break;
            }
            k = k.saturating_add(16);
            continue;
        }
        k = k.saturating_add(r as usize);
        if k > 63 {
            break;
        }
        let value = extend(bits.receive(s), s).wrapping_mul(i64::from(1i32.wrapping_shl(scan.al)));
        put(&mut c.blocks, slot(off, k), value as i16);
        k = k.saturating_add(1);
    }
}

/// Adds the next bit of precision to a coefficient that is already non-zero.
fn refine(bits: &mut Bits, blocks: &mut [i16], at: Option<usize>, al: u32) {
    // The magnitude grows away from zero
    let bit = bits.bit();
    // Outside the block `$SRC` still takes the bit
    let Some(value) = at.and_then(|i| blocks.get_mut(i)) else { return };
    let plus = 1i32.wrapping_shl(al);
    let old = i32::from(*value);
    if bit != 0 && old & plus == 0 {
        let step = if old >= 0 { plus } else { (-1i32).wrapping_shl(al) };
        *value = old.wrapping_add(step) as i16;
    }
}

/// A later pass of a progressive AC band.
fn ac_refine(bits: &mut Bits, c: &mut Component, tables: Tables, scan: &Scan, off: usize) {
    // A run that is already open refines the whole band
    // New coefficients have magnitude one at this bit
    // What is left of a run only refines
    let mut k = scan.ss;
    let (plus, minus) = (1i32.wrapping_shl(scan.al), (-1i32).wrapping_shl(scan.al));
    // Outside the block or the component a coefficient counts as non-zero
    let is_zero = |blocks: &[i16], at: Option<usize>| at.and_then(|i| blocks.get(i)) == Some(&0);
    if c.eobrun <= 0 {
        while k <= scan.se {
            let rs = bits.huff(tables.ac);
            let (s, mut r) = (rs & 15, rs >> 4);
            let mut value = 0;
            if s != 0 {
                value = if bits.bit() != 0 { plus } else { minus };
            } else if r < 15 {
                let extra = if r != 0 { i64::from(bits.receive(r)) } else { 0 };
                c.eobrun = i64::from(1u32 << r) + extra;
                break;
            }
            // Skip `r` zeros, refining what is non-zero on the way, then place the new coefficient
            while k <= scan.se {
                let at = slot(off, k);
                if !is_zero(&c.blocks, at) {
                    refine(bits, &mut c.blocks, at, scan.al);
                } else if r == 0 {
                    if value != 0 {
                        put(&mut c.blocks, at, value as i16);
                    }
                    k = k.saturating_add(1);
                    break;
                } else {
                    r -= 1;
                }
                k = k.saturating_add(1);
            }
        }
    }
    if c.eobrun > 0 {
        while k <= scan.se {
            let at = slot(off, k);
            if !is_zero(&c.blocks, at) {
                refine(bits, &mut c.blocks, at, scan.al);
            }
            k = k.saturating_add(1);
        }
        c.eobrun -= 1;
    }
}

/// The frame header and tables read so far.
#[derive(Default)]
struct Frame {
    quant: HashMap<u8, [i32; 64]>,
    huffs: Vec<Huff>,
    dc_tables: [Option<usize>; 16],
    ac_tables: [Option<usize>; 16],
    components: Vec<Component>,
    width: usize,
    height: usize,
    progressive: bool,
    restart: usize,
    adobe: Option<u8>,
    mcus_x: usize,
    mcus_y: usize,
    hmax: usize,
    vmax: usize,
}

fn u16_at(data: &[u8], at: usize) -> usize {
    // Big-endian, zeros past the end
    super::be(data, at, 2) as usize
}

impl Frame {
    /// DQT: 8- or 16-bit quantisation tables.
    fn quant_tables(&mut self, data: &[u8], mut at: usize, end: usize) {
        // Entries are stored in zig-zag order
        // The low half of the first byte names the table
        while at < end {
            let head = data.get(at).copied().unwrap_or(0);
            let wide = head >> 4 != 0;
            let mut table = [0i32; 64];
            at = at.saturating_add(1);
            for &to in &ZIGZAG {
                let value = if wide { u16_at(data, at) as i32 } else { i32::from(data.get(at).copied().unwrap_or(0)) };
                if let Some(entry) = table.get_mut(usize::from(to)) {
                    *entry = value;
                }
                at = at.saturating_add(if wide { 2 } else { 1 });
            }
            self.quant.insert(head & 15, table);
        }
    }

    /// DHT: class 0 is DC, anything else AC.
    fn huffman_tables(&mut self, data: &[u8], mut at: usize, end: usize) {
        // Each table follows the one before
        // Sixteen counts, then that many symbols
        while at < end {
            let head = data.get(at).copied().unwrap_or(0);
            let clip = |from: usize, len: usize| {
                let from = from.min(data.len());
                data.get(from..from.saturating_add(len).min(data.len())).unwrap_or_default()
            };
            let counts = clip(at.saturating_add(1), 16);
            let total: usize = counts.iter().map(|&c| usize::from(c)).sum();
            let table = build_huff(counts, clip(at.saturating_add(17), total));
            let slots = if head >> 4 == 0 { &mut self.dc_tables } else { &mut self.ac_tables };
            // A redefinition replaces the slot; components keep the table their scan took
            if let Some(to) = slots.get_mut(usize::from(head & 15)) {
                *to = Some(self.huffs.len());
                self.huffs.push(table);
            }
            at = at.saturating_add(17).saturating_add(total);
        }
    }

    /// SOF0, SOF1 (baseline) or SOF2 (progressive); `None` for a size or layout that is refused.
    fn start_of_frame(&mut self, data: &[u8], at: usize, max_pixels: u64) -> Option<()> {
        // The budget is checked before any block is allocated
        // A count that is cut off leaves no components
        // Each component has an id, two sampling factors and a table
        // The largest factors set the MCU size
        self.height = u16_at(data, at.saturating_add(3));
        self.width = u16_at(data, at.saturating_add(5));
        let count = data.get(at.saturating_add(7)).copied();
        let pixels = (self.width as u64).saturating_mul(self.height as u64);
        if pixels == 0 || pixels > max_pixels || count.is_some_and(|n| !(1..=4).contains(&n)) {
            return None;
        }
        let byte = |i: usize| data.get(at.saturating_add(i)).copied();
        self.components = (0..usize::from(count.unwrap_or(0)))
            .map(|i| {
                let base = 8 + i * 3;
                let sampling = byte(base + 1).unwrap_or(0);
                Component {
                    id: byte(base),
                    h: usize::from(sampling >> 4).max(1),
                    v: usize::from(sampling & 15).max(1),
                    tq: byte(base + 2),
                    bw: 0,
                    bh: 0,
                    blocks: Vec::new(),
                    pred: 0,
                    dc: None,
                    ac: None,
                    eobrun: 0,
                }
            })
            .collect();
        self.hmax = self.components.iter().map(|c| c.h).max().unwrap_or(1);
        self.vmax = self.components.iter().map(|c| c.v).max().unwrap_or(1);
        self.mcus_x = self.width.div_ceil(8 * self.hmax);
        self.mcus_y = self.height.div_ceil(8 * self.vmax);
        // Blocks per component, padded to whole MCUs; the pixel budget bounds them
        for c in &mut self.components {
            c.bw = self.mcus_x.saturating_mul(c.h);
            c.bh = self.mcus_y.saturating_mul(c.v);
            c.blocks = vec![0; c.bw.saturating_mul(c.bh).saturating_mul(64)];
        }
        Some(())
    }

    /// SOS: reads the header and decodes the scan; returns where its data ends. `None` for an unknown or empty list of
    /// components.
    fn start_of_scan(&mut self, data: &[u8], at: usize, end: usize) -> Option<usize> {
        // Which components, with which tables
        // Then the band and the bit this scan carries
        let byte = |i: usize| data.get(i).copied();
        let count = usize::from(byte(at.saturating_add(2)).unwrap_or(0));
        let mut members = Vec::with_capacity(count);
        for i in 0..count {
            let q = at.saturating_add(3).saturating_add(i.saturating_mul(2));
            let index = self.components.iter().position(|c| c.id == byte(q))?;
            let tables = byte(q.saturating_add(1)).unwrap_or(0);
            let dc = self.dc_tables.get(usize::from(tables >> 4)).copied().flatten();
            let ac = self.ac_tables.get(usize::from(tables & 15)).copied().flatten();
            if let Some(c) = self.components.get_mut(index) {
                // A missing table keeps the one of an earlier scan
                c.dc = dc.or(c.dc);
                c.ac = ac.or(c.ac);
            }
            members.push(index);
        }
        let q = at.saturating_add(3).saturating_add(count.saturating_mul(2));
        let approximation = byte(q.saturating_add(2)).unwrap_or(0);
        let scan = Scan {
            // A header cut off before the band leaves the band empty
            ss: usize::from(byte(q).unwrap_or(1)),
            se: usize::from(byte(q.saturating_add(1)).unwrap_or(0)),
            ah: approximation >> 4,
            al: u32::from(approximation & 15),
            progressive: self.progressive,
        };
        self.decode_scan(data, end, &members, &scan)
    }

    fn decode_scan(&mut self, data: &[u8], start: usize, members: &[usize], scan: &Scan) -> Option<usize> {
        // Predictors and runs start fresh
        // Blocks are addressed with the padded row length
        // Interleaved: every block of every component, MCU by MCU
        for &index in members {
            if let Some(c) = self.components.get_mut(index) {
                (c.pred, c.eobrun) = (0, 0);
            }
        }
        let &first = members.first()?;
        // A scan of one component walks its real blocks, not the MCU padding; an interleaved one walks MCUs
        let single = members.len() == 1;
        let lead = self.components.get(first)?;
        let per_line = (self.width * lead.h).div_ceil(self.hmax).div_ceil(8);
        let per_column = (self.height * lead.v).div_ceil(self.vmax).div_ceil(8);
        let total = if single { per_line * per_column } else { self.mcus_x.saturating_mul(self.mcus_y) };
        let mut bits = Bits { data, at: start, buffer: 0, count: 0 };
        for n in 0..total {
            // A restart marker realigns the bits and resets the predictors
            if self.restart != 0 && n > 0 && n.is_multiple_of(self.restart) {
                bits.count = 0;
                bits.at = next_marker(data, bits.at, |m| (0xd0..=0xd7).contains(&m)).saturating_add(2);
                for &index in members {
                    if let Some(c) = self.components.get_mut(index) {
                        (c.pred, c.eobrun) = (0, 0);
                    }
                }
            }
            if single {
                let stride = self.components.get(first)?.bw;
                let off = ((n / per_line) * stride + n % per_line) * 64;
                self.block(&mut bits, first, scan, off);
                continue;
            }
            let (mx, my) = (n % self.mcus_x.max(1), n / self.mcus_x.max(1));
            for &index in members {
                let c = self.components.get(index)?;
                let (h, v, stride) = (c.h, c.v, c.bw);
                for (dy, dx) in (0..v).flat_map(|dy| (0..h).map(move |dx| (dy, dx))) {
                    let off = ((my * v + dy) * stride + mx * h + dx) * 64;
                    self.block(&mut bits, index, scan, off);
                }
            }
        }
        // The end of the scan is the next marker that is not a restart
        Some(next_marker(data, bits.at, |m| m != 0 && !(0xd0..=0xd7).contains(&m)))
    }

    fn block(&mut self, bits: &mut Bits, index: usize, scan: &Scan, off: usize) {
        // The kind of pass picks the block reader
        // The component's own tables, taken apart from it so both can be borrowed
        let Some(c) = self.components.get_mut(index) else { return };
        let tables = Tables { dc: c.dc.and_then(|i| self.huffs.get(i)), ac: c.ac.and_then(|i| self.huffs.get(i)) };
        match (scan.progressive, scan.ss, scan.ah) {
            (false, ..) => baseline_block(bits, c, tables, off),
            (true, 0, _) => dc_block(bits, c, tables, scan, off),
            (true, _, 0) => ac_first(bits, c, tables, scan, off),
            (true, ..) => ac_refine(bits, c, tables, scan, off),
        }
    }
}

/// The first position from `at` of a `0xFF` followed by a byte that `wanted` accepts, or one short of the end.
fn next_marker(data: &[u8], mut at: usize, wanted: impl Fn(u8) -> bool) -> usize {
    // A stuffed 0xFF00 is not a marker when `wanted` says so
    // The last byte alone cannot be a marker
    while at.saturating_add(1) < data.len() {
        if data.get(at) == Some(&0xff) && data.get(at.saturating_add(1)).is_some_and(|&m| wanted(m)) {
            break;
        }
        at = at.saturating_add(1);
    }
    at
}

/// The marker loop: tables, frame header and scans.
fn read(data: &[u8], max_pixels: u64) -> Option<Frame> {
    // Garbage between segments is skipped byte by byte
    // A later frame header replaces the earlier one
    // Segments carry their length, scans are followed by data
    // A picture needs a frame header
    let mut frame = Frame::default();
    let mut at = 2usize;
    while at.saturating_add(4) <= data.len() {
        if data.get(at) != Some(&0xff) {
            at = at.saturating_add(1);
            continue;
        }
        let marker = data.get(at.saturating_add(1)).copied().unwrap_or(0);
        at = at.saturating_add(2);
        // Markers without a length, and fill bytes
        if matches!(marker, 0xd8 | 0xd0..=0xd7 | 0x01 | 0xff) {
            continue;
        }
        if marker == 0xd9 {
            break;
        }
        let end = at.saturating_add(u16_at(data, at));
        match marker {
            0xdb => frame.quant_tables(data, at.saturating_add(2), end),
            0xc4 => frame.huffman_tables(data, at.saturating_add(2), end),
            0xc0..=0xc2 => {
                frame.progressive = marker == 0xc2;
                frame.start_of_frame(data, at, max_pixels)?;
            }
            // Lossless, hierarchical and arithmetic-coded pictures
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
            0xdd => frame.restart = u16_at(data, at.saturating_add(2)),
            0xee if data.get(at.saturating_add(2)..at.saturating_add(7)) == Some(b"Adobe") => {
                frame.adobe = Some(data.get(at.saturating_add(13)).copied().unwrap_or(0));
            }
            0xda => {
                at = frame.start_of_scan(data, at, end)?;
                continue;
            }
            _ => {}
        }
        at = end;
    }
    (frame.width != 0 && !frame.components.is_empty()).then_some(frame)
}

/// Decodes a JPEG, or `None` when invalid, unsupported or above `max_pixels`. Reduced, each side is divided and
/// rounded up, and only the low frequencies are transformed. The budget is checked against the full size.
pub(super) fn decode(data: &[u8], max_pixels: u64, scale: JpegScale) -> Option<Bitmap> {
    // Start of image
    if !data.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let frame = read(data, max_pixels)?;
    Some(to_rgba(&frame, scale.denominator()))
}

/// The 1-D basis of the inverse DCT, rounded to 32 bits once.
fn cosines() -> [f32; 64] {
    // Row x, column u of the basis
    // The first basis function is scaled by 1/√2
    let mut table = [0f32; 64];
    for (i, entry) in table.iter_mut().enumerate() {
        let (x, u) = (i / 8, i % 8);
        let scale = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        *entry = (scale * js::cos(((2 * x + 1) * u) as f64 * std::f64::consts::PI / 16.0)) as f32;
    }
    table
}

/// Row `k` of `reduction(n)` turns the 8 coefficients of an axis into the average of the `8 / n` samples the full
/// inverse DCT would make there.
fn reduction(n: usize) -> Vec<f32> {
    // Each output sample covers `per` full samples
    // The mean of the basis function over them, scaled as the inverse DCT scales it
    let per = 8usize.checked_div(n).unwrap_or(8);
    (0..n * 8)
        .map(|i| {
            let (k, u) = (i / 8, i % 8);
            let sum: f64 =
                (k * per..(k + 1) * per).map(|x| js::cos(((2 * x + 1) * u) as f64 * std::f64::consts::PI / 16.0)).sum();
            let scale = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            ((scale / 2.0) * (sum / per as f64)) as f32
        })
        .collect()
}

/// A sample: level-shifted by 128, rounded and clamped.
fn sample(value: f64) -> u8 {
    // `Math.round`, then the range of a byte
    js::round(value + 128.0).clamp(0.0, 255.0) as u8
}

fn at(values: &[f32], i: usize) -> f64 {
    // Indices are built from 0..8 and always inside
    f64::from(values.get(i).copied().unwrap_or(0.0))
}

fn set(values: &mut [f32], i: usize, value: f64) {
    // Stored in 32 bits, as the typed arrays of `$SRC` do
    if let Some(to) = values.get_mut(i) {
        *to = value as f32;
    }
}

/// Separable 8×8 inverse DCT in place; zero rows and trailing zeros are skipped. True for a flat block, whose every
/// sample is then `b[0]`.
fn idct(b: &mut [f32; 64], t: &mut [f32; 64], cos: &[f32; 64]) -> bool {
    // Rows first, into the scratch block
    // Then columns, over the live rows only
    // Which rows hold a coefficient, and where the last one of each sits
    let mut live: [(usize, usize); 8] = [(0, 0); 8];
    let mut count = 0;
    for (y, row) in b.as_chunks::<8>().0.iter().enumerate() {
        let Some(last) = row.iter().rposition(|&v| v != 0.0) else { continue };
        if let Some(to) = live.get_mut(count) {
            *to = (y, last);
            count += 1;
        }
    }
    let live = live.get(..count).unwrap_or_default();
    if live.is_empty() {
        return true;
    }
    // DC only: both passes are one product, each rounded to 32 bits
    if live == [(0, 0)] {
        let row = f64::from((at(cos, 0) * at(b, 0) / 2.0) as f32);
        set(b, 0, at(cos, 0) * row / 2.0);
        return true;
    }
    for &(y, last) in live {
        for x in 0..8 {
            let sum: f64 = (0..=last).map(|u| at(cos, x * 8 + u) * at(b, y * 8 + u)).sum();
            set(t, y * 8 + x, sum / 2.0);
        }
    }
    for i in 0..64 {
        let (y, x) = (i / 8, i % 8);
        let sum = live.iter().fold(0.0, |sum, &(v, _)| sum + at(cos, y * 8 + v) * at(t, v * 8 + x));
        set(b, i, sum / 2.0);
    }
    false
}

/// One component's samples.
struct Plane {
    samples: Vec<u8>,
    width: usize,
    /// Samples of the plane per pixel of the picture, along each axis.
    sx: f64,
    sy: f64,
}

/// Writes `nx` × `ny` samples of one block at (`px`, `py`) of a plane.
struct BlockAt {
    px: usize,
    py: usize,
    nx: usize,
    ny: usize,
}

fn write_block(plane: &mut [u8], width: usize, to: &BlockAt, value: impl Fn(usize, usize) -> u8) {
    // One row of samples at a time
    // Rows past the plane are dropped
    for y in 0..to.ny {
        let start = (to.py + y) * width + to.px;
        let Some(row) = plane.get_mut(start..start + to.nx) else { continue };
        for (x, out) in row.iter_mut().enumerate() {
            *out = value(x, y);
        }
    }
}

/// One block at a reduced size: horizontal then vertical matrix, only the rows that hold coefficients.
fn reduced_block(coefficients: &[f32; 64], matrices: (&[f32], &[f32]), plane: &mut [u8], width: usize, to: &BlockAt) {
    // Horizontal pass: each coefficient row becomes `nx` samples
    // Vertical pass, then shift, round and clamp
    let ac = coefficients.iter().skip(1).any(|&c| c != 0.0);
    // Flat block: every sample is the block mean
    if !ac {
        let flat = sample(f64::from((at(coefficients, 0) / 8.0) as f32));
        write_block(plane, width, to, |_, _| flat);
        return;
    }
    let rows = coefficients.iter().rposition(|&c| c != 0.0).map_or(0, |i| i / 8 + 1);
    let (mx, my) = matrices;
    // At most 8 rows of 8 samples
    let mut pass = [0f32; 64];
    for v in 0..rows {
        for k in 0..to.nx {
            let sum: f64 = (0..8).map(|u| at(mx, k * 8 + u) * at(coefficients, v * 8 + u)).sum();
            set(&mut pass, v * to.nx + k, sum);
        }
    }
    write_block(plane, width, to, |x, y| {
        let sum: f64 = (0..rows).map(|v| at(my, y * 8 + v) * at(&pass, v * to.nx + x)).sum();
        sample(f64::from(sum as f32))
    });
}

/// Samples per block for a component sampled at `ratio` of the frame: one of its samples covers the same area as one
/// reduced pixel where that is a power of two up to 8.
fn samples_per_block(n: usize, ratio: f64) -> usize {
    let exact = n as f64 / ratio;
    [1, 2, 4, 8].into_iter().find(|&r| exact == r as f64).unwrap_or(n)
}

/// Dequantises and transforms the blocks of one component.
fn plane(frame: &Frame, c: &Component, denominator: usize, cos: &[f32; 64]) -> Plane {
    // The plane is as wide as the padded blocks
    // A reduced decode makes n × n samples per block
    // Each block is dequantised, then transformed
    let n = 8usize.checked_div(denominator).unwrap_or(8);
    let (ratio_x, ratio_y) = (c.h as f64 / frame.hmax as f64, c.v as f64 / frame.vmax as f64);
    let (nx, ny) = if n < 8 { (samples_per_block(n, ratio_x), samples_per_block(n, ratio_y)) } else { (8, 8) };
    let width = c.bw * nx;
    let mut samples = vec![0u8; width * c.bh * ny];
    // A missing table is the identity
    let identity = [1i32; 64];
    let quant = c.tq.and_then(|i| frame.quant.get(&i)).unwrap_or(&identity);
    let matrices = (reduction(nx), reduction(ny));
    let (mut values, mut scratch) = ([0f32; 64], [0f32; 64]);
    for (i, block) in c.blocks.as_chunks::<64>().0.iter().enumerate() {
        let (bx, by) = (i % c.bw.max(1), i / c.bw.max(1));
        for ((to, &coefficient), &q) in values.iter_mut().zip(block).zip(quant) {
            *to = (f64::from(coefficient) * f64::from(q)) as f32;
        }
        let to = BlockAt { px: bx * nx, py: by * ny, nx, ny };
        if n < 8 {
            reduced_block(&values, (&matrices.0, &matrices.1), &mut samples, width, &to);
        } else if idct(&mut values, &mut scratch, cos) {
            let flat = sample(at(&values, 0));
            write_block(&mut samples, width, &to, |_, _| flat);
        } else {
            write_block(&mut samples, width, &to, |x, y| sample(at(&values, y * 8 + x)));
        }
    }
    Plane { samples, width, sx: ratio_x * nx as f64 / n as f64, sy: ratio_y * ny as f64 / n as f64 }
}

fn clamp(value: f64) -> u8 {
    // `Math.round`, then the range of a byte
    js::round(value).clamp(0.0, 255.0) as u8
}

/// The RGB of one pixel from its samples.
fn colour(samples: [u8; 4], count: usize, ycc: bool, adobe: bool) -> [u8; 4] {
    // Else the samples are RGB or CMY already
    // Out-of-range values are clamped at the end
    let [s0, s1, s2, s3] = samples.map(f64::from);
    // One or two components are grey
    if count < 3 {
        return [samples[0], samples[0], samples[0], 255];
    }
    let (mut r, mut g, mut b) = if ycc {
        let (cb, cr) = (s1 - 128.0, s2 - 128.0);
        (s0 + 1.402 * cr, s0 - 0.344_136 * cb - 0.714_136 * cr, s0 + 1.772 * cb)
    } else {
        (s0, s1, s2)
    };
    if count == 4 {
        // Adobe stores CMYK inverted; K darkens every channel
        let k = s3 / 255.0;
        let flip = |v: f64| if adobe { v } else { 255.0 - v };
        (r, g, b) = (flip(r) * k, flip(g) * k, flip(b) * k);
    }
    [clamp(r), clamp(g), clamp(b), 255]
}

/// Upsamples by nearest neighbour and converts colour.
fn to_rgba(frame: &Frame, denominator: usize) -> Bitmap {
    let width = frame.width.div_ceil(denominator);
    let height = frame.height.div_ceil(denominator);
    let cos = cosines();
    let planes: Vec<Plane> = frame.components.iter().map(|c| plane(frame, c, denominator, &cos)).collect();
    let count = planes.len();
    // 3 components are YCbCr unless Adobe says RGB; 4 are CMYK, or YCCK with Adobe transform 2
    let ycc = (count == 3 && frame.adobe != Some(0)) || (count == 4 && frame.adobe == Some(2));
    // The source column depends on x alone and the source row on y alone
    let columns: Vec<Vec<usize>> =
        planes.iter().map(|p| (0..width).map(|x| (x as f64 * p.sx).floor() as usize).collect()).collect();
    let mut out = vec![0u8; width * height * 4];
    for (y, line) in out.chunks_exact_mut(width.max(1) * 4).enumerate() {
        let rows: Vec<usize> = planes.iter().map(|p| (y as f64 * p.sy).floor() as usize * p.width).collect();
        for (x, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut samples = [0u8; 4];
            // A sample outside its plane (a damaged header) reads as 0
            for (to, ((p, column), row)) in samples.iter_mut().zip(planes.iter().zip(&columns).zip(&rows)) {
                let from = row + column.get(x).copied().unwrap_or(0);
                *to = p.samples.get(from).copied().unwrap_or(0);
            }
            *pixel = colour(samples, count, ycc, frame.adobe.is_some());
        }
    }
    picture(width, height, out)
}
