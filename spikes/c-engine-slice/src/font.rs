//! Port of `$SRC` `fonts/truetype.ts` and the part of `fonts/font-db.ts` the scenes use: exact family and style,
//! advances, classic kerning and glyph outlines. No substitutes or glyph fallback (not needed by these scenes).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

/// One contour point in font units; `on` = on-curve.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub on: bool,
}

/// A glyph's closed contours.
pub type Outline = Vec<Vec<Point>>;

/// A parsed font with `glyf` outlines.
pub struct Font {
    bytes: Vec<u8>,
    pub units_per_em: f64,
    num_glyphs: u32,
    num_hmetrics: u32,
    index_to_loc: i32,
    hmtx: usize,
    loca: usize,
    glyf: usize,
    glyf_len: usize,
    cmap4: Option<usize>,
    cmap12: Option<usize>,
    kern: HashMap<u32, i32>,
    // Read once and kept, as `$SRC` does: a page asks for the same few characters thousands of times
    ids: RefCell<HashMap<u32, u32>>,
    outlines: RefCell<HashMap<u32, Option<Rc<Outline>>>>,
}

/// Big-endian reads; `None` outside the file (font files are untrusted input).
fn u8_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o).map(|v| u32::from(*v))
}
fn u16_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u8_at(b, o)? << 8 | u8_at(b, o.checked_add(1)?)?)
}
fn i16_at(b: &[u8], o: usize) -> Option<i32> {
    u16_at(b, o).map(|v| i32::from(v as u16 as i16))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u16_at(b, o)? << 16 | u16_at(b, o.checked_add(2)?)?)
}

impl Font {
    /// Parses a TrueType font; `None` for anything structurally wrong or without `glyf` and a Unicode `cmap`.
    pub fn parse(bytes: Vec<u8>) -> Option<Self> {
        let b = &bytes;
        // Table directory: tag → offset and length, each table inside the file
        let count = u16_at(b, 4)?;
        if count > 200 {
            return None;
        }
        let mut tables = HashMap::new();
        for i in 0..count as usize {
            let p = 12 + i * 16;
            let tag = b.get(p..p + 4)?.to_vec();
            let (off, len) = (u32_at(b, p + 8)? as usize, u32_at(b, p + 12)? as usize);
            if off.checked_add(len)? > b.len() {
                return None;
            }
            tables.insert(tag, (off, len));
        }
        let table = |tag: &[u8]| tables.get(tag).copied();
        let (head, hhea, maxp) = (table(b"head")?.0, table(b"hhea")?.0, table(b"maxp")?.0);
        // Character map: full Unicode (format 12) and BMP (format 4) subtables
        let cmap = table(b"cmap")?.0;
        let (mut cmap4, mut cmap12) = (None, None);
        for i in 0..(u16_at(b, cmap + 2)? as usize).min(64) {
            let p = cmap + 4 + i * 8;
            let (pid, eid) = (u16_at(b, p)?, u16_at(b, p + 2)?);
            let sub = cmap + u32_at(b, p + 4)? as usize;
            match u16_at(b, sub)? {
                12 if pid == 0 || (pid == 3 && eid == 10) => cmap12 = Some(sub),
                4 if pid == 0 || (pid == 3 && eid <= 1) => cmap4 = Some(sub),
                _ => {}
            }
        }
        cmap4.or(cmap12)?;
        // Classic `kern` format 0 pairs; GPOS kerning is not applied, as in $SRC
        let mut kern = HashMap::new();
        if let Some((off, _)) = table(b"kern")
            && u16_at(b, off)? == 0
        {
            let mut p = off + 4;
            for _ in 0..u16_at(b, off + 2)?.min(16) {
                let (len, coverage) = (u16_at(b, p + 2)? as usize, u16_at(b, p + 4)?);
                if coverage >> 8 == 0 {
                    for k in 0..u16_at(b, p + 6)?.min(50_000) as usize {
                        let q = p + 14 + k * 6;
                        kern.insert(u32_at(b, q)?, i16_at(b, q + 4)?);
                    }
                }
                p += len;
            }
        }
        let (glyf, glyf_len) = table(b"glyf")?;
        Some(Self {
            units_per_em: match u16_at(b, head + 18)? {
                0 => 1000.0,
                v => f64::from(v),
            },
            index_to_loc: i16_at(b, head + 50)?,
            num_glyphs: u16_at(b, maxp + 4)?,
            num_hmetrics: u16_at(b, hhea + 34)?,
            hmtx: table(b"hmtx")?.0,
            loca: table(b"loca")?.0,
            glyf,
            glyf_len,
            cmap4,
            cmap12,
            kern,
            ids: RefCell::default(),
            outlines: RefCell::default(),
            bytes,
        })
    }

    /// Glyph id for a code point (0 = .notdef).
    pub fn glyph_id(&self, cp: u32) -> u32 {
        if let Some(g) = self.ids.borrow().get(&cp) {
            return *g;
        }
        let g = self.lookup(cp).unwrap_or(0);
        let g = if g >= self.num_glyphs { 0 } else { g };
        self.ids.borrow_mut().insert(cp, g);
        g
    }

    fn lookup(&self, cp: u32) -> Option<u32> {
        let b = &self.bytes;
        if let Some(t) = self.cmap12 {
            // Sequential groups (start, end, first glyph), binary search
            let (mut lo, mut hi) = (0i64, i64::from(u32_at(b, t + 12)?.min(100_000)) - 1);
            while lo <= hi {
                let mid = (lo + hi) / 2;
                let p = t + 16 + mid as usize * 12;
                let (s, e) = (u32_at(b, p)?, u32_at(b, p + 4)?);
                if cp < s {
                    hi = mid - 1;
                } else if cp > e {
                    lo = mid + 1;
                } else {
                    return Some(u32_at(b, p + 8)?.wrapping_add(cp - s));
                }
            }
            return Some(0);
        }
        let t = self.cmap4?;
        if cp > 0xffff {
            return Some(0);
        }
        // Segments with a delta or a glyph index array
        let seg_x2 = u16_at(b, t + 6)? as usize;
        let ends = t + 14;
        let starts = ends + seg_x2 + 2;
        let deltas = starts + seg_x2;
        let ranges = deltas + seg_x2;
        for s in (0..seg_x2).step_by(2) {
            if cp > u16_at(b, ends + s)? {
                continue;
            }
            let start = u16_at(b, starts + s)?;
            if cp < start {
                break;
            }
            let delta = i16_at(b, deltas + s)?;
            let range = u16_at(b, ranges + s)? as usize;
            if range == 0 {
                return Some((cp as i32 + delta) as u32 & 0xffff);
            }
            let gi = u16_at(b, ranges + s + range + (cp - start) as usize * 2)?;
            return Some(if gi == 0 { 0 } else { (gi as i32 + delta) as u32 & 0xffff });
        }
        Some(0)
    }

    /// Advance width in font units; the last metric repeats for the remaining glyphs.
    pub fn advance(&self, gid: u32) -> f64 {
        let i = gid.min(self.num_hmetrics.saturating_sub(1)) as usize;
        f64::from(u16_at(&self.bytes, self.hmtx + i * 4).unwrap_or(0))
    }

    pub fn kerning(&self, left: u32, right: u32) -> f64 {
        f64::from(self.kern.get(&(left << 16 | right)).copied().unwrap_or(0))
    }

    /// The glyph's closed contours; `None` for an empty or damaged glyph.
    pub fn outline(&self, gid: u32) -> Option<Rc<Outline>> {
        if let Some(o) = self.outlines.borrow().get(&gid) {
            return o.clone();
        }
        // A glyph that does not decode is remembered as missing, so it is not tried again
        let o = self.decode(gid, 0).map(Rc::new);
        self.outlines.borrow_mut().insert(gid, o.clone());
        o
    }

    fn decode(&self, gid: u32, depth: u32) -> Option<Vec<Vec<Point>>> {
        // Byte range from `loca`; composites are depth limited
        if gid >= self.num_glyphs || depth > 6 {
            return None;
        }
        let b = &self.bytes;
        let g = gid as usize;
        let (a, z) = if self.index_to_loc == 0 {
            (u16_at(b, self.loca + g * 2)? * 2, u16_at(b, self.loca + g * 2 + 2)? * 2)
        } else {
            (u32_at(b, self.loca + g * 4)?, u32_at(b, self.loca + g * 4 + 4)?)
        };
        if z <= a || z as usize > self.glyf_len {
            return None;
        }
        let p = self.glyf + a as usize;
        let contour_count = i16_at(b, p)?;
        if contour_count >= 0 {
            return self.simple(p, contour_count as usize);
        }
        // Composite: components with an offset and an optional scale
        let mut out = Vec::new();
        let mut q = p + 10;
        for _ in 0..64 {
            let (flags, component) = (u16_at(b, q)?, u16_at(b, q + 2)?);
            q += 4;
            let (dx, dy);
            if flags & 1 != 0 {
                (dx, dy) = (f64::from(i16_at(b, q)?), f64::from(i16_at(b, q + 2)?));
                q += 4;
            } else {
                (dx, dy) = (f64::from(u8_at(b, q)? as u8 as i8), f64::from(u8_at(b, q + 1)? as u8 as i8));
                q += 2;
            }
            let (mut ma, mut mb, mut mc, mut md) = (1.0, 0.0, 0.0, 1.0);
            let f2 = |o: usize| i16_at(b, o).map(|v| f64::from(v) / 16384.0);
            if flags & 8 != 0 {
                ma = f2(q)?;
                md = ma;
                q += 2;
            } else if flags & 0x40 != 0 {
                (ma, md) = (f2(q)?, f2(q + 2)?);
                q += 4;
            } else if flags & 0x80 != 0 {
                (ma, mb, mc, md) = (f2(q)?, f2(q + 2)?, f2(q + 4)?, f2(q + 6)?);
                q += 8;
            }
            // Only offset-style components are placed, as in $SRC
            if let Some(sub) = self.decode(component, depth + 1)
                && flags & 2 != 0
            {
                out.extend(sub.into_iter().map(|c| {
                    c.into_iter()
                        .map(|pt| Point { x: pt.x * ma + pt.y * mc + dx, y: pt.x * mb + pt.y * md + dy, on: pt.on })
                        .collect()
                }));
            }
            if flags & 0x20 == 0 {
                break;
            }
        }
        Some(out)
    }

    /// End points, flags with repeats, then delta-encoded x and y.
    fn simple(&self, p: usize, count: usize) -> Option<Vec<Vec<Point>>> {
        let b = &self.bytes;
        let mut ends = Vec::new();
        for i in 0..count {
            ends.push(u16_at(b, p + 10 + i * 2)? as usize);
        }
        let n = ends.last().map_or(0, |e| e + 1);
        if n > 20_000 {
            return None;
        }
        let mut q = p + 10 + count * 2;
        // Skip the hinting instructions
        q += 2 + u16_at(b, q)? as usize;
        let mut flags = Vec::with_capacity(n);
        while flags.len() < n {
            let f = u8_at(b, q)?;
            q += 1;
            flags.push(f);
            if f & 8 != 0 {
                let mut repeat = u8_at(b, q)?;
                q += 1;
                while repeat > 0 && flags.len() < n {
                    flags.push(f);
                    repeat -= 1;
                }
            }
        }
        let mut coords = |short: u32, same: u32| -> Option<Vec<f64>> {
            let mut out = Vec::with_capacity(flags.len());
            let mut v = 0i32;
            for f in &flags {
                if f & short != 0 {
                    let d = u8_at(b, q)? as i32;
                    q += 1;
                    v += if f & same != 0 { d } else { -d };
                } else if f & same == 0 {
                    v += i16_at(b, q)?;
                    q += 2;
                }
                out.push(f64::from(v));
            }
            Some(out)
        };
        let xs = coords(2, 16)?;
        let ys = coords(4, 32)?;
        let mut out = Vec::new();
        let mut s = 0;
        for e in ends {
            out.push(
                (s..=e).take_while(|i| *i < n).map(|i| Point { x: xs[i], y: ys[i], on: flags[i] & 1 == 1 }).collect(),
            );
            s = e + 1;
        }
        Some(out)
    }
}

/// Fonts by lower-cased family, bold and italic.
#[derive(Default)]
pub struct FontDb {
    faces: HashMap<(String, bool, bool), Font>,
}

impl FontDb {
    /// Loads the `@viewdocs/fonts` pack from its folder; unreadable or unparseable files are skipped.
    pub fn from_pack(dir: &Path) -> std::io::Result<Self> {
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json"))?)?;
        let mut db = Self::default();
        for f in manifest["fonts"].as_array().into_iter().flatten() {
            let (Some(file), Some(family), Some(style)) =
                (f["file"].as_str(), f["family"].as_str(), f["style"].as_str())
            else {
                continue;
            };
            if let Some(font) = Font::parse(std::fs::read(dir.join(file))?) {
                let key = (family.to_lowercase(), style.starts_with("bold"), style.ends_with("italic"));
                db.faces.insert(key, font);
            }
        }
        Ok(db)
    }

    /// The exact face; the spike has no substitution.
    pub fn resolve(&self, family: &str, bold: bool, italic: bool) -> Option<&Font> {
        self.faces.get(&(family.to_lowercase(), bold, italic))
    }
}
