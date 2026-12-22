//! TrueType (`glyf`) fonts: metrics, character map, kerning and glyph outlines (`$SRC` `fonts/truetype.ts`). Every
//! offset is bounds-checked: font files are untrusted input. CFF-only fonts are refused.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Most tables a font may list.
const MAX_TABLES: u16 = 200;
/// Composite glyphs nest at most this deep.
const MAX_COMPOSITE_DEPTH: u32 = 6;
/// Parts of one composite glyph, at one level.
const MAX_PARTS: usize = 64;
/// Parts decoded for one outline over all levels. `$SRC` has no such limit, so a glyph that lists itself 64 times
/// costs it 64 to the 6th power steps.
const MAX_COMPONENTS: usize = 4096;
/// Points of one simple glyph.
const MAX_GLYPH_POINTS: usize = 20_000;
/// Points and contours of one outline over all its parts.
const MAX_OUTLINE_POINTS: usize = 200_000;

/// A structurally invalid font or glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid font data")]
pub struct FontFormatError;

type Read<T> = Result<T, FontFormatError>;

/// One contour point in font units; `on` = on the curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub on: bool,
}

/// A glyph outline as closed contours.
pub type Outline = Vec<Vec<Point>>;

/// Big-endian reads that fail past the end.
#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn array<const N: usize>(self, at: usize) -> Read<[u8; N]> {
        // The whole value must be inside the file
        let found = self.0.get(at..).and_then(|rest| rest.first_chunk::<N>());
        found.copied().ok_or(FontFormatError)
    }

    fn u8(self, at: usize) -> Read<u8> {
        self.0.get(at).copied().ok_or(FontFormatError)
    }

    fn u16(self, at: usize) -> Read<u16> {
        self.array(at).map(u16::from_be_bytes)
    }

    fn i16(self, at: usize) -> Read<i16> {
        self.array(at).map(i16::from_be_bytes)
    }

    fn u32(self, at: usize) -> Read<u32> {
        self.array(at).map(u32::from_be_bytes)
    }
}

/// `base + n`, saturating: an offset that overflows is simply out of range.
fn add(base: usize, n: usize) -> usize {
    base.saturating_add(n)
}

fn mul(a: usize, b: usize) -> usize {
    a.saturating_mul(b)
}

/// A cmap subtable as the font lists it.
#[derive(Clone, Copy)]
struct Subtable {
    platform: u16,
    encoding: u16,
    at: usize,
    format: u16,
}

/// A parsed font. Outlines and character lookups are read on demand and remembered.
pub struct Font {
    data: Arc<[u8]>,
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub num_glyphs: u16,
    cmap4: Option<usize>,
    cmap12: Option<usize>,
    subtables: Vec<Subtable>,
    short_loca: bool,
    loca: usize,
    glyf: usize,
    glyf_len: usize,
    hmtx: usize,
    num_h_metrics: u16,
    kerning: HashMap<u32, i16>,
    glyphs: Mutex<HashMap<u32, u16>>,
    outlines: Mutex<HashMap<u16, Option<Arc<Outline>>>>,
}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The bytes are not worth printing
        write!(f, "Font({} bold={} italic={})", self.family, self.bold, self.italic)
    }
}

/// The table directory: tag, offset, length.
fn tables(r: Reader) -> Read<Vec<([u8; 4], usize, usize)>> {
    let count = r.u16(4)?;
    if count > MAX_TABLES {
        return Err(FontFormatError);
    }
    // One 16-byte record per table
    (0..usize::from(count))
        .map(|i| {
            let p = add(12, mul(i, 16));
            let (tag, offset, len) = (r.array(p)?, r.u32(add(p, 8))? as usize, r.u32(add(p, 12))? as usize);
            // A table must lie inside the file
            if add(offset, len) > r.0.len() { Err(FontFormatError) } else { Ok((tag, offset, len)) }
        })
        .collect()
}

/// The Unicode subtables chosen and every subtable listed.
struct Cmap {
    cmap4: Option<usize>,
    cmap12: Option<usize>,
    subtables: Vec<Subtable>,
}

fn cmap(r: Reader, table: Option<usize>) -> Read<Cmap> {
    let mut found = Cmap { cmap4: None, cmap12: None, subtables: Vec::new() };
    let Some(table) = table else { return Ok(found) };
    // At most 64 subtables
    for i in 0..usize::from(r.u16(add(table, 2))?.min(64)) {
        let p = add(table, add(4, mul(i, 8)));
        let (platform, encoding) = (r.u16(p)?, r.u16(add(p, 2))?);
        let at = add(table, r.u32(add(p, 4))? as usize);
        let format = r.u16(at)?;
        // Every subtable is kept for the raw lookups of PDF simple fonts
        found.subtables.push(Subtable { platform, encoding, at, format });
        // Full Unicode (format 12) is preferred, else the basic plane (format 4)
        if format == 12 && ((platform == 3 && encoding == 10) || platform == 0) {
            found.cmap12 = Some(at);
        }
        if format == 4 && ((platform == 3 && encoding <= 1) || platform == 0) {
            found.cmap4 = Some(at);
        }
    }
    Ok(found)
}

/// Pair kerning of the classic `kern` table, format 0; GPOS kerning is not applied.
fn kerning_pairs(r: Reader, table: Option<usize>) -> Read<HashMap<u32, i16>> {
    // No table means no pairs
    let mut pairs = HashMap::new();
    let Some(table) = table else { return Ok(pairs) };
    if r.u16(table)? != 0 {
        return Ok(pairs);
    }
    let mut p = add(table, 4);
    // At most 16 subtables of 50,000 pairs
    for _ in 0..r.u16(add(table, 2))?.min(16) {
        let (len, coverage) = (r.u16(add(p, 2))?, r.u16(add(p, 4))?);
        // Only horizontal format 0 subtables
        if coverage >> 8 == 0 {
            for k in 0..usize::from(r.u16(add(p, 6))?).min(50_000) {
                let q = add(p, add(14, mul(k, 6)));
                pairs.insert(r.u32(q)?, r.i16(add(q, 4))?);
            }
        }
        p = add(p, usize::from(len));
    }
    Ok(pairs)
}

/// The family name: the typographic family (16), else the family (1); Windows Unicode before Mac.
fn family_name(r: Reader, table: usize) -> Read<Option<String>> {
    // A table of at most 500 records
    let count = r.u16(add(table, 2))?.min(500);
    let strings = add(table, usize::from(r.u16(add(table, 4))?));
    let mut best: Option<(u8, String)> = None;
    for i in 0..usize::from(count) {
        let p = add(table, add(6, mul(i, 12)));
        let (platform, name) = (r.u16(p)?, r.u16(add(p, 6))?);
        if name != 1 && name != 16 {
            continue;
        }
        let family = if name == 16 { 0 } else { 2u8 };
        // The lowest rank wins; the first of equals stays
        let rank = family.saturating_add(u8::from(platform != 3));
        if best.as_ref().is_some_and(|&(held, _)| rank >= held) {
            continue;
        }
        // Unicode platforms store UTF-16, the others one byte a character
        let (len, at) = (usize::from(r.u16(add(p, 8))?), add(strings, usize::from(r.u16(add(p, 10))?)));
        let units: Vec<u16> = if platform == 3 || platform == 0 {
            (0..len / 2).map(|k| r.u16(add(at, mul(k, 2)))).collect::<Read<_>>()?
        } else {
            (0..len).map(|k| r.u8(add(at, k)).map(u16::from)).collect::<Read<_>>()?
        };
        best = Some((rank, String::from_utf16_lossy(&units)));
    }
    Ok(best.map(|(_, name)| name))
}

/// One part of a composite glyph: which glyph, where, and its 2 × 2 transform.
struct Component {
    glyph: u16,
    positioned: bool,
    offset: (f64, f64),
    matrix: [f64; 4],
    more: bool,
}

/// Reads a component at `q`; returns it with where the next one starts.
fn component(r: Reader, mut q: usize) -> Read<(Component, usize)> {
    let (flags, glyph) = (r.u16(q)?, r.u16(add(q, 2))?);
    // The flags say how the rest is laid out
    q = add(q, 4);
    // The offsets are words or signed bytes
    let offset = if flags & 1 != 0 {
        let offset = (f64::from(r.i16(q)?), f64::from(r.i16(add(q, 2))?));
        q = add(q, 4);
        offset
    } else {
        let offset = (f64::from(r.u8(q)?.cast_signed()), f64::from(r.u8(add(q, 1))?.cast_signed()));
        q = add(q, 2);
        offset
    };
    // One scale, two scales or a full matrix, in 2.14 fixed point
    let fixed = |at: usize| r.i16(at).map(|v| f64::from(v) / 16384.0);
    let mut matrix = [1.0, 0.0, 0.0, 1.0];
    if flags & 8 != 0 {
        let scale = fixed(q)?;
        matrix = [scale, 0.0, 0.0, scale];
        q = add(q, 2);
    } else if flags & 0x40 != 0 {
        matrix = [fixed(q)?, 0.0, 0.0, fixed(add(q, 2))?];
        q = add(q, 4);
    } else if flags & 0x80 != 0 {
        matrix = [fixed(q)?, fixed(add(q, 2))?, fixed(add(q, 4))?, fixed(add(q, 6))?];
        q = add(q, 8);
    }
    // Only offset-style parts are placed; point matching is rare and skipped
    Ok((Component { glyph, positioned: flags & 2 != 0, offset, matrix, more: flags & 0x20 != 0 }, q))
}

/// A simple glyph: end points, flags with repeats, then delta-coded x and y.
fn simple_glyph(r: Reader, p: usize, contours: usize) -> Read<Outline> {
    // Last point index of each contour
    let ends: Vec<usize> =
        (0..contours).map(|i| r.u16(add(p, add(10, mul(i, 2)))).map(usize::from)).collect::<Read<_>>()?;
    let count = ends.last().map_or(0, |&end| add(end, 1));
    if count > MAX_GLYPH_POINTS {
        return Err(FontFormatError);
    }
    let mut q = add(p, add(10, mul(contours, 2)));
    // Hinting instructions are skipped
    q = add(q, add(2, usize::from(r.u16(q)?)));
    // One flag per point
    let mut flags = Vec::with_capacity(count);
    while flags.len() < count {
        let flag = r.u8(q)?;
        q = add(q, 1);
        flags.push(flag);
        // Bit 3: the next byte says how often the flag repeats
        if flag & 8 != 0 {
            let repeat = usize::from(r.u8(q)?);
            q = add(q, 1);
            flags.resize(add(flags.len(), repeat).min(count), flag);
        }
    }
    let mut axis = |short: u8, same: u8| -> Read<Vec<f64>> {
        let mut value = 0.0;
        flags
            .iter()
            .map(|&flag| {
                // A short delta has its sign in `same`; otherwise `same` repeats the last value
                if flag & short != 0 {
                    let delta = f64::from(r.u8(q)?);
                    q = add(q, 1);
                    value += if flag & same != 0 { delta } else { -delta };
                } else if flag & same == 0 {
                    value += f64::from(r.i16(q)?);
                    q = add(q, 2);
                }
                Ok(value)
            })
            .collect()
    };
    let (xs, ys) = (axis(2, 16)?, axis(4, 32)?);
    // The end points cut the points into contours
    let points: Vec<Point> =
        flags.iter().zip(xs.iter().zip(&ys)).map(|(&flag, (&x, &y))| Point { x, y, on: flag & 1 == 1 }).collect();
    let (mut start, mut total) = (0, 0usize);
    ends.iter()
        .map(|&end| {
            let last = add(end, 1);
            let contour = points.get(start..last.min(points.len())).unwrap_or_default();
            start = last;
            // End points that go backwards make contours overlap: without a limit, thousands of contours could each
            // copy every point
            total = add(total, contour.len());
            if total > MAX_GLYPH_POINTS { Err(FontFormatError) } else { Ok(contour.to_vec()) }
        })
        .collect()
}

/// What one outline may still cost.
struct Budget {
    components: usize,
    points: usize,
}

impl Font {
    /// Parses a font. `lenient` accepts a font without a usable Unicode character map (PDF subset fonts).
    ///
    /// # Errors
    /// [`FontFormatError`] for a missing or damaged table.
    pub fn parse(data: Arc<[u8]>, lenient: bool) -> Read<Self> {
        let r = Reader(&data);
        // The directory, then the tables every font needs
        let tables = tables(r)?;
        // A tag listed twice means the last one
        let find = |tag: &[u8; 4]| tables.iter().rev().find(|t| &t.0 == tag).map(|t| (t.1, t.2));
        let need = |tag: &[u8; 4]| find(tag).ok_or(FontFormatError);
        let (head, hhea, maxp) = (need(b"head")?.0, need(b"hhea")?.0, need(b"maxp")?.0);
        // Global metrics; a zero unit size would divide by zero
        let units_per_em = Some(r.u16(add(head, 18))?).filter(|&u| u != 0).unwrap_or(1000);
        let long_loca = r.i16(add(head, 50))? != 0;
        let mac_style = r.u16(add(head, 44))?;
        let num_glyphs = r.u16(add(maxp, 4))?;
        let (ascender, descender, line_gap) = (r.i16(add(hhea, 4))?, r.i16(add(hhea, 6))?, r.i16(add(hhea, 8))?);
        let num_h_metrics = r.u16(add(hhea, 34))?;
        let hmtx = need(b"hmtx")?.0;
        // The OS/2 table describes bold and italic better than `head` when present
        let (bold, italic) = match find(b"OS/2") {
            Some((os2, _)) => (r.u16(add(os2, 4))? >= 600, r.u16(add(os2, 62))? & 1 != 0),
            None => (mac_style & 1 != 0, mac_style & 2 != 0),
        };
        let table = if lenient { find(b"cmap") } else { Some(need(b"cmap")?) };
        let found = cmap(r, table.map(|t| t.0))?;
        if found.cmap4.is_none() && found.cmap12.is_none() && !lenient {
            return Err(FontFormatError);
        }
        // Kerning, then where the outlines are
        let kerning = kerning_pairs(r, find(b"kern").map(|t| t.0))?;
        let loca = need(b"loca")?.0;
        let (glyf, glyf_len) = need(b"glyf")?;
        // A broken name table only loses the name
        let family = find(b"name").and_then(|(at, _)| family_name(r, at).ok().flatten());
        Ok(Self {
            family: family.unwrap_or_else(|| "Unknown".to_owned()),
            bold,
            italic,
            units_per_em,
            ascender,
            descender,
            line_gap,
            num_glyphs,
            cmap4: found.cmap4,
            cmap12: found.cmap12,
            subtables: found.subtables,
            short_loca: !long_loca,
            loca,
            glyf,
            glyf_len,
            hmtx,
            num_h_metrics,
            kerning,
            glyphs: Mutex::default(),
            outlines: Mutex::default(),
            data,
        })
    }

    /// The glyph of a code point; 0 (the missing glyph) when there is none.
    #[must_use]
    pub fn glyph_id(&self, cp: u32) -> u16 {
        // A damaged map gives the missing glyph
        let mut glyphs = self.glyphs.lock().unwrap_or_else(PoisonError::into_inner);
        // Each character is looked up in the map once
        *glyphs.entry(cp).or_insert_with(|| {
            let found = match (self.cmap12, self.cmap4) {
                (Some(at), _) => self.lookup12(at, cp),
                (None, Some(at)) => self.lookup4(at, cp),
                (None, None) => Ok(0),
            };
            self.in_range(found.unwrap_or(0))
        })
    }

    /// Ids past the glyph count are missing glyphs.
    fn in_range(&self, glyph: u64) -> u16 {
        u16::try_from(glyph).ok().filter(|&g| g < self.num_glyphs).unwrap_or(0)
    }

    /// Format 12: sorted groups of (first, last, first glyph), searched by halves.
    fn lookup12(&self, table: usize, cp: u32) -> Read<u64> {
        // The group count is capped
        let r = Reader(&self.data);
        let (mut low, mut high) = (0usize, r.u32(add(table, 12))?.min(100_000) as usize);
        // Half-open search over the groups
        while low < high {
            let middle = low.midpoint(high.saturating_sub(1));
            let p = add(table, add(16, mul(middle, 12)));
            let (start, end) = (r.u32(p)?, r.u32(add(p, 4))?);
            if cp < start {
                high = middle;
            } else if cp > end {
                low = add(middle, 1);
            } else {
                return Ok(u64::from(r.u32(add(p, 8))?).saturating_add(u64::from(cp.saturating_sub(start))));
            }
        }
        Ok(0)
    }

    /// Format 4: segments with a delta or a glyph index array; the basic plane only.
    fn lookup4(&self, table: usize, cp: u32) -> Read<u64> {
        let r = Reader(&self.data);
        let Ok(cp) = u16::try_from(cp) else { return Ok(0) };
        // The four arrays follow each other, each `size` bytes, after a pad word
        let size = usize::from(r.u16(add(table, 6))?);
        let ends = add(table, 14);
        let starts = add(ends, add(size, 2));
        let deltas = add(starts, size);
        let ranges = add(deltas, size);
        // Segments are sorted by end: the first that reaches the character is the candidate
        for s in (0..size).step_by(2) {
            if cp > r.u16(add(ends, s))? {
                continue;
            }
            let start = r.u16(add(starts, s))?;
            if cp < start {
                break;
            }
            let (delta, range) = (r.u16(add(deltas, s))?, r.u16(add(ranges, s))?);
            // Glyph ids wrap at 16 bits
            if range == 0 {
                return Ok(u64::from(cp.wrapping_add(delta)));
            }
            let index = add(add(ranges, s), add(usize::from(range), mul(usize::from(cp.saturating_sub(start)), 2)));
            let glyph = r.u16(index)?;
            return Ok(u64::from(if glyph == 0 { 0 } else { glyph.wrapping_add(delta) }));
        }
        Ok(0)
    }

    /// The advance width in font units; the last metric repeats for the glyphs after it.
    #[must_use]
    pub fn advance(&self, glyph: u16) -> u16 {
        // With no metrics at all `$SRC` reads the four bytes before the table
        let index = i64::from(glyph).min(i64::from(self.num_h_metrics).saturating_sub(1));
        let at = i64::try_from(self.hmtx).unwrap_or(i64::MAX).saturating_add(index.saturating_mul(4));
        usize::try_from(at).ok().and_then(|at| Reader(&self.data).u16(at).ok()).unwrap_or(0)
    }

    /// The kerning between two glyphs in font units, 0 when the pair is not listed.
    #[must_use]
    pub fn kerning(&self, left: u16, right: u16) -> i16 {
        self.kerning.get(&((u32::from(left) << 16) | u32::from(right))).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn has_kerning(&self) -> bool {
        !self.kerning.is_empty()
    }

    #[must_use]
    pub fn has_cmap(&self, platform: u16, encoding: u16) -> bool {
        self.subtables.iter().any(|s| s.platform == platform && s.encoding == encoding)
    }

    /// The glyph for a code in one subtable (formats 0, 4, 6 and 12), which PDF simple fonts pick themselves.
    #[must_use]
    pub fn cmap_lookup(&self, platform: u16, encoding: u16, code: u32) -> u16 {
        let Some(table) = self.subtables.iter().find(|s| s.platform == platform && s.encoding == encoding) else {
            return 0;
        };
        // A damaged subtable only loses its lookups
        let r = Reader(&self.data);
        // Format 0 is a flat table of 256 ids
        let found: Read<u64> = match table.format {
            0 if code < 256 => r.u8(add(table.at, add(6, code as usize))).map(u64::from),
            // Trimmed table: first code, count, then glyph ids
            6 => r.u16(add(table.at, 6)).and_then(|first| {
                let count = r.u16(add(table.at, 8))?;
                match code.checked_sub(u32::from(first)).filter(|&i| i < u32::from(count)) {
                    Some(i) => r.u16(add(table.at, add(10, mul(i as usize, 2)))).map(u64::from),
                    None => Ok(0),
                }
            }),
            4 => self.lookup4(table.at, code),
            12 => self.lookup12(table.at, code),
            _ => Ok(0),
        };
        self.in_range(found.unwrap_or(0))
    }

    /// The bytes of a glyph; `None` for an empty one (a space) or a bad entry of `loca`.
    fn glyph_range(&self, glyph: u16) -> Read<Option<usize>> {
        if glyph >= self.num_glyphs {
            return Ok(None);
        }
        let r = Reader(&self.data);
        // Short entries are halved offsets
        let entry = |i: usize| -> Read<usize> {
            if self.short_loca {
                r.u16(add(self.loca, mul(i, 2))).map(|v| mul(usize::from(v), 2))
            } else {
                r.u32(add(self.loca, mul(i, 4))).map(|v| v as usize)
            }
        };
        // Equal offsets are an empty glyph; an end past the table is damage
        let (start, end) = (entry(usize::from(glyph))?, entry(add(usize::from(glyph), 1))?);
        Ok((end > start && end <= self.glyf_len).then(|| add(self.glyf, start)))
    }

    /// Decodes a glyph and its parts.
    fn decode(&self, glyph: u16, depth: u32, budget: &mut Budget) -> Read<Option<Outline>> {
        // Composites are bounded in depth and in total parts
        if depth > MAX_COMPOSITE_DEPTH {
            return Ok(None);
        }
        let Some(p) = self.glyph_range(glyph)? else { return Ok(None) };
        let r = Reader(&self.data);
        // A negative contour count marks a composite
        if let Ok(contours) = usize::try_from(r.i16(p)?) {
            let outline = simple_glyph(r, p, contours)?;
            // Empty contours cost memory too
            let points = outline.iter().map(|contour| add(contour.len(), 1)).sum();
            budget.points = budget.points.checked_sub(points).ok_or(FontFormatError)?;
            return Ok(Some(outline));
        }
        let mut contours = Outline::new();
        let mut q = add(p, 10);
        // Each part is another glyph, moved and transformed
        for _ in 0..MAX_PARTS {
            let (part, next) = component(r, q)?;
            q = next;
            budget.components = budget.components.checked_sub(1).ok_or(FontFormatError)?;
            // A part that is missing is left out
            let sub = self.decode(part.glyph, depth.saturating_add(1), budget)?;
            if let Some(sub) = sub.filter(|_| part.positioned) {
                let [a, b, c, d] = part.matrix;
                let (dx, dy) = part.offset;
                let placed = |pt: &Point| Point { x: pt.x * a + pt.y * c + dx, y: pt.x * b + pt.y * d + dy, on: pt.on };
                contours.extend(sub.iter().map(|contour| contour.iter().map(placed).collect()));
            }
            if !part.more {
                break;
            }
        }
        Ok(Some(contours))
    }

    /// The outline of a glyph; `None` for an empty, missing or damaged one.
    #[must_use]
    pub fn outline(&self, glyph: u16) -> Option<Arc<Outline>> {
        // Outlines are decoded on demand
        let mut outlines = self.outlines.lock().unwrap_or_else(PoisonError::into_inner);
        // A glyph that fails to decode is remembered as missing, so it is not tried again
        outlines
            .entry(glyph)
            .or_insert_with(|| {
                let mut budget = Budget { components: MAX_COMPONENTS, points: MAX_OUTLINE_POINTS };
                self.decode(glyph, 0, &mut budget).ok().flatten().map(Arc::new)
            })
            .clone()
    }
}
