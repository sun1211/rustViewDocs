//! Markdown to the Word model (`$SRC` `formats/markdown.ts`): a `CommonMark` subset of headings, paragraphs, lists,
//! quotes, code, rules, pipe tables, emphasis and links. Images are never fetched.

use std::sync::Arc;

use vd_engine_base::js;

use super::decode_text::decode_text;
use super::inline_builder::InlineBuilder;
use crate::word::model::{
    Block, BorderLine, Inline, ParaBorders, ParaProps, RunStyle, Table, TableCell, TableRow, WordModel, para,
};

const HEADING_SIZES: [f64; 6] = [20.0, 16.0, 14.0, 13.0, 12.0, 11.0];
/// Most columns of one table (hostile input).
const MAX_COLUMNS: usize = 1024;

/// Finds the next occurrence of one character, remembering the last answer so a long line is scanned once.
struct Next {
    of: char,
    found: Option<usize>,
}

impl Next {
    fn at(&mut self, text: &[char], from: usize) -> usize {
        // The last answer still stands while it is ahead
        if let Some(at) = self.found.filter(|at| *at >= from) {
            return at;
        }
        let tail = text.get(from..).unwrap_or_default();
        let at = tail.iter().position(|c| *c == self.of).map_or(text.len(), |p| from.saturating_add(p));
        self.found = Some(at);
        // Past the end when there is none
        at
    }
}

/// Where the lookups of one line stand.
struct Scan<'a> {
    text: &'a [char],
    tick: Next,
    square: Next,
    round: Next,
}

fn owned(text: &[char]) -> String {
    text.iter().collect()
}

impl Scan<'_> {
    fn is(&self, at: usize, c: char) -> bool {
        self.text.get(at) == Some(&c)
    }

    /// A code span opening with `ticks` backticks at `from`: its content and the index after it.
    fn code(&mut self, from: usize, ticks: usize) -> Option<(String, usize)> {
        let start = from.saturating_add(ticks);
        let close = self.tick.at(self.text, start);
        // The closing run must be at least as long
        let closed = (0..ticks).all(|i| self.is(close.saturating_add(i), '`'));
        let content = self.text.get(start..close).filter(|c| !c.is_empty())?;
        closed.then(|| (owned(content), close.saturating_add(ticks)))
    }

    /// `[label](url …)` with the bracket at `open`: label, address and the index after it.
    fn link(&mut self, open: usize) -> Option<(String, String, usize)> {
        // The label ends at the first closing bracket
        let close = self.square.at(self.text, open.saturating_add(1));
        let label = self.text.get(open.saturating_add(1)..close)?;
        if !self.is(close, ']') || !self.is(close.saturating_add(1), '(') {
            return None;
        }
        // The address ends at a space; anything after it up to the bracket is a title
        let start = close.saturating_add(2);
        let end = self.round.at(self.text, start);
        let inside = self.text.get(start..end).filter(|_| self.is(end, ')'))?;
        let url = inside.split(|c| is_space(*c)).next().unwrap_or_default();
        Some((owned(label), owned(url), end.saturating_add(1)))
    }

    /// `![alt](url)` at `from`: the alternative text and the index after it.
    fn image(&mut self, from: usize) -> Option<(String, usize)> {
        // The address is not used: nothing is fetched
        let open = from.saturating_add(1);
        if !self.is(open, '[') {
            return None;
        }
        let close = self.square.at(self.text, open.saturating_add(1));
        // The bracket must be followed by an address
        let alt = self.text.get(open.saturating_add(1)..close)?;
        if !self.is(close, ']') || !self.is(close.saturating_add(1), '(') {
            return None;
        }
        let end = self.round.at(self.text, close.saturating_add(2));
        self.is(end, ')').then(|| (owned(alt), end.saturating_add(1)))
    }
}

/// White space as JavaScript's `\s` has it.
pub(super) fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

fn link_style(style: &mut RunStyle) {
    style.color = Some("#0563c1".to_owned());
    style.underline = true;
}

/// Inline Markdown: strong, emphasis, code spans, links and images (their alternative text).
fn inlines(text: &str, base: &RunStyle) -> Vec<Inline> {
    // One builder over the base style
    let chars: Vec<char> = text.chars().collect();
    let next = |of| Next { of, found: None };
    // Code, images and links
    let mut scan = Scan { text: &chars, tick: next('`'), square: next(']'), round: next(')') };
    let mut out = InlineBuilder::new();
    // Code spans are monospace
    out.push(|s| s.clone_from(base), None);
    // Emphasis markers toggle; the style above the base is rebuilt at each one
    let (mut bold, mut italic) = (false, false);
    let restyle = |out: &mut InlineBuilder, bold: bool, italic: bool| {
        out.pop();
        // An image shows its alternative text
        out.push(
            |s| {
                s.clone_from(base);
                (s.bold, s.italic) = (base.bold || bold, base.italic || italic);
            },
            None,
        );
    };
    // The end of the backtick run being looked at
    let mut run_end = 0;
    // A link is blue and underlined
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        // Markers toggle emphasis
        let mut end = i.saturating_add(1);
        match c {
            '`' => {
                if run_end <= i {
                    run_end = i;
                    while scan.is(run_end, '`') {
                        run_end = run_end.saturating_add(1);
                    }
                }
                // A backtick that closes nothing is dropped
                if let Some((code, after)) = scan.code(i, run_end.saturating_sub(i)) {
                    out.push(|s| s.font = "Courier New".to_owned(), None);
                    out.text(&code);
                    out.pop();
                    end = after;
                }
            }
            // Everything else is plain text
            '!' => match scan.image(i) {
                Some((alt, after)) => {
                    if !alt.is_empty() {
                        out.text(&format!("[{alt}]"));
                    }
                    end = after;
                }
                None => out.text("!"),
            },
            '[' => match scan.link(i).filter(|(label, url, _)| !label.is_empty() && !url.is_empty()) {
                Some((label, url, after)) => {
                    out.push(link_style, Some(&url));
                    out.text(&label);
                    out.pop();
                    end = after;
                }
                None => out.text("["),
            },
            // The collected pieces
            '*' | '_' => {
                // Two of a kind toggle bold, one toggles italic
                if scan.is(end, c) {
                    bold = !bold;
                    end = end.saturating_add(1);
                } else {
                    italic = !italic;
                }
                restyle(&mut out, bold, italic);
            }
            _ => {
                while chars.get(end).is_some_and(|c| !"`![*_".contains(*c)) {
                    end = end.saturating_add(1);
                }
                out.text(&owned(chars.get(i..end).unwrap_or_default()));
            }
        }
        i = end;
    }
    out.take()
}

fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

fn trim_start(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

/// `## Title ##`: the level and the title.
fn heading(line: &str) -> Option<(usize, &str)> {
    // The title loses its closing marks
    let rest = line.trim_start_matches('#');
    let level = line.len().saturating_sub(rest.len());
    // One to six marks, then a space
    if !(1..=6).contains(&level) || !rest.starts_with(is_space) {
        return None;
    }
    let title = trim_start(rest).trim_end_matches('#');
    Some((level, title.trim_end_matches(is_space)))
}

/// Three or more of `-`, `*` or `_`, spaces between allowed.
fn is_rule(line: &str) -> bool {
    // Spaces do not count
    let mut marks = line.chars().filter(|c| !is_space(*c));
    let Some(first) = marks.next().filter(|c| "-*_".contains(*c)) else { return false };
    let mut count = 1_usize;
    // All marks must be the same
    let same = marks.all(|c| {
        count = count.saturating_add(1);
        c == first
    });
    same && count >= 3
}

/// A list item: the indent, the number of an ordered one, and its text.
fn list_item(line: &str) -> Option<(usize, Option<f64>, &str)> {
    // The indent counts in UTF-16 units
    let rest = trim_start(line);
    let indent = js::utf16_len(line.get(..line.len().saturating_sub(rest.len())).unwrap_or_default());
    let digits = rest.len().saturating_sub(rest.trim_start_matches(|c: char| c.is_ascii_digit()).len());
    // Digits with a dot or bracket, or a bullet character
    let (number, tail) = if digits > 0 {
        let tail = rest.get(digits..)?.strip_prefix(['.', ')'])?;
        (Some(js::to_number(rest.get(..digits)?)), tail)
    } else {
        (None, rest.strip_prefix(['-', '*', '+'])?)
    };
    // The marker must be followed by a space
    tail.starts_with(is_space).then(|| (indent, number, trim_start(tail)))
}

fn is_ordered(line: &str) -> bool {
    let rest = trim_start(line);
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    after.len() < rest.len() && after.starts_with(['.', ')'])
}

/// A line of a pipe table.
fn is_row(line: &str) -> bool {
    let inner = trim(line);
    inner.len() >= 2 && inner.starts_with('|') && inner.ends_with('|')
}

/// The dashes under a table's header.
fn is_separator(line: &str) -> bool {
    let rest = trim_start(line);
    let rest = trim_start(rest.strip_prefix('|').unwrap_or(rest));
    rest.strip_prefix(':').unwrap_or(rest).starts_with("---")
}

fn border(color: &str, width: f64) -> Option<BorderLine> {
    Some(BorderLine { color: color.to_owned(), width, style: None })
}

/// A bordered table whose first row is a bold header.
fn table_of(rows: &[Vec<String>]) -> Block {
    // The widest row decides the columns
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).clamp(1, MAX_COLUMNS);
    let cell = |text: &str, bold: bool| {
        let style = RunStyle { bold, ..RunStyle::default() };
        let blocks = vec![para(inlines(text, &style), ParaProps { after: 0.0, ..ParaProps::default() })];
        TableCell { span: 1, blocks, borders: true, ..TableCell::default() }
    };
    // Short rows are filled with empty cells
    let row = |(at, cells): (usize, &Vec<String>)| {
        let cells = (0..columns).map(|c| cell(cells.get(c).map_or("", String::as_str), at == 0)).collect();
        TableRow { cells, header: at == 0, ..TableRow::default() }
    };
    let grid = vec![468.0 / columns as f64; columns];
    Block::Table(Table { grid, rows: rows.iter().enumerate().map(row).collect(), borders: true, ..Table::default() })
}

/// What has been read so far.
#[derive(Default)]
struct Markdown {
    blocks: Vec<Block>,
    pending: Vec<String>,
    /// The number of the last ordered item.
    ordered: f64,
}

impl Markdown {
    /// Ends the paragraph being collected.
    fn flush(&mut self) {
        // Joined lines become one paragraph
        if !self.pending.is_empty() {
            let text = self.pending.join(" ");
            let props = ParaProps { after: 8.0, ..ParaProps::default() };
            self.blocks.push(para(inlines(&text, &RunStyle::default()), props));
            self.pending.clear();
        }
    }

    fn styled(&mut self, text: &str, style: &RunStyle, props: ParaProps) {
        self.blocks.push(para(inlines(text, style), props));
    }

    /// Headings, rules, list items and quotes: the lines that are a block of their own.
    fn line_block(&mut self, line: &str, previous: Option<&str>) -> bool {
        // Headings keep with the text after them
        if let Some((level, title)) = heading(line) {
            self.flush();
            let size = HEADING_SIZES.get(level.saturating_sub(1)).copied().unwrap_or(11.0);
            let style = RunStyle { bold: true, size, ..RunStyle::default() };
            let heading = u32::try_from(level).ok();
            let props = ParaProps { heading, before: 12.0, after: 6.0, keep_next: true, ..ParaProps::default() };
            // A rule is an empty paragraph with a border
            self.styled(title, &style, props);
        } else if is_rule(line) {
            self.flush();
            let borders = Some(ParaBorders { bottom: border("#999999", 0.75), ..ParaBorders::default() });
            let empty = Inline::Text { text: String::new(), style: Arc::default(), link: None };
            self.blocks.push(para(vec![empty], ParaProps { borders, ..ParaProps::default() }));
        } else if let Some((indent, number, text)) = list_item(line) {
            // Bullets and numbers with hanging indents, nested by leading spaces
            self.flush();
            if let Some(number) = number {
                // An ordered list continues from the line above
                let follows = self.ordered != 0.0 && previous.is_some_and(is_ordered);
                self.ordered = if follows { self.ordered + 1.0 } else { number };
            }
            let label = number.map_or_else(|| "•".to_owned(), |_| format!("{}.", js::number_to_string(self.ordered)));
            let left = 36.0 + (indent / 2) as f64 * 18.0;
            let props = ParaProps { left, first_line: -18.0, label: Some(label), after: 2.0, ..ParaProps::default() };
            self.styled(text, &RunStyle::default(), props);
        } else if let Some(quoted) = trim_start(line).strip_prefix('>') {
            // Quotes are italic with a left rule
            self.flush();
            // Quotes are set apart
            let quoted = quoted.strip_prefix(is_space).unwrap_or(quoted);
            let style = RunStyle { italic: true, color: Some("#555555".to_owned()), ..RunStyle::default() };
            let borders = Some(ParaBorders { left: border("#cccccc", 2.0), ..ParaBorders::default() });
            self.styled(quoted, &style, ParaProps { left: 18.0, borders, ..ParaProps::default() });
        } else {
            return false;
        }
        true
    }
}

/// Reads a `.md` file.
#[must_use]
pub fn read_markdown(bytes: &[u8]) -> WordModel {
    // Line ends are normalised
    let text = decode_text(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut state = Markdown::default();
    let mut i = 0;
    // Fences come first: nothing inside is read as Markdown
    while let Some(&line) = lines.get(i) {
        let started = trim_start(line);
        let separated = lines.get(i.saturating_add(1)).is_some_and(|l| is_separator(l));
        if started.starts_with("```") || started.starts_with("~~~") {
            // A fenced block is copied as it is, in a monospace font
            state.flush();
            // Blank lines end paragraphs
            let fence = started.get(..3).unwrap_or_default();
            let style = Arc::new(RunStyle { font: "Courier New".to_owned(), size: 10.0, ..RunStyle::default() });
            i = i.saturating_add(1);
            while let Some(code) = lines.get(i).filter(|l| !trim(l).starts_with(fence)) {
                let text = Inline::Text { text: (*code).to_owned(), style: style.clone(), link: None };
                let props = ParaProps { shade: Some("#f3f3f3".to_owned()), after: 0.0, ..ParaProps::default() };
                state.blocks.push(para(vec![text], props));
                i = i.saturating_add(1);
            }
        } else if state.line_block(line, i.checked_sub(1).and_then(|p| lines.get(p).copied())) {
        } else if is_row(line) && separated {
            // A pipe table: header row, separator, body rows
            state.flush();
            let mut rows = Vec::new();
            // Other lines join the current one
            while let Some(row) = lines.get(i).filter(|l| is_row(l)) {
                if !is_separator(row) {
                    let inner = trim(row);
                    let inner = inner.strip_prefix('|').unwrap_or(inner);
                    let inner = inner.strip_suffix('|').unwrap_or(inner);
                    rows.push(inner.split('|').take(MAX_COLUMNS).map(|c| trim(c).to_owned()).collect());
                }
                i = i.saturating_add(1);
            }
            state.blocks.push(table_of(&rows));
            continue;
        } else if trim(line).is_empty() {
            state.flush();
        } else {
            // The last paragraph
            state.pending.push(trim(line).to_owned());
        }
        i = i.saturating_add(1);
    }
    state.flush();
    let fonts = vec!["Calibri".to_owned(), "Courier New".to_owned()];
    WordModel { blocks: state.blocks, fonts, source_format: "md".to_owned(), ..WordModel::default() }
}
