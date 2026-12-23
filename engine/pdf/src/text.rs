//! Glyph placements: where the interpreter put each character. Grouping them into text runs joins with the text step.
// Ported: $SRC packages/engine-ts/src/pdf/text.ts (PlacedGlyph, TextCollector)

use std::sync::Arc;

use vd_contracts::TextRun;

/// One glyph as placed on the page, in page space (points, y down).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedGlyph {
    /// Unicode text of the glyph (empty when unknown: the glyph still advances the line).
    pub unicode: Arc<str>,
    /// Origin (left end of the baseline).
    pub x: f64,
    pub y: f64,
    /// Advance along the writing direction, without character or word spacing.
    pub dx: f64,
    pub dy: f64,
    /// Unit vector pointing from the baseline to the top of the glyphs.
    pub ux: f64,
    pub uy: f64,
    /// Em size in page units.
    pub size: f64,
    /// Ascent and descent as fractions of the em (descent is negative).
    pub ascent: f64,
    pub descent: f64,
}

/// Glyphs one page may record (a hostile page could show a billion).
pub const MAX_PLACED_GLYPHS: usize = 1_500_000;

/// Text one page's runs may hold, in UTF-16 units (one glyph may stand for hundreds of characters). A limit v1.0 lacks.
pub const MAX_PAGE_TEXT_UNITS: usize = 2 * MAX_PLACED_GLYPHS;

/// Builds text runs from placed glyphs: glyphs on one baseline merge, spaces are added across visible gaps.
#[must_use]
pub fn build_runs(glyphs: &[PlacedGlyph]) -> Vec<TextRun> {
    todo!()
}

/// The plain text of a page's runs: runs on one baseline are joined by a space, others by a line feed.
#[must_use]
pub fn page_text(runs: &[TextRun]) -> String {
    todo!()
}
