//! Engine output to passages (`$SRC` `features/search/chunking.ts`). Sizes are in UTF-16 units.

use vd_contracts::{ChunkPart, TextRun};

use vd_doc_rules::find::is_js_space;

/// Length in UTF-16 units.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// True when the UTF-16 unit is JavaScript white space.
fn is_space_unit(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(is_js_space)
}

/// Trims white space off both ends of a UTF-16 slice.
fn trim_units(mut text: &[u16]) -> &[u16] {
    // Only the two ends are looked at; the text between them is never decoded
    while let Some((_, rest)) = text.split_first().filter(|(u, _)| is_space_unit(**u)) {
        text = rest;
    }
    // Then the same from the end; an all-space slice comes out empty
    while let Some((_, rest)) = text.split_last().filter(|(u, _)| is_space_unit(**u)) {
        text = rest;
    }
    text
}

/// Cuts a long string into pieces of at most `max_chars`, preferably at a space, never inside a surrogate pair.
fn split_long(text: &str, max_chars: usize) -> Vec<String> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.len() <= max_chars {
        return vec![text.to_owned()];
    }
    let mut pieces = Vec::new();
    let mut rest: &[u16] = &wide;
    while rest.len() > max_chars {
        // Prefer the last space in the second half of the window, so pieces are not tiny
        let space = rest.iter().take(max_chars.saturating_add(1)).rposition(|&u| u == 0x20);
        let mut cut = space.filter(|&at| at >= max_chars.div_ceil(2)).unwrap_or(max_chars);
        // Do not split a surrogate pair: back up one unit if the cut falls between its halves
        if cut.checked_sub(1).and_then(|p| rest.get(p)).is_some_and(|u| (0xD800..=0xDBFF).contains(u)) {
            cut -= 1;
        }
        // Why: a window of 0 or 1 cannot hold a pair; `$SRC` loops for ever there, so take the pair whole
        if cut == 0 {
            cut = rest.len().min(2);
        }
        let (piece, tail) = rest.split_at(cut);
        pieces.push(String::from_utf16_lossy(trim_units(piece)));
        rest = trim_units(tail);
    }
    if !rest.is_empty() {
        pieces.push(String::from_utf16_lossy(rest));
    }
    pieces.retain(|p| !p.is_empty());
    pieces
}

/// Target size of a passage.
pub const MAX_CHUNK_CHARS: usize = 600;
/// Separator between the cells of a row passage.
pub const CELL_SEPARATOR: &str = " | ";

/// What the engine knows about one slide, reduced to text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlideContent {
    pub title: Option<String>,
    pub lines: Vec<String>,
    pub notes: Option<String>,
    pub comments: Vec<String>,
}

/// A passage of a slide and which part it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideChunk {
    pub text: String,
    pub part: ChunkPart,
}

/// One cell of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowCell {
    pub col: u32,
    pub text: String,
}

/// Where a cell starts inside a row passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStart {
    pub col: u32,
    pub start: u32,
}

/// A row passage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowChunk {
    pub text: String,
    pub col: u32,
    pub cells: Vec<CellStart>,
}

/// Replaces control characters and runs of white space with one space and trims.
#[must_use]
pub fn clean_text(text: &str) -> String {
    // Control characters (tabs, nulls from a damaged file) count as spaces in the collapse
    let words: Vec<&str> = text.split(|c: char| c.is_control() || is_js_space(c)).filter(|w| !w.is_empty()).collect();
    words.join(" ")
}

/// Joins the text runs of one page into lines.
#[must_use]
pub fn assemble_page_lines(runs: &[TextRun]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let (mut line_center, mut line_height, mut prev_right) = (0.0f64, 0.0f64, 0.0f64);
    let flush = |line: &str, lines: &mut Vec<String>| {
        let done = clean_text(line);
        if !done.is_empty() {
            lines.push(done);
        }
    };
    for run in runs {
        let h = if run.rect.h > 0.0 { run.rect.h } else { 10.0 };
        let center = run.rect.y + h / 2.0;
        // The same line: same vertical centre (within 60 % of the height) and not jumping back to the left
        let same_line = !line.is_empty()
            && run.turn.is_none()
            && (center - line_center).abs() <= 0.6 * h.max(line_height)
            && run.rect.x >= prev_right - h;
        if same_line {
            // Runs usually carry their own spaces; otherwise a gap above 15 % of the height is a word break
            let gap = run.rect.x - prev_right;
            let joined = line.ends_with(is_js_space) || run.text.starts_with(is_js_space) || gap <= 0.15 * h;
            if !joined {
                line.push(' ');
            }
            line.push_str(&run.text);
        } else {
            // A new line: flush the old one (turned text is always a line of its own)
            flush(&line, &mut lines);
            line.clone_from(&run.text);
            line_center = center;
            line_height = h;
        }
        // The right edge of this run is where the next run of the same line should start
        prev_right = run.rect.x + run.rect.w;
    }
    flush(&line, &mut lines);
    lines
}

/// Packs lines into passages of at most `max_chars`.
#[must_use]
pub fn pack_text<S: AsRef<str>>(lines: &[S], max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    // Its length in UTF-16 units, kept so the passage is not recounted for every piece
    let mut length = 0usize;
    for raw in lines {
        let line = clean_text(raw.as_ref());
        // Blank lines would only add stray spaces to a passage
        if line.is_empty() {
            continue;
        }
        // A line longer than a passage is cut first, then its pieces are packed like any other line
        for piece in split_long(&line, max_chars) {
            let size = units(&piece);
            // Pieces join with a space while they fit; a full passage is emitted and the next one starts
            if current.is_empty() {
                (current, length) = (piece, size);
            } else if length + 1 + size <= max_chars {
                current.push(' ');
                current.push_str(&piece);
                length += 1 + size;
            } else {
                out.push(std::mem::replace(&mut current, piece));
                length = size;
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Passages of one slide: title and body, then notes, then each comment.
#[must_use]
pub fn slide_chunks(content: &SlideContent) -> Vec<SlideChunk> {
    let title = content.title.as_deref().map(clean_text);
    // Most slides also show the title as text: a first line equal to it is dropped instead of counted twice
    let repeats = title
        .as_ref()
        .zip(content.lines.first())
        .is_some_and(|(title, first)| clean_text(first).to_lowercase() == title.to_lowercase());
    let lines = content.lines.iter().skip(usize::from(repeats)).cloned();
    // The title leads the body so a title word and a body word can be found in the same passage
    let body: Vec<String> = title.filter(|t| !t.is_empty()).into_iter().chain(lines).collect();
    let part = |part: ChunkPart| move |text: String| SlideChunk { text, part };
    let mut out: Vec<SlideChunk> = pack_text(&body, MAX_CHUNK_CHARS).into_iter().map(part(ChunkPart::Body)).collect();
    // Notes are separate passages, so a hit there is labelled as not being on the slide itself
    let notes: Vec<&str> = content.notes.as_deref().unwrap_or_default().split('\n').collect();
    out.extend(pack_text(&notes, MAX_CHUNK_CHARS).into_iter().map(part(ChunkPart::Notes)));
    // Each comment is its own passage (author names are not indexed)
    for comment in &content.comments {
        out.extend(pack_text(&[comment], MAX_CHUNK_CHARS).into_iter().map(part(ChunkPart::Comment)));
    }
    out
}

/// Packs one row's cells into passages of at most `max_chars`.
#[must_use]
pub fn row_chunks(cells: &[RowCell], max_chars: usize) -> Vec<RowChunk> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut length = 0usize;
    let mut starts: Vec<CellStart> = Vec::new();
    // A passage is emitted with the column of its first cell
    let flush = |text: &mut String, starts: &mut Vec<CellStart>, out: &mut Vec<RowChunk>| {
        if let Some(col) = starts.first().map(|s| s.col) {
            out.push(RowChunk { text: std::mem::take(text), col, cells: std::mem::take(starts) });
        }
    };
    // Cells left to right, so offsets ascend
    let mut ordered: Vec<&RowCell> = cells.iter().collect();
    ordered.sort_by_key(|c| c.col);
    for cell in ordered {
        // A very long cell is split into several passages of its own
        for piece in split_long(&clean_text(&cell.text), max_chars).into_iter().filter(|p| !p.is_empty()) {
            let size = units(&piece);
            if !text.is_empty() && length + CELL_SEPARATOR.len() + size > max_chars {
                flush(&mut text, &mut starts, &mut out);
            }
            // The separator goes between cells only
            let start = if text.is_empty() { 0 } else { length + CELL_SEPARATOR.len() };
            if !text.is_empty() {
                text.push_str(CELL_SEPARATOR);
            }
            text.push_str(&piece);
            length = start + size;
            starts.push(CellStart { col: cell.col, start: u32::try_from(start).unwrap_or(u32::MAX) });
        }
    }
    flush(&mut text, &mut starts, &mut out);
    out
}

/// The column whose text contains the offset `at` of a row passage.
#[must_use]
pub fn cell_at_offset(chunk: &RowChunk, at: u32) -> u32 {
    // Cells ascend by start, so the last one starting at or before the offset holds it
    chunk.cells.iter().rfind(|c| c.start <= at).map_or(chunk.col, |c| c.col)
}
