//! RTF to the Word model (`$SRC` `formats/rtf.ts`): groups, character and paragraph formatting, fonts, colours,
//! Unicode escapes, tables and metadata. Pictures and objects are skipped and reported.

use std::collections::HashMap;
use std::sync::Arc;

use vd_contracts::WarningCode;
use vd_engine_base::js;

use super::decode_text::decode_cp1252;
use crate::word::model::{
    Align, Block, BreakKind, Inline, ParaProps, RunStyle, Table, TableCell, TableRow, VertAlign, WordModel, para,
};

/// Destinations whose content is not document text.
const SKIP: [&str; 29] = [
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "footer",
    "headerl",
    "headerr",
    "headerf",
    "footerl",
    "footerr",
    "footerf",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "themedata",
    "colorschememapping",
    "datastore",
    "latentstyles",
    "xmlnstbl",
    "fldinst",
    "pgdsctbl",
    "filetbl",
    "revtbl",
    "mmathPr",
    "nonshppict",
];
/// Destinations kept as document metadata.
const META: [&str; 3] = ["title", "author", "subject"];
/// Deepest group nesting; a group closing beyond it ends the reading.
const MAX_GROUPS: usize = 4096;
/// Most fonts, colours and cells of a row, and most characters of a font entry or metadata value.
const MAX_ENTRIES: usize = 4096;
const MAX_CELLS: usize = 1024;
const MAX_FIELD: usize = 4096;

/// Control symbols and words that produce text.
fn symbol(name: &str) -> Option<&'static str> {
    // Punctuation words
    Some(match name {
        "emdash" => "\u{2014}",
        "endash" => "\u{2013}",
        "bullet" => "\u{2022}",
        "lquote" => "\u{2018}",
        "rquote" => "\u{2019}",
        // Spaces and control symbols
        "ldblquote" => "\u{201c}",
        "rdblquote" => "\u{201d}",
        "tab" => "\t",
        "emspace" | "enspace" | "qmspace" => " ",
        "~" => "\u{a0}",
        "-" => "",
        "_" => "\u{2011}",
        _ => return None,
    })
}

/// What a group starts from; an inner group gets a copy.
#[derive(Clone)]
struct State {
    run: Arc<RunStyle>,
    skip: bool,
    /// Characters that follow a `\u` escape as its fallback.
    uc: usize,
    dest: Option<String>,
}

#[derive(Clone, Copy, Default)]
struct Colour {
    rgb: [f64; 3],
    set: bool,
}

/// The paragraph properties RTF starts from.
fn plain_para() -> ParaProps {
    ParaProps { after: 0.0, ..ParaProps::default() }
}

fn plain_run(font: String) -> Arc<RunStyle> {
    Arc::new(RunStyle { font, size: 12.0, ..RunStyle::default() })
}

fn empty_text(style: Arc<RunStyle>) -> Inline {
    Inline::Text { text: String::new(), style, link: None }
}

struct Reader {
    stack: Vec<State>,
    st: State,
    /// Font number and name, and the numbers in the order they were first named.
    fonts: HashMap<u64, String>,
    order: Vec<u64>,
    colors: Vec<String>,
    meta: HashMap<String, String>,
    blocks: Vec<Block>,
    pictures: u32,
    inlines: Vec<Inline>,
    pp: ParaProps,
    in_table: bool,
    row: Vec<Vec<Block>>,
    cell: Vec<Block>,
    rows: Vec<TableRow>,
    font_entry: String,
    colour: Colour,
    /// Characters still to drop after a `\u` escape.
    swallow: usize,
    /// The first half of a surrogate pair written as two escapes.
    high: Option<u16>,
    star: bool,
}

impl Reader {
    fn new() -> Self {
        // Times New Roman 12 pt until the file says otherwise
        let st = State { run: plain_run("Times New Roman".to_owned()), skip: false, uc: 1, dest: None };
        Self {
            stack: Vec::new(),
            st,
            fonts: HashMap::new(),
            order: Vec::new(),
            colors: Vec::new(),
            // Nothing collected yet
            meta: HashMap::new(),
            blocks: Vec::new(),
            pictures: 0,
            inlines: Vec::new(),
            pp: plain_para(),
            in_table: false,
            row: Vec::new(),
            // No escape pending
            cell: Vec::new(),
            rows: Vec::new(),
            font_entry: String::new(),
            colour: Colour::default(),
            swallow: 0,
            high: None,
            star: false,
        }
    }

    fn dest(&self) -> &str {
        self.st.dest.as_deref().unwrap_or_default()
    }

    /// Text in the current state, or in a destination that is parsed: the font table and the metadata.
    fn text(&mut self, text: &str) {
        // Characters that stand in for a \u escape are dropped
        let mut text = text;
        if self.swallow > 0 {
            let dropped = text.chars().take(self.swallow).map(char::len_utf8).sum::<usize>();
            self.swallow = self.swallow.saturating_sub(text.chars().take(self.swallow).count());
            // The font table collects names
            text = text.get(dropped..).unwrap_or_default();
            if text.is_empty() {
                return;
            }
        }
        if self.dest() == "fonttbl" {
            if self.font_entry.len() < MAX_FIELD {
                // Metadata collects its value
                self.font_entry.push_str(text);
            }
            return;
        }
        if META.contains(&self.dest()) {
            let held = self.meta.entry(self.dest().to_owned()).or_default();
            if held.len() < MAX_FIELD {
                // Other destinations are not shown
                held.push_str(text);
            }
            return;
        }
        if self.st.skip {
            return;
        }
        // Text of the same run joins the piece before it
        match self.inlines.last_mut() {
            Some(Inline::Text { text: held, style, .. }) if Arc::ptr_eq(style, &self.st.run) => held.push_str(text),
            _ => self.inlines.push(Inline::Text { text: text.to_owned(), style: self.st.run.clone(), link: None }),
        }
    }

    /// One `\u` unit; a surrogate pair comes as two of them.
    fn unit(&mut self, unit: u16) {
        // The first half waits for the second
        let joined = match (self.high.take(), unit) {
            (_, 0xd800..=0xdbff) => {
                self.high = Some(unit);
                self.swallow = self.st.uc;
                return;
            }
            (Some(high), _) => char::decode_utf16([high, unit]).next().and_then(Result::ok),
            (None, _) => char::from_u32(u32::from(unit)),
        };
        // The fallback of an earlier escape still comes first
        self.text(&joined.unwrap_or('\u{fffd}').to_string());
        self.swallow = self.st.uc;
    }

    /// Closes the current paragraph into the body or into the open table cell.
    fn end_para(&mut self) {
        // An empty paragraph keeps the current style
        let mut inlines = std::mem::take(&mut self.inlines);
        if inlines.is_empty() {
            inlines.push(empty_text(self.st.run.clone()));
        }
        let block = para(inlines, self.pp.clone());
        if self.in_table { &mut self.cell } else { &mut self.blocks }.push(block);
    }

    fn end_cell(&mut self) {
        // Text before the mark is the last paragraph of the cell
        if !self.inlines.is_empty() {
            self.end_para();
        }
        let cell = std::mem::take(&mut self.cell);
        // Cells past the cap are dropped
        if self.row.len() < MAX_CELLS {
            self.row.push(cell);
        }
    }

    fn end_row(&mut self) {
        // A cell without text holds an empty paragraph
        let cell = |blocks: Vec<Block>| {
            let blocks = if blocks.is_empty() {
                vec![para(vec![empty_text(Arc::default())], ParaProps::default())]
            } else {
                blocks
            };
            // The row is complete
            TableCell { span: 1, blocks, borders: true, ..TableCell::default() }
        };
        let cells = std::mem::take(&mut self.row).into_iter().map(cell).collect();
        self.rows.push(TableRow { cells, ..TableRow::default() });
        self.in_table = false;
    }

    /// Emits the collected rows as a table once text continues outside it.
    fn flush_table(&mut self) {
        // Equal columns over the text width
        if self.rows.is_empty() || self.in_table {
            return;
        }
        let columns = self.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).max(1);
        let grid = vec![468.0 / columns as f64; columns];
        let rows = std::mem::take(&mut self.rows);
        // Still inside the table: keep collecting
        self.blocks.push(Block::Table(Table { grid, rows, borders: true, ..Table::default() }));
    }

    /// Changes the run style; a new object, so text splits here.
    fn run(&mut self, change: impl FnOnce(&mut RunStyle)) {
        let mut next = (*self.st.run).clone();
        change(&mut next);
        self.st.run = Arc::new(next);
    }

    fn inline_break(&mut self, kind: BreakKind) {
        self.inlines.push(Inline::Br { kind, style: self.st.run.clone() });
    }

    /// Character formatting; `false` when the word is something else.
    fn character(&mut self, name: &str, arg: Option<f64>) -> bool {
        // A control word without an argument, or with a non-zero one, turns a toggle on
        let on = arg.is_none_or(|a| a != 0.0);
        // Colour numbers start at 1; 0 is automatic
        let colour = |colors: &[String]| {
            let index = arg.filter(|a| *a > 0.0).map(|a| a as usize)?;
            colors.get(index).filter(|c| !c.is_empty()).cloned()
        };
        // Toggles
        match name {
            "b" => self.run(|s| s.bold = on),
            "i" => self.run(|s| s.italic = on),
            "ul" => self.run(|s| s.underline = on),
            // Position above or below the line
            "ulnone" => self.run(|s| s.underline = false),
            "strike" => self.run(|s| s.strike = on),
            "caps" => self.run(|s| s.caps = on),
            // Size is in half-points
            "super" => self.run(|s| s.vert = Some(VertAlign::Sup)),
            "sub" => self.run(|s| s.vert = Some(VertAlign::Sub)),
            "nosupersub" => self.run(|s| s.vert = None),
            "fs" => {
                // A font word names an entry inside the table and selects one outside
                if let Some(half) = arg.filter(|a| *a > 0.0 && *a < 4000.0) {
                    self.run(|s| s.size = half / 2.0);
                }
            }
            "f" => {
                if let Some(number) = arg {
                    if self.dest() == "fonttbl" {
                        self.font_entry = format!("{}:", js::number_to_string(number));
                    } else {
                        let font = self.fonts.get(&number.to_bits()).cloned();
                        self.run(|s| s.font = font.unwrap_or_else(|| s.font.clone()));
                    }
                }
            }
            // Colour and highlight
            "cf" => {
                if arg.is_some() {
                    let found = colour(&self.colors);
                    self.run(|s| s.color = found);
                }
            }
            "highlight" | "cb" => {
                if let Some(found) = colour(&self.colors) {
                    self.run(|s| s.highlight = Some(found));
                }
            }
            // Back to the default formatting
            "plain" => {
                let font = self.fonts.get(&0.0_f64.to_bits()).cloned();
                self.st.run = plain_run(font.unwrap_or_else(|| "Times New Roman".to_owned()));
            }
            _ => return false,
        }
        true
    }

    /// Paragraph formatting; indents and spacing are in twips.
    fn paragraph(&mut self, name: &str, arg: Option<f64>) -> bool {
        // Alignment
        let points = arg.unwrap_or(0.0) / 20.0;
        match name {
            "pard" => (self.pp, self.in_table) = (plain_para(), false),
            "ql" => self.pp.align = Align::Left,
            "qc" => self.pp.align = Align::Center,
            // Indents and spacing
            "qr" => self.pp.align = Align::Right,
            "qj" => self.pp.align = Align::Justify,
            "li" => self.pp.left = points,
            "ri" => self.pp.right = points,
            "fi" => self.pp.first_line = points,
            "sb" => self.pp.before = points,
            // Outline levels become heading levels
            "sa" => self.pp.after = points,
            "sl" => {
                if points > 0.0 {
                    self.pp.line_at_least = Some(points);
                }
            }
            "outlinelevel" => {
                if let Some(level) = arg.filter(|a| *a < 9.0) {
                    self.pp.heading = Some((level + 1.0).max(0.0) as u32);
                }
            }
            _ => return false,
        }
        // Other words are not about the paragraph
        true
    }

    fn word(&mut self, name: &str, arg: Option<f64>) {
        // Breaks and tabs
        if self.character(name, arg) || self.paragraph(name, arg) {
            return;
        }
        match name {
            "par" => self.end_para(),
            // Table structure
            "line" => self.inline_break(BreakKind::Line),
            "page" => self.inline_break(BreakKind::Page),
            "tab" => self.inlines.push(Inline::Tab { style: self.st.run.clone() }),
            // Cells collect paragraphs, rows collect cells
            "intbl" => self.in_table = true,
            "cell" => self.end_cell(),
            // Colour table channels
            "row" => self.end_row(),
            "red" | "green" | "blue" => {
                let channel = match name {
                    "red" => 0,
                    "green" => 1,
                    _ => 2,
                };
                if let Some(value) = self.colour.rgb.get_mut(channel) {
                    *value = arg.unwrap_or(0.0);
                }
                // Unicode escapes and their fallback length
                self.colour.set = true;
            }
            "uc" => self.st.uc = arg.unwrap_or(1.0).max(0.0) as usize,
            "u" => {
                if let Some(code) = arg {
                    // Negative numbers count down from 65536
                    let code = if code < 0.0 { code + 65_536.0 } else { code };
                    self.unit(js::to_u32(code) as u16);
                }
            }
            _ => self.other(name),
        }
    }

    /// Text symbols and destinations.
    fn other(&mut self, name: &str) {
        // A destination sends the group's text elsewhere
        if let Some(text) = symbol(name) {
            self.text(text);
        } else if SKIP.contains(&name) || META.contains(&name) {
            self.st.dest = Some(name.to_owned());
            // Pictures and objects are counted so the user is told something was not shown
            if name == "pict" || name == "object" {
                self.pictures = self.pictures.saturating_add(1);
            }
            self.st.skip = !META.contains(&name);
        }
    }

    /// One `;` of the colour table.
    fn end_colour(&mut self) {
        // An entry without channels means automatic
        let colour = std::mem::take(&mut self.colour);
        if self.colors.len() < MAX_ENTRIES {
            let [r, g, b] = colour.rgb.map(|v| v.clamp(0.0, 255.0) as u8);
            self.colors.push(if colour.set { format!("#{r:02x}{g:02x}{b:02x}") } else { String::new() });
        }
    }

    fn open_group(&mut self) {
        // Levels past the cap are not kept: the next closing brace ends the reading anyway
        if self.stack.len() <= MAX_GROUPS.saturating_add(1) {
            self.stack.push(self.st.clone());
        }
        self.star = false;
    }

    /// Closes a group; `false` ends the reading of a file nested past the cap.
    fn close_group(&mut self) -> bool {
        // Leaving a font table entry records it
        if self.dest() == "fonttbl" && self.font_entry.contains(':') {
            // The group's formatting ends with it
            let entry = std::mem::take(&mut self.font_entry);
            let mut parts = entry.split(':');
            let number = js::to_number(parts.next().unwrap_or_default()).to_bits();
            let name = parts.next().unwrap_or_default();
            let name = name.strip_suffix(';').unwrap_or(name).trim().to_owned();
            if self.fonts.len() < MAX_ENTRIES && self.fonts.insert(number, name).is_none() {
                self.order.push(number);
            }
        }
        if let Some(outer) = self.stack.pop() {
            self.st = outer;
        }
        self.stack.len() <= MAX_GROUPS
    }

    /// A control word, after its backslash.
    fn control(&mut self, name: &str, arg: Option<f64>) {
        // `\*\dest`: an ignorable destination is skipped when unknown
        if self.star && !META.contains(&name) {
            // Unknown words after the star name a destination to skip
            (self.st.skip, self.star) = (true, false);
            self.st.dest = Some(name.to_owned());
            return;
        }
        if name == "par" {
            self.flush_table();
        }
        self.word(name, arg);
    }

    /// A control symbol: one character that is not a letter.
    fn mark(&mut self, c: char) {
        // The star, colour separators and escaped braces
        match c {
            '*' => self.star = true,
            // Symbols that stand for text
            ';' if self.dest() == "colortbl" => self.end_colour(),
            '\\' | '{' | '}' => self.text(c.to_string().as_str()),
            _ => {
                if let Some(text) = symbol(c.to_string().as_str()) {
                    self.text(text);
                }
            }
        }
    }

    /// A run of plain text.
    fn plain(&mut self, text: &str) {
        // Colour table entries end at `;`
        if self.dest() == "colortbl" {
            // Text after a table ends it
            for _ in text.matches(';') {
                self.end_colour();
            }
            return;
        }
        self.flush_table();
        self.text(text);
    }

    /// Reads the token at the start of `rest`; returns what follows, or `None` to stop.
    fn token<'a>(&mut self, rest: &'a [u8]) -> Option<&'a [u8]> {
        // Braces open and close groups
        let (&first, after) = rest.split_first()?;
        match first {
            b'{' => self.open_group(),
            b'}' => {
                // Line ends carry no meaning
                if !self.close_group() {
                    return None;
                }
            }
            b'\r' | b'\n' => {}
            b'\\' => return Some(self.backslash(after)),
            _ => {
                let length = rest.iter().position(|b| matches!(b, b'\\' | b'{' | b'}' | b'\r' | b'\n'));
                // Text runs to the next brace or backslash
                let (text, after) = rest.split_at_checked(length.unwrap_or(rest.len()))?;
                self.plain(&decode_cp1252(text));
                return Some(after);
            }
        }
        Some(after)
    }

    /// What follows a backslash: a word with its number, a `\'xx` byte or a symbol.
    fn backslash<'a>(&mut self, rest: &'a [u8]) -> &'a [u8] {
        // A word is letters with an optional signed number
        let letters = rest.iter().position(|b| !b.is_ascii_alphabetic()).unwrap_or(rest.len());
        if letters > 0 {
            let (name, mut after) = rest.split_at_checked(letters).unwrap_or_default();
            let sign = usize::from(after.first() == Some(&b'-'));
            let digits = after.iter().skip(sign).take_while(|b| b.is_ascii_digit()).count();
            // A hex escape is one cp1252 byte
            let mut arg = None;
            if digits > 0 {
                let (number, tail) = after.split_at_checked(sign.saturating_add(digits)).unwrap_or_default();
                arg = std::str::from_utf8(number).ok().and_then(|n| n.parse::<f64>().ok());
                after = tail;
            }
            // One space after a word belongs to it
            after = after.strip_prefix(b" ").unwrap_or(after);
            // Any other character is a control symbol
            self.control(&decode_cp1252(name), arg);
            return after;
        }
        match rest.split_first() {
            Some((b'\'', tail)) => {
                let byte = tail.get(..2).and_then(|h| std::str::from_utf8(h).ok());
                // A sign is not a hex digit
                let byte = byte.filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
                // A lone backslash at the end
                match byte.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(byte) => {
                        self.text(&decode_cp1252(&[byte]));
                        tail.get(2..).unwrap_or_default()
                    }
                    // Not an escape: only the backslash is dropped
                    None => rest,
                }
            }
            Some((&symbol, tail)) => {
                self.mark(decode_cp1252(&[symbol]).chars().next().unwrap_or_default());
                tail
            }
            None => rest,
        }
    }

    fn finish(mut self) -> WordModel {
        // A last paragraph may lack its mark
        if !self.inlines.is_empty() {
            self.end_para();
        }
        self.in_table = false;
        self.flush_table();
        if self.blocks.is_empty() {
            // A document always has a paragraph
            self.blocks.push(para(vec![empty_text(Arc::default())], ParaProps::default()));
        }
        let meta = |name: &str| {
            let value = self.meta.get(name).map(|v| v.trim().to_owned());
            value.filter(|v| !v.is_empty())
        };
        let (title, author) = (meta("title"), meta("author"));
        // Each font once, in the order first named
        let mut fonts: Vec<String> = Vec::new();
        // Title and author from the info group
        for name in self.order.iter().filter_map(|n| self.fonts.get(n)) {
            if !fonts.contains(name) {
                fonts.push(name.clone());
            }
        }
        let warnings = (self.pictures > 0).then_some((WarningCode::ImageSkipped, self.pictures)).into_iter().collect();
        WordModel {
            // Skipped pictures are reported
            blocks: self.blocks,
            title,
            author,
            warnings,
            fonts,
            source_format: "rtf".to_owned(),
            ..WordModel::default()
        }
    }
}

/// Reads an `.rtf` file.
#[must_use]
pub fn read_rtf(bytes: &[u8]) -> WordModel {
    // Token by token until the end
    let mut reader = Reader::new();
    let mut rest = bytes;
    while let Some(next) = reader.token(rest) {
        rest = next;
    }
    reader.finish()
}
