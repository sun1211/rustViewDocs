//! Text objects: point and area text laid out left to right from the engine's font pack, drawn as glyph outlines (one
//! fill per run), plus the text runs the viewer searches and copies. Text on a path is not drawn; vertical text is drawn
//! with the simple layout; both are noted.
// Ported: $SRC packages/engine-ts/src/vector/text.ts
// Engine: $VECTORCRAFT doc::text, render::renderer::text, text::layout (a reduced version)

use std::sync::{Arc, OnceLock};

use vd_contracts::{CancelToken, EngineError, RectPt, TextRun};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::fonts::truetype::Font;
use vd_engine_pdf::display::{BlendMode, DisplayOp, OpKind, Paint};
use vd_engine_pdf::font::outline_to_path;
use vd_engine_pdf::geometry::{IDENTITY, Matrix, PdfPath, multiply};

use crate::context::{Env, State, op, paint_of};
use crate::json::Json;
use crate::model::{
    BoxPt, ItemKind, ReadCtx, StrokeAlign, VArtboard, VItem, VKind, VNode, VPaint, VStroke, matrix, num, read_paint,
    read_path,
};
use crate::paths::{from_pdf_path, high, low, path_bounds};

/// Most characters laid out in one text object.
pub(crate) const MAX_CHARS: u32 = 100_000;

/// One styled stretch of text.
struct Run {
    text: String,
    family: String,
    bold: bool,
    italic: bool,
    size: f64,
    /// Tracking in thousandths of an em.
    tracking: f64,
    baseline_shift: f64,
    h_scale: f64,
    v_scale: f64,
    fill: VPaint,
    stroke: VPaint,
    stroke_width: f64,
    underline: bool,
    strike: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Point,
    Area,
    OnPath,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Justify {
    Left,
    Center,
    Right,
}

/// A text object as read.
pub(crate) struct TextObj {
    kind: Kind,
    frame: Option<BoxPt>,
    xf: Matrix,
    runs: Vec<Run>,
    justify: Justify,
    leading: f64,
}

/// A laid-out character.
struct Placed {
    ch: char,
    x: f64,
    adv: f64,
    run: usize,
}

/// A laid-out line: characters with x from the alignment origin, and the baseline.
#[derive(Default)]
struct Line {
    chars: Vec<Placed>,
    baseline: f64,
    width: f64,
    size: f64,
}

/// One run with its character style.
fn read_run(r: &Json, ctx: &mut ReadCtx) -> Option<Run> {
    // A run needs its text and its style
    let text = r.get("text")?.as_str()?;
    let st = r.get("style").filter(|s| s.is_object())?;
    let text_of = |key: &str, d: &'static str| st.get(key).and_then(Json::as_str).unwrap_or(d).to_owned();
    let is_true = |key: &str| st.get(key) == Some(&Json::Bool(true));
    // Weight and slant are words in the style's name
    let style = text_of("font_style", "Regular").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| style.contains(w));
    // Sizes and scales are clamped to sane ranges
    Some(Run {
        text: if is_true("all_caps") { text.to_uppercase() } else { text.to_owned() },
        family: text_of("font_family", "Liberation Sans"),
        bold: has(&["bold", "black", "heavy", "semibold", "demi", "extra"]),
        italic: has(&["italic", "oblique"]),
        size: num(st.get("size"), 12.0).clamp(0.1, 2000.0),
        tracking: num(st.get("tracking"), 0.0),
        baseline_shift: num(st.get("baseline_shift"), 0.0),
        h_scale: num(st.get("h_scale"), 100.0).max(1.0),
        v_scale: num(st.get("v_scale"), 100.0).max(1.0),
        fill: read_paint(st.get("fill"), ctx),
        stroke: read_paint(st.get("stroke"), ctx),
        stroke_width: num(st.get("stroke_width"), 0.0).max(0.0),
        underline: is_true("underline"),
        strike: is_true("strikethrough"),
    })
}

/// Reads a text record: point text (default), area text with its frame, or text on a path.
fn read_text(raw: &Json, env: &mut Env) -> Result<TextObj, EngineError> {
    // Anything but area and on-path is point text
    let k = raw.get("kind");
    let kind = match k.and_then(|k| k.get("kind")).and_then(Json::as_str) {
        Some("area") => Kind::Area,
        Some("onpath") => Kind::OnPath,
        _ => Kind::Point,
    };
    // The frame and the paints have budgets and notes of their own, which are not reported
    let mut ctx = ReadCtx::default();
    let frame = match kind {
        Kind::Area => path_bounds(&read_path(k.and_then(|k| k.get("frame")), &mut ctx)?, &IDENTITY),
        _ => None,
    };
    // At most 4096 runs
    let list = raw.get("runs").map_or(&[][..], Json::items);
    let runs: Vec<Run> = list.iter().take(4096).filter_map(|r| read_run(r, &mut ctx)).collect();
    // What is drawn differently is reported
    if kind == Kind::OnPath {
        env.note("text-on-path");
    }
    if raw.get("vertical") == Some(&Json::Bool(true)) {
        env.note("text-vertical");
    }
    // Justification is matched loosely, as its spellings vary
    let para = raw.get("para");
    let align = para.and_then(|p| p.get("justify")).and_then(Json::as_str).unwrap_or("Left").to_lowercase();
    let justify = if align.contains("center") {
        Justify::Center
    } else if align.starts_with("right") || align.contains("justifyright") {
        Justify::Right
    } else {
        Justify::Left
    };
    let leading = high(0.0, num(para.and_then(|p| p.get("auto_leading")), 120.0)) / 100.0;
    Ok(TextObj { kind, frame, xf: matrix(raw.get("xf")), runs, justify, leading })
}

/// The glyph a character resolves to: the face or its substitute, then a symbol face, and the synthetic italic slant.
fn glyph(fonts: &FontDb, run: &Run, c: char) -> Option<(Arc<Font>, u16, f64)> {
    let cp = u32::from(c);
    // No face at all only happens without fonts
    let face = fonts.resolve(&run.family, run.bold, run.italic)?;
    let shear = if face.synthetic_italic { 0.2 } else { 0.0 };
    let gid = face.font.glyph_id(cp);
    // Missing glyphs are looked for in another face
    if gid != 0 {
        return Some((face.font, gid, shear));
    }
    Some(match fonts.glyph_fallback(cp, &face.font, run.bold, run.italic) {
        Some(fb) => (fb.font, fb.glyph, shear),
        None => (face.font, 0, shear),
    })
}

/// The advance of a character in points: the face's, plus tracking; half the size without a face.
fn advance(fonts: &FontDb, run: &Run, c: char) -> f64 {
    let Some((font, gid, _)) = glyph(fonts, run, c) else { return run.size * 0.5 };
    let em = f64::from(font.advance(gid)) / f64::from(font.units_per_em);
    em * run.size * (run.h_scale / 100.0) + (run.tracking / 1000.0) * run.size
}

/// The lines being built.
#[derive(Default)]
struct Breaker {
    lines: Vec<Line>,
    cur: Line,
    last_space: Option<usize>,
    fallback_size: f64,
}

impl Breaker {
    /// A finished line keeps its width and the largest size on it.
    fn flush(&mut self) {
        // An empty line still has a height
        let mut line = std::mem::take(&mut self.cur);
        if line.size == 0.0 {
            line.size = self.fallback_size;
        }
        self.lines.push(line);
        self.last_space = None;
    }

    /// Ends the line at the last space, carrying what follows onto the next; without one, breaks right here.
    fn wrap(&mut self) {
        let Some(at) = self.last_space else { return self.flush() };
        // What follows the space moves down
        let rest = self.cur.chars.split_off(at.saturating_add(1).min(self.cur.chars.len()));
        let moved = rest.iter().fold(0.0, |s, c| s + c.adv);
        self.cur.width -= moved;
        self.flush();
        self.cur = Line { chars: rest, width: moved, ..Line::default() };
    }
}

/// Breaks the text at newlines and, for area text, at spaces within the frame width.
fn break_lines(env: &mut Env, t: &TextObj) -> Vec<Line> {
    // Only area text has a width to wrap in
    let width = t.frame.map_or(f64::INFINITY, |[x0, _, x1, _]| x1 - x0);
    let size = t.runs.first().map_or(12.0, |r| r.size);
    let mut b = Breaker { fallback_size: size, ..Breaker::default() };
    let mut count = 0u32;
    // Run by run, character by character
    for (index, run) in t.runs.iter().enumerate() {
        for ch in run.text.chars() {
            count = count.saturating_add(1);
            // Capped per object and per artboard
            if count > MAX_CHARS || !env.budget.visit(1) {
                break;
            }
            // A newline ends the line
            if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                b.flush();
                continue;
            }
            let adv = advance(env.fonts, run, ch);
            // Area text wraps when the next character would pass the right edge
            if t.kind == Kind::Area && !b.cur.chars.is_empty() && b.cur.width + adv > width && ch != ' ' {
                b.wrap();
            }
            b.cur.chars.push(Placed { ch, x: b.cur.width, adv, run: index });
            b.cur.width += adv;
            b.cur.size = high(b.cur.size, run.size);
            // A place to break later
            if ch == ' ' {
                b.last_space = Some(b.cur.chars.len().saturating_sub(1));
            }
        }
    }
    // The last line, or one empty line
    if !b.cur.chars.is_empty() || b.lines.is_empty() {
        b.flush();
    }
    b.lines
}

/// The lines with their baselines: the first at the origin (point) or an ascent below the frame's top (area), the rest a
/// leading apart.
fn layout(env: &mut Env, t: &TextObj) -> Vec<Line> {
    let mut lines = break_lines(env, t);
    // Nine tenths of the size stands for the ascent
    let ascent = lines.first().map_or(0.0, |l| l.size * 0.9);
    let mut y = 0.0;
    // Leading follows each line's own size
    for (i, line) in lines.iter_mut().enumerate() {
        if i == 0 {
            y = if t.kind == Kind::Area { ascent } else { 0.0 };
        } else {
            y += line.size * t.leading;
        }
        line.baseline = y;
    }
    lines
}

/// The x offset of a line for the alignment: about the origin, or within the frame for area text.
fn align_x(t: &TextObj, line: &Line) -> f64 {
    // Point text aligns about its origin
    let room = t.frame.map_or(0.0, |[x0, _, x1, _]| x1 - x0);
    let edge = if t.kind == Kind::Area { room } else { 0.0 };
    // Left alignment is the origin itself
    match t.justify {
        Justify::Center => edge / 2.0 - line.width / 2.0,
        Justify::Right => edge - line.width,
        Justify::Left => 0.0,
    }
}

/// Glyph and underline paths per run, in the order each run first draws, and the text's own box.
#[derive(Default)]
struct Paths {
    glyphs: Vec<(usize, PdfPath)>,
    rules: Vec<(usize, PdfPath)>,
    bounds: Option<BoxPt>,
}

/// The path of a run, added at the end on its first use. Runs are laid out in order, so only the last can match.
fn of_run(paths: &mut Vec<(usize, PdfPath)>, run: usize) -> Option<&mut PdfPath> {
    // A new run starts a new path
    if paths.last().is_none_or(|p| p.0 != run) {
        paths.push((run, PdfPath::default()));
    }
    paths.last_mut().map(|p| &mut p.1)
}

/// Appends a rectangle of the text's frame under `m`.
fn append_rect(target: &mut PdfPath, [x, y, w, h]: [f64; 4], m: &Matrix) {
    // A rectangle, then the same transform as the glyphs
    let mut r = PdfPath::default();
    r.move_to(x, y);
    r.line_to(x + w, y);
    r.line_to(x + w, y + h);
    r.line_to(x, y + h);
    r.close();
    // Under the same matrix as the text
    target.append(&r.transform(m));
}

/// The outline and the underline or strike-through of one placed character.
fn add_character(env: &mut Env, run: &Run, c: &Placed, (x, y): (f64, f64), place: &Matrix, out: &mut Paths) {
    // A glyph nothing draws is left blank
    if let Some((font, gid, shear)) = glyph(env.fonts, run, c.ch).filter(|g| g.1 != 0)
        && let Some(p) = font.outline(gid).and_then(|o| outline_to_path(&o, font.units_per_em, shear))
    {
        // Em units (y up), then size and scale, then the place on the line
        let m = multiply(&[(run.size * run.h_scale) / 100.0, 0.0, 0.0, -(run.size * run.v_scale) / 100.0, x, y], place);
        if env.budget.geometry(p.verbs().len() as u64)
            && let Some(target) = of_run(&mut out.glyphs, c.run)
        {
            target.append(&p.transform(&m));
        } else {
            env.note("ops-capped");
        }
    }
    // Underline below the baseline, strike-through above it
    if (run.underline || run.strike)
        && env.budget.geometry(5)
        && let Some(target) = of_run(&mut out.rules, c.run)
    {
        let top = if run.underline { y + run.size * 0.12 } else { y - run.size * 0.3 };
        append_rect(target, [x, top, c.adv, run.size * 0.05], place);
    }
}

/// Glyph and rule paths of a laid-out text object under `place`.
fn glyph_paths(env: &mut Env, t: &TextObj, place: &Matrix) -> Paths {
    let lines = layout(env, t);
    let mut out = Paths::default();
    let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for line in &lines {
        // Each line is aligned on its own
        let dx = align_x(t, line);
        // The box covers every character's ascent and descent
        for c in &line.chars {
            let Some(run) = t.runs.get(c.run) else { continue };
            let (x, y) = (dx + c.x, line.baseline - run.baseline_shift);
            let [x0, y0, x1, y1] = bounds;
            bounds = [low(x0, x), low(y0, y - run.size * 0.9), high(x1, x + c.adv), high(y1, y + run.size * 0.25)];
            add_character(env, run, c, (x, y), place, &mut out);
        }
    }
    // No character leaves no box
    let [x0, _, x1, _] = bounds;
    out.bounds = (x0 <= x1).then_some(bounds);
    out
}

/// The matrix from the text's own frame (the first baseline's origin, or the area frame's corner) to the document.
fn text_frame(t: &TextObj) -> Matrix {
    // Area text is placed by its frame
    let corner = match (t.kind, t.frame) {
        (Kind::Area, Some([x, y, ..])) => [1.0, 0.0, 0.0, 1.0, x, y],
        _ => IDENTITY,
    };
    multiply(&corner, &t.xf)
}

/// The text object of a node, when it has something to draw. A record is read once for an artboard, however often
/// symbols and repeats visit it.
fn drawable(env: &mut Env, n: &VNode) -> Result<Option<Arc<TextObj>>, EngineError> {
    let VKind::Text { raw } = &n.kind else { return Ok(None) };
    // The record is shared by every visit of the node
    let key = Arc::as_ptr(raw) as usize;
    let t = match env.texts.get(&key) {
        Some(t) => t.clone(),
        None => {
            let t = Arc::new(read_text(raw, env)?);
            env.texts.insert(key, t.clone());
            t
        }
    };
    // Empty runs cost no characters, so the runs themselves are charged
    if !env.budget.visit(t.runs.len() as u64) {
        env.note("ops-capped");
        return Ok(None);
    }
    Ok(Some(t).filter(|t| t.kind != Kind::OnPath && !t.runs.is_empty()))
}

/// Lowers a text object: one fill per run for its glyphs, a stroke when the run has one, then underlines.
pub(crate) fn lower_text(env: &mut Env, n: &VNode, s: &State, out: &mut Vec<DisplayOp>) -> Result<(), EngineError> {
    let Some(t) = drawable(env, n)? else { return Ok(()) };
    // A gradient is fitted to the text's own box, in the text's frame
    let local = State { m: multiply(&text_frame(&t), &s.m), clip: s.clip.clone() };
    let paths = glyph_paths(env, &t, &local.m);
    env.ops = env.ops.saturating_add(paths.glyphs.len()).saturating_add(paths.rules.len());
    let push = |out: &mut Vec<DisplayOp>, kind: OpKind| out.push(op(s, 1.0, BlendMode::Normal, None, kind));
    for (index, path) in paths.glyphs {
        let Some(run) = t.runs.get(index) else { continue };
        let path = Arc::new(path);
        // Fill under stroke
        let fill: Option<Paint> = paint_of(env, &run.fill, paths.bounds, &local);
        if let Some(paint) = fill {
            push(out, OpKind::Fill { path: path.clone(), even_odd: false, paint });
        }
        // The stroke width is in page units, unscaled
        if run.stroke_width > 0.0
            && let Some(paint) = paint_of(env, &run.stroke, paths.bounds, &local)
        {
            let width = run.stroke_width;
            let dash = Vec::new();
            push(out, OpKind::Stroke { path, width, cap: 0.0, join: 0.0, miter: 10.0, dash, phase: 0.0, paint });
        }
    }
    // Rules take the run's fill
    for (index, path) in paths.rules {
        let Some(run) = t.runs.get(index) else { continue };
        if let Some(paint) = paint_of(env, &run.fill, paths.bounds, &local) {
            push(out, OpKind::Fill { path: Arc::new(path), even_odd: false, paint });
        }
    }
    Ok(())
}

/// A run's fill and stroke as the appearance items of its outline.
fn run_items(run: &Run) -> Vec<VItem> {
    // As plain appearance items
    let item = |kind: ItemKind, paint: &VPaint, stroke: Option<VStroke>| VItem {
        kind,
        paint: paint.clone(),
        opacity: 1.0,
        blend: BlendMode::Normal,
        visible: true,
        effects: Arc::default(),
        stroke,
    };
    let mut items = Vec::new();
    // Fill first
    if run.fill != VPaint::None {
        items.push(item(ItemKind::Fill, &run.fill, None));
    }
    // The stroke only when it has a width and a paint
    if run.stroke_width > 0.0 && run.stroke != VPaint::None {
        let stroke = VStroke {
            width: run.stroke_width,
            cap: 0,
            join: 0,
            miter: 10.0,
            align: StrokeAlign::Center,
            dash: Arc::default(),
            dash_offset: 0.0,
        };
        // Over the fill
        items.push(item(ItemKind::Stroke, &run.stroke, Some(stroke)));
    }
    items
}

/// A text object as path nodes in document space (one per run), so a warp can bend the letters.
pub(crate) fn text_outlines(env: &mut Env, n: &VNode) -> Result<Vec<VNode>, EngineError> {
    let Some(t) = drawable(env, n)? else { return Ok(Vec::new()) };
    // Laid out in the text's own place
    let paths = glyph_paths(env, &t, &text_frame(&t));
    let mut out = Vec::new();
    // The node keeps its opacity and blend
    for (index, p) in paths.glyphs {
        let Some(run) = t.runs.get(index) else { continue };
        let path = Arc::new(from_pdf_path(&p));
        // One node per run that drew glyphs
        out.push(VNode {
            items: run_items(run).into(),
            effects: Arc::default(),
            mask: None,
            kind: VKind::Path { path, even_odd: false, clipping: false, guide: false },
            measured: OnceLock::new(),
            ..n.clone()
        });
    }
    Ok(out)
}

/// The text runs of an artboard for search and copy: one per laid-out line of every visible, unturned text object.
pub(crate) fn text_runs_of(env: &mut Env, board: &VArtboard) -> Result<Vec<TextRun>, EngineError> {
    let mut out = Vec::new();
    // Page coordinates start at the artboard's corner
    let root = [1.0, 0.0, 0.0, 1.0, -board.x0, -board.y0];
    let doc = env.doc;
    walk(env, &doc.layers, &root, board, &mut out)?;
    Ok(out)
}

/// Text objects add their lines; drawn layers and groups recurse.
fn walk(
    env: &mut Env,
    nodes: &[VNode],
    root: &Matrix,
    board: &VArtboard,
    out: &mut Vec<TextRun>,
) -> Result<(), EngineError> {
    // Hidden objects are not searched
    for n in nodes.iter().filter(|n| n.visible) {
        // Text can be laid out many times over, so cancel is checked at each node
        if env.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(EngineError::Cancelled);
        }
        match &n.kind {
            VKind::Text { .. } => {
                if let Some(t) = drawable(env, n)? {
                    collect(env, &t, root, board, out);
                }
            }
            // Template layers are not shown, so not searched
            VKind::Layer { children, template: false, .. } | VKind::Group { children, .. } => {
                walk(env, children, root, board, out)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// The runs of one text object: lines with per-character edges in page points.
fn collect(env: &mut Env, t: &TextObj, root: &Matrix, board: &VArtboard, out: &mut Vec<TextRun>) {
    let [a, b, c, d, e, f] = multiply(&text_frame(t), root);
    // Only upright, unmirrored placements give axis-aligned runs
    if b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
        return;
    }
    for line in layout(env, t) {
        if line.chars.is_empty() {
            continue;
        }
        let dx = align_x(t, &line);
        let text: String = line.chars.iter().map(|c| c.ch).collect();
        // The left edge of each UTF-16 unit, then the right edge of the line
        let mut edges: Vec<f64> = Vec::new();
        for ch in &line.chars {
            edges.extend(std::iter::repeat_n((dx + ch.x) * a + e, ch.ch.len_utf16()));
        }
        edges.push((dx + line.width) * a + e);
        let (Some(&left), Some(&right)) = (edges.first(), edges.last()) else { continue };
        let (top, h) = ((line.baseline - line.size * 0.9) * d + f, line.size * 1.15 * d);
        let w = right - left;
        // A line wholly outside the artboard belongs to another one
        if left > board.x1 - board.x0 || left + w < 0.0 || top > board.y1 - board.y0 || top + h < 0.0 {
            continue;
        }
        out.push(TextRun { rect: RectPt { x: left, y: top, w, h }, text, edges_pt: edges, turn: None });
    }
}
