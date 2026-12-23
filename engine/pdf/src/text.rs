//! Text layer of a page: where the interpreter put each character, grouped into runs (one per line piece) with
//! per-character edges for selection, copy and find. Rotated text keeps its own frame (`turn`).
// Ported: $SRC packages/engine-ts/src/pdf/text.ts
// Engine: $PDFCRAFT render/text.rs (PageText, TextGlyph; line grouping by baseline, word gaps from advances)

use std::sync::Arc;

use vd_contracts::{RectPt, TextRun, TextTurn};
use vd_doc_rules::find::is_js_space;
use vd_engine_base::js;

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

/// Run under construction: its baseline frame and the characters with their edges along it.
struct Line {
    x0: f64,
    y0: f64,
    /// Unit direction along the baseline, and the unit up vector.
    dx: f64,
    dy: f64,
    ux: f64,
    uy: f64,
    size: f64,
    ascent: f64,
    descent: f64,
    text: String,
    /// Edge positions along the baseline, one per character boundary (starts with 0).
    edges: Vec<f64>,
    /// Length so far.
    end: f64,
}

impl Line {
    /// An empty line in the frame of its first glyph.
    fn new(g: &PlacedGlyph, dx: f64, dy: f64) -> Self {
        let PlacedGlyph { x: x0, y: y0, ux, uy, size, ascent, descent, .. } = *g;
        Self { x0, y0, dx, dy, ux, uy, size, ascent, descent, text: String::new(), edges: vec![0.0], end: 0.0 }
    }

    /// Appends a glyph's characters; a visible gap before it becomes a space. `room` is what the page may still hold.
    fn append(&mut self, chars: &str, along: f64, gap: f64, advance: f64, room: &mut usize) {
        // A gap wider than about a fifth of an em between two non-blank characters is a word space
        let spaced = gap > 0.2 * self.size
            && self.text.chars().next_back().is_some_and(|c| !is_js_space(c))
            && chars.chars().next().is_some_and(|c| !is_js_space(c));
        if spaced && *room > 0 {
            *room = room.saturating_sub(1);
            let start = self.end;
            self.text.push(' ');
            self.edges.push(start + gap);
            self.end = start + gap;
        }
        // The glyph spans [along, along + advance]; its characters share that span evenly
        let from = self.end.max(along);
        let to = from.max(along + advance);
        let n = chars.encode_utf16().count();
        // A glyph without text, or past the text cap, only moves the end
        if n == 0 || n > *room {
            self.end = self.end.max(to);
            return;
        }
        *room = room.saturating_sub(n);
        // A gap before the glyph is absorbed by the previous edge so edges stay contiguous and ascending
        if from > self.end
            && let Some(last) = self.edges.last_mut()
        {
            *last = from;
        }
        let span = to - from;
        self.edges.extend((1..=n).map(|k| from + (span * k as f64) / n as f64));
        self.text.push_str(chars);
        self.end = to;
    }

    /// The finished line as a text run (upright, or turned about its centre).
    fn into_run(self) -> TextRun {
        let h = (self.ascent - self.descent) * self.size;
        // Angle of the baseline in page space (y down: positive = clockwise on screen)
        let deg = (js::atan2(self.dy, self.dx) * 180.0) / std::f64::consts::PI;
        let upright = deg.abs() < 0.5 && self.uy < 0.0;
        if upright {
            // Baseline left to right, glyph tops above it: the box is in page coordinates directly
            let rect = RectPt { x: self.x0, y: self.y0 - self.ascent * self.size, w: self.end, h };
            let edges_pt = self.edges.iter().map(|e| self.x0 + e).collect();
            return TextRun { rect, text: self.text, edges_pt, turn: None };
        }
        // Turned: described in its own unturned frame centred at the box centre, plus how it is turned
        let mid = ((self.ascent + self.descent) / 2.0) * self.size;
        let cx = self.x0 + self.dx * (self.end / 2.0) + self.ux * mid;
        let cy = self.y0 + self.dy * (self.end / 2.0) + self.uy * mid;
        let left = cx - self.end / 2.0;
        let rect = RectPt { x: left, y: cy - h / 2.0, w: self.end, h };
        let edges_pt = self.edges.iter().map(|e| left + e).collect();
        TextRun { rect, text: self.text, edges_pt, turn: Some(TextTurn { deg, cx, cy }) }
    }
}

/// Builds text runs from placed glyphs: glyphs on one baseline merge, spaces are added across visible gaps.
#[must_use]
pub fn build_runs(glyphs: &[PlacedGlyph]) -> Vec<TextRun> {
    let mut lines = Vec::new();
    let mut current: Option<Line> = None;
    let mut room = MAX_PAGE_TEXT_UNITS;
    // Glyphs in content order, each appended to the current line when it continues it
    for g in glyphs {
        let length = js::hypot(g.dx, g.dy);
        let moves = length > 1e-9;
        // A zero-advance glyph (a combining mark) keeps the direction of the line it joins
        let (ux, uy) =
            if moves { (g.dx / length, g.dy / length) } else { current.as_ref().map_or((1.0, 0.0), |l| (l.dx, l.dy)) };
        if let Some(line) = current.as_mut() {
            // Offsets of this origin from the line: along the baseline and across it
            let (ox, oy) = (g.x - line.x0, g.y - line.y0);
            let along = ox * line.dx + oy * line.dy;
            let across = -ox * line.dy + oy * line.dx;
            let same_direction = ux * line.dx + uy * line.dy > 0.9986;
            let gap = along - line.end;
            // Same direction, same baseline (within a third of the em), and not a long jump either way
            let near = across.abs() < 0.35 * line.size && gap > -0.6 * line.size && gap < 3.0 * line.size;
            if (same_direction || !moves) && near {
                line.append(&g.unicode, along, gap, length, &mut room);
                continue;
            }
        }
        // Otherwise a new line starts at this glyph
        let mut line = Line::new(g, ux, uy);
        line.append(&g.unicode, 0.0, 0.0, length, &mut room);
        lines.extend(current.replace(line));
    }
    lines.extend(current);
    // A line of only blanks adds nothing to select
    lines.into_iter().filter(|l| !l.text.chars().all(is_js_space)).map(Line::into_run).collect()
}

/// The plain text of a page's runs: runs on one baseline are joined by a space, others by a line feed.
#[must_use]
pub fn page_text(runs: &[TextRun]) -> String {
    // Nothing precedes the first run
    let mut out = String::new();
    let mut previous: Option<&TextRun> = None;
    // Runs are in content order; one right of the previous on the same baseline continues its line
    for r in runs {
        if let Some(p) = previous {
            let level = (r.rect.y + r.rect.h - (p.rect.y + p.rect.h)).abs() < 0.5 * p.rect.h;
            let same_line = r.turn.is_none() && p.turn.is_none() && level && r.rect.x >= p.rect.x + p.rect.w - 1.0;
            out.push(if same_line { ' ' } else { '\n' });
        }
        out.push_str(&r.text);
        previous = Some(r);
    }
    out
}
