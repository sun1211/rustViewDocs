//! PDF lexer and object parser (ISO 32000-2 §7.2–7.3): tolerant, bounds-checked, depth-limited. Shared by the file
//! reader and the content-stream interpreter (operators come back as `PdfObj::Keyword`).
// Ported: $SRC packages/engine-ts/src/pdf/parser.ts
// Engine: $PDFCRAFT cos::parser, hayro-syntax object/*, reader.rs, content/mod.rs (MAX_CONTAINER_DEPTH 128)

use std::sync::Arc;

use vd_contracts::EngineError;

use crate::objects::{Bytes, PdfDict, PdfObj, PdfRef, PdfStream};

/// Containers nest at most this deep (hostile files nest thousands of `[` to exhaust the stack).
pub const MAX_NESTING: u32 = 128;

/// White space: NUL, TAB, LF, FF, CR, SPACE (ISO 32000-2 Table 1).
pub(crate) fn is_ws(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}

/// A regular character: neither white space nor a delimiter (Table 2).
fn is_regular(c: u8) -> bool {
    !is_ws(c) && !matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

/// Value of an ASCII hex digit.
pub(crate) fn hex_val(c: u8) -> Option<u8> {
    char::from(c).to_digit(16).and_then(|v| u8::try_from(v).ok())
}

/// The next byte position; positions never pass the end of the data, so this cannot wrap.
fn next(i: usize) -> usize {
    i.saturating_add(1)
}

/// Reads PDF syntax from a byte window. `pos` is public so callers can seek and resume.
pub struct Lexer<'a> {
    pub pos: usize,
    data: &'a [u8],
    end: usize,
}

impl<'a> Lexer<'a> {
    #[must_use]
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Self::with_end(data, pos, data.len())
    }

    /// A lexer that stops at `end`.
    #[must_use]
    pub fn with_end(data: &'a [u8], pos: usize, end: usize) -> Self {
        // Clamp both into the data: a hostile offset must not index outside it
        let end = end.min(data.len());
        Self { pos: pos.min(end), data, end }
    }

    /// The byte at `i` inside the window.
    fn at(&self, i: usize) -> Option<u8> {
        if i < self.end { self.data.get(i).copied() } else { None }
    }

    /// The byte at the current position.
    fn peek(&self) -> Option<u8> {
        self.at(self.pos)
    }

    /// Skips white space and `%` comments.
    pub fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            // Every branch but the last consumes a byte
            if is_ws(c) {
                self.pos = next(self.pos);
            } else if c == b'%' {
                // A comment runs to the end of the line
                while self.peek().is_some_and(|c| c != 10 && c != 13) {
                    self.pos = next(self.pos);
                }
            } else {
                break;
            }
        }
    }

    /// True when only white space and comments remain.
    pub fn at_end(&mut self) -> bool {
        self.skip_ws();
        self.pos >= self.end
    }

    /// The next byte after white space, without consuming it.
    pub fn peek_byte(&mut self) -> Option<u8> {
        self.skip_ws();
        self.peek()
    }

    /// Reads one object. `refs` turns `N G R` into a reference (file objects); content streams pass false. At the end of
    /// the window the result is `Null` (check `at_end()` first to tell it from `null`).
    pub fn read_object(&mut self, refs: bool) -> Result<PdfObj, EngineError> {
        self.read_at_depth(refs, 0)
    }

    fn read_at_depth(&mut self, refs: bool, depth: u32) -> Result<PdfObj, EngineError> {
        // The recursion bound, checked before anything is read
        if depth > MAX_NESTING {
            return Err(EngineError::CorruptDocument { reason: "nesting too deep".into() });
        }
        self.skip_ws();
        let Some(c) = self.peek() else { return Ok(PdfObj::Null) };
        // Dispatch on the first byte: delimiters start strings, names and containers; digits and signs start numbers
        Ok(match c {
            b'/' => PdfObj::Name(self.read_name().into()),
            b'(' => PdfObj::String(self.read_literal_string().into()),
            b'<' => {
                // "<<" opens a dictionary, "<" alone a hex string
                if self.data.get(next(self.pos)) == Some(&b'<') {
                    self.pos = self.pos.saturating_add(2);
                    PdfObj::Dict(Arc::new(self.read_dict_body(refs, depth)?))
                } else {
                    PdfObj::String(self.read_hex_string().into())
                }
            }
            b'[' => {
                self.pos = next(self.pos);
                PdfObj::Array(self.read_array_body(refs, depth)?.into())
            }
            // A stray closing delimiter or brace: a one-character keyword, so loops make progress
            b']' | b'>' | b')' | b'{' | b'}' => {
                self.pos = next(self.pos);
                PdfObj::Keyword(char::from(c).to_string().into())
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => self.read_number_or_ref(refs),
            _ => self.read_keyword(),
        })
    }

    /// Reads a name; `#xx` escapes are decoded.
    fn read_name(&mut self) -> String {
        // Skip the slash, then take regular characters
        self.pos = next(self.pos);
        // One character per byte, so no encoding is assumed
        let mut s = String::new();
        while let Some(c) = self.peek().filter(|&c| is_regular(c)) {
            // "#xx" with two hex digits is one byte
            let hi = self.at(self.pos.saturating_add(1)).and_then(hex_val);
            let lo = self.at(self.pos.saturating_add(2)).and_then(hex_val);
            match (c, hi, lo) {
                (b'#', Some(hi), Some(lo)) => {
                    s.push(char::from(hi.wrapping_mul(16).wrapping_add(lo)));
                    self.pos = self.pos.saturating_add(3);
                }
                _ => {
                    s.push(char::from(c));
                    self.pos = next(self.pos);
                }
            }
        }
        s
    }

    /// Reads a bare word: `true`, `false` and `null` become values, anything else a keyword.
    fn read_keyword(&mut self) -> PdfObj {
        let start = self.pos;
        while self.peek().is_some_and(is_regular) {
            self.pos = next(self.pos);
        }
        // A byte that is neither regular nor handled above must still be consumed so loops make progress
        if self.pos == start {
            self.pos = next(self.pos);
        }
        let word: String = self.data.get(start..self.pos).unwrap_or_default().iter().map(|&b| char::from(b)).collect();
        // Three words are values; the rest are operators or structure
        match word.as_str() {
            "true" => PdfObj::Bool(true),
            "false" => PdfObj::Bool(false),
            "null" => PdfObj::Null,
            _ => PdfObj::Keyword(word.into()),
        }
    }

    /// Reads a number, or `N G R` when `refs` is set. Malformed numbers read as 0 (as Acrobat does).
    fn read_number_or_ref(&mut self, refs: bool) -> PdfObj {
        let start = self.pos;
        let mut i = self.pos;
        // Leading signs (some writers emit "--5" or "+-5"): negative when the first is a minus
        let neg = self.at(i) == Some(b'-');
        while matches!(self.at(i), Some(b'-' | b'+')) {
            i = next(i);
        }
        // Integer part
        let mut value = 0.0_f64;
        let mut digits = 0_usize;
        while let Some(d) = self.at(i).filter(u8::is_ascii_digit) {
            value = value * 10.0 + f64::from(d.wrapping_sub(b'0'));
            i = next(i);
            digits = next(digits);
        }
        let mut is_real = false;
        // Fraction
        if self.at(i) == Some(b'.') {
            is_real = true;
            i = next(i);
            // The same order of operations as $SRC, so the last bit agrees
            let mut scale = 0.1_f64;
            while let Some(d) = self.at(i).filter(u8::is_ascii_digit) {
                value += f64::from(d.wrapping_sub(b'0')) * scale;
                scale /= 10.0;
                i = next(i);
                digits = next(digits);
            }
        }
        // A second minus inside a number ("12-3") ends it; trailing garbage digits and dots are consumed with it
        while matches!(self.at(i), Some(b'-' | b'.' | b'0'..=b'9')) {
            i = next(i);
        }
        self.pos = i;
        if !value.is_finite() {
            value = 0.0;
        }
        let n = if neg { -value } else { value };
        // Only a plain non-negative integer can start a reference: look ahead for "G R"
        if refs
            && !is_real
            && !neg
            && digits > 0
            && i == start.saturating_add(digits)
            && let Some(r) = self.try_ref(n)
        {
            return PdfObj::Ref(r);
        }
        PdfObj::Num(n)
    }

    /// After the integer `num`: reads `gen R` when it follows, leaving the position otherwise.
    fn try_ref(&mut self, num: f64) -> Option<PdfRef> {
        let mut i = self.pos;
        // Skips white space; at least one byte of it is required on both sides of the generation
        let skip = |lex: &Self, mut i: usize| {
            while lex.at(i).is_some_and(is_ws) {
                i = next(i);
            }
            i
        };
        let gen_start = skip(self, i);
        if gen_start == i {
            return None;
        }
        i = gen_start;
        // Up to six digits of generation
        let mut gen_num = 0_i64;
        while let Some(d) = self.at(i).filter(|d| d.is_ascii_digit() && i.saturating_sub(gen_start) < 6) {
            gen_num = gen_num.saturating_mul(10).saturating_add(i64::from(d.wrapping_sub(b'0')));
            i = next(i);
        }
        if i == gen_start {
            return None;
        }
        // Then white space, the letter R and a non-regular byte (so "1 0 Rx" is not a reference)
        let r = skip(self, i);
        if r == i || self.at(r) != Some(b'R') || self.at(next(r)).is_some_and(is_regular) {
            return None;
        }
        self.pos = next(r);
        // A huge object number saturates: it names nothing either way
        Some(PdfRef { num: num as i64, gen_num })
    }

    /// Takes the next byte.
    fn take(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.pos = next(self.pos);
        Some(c)
    }

    /// Reads a `( … )` string with escapes and balanced parentheses.
    fn read_literal_string(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        // Balanced parentheses nest without escapes
        let mut depth = 1_usize;
        self.pos = next(self.pos);
        // Walk to the matching close parenthesis; an unterminated string ends at the end of the window
        while depth > 0 {
            let Some(c) = self.take() else { break };
            match c {
                b'(' => {
                    depth = next(depth);
                    out.push(c);
                }
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth > 0 {
                        out.push(c);
                    }
                }
                // A backslash starts an escape: a named character, up to three octal digits, or a line continuation
                b'\\' => self.read_escape(&mut out),
                // A raw CR or CRLF inside a string is one line feed
                13 => {
                    if self.data.get(self.pos) == Some(&10) {
                        self.pos = next(self.pos);
                    }
                    out.push(10);
                }
                _ => out.push(c),
            }
        }
        out
    }

    /// One escape, after its backslash.
    fn read_escape(&mut self, out: &mut Vec<u8>) {
        // A backslash at the very end reads as a NUL byte, as $SRC does
        let e = self.take().unwrap_or(0);
        match e {
            b'n' => out.push(10),
            b'r' => out.push(13),
            b't' => out.push(9),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'0'..=b'7' => {
                // One to three octal digits; the value keeps its low eight bits
                let mut v = u32::from(e.wrapping_sub(b'0'));
                for _ in 0..2 {
                    let Some(d) = self.peek().filter(|d| (b'0'..=b'7').contains(d)) else { break };
                    v = v.wrapping_mul(8).wrapping_add(u32::from(d.wrapping_sub(b'0')));
                    self.pos = next(self.pos);
                }
                out.push(v.to_le_bytes()[0]);
            }
            // A backslash before an end of line continues the line: nothing is added
            13 => {
                if self.data.get(self.pos) == Some(&10) {
                    self.pos = next(self.pos);
                }
            }
            10 => {}
            _ => out.push(e),
        }
    }

    /// Reads a `< … >` hex string: non-hex bytes are ignored, a missing last digit counts as 0.
    fn read_hex_string(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        self.pos = next(self.pos);
        let mut hi: Option<u8> = None;
        // Pair up hex digits until ">"
        while let Some(c) = self.take() {
            if c == b'>' {
                break;
            }
            let Some(v) = hex_val(c) else { continue };
            // The first digit of a pair waits for the second
            match hi.take() {
                None => hi = Some(v),
                Some(h) => out.push(h.wrapping_mul(16).wrapping_add(v)),
            }
        }
        // A lone last digit is the high half of a byte
        if let Some(h) = hi {
            out.push(h.wrapping_mul(16));
        }
        out
    }

    /// Reads array elements up to `]`. A structural keyword (`endobj`) ends a damaged array without being consumed.
    fn read_array_body(&mut self, refs: bool, depth: u32) -> Result<Vec<PdfObj>, EngineError> {
        let mut out = Vec::new();
        // Elements until the closing bracket; every read consumes at least one byte, so the window bounds the loop
        loop {
            self.skip_ws();
            match self.peek() {
                None => break,
                Some(b']') => {
                    self.pos = next(self.pos);
                    break;
                }
                Some(_) => {}
            }
            let save = self.pos;
            let o = self.read_at_depth(refs, depth.saturating_add(1))?;
            // Structural words only appear in damaged arrays: stop and leave them for the caller
            if matches!(&o, PdfObj::Keyword(w) if matches!(&**w, "endobj" | "endstream" | "stream" | "obj")) {
                self.pos = save;
                break;
            }
            // References and nested containers are elements like any other
            out.push(o);
        }
        Ok(out)
    }

    /// True at the `>>` that closes a dictionary.
    fn at_dict_end(&self) -> bool {
        self.peek() == Some(b'>') && self.data.get(next(self.pos)) == Some(&b'>')
    }

    /// Reads dictionary entries up to `>>`; damaged entries (a non-name key, a missing value) are skipped.
    fn read_dict_body(&mut self, refs: bool, depth: u32) -> Result<PdfDict, EngineError> {
        let structural =
            |o: &PdfObj| matches!(o, PdfObj::Keyword(w) if matches!(&**w, "endobj" | "stream" | "endstream"));
        let mut map = PdfDict::new();
        loop {
            self.skip_ws();
            if self.pos >= self.end {
                break;
            }
            // ">>" closes the dictionary
            if self.at_dict_end() {
                self.pos = self.pos.saturating_add(2);
                break;
            }
            let save = self.pos;
            let key = self.read_at_depth(refs, depth.saturating_add(1))?;
            if structural(&key) {
                self.pos = save;
                break;
            }
            // Anything but a name where a key belongs is garbage: skip it
            let PdfObj::Name(key) = key else { continue };
            self.skip_ws();
            if self.at_dict_end() {
                map.insert(key.to_string(), PdfObj::Null);
                continue;
            }
            let value_start = self.pos;
            let value = self.read_at_depth(refs, depth.saturating_add(1))?;
            // A structural word where a value belongs: the value is missing and the word belongs to the caller
            if structural(&value) {
                self.pos = value_start;
                break;
            }
            // A repeated key keeps its first place and takes the newest value
            map.insert(key.to_string(), value);
        }
        Ok(map)
    }
}

/// Finds `pattern` in `data` from `from` (inclusive) before `to` (exclusive).
#[must_use]
pub fn index_of_bytes(data: &[u8], pattern: &[u8], from: usize, to: usize) -> Option<usize> {
    // An empty or inverted range finds nothing
    let window = data.get(from..to.min(data.len()))?;
    let first = *pattern.first()?;
    let mut at = 0;
    // The first byte is compared before the whole pattern, which keeps the scan cheap on large files
    while let Some(found) = window.get(at..)?.iter().position(|&b| b == first) {
        at = at.saturating_add(found);
        if window.get(at..)?.starts_with(pattern) {
            return Some(from.saturating_add(at));
        }
        at = next(at);
    }
    None
}

/// Finds the last occurrence of `pattern` starting at or after `from`.
#[must_use]
pub fn last_index_of_bytes(data: &[u8], pattern: &[u8], from: usize) -> Option<usize> {
    // Walk backwards from the end; the window start bounds the work
    let window = data.get(from..)?;
    let found = window.windows(pattern.len().max(1)).rposition(|w| w == pattern)?;
    Some(from.saturating_add(found))
}

/// An indirect object read from the file: its identity and value.
pub struct IndirectObject {
    pub num: i64,
    pub gen_num: i64,
    pub obj: PdfObj,
}

/// Reads `N G obj … endobj` at `offset`. A stream's `/Length` may be indirect or wrong: `resolve_length` gives the
/// dictionary's value, and the result is checked against the `endstream` keyword; on a mismatch the bytes are found by
/// scanning for it. `None` when no object starts at `offset`.
pub fn read_indirect_object(
    data: &Arc<[u8]>,
    offset: usize,
    resolve_length: &dyn Fn(&PdfObj) -> Result<Option<f64>, EngineError>,
) -> Result<Option<IndirectObject>, EngineError> {
    let mut lex = Lexer::new(data, offset);
    // 1. The header: two integers and "obj"
    let num = lex.read_object(false)?;
    let gen_num = lex.read_object(false)?;
    let keyword = lex.read_object(false)?;
    let (PdfObj::Num(num), PdfObj::Num(gen_num), PdfObj::Keyword(keyword)) = (num, gen_num, keyword) else {
        return Ok(None);
    };
    if &*keyword != "obj" || num.fract() != 0.0 || num < 0.0 {
        return Ok(None);
    }
    let (num, gen_num) = (num as i64, gen_num as i64);
    // 2. The body; an empty object is null
    let mut obj = lex.read_object(true)?;
    if matches!(&obj, PdfObj::Keyword(w) if &**w == "endobj") {
        return Ok(Some(IndirectObject { num, gen_num, obj: PdfObj::Null }));
    }
    // 3. A dictionary followed by "stream" is a stream object
    if let PdfObj::Dict(dict) = &obj {
        lex.skip_ws();
        let after = lex.pos.saturating_add(6);
        let is_stream =
            data.get(lex.pos..after) == Some(b"stream".as_slice()) && !data.get(after).is_some_and(|&c| is_regular(c));
        if is_stream {
            let length = resolve_length(crate::objects::entry(dict, "Length"))?;
            let raw = read_stream_bytes(data, after, length);
            obj = PdfObj::Stream(Arc::new(PdfStream { dict: dict.clone(), raw, num, gen_num }));
        }
    }
    // Anything else is returned as it was read
    Ok(Some(IndirectObject { num, gen_num, obj }))
}

/// The bytes of a stream whose data starts after the `stream` keyword at `from`.
fn read_stream_bytes(data: &Arc<[u8]>, from: usize, length: Option<f64>) -> Bytes {
    // 1. Skip the end of line after the keyword: CRLF, LF (or a lone CR, which damaged files use)
    let mut start = from;
    if data.get(start) == Some(&13) && data.get(next(start)) == Some(&10) {
        start = start.saturating_add(2);
    } else if matches!(data.get(start), Some(10 | 13)) {
        start = next(start);
    }
    // 2. Trust /Length only when "endstream" follows the data (after a few white-space bytes at most)
    let room = data.len().saturating_sub(start);
    if let Some(length) = length.filter(|l| l.fract() == 0.0 && *l >= 0.0 && *l <= room as f64) {
        let stop = start.saturating_add(length as usize);
        let mut q = stop;
        let limit = data.len().min(stop.saturating_add(16));
        while q < limit && data.get(q).is_some_and(|&c| is_ws(c)) {
            q = next(q);
        }
        if data.get(q..).is_some_and(|rest| rest.starts_with(b"endstream")) {
            return Bytes::slice(data, start, stop);
        }
    }
    // 3. Otherwise scan for "endstream" (or, failing that, "endobj") and drop one trailing end of line
    let close = index_of_bytes(data, b"endstream", start, data.len())
        .or_else(|| index_of_bytes(data, b"endobj", start, data.len()));
    let Some(mut stop) = close else { return Bytes::slice(data, start, data.len()) };
    if stop > start && data.get(stop.wrapping_sub(1)) == Some(&10) {
        stop = stop.saturating_sub(1);
    }
    if stop > start && data.get(stop.wrapping_sub(1)) == Some(&13) {
        stop = stop.saturating_sub(1);
    }
    // The data runs up to the end marker
    Bytes::slice(data, start, stop)
}
