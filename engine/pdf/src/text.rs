//! Glyph placements: where the interpreter put each character. Grouping them into text runs joins with the text step.
// Ported: $SRC packages/engine-ts/src/pdf/text.ts (PlacedGlyph, TextCollector)

use std::sync::Arc;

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
