//! Legacy Word 97-2003 binary (`.doc`) to the Word model (`$SRC` `formats/doc.ts`). Text comes through the piece
//! table; character and paragraph formatting from the FKP pages and the style sheet; tables from the cell and row marks;
//! fields show their result. Encrypted files (XOR, RC4, RC4 `CryptoAPI`) are decrypted after the password is checked.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use vd_contracts::{EngineError, WarningCode};
use vd_engine_base::crypto::legacy::{LegacyCipher, decrypt_ranges, open_rc4, open_xor};
use vd_engine_base::image::{metafile_items, parse_metafile};
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::scene::BoxPt;

use super::decode_text::decode_cp1252;
use super::doc_pictures::{DocPicture, doc_picture};
use crate::word::model::{
    Align, Block, BreakKind, Inline, ParaProps, Picture, RunStyle, Table, TableCell, TableRow, VectorObject,
    VectorResult, VertAlign, WordModel, para,
};

/// Word's 16 legacy colour indexes (`sprmCIco`).
const ICO: [&str; 17] = [
    "", "#000000", "#0000ff", "#00ffff", "#00ff00", "#ff00ff", "#ff0000", "#ffff00", "#ffffff", "#000080", "#008080",
    "#008000", "#800080", "#800000", "#808000", "#808080", "#c0c0c0",
];
/// Largest style sheet and the deepest base chain followed.
const MAX_STYLES: usize = 4096;
const MAX_STYLE_DEPTH: usize = 16;
/// Most formatting runs, characters, open fields and cells of a row (hostile input).
const MAX_RUNS: usize = 1_000_000;
const MAX_CHARS: u32 = 50_000_000;
const MAX_FIELDS: usize = 64;
const MAX_CELLS: usize = 1024;
const MAX_INSTRUCTION: usize = 8192;

/// Property modifiers: opcode to operand bytes.
type Sprms<'a> = BTreeMap<u16, &'a [u8]>;

/// The properties of one paragraph or run: its style index (paragraphs only) and its modifiers.
#[derive(Clone, Default)]
pub(super) struct Props<'a> {
    pub(super) istd: u16,
    pub(super) sprms: Sprms<'a>,
}

pub(super) struct Run<'a> {
    pub(super) from: u32,
    pub(super) to: u32,
    pub(super) props: Props<'a>,
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    let field = data.get(at..).and_then(|d| d.first_chunk().copied());
    field.map_or_else(|| u16::from(data.get(at).copied().unwrap_or(0)), u16::from_le_bytes)
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    let byte = |i: usize| u32::from(data.get(at.saturating_add(i)).copied().unwrap_or(0));
    byte(0) | byte(1) << 8 | byte(2) << 16 | byte(3) << 24
}

fn offset(value: u32) -> usize {
    value as usize
}

/// The bytes `start..end`, cut to what there is.
fn part(data: &[u8], start: usize, end: usize) -> &[u8] {
    let end = end.min(data.len());
    data.get(start.min(end)..end).unwrap_or_default()
}

/// Parses a grpprl (a list of SPRMs); the operand size comes from the `spra` bits of each opcode.
fn sprms(data: &[u8], start: usize, end: usize) -> Sprms<'_> {
    // Operand sizes by the spra field
    let mut out = BTreeMap::new();
    let mut at = start;
    while at.saturating_add(2) <= end {
        let op = u16_at(data, at);
        let spra = usize::from(op >> 13);
        let mut length = usize::from([1_u8, 1, 2, 4, 2, 2, 0, 3].get(spra).copied().unwrap_or(0));
        at = at.saturating_add(2);
        if spra == 6 {
            // A variable operand states its length; the table-definition one uses two bytes
            length = usize::from(data.get(at).copied().unwrap_or(0));
            // Each property is kept by its opcode, the last one winning
            at = at.saturating_add(1);
            if op == 0xd608 {
                length = usize::from(u16_at(data, at.saturating_sub(1)));
                at = at.saturating_add(1);
            }
        }
        let stop = at.saturating_add(length);
        if stop > end {
            break;
        }
        out.insert(op, part(data, at, stop));
        at = stop;
    }
    out
}

/// One formatted-property page: the runs it describes.
fn page_runs<'a>(page: &'a [u8], paragraphs: bool, out: &mut Vec<Run<'a>>) {
    // The run count is the last byte of the page
    let count = usize::from(page.get(511).copied().unwrap_or(0));
    for k in 0..count {
        if out.len() >= MAX_RUNS {
            return;
        }
        let (from, to) = (u32_at(page, k.saturating_mul(4)), u32_at(page, k.saturating_add(1).saturating_mul(4)));
        // Character pages hold one offset byte per run, paragraph pages 13-byte entries
        let entry = count.saturating_add(1).saturating_mul(4);
        let entry = entry.saturating_add(k.saturating_mul(if paragraphs { 13 } else { 1 }));
        // Offsets are stored halved; zero means no formatting
        let at = usize::from(page.get(entry).copied().unwrap_or(0)).saturating_mul(2);
        let mut props = Props::default();
        if at != 0 {
            let size = usize::from(page.get(at).copied().unwrap_or(0));
            if paragraphs {
                // `cb` words follow; a zero `cb` puts the count in the next byte
                let (start, length) = if size > 0 {
                    (at.saturating_add(1), size.saturating_mul(2).saturating_sub(1))
                } else {
                    let next = usize::from(page.get(at.saturating_add(1)).copied().unwrap_or(0));
                    (at.saturating_add(2), next.saturating_mul(2))
                };
                props.istd = u16_at(part(page, start, start.saturating_add(2)), 0);
                props.sprms = sprms(page, start.saturating_add(2), start.saturating_add(length).min(511));
            } else {
                let start = at.saturating_add(1);
                props.sprms = sprms(page, start, start.saturating_add(size).min(511));
            }
        }
        out.push(Run { from, to, props });
    }
}

/// Every formatted-property run of a bin table (`PlcBte`: n+1 positions, then n page numbers).
fn fkp_runs<'a>(word: &'a [u8], table: &[u8], at: u32, length: u32, paragraphs: bool) -> Vec<Run<'a>> {
    // A table outside the stream formats nothing
    let mut out = Vec::new();
    let (at, length) = (offset(at), offset(length));
    if length < 8 || at.checked_add(length).is_none_or(|end| end > table.len()) {
        // Positions come first, then one page number per run
        return out;
    }
    let count = length.saturating_sub(4) / 8;
    for i in 0..count.min(100_000) {
        // Page numbers sit after the positions
        let entry = count.saturating_add(1).saturating_add(i).saturating_mul(4);
        let page = offset(u32_at(table, at.saturating_add(entry)) & 0x003f_ffff).saturating_mul(512);
        // Runs are searched by position
        if let Some(bytes) = page.checked_add(512).and_then(|end| word.get(page..end)) {
            page_runs(bytes, paragraphs, &mut out);
        }
    }
    out.sort_by_key(|r| r.from);
    out
}

/// The run containing a file position.
fn find_run(runs: &[Run<'_>], at: u32) -> Option<usize> {
    // Runs are sorted and do not overlap
    let found = runs.binary_search_by(|r| {
        if at < r.from {
            std::cmp::Ordering::Greater
        } else if at >= r.to {
            // A position between runs has none
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    found.ok()
}

/// One style-sheet entry: kind (1 paragraph, 2 character), base style, name and its modifiers.
#[derive(Default)]
pub(super) struct Style<'a> {
    base: usize,
    name: String,
    paragraph: Sprms<'a>,
    character: Sprms<'a>,
}

/// One `STD`: the fixed part, the name and the property sets.
fn style_entry(std: &[u8], fixed: usize) -> Style<'_> {
    let kind = (std.get(2).copied().unwrap_or(1) & 0x0f).max(1);
    let base = usize::from(u16_at(std, 2) >> 4);
    let sets = usize::from(std.get(4).copied().unwrap_or(0) & 0x0f);
    // Name: a length, UTF-16 units and a terminating zero
    let units = usize::from(u16_at(std, fixed)).min(256);
    let name = (0..units).map(|k| u16_at(std, fixed.saturating_add(2).saturating_add(k.saturating_mul(2))));
    let name = String::from_utf16_lossy(&name.collect::<Vec<_>>());
    let mut at = fixed.saturating_add(units.saturating_mul(2)).saturating_add(4);
    // Property sets: each a length, the bytes and a pad to an even offset
    let mut held: Vec<&[u8]> = Vec::new();
    for _ in 0..sets.min(3) {
        if at.saturating_add(2) > std.len() {
            break;
        }
        let length = usize::from(u16_at(std, at));
        held.push(part(std, at.saturating_add(2), at.saturating_add(2).saturating_add(length)));
        at = at.saturating_add(2).saturating_add(length).saturating_add(length & 1);
    }
    let set = |index: usize, skip: usize| held.get(index).map_or_else(Sprms::new, |b| sprms(b, skip, b.len()));
    let (paragraph, character) = match kind {
        // A paragraph style: its paragraph set after the style index, then its character set
        1 => (set(0, 2), set(1, 0)),
        2 => (Sprms::new(), set(0, 0)),
        _ => (Sprms::new(), Sprms::new()),
    };
    Style { base, name, paragraph, character }
}

/// The style sheet (`STSH`): a header, then one entry per style; empty slots keep the numbering aligned.
fn style_sheet(table: &[u8], at: u32, length: u32) -> Vec<Style<'_>> {
    // The header says how long it is itself
    let (at, length) = (offset(at), offset(length));
    let Some(sheet) = at.checked_add(length).and_then(|end| table.get(at..end)).filter(|s| s.len() >= 4) else {
        return Vec::new();
    };
    let header = usize::from(u16_at(sheet, 0));
    let info = part(sheet, 2, header.saturating_add(2));
    // Entries follow, each with its length
    if info.len() < 4 {
        return Vec::new();
    }
    // The fixed part of an entry is 10 bytes in Word 97 and 18 later
    let count = usize::from(u16_at(info, 0)).min(MAX_STYLES);
    let fixed = if u16_at(info, 2) == 0x12 { 18 } else { 10 };
    let mut out = Vec::new();
    let mut at = header.saturating_add(2);
    while out.len() < count && at.saturating_add(2) <= sheet.len() {
        // An empty slot keeps the numbering aligned
        let size = usize::from(u16_at(sheet, at));
        let std = part(sheet, at.saturating_add(2), at.saturating_add(2).saturating_add(size));
        at = at.saturating_add(2).saturating_add(size);
        let empty = || Style { base: 0xfff, ..Style::default() };
        out.push(if size == 0 || std.len() < fixed { empty() } else { style_entry(std, fixed) });
    }
    out
}

/// A style's modifiers over those of its ancestors, the root first.
fn style_props<'a>(styles: &[Style<'a>], istd: usize, paragraphs: bool) -> Sprms<'a> {
    // Walk to the root, stopping at a cycle
    let mut chain = Vec::new();
    let mut i = istd;
    while let Some(style) = styles.get(i).filter(|_| chain.len() < MAX_STYLE_DEPTH && !chain.contains(&i)) {
        chain.push(i);
        // Apply the root first so the style itself wins
        i = style.base;
    }
    let mut out = Sprms::new();
    for style in chain.iter().rev().filter_map(|&i| styles.get(i)) {
        out.extend(if paragraphs { &style.paragraph } else { &style.character });
    }
    out
}

/// Font names from the font table (`SttbfFfn`): UTF-16 or legacy entries, each a name after a 39-byte header.
fn font_table(table: &[u8], at: u32, length: u32) -> Vec<String> {
    // A table outside the stream names no fonts
    let (at, length) = (offset(at), offset(length));
    let Some(data) = at.checked_add(length).and_then(|end| table.get(at..end)).filter(|d| d.len() >= 4) else {
        return Vec::new();
    };
    let extended = u16_at(data, 0) == 0xffff;
    let count = usize::from(u16_at(data, if extended { 2 } else { 0 })).min(1024);
    let extra = usize::from(u16_at(data, if extended { 4 } else { 2 }));
    // The header gives the count and the extra bytes per entry
    let mut out = Vec::new();
    let mut at = if extended { 6 } else { 4 };
    while out.len() < count && at < data.len() {
        // Extended entries count UTF-16 units, legacy ones bytes
        let size = if extended {
            usize::from(u16_at(data, at)).saturating_mul(2)
        } else {
            usize::from(data.get(at).copied().unwrap_or(0))
        };
        let start = at.saturating_add(if extended { 2 } else { 1 });
        // Names end at a zero unit
        let entry = part(data, start, start.saturating_add(size));
        let units = entry.get(39..).unwrap_or_default().as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p));
        let name: Vec<u16> = units.take_while(|u| *u != 0).take(64).collect();
        out.push(String::from_utf16_lossy(&name));
        at = start.saturating_add(size).saturating_add(extra);
    }
    out
}

/// Character style from the modifiers; the font index resolves through the font table.
fn run_style(sprms: &Sprms<'_>, fonts: &[String]) -> RunStyle {
    // Word 97 text is Times New Roman 12 pt unless said otherwise
    let mut s = RunStyle { font: "Times New Roman".to_owned(), size: 12.0, ..RunStyle::default() };
    let byte = |op: u16| sprms.get(&op).map(|b| b.first().copied().unwrap_or(0));
    let word = |op: u16| sprms.get(&op).map(|b| u16_at(b, 0));
    // Toggle operands: an odd value turns the property on
    let toggle = |op: u16| byte(op).map(|v| v % 2 == 1);
    let colour =
        |op: u16| byte(op).and_then(|v| ICO.get(usize::from(v))).filter(|c| !c.is_empty()).map(|c| (*c).to_owned());
    s.bold = toggle(0x0835).unwrap_or(s.bold);
    s.italic = toggle(0x0836).unwrap_or(s.italic);
    // Superscript or subscript
    s.strike = toggle(0x0837).unwrap_or(s.strike);
    s.caps = toggle(0x083b).unwrap_or(s.caps);
    s.underline = byte(0x2a3e).map_or(s.underline, |v| v != 0);
    // Size in half-points; colour by index or RGB
    if let Some(half) = word(0x4a43).filter(|h| *h > 0 && *h < 4000) {
        s.size = f64::from(half) / 2.0;
    }
    s.color = colour(0x2a42).or(s.color);
    if let Some(&[r, g, b, ..]) = sprms.get(&0x6870).copied().filter(|v| v.get(3).is_none_or(|a| *a == 0)) {
        s.color = Some(format!("#{r:02x}{g:02x}{b:02x}"));
    }
    // The highlight uses the same colour table
    s.vert = match byte(0x2a48) {
        Some(1) => Some(VertAlign::Sup),
        Some(2) => Some(VertAlign::Sub),
        _ => None,
    };
    s.highlight = colour(0x2a0c);
    let face = word(0x4a4f).and_then(|i| fonts.get(usize::from(i))).filter(|f| !f.is_empty());
    s.font = face.cloned().unwrap_or(s.font);
    s
}

/// Paragraph properties with the table marks of its paragraph.
struct Marks {
    pub(super) props: ParaProps,
    in_table: bool,
    row_end: bool,
}

/// Paragraph modifiers; headings by style name (`heading N`), else the built-in styles 1 to 9.
fn para_props(sprms: &Sprms<'_>, istd: u16, name: &str) -> Marks {
    // A style named "heading N" sets the level
    let byte = |op: u16| sprms.get(&op).and_then(|b| b.first().copied());
    // Twips, the newer modifier before the older
    let pick = |new: u16, old: u16| sprms.get(&new).or_else(|| sprms.get(&old)).copied().unwrap_or_default();
    let signed = |new: u16, old: u16| f64::from(u16_at(pick(new, old), 0).cast_signed()) / 20.0;
    let unsigned = |op: u16| f64::from(u16_at(sprms.get(&op).copied().unwrap_or_default(), 0)) / 20.0;
    let trimmed = name.trim();
    let named = trimmed.get(..8).filter(|p| p.eq_ignore_ascii_case("heading "));
    let level = named.and(trimmed.get(8..)).filter(|d| d.len() == 1).and_then(|d| d.parse::<u32>().ok());
    let level = level.filter(|l| *l >= 1);
    // Justification, indents, spacing and level
    let level = level.unwrap_or(if name.is_empty() { u32::from(istd) } else { 0 });
    let heading = (1..=9).contains(&level).then_some(level);
    let align = match byte(0x2461).or_else(|| byte(0x2403)) {
        Some(1) => Align::Center,
        Some(2) => Align::Right,
        Some(3) => Align::Justify,
        _ => Align::Left,
    };
    let props = ParaProps {
        align,
        // Table flags mark cell-end and row-end paragraphs
        left: signed(0x845e, 0x840f),
        right: signed(0x845d, 0x840e),
        first_line: signed(0x8460, 0x8411),
        before: unsigned(0xa413),
        after: unsigned(0xa414),
        heading,
        keep_next: heading.is_some(),
        ..ParaProps::default()
    };
    Marks { props, in_table: byte(0x2416) == Some(1), row_end: byte(0x2417) == Some(1) }
}

/// One field being read: its instruction until the separator, then its result.
pub(super) struct Field {
    result: bool,
    instruction: String,
    link: Option<Arc<str>>,
}

/// The address of a `HYPERLINK "…"` instruction.
fn hyperlink(instruction: &str) -> Option<&str> {
    // The keyword is matched without regard to case
    let lower = instruction.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower.get(from..).and_then(|l| l.find("hyperlink")) {
        let after = from.saturating_add(found).saturating_add(9);
        let rest = instruction.get(after..)?;
        // The address is the quoted text after it
        let spaced = rest.trim_start();
        let quoted = spaced.strip_prefix('"').filter(|_| spaced.len() < rest.len());
        if let Some((url, _)) = quoted.and_then(|q| q.split_once('"')).filter(|(url, _)| !url.is_empty()) {
            return Some(url);
        }
        from = after;
    }
    None
}

/// The streams of a file, decrypted.
struct Streams {
    word: Vec<u8>,
    table: Vec<u8>,
    pub(super) data: Option<Vec<u8>>,
    encrypted: bool,
}

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.into() }
}

/// Reads the streams and, for an encrypted file, checks the password and decrypts them.
fn streams(cf: &CompoundFile, password: Option<&str>) -> Result<Streams, EngineError> {
    // The FIB signature identifies a Word document
    let word = cf.stream("WordDocument")?.filter(|w| w.len() >= 0x200);
    let mut word = word.ok_or_else(|| corrupt("WordDocument stream"))?;
    if u16_at(&word, 0) != 0xa5ec {
        return Err(corrupt("FIB signature"));
    }
    let flags = u16_at(&word, 0x0a);
    let name = if flags & 0x0200 != 0 { "1Table" } else { "0Table" };
    // Bit 9 chooses the table stream
    let mut table = cf.stream(name)?.ok_or_else(|| corrupt("table stream"))?;
    let mut data = cf.stream("Data")?;
    let encrypted = flags & 0x0100 != 0;
    if encrypted {
        let password = password.ok_or(EngineError::NeedsPassword)?;
        // XOR keeps its verifier in the header of the document, RC4 at the start of the table stream
        let cipher =
            if flags & 0x8000 != 0 { open_xor(u32_at(&word, 0x0e), password)? } else { open_rc4(&table, 0, password)? };
        let header = match &cipher {
            LegacyCipher::Rc4 { header_end, .. } => *header_end,
            // The Data stream holds inline pictures
            LegacyCipher::Xor(_) => 0,
        };
        // The first 68 bytes of the document and the header of the table stream stay plain
        let (end, table_end) = (word.len(), table.len());
        decrypt_ranges(&mut word, &cipher, 512, &[(68, end)]);
        decrypt_ranges(&mut table, &cipher, 512, &[(header, table_end)]);
        if let Some(data) = &mut data {
            let end = data.len();
            decrypt_ranges(data, &cipher, 512, &[(0, end)]);
        }
    }
    Ok(Streams { word, table, data, encrypted })
}

/// One UTF-16 unit of the text and where its bytes are.
struct Unit {
    unit: u16,
    at: u32,
}

/// Walks the piece table: compressed pieces are cp1252 at half the offset, others UTF-16. Gives at most `max` characters.
fn characters(word: &[u8], table: &[u8], max: usize) -> Result<Vec<Unit>, EngineError> {
    // Character count of the body text
    let total = u32_at(word, 0x4c);
    let (start, length) = (offset(u32_at(word, 0x1a2)), offset(u32_at(word, 0x1a6)));
    let end = start.checked_add(length).filter(|end| *end <= table.len()).ok_or_else(|| corrupt("CLX"))?;
    // Property modifiers come first, then the piece table
    let mut at = start;
    while at < end && table.get(at) == Some(&0x01) {
        at = at.saturating_add(3).saturating_add(usize::from(u16_at(table, at.saturating_add(1))));
    }
    if table.get(at) != Some(&0x02) {
        return Err(corrupt("piece table"));
    }
    // Skip the property modifiers
    let size = offset(u32_at(table, at.saturating_add(1)));
    let plc = at.saturating_add(5);
    let pieces = size.saturating_sub(4) / 12;
    let mut out = Vec::new();
    let most = (total.min(MAX_CHARS) as usize).min(max);
    let position = |i: usize| plc.saturating_add(i.saturating_mul(4));
    for i in 0..pieces {
        // Each piece maps a character range to file offsets
        if out.len() >= most || position(i) >= table.len() {
            break;
        }
        let (from, to) = (u32_at(table, position(i)), u32_at(table, position(i.saturating_add(1))));
        let descriptor = position(pieces.saturating_add(1)).saturating_add(i.saturating_mul(8));
        let raw = u32_at(table, descriptor.saturating_add(2));
        let compressed = raw & 0x4000_0000 != 0;
        let base = if compressed { (raw & 0x3fff_ffff) / 2 } else { raw };
        // A compressed piece has one byte per character
        let width = if compressed { 1 } else { 2 };
        for k in 0..to.saturating_sub(from) {
            let place = base.saturating_add(k.saturating_mul(width));
            let held = word.get(offset(place)..offset(place).saturating_add(width as usize));
            let Some(bytes) = held.filter(|_| out.len() < most) else { break };
            let unit =
                if compressed { decode_cp1252(bytes).encode_utf16().next().unwrap_or(0) } else { u16_at(bytes, 0) };
            out.push(Unit { unit, at: place });
        }
    }
    Ok(out)
}

/// The formatting tables and what has been built from the text.
pub(super) struct Builder<'a> {
    pub(super) characters: Vec<Run<'a>>,
    pub(super) paragraphs: Vec<Run<'a>>,
    pub(super) styles: Vec<Style<'a>>,
    pub(super) fonts: Vec<String>,
    pub(super) data: Option<&'a [u8]>,
    pub(super) blocks: Vec<Block>,
    pub(super) inlines: Vec<Inline>,
    pub(super) cell: Vec<Block>,
    pub(super) row: Vec<Vec<Block>>,
    pub(super) rows: Vec<TableRow>,
    pub(super) fields: Vec<Field>,
    pub(super) deeper: usize,
    /// The style of the run being read, where it was computed and for which paragraph style.
    pub(super) style: Option<(Arc<RunStyle>, u32, u16)>,
    pub(super) used: Vec<String>,
    pub(super) named: HashSet<String>,
    pub(super) skipped: u32,
    /// The first half of a surrogate pair.
    pub(super) high: Option<u16>,
}

impl<'a> Builder<'a> {
    pub(super) fn flush_table(&mut self) {
        // Equal columns over the text width
        if self.rows.is_empty() {
            return;
        }
        let columns = self.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).max(1);
        let grid = vec![468.0 / columns as f64; columns];
        let rows = std::mem::take(&mut self.rows);
        // No rows means no table is open
        self.blocks.push(Block::Table(Table { grid, rows, borders: true, ..Table::default() }));
    }

    fn used_font(&mut self, font: &str) {
        if self.named.insert(font.to_owned()) {
            self.used.push(font.to_owned());
        }
    }

    /// A paragraph or cell mark closes the paragraph, inside a table when the paragraph says so.
    fn mark(&mut self, code: u16, at: u32) {
        // The paragraph style chain first, then the paragraph's own modifiers
        let own = find_run(&self.paragraphs, at).and_then(|i| self.paragraphs.get(i)).map(|r| r.props.clone());
        let own = own.unwrap_or_default();
        let mut merged = style_props(&self.styles, usize::from(own.istd), true);
        merged.extend(&own.sprms);
        let name = self.styles.get(usize::from(own.istd)).map_or("", |s| s.name.as_str());
        let marks = para_props(&merged, own.istd, name);
        // Outside a table the paragraph goes to the body
        let mut inlines = std::mem::take(&mut self.inlines);
        if inlines.is_empty() {
            let style = self.style.as_ref().map(|s| s.0.clone()).unwrap_or_default();
            inlines.push(Inline::Text { text: String::new(), style, link: None });
        }
        let block = para(inlines, marks.props);
        if !marks.in_table {
            // Inside one it joins the open cell
            self.flush_table();
            self.blocks.push(block);
        } else if code == 0x07 && marks.row_end {
            // The row mark's own paragraph holds nothing to show
            let cell = |blocks| TableCell { span: 1, blocks, borders: true, ..TableCell::default() };
            let cells = std::mem::take(&mut self.row).into_iter().map(cell).collect();
            self.rows.push(TableRow { cells, ..TableRow::default() });
        } else {
            self.cell.push(block);
            if code == 0x07 && self.row.len() < MAX_CELLS {
                self.row.push(std::mem::take(&mut self.cell));
            }
        }
    }

    /// The style at a position: recomputed only where the character run or the paragraph style changes.
    fn style_at(&mut self, at: u32) -> Arc<RunStyle> {
        // The same character run keeps the same style object, so its text merges
        let istd = find_run(&self.paragraphs, at).and_then(|i| self.paragraphs.get(i)).map_or(0, |r| r.props.istd);
        let run = find_run(&self.characters, at);
        if let Some((style, last, held)) = &self.style
            && at >= *last
            && istd == *held
            && run.is_some()
            && run == find_run(&self.characters, *last)
        {
            let style = style.clone();
            // A character style lies between the paragraph style and the run
            self.style = Some((style.clone(), at, istd));
            return style;
        }
        // The paragraph style's formatting, a character style's, then the run's own
        let own = run.and_then(|i| self.characters.get(i)).map(|r| r.props.sprms.clone()).unwrap_or_default();
        let mut merged = style_props(&self.styles, usize::from(istd), false);
        if let Some(named) = own.get(&0x4a30) {
            merged.extend(style_props(&self.styles, usize::from(u16_at(named, 0)), false));
        }
        // Remember the family for the font report
        merged.extend(&own);
        let style = Arc::new(run_style(&merged, &self.fonts));
        self.used_font(&style.font);
        self.style = Some((style.clone(), at, istd));
        style
    }

    /// An inline picture: `sprmCPicLocation` points at its `PICF`; metafiles become drawings.
    fn picture(&mut self, at: u32) {
        // The location is an offset into the Data stream
        let run = find_run(&self.characters, at).and_then(|i| self.characters.get(i));
        let place = run.and_then(|r| r.props.sprms.get(&0x6a03)).map(|b| offset(u32_at(b, 0)));
        let found = self.data.zip(place).and_then(|(data, place)| doc_picture(data, place));
        // What cannot be shown is counted for the warning
        match found.and_then(inline_picture) {
            Some(inline) => self.inlines.push(inline),
            None => self.skipped = self.skipped.saturating_add(1),
        }
    }

    /// Field marks and instructions; `true` when the unit was consumed.
    fn field(&mut self, unit: u16) -> bool {
        // Begin: a new field starts with its instruction
        match unit {
            0x13 => {
                // Separator: what follows is the result, shown as text
                if self.fields.len() < MAX_FIELDS {
                    self.fields.push(Field { result: false, instruction: String::new(), link: None });
                } else {
                    self.deeper = self.deeper.saturating_add(1);
                }
            }
            0x14 => {
                if let Some(field) = self.fields.last_mut() {
                    field.result = true;
                    field.link = hyperlink(&field.instruction).map(Arc::from).or_else(|| field.link.take());
                }
            }
            0x15 => {
                // End: back to the enclosing field
                if self.deeper > 0 {
                    self.deeper = self.deeper.saturating_sub(1);
                } else {
                    self.fields.pop();
                }
            }
            _ => {
                let Some(field) = self.fields.last_mut().filter(|f| !f.result) else { return false };
                // Instructions are never shown
                if field.instruction.len() < MAX_INSTRUCTION {
                    field.instruction.push(char::from_u32(u32::from(unit)).unwrap_or('\u{fffd}'));
                }
            }
        }
        true
    }

    /// A printable unit joins the text piece of the same style and link.
    fn text(&mut self, unit: u16, style: Arc<RunStyle>) {
        // A surrogate pair spans two units
        let c = match (self.high.take(), unit) {
            (_, 0xd800..=0xdbff) => {
                self.high = Some(unit);
                return;
            }
            (Some(high), _) => char::decode_utf16([high, unit]).next().and_then(Result::ok),
            // The innermost field with an address makes the text a link
            (None, _) => char::from_u32(u32::from(unit)),
        };
        let c = c.unwrap_or('\u{fffd}');
        let link = self.fields.iter().find_map(|f| f.link.clone());
        // Append to the last piece when nothing changed
        match self.inlines.last_mut() {
            Some(Inline::Text { text, style: held, link: to }) if Arc::ptr_eq(held, &style) && *to == link => {
                text.push(c);
            }
            _ => self.inlines.push(Inline::Text { text: c.to_string(), style, link }),
        }
    }

    pub(super) fn unit(&mut self, unit: u16, at: u32) {
        // Field characters come before everything else
        if self.field(unit) {
            // Paragraph and cell marks, then pictures
            return;
        }
        match unit {
            0x0d | 0x07 => self.mark(unit, at),
            0x01 => self.picture(at),
            // Floating drawn objects live in the drawing of the table stream and are not drawn
            0x08 => self.skipped = self.skipped.saturating_add(1),
            _ => {
                // Breaks, tabs and printable text
                let style = self.style_at(at);
                match unit {
                    0x0b => self.inlines.push(Inline::Br { kind: BreakKind::Line, style }),
                    0x0c => self.inlines.push(Inline::Br { kind: BreakKind::Page, style }),
                    0x09 => self.inlines.push(Inline::Tab { style }),
                    0..0x20 => {}
                    _ => self.text(unit, style),
                }
            }
        }
    }
}

/// A picture as an inline: metafiles are drawn, a metafile that does not parse is skipped.
fn inline_picture(picture: DocPicture) -> Option<Inline> {
    // Metafiles are replayed as vector items
    let DocPicture { w, h, mime, bytes, crop } = picture;
    if mime == "image/x-emf" || mime == "image/x-wmf" {
        let parsed = Arc::new(parse_metafile(&bytes)?);
        let draw = Arc::new(move |_: &vd_engine_base::fonts::db::FontDb, _: Option<&crate::word::model::DrawAt>| {
            let items = metafile_items(&parsed, BoxPt { x: 0.0, y: 0.0, w, h });
            // The drawing has the picture's own size
            VectorResult { items, ..VectorResult::default() }
        });
        return Some(Inline::Vector(VectorObject { w, h, draw, link: None, float: None, fit: None, display: None }));
    }
    Some(Inline::Image(Picture {
        w,
        h,
        mime: mime.to_owned(),
        // Other types are decoded when drawn
        bytes: bytes.into(),
        link: None,
        float: None,
        crop,
        flip_h: false,
        flip_v: false,
    }))
}

/// Reads a `.doc` compound file.
///
/// # Errors
/// `CorruptDocument` for a damaged file, `NeedsPassword` or `WrongPassword` for an encrypted one.
pub fn read_doc(cf: &CompoundFile, password: Option<&str>) -> Result<WordModel, EngineError> {
    // Decrypted streams and the text of the piece table
    let files = streams(cf, password)?;
    let (word, table) = (files.word.as_slice(), files.table.as_slice());
    // A character takes a byte at least. Pieces that name the same bytes again and again, or bytes that a stream only
    // claims to have, would make millions of characters out of a few kilobytes
    let text = characters(word, table, cf.file_size())?;
    // Positions in the header of the document: the bin tables, the style sheet and the font table
    let mut builder = Builder {
        characters: fkp_runs(word, table, u32_at(word, 0xfa), u32_at(word, 0xfe), false),
        paragraphs: fkp_runs(word, table, u32_at(word, 0x102), u32_at(word, 0x106), true),
        styles: style_sheet(table, u32_at(word, 0xa2), u32_at(word, 0xa6)),
        fonts: font_table(table, u32_at(word, 0x112), u32_at(word, 0x116)),
        // Everything formatting needs, read once
        data: files.data.as_deref(),
        blocks: Vec::new(),
        inlines: Vec::new(),
        cell: Vec::new(),
        row: Vec::new(),
        rows: Vec::new(),
        fields: Vec::new(),
        // Characters in document order
        deeper: 0,
        style: None,
        used: Vec::new(),
        named: HashSet::new(),
        skipped: 0,
        high: None,
    };
    builder.used_font("Times New Roman");
    // The file may end without a last mark
    for unit in text {
        builder.unit(unit.unit, unit.at);
    }
    builder.flush_table();
    // Text after the last paragraph mark still forms a paragraph
    if !builder.inlines.is_empty() {
        let inlines = std::mem::take(&mut builder.inlines);
        builder.blocks.push(para(inlines, ParaProps::default()));
    }
    if builder.blocks.is_empty() {
        let empty = Inline::Text { text: String::new(), style: Arc::default(), link: None };
        // A document always has a paragraph
        builder.blocks.push(para(vec![empty], ParaProps::default()));
    }
    let skipped = builder.skipped;
    Ok(WordModel {
        blocks: builder.blocks,
        warnings: (skipped > 0).then_some((WarningCode::ImageSkipped, skipped)).into_iter().collect(),
        fonts: builder.used,
        source_format: "doc".to_owned(),
        encrypted: files.encrypted,
        ..WordModel::default()
    })
}
