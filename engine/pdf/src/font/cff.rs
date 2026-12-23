//! Compact Font Format reader (Adobe TN #5176) with a Type 2 charstring interpreter: glyph outlines, names, charset,
//! built-in encoding and CID-keyed fonts. Every index, offset and count is bounds-checked; charstring execution is
//! bounded in operations, subroutine depth and composite nesting.
// Ported: $SRC packages/engine-ts/src/pdf/font/cff.ts
// Engine: hayro-interpret font/{blob,outline}.rs (skrifa's CFF reader)

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

use super::append_path;
use super::encodings::{cff_standard_string, standard_encoding};
use crate::geometry::{Matrix, PdfPath};

/// Operations one charstring may execute (hostile fonts loop through subroutines).
pub const MAX_CHARSTRING_OPS: u32 = 200_000;
/// Subroutine nesting depth (the specification says 10).
const MAX_SUBR_DEPTH: u32 = 10;
/// Accented characters composed of accented characters: `$SRC` recurses without end on a glyph that names itself.
const MAX_SEAC_NESTING: u32 = 2;
/// Operands kept from numbers.
const MAX_OPERANDS: usize = 96;
/// Font dictionaries of a CID font that glyphs can reach (`FDSelect` holds one byte).
const MAX_FONT_DICTS: usize = 256;
/// Largest Private DICT read (real ones are a few hundred bytes); `$SRC` has no limit.
pub const MAX_PRIVATE_DICT_BYTES: usize = 64 * 1024;
/// Local subroutines of all font dictionaries together.
const MAX_LOCAL_SUBRS: usize = 1 << 20;
/// Glyphs written by all `FDSelect` ranges together (overlapping ranges cost this much at most).
const MAX_FD_WRITES: usize = 4 * 65536;

/// A structurally invalid program; callers skip the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CffFormatError(pub &'static str);

impl std::fmt::Display for CffFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid CFF data: {}", self.0)
    }
}

impl std::error::Error for CffFormatError {}

type Read<T> = Result<T, CffFormatError>;

/// The entries of an INDEX as byte ranges of the font.
type Items = Vec<(usize, usize)>;

/// A DICT: operator (two-byte ones are 1200 + second byte) to operands.
type Dict = HashMap<u16, Vec<f64>>;

/// A bounded byte reader.
#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(self, at: usize) -> Read<u8> {
        self.0.get(at).copied().ok_or(CffFormatError("offset"))
    }

    fn u16(self, at: usize) -> Read<u16> {
        Ok(u16::from_be_bytes([self.u8(at)?, self.u8(at.saturating_add(1))?]))
    }

    /// An unsigned number of `n` bytes, at most four.
    fn uint(self, at: usize, n: usize) -> Read<usize> {
        (0..n).try_fold(0, |v, i| Ok((v << 8) | usize::from(self.u8(at.saturating_add(i))?)))
    }
}

/// A DICT number used as a position: whole and not negative.
fn position(v: f64) -> Read<usize> {
    let is_position = v >= 0.0 && v.fract() == 0.0 && v <= f64::from(u32::MAX);
    if is_position { Ok(v as usize) } else { Err(CffFormatError("offset")) }
}

/// Reads the INDEX at `at`: its entries and the offset just past it.
fn read_index(r: Reader, at: usize) -> Read<(Items, usize)> {
    // An INDEX is a count, an offset size, the offsets and the data
    let count = usize::from(r.u16(at)?);
    if count == 0 {
        return Ok((Items::new(), at.saturating_add(2)));
    }
    let size = usize::from(r.u8(at.saturating_add(2))?);
    if !(1..=4).contains(&size) {
        return Err(CffFormatError("offSize"));
    }
    // count + 1 offsets, then the data; offsets count from 1, just before the data
    let table = at.saturating_add(3);
    let base = table.saturating_add(count.saturating_add(1).saturating_mul(size)).saturating_sub(1);
    let mut items = Items::with_capacity(count);
    let mut previous = r.uint(table, size)?;
    for i in 1..=count {
        let offset = r.uint(table.saturating_add(i.saturating_mul(size)), size)?;
        // Offsets must not go backwards or point outside the font
        if offset < previous || base.saturating_add(offset) > r.0.len() {
            return Err(CffFormatError("index offsets"));
        }
        items.push((base.saturating_add(previous), base.saturating_add(offset)));
        previous = offset;
    }
    Ok((items, base.saturating_add(previous)))
}

/// `parseFloat`: the longest leading decimal number, 0 when there is none or it overflows.
fn leading_float(text: &str) -> f64 {
    let b = text.as_bytes();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i = i.saturating_add(1);
        }
        i
    };
    // Sign, integer part, fraction
    let start = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let mut end = digits(start);
    if b.get(end) == Some(&b'.') {
        end = digits(end.saturating_add(1));
    }
    // An exponent counts only with digits
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let sign = end.saturating_add(1);
        let first = sign.saturating_add(usize::from(matches!(b.get(sign), Some(b'+' | b'-'))));
        if digits(first) > first {
            end = digits(first);
        }
    }
    // Overflow gives infinity, which counts as 0
    let n = text.get(..end).and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
    if n.is_finite() { n } else { 0.0 }
}

/// The byte at `i`, 0 past the end.
fn byte(d: &[u8], i: usize) -> u8 {
    d.get(i).copied().unwrap_or(0)
}

/// The operand whose first byte is `b` (32 to 254), and how many further bytes it took.
pub(super) fn small_number(b: u8, next: u8) -> (f64, usize) {
    // One byte around zero, then two bytes for the positive and negative ranges
    let (b, next) = (f64::from(b), f64::from(next));
    // The first byte picks the range and the sign
    if b <= 246.0 {
        (b - 139.0, 0)
    } else if b <= 250.0 {
        ((b - 247.0) * 256.0 + next + 108.0, 1)
    } else {
        (-(b - 251.0) * 256.0 - next - 108.0, 1)
    }
}

/// A packed-nibble real number; returns it and the position after it.
fn read_real(d: &[u8], mut i: usize) -> (f64, usize) {
    // The nibbles spell the number as text
    let mut s = String::new();
    // Nibbles until 0xF, or the end of the DICT
    while let Some(&v) = d.get(i) {
        i = i.saturating_add(1);
        for nib in [v >> 4, v & 15] {
            // 11 and 12 are exponents, 14 the minus sign
            match nib {
                0..=9 => s.push(char::from(b'0'.saturating_add(nib))),
                10 => s.push('.'),
                11 => s.push('E'),
                12 => s.push_str("E-"),
                14 => s.push('-'),
                15 => return (leading_float(&s), i),
                _ => {}
            }
        }
    }
    (leading_float(&s), i)
}

/// Parses a DICT: operands accumulate until an operator consumes them.
fn parse_dict(d: &[u8]) -> Dict {
    let mut out = Dict::new();
    let mut operands: Vec<f64> = Vec::new();
    // Every round consumes at least the first byte
    let mut i = 0;
    while let Some(&b) = d.get(i) {
        i = i.saturating_add(1);
        match b {
            // Operators; 12 introduces a two-byte one
            0..=21 => {
                let mut key = u16::from(b);
                if b == 12 {
                    key = 1200_u16.saturating_add(u16::from(byte(d, i)));
                    i = i.saturating_add(1);
                }
                out.insert(key, std::mem::take(&mut operands));
            }
            // 16-bit and 32-bit integers, then the packed real
            28 => {
                operands.push(f64::from(i16::from_be_bytes([byte(d, i), byte(d, i.saturating_add(1))])));
                i = i.saturating_add(2);
            }
            29 => {
                let four = std::array::from_fn(|k| byte(d, i.saturating_add(k)));
                operands.push(f64::from(i32::from_be_bytes(four)));
                i = i.saturating_add(4);
            }
            30 => {
                let (n, next) = read_real(d, i);
                operands.push(n);
                i = next;
            }
            32..=254 => {
                let (n, used) = small_number(b, byte(d, i));
                operands.push(n);
                i = i.saturating_add(used);
            }
            // Reserved bytes are skipped
            _ => {}
        }
        // Only the last 64 operands are kept
        if operands.len() > 64 {
            operands.remove(0);
        }
    }
    out
}

/// The `n`-th operand of an operator.
fn operand(d: &Dict, key: u16, n: usize) -> Option<f64> {
    d.get(&key).and_then(|v| v.get(n)).copied()
}

/// A private dictionary's subroutines and width defaults.
#[derive(Default)]
struct Private {
    subrs: Items,
    default_width: f64,
    nominal_width: f64,
}

/// Reads the Private DICT named by operator 18 (size, offset) and its local subroutines.
fn read_private(r: Reader, dict: &Dict, subrs_left: &mut usize) -> Private {
    let (size, offset) = (operand(dict, 18, 0).unwrap_or(0.0), operand(dict, 18, 1).unwrap_or(0.0));
    // A missing or out-of-range dictionary means no local subroutines and zero widths
    let is_inside = size > 0.0 && offset >= 0.0 && offset + size <= r.0.len() as f64;
    if !is_inside || size > MAX_PRIVATE_DICT_BYTES as f64 {
        return Private::default();
    }
    let d = parse_dict(r.0.get(offset as usize..(offset + size) as usize).unwrap_or_default());
    // Local subroutines are an INDEX at an offset relative to the dictionary; a bad one is no subroutines
    let subrs = operand(&d, 19, 0)
        .and_then(|at| read_index(r, position(offset + at).ok()?).ok())
        .map(|(items, _)| items)
        .filter(|items| items.len() <= *subrs_left)
        .unwrap_or_default();
    *subrs_left = subrs_left.saturating_sub(subrs.len());
    // Operators 20 and 21 are the default and nominal widths
    Private {
        subrs,
        default_width: operand(&d, 20, 0).unwrap_or(0.0),
        nominal_width: operand(&d, 21, 0).unwrap_or(0.0),
    }
}

/// Glyph to SID (or CID). The predefined sets 0 to 2 are all read as `ISOAdobe`.
fn read_charset(r: Reader, offset: f64, glyphs: usize) -> Read<Vec<i64>> {
    // ISOAdobe: glyph i has SID i
    if offset <= 2.0 {
        return Ok((0_i64..).take(glyphs).collect());
    }
    // The offset is from the start of the font
    let mut p = position(offset)?;
    let format = r.u8(p)?;
    p = p.saturating_add(1);
    let mut charset = Vec::with_capacity(glyphs);
    charset.push(0_i64);
    // Format 0 lists ids; 1 and 2 list ranges (first, count) with a byte or short count
    while charset.len() < glyphs {
        let first = i64::from(r.u16(p)?);
        p = p.saturating_add(2);
        let left = match format {
            0 => 0,
            1 => u16::from(r.u8(p)?),
            2 => r.u16(p)?,
            _ => return Err(CffFormatError("charset format")),
        };
        p = p.saturating_add(usize::from(format));
        let room = glyphs.saturating_sub(charset.len());
        charset.extend((first..=first.saturating_add(i64::from(left))).take(room));
    }
    // A one-glyph font still has its format checked
    if format > 2 {
        return Err(CffFormatError("charset format"));
    }
    Ok(charset)
}

/// Reads an `FDSelect` (formats 0 and 3): one font dictionary index per glyph.
fn read_fd_select(r: Reader, at: usize, out: &mut [u8]) -> Read<()> {
    // Format 0 is one byte per glyph; format 3 is ranges
    let format = r.u8(at)?;
    if format == 0 {
        for (g, slot) in out.iter_mut().enumerate() {
            *slot = r.u8(at.saturating_add(1).saturating_add(g))?;
        }
        return Ok(());
    }
    if format != 3 {
        return Err(CffFormatError("FDSelect format"));
    }
    // Ranges (first glyph, fd) closed by the next range's first glyph
    let mut p = at.saturating_add(3);
    // Overlapping ranges are paid for, so they cannot cost billions of writes
    let mut writes = 0_usize;
    for _ in 0..r.u16(at.saturating_add(1))? {
        // A range ends where the next one starts, and inside the font
        let first = usize::from(r.u16(p)?);
        let fd = r.u8(p.saturating_add(2))?;
        let next = usize::from(r.u16(p.saturating_add(3))?).min(out.len());
        let range = out.get_mut(first..next).unwrap_or_default();
        writes = writes.saturating_add(range.len());
        if writes > MAX_FD_WRITES {
            return Err(CffFormatError("FDSelect ranges"));
        }
        range.fill(fd);
        p = p.saturating_add(3);
    }
    Ok(())
}

/// A parsed CFF font. Glyph outlines are in font units, y up.
pub struct CffFont {
    data: Vec<u8>,
    charstrings: Items,
    global_subrs: Items,
    strings: Items,
    charset: Vec<i64>,
    privates: Vec<Private>,
    fd_select: Vec<u8>,
    /// The built-in encoding: code to glyph.
    encoding: [i64; 256],
    is_cid: bool,
    font_matrix: Matrix,
    names: OnceCell<HashMap<String, i64>>,
    cids: OnceCell<HashMap<i64, i64>>,
    widths: RefCell<HashMap<i64, Option<f64>>>,
}

/// Parses a CFF font program.
///
/// # Errors
/// [`CffFormatError`] for a damaged structure.
pub fn parse_cff(bytes: &[u8]) -> Result<CffFont, CffFormatError> {
    let r = Reader(bytes);
    // 1. Header, then the Name, Top DICT, String and Global Subr INDEXes
    if bytes.len() < 4 || r.u8(0)? != 1 {
        return Err(CffFormatError("header"));
    }
    let (_, names_end) = read_index(r, usize::from(r.u8(2)?))?;
    let (tops, tops_end) = read_index(r, names_end)?;
    let (strings, strings_end) = read_index(r, tops_end)?;
    let (global_subrs, _) = read_index(r, strings_end)?;
    let &(from, to) = tops.first().ok_or(CffFormatError("no top dict"))?;
    let top = parse_dict(bytes.get(from..to).unwrap_or_default());
    // 2. Glyphs: the CharStrings INDEX
    let at = operand(&top, 17, 0).ok_or(CffFormatError("no charstrings"))?;
    let (charstrings, _) = read_index(r, position(at)?)?;
    // A font without a single glyph is unusable
    let glyphs = charstrings.len();
    if glyphs == 0 {
        return Err(CffFormatError("glyph count"));
    }
    // ROS marks a CID-keyed font; FontMatrix must have six numbers
    let is_cid = top.contains_key(&1230);
    let font_matrix = top
        .get(&1207)
        .and_then(|m| <Matrix>::try_from(m.as_slice()).ok())
        .unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]);
    // 3. Charset
    let charset = read_charset(r, operand(&top, 15, 0).unwrap_or(0.0), glyphs)?;
    // 4. Private dictionaries: one for name-keyed fonts, one per FD for CID-keyed fonts
    let mut subrs_left = MAX_LOCAL_SUBRS;
    let mut fd_select = Vec::new();
    let mut privates: Vec<Private> = if is_cid {
        let at = operand(&top, 1236, 0).ok_or(CffFormatError("no FDArray"))?;
        let (dicts, _) = read_index(r, position(at)?)?;
        fd_select = vec![0; glyphs];
        if let Some(at) = operand(&top, 1237, 0) {
            read_fd_select(r, position(at)?, &mut fd_select)?;
        }
        dicts
            .iter()
            .take(MAX_FONT_DICTS)
            .map(|&(from, to)| read_private(r, &parse_dict(bytes.get(from..to).unwrap_or_default()), &mut subrs_left))
            .collect()
    } else {
        vec![read_private(r, &top, &mut subrs_left)]
    };
    if privates.is_empty() {
        privates.push(Private::default());
    }
    // 5. The font, then its built-in encoding (name-keyed fonts only)
    // The encoding needs the charset names, so it is read last
    let mut font = CffFont {
        data: bytes.to_vec(),
        charstrings,
        global_subrs,
        strings,
        charset,
        privates,
        fd_select,
        encoding: [0; 256],
        is_cid,
        font_matrix,
        names: OnceCell::new(),
        cids: OnceCell::new(),
        widths: RefCell::default(),
    };
    if !is_cid {
        font.encoding = font.read_encoding(operand(&top, 16, 0).unwrap_or(0.0))?;
    }
    Ok(font)
}

/// Subroutine bias by count (Type 2 charstring specification, section 4.7).
fn bias(count: usize) -> f64 {
    // The index operand is stored less this amount
    match count {
        0..1240 => 107.0,
        1240..33900 => 1131.0,
        _ => 32768.0,
    }
}

/// What one charstring produced.
#[derive(Default)]
struct Glyph {
    path: PdfPath,
    width: Option<f64>,
}

/// The state of one charstring run.
struct Machine<'a> {
    font: &'a CffFont,
    private: &'a Private,
    nesting: u32,
    path: PdfPath,
    stack: Vec<f64>,
    x: f64,
    y: f64,
    stems: usize,
    ops: u32,
    width: Option<f64>,
    has_width: bool,
    is_open: bool,
}

impl Machine<'_> {
    /// Operand `i` from the bottom of the stack, 0 when absent.
    fn at(&self, i: usize) -> f64 {
        self.stack.get(i).copied().unwrap_or(0.0)
    }

    fn pop(&mut self) -> f64 {
        self.stack.pop().unwrap_or(0.0)
    }

    /// The first stack-clearing operator may carry the width as one extra first operand.
    fn take_width(&mut self, is_extra: bool) {
        // Only the first stack-clearing operator is looked at
        if !self.has_width {
            self.has_width = true;
            if is_extra && !self.stack.is_empty() {
                self.width = Some(self.stack.remove(0));
            }
        }
    }

    /// Starts a subpath, closing the previous one.
    fn move_to(&mut self, dx: f64, dy: f64) {
        // A move ends the path being drawn
        if self.is_open {
            self.path.close();
        }
        // Moves are relative
        self.x += dx;
        self.y += dy;
        self.path.move_to(self.x, self.y);
        self.is_open = true;
    }

    fn line_to(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        self.path.line_to(self.x, self.y);
    }

    /// A cubic given as three offsets, each from the point before it.
    fn curve_to(&mut self, [a, b, c, d, e, f]: [f64; 6]) {
        // Control points chain: each is relative to the one before
        let (x1, y1) = (self.x + a, self.y + b);
        let (x2, y2) = (x1 + c, y1 + d);
        self.x = x2 + e;
        self.y = y2 + f;
        self.path.curve_to(x1, y1, x2, y2, self.x, self.y);
    }

    /// Six operands from `k` as a cubic.
    fn curve_at(&mut self, k: usize) {
        let six = std::array::from_fn(|i| self.at(k.saturating_add(i)));
        self.curve_to(six);
    }

    /// Stem hints: only their number matters, for the mask bytes.
    fn stem_hints(&mut self) {
        self.take_width(self.stack.len() % 2 == 1);
        self.stems = self.stems.saturating_add(self.stack.len() / 2);
        self.stack.clear();
    }

    /// hlineto and vlineto: lines alternating between horizontal and vertical.
    fn alternating_lines(&mut self, mut is_horizontal: bool) {
        // One line per operand
        for i in 0..self.stack.len() {
            let v = self.at(i);
            // Each operand moves along one axis only
            if is_horizontal {
                self.line_to(v, 0.0);
            } else {
                self.line_to(0.0, v);
            }
            is_horizontal = !is_horizontal;
        }
    }

    /// vvcurveto and hhcurveto: an odd first operand offsets the first curve sideways.
    fn parallel_curves(&mut self, is_horizontal: bool) {
        // The odd operand comes before the first group
        let mut k = 0;
        let mut first = 0.0;
        if self.stack.len() % 4 == 1 {
            first = self.at(0);
            k = 1;
        }
        // Groups of four: the curve starts and ends in the operator's direction
        while k < self.stack.len().saturating_sub(3) {
            let [a, b, c, d] = std::array::from_fn(|i| self.at(k.saturating_add(i)));
            // One end of each curve stays parallel to the axis
            if is_horizontal {
                self.curve_to([a, first, b, c, d, 0.0]);
            } else {
                self.curve_to([first, a, b, c, 0.0, d]);
            }
            first = 0.0;
            k = k.saturating_add(4);
        }
    }

    /// vhcurveto and hvcurveto: the start direction alternates; a last odd operand bends the end.
    fn alternating_curves(&mut self, mut is_horizontal: bool) {
        // Four operands per curve, five for a bent last one
        let mut k = 0;
        while k < self.stack.len().saturating_sub(3) {
            let is_odd_end = self.stack.len().saturating_sub(k) == 5;
            let last = if is_odd_end { self.at(k.saturating_add(4)) } else { 0.0 };
            let [a, b, c, d] = std::array::from_fn(|i| self.at(k.saturating_add(i)));
            // A horizontal start ends vertically, and the reverse
            if is_horizontal {
                self.curve_to([a, 0.0, b, c, last, d]);
            } else {
                self.curve_to([0.0, a, b, c, d, last]);
            }
            is_horizontal = !is_horizontal;
            k = k.saturating_add(4);
        }
    }

    /// endchar: an optional width, and four more operands for the deprecated accented-character form.
    fn end_char(&mut self, depth: u32) {
        // Four operands are the accent form, so a width makes five
        let extra = if self.stack.len() >= 4 { 4 } else { 0 };
        self.take_width(self.stack.len() > extra);
        if self.is_open {
            self.path.close();
        }
        self.is_open = false;
        // Composition is bounded in subroutine depth and in nesting
        if self.stack.len() < 4 || depth >= 3 || self.nesting >= MAX_SEAC_NESTING {
            return;
        }
        let from = self.stack.len().saturating_sub(4);
        let [adx, ady, base, accent] = std::array::from_fn(|i| self.at(from.saturating_add(i)));
        self.stack.clear();
        // The base sits at the origin, the accent is moved to its place
        for (code, dx, dy) in [(base, 0.0, 0.0), (accent, adx, ady)] {
            if let Some(gid) = self.font.standard_gid(code) {
                let part = self.font.run(gid, self.nesting.saturating_add(1));
                append_path(&mut self.path, &part.path, dx, dy);
            }
        }
    }

    /// Runs a charstring; true when the glyph is finished.
    fn exec(&mut self, code: &[u8], depth: u32) -> bool {
        if depth > MAX_SUBR_DEPTH {
            return false;
        }
        // The operation count is shared with the subroutines
        let mut i = 0;
        while let Some(&b) = code.get(i) {
            self.ops = self.ops.saturating_add(1);
            // A runaway charstring ends the glyph with what it has
            if self.ops > MAX_CHARSTRING_OPS {
                return true;
            }
            i = i.saturating_add(1);
            let next = |k: usize| byte(code, i.saturating_add(k));
            // Numbers: 28 is 16 bits, 32 to 254 one or two bytes, 255 a 16.16 fixed value
            if b >= 32 || b == 28 {
                if b == 28 {
                    self.stack.push(f64::from(i16::from_be_bytes([next(0), next(1)])));
                    i = i.saturating_add(2);
                } else if b < 255 {
                    let (n, used) = small_number(b, next(0));
                    self.stack.push(n);
                    i = i.saturating_add(used);
                } else {
                    let four = std::array::from_fn(next);
                    self.stack.push(f64::from(i32::from_be_bytes(four)) / 65536.0);
                    i = i.saturating_add(4);
                }
                // A full stack drops the newest number
                self.stack.truncate(MAX_OPERANDS);
                continue;
            }
            match b {
                // Stems, then the masks that follow them
                1 | 3 | 18 | 23 => self.stem_hints(),
                19 | 20 => {
                    self.stem_hints();
                    i = i.saturating_add(self.stems.saturating_add(7) / 8);
                }
                // Moves
                21 => {
                    self.take_width(self.stack.len() > 2);
                    let (dy, dx) = (self.pop(), self.pop());
                    self.move_to(dx, dy);
                    self.stack.clear();
                }
                22 | 4 => {
                    self.take_width(self.stack.len() > 1);
                    let v = self.pop();
                    let (dx, dy) = if b == 22 { (v, 0.0) } else { (0.0, v) };
                    self.move_to(dx, dy);
                    self.stack.clear();
                }
                // Lines and curves clear the stack afterwards
                5..=8 | 24..=27 | 30 | 31 => {
                    self.draw(b);
                    self.stack.clear();
                }
                // callsubr and callgsubr: the operand plus the bias picks the subroutine
                10 | 29 => {
                    let items = if b == 10 { &self.private.subrs } else { &self.font.global_subrs };
                    let index = self.stack.pop().unwrap_or(0.0) + bias(items.len());
                    let found = position(index).ok().and_then(|n| items.get(n)).copied();
                    if let Some(sub) = found
                        && self.exec(self.font.bytes(sub), depth.saturating_add(1))
                    {
                        return true;
                    }
                }
                // return goes back to the caller; endchar ends the glyph
                11 => return false,
                14 => {
                    self.end_char(depth);
                    return true;
                }
                12 => {
                    let second = byte(code, i);
                    i = i.saturating_add(1);
                    self.escape(second);
                }
                _ => self.stack.clear(),
            }
        }
        false
    }

    /// `count` lines from the pairs of operands at `from`.
    fn lines(&mut self, from: usize, count: usize) {
        // Two operands per line
        for k in 0..count {
            let at = from.saturating_add(k.saturating_mul(2));
            self.line_to(self.at(at), self.at(at.saturating_add(1)));
        }
    }

    /// The drawing operators.
    fn draw(&mut self, op: u8) {
        let count = self.stack.len();
        match op {
            // rlineto
            5 => self.lines(0, count / 2),
            6 | 7 => self.alternating_lines(op == 6),
            // rrcurveto
            8 => (0..count / 6).for_each(|k| self.curve_at(k.saturating_mul(6))),
            // rcurveline: curves, then one line
            24 => {
                let curves = count.saturating_sub(2) / 6;
                (0..curves).for_each(|k| self.curve_at(k.saturating_mul(6)));
                self.lines(curves.saturating_mul(6), 1);
            }
            // rlinecurve: lines, then one curve
            25 => {
                let lines = count.saturating_sub(6) / 2;
                self.lines(0, lines);
                self.curve_at(lines.saturating_mul(2));
            }
            26 => self.parallel_curves(false),
            27 => self.parallel_curves(true),
            _ => self.alternating_curves(op == 31),
        }
    }

    /// The two-byte operators: the flexes and a few arithmetic ones.
    fn escape(&mut self, op: u8) {
        // Unknown operators clear the stack
        match op {
            // Flex operators draw two curves
            34..=37 => {
                self.flex(op);
                self.stack.clear();
            }
            9 => {
                let a = self.pop();
                self.stack.push(a.abs());
            }
            // add, sub, div, mul
            10 | 11 | 12 | 24 => {
                let (b, a) = (self.pop(), self.pop());
                self.stack.push(match op {
                    10 => a + b,
                    11 => a - b,
                    24 => a * b,
                    _ if b == 0.0 => 0.0,
                    _ => a / b,
                });
            }
            14 => {
                let a = self.pop();
                self.stack.push(-a);
            }
            18 => {
                self.stack.pop();
            }
            // dup and exch
            27 => self.stack.push(self.stack.last().copied().unwrap_or(0.0)),
            28 => {
                let (b, a) = (self.pop(), self.pop());
                self.stack.extend([b, a]);
            }
            _ => self.stack.clear(),
        }
    }

    /// hflex (34), flex (35), hflex1 (36) and flex1 (37).
    fn flex(&mut self, op: u8) {
        // Missing operands read as 0; the count is checked below
        let s: [f64; 12] = std::array::from_fn(|i| self.at(i));
        let [s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, _] = s;
        // Each variant has its own operand count
        let needed = match op {
            34 => 7,
            35 => 12,
            36 => 9,
            _ => 11,
        };
        // Too few operands draw nothing
        if self.stack.len() < needed {
            return;
        }
        // The flex variants leave out operands that are zero or implied
        match op {
            34 => {
                self.curve_to([s0, 0.0, s1, s2, s3, 0.0]);
                self.curve_to([s4, 0.0, s5, -s2, s6, 0.0]);
            }
            35 => {
                self.curve_at(0);
                self.curve_at(6);
            }
            36 => {
                self.curve_to([s0, s1, s2, s3, s4, 0.0]);
                self.curve_to([s5, 0.0, s6, s7, s8, -(s1 + s3 + s7)]);
            }
            // flex1: the last operand is dx or dy, whichever direction moved more
            _ => {
                let (dx, dy) = (s0 + s2 + s4 + s6 + s8, s1 + s3 + s5 + s7 + s9);
                self.curve_at(0);
                if dx.abs() > dy.abs() {
                    self.curve_to([s6, s7, s8, s9, s10, -dy]);
                } else {
                    self.curve_to([s6, s7, s8, s9, -dx, s10]);
                }
            }
        }
    }
}

impl CffFont {
    fn bytes(&self, (from, to): (usize, usize)) -> &[u8] {
        self.data.get(from..to).unwrap_or_default()
    }

    #[must_use]
    pub fn num_glyphs(&self) -> usize {
        self.charstrings.len()
    }

    /// CID-keyed (the charset holds CIDs) rather than name-keyed.
    #[must_use]
    pub fn is_cid(&self) -> bool {
        self.is_cid
    }

    /// `FontMatrix`, which scales font units to em fractions.
    #[must_use]
    pub fn font_matrix(&self) -> Matrix {
        self.font_matrix
    }

    /// A glyph inside the font.
    fn index(&self, gid: i64) -> Option<usize> {
        usize::try_from(gid).ok().filter(|&g| g < self.num_glyphs())
    }

    /// The string of an id: a standard one, else from the font (128 bytes at most).
    fn sid_name(&self, sid: i64) -> Option<String> {
        // Font strings start at id 391
        let sid = usize::try_from(sid).ok()?;
        if let Some(name) = cff_standard_string(sid) {
            return Some(name.to_owned());
        }
        let &(from, to) = self.strings.get(sid.checked_sub(391)?)?;
        Some(self.bytes((from, to)).iter().take(128).map(|&b| char::from(b)).collect())
    }

    /// Glyph name of a name-keyed font.
    #[must_use]
    pub fn glyph_name(&self, gid: i64) -> Option<String> {
        // Only name-keyed fonts have glyph names
        let g = self.index(gid).filter(|_| !self.is_cid)?;
        if g == 0 {
            return Some(".notdef".to_owned());
        }
        self.sid_name(*self.charset.get(g)?)
    }

    /// Names to glyph ids; glyph 0 is `.notdef` and the first glyph with a name wins.
    fn name_map(&self) -> &HashMap<String, i64> {
        // Built on first use
        self.names.get_or_init(|| {
            let mut map = HashMap::from([(".notdef".to_owned(), 0)]);
            // Glyph 0 is already in as .notdef
            for (g, &sid) in (0_i64..).zip(&self.charset).skip(1) {
                if let Some(name) = self.sid_name(sid) {
                    map.entry(name).or_insert(g);
                }
            }
            map
        })
    }

    /// Glyph id for a glyph name.
    #[must_use]
    pub fn gid_by_name(&self, name: &str) -> Option<i64> {
        self.name_map().get(name).copied()
    }

    /// The glyph of a `StandardEncoding` code, as the accented-character form names its parts.
    fn standard_gid(&self, code: f64) -> Option<i64> {
        let table = standard_encoding();
        let name = position(code).ok().and_then(|c| table.get(c)?.as_deref())?;
        self.gid_by_name(name)
    }

    /// Glyph id for a CID. In a font that is not CID-keyed the CID is the glyph id.
    #[must_use]
    pub fn gid_by_cid(&self, cid: i64) -> Option<i64> {
        if !self.is_cid {
            return (cid < self.num_glyphs() as i64).then_some(cid);
        }
        // The charset maps glyph to CID; the inverse is built once
        let map = self.cids.get_or_init(|| {
            let mut map = HashMap::new();
            for (g, &c) in (0_i64..).zip(&self.charset) {
                map.entry(c).or_insert(g);
            }
            map
        });
        // A CID the charset does not list has no glyph
        map.get(&cid).copied()
    }

    /// The built-in encoding's glyph for a code (0 when none).
    #[must_use]
    pub fn encoding_gid(&self, code: u32) -> i64 {
        self.encoding.get(code as usize).copied().unwrap_or(0)
    }

    /// The private data of a glyph: its FD's for CID-keyed fonts.
    fn private(&self, g: usize) -> Option<&Private> {
        let fd = usize::from(self.fd_select.get(g).copied().unwrap_or(0));
        self.privates.get(fd.min(self.privates.len().saturating_sub(1)))
    }

    /// Runs the charstring of a glyph.
    fn run(&self, gid: i64, nesting: u32) -> Glyph {
        // A glyph outside the font draws nothing
        let found = self.index(gid).and_then(|g| Some((self.charstrings.get(g)?, self.private(g)?)));
        let Some((&code, private)) = found else { return Glyph::default() };
        // Each run starts with an empty stack and its own operation count
        let mut machine = Machine {
            font: self,
            private,
            nesting,
            path: PdfPath::default(),
            stack: Vec::new(),
            x: 0.0,
            y: 0.0,
            stems: 0,
            ops: 0,
            width: None,
            has_width: false,
            is_open: false,
        };
        machine.exec(self.bytes(code), 0);
        // A glyph cut short still closes its last subpath
        if machine.is_open {
            machine.path.close();
        }
        Glyph { path: machine.path, width: machine.width }
    }

    /// The outline of a glyph; `None` when it is empty or outside the font.
    #[must_use]
    pub fn outline(&self, gid: i64) -> Option<PdfPath> {
        Some(self.run(gid, 0).path).filter(|p| !p.is_empty())
    }

    /// Advance width in font units: nominal + the charstring's delta, or the default.
    #[must_use]
    pub fn width(&self, gid: i64) -> Option<f64> {
        let private = self.private(self.index(gid)?)?;
        // Each glyph is interpreted once for its width
        let known = self.widths.borrow().get(&gid).copied();
        let delta = known.unwrap_or_else(|| {
            let width = self.run(gid, 0).width;
            self.widths.borrow_mut().insert(gid, width);
            width
        });
        // A charstring width is stored relative to the nominal width
        Some(delta.map_or(private.default_width, |w| private.nominal_width + w))
    }

    /// Reads the built-in encoding (formats 0 and 1, with supplements) or the predefined Standard one.
    fn read_encoding(&self, offset: f64) -> Read<[i64; 256]> {
        let mut out = [0_i64; 256];
        let glyphs = self.num_glyphs() as i64;
        // Predefined: Standard (0), or Expert (1, read as Standard). Codes map by glyph name
        if offset <= 1.0 {
            let table = standard_encoding();
            for (slot, name) in out.iter_mut().zip(&table) {
                *slot = name.as_deref().and_then(|n| self.gid_by_name(n)).unwrap_or(0);
            }
            return Ok(out);
        }
        let r = Reader(&self.data);
        let mut p = position(offset)?;
        // A format byte, then a count of codes or of ranges
        let format = r.u8(p)?;
        let count = r.u8(p.saturating_add(1))?;
        p = p.saturating_add(2);
        // Codes past 255 are dropped
        let mut put = |code: usize, gid: i64| {
            if let Some(slot) = out.get_mut(code) {
                *slot = gid;
            }
        };
        if format & 0x7f == 0 {
            // Format 0: one code per glyph, from glyph 1
            for g in (1_i64..).take(usize::from(count)) {
                let code = r.u8(p)?;
                p = p.saturating_add(1);
                if g < glyphs {
                    put(usize::from(code), g);
                }
            }
        } else {
            // Format 1: ranges of consecutive codes for consecutive glyphs
            let mut g = 1_i64;
            for _ in 0..count {
                let (first, left) = (usize::from(r.u8(p)?), usize::from(r.u8(p.saturating_add(1))?));
                p = p.saturating_add(2);
                for code in first..=first.saturating_add(left) {
                    if g < glyphs {
                        put(code, g);
                    }
                    g = g.saturating_add(1);
                }
            }
        }
        // Supplements add (code, SID) pairs
        if format & 0x80 != 0 {
            for _ in 0..r.u8(p)? {
                let code = r.u8(p.saturating_add(1))?;
                let sid = r.u16(p.saturating_add(2))?;
                p = p.saturating_add(3);
                if let Some(g) = self.sid_name(i64::from(sid)).and_then(|n| self.gid_by_name(&n)) {
                    put(usize::from(code), g);
                }
            }
        }
        Ok(out)
    }
}
