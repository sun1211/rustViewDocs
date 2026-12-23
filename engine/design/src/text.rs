//! Text nodes: one style per node, laid out inside the node's stored box (wrapping at spaces, alignment, line height,
//! letter spacing, case), drawn as glyph outlines from the engine's font pack, plus the lines as text runs.
// Ported: $SRC packages/engine-ts/src/design/text.ts
// Engine: $FIGCRAFT text::layout, render::draw_content

use std::sync::Arc;

use vd_contracts::{RectPt, TextRun};
use vd_doc_rules::find::is_js_space;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::fonts::truetype::Font;
use vd_engine_pdf::font::outline_to_path;
use vd_engine_pdf::geometry::{Matrix, PdfPath};

use crate::model::{AlignH, AlignV, DText};
use crate::shapes::{high, rect};

/// Most characters laid out in one node.
pub const MAX_CHARS: usize = 20_000;

/// A laid-out character: x from the line's left edge and its advance.
#[derive(Clone, Copy)]
pub(crate) struct Placed {
    ch: char,
    x: f64,
    adv: f64,
}

/// A laid-out line: characters, width, baseline and line box (node space).
pub(crate) struct Line {
    chars: Vec<Placed>,
    width: f64,
    baseline: f64,
    top: f64,
    height: f64,
}

/// Whether `\b` of JavaScript counts a character as part of a word: ASCII only.
fn ascii_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Upper-cases every letter that starts a word as `/\b\p{L}/gu` finds them.
fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut before = None;
    for c in s.chars() {
        // Numerals, circled letters and the iota subscript change case but are not letters
        let letter = c.is_alphabetic() && !matches!(u32::from(c), 0x345 | 0x2160..=0x217f | 0x24b6..=0x24e9);
        if letter && ascii_word(before) != ascii_word(Some(c)) {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        before = Some(c);
    }
    // The boundary is judged on the original characters
    out
}

/// The text with the case transform applied.
fn cased(s: &str, mode: &str) -> String {
    // Any other mode keeps the text as written
    match mode {
        "upper" => s.to_uppercase(),
        "lower" => s.to_lowercase(),
        "title" => title_case(s),
        _ => s.to_owned(),
    }
}

/// Bold and italic as the style's name says them.
fn slant(t: &DText) -> (bool, bool) {
    let name = t.weight_name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    (has(&["semibold", "bold", "black", "heavy"]), has(&["italic", "oblique"]))
}

/// The glyph a character resolves to: the face or its substitute, then a symbol face, and the synthetic slant.
fn glyph(fonts: &FontDb, t: &DText, c: char) -> Option<(Arc<Font>, u16, f64)> {
    let (bold, italic) = slant(t);
    let cp = u32::from(c);
    // No face at all only happens without fonts
    let face = fonts.resolve(&t.family, bold, italic)?;
    let shear = if face.synthetic_italic { 0.2 } else { 0.0 };
    // A character the face lacks is looked for in another
    let gid = face.font.glyph_id(cp);
    if gid != 0 {
        return Some((face.font, gid, shear));
    }
    Some(match fonts.glyph_fallback(cp, &face.font, bold, italic) {
        Some(found) => (found.font, found.glyph, shear),
        None => (face.font, 0, shear),
    })
}

/// Ascent, descent and natural line height of the face at the node's size.
fn metrics(fonts: &FontDb, t: &DText) -> (f64, f64, f64) {
    // The face decides the line box
    let (bold, italic) = slant(t);
    let Some(face) = fonts.resolve(&t.family, bold, italic) else {
        return (t.size * 0.8, t.size * 0.2, t.size * 1.2);
    };
    // Font units to points; without fonts the usual proportions stand in
    let upem = f64::from(face.font.units_per_em);
    let up = f64::from(face.font.ascender);
    let down = f64::from(face.font.descender).abs();
    let gap = f64::from(face.font.line_gap).max(0.0);
    ((up / upem) * t.size, (down / upem) * t.size, ((up + down + gap) / upem) * t.size)
}

/// Moves what follows the last space onto a new line; without a space the line breaks right here.
fn wrap_line(lines: &mut Vec<Vec<Placed>>, last_space: Option<usize>) -> f64 {
    // Without a space nothing moves and the next line starts empty
    let mut rest = Vec::new();
    if let Some((cur, at)) = lines.last_mut().zip(last_space) {
        rest = cur.split_off(at.saturating_add(1).min(cur.len()));
    }
    // The moved characters start again at the left edge
    let mut x = 0.0;
    for c in &mut rest {
        c.x = x;
        x += c.adv;
    }
    lines.push(rest);
    x
}

/// Lays out a text node's characters in a box `w` wide and `h` tall.
pub(crate) fn layout_text(fonts: &FontDb, t: &DText, w: f64, h: f64) -> Vec<Line> {
    // 1. Metrics of the face, scaled to the size
    let (asc, desc, natural) = metrics(fonts, t);
    let mut lh = match t.line_height.unit.as_str() {
        "percent" => (t.size * t.line_height.value) / 100.0,
        "pixels" => t.line_height.value,
        _ => natural,
    };
    // The reference rounds a line height of a pixel or more to whole pixels
    if lh <= 0.0 || lh.is_nan() {
        lh = natural;
    }
    if lh >= 1.0 {
        lh = (lh + 0.5).floor();
    }
    // Letter spacing in percent is of the size
    let value = t.letter_spacing.value;
    let spacing = if t.letter_spacing.unit == "percent" { (t.size * value) / 100.0 } else { value };
    let wraps = t.auto_resize != "widthAndHeight" && t.auto_resize != "width" && w > 0.0;
    // 2. Characters with advances, broken at newlines and (when wrapping) at the last space that fits
    let mut lines: Vec<Vec<Placed>> = vec![Vec::new()];
    let (mut x, mut last_space) = (0.0, None);
    for ch in cased(&t.characters, &t.text_case).chars().take(MAX_CHARS) {
        if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
            lines.push(Vec::new());
            (x, last_space) = (0.0, None);
            continue;
        }
        let em = glyph(fonts, t, ch).map(|(f, gid, _)| f64::from(f.advance(gid)) / f64::from(f.units_per_em));
        let adv = em.map_or(t.size * 0.5, |em| em * t.size) + spacing;
        let filled = lines.last().is_some_and(|l| !l.is_empty());
        if wraps && filled && ch != ' ' && x + adv > w + 1e-6 {
            x = wrap_line(&mut lines, last_space);
            last_space = None;
        }
        if let Some(cur) = lines.last_mut() {
            cur.push(Placed { ch, x, adv });
            x += adv;
            if ch == ' ' {
                last_space = Some(cur.len().saturating_sub(1));
            }
        }
    }
    // 3. Line boxes: the baseline at the middle of the leading, aligned vertically within the box
    let total = lines.len() as f64 * lh;
    let top0 = match t.align_v {
        AlignV::Center => high(0.0, (h - total) / 2.0),
        AlignV::Bottom => high(0.0, h - total),
        AlignV::Top => 0.0,
    };
    let boxed = |(i, chars): (usize, Vec<Placed>)| {
        // Trailing spaces do not count towards the line's width
        let shown = chars.iter().rposition(|c| c.ch != ' ').and_then(|i| chars.get(i));
        let width = shown.map_or(0.0, |c| c.x + c.adv - spacing);
        let top = top0 + i as f64 * lh;
        Line { width, baseline: top + (lh - (asc + desc)) / 2.0 + asc, top, height: lh, chars }
    };
    lines.into_iter().enumerate().map(boxed).collect()
}

/// The x offset of a line for the node's horizontal alignment.
fn align_x(t: &DText, line: &Line, w: f64) -> f64 {
    // Justified text is drawn from the left
    match t.align_h {
        AlignH::Center => (w - line.width) / 2.0,
        AlignH::Right => w - line.width,
        AlignH::Left | AlignH::Justified => 0.0,
    }
}

/// The outline of every glyph of a text node (and its decoration lines) in node space, as one path.
pub(crate) fn text_outline(fonts: &FontDb, t: &DText, lines: &[Line], w: f64) -> PdfPath {
    let mut out = PdfPath::default();
    for line in lines {
        let dx = align_x(t, line, w);
        for c in &line.chars {
            // Glyph outline in em units (y up) → size → position on the baseline
            let Some((font, gid, shear)) = glyph(fonts, t, c.ch).filter(|g| g.1 != 0) else { continue };
            if let Some(p) = font.outline(gid).and_then(|o| outline_to_path(&o, font.units_per_em, shear)) {
                out.append(&p.transform(&[t.size, 0.0, 0.0, -t.size, dx + c.x, line.baseline]));
            }
        }
        // Underline and strike-through as thin rectangles across the line
        if t.decoration != "none" && line.width > 0.0 {
            let th = high(1.0, t.size * 0.07);
            let under = t.decoration == "underline";
            let y = if under { line.baseline + t.size * 0.12 } else { line.baseline - t.size * 0.3 };
            rect(&mut out, dx, y, dx + line.width, y + th);
        }
    }
    // The whole node is one path
    out
}

/// The lines as text runs in page points under `m` (only for placements without rotation or mirroring).
pub(crate) fn text_runs(t: &DText, lines: &[Line], w: f64, m: &Matrix) -> Vec<TextRun> {
    let [a, b, c, d, e, f] = *m;
    // Turned or mirrored text has no runs
    if b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
        return Vec::new();
    }
    // Empty and blank lines are not runs
    let mut out = Vec::new();
    for line in lines {
        if line.chars.is_empty() || line.width <= 0.0 {
            continue;
        }
        let dx = align_x(t, line, w);
        let whole: String = line.chars.iter().map(|c| c.ch).collect();
        let text = whole.trim_end_matches(is_js_space).to_owned();
        // Edges: the left edge of each character, then the right edge of the last; one edge per UTF-16 unit
        let mut edges = Vec::new();
        for c in line.chars.iter().take(text.chars().count()) {
            let edge = (dx + c.x) * a + e;
            edges.extend(std::iter::repeat_n(edge, c.ch.len_utf16()));
        }
        let end = (dx + line.width) * a + e;
        edges.push(end);
        let x0 = edges.first().copied().unwrap_or(end);
        let rect = RectPt { x: x0, y: line.top * d + f, w: end - x0, h: line.height * d };
        out.push(TextRun { rect, turn: None, text, edges_pt: edges });
    }
    out
}
