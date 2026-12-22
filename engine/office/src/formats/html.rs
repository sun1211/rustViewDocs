//! HTML to the Word model (`$SRC` `formats/html.ts`): block structure, lists, tables, inline formatting and links.
//! Nothing is fetched or run: pictures and style sheets named by address are ignored, scripts are skipped.

use vd_engine_base::color::hex6;
use vd_engine_base::js;

use super::decode_text::decode_text;
use super::inline_builder::InlineBuilder;
use super::markdown::is_space;
use crate::word::model::{
    Align, Block, BorderLine, Inline, ParaBorders, ParaProps, RunStyle, Table, TableCell, TableRow, VertAlign,
    WordModel, para,
};

const HEADING_SIZES: [f64; 6] = [20.0, 16.0, 14.0, 13.0, 12.0, 11.0];
/// Bytes that may be spent on tags that turn out not to be tags, before `<` is only text (hostile input).
const MAX_WASTED: usize = 4 << 20;
/// Deepest nesting of lists and tables, and most cells in a row (hostile input).
const MAX_NESTING: usize = 64;
const MAX_CELLS: usize = 1024;
/// Tags that push a style even when it changes nothing, so their closing tag balances.
const INLINE_TAGS: [&str; 13] =
    ["b", "strong", "i", "em", "u", "s", "span", "font", "sup", "sub", "code", "mark", "small"];
const NAMED_COLORS: [(&str, &str); 11] = [
    ("red", "#ff0000"),
    ("blue", "#0000ff"),
    ("green", "#008000"),
    ("black", "#000000"),
    ("white", "#ffffff"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("orange", "#ffa500"),
    ("purple", "#800080"),
    ("navy", "#000080"),
    ("maroon", "#800000"),
];

/// Named entities beyond the XML five that documents commonly use.
fn entity(name: &str) -> Option<&'static str> {
    // The XML five and spacing
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        // Marks and dashes
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "lsquo" => "‘",
        // Quotes and bullets
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "bull" => "•",
        "middot" => "·",
        "euro" => "€",
        "pound" => "£",
        // Currency, maths and legal signs
        "yen" => "¥",
        "deg" => "°",
        "times" => "×",
        "divide" => "÷",
        "laquo" => "«",
        "raquo" => "»",
        "para" => "¶",
        "sect" => "§",
        _ => return None,
    })
}

/// The length of the leading bytes that pass `keep`.
fn span(text: &[u8], keep: impl Fn(&u8) -> bool) -> usize {
    text.iter().position(|b| !keep(b)).unwrap_or(text.len())
}

/// One reference at the start of `text` (which follows a `&`): what it stands for and its length.
fn reference(text: &str) -> Option<(String, usize)> {
    // A number, decimal or hex
    let bytes = text.as_bytes();
    let (value, mut used) = if let Some(number) = text.strip_prefix('#') {
        let hex = number.starts_with(['x', 'X']);
        let digits = if hex { number.get(1..)? } else { number };
        let radix = if hex { 16 } else { 10 };
        let length = span(digits.as_bytes(), |b| char::from(*b).is_digit(radix));
        if length == 0 {
            // A name of letters
            return None;
        }
        // Out of range stands for nothing; half a surrogate pair cannot be a character
        let point = u32::from_str_radix(digits.get(..length)?, radix).ok().filter(|p| *p > 0 && *p < 0x11_0000);
        let value = point.map_or_else(String::new, |p| char::from_u32(p).unwrap_or('\u{fffd}').to_string());
        (value, length.saturating_add(if hex { 2 } else { 1 }))
    } else {
        let length = span(bytes, u8::is_ascii_alphabetic);
        let name = text.get(..length).filter(|n| !n.is_empty())?;
        (entity(&name.to_ascii_lowercase())?.to_owned(), length)
    };
    // The semicolon is optional
    if bytes.get(used) == Some(&b';') {
        used = used.saturating_add(1);
    }
    Some((value, used))
}

/// Decodes character references; unknown names stay as written.
fn decode_entities(text: &str) -> String {
    // Copy up to each reference
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at.saturating_add(1)..).unwrap_or_default();
        // What is not a reference stays as written
        if let Some((value, used)) = reference(after) {
            out.push_str(&value);
            rest = after.get(used..).unwrap_or_default();
        } else {
            out.push('&');
            rest = after;
        }
    }
    out + rest
}

/// CSS colour to hex: `#rgb`, `#rrggbb`, `rgb()` or a basic name.
fn css_color(value: &str) -> Option<String> {
    // Hex forms
    let s = value.trim_matches(is_space).to_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        // Three digits are each doubled
        if js::utf16_len(&s) == 4 {
            return Some(format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>()));
        }
        // The functional form
        return hex6(Some(&js::slice(hex, 0, Some(6))));
    }
    if let Some(inside) = s.strip_prefix("rgb(") {
        let mut parts = inside.split(',').map(|p| p.trim_start_matches(is_space));
        let mut channel = |last: bool| {
            let part = parts.next()?;
            // A basic name
            let digits = span(part.as_bytes(), u8::is_ascii_digit);
            // The first two channels must be followed by their comma
            let ends = last || part.get(digits..)?.trim_matches(is_space).is_empty();
            let number = js::to_number(part.get(..digits).filter(|d| !d.is_empty() && ends)?);
            Some(number.min(255.0) as u8)
        };
        let (r, g, b) = (channel(false)?, channel(false)?, channel(true)?);
        return Some(format!("#{r:02x}{g:02x}{b:02x}"));
    }
    NAMED_COLORS.iter().find(|(name, _)| *name == s).map(|(_, hex)| (*hex).to_owned())
}

/// The leading number of a CSS value, as `parseFloat` reads it.
fn leading_number(value: &str) -> f64 {
    // An optional sign and digits
    let bytes = value.as_bytes();
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |from: usize| span(bytes.get(from..).unwrap_or_default(), u8::is_ascii_digit);
    // Then an optional fraction
    let mut end = sign.saturating_add(digits(sign));
    if bytes.get(end) == Some(&b'.') {
        end = end.saturating_add(1).saturating_add(digits(end.saturating_add(1)));
    }
    value.get(..end).and_then(|n| n.parse().ok()).unwrap_or(f64::NAN)
}

/// The attributes of one tag, names lower-cased; a repeated name keeps its last value.
struct Attrs(Vec<(String, String)>);

impl Attrs {
    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// What a tag and its attributes change in the run style.
#[derive(Default, PartialEq)]
struct Patch {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    vert: Option<VertAlign>,
    font: Option<String>,
    highlight: Option<String>,
    color: Option<String>,
    size: Option<f64>,
}

impl Patch {
    fn apply(&self, style: &mut RunStyle) {
        // Flags only turn on
        style.bold |= self.bold;
        style.italic |= self.italic;
        style.underline |= self.underline;
        style.strike |= self.strike;
        style.vert = self.vert.or(style.vert);
        // Values replace what was inherited when present
        if let Some(font) = &self.font {
            style.font.clone_from(font);
        }
        style.highlight = self.highlight.clone().or_else(|| style.highlight.take());
        style.color = self.color.clone().or_else(|| style.color.take());
        style.size = self.size.unwrap_or(style.size);
    }

    /// One declaration of the `style` attribute.
    fn declare(&mut self, key: &str, value: &str) {
        // Weight, slant and lines
        match key {
            "font-weight" if value == "bold" || js::to_number(value) >= 600.0 => self.bold = true,
            "font-style" if value == "italic" => self.italic = true,
            // Colours that cannot be read change nothing
            "text-decoration" if value.contains("underline") => self.underline = true,
            "text-decoration" if value.contains("line-through") => self.strike = true,
            "color" => self.color = css_color(value).or_else(|| self.color.take()),
            // Size in points
            "background-color" | "background" => self.highlight = css_color(value).or_else(|| self.highlight.take()),
            "font-size" => {
                // Pixels and ems are converted; anything else is points
                let n = leading_number(value);
                if n > 0.0 && n < 400.0 {
                    let factor = if value.ends_with("px") {
                        0.75
                    } else if value.ends_with("em") {
                        11.0
                    } else {
                        1.0
                    };
                    self.size = Some(n * factor);
                }
            }
            // The first family of the list
            "font-family" => {
                let first = value.split(',').next().unwrap_or_default().replace(['"', '\''], "");
                let first = first.trim_matches(is_space);
                if !first.is_empty() {
                    self.font = Some(first.to_owned());
                }
            }
            _ => {}
        }
    }
}

/// The formatting a tag implies, then its presentational attributes and inline style.
fn style_for(tag: &str, attrs: &Attrs) -> Patch {
    // Formatting the tag itself implies
    let is = |names: &[&str]| names.contains(&tag);
    let mut out = Patch {
        bold: is(&["b", "strong", "th"]),
        italic: is(&["i", "em", "cite"]),
        underline: is(&["u", "ins"]),
        // The color attribute of old pages
        strike: is(&["s", "strike", "del"]),
        font: is(&["code", "tt", "kbd", "pre"]).then(|| "Courier New".to_owned()),
        highlight: is(&["mark"]).then(|| "#ffff00".to_owned()),
        ..Patch::default()
    };
    if is(&["sup", "sub"]) {
        out.vert = Some(if tag == "sup" { VertAlign::Sup } else { VertAlign::Sub });
    }
    // Inline CSS declarations
    out.color = attrs.get("color").and_then(css_color);
    for declaration in attrs.get("style").unwrap_or_default().split(';') {
        let mut parts = declaration.split(':').map(|p| p.trim_matches(is_space).to_lowercase());
        let (key, value) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        out.declare(&key, &value);
    }
    out
}

/// One tag as written.
struct Tag<'a> {
    name: String,
    closing: bool,
    self_closing: bool,
    attrs: &'a str,
    /// Bytes from the `<` to after the `>`.
    length: usize,
}

/// The length of the white space at the start of `text`.
fn blank(text: &str) -> usize {
    text.len().saturating_sub(text.trim_start_matches(is_space).len())
}

/// The length of an attribute name: up to a space, `=`, `>` or `/`.
fn name_length(text: &str) -> usize {
    text.find(|c: char| is_space(c) || matches!(c, '=' | '>' | '/')).unwrap_or(text.len())
}

/// The length of a value at the start of `text`, quotes included.
fn value_length(text: &str) -> usize {
    // A quoted value counts only when something that may follow a value follows it
    if let Some(quote) = text.chars().next().filter(|c| matches!(c, '"' | '\''))
        && let Some(close) = text.get(1..).and_then(|t| t.find(quote))
    {
        // An unquoted value runs to a space or the end of the tag
        let end = close.saturating_add(2);
        let next = text.get(end..).unwrap_or_default();
        if next.starts_with(is_space) || next.starts_with('>') || next.starts_with("/>") {
            return end;
        }
    }
    text.find(|c: char| is_space(c) || c == '>').unwrap_or(text.len())
}

/// The attributes at the start of `text`: each is spaces, a name and an optional value. Returns their length.
fn attributes(text: &str, mut each: impl FnMut(&str, &str)) -> usize {
    // Each attribute needs white space before it
    let mut at = 0_usize;
    // The name ends the attribute when no value follows
    loop {
        let rest = text.get(at..).unwrap_or_default();
        let gap = blank(rest);
        let rest = rest.get(gap..).unwrap_or_default();
        let name = name_length(rest);
        // A value is optional
        if gap == 0 || name == 0 {
            return at;
        }
        let mut length = gap.saturating_add(name);
        let after = rest.get(name..).unwrap_or_default();
        let equals = blank(after);
        let mut value = "";
        // A lone "=" is left for the tag to reject
        if let Some(tail) = after.get(equals..).and_then(|t| t.strip_prefix('=')) {
            let spaces = blank(tail);
            let found = tail.get(spaces..).unwrap_or_default();
            let size = value_length(found);
            if size > 0 {
                value = found.get(..size).unwrap_or_default();
                length = length.saturating_add(equals).saturating_add(1).saturating_add(spaces).saturating_add(size);
            }
        }
        each(rest.get(..name).unwrap_or_default(), value);
        at = at.saturating_add(length);
    }
}

/// The tag at the start of `text`; `Err` carries the bytes looked at when it is not one.
fn tag_at(text: &str) -> Result<Tag<'_>, usize> {
    // The name starts with a letter
    let mut at = 1;
    let closing = text.get(at..).is_some_and(|t| t.starts_with('/'));
    at = at.saturating_add(usize::from(closing));
    let rest = text.get(at..).unwrap_or_default().as_bytes();
    let name = span(rest, u8::is_ascii_alphanumeric);
    if !rest.first().is_some_and(u8::is_ascii_alphabetic) {
        // Attributes, then optional space
        return Err(at);
    }
    let after_name = at.saturating_add(name);
    let length = attributes(text.get(after_name..).unwrap_or_default(), |_, _| {});
    let end = after_name.saturating_add(length);
    let tail = text.get(end..).unwrap_or_default();
    let tail = tail.get(blank(tail)..).unwrap_or_default();
    // Only `>` or `/>` ends a tag
    let self_closing = tail.starts_with("/>");
    // The result says how far the tag goes
    let after = tail.strip_prefix("/>").or_else(|| tail.strip_prefix('>')).ok_or(end)?;
    Ok(Tag {
        name: text.get(at..after_name).unwrap_or_default().to_ascii_lowercase(),
        closing,
        // `</p/>` and `<br/>` are told apart by how the whole tag ends
        self_closing: self_closing
            || text.get(..text.len().saturating_sub(after.len())).is_some_and(|w| w.ends_with("/>")),
        attrs: text.get(after_name..end).unwrap_or_default(),
        length: text.len().saturating_sub(after.len()),
    })
}

/// A row being collected.
#[derive(Default)]
struct Row {
    cells: Vec<Vec<Block>>,
    header: bool,
}

#[derive(Default)]
struct Grid {
    rows: Vec<Row>,
    /// Row and cell that receive blocks.
    cell: Option<(usize, usize)>,
}

/// Table from collected cells: equal columns over the text width, borders on.
fn table_of(grid: Grid) -> Block {
    // Every row gets the same number of cells
    let columns = grid.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).max(1);
    let row = |row: Row| {
        let mut held = row.cells.into_iter();
        let cell = |_| {
            // A missing or empty cell holds an empty paragraph
            let blocks = held.next().filter(|b| !b.is_empty());
            let empty = Inline::Text { text: String::new(), style: std::sync::Arc::default(), link: None };
            let blocks = blocks.unwrap_or_else(|| vec![para(vec![empty], ParaProps::default())]);
            TableCell { span: 1, blocks, borders: true, ..TableCell::default() }
        };
        TableRow { cells: (0..columns).map(cell).collect(), header: row.header, ..TableRow::default() }
    };
    // Columns share the text width
    let width = vec![468.0 / columns as f64; columns];
    Block::Table(Table {
        grid: width,
        rows: grid.rows.into_iter().map(row).collect(),
        borders: true,
        ..Table::default()
    })
}

/// What the tags build.
struct Html {
    blocks: Vec<Block>,
    builder: InlineBuilder,
    /// Formatting of the paragraph being collected.
    props: ParaProps,
    /// Whether the next number of an ordered list is shown, and the last one.
    lists: Vec<(bool, f64)>,
    tables: Vec<Grid>,
    /// Lists and tables opened past the cap.
    deeper: usize,
    /// 1 inside script or style, -1 inside the title.
    skip: i8,
    pre: i64,
    title: String,
}

/// A paragraph with the space HTML paragraphs have.
fn spaced() -> ParaProps {
    ParaProps { after: 6.0, ..ParaProps::default() }
}

impl Html {
    /// Where finished blocks go: the open cell of the innermost table, else the document.
    fn target(&mut self) -> &mut Vec<Block> {
        // The open cell of the innermost table
        let cell = self.tables.last_mut().and_then(|t| {
            let (row, cell) = t.cell?;
            t.rows.get_mut(row)?.cells.get_mut(cell)
        });
        // Otherwise the document itself
        match cell {
            Some(cell) => cell,
            None => &mut self.blocks,
        }
    }

    /// Ends the paragraph; one of only white space is dropped.
    fn flush(&mut self) {
        // Paragraph formatting applies once
        let inlines = self.builder.take();
        let props = std::mem::replace(&mut self.props, spaced());
        let shown = |i: &Inline| match i {
            // White space alone makes no paragraph
            Inline::Text { text, .. } => !text.trim_matches(is_space).is_empty(),
            _ => true,
        };
        if inlines.iter().any(shown) {
            self.target().push(para(inlines, props));
        }
    }

    /// Text between tags: white space collapses outside `<pre>`.
    fn text(&mut self, raw: &str) {
        // Skipped content is never shown, apart from the collected title
        if self.skip != 0 {
            if self.skip == -1 {
                self.title.push_str(raw);
            }
            return;
        }
        let text = decode_entities(raw);
        if self.pre != 0 {
            // Preformatted text keeps its lines
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    self.builder.br();
                }
                self.builder.text(line);
            }
            return;
        }
        let mut out = String::with_capacity(text.len());
        let mut blank = false;
        // Other white space collapses to one space
        for c in text.chars() {
            if !is_space(c) {
                out.push(c);
            } else if !blank {
                out.push(' ');
            }
            blank = is_space(c);
        }
        // Runs of white space become one space
        self.builder.text(&out);
    }

    fn rule(&mut self) {
        // A rule is an empty paragraph with a bottom border
        self.flush();
        let bottom = Some(BorderLine { color: "#999999".to_owned(), width: 0.75, style: None });
        let borders = Some(ParaBorders { bottom, ..ParaBorders::default() });
        let empty = Inline::Text { text: String::new(), style: std::sync::Arc::default(), link: None };
        self.target().push(para(vec![empty], ParaProps { borders, ..ParaProps::default() }));
    }

    /// Lists and their items.
    fn list(&mut self, tag: &str, closing: bool, attrs: &Attrs) {
        // An item takes the depth and marker of the innermost list
        self.flush();
        if tag == "li" {
            if !closing {
                // A hanging indent with a bullet or the next number
                let depth = self.lists.len().saturating_sub(1);
                // Closing a list past the cap only counts down
                let label = match self.lists.last_mut() {
                    Some((true, n)) => {
                        *n += 1.0;
                        format!("{}.", js::number_to_string(*n))
                    }
                    _ => "•".to_owned(),
                };
                let left = 36.0 + depth as f64 * 18.0;
                self.props =
                    ParaProps { left, first_line: -18.0, label: Some(label), after: 2.0, ..ParaProps::default() };
            }
        } else if closing {
            // Opening one past the cap only counts
            if self.deeper > 0 {
                self.deeper = self.deeper.saturating_sub(1);
            } else {
                self.lists.pop();
            }
        } else if self.lists.len() >= MAX_NESTING {
            // The first number can be stated
            self.deeper = self.deeper.saturating_add(1);
        } else {
            let start = attrs.get("start").map_or(1.0, js::to_number);
            self.lists.push((tag == "ol", start - 1.0));
        }
    }

    /// Tables, rows and cells.
    fn table(&mut self, tag: &str, closing: bool) {
        // A new table collects its own rows
        match tag {
            "table" => {
                // Its end turns it into a block where it stands
                self.flush();
                if !closing && self.tables.len() < MAX_NESTING {
                    self.tables.push(Grid::default());
                } else if !closing {
                    self.deeper = self.deeper.saturating_add(1);
                } else if self.deeper > 0 {
                    self.deeper = self.deeper.saturating_sub(1);
                } else if let Some(grid) = self.tables.pop() {
                    let table = table_of(grid);
                    self.target().push(table);
                }
            }
            // A row starts empty
            "tr" => {
                if let Some(grid) = self.tables.last_mut().filter(|_| !closing) {
                    grid.rows.push(Row::default());
                }
            }
            _ => self.cell(tag == "th", closing),
        }
    }

    /// Cells collect blocks; a `th` makes its row a header row.
    fn cell(&mut self, header: bool, closing: bool) {
        // Cells outside any table are ignored
        if self.tables.is_empty() {
            return;
        }
        self.flush();
        let Some(grid) = self.tables.last_mut() else { return };
        if closing {
            grid.cell = None;
            // The closing tag ends the collection
            if header {
                self.builder.pop();
            }
            return;
        }
        if grid.rows.is_empty() {
            grid.rows.push(Row::default());
        }
        let at = grid.rows.len().saturating_sub(1);
        // A cell without a row starts one
        if let Some(row) = grid.rows.last_mut().filter(|r| r.cells.len() < MAX_CELLS) {
            row.cells.push(Vec::new());
            row.header |= header;
            grid.cell = Some((at, row.cells.len().saturating_sub(1)));
        }
        if header {
            self.builder.push(|s| s.bold = true, None);
        }
    }

    /// Block tags flush the paragraph; inline tags push and pop run styles.
    fn tag(&mut self, tag: &Tag<'_>, attrs: &Attrs) {
        // Paragraph-like containers, with their alignment
        let closing = tag.closing;
        // A heading closes the style it opened
        match tag.name.as_str() {
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside" | "figure"
            | "figcaption" => {
                // Headings are bold at their size
                self.flush();
                if !closing {
                    let align = text_align(attrs.get("style").unwrap_or_default()).or_else(|| attrs.get("align"));
                    self.props.align = match align {
                        Some("center") => Align::Center,
                        Some("right") => Align::Right,
                        Some("justify") => Align::Justify,
                        _ => Align::Left,
                    };
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                // Line breaks, rules, lists and quotes
                self.flush();
                let level = tag.name.as_bytes().get(1).map_or(1, |d| u32::from(d.wrapping_sub(b'0')));
                if closing {
                    self.builder.pop();
                } else {
                    let heading = Some(level);
                    self.props =
                        ParaProps { heading, before: 12.0, after: 6.0, keep_next: true, ..ParaProps::default() };
                    let size = HEADING_SIZES.get(level.saturating_sub(1) as usize).copied().unwrap_or(11.0);
                    self.builder.push(
                        |s| {
                            (s.bold, s.size) = (true, size);
                        },
                        None,
                    );
                }
            }
            // Preformatted blocks
            "br" => self.builder.br(),
            "hr" => self.rule(),
            "ul" | "ol" | "li" => self.list(&tag.name, closing, attrs),
            // Links carry their address
            "blockquote" => {
                self.flush();
                if !closing {
                    self.props = ParaProps { left: 36.0, right: 36.0, ..spaced() };
                }
            }
            // Table parts
            "pre" => {
                self.flush();
                if closing {
                    self.pre = self.pre.saturating_sub(1);
                    self.builder.pop();
                } else {
                    self.pre = self.pre.saturating_add(1);
                    self.builder.push(
                        |s| {
                            (s.font, s.size) = ("Courier New".to_owned(), 10.0);
                        },
                        None,
                    );
                    self.props.shade = Some("#f3f3f3".to_owned());
                }
            }
            // Pictures show their alternative text
            "a" if closing => self.builder.pop(),
            "a" => self.builder.push(
                |s| {
                    (s.color, s.underline) = (Some("#0563c1".to_owned()), true);
                },
                attrs.get("href"),
            ),
            // Everything else is inline
            "table" | "tr" | "td" | "th" => self.table(&tag.name, closing),
            "img" => {
                if let Some(alt) = attrs.get("alt").filter(|a| !a.is_empty()) {
                    self.builder.text(&format!("[{alt}]"));
                }
            }
            _ => self.inline(tag, attrs),
        }
    }

    /// Inline formatting tags push and pop a style; unknown tags are transparent.
    fn inline(&mut self, tag: &Tag<'_>, attrs: &Attrs) {
        // Unknown tags without style change nothing
        let name = tag.name.as_str();
        let patch = style_for(name, attrs);
        if patch == Patch::default() && !INLINE_TAGS.contains(&name) && name != "big" {
            return;
        }
        // A self-closing tag opens nothing
        if tag.closing {
            self.builder.pop();
        } else if !tag.self_closing {
            let factor = match name {
                "small" => Some(0.85),
                // small and big scale the current size
                "big" => Some(1.2),
                _ => None,
            };
            let size = factor.map(|f| self.builder.style().size * f);
            self.builder.push(
                |s| {
                    patch.apply(s);
                    s.size = size.unwrap_or(s.size);
                },
                None,
            );
        }
    }

    /// Script, style and head are never shown; the title is kept as metadata.
    fn skipped(&mut self, tag: &Tag<'_>) -> bool {
        // Content of these is never shown
        match tag.name.as_str() {
            "script" | "style" | "head" | "noscript" => self.skip = i8::from(!tag.closing),
            "title" => self.skip = if tag.closing { 0 } else { -1 },
            _ => return self.skip != 0,
        }
        true
    }
}

/// The value of `text-align` in a style attribute.
fn text_align(style: &str) -> Option<&str> {
    // The word after the colon
    let (_, after) = style.split_once("text-align")?;
    let value = after.trim_start_matches(is_space).strip_prefix(':')?.trim_start_matches(is_space);
    let length = span(value.as_bytes(), |b| b.is_ascii_alphanumeric() || *b == b'_');
    value.get(..length).filter(|v| !v.is_empty())
}

/// Reads an `.html` file.
#[must_use]
pub fn read_html(bytes: &[u8]) -> WordModel {
    // Text up to the next tag
    let source = decode_text(bytes);
    let mut html = Html {
        blocks: Vec::new(),
        builder: InlineBuilder::new(),
        // Comments are dropped
        props: spaced(),
        lists: Vec::new(),
        tables: Vec::new(),
        deeper: 0,
        // A tag with its attributes
        skip: 0,
        pre: 0,
        title: String::new(),
    };
    // Comments that never close and tags that never end are looked for only so long
    let (mut unclosed, mut wasted) = (false, 0_usize);
    let mut rest = source.as_str();
    // Quotes are removed from values
    while !rest.is_empty() {
        let text = rest.find('<').unwrap_or(rest.len());
        if text > 0 {
            html.text(rest.get(..text).unwrap_or_default());
            rest = rest.get(text..).unwrap_or_default();
            // Skipped containers swallow their tags
            continue;
        }
        if let Some(comment) = rest.strip_prefix("<!--").filter(|_| !unclosed) {
            if let Some(end) = comment.find("-->") {
                rest = comment.get(end.saturating_add(3)..).unwrap_or_default();
                continue;
            }
            unclosed = true;
        }
        // What is left forms the last paragraph
        match (wasted < MAX_WASTED).then(|| tag_at(rest)) {
            Some(Ok(tag)) => {
                let mut attrs = Vec::new();
                attributes(tag.attrs, |name, value| {
                    let quoted = value.len() >= 2
                        && (value.starts_with('"') && value.ends_with('"')
                            || value.starts_with('\'') && value.ends_with('\''));
                    let value = if quoted { value.get(1..value.len().saturating_sub(1)) } else { Some(value) };
                    attrs.push((name.to_lowercase(), decode_entities(value.unwrap_or_default())));
                });
                if !html.skipped(&tag) {
                    html.tag(&tag, &Attrs(attrs));
                }
                rest = rest.get(tag.length..).unwrap_or_default();
            }
            // Not a tag: the `<` is text of its own
            found => {
                wasted = wasted.saturating_add(found.and_then(Result::err).unwrap_or(0));
                html.text("<");
                rest = rest.get(1..).unwrap_or_default();
            }
        }
    }
    html.flush();
    let title = decode_entities(html.title.trim_matches(is_space));
    // The title becomes metadata
    WordModel {
        blocks: html.blocks,
        title: (!title.is_empty()).then_some(title),
        fonts: vec!["Calibri".to_owned()],
        source_format: "html".to_owned(),
        ..WordModel::default()
    }
}
