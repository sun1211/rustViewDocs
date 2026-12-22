//! Type 1 font programs (Adobe Type 1 Font Format): the clear-text header (FontMatrix, Encoding), the eexec-encrypted
//! private part (Subrs, CharStrings), charstring decryption and the Type 1 charstring interpreter (flex, hint
//! replacement, seac). Hints are ignored. Bounded: private data size, glyph and subroutine counts, charstring
//! operations and subroutine depth.
// Ported: $SRC packages/engine-ts/src/pdf/font/type1.ts
// Engine: hayro-interpret font/type1.rs (via skrifa's Type 1 reader)

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use vd_engine_base::js;

use super::append_path;
use super::cff::small_number;
use super::encodings::{Encoding, empty_encoding, standard_encoding};
use crate::geometry::{Matrix, PdfPath};

/// Largest private (decrypted) part accepted.
pub const MAX_PRIVATE_BYTES: usize = 64 * 1024 * 1024;
/// Operations per charstring.
pub const MAX_CHARSTRING_OPS: u32 = 100_000;
/// Subroutine nesting depth.
const MAX_DEPTH: u32 = 10;
/// Encoding lines, subroutines and glyphs read.
const MAX_ENCODING_LINES: usize = 1024;
const MAX_ENTRIES: usize = 65536;

/// A structurally invalid program; callers skip the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Type1FormatError(pub &'static str);

impl std::fmt::Display for Type1FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid Type 1 data: {}", self.0)
    }
}

impl std::error::Error for Type1FormatError {}

/// Type 1 decryption (specification §7.2): the key is 55665 for eexec and 4330 for charstrings.
fn decrypt(data: &[u8], mut key: u32, skip: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len().saturating_sub(skip));
    // Each cipher byte is XORed with the high byte of the key; the key then absorbs the cipher byte
    for (i, &c) in data.iter().enumerate() {
        // The first `skip` plain bytes are random padding
        if i >= skip {
            out.push(c ^ (key >> 8).to_le_bytes()[0]);
        }
        key = u32::from(c).wrapping_add(key).wrapping_mul(52845).wrapping_add(22719) & 0xffff;
    }
    out
}

/// Joins the segments of a PFB file (0x80 type length); a plain program is returned unchanged.
fn unwrap_pfb(d: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if d.first() != Some(&0x80) {
        return d.into();
    }
    let mut out = Vec::new();
    let mut i = 0_usize;
    // Segments: 0x80, type (1 text, 2 binary, 3 end), little-endian length, data
    while let Some(&[0x80, kind, a, b, c, e]) = d.get(i..).and_then(|rest| rest.first_chunk::<6>()) {
        if kind == 3 {
            break;
        }
        // A negative length, or one past the end, stops the walk
        let Ok(len) = usize::try_from(i32::from_le_bytes([a, b, c, e])) else { break };
        let from = i.saturating_add(6);
        let Some(part) = d.get(from..from.saturating_add(len)) else { break };
        // Join the data of the segments
        out.extend_from_slice(part);
        i = from.saturating_add(len);
    }
    out.into()
}

/// Index of `needle` in `d` from `from`.
fn find(d: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let rest = d.get(from..)?;
    rest.windows(needle.len()).position(|w| w == needle).map(|at| at.saturating_add(from))
}

/// JavaScript's `\s` over one byte of windows-1252 text.
fn is_space(c: u8) -> bool {
    matches!(c, 9..=13 | 32 | 0xa0)
}

/// One byte as `TextDecoder("latin1")` reads it: windows-1252.
fn decode_char(b: u8) -> char {
    // 0x80 to 0x9F differ from Latin-1
    const HIGH: [u16; 32] = [
        0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d,
        0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d,
        0x17e, 0x178,
    ];
    // Every other byte is its own code point
    b.checked_sub(0x80)
        .and_then(|i| HIGH.get(usize::from(i)))
        .and_then(|&c| char::from_u32(u32::from(c)))
        .unwrap_or(char::from(b))
}

fn decode_text(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| decode_char(b)).collect()
}

/// A small regular-expression cursor: each step takes what it names or fails.
#[derive(Clone, Copy)]
struct Scan<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Scan<'a> {
    /// The longest run of bytes that pass `is`, at least `min` long.
    fn run(&mut self, min: usize, is: impl Fn(u8) -> bool) -> Option<&'a [u8]> {
        // Nothing moves unless the run is long enough
        let rest = self.data.get(self.at..)?;
        let len = rest.iter().position(|&c| !is(c)).unwrap_or(rest.len());
        if len < min {
            return None;
        }
        // Move past what was taken
        self.at = self.at.saturating_add(len);
        rest.get(..len)
    }

    /// The exact text.
    fn word(&mut self, text: &[u8]) -> Option<()> {
        self.data.get(self.at..)?.starts_with(text).then_some(())?;
        self.at = self.at.saturating_add(text.len());
        Some(())
    }

    fn spaces(&mut self, min: usize) -> Option<()> {
        self.run(min, is_space).map(drop)
    }

    /// Decimal digits as a number (huge ones lose precision, as in `$SRC`).
    fn number(&mut self) -> Option<f64> {
        let digits = self.run(1, |c| c.is_ascii_digit())?;
        Some(digits.iter().fold(0.0, |v, &d| v * 10.0 + f64::from(d.wrapping_sub(b'0'))))
    }

    /// `RD` or `-|`, then exactly one white-space byte.
    fn read_binary(&mut self) -> Option<()> {
        // Exactly one: the next byte is already binary data
        self.word(b"RD").or_else(|| self.word(b"-|"))?;
        is_space(*self.data.get(self.at)?).then_some(())?;
        self.at = self.at.saturating_add(1);
        Some(())
    }
}

/// The content of the first `/FontMatrix [ … ]`.
fn matrix_text(clear: &[u8]) -> Option<&[u8]> {
    let mut from = 0;
    // Each occurrence of the key is tried until one is followed by a bracketed list
    while let Some(p) = find(clear, b"/FontMatrix", from) {
        let mut s = Scan { data: clear, at: p.saturating_add(11) };
        s.spaces(0)?;
        // The list may not be empty and must close
        if s.word(b"[").is_some() {
            let content = s.run(0, |c| c != b']')?;
            // With no "]" left at all, no later occurrence can match either: stop instead of scanning again
            s.word(b"]")?;
            if !content.is_empty() {
                return Some(content);
            }
        }
        from = p.saturating_add(1);
    }
    None
}

/// `FontMatrix`; a missing or malformed one is the Type 1 default.
fn read_matrix(clear: &[u8]) -> Matrix {
    let numbers = matrix_text(clear).map(|content| {
        let text = decode_text(content);
        // Six numbers separated by white space
        text.split_whitespace().take(7).map(js::to_number).collect::<Vec<_>>()
    });
    // Exactly six finite numbers are accepted
    numbers
        .and_then(|n| Matrix::try_from(n).ok())
        .filter(|m| m.iter().all(|v| v.is_finite()))
        .unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0])
}

/// One `dup code /name put` entry at the cursor; codes may be written in radix form (`8#101`).
fn encoding_entry<'a>(s: &mut Scan<'a>) -> Option<(Option<u32>, &'a [u8])> {
    // Any part that is missing means this is no entry
    s.word(b"dup")?;
    s.spaces(1)?;
    let digits = s.run(1, |c| c.is_ascii_digit())?;
    let decimal = |d: &[u8]| d.iter().fold(0.0, |v, &c| v * 10.0 + f64::from(c.wrapping_sub(b'0')));
    // Plain digits, or radix, '#', digits
    let code = if s.word(b"#").is_some() {
        let value = s.run(1, |c| c.is_ascii_hexdigit())?;
        radix_code(value, js::to_i32(decimal(digits)))
    } else {
        Some(decimal(digits)).filter(|&v| v < 256.0).map(|v| v as u32)
    };
    // The name, then "put"
    s.spaces(0)?;
    s.word(b"/")?;
    let name = s.run(1, |c| !is_space(c))?;
    s.spaces(1)?;
    s.word(b"put")?;
    Some((code, name))
}

/// `parseInt(text, radix)` for a code below 256: the leading digits valid in the radix.
fn radix_code(text: &[u8], radix: i32) -> Option<u32> {
    // Radix 0 means 10; others outside 2 to 36 are not numbers
    let radix = u32::try_from(if radix == 0 { 10 } else { radix }).ok().filter(|r| (2..=36).contains(r))?;
    let mut digits = text.iter().map_while(|&c| char::from(c).to_digit(radix)).peekable();
    digits.peek()?;
    let value = digits.fold(0_u32, |v, d| v.saturating_mul(radix).saturating_add(d));
    Some(value).filter(|&v| v < 256)
}

/// The clear-text `/Encoding`: `StandardEncoding`, or `dup code /name put` lines.
fn read_encoding(clear: &[u8]) -> Encoding {
    let Some(at) = find(clear, b"/Encoding", 0) else { return standard_encoding() };
    let rest = clear.get(at..at.saturating_add(200_000).min(clear.len())).unwrap_or_default();
    let mut s = Scan { data: rest, at: 9 };
    // "/Encoding StandardEncoding def" uses the standard names
    if s.spaces(1).and_then(|()| s.word(b"StandardEncoding")).is_some() {
        return standard_encoding();
    }
    // Own encoding: unlisted codes stay unmapped
    let mut encoding = empty_encoding();
    let (mut from, mut matched) = (0, 0);
    // Each dup line is tried; the number of matches is capped
    while let Some(p) = find(rest, b"dup", from).filter(|_| matched < MAX_ENCODING_LINES) {
        let mut s = Scan { data: rest, at: p };
        let Some((code, name)) = encoding_entry(&mut s) else {
            from = p.saturating_add(1);
            continue;
        };
        if let Some(slot) = code.and_then(|c| encoding.get_mut(c as usize)) {
            *slot = Some(decode_text(name).into());
        }
        (from, matched) = (s.at, matched.saturating_add(1));
    }
    encoding
}

/// Decrypts one charstring; `lenIV` of -1 means it is not encrypted.
fn charstring(data: &[u8], len_iv: i32) -> Vec<u8> {
    usize::try_from(len_iv).map_or_else(|_| data.to_vec(), |skip| decrypt(data, 4330, skip))
}

/// The binary data of `len` bytes at the cursor; a length past the data is refused.
fn binary<'a>(s: &Scan<'a>, len: f64) -> Option<&'a [u8]> {
    let rest = s.data.get(s.at..)?;
    (len <= rest.len() as f64).then(|| rest.get(..len as usize)).flatten()
}

/// Reads `dup index length RD <bytes> NP` entries between `/Subrs` and `/CharStrings`.
fn read_subrs(private: &[u8], len_iv: i32) -> HashMap<u32, Vec<u8>> {
    let mut out = HashMap::new();
    let Some(at) = find(private, b"/Subrs", 0) else { return out };
    let stop = find(private, b"/CharStrings", at);
    let (mut from, mut read) = (at, 0);
    // Each entry's data follows the single space after RD; the next one is searched after it
    while let Some(p) = find(private, b"dup", from).filter(|&p| read < MAX_ENTRIES && stop.is_none_or(|s| p <= s)) {
        let mut s = Scan { data: private, at: p };
        // dup, index, length, RD
        let head = (|| {
            s.word(b"dup")?;
            s.spaces(1)?;
            let index = s.number()?;
            s.spaces(1)?;
            let len = s.number()?;
            s.spaces(1)?;
            s.read_binary()?;
            Some((index, len))
        })();
        let Some((index, len)) = head else {
            from = p.saturating_add(1);
            continue;
        };
        // A length or index outside the private data ends the table
        let Some(data) = binary(&s, len).filter(|_| index <= 65535.0) else { break };
        // A later entry of an index replaces an earlier one
        out.insert(index as u32, charstring(data, len_iv));
        (from, read) = (s.at.saturating_add(data.len()), read.saturating_add(1));
    }
    out
}

/// Reads `/name length RD <bytes> ND` entries after `/CharStrings`.
fn read_charstrings(private: &[u8], len_iv: i32) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let Some(at) = find(private, b"/CharStrings", 0) else { return out };
    let (mut from, mut read) = (at.saturating_add(12), 0);
    // Same scheme as Subrs, keyed by glyph name
    while let Some(p) = find(private, b"/", from).filter(|_| read < MAX_ENTRIES) {
        let mut s = Scan { data: private, at: p.saturating_add(1) };
        let Some(name) = s.run(1, |c| !is_space(c)) else {
            from = p.saturating_add(1);
            continue;
        };
        let run_end = s.at;
        // After the name: length and RD
        let len = (|| {
            s.spaces(1)?;
            let len = s.number()?;
            s.spaces(1)?;
            s.read_binary()?;
            Some(len)
        })();
        // A later slash in the same run would fail the same way, so the whole run is skipped
        let Some(len) = len else {
            from = run_end;
            continue;
        };
        let Some(data) = binary(&s, len) else { break };
        // The first program of a name wins
        out.entry(decode_text(name)).or_insert_with(|| charstring(data, len_iv));
        (from, read) = (s.at.saturating_add(data.len()), read.saturating_add(1));
    }
    out
}

/// A parsed Type 1 font. Outlines are in font units, y up.
pub struct Type1Font {
    font_matrix: Matrix,
    encoding: Encoding,
    subrs: HashMap<u32, Vec<u8>>,
    glyphs: HashMap<String, Vec<u8>>,
    widths: RefCell<HashMap<String, Option<f64>>>,
}

/// `lenIV`: how many random bytes lead each charstring (default 4, -1 for none).
fn len_iv(private: &[u8]) -> i32 {
    // Look for the key followed by a number
    let mut from = 0;
    while let Some(p) = find(private, b"/lenIV", from) {
        let mut s = Scan { data: private, at: p.saturating_add(6) };
        let value = s.spaces(1).and_then(|()| {
            let sign = if s.word(b"-").is_some() { -1.0 } else { 1.0 };
            Some(sign * s.number()?)
        });
        // The first well-formed entry counts
        if let Some(v) = value {
            return v.clamp(-1.0, 16.0) as i32;
        }
        from = p.saturating_add(1);
    }
    4
}

/// The binary form of a hex-encoded private part.
fn from_hex(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut high = None;
    // Anything that is not a hex digit is skipped; a lone last digit is dropped
    for v in text.iter().filter_map(|&c| char::from(c).to_digit(16)) {
        let v = v.to_le_bytes()[0];
        // Two digits make a byte
        match high.take() {
            Some(h) => out.push((h << 4) | v),
            None => high = Some(v),
        }
    }
    out
}

/// Parses a Type 1 program (PFA, PFB or the raw `/FontFile` stream).
///
/// # Errors
/// [`Type1FormatError`] for a damaged structure.
pub fn parse_type1(bytes: &[u8]) -> Result<Type1Font, Type1FormatError> {
    let d = unwrap_pfb(bytes);
    // 1. Split at "eexec": clear text before, encrypted private part after
    let split = find(&d, b"eexec", 0).ok_or(Type1FormatError("no eexec"))?;
    let clear = d.get(..split).unwrap_or_default();
    let mut encrypted = d.get(split.saturating_add(5)..).unwrap_or_default();
    while let Some((_, rest)) = encrypted.split_first().filter(|(c, _)| matches!(c, 0 | 9 | 10 | 12 | 13 | 32)) {
        encrypted = rest;
    }
    // 2. The private part is binary, or hex when its first four bytes are all hex digits
    let is_hex = encrypted.first_chunk::<4>().is_some_and(|c| c.iter().all(u8::is_ascii_hexdigit));
    let binary_part: std::borrow::Cow<[u8]> = if is_hex { from_hex(encrypted).into() } else { encrypted.into() };
    if binary_part.len() > MAX_PRIVATE_BYTES {
        return Err(Type1FormatError("private part too large"));
    }
    let private = decrypt(&binary_part, 55665, 4);
    // 3. Private part: lenIV, Subrs, CharStrings
    let skip = len_iv(&private);
    let glyphs = read_charstrings(&private, skip);
    if glyphs.is_empty() {
        return Err(Type1FormatError("no CharStrings"));
    }
    // 4. Clear-text header: FontMatrix and Encoding
    Ok(Type1Font {
        font_matrix: read_matrix(clear),
        encoding: read_encoding(clear),
        subrs: read_subrs(&private, skip),
        glyphs,
        widths: RefCell::default(),
    })
}

/// The state of one glyph, over its charstring and subroutines.
struct Machine<'a> {
    font: &'a Type1Font,
    path: PdfPath,
    stack: VecDeque<f64>,
    /// The `PostScript` stack of `callothersubr` and `pop`.
    post: Vec<f64>,
    x: f64,
    y: f64,
    side_x: f64,
    side_y: f64,
    width: Option<f64>,
    ops: u32,
    is_open: bool,
    is_flexing: bool,
    /// Points collected between the flex-start and flex-end calls.
    flex: Vec<f64>,
}

impl Machine<'_> {
    /// Operand `i` from the bottom of the stack.
    fn get(&self, i: usize) -> Option<f64> {
        self.stack.get(i).copied()
    }

    fn pop(&mut self) -> f64 {
        self.stack.pop_back().unwrap_or(0.0)
    }

    /// The last `N` operands, when there are that many.
    fn last<const N: usize>(&self) -> Option<[f64; N]> {
        let from = self.stack.len().checked_sub(N)?;
        Some(std::array::from_fn(|i| self.get(from.saturating_add(i)).unwrap_or(0.0)))
    }

    fn move_to(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        // While flexing, moves only collect the curve's control points
        if self.is_flexing {
            self.flex.extend([self.x, self.y]);
            return;
        }
        // A move starts a new subpath
        if self.is_open {
            self.path.close();
        }
        self.path.move_to(self.x, self.y);
        self.is_open = true;
    }

    /// A line or curve without a current subpath starts one at the current point.
    fn open(&mut self) {
        // Only once per subpath
        if !self.is_open {
            self.path.move_to(self.x, self.y);
            self.is_open = true;
        }
    }

    fn line_to(&mut self, dx: f64, dy: f64) {
        // Offsets are relative to the current point
        self.open();
        self.x += dx;
        self.y += dy;
        self.path.line_to(self.x, self.y);
    }

    /// A cubic given as three offsets, each from the point before it.
    fn curve_to(&mut self, [a, b, c, d, e, f]: [f64; 6]) {
        // Control points chain from the current point
        self.open();
        let (x1, y1) = (self.x + a, self.y + b);
        let (x2, y2) = (x1 + c, y1 + d);
        self.x = x2 + e;
        self.y = y2 + f;
        self.path.curve_to(x1, y1, x2, y2, self.x, self.y);
    }

    fn close(&mut self) {
        // Closing twice would add an empty close
        if self.is_open {
            self.path.close();
            self.is_open = false;
        }
    }

    /// callothersubr: the number, the argument count, then the arguments (flex, hint replacement).
    fn call_other(&mut self) {
        let number = self.pop();
        // $SRC takes the length before it pops the count, so a count one too large is not cut down
        let length = self.stack.len() as f64;
        let count = self.pop();
        let wanted = if count.is_nan() { 0.0 } else { count.min(length).max(0.0) };
        // The start and count as `splice` reads them: truncated, and a negative start counts from the end
        let size = self.stack.len() as f64;
        let start = (size - wanted).trunc();
        let from = if start < 0.0 { (size + start).max(0.0) } else { start.min(size) };
        let (from, to) = (from as usize, (from + wanted.trunc()).min(size) as usize);
        let args: Vec<f64> = self.stack.drain(from..to.max(from)).collect();
        if number == 1.0 {
            self.is_flexing = true;
            self.flex.clear();
        } else if number == 0.0 {
            self.end_flex(&args);
        } else if number != 2.0 {
            // A flex point (2) was collected by the move; anything else hands its arguments to pop
            self.post.extend(args.iter().rev());
        }
    }

    /// Seven collected points: a reference point, then two curves. The arguments are depth, x and y of the end.
    fn end_flex(&mut self, args: &[f64]) {
        // The first point is only the flex reference
        self.is_flexing = false;
        if let Some(&[x0, y0, x1, y1, x2, y2, x3, y3, x4, y4, x5, y5, x6, y6]) = self.flex.first_chunk::<14>() {
            if !self.is_open {
                self.path.move_to(x0, y0);
                self.is_open = true;
            }
            self.path.curve_to(x1, y1, x2, y2, x3, y3);
            self.path.curve_to(x4, y4, x5, y5, x6, y6);
            (self.x, self.y) = (x6, y6);
        }
        // Two pops give x then y back to setcurrentpoint
        self.post.push(args.get(2).copied().unwrap_or(self.y));
        self.post.push(args.get(1).copied().unwrap_or(self.x));
    }

    /// seac: the base glyph plus the accent glyph shifted by (adx - asb + sbx, ady).
    fn accented(&mut self, depth: u32) {
        // asb adx ady bchar achar; fewer operands fill from the front
        let from = self.stack.len().saturating_sub(5);
        let [asb, adx, ady, base, accent] = std::array::from_fn(|i| self.get(from.saturating_add(i)));
        self.stack.clear();
        if depth >= 2 {
            return;
        }
        self.close();
        // The accent is placed relative to the side bearing
        let table = standard_encoding();
        let dx = adx.unwrap_or(0.0) - asb.unwrap_or(0.0) + self.side_x;
        // The parts are named by StandardEncoding codes
        for (code, dx, dy) in [(base, 0.0, 0.0), (accent, dx, ady.unwrap_or(0.0))] {
            let code = code.filter(|c| c.fract() == 0.0 && *c >= 0.0 && *c < 256.0);
            let name = code.and_then(|c| table.get(c as usize)?.as_deref());
            if let Some(name) = name {
                let (path, _) = self.font.interpret(name, depth.saturating_add(1));
                append_path(&mut self.path, &path, dx, dy);
            }
        }
    }

    /// The two-byte operators. True when the glyph is finished.
    fn escape(&mut self, op: u8, depth: u32) -> bool {
        // seac, sbw, div, callothersubr, pop and setcurrentpoint
        match op {
            // sbw
            7 => {
                self.side_x = self.get(0).unwrap_or(0.0);
                self.side_y = self.get(1).unwrap_or(0.0);
                self.width = Some(self.get(2).unwrap_or(0.0));
                (self.x, self.y) = (self.side_x, self.side_y);
                self.stack.clear();
            }
            // div: a zero divisor gives 0
            12 => {
                let b = self.stack.pop_back().unwrap_or(1.0);
                let a = self.pop();
                self.stack.push_back(if b == 0.0 { 0.0 } else { a / b });
            }
            16 => self.call_other(),
            17 => {
                let v = self.post.pop().unwrap_or(0.0);
                self.stack.push_back(v);
            }
            // setcurrentpoint
            33 => {
                self.x = self.get(0).unwrap_or(self.x);
                self.y = self.get(1).unwrap_or(self.y);
                self.stack.clear();
            }
            6 => {
                self.accented(depth);
                return true;
            }
            _ => self.stack.clear(),
        }
        false
    }

    /// The path operators, which all clear the stack.
    fn draw(&mut self, op: u8) {
        // Hints (1, 3) and unknown operators only clear the stack
        match op {
            // hsbw sets the side bearing and the width and puts the pen at the bearing
            13 => {
                self.width = Some(self.get(1).unwrap_or(0.0));
                self.side_x = self.get(0).unwrap_or(0.0);
                (self.x, self.y) = (self.side_x, 0.0);
            }
            // rmoveto, hmoveto, vmoveto
            21 => {
                let (dy, dx) = (self.pop(), self.pop());
                self.move_to(dx, dy);
            }
            22 | 4 => {
                let v = self.pop();
                let (dx, dy) = if op == 22 { (v, 0.0) } else { (0.0, v) };
                self.move_to(dx, dy);
            }
            // rlineto, hlineto, vlineto
            5 => {
                let (dy, dx) = (self.pop(), self.pop());
                self.line_to(dx, dy);
            }
            6 | 7 => {
                let v = self.pop();
                let (dx, dy) = if op == 6 { (v, 0.0) } else { (0.0, v) };
                self.line_to(dx, dy);
            }
            // rrcurveto, vhcurveto, hvcurveto
            8 => {
                if let Some(s) = self.last::<6>() {
                    self.curve_to(s);
                }
            }
            30 => {
                if let Some([a, b, c, d]) = self.last::<4>() {
                    self.curve_to([0.0, a, b, c, d, 0.0]);
                }
            }
            31 => {
                if let Some([a, b, c, d]) = self.last::<4>() {
                    self.curve_to([a, 0.0, b, c, 0.0, d]);
                }
            }
            // closepath leaves the current point where it was
            9 => self.close(),
            _ => {}
        }
        self.stack.clear();
    }

    /// Runs a charstring; true when `endchar` or `seac` finished the glyph.
    fn exec(&mut self, code: &[u8], depth: u32) -> bool {
        // Subroutine nesting is bounded (hostile fonts call themselves)
        if depth > MAX_DEPTH {
            return false;
        }
        // The operation count is shared with the subroutines
        let mut i = 0_usize;
        while let Some(&b) = code.get(i) {
            self.ops = self.ops.saturating_add(1);
            // A runaway charstring ends the glyph with what it has
            if self.ops > MAX_CHARSTRING_OPS {
                return true;
            }
            i = i.saturating_add(1);
            let next = |k: usize| code.get(i.saturating_add(k)).copied().unwrap_or(0);
            // Bytes from 32 are numbers; 255 is a 32-bit integer
            if b >= 32 {
                if b < 255 {
                    let (n, used) = small_number(b, next(0));
                    self.stack.push_back(n);
                    i = i.saturating_add(used);
                } else {
                    self.stack.push_back(f64::from(i32::from_be_bytes(std::array::from_fn(next))));
                    i = i.saturating_add(4);
                }
                // The oldest operand gives way
                if self.stack.len() > 64 {
                    self.stack.pop_front();
                }
                continue;
            }
            // Operators: subroutine calls here, the rest draw
            match b {
                // callsubr: an index with no subroutine is ignored
                10 => {
                    let index = self.stack.pop_back().unwrap_or(-1.0);
                    let is_index = (0.0..=65535.0).contains(&index) && index.fract() == 0.0;
                    let font = self.font;
                    if let Some(sub) = is_index.then(|| font.subrs.get(&(index as u32))).flatten()
                        && self.exec(sub, depth.saturating_add(1))
                    {
                        return true;
                    }
                }
                11 => return false,
                14 => {
                    self.close();
                    return true;
                }
                12 => {
                    let second = next(0);
                    i = i.saturating_add(1);
                    if self.escape(second, depth) {
                        return true;
                    }
                }
                _ => self.draw(b),
            }
        }
        false
    }
}

impl Type1Font {
    #[must_use]
    pub fn font_matrix(&self) -> Matrix {
        self.font_matrix
    }

    /// The font's own encoding: code to glyph name.
    #[must_use]
    pub fn encoding(&self) -> &Encoding {
        &self.encoding
    }

    /// Whether the font defines this glyph name.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.glyphs.contains_key(name)
    }

    /// Path and width of a named glyph; an unknown name draws nothing.
    fn interpret(&self, name: &str, depth: u32) -> (PdfPath, Option<f64>) {
        // Charstrings are already decrypted
        let Some(code) = self.glyphs.get(name) else { return (PdfPath::default(), None) };
        // Each glyph starts with empty stacks
        let mut machine = Machine {
            font: self,
            path: PdfPath::default(),
            stack: VecDeque::new(),
            post: Vec::new(),
            x: 0.0,
            y: 0.0,
            side_x: 0.0,
            side_y: 0.0,
            width: None,
            ops: 0,
            is_open: false,
            is_flexing: false,
            flex: Vec::new(),
        };
        machine.exec(code, depth);
        // A glyph cut short still closes its last subpath
        machine.close();
        (machine.path, machine.width)
    }

    /// Outline of a named glyph; `None` when absent or empty.
    #[must_use]
    pub fn outline(&self, name: &str) -> Option<PdfPath> {
        Some(self.interpret(name, 0).0).filter(|p| !p.is_empty())
    }

    /// Advance width from `hsbw` or `sbw`.
    #[must_use]
    pub fn width(&self, name: &str) -> Option<f64> {
        // Unknown names have no width
        if !self.has(name) {
            return None;
        }
        // Each glyph is interpreted once for its width
        if let Some(&known) = self.widths.borrow().get(name) {
            return known;
        }
        // The width comes from hsbw or sbw
        let width = self.interpret(name, 0).1;
        self.widths.borrow_mut().insert(name.to_owned(), width);
        width
    }
}
