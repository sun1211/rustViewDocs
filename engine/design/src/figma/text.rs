//! Figma text: the style for the design engine's own layout, and the layout a recent editor stores with every text
//! node (one outline per glyph with its place, the baselines, decorations and the offset of every character).
// Ported: $SRC packages/engine-ts/src/design/figma/text.ts
// Engine: $FIGCRAFT format (fig/map/text: text_style, saved_line_starts)

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use vd_doc_rules::find::is_js_space;
use vd_engine_pdf::geometry::{MAX_PATH_VERBS, PdfPath};

use super::kiwi::Value;
use super::paints::{PaintEnv, paints_of};
use super::values::{View, is_rec, list, num, short_lower, size_of, str_of};
use crate::model::{AlignH, AlignV, DStoredLine, DStoredPart, DStoredText, DText, Measure, id_key};

/// Most glyphs and lines read from one text node, and characters laid out by the engine itself.
const MAX_GLYPHS: usize = 50_000;
const MAX_LINES: usize = 5_000;
const MAX_CHARACTERS: usize = 100_000;
/// Most UTF-16 units all the stored lines of one node may hold.
// Why: each of 5,000 baselines may name the whole text; real baselines share it out
pub(crate) const MAX_LINE_UNITS: usize = 1_000_000;
/// Most UTF-16 units the lines of one text node are looked through for.
pub(crate) const MAX_LINE_SCAN: usize = 4_000_000;

/// The first `max` UTF-16 units of a string; half of a pair cut off becomes U+FFFD.
fn head(s: &str, max: usize) -> String {
    // Counted in UTF-16 units without converting the whole string
    let mut units = 0usize;
    for (at, c) in s.char_indices() {
        units = units.saturating_add(c.len_utf16());
        if units > max {
            let mut out = s.get(..at).unwrap_or_default().to_owned();
            // The first half of a pair was still inside the limit
            if units.saturating_sub(max) < c.len_utf16() {
                out.push('\u{fffd}');
            }
            return out;
        }
    }
    s.to_owned()
}

/// Line height: Figma writes PIXELS, PERCENT (of the font's own, 100 is automatic) and RAW (a multiple of the size).
fn line_height(v: Option<&Value>) -> Measure {
    // Absent is automatic
    let measure = |unit: &str, value| Measure { unit: unit.to_owned(), value };
    let Some(v) = v.filter(|v| is_rec(Some(v))) else { return measure("auto", 0.0) };
    let units = short_lower(str_of(v.get("units"), "")).to_uppercase();
    let value = num(v.get("value"), 100.0);
    // Percent of the font line height is kept as percent of the size times 1.21
    match units.as_str() {
        "PERCENT" if (value - 100.0).abs() < 1e-6 => measure("auto", 0.0),
        "PIXELS" => measure("pixels", value),
        "RAW" => measure("percent", value * 100.0),
        _ => measure("percent", value * 1.21),
    }
}

/// The text style of a node for the design engine's own layout.
pub(crate) fn text_style_of(view: &View) -> DText {
    // The characters and the font of the node
    let data = view.rec("textData");
    let font = view.rec("fontName");
    // Letter spacing is in pixels or percent
    let letter_spacing = match view.rec("letterSpacing") {
        Some(v) => {
            let pixels = short_lower(str_of(v.get("units"), "PERCENT")).to_uppercase() == "PIXELS";
            let unit = if pixels { "pixels" } else { "percent" };
            Measure { unit: unit.to_owned(), value: num(v.get("value"), 0.0) }
        }
        None => Measure { unit: "percent".to_owned(), value: 0.0 },
    };
    // Alignment words arrive in capitals
    let h = short_lower(view.str("textAlignHorizontal", "LEFT"));
    let align_h = match h.as_str() {
        "center" => AlignH::Center,
        "right" => AlignH::Right,
        _ if h.starts_with("just") => AlignH::Justified,
        _ => AlignH::Left,
    };
    // Vertical alignment
    let align_v = match short_lower(view.str("textAlignVertical", "TOP")).as_str() {
        "center" => AlignV::Center,
        "bottom" => AlignV::Bottom,
        _ => AlignV::Top,
    };
    // How the box grows
    let auto_resize = match view.str("textAutoResize", "NONE") {
        "WIDTH_AND_HEIGHT" => "widthAndHeight",
        "HEIGHT" => "height",
        _ => "none",
    };
    // The defaults are the editor's
    DText {
        characters: head(str_of(data.and_then(|d| d.get("characters")), ""), MAX_CHARACTERS),
        family: str_of(font.and_then(|f| f.get("family")), "Inter").to_owned(),
        weight_name: str_of(font.and_then(|f| f.get("style")), "Regular").to_owned(),
        size: view.num("fontSize", 12.0).clamp(0.1, 1000.0),
        line_height: line_height(view.get("lineHeight")),
        letter_spacing,
        decoration: short_lower(view.str("textDecoration", "NONE")).replacen("strikethrough", "strike", 1),
        text_case: short_lower(view.str("textCase", "ORIGINAL")),
        align_h,
        align_v,
        auto_resize: auto_resize.to_owned(),
        stored: None,
    }
}

/// The paths of a text node by character style, in the order first met.
#[derive(Default)]
struct Parts {
    paths: IndexMap<u64, (f64, PdfPath)>,
    verbs: usize,
}

impl Parts {
    fn part(&mut self, style: f64) -> &mut PdfPath {
        &mut self.paths.entry(id_key(style)).or_insert_with(|| (style, PdfPath::default())).1
    }

    /// Counts verbs about to be added; `None` once one path could no longer hold them all.
    fn room(&mut self, verbs: usize) -> Option<()> {
        self.verbs = self.verbs.saturating_add(verbs);
        (self.verbs <= MAX_PATH_VERBS).then_some(())
    }
}

/// Glyph outlines under the matrix of the glyph (em units, y up, scaled by the size at the baseline position).
fn glyphs(
    parts: &mut Parts,
    view: &View,
    stored: &Value,
    mut glyph_path: impl FnMut(f64) -> Option<Arc<PdfPath>>,
    env: &mut PaintEnv,
) -> Option<()> {
    // The style of each character, by index
    let data = view.rec("textData");
    let styles = list(data.and_then(|d| d.get("characterStyleIDs")));
    // A glyph without an outline or a size draws nothing
    for g in list(stored.get("glyphs")).iter().take(MAX_GLYPHS).filter(|g| is_rec(Some(g))) {
        let Some(outline) = glyph_path(num(g.get("commandsBlob"), -1.0)).filter(|o| !o.is_empty()) else { continue };
        let at = size_of(g.get("position")).unwrap_or((0.0, 0.0));
        let size = num(g.get("fontSize"), 0.0);
        if size <= 0.0 {
            continue;
        }
        if num(g.get("rotation"), 0.0) != 0.0 {
            env.note("glyph-rotation".to_owned());
        }
        // The colour follows the glyph's character
        let character = num(g.get("firstCharacter"), 0.0).floor();
        let style = (character >= 0.0).then(|| styles.get(character as usize)).flatten();
        parts.room(outline.verbs().len())?;
        parts.part(num(style, 0.0)).append(&outline.transform(&[size, 0.0, 0.0, -size, at.0, at.1]));
    }
    Some(())
}

/// Decorations (underline, strike-through): rectangles in the paint of their style.
fn decorations(parts: &mut Parts, stored: &Value) -> Option<()> {
    // A part is made even when the decoration has no rectangle
    for d in list(stored.get("decorations")).iter().take(256).filter(|d| is_rec(Some(d))) {
        let style = num(d.get("styleID"), 0.0);
        parts.part(style);
        // Only rectangles with an area
        for r in list(d.get("rects")).iter().take(512).filter(|r| is_rec(Some(r))) {
            let [x, y, w, h] = ["x", "y", "w", "h"].map(|k| num(r.get(k), 0.0));
            // Closed, clockwise, five verbs
            if w > 0.0 && h > 0.0 {
                parts.room(5)?;
                let p = parts.part(style);
                p.move_to(x, y);
                p.line_to(x + w, y);
                p.line_to(x + w, y + h);
                p.line_to(x, y + h);
                p.close();
            }
        }
    }
    Some(())
}

/// The layout stored with a text node; `None` when there is none, it is stale (laid out for other characters than the
/// node has now) or its outlines are larger than a path may be.
pub(crate) fn stored_text_of(
    view: &View,
    glyph_path: impl FnMut(f64) -> Option<Arc<PdfPath>>,
    env: &mut PaintEnv,
    cost: &mut usize,
) -> Option<DStoredText> {
    // 1. The stored layout must exist, and must not sit below the layer that set the characters
    let stored = view.rec("derivedTextData")?;
    if list(stored.get("glyphs")).is_empty() || view.top("derivedTextData") < view.top("textData") {
        return None;
    }
    let data = view.rec("textData");
    // 2. Glyphs and decorations, grouped by character style
    let mut parts = Parts::default();
    let fits = glyphs(&mut parts, view, stored, glyph_path, env).and_then(|()| decorations(&mut parts, stored));
    // Glyphs, verbs and characters read count as work, whether or not the result is kept
    let characters = str_of(data.and_then(|d| d.get("characters")), "");
    let read = list(stored.get("glyphs")).len().min(MAX_GLYPHS).saturating_add(characters.len() / 16);
    *cost = cost.saturating_add(read).saturating_add(parts.verbs.min(MAX_PATH_VERBS) / 4);
    if fits.is_none() {
        env.note("text-capped".to_owned());
        return None;
    }
    // 3. Each part with the fills of its style (the node's own when the style sets none); the later entry counts
    let mut entries: HashMap<u64, &Value> = HashMap::new();
    let table = list(data.and_then(|d| d.get("styleOverrideTable")));
    for e in table.iter().take(4096).filter(|e| is_rec(Some(e))) {
        entries.insert(id_key(num(e.get("styleID"), -1.0)), e);
    }
    let mut out = Vec::new();
    for (key, (_, path)) in parts.paths {
        let own = entries.get(&key).and_then(|e| e.get("fillPaints"));
        out.push(DStoredPart { path, fills: own.map(|v| paints_of(Some(v), env)) });
    }
    let lines = lines_of(characters, stored);
    Some(DStoredText { parts: out, lines })
}

/// The lines of stored text: each baseline's characters and the x of each UTF-16 unit, from the stored offsets.
fn lines_of(characters: &str, stored: &Value) -> Vec<DStoredLine> {
    let baselines = list(stored.get("baselines"));
    let mut out = Vec::new();
    if baselines.is_empty() {
        return out;
    }
    // The stored x of each character, by its UTF-16 index
    let offsets = list(stored.get("logicalIndexToCharacterOffsetMap"));
    let units: Vec<u16> = characters.encode_utf16().collect();
    let len = units.len() as f64;
    let (mut total, mut scanned) = (0usize, 0usize);
    // Baselines in file order
    for b in baselines.iter().take(MAX_LINES).filter(|b| is_rec(Some(b))) {
        // 1. The line's characters, without its line break and trailing spaces
        let first = num(b.get("firstCharacter"), 0.0).floor().max(0.0);
        let end = num(b.get("endCharacter"), len).floor().min(len);
        if end <= first {
            continue;
        }
        // Baselines that restate the same long run are not scanned for ever
        scanned = scanned.saturating_add((end - first) as usize);
        if scanned > MAX_LINE_SCAN {
            break;
        }
        // Line breaks are white space too, so one trim does both
        let slice = units.get(first as usize..end as usize).unwrap_or_default();
        let space = |u: &u16| char::from_u32(u32::from(*u)).is_some_and(is_js_space);
        let kept = slice.iter().rposition(|u| !space(u)).map_or(0, |i| i.saturating_add(1));
        total = total.saturating_add(kept);
        if kept == 0 || total > MAX_LINE_UNITS {
            continue;
        }
        let text = String::from_utf16_lossy(slice.get(..kept).unwrap_or_default());
        // 2. Edges: the stored start of each character, then the end of the line; never moving backwards
        let at = size_of(b.get("position")).unwrap_or((0.0, 0.0));
        let line_end = at.0 + num(b.get("width"), 0.0);
        let mut edges = Vec::with_capacity(kept.saturating_add(1));
        let mut last = None;
        for i in 0..kept {
            let index = (first as usize).saturating_add(i);
            let x = num(offsets.get(index), last.unwrap_or(at.0));
            let x = x.max(last.unwrap_or(x));
            edges.push(x);
            last = Some(x);
        }
        edges.push(line_end.max(last.unwrap_or(line_end)));
        let x = edges.first().copied().unwrap_or(at.0);
        let w = (edges.last().copied().unwrap_or(0.0) - x).max(0.0);
        let y = num(b.get("lineY"), at.1 - num(b.get("lineAscent"), 0.0));
        out.push(DStoredLine { text, x, y, w, h: num(b.get("lineHeight"), 0.0), edges });
    }
    out
}
