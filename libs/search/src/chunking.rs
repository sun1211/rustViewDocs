//! Engine output to passages (`$SRC` `features/search/chunking.ts`). Sizes are in UTF-16 units.

use vd_contracts::{ChunkPart, TextRun};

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
    todo!()
}

/// Joins the text runs of one page into lines.
#[must_use]
pub fn assemble_page_lines(runs: &[TextRun]) -> Vec<String> {
    todo!()
}

/// Packs lines into passages of at most `max_chars`.
#[must_use]
pub fn pack_text<S: AsRef<str>>(lines: &[S], max_chars: usize) -> Vec<String> {
    todo!()
}

/// Passages of one slide: title and body, then notes, then each comment.
#[must_use]
pub fn slide_chunks(content: &SlideContent) -> Vec<SlideChunk> {
    todo!()
}

/// Packs one row's cells into passages of at most `max_chars`.
#[must_use]
pub fn row_chunks(cells: &[RowCell], max_chars: usize) -> Vec<RowChunk> {
    todo!()
}

/// The column whose text contains the offset `at` of a row passage.
#[must_use]
pub fn cell_at_offset(chunk: &RowChunk, at: u32) -> u32 {
    todo!()
}
