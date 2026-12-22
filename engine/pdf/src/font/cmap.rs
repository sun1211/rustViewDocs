//! CMaps (ISO 32000-2 §9.7.5, Adobe TN #5014): codespace ranges, code to CID mappings and ToUnicode maps. Parses
//! embedded CMap streams and ToUnicode streams; Identity-H/V are built in. The predefined CJK CMaps are not shipped.
// Ported: $SRC packages/engine-ts/src/pdf/font/cmap.ts
// Engine: hayro-cmap (parse.rs, lib.rs CMap)

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use vd_contracts::EngineError;

use crate::objects::PdfObj;
use crate::parser::Lexer;

/// Entries a CMap may hold (hostile streams list millions of ranges).
pub const MAX_CMAP_ENTRIES: usize = 1 << 20;
/// Codespace ranges kept.
const MAX_CODESPACES: usize = 256;
/// Longest destination string of one ToUnicode entry; longer ones map nothing (`$SRC` has no limit).
pub const MAX_DESTINATION_BYTES: usize = 1024;

/// One codespace range: `low..=high` over codes of `len` bytes.
#[derive(Clone, Copy, Debug)]
struct Range {
    low: u32,
    high: u32,
    len: usize,
}

/// Codes of one length from `range.low` map to `cid` and upwards.
#[derive(Clone, Copy, Debug)]
struct CidRange {
    range: Range,
    cid: i64,
}

/// What the codes of a `bfrange` map to.
#[derive(Debug)]
enum Destination {
    /// One string whose last UTF-16 unit counts up.
    Base(Vec<u16>),
    /// One string per code.
    List(Vec<Vec<u16>>),
}

#[derive(Debug)]
struct BfRange {
    low: u32,
    high: u32,
    to: Destination,
}

#[derive(Debug, Default)]
struct Tables {
    space: Vec<Range>,
    /// The distinct code lengths of `space`, shortest first.
    lengths: Vec<usize>,
    /// Sorted by code length, then by start.
    cids: Vec<CidRange>,
    chars: HashMap<u32, Vec<u16>>,
    ranges: Vec<BfRange>,
    /// Start code of each stretch and the first range in file order that covers it.
    stretches: Vec<(u64, Option<usize>)>,
}

/// A parsed CMap.
#[derive(Clone, Debug)]
pub struct CMap {
    /// Writing mode 1.
    pub vertical: bool,
    /// `None` for the Identity CMap.
    tables: Option<Arc<Tables>>,
}

/// The big-endian value of up to four bytes.
fn value(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |v, &b| (v << 8) | u32::from(b))
}

impl CMap {
    /// The next character code at `i`: its value and how many bytes it used (at least 1).
    #[must_use]
    pub fn next(&self, bytes: &[u8], i: usize) -> (u32, usize) {
        let rest = bytes.get(i..).unwrap_or_default();
        let one = (u32::from(rest.first().copied().unwrap_or(0)), 1);
        // Identity: two bytes, or one at the very end
        let Some(t) = &self.tables else { return rest.get(..2).map_or(one, |two| (value(two), 2)) };
        // The shortest codespace length that matches wins; with no codespace, codes are two bytes
        let lengths: &[usize] = if t.space.is_empty() { &[2] } else { &t.lengths };
        for &len in lengths {
            let Some(code) = rest.get(..len).map(value) else { continue };
            let is_inside = |r: &Range| r.len == len && code >= r.low && code <= r.high;
            if t.space.is_empty() || t.space.iter().any(is_inside) {
                return (code, len);
            }
        }
        // No codespace matches: consume one byte (as Acrobat does) so the string still advances
        one
    }

    /// CID for a code of the given byte length (0 when unmapped).
    #[must_use]
    pub fn cid(&self, code: u32, len: usize) -> i64 {
        let Some(t) = &self.tables else { return i64::from(code) };
        // The last range of this length that starts at or before the code
        let after = t.cids.partition_point(|r| (r.range.len, r.range.low) <= (len, code));
        let Some(best) = after.checked_sub(1) else { return 0 };
        // Ranges may nest or overlap: look at it and up to 8 before it for one that covers the code
        let covers = |r: &&CidRange| r.range.len == len && code >= r.range.low && code <= r.range.high;
        let found = t.cids.get(..after).and_then(|head| {
            head.get(best).filter(|r| r.range.len == len)?;
            head.iter().rev().take(9).find(covers)
        });
        found.map_or(0, |r| r.cid.saturating_add(i64::from(code.saturating_sub(r.range.low))))
    }

    /// Unicode text for a code (ToUnicode maps).
    #[must_use]
    pub fn unicode(&self, code: u32) -> Option<String> {
        let t = self.tables.as_ref()?;
        // A single mapping beats any range
        if let Some(units) = t.chars.get(&code) {
            return Some(String::from_utf16_lossy(units));
        }
        let after = t.stretches.partition_point(|s| s.0 <= u64::from(code));
        let range = t.ranges.get(t.stretches.get(after.checked_sub(1)?)?.1?)?;
        let offset = code.saturating_sub(range.low);
        match &range.to {
            // A list shorter than the range leaves the rest unmapped
            Destination::List(list) => list.get(offset as usize).map(|u| String::from_utf16_lossy(u)),
            // Count up the last unit, wrapping at 16 bits; an empty destination maps to nothing
            Destination::Base(base) => {
                let mut units = base.clone();
                let last = units.last_mut()?;
                *last = last.wrapping_add(offset as u16);
                Some(String::from_utf16_lossy(&units))
            }
        }
    }
}

/// The Identity CMap: two-byte codes are their own CIDs.
#[must_use]
pub fn identity_cmap(vertical: bool) -> CMap {
    CMap { vertical, tables: None }
}

/// The CMap behind an `/Encoding` name: Identity-H and Identity-V only.
#[must_use]
pub fn predefined_cmap(name: &str) -> Option<CMap> {
    // Other predefined names need data the project does not carry
    match name {
        "Identity-H" => Some(identity_cmap(false)),
        "Identity-V" => Some(identity_cmap(true)),
        _ => None,
    }
}

/// Value and byte length of a code string of 1 to 4 bytes.
fn code_of(o: &PdfObj) -> Option<(u32, usize)> {
    let bytes = o.as_string().filter(|b| !b.is_empty() && b.len() <= 4)?;
    Some((value(bytes), bytes.len()))
}

/// A string of UTF-16BE units.
fn utf16(o: &PdfObj) -> Option<Vec<u16>> {
    let bytes = o.as_string().filter(|b| b.len() <= MAX_DESTINATION_BYTES)?;
    // A single byte is a code point of its own (some writers omit the high byte)
    if let [only] = bytes {
        return Some(vec![u16::from(*only)]);
    }
    // A trailing odd byte is dropped
    Some(bytes.as_chunks::<2>().0.iter().map(|&pair| u16::from_be_bytes(pair)).collect())
}

/// Reads groups of `N` operands until the keyword `end` or the end of the data.
fn read_groups<const N: usize>(lex: &mut Lexer, end: &str, mut f: impl FnMut([PdfObj; N])) -> Result<(), EngineError> {
    // The count of groups is capped
    for _ in 0..MAX_CMAP_ENTRIES.saturating_mul(2) {
        let first = lex.read_object(false)?;
        if matches!(&first, PdfObj::Keyword(word) if &**word == end) || lex.at_end() {
            return Ok(());
        }
        // The first operand is already read
        let mut group: [PdfObj; N] = std::array::from_fn(|_| PdfObj::Null);
        for (i, slot) in group.iter_mut().enumerate() {
            *slot = if i == 0 { first.clone() } else { lex.read_object(false)? };
        }
        f(group);
    }
    Ok(())
}

/// The first range in file order over every stretch of codes, so a lookup does not scan the list.
fn stretches(ranges: &[BfRange]) -> Vec<(u64, Option<usize>)> {
    // A range opens at its start and closes after its end; a reversed range covers nothing
    let mut events: Vec<(u64, bool, usize)> = Vec::new();
    for (i, r) in ranges.iter().enumerate().filter(|(_, r)| r.low <= r.high) {
        events.push((u64::from(r.low), true, i));
        events.push((u64::from(r.high).saturating_add(1), false, i));
    }
    // Events in code order
    events.sort_unstable();
    // Sweep: after all events at one code, the lowest open index owns the stretch
    let mut open = BTreeSet::new();
    let mut out: Vec<(u64, Option<usize>)> = Vec::new();
    for (at, is_start, i) in events {
        if is_start {
            open.insert(i);
        } else {
            open.remove(&i);
        }
        if out.last().is_some_and(|s| s.0 == at) {
            out.pop();
        }
        out.push((at, open.first().copied()));
    }
    out
}

/// The collected sections of one program.
#[derive(Default)]
struct Parser {
    tables: Tables,
    entries: usize,
}

impl Parser {
    /// Counts one entry; false once the cap is reached.
    fn admit(&mut self) -> bool {
        let is_room = self.entries < MAX_CMAP_ENTRIES;
        self.entries = self.entries.saturating_add(1);
        is_room
    }

    /// Reads one section whose opening keyword is `word`.
    fn section(&mut self, lex: &mut Lexer, word: &str) -> Result<(), EngineError> {
        // Each section has its own operand count and closing keyword
        match word {
            "begincodespacerange" => read_groups(lex, "endcodespacerange", |[a, b]| {
                if let (Some((low, len)), Some((high, _))) = (code_of(&a), code_of(&b))
                    && self.tables.space.len() < MAX_CODESPACES
                {
                    self.tables.space.push(Range { low, high, len });
                }
            }),
            "begincidrange" => read_groups(lex, "endcidrange", |[a, b, c]| {
                // A fractional CID is truncated
                if let (Some((low, len)), Some((high, _)), PdfObj::Num(cid)) = (code_of(&a), code_of(&b), c)
                    && self.admit()
                {
                    self.tables.cids.push(CidRange { range: Range { low, high, len }, cid: cid as i64 });
                }
            }),
            "begincidchar" => read_groups(lex, "endcidchar", |[a, b]| {
                // A single code is a range of one
                if let (Some((low, len)), PdfObj::Num(cid)) = (code_of(&a), b)
                    && self.admit()
                {
                    self.tables.cids.push(CidRange { range: Range { low, high: low, len }, cid: cid as i64 });
                }
            }),
            "beginbfchar" => read_groups(lex, "endbfchar", |[a, b]| {
                // A later entry replaces an earlier one
                if let (Some((code, _)), Some(units)) = (code_of(&a), utf16(&b))
                    && self.admit()
                {
                    self.tables.chars.insert(code, units);
                }
            }),
            "beginbfrange" => read_groups(lex, "endbfrange", |[a, b, c]| self.bf_range(&a, &b, &c)),
            _ => Ok(()),
        }
    }

    /// One `bfrange` entry: the destination is one string or one per code.
    fn bf_range(&mut self, a: &PdfObj, b: &PdfObj, c: &PdfObj) {
        // Both ends must be code strings
        let (Some((low, _)), Some((high, _))) = (code_of(a), code_of(b)) else { return };
        if !self.admit() {
            return;
        }
        // Array elements that are not strings map to empty text
        let to = match c.as_array() {
            Some(list) => Destination::List(list.iter().map(|e| utf16(e).unwrap_or_default()).collect()),
            None => match utf16(c) {
                Some(units) => Destination::Base(units),
                None => return,
            },
        };
        self.tables.ranges.push(BfRange { low, high, to });
    }
}

/// Parses a CMap program (an embedded CMap stream or a ToUnicode stream).
///
/// # Errors
/// Corrupt data nested too deeply.
pub fn parse_cmap(data: &[u8]) -> Result<CMap, EngineError> {
    let mut lex = Lexer::new(data, 0);
    let mut parser = Parser::default();
    let mut vertical = false;
    let (mut previous, mut before) = (PdfObj::Null, PdfObj::Null);
    // Token loop: the section keywords select how the following operands are read
    for _ in 0..MAX_CMAP_ENTRIES.saturating_mul(4) {
        if lex.at_end() {
            break;
        }
        let token = lex.read_object(false)?;
        if let PdfObj::Keyword(word) = &token {
            // "/WMode 1 def": the operand two tokens back names the key, the previous one is its value
            if &**word == "def" && before.as_name() == Some("WMode") && previous.number() == Some(1.0) {
                vertical = true;
            }
            parser.section(&mut lex, word)?;
        }
        before = std::mem::replace(&mut previous, token);
    }
    // Sort for the binary searches
    let mut tables = parser.tables;
    tables.cids.sort_by_key(|r| (r.range.len, r.range.low));
    tables.lengths = tables.space.iter().map(|r| r.len).collect::<BTreeSet<_>>().into_iter().collect();
    tables.stretches = stretches(&tables.ranges);
    Ok(CMap { vertical, tables: Some(Arc::new(tables)) })
}
