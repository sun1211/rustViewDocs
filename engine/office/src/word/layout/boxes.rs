//! Blocks laid out inside boxes (text boxes, linked boxes, frames) and the transforms of placed drawings.

use std::sync::Arc;

use vd_contracts::{RectPt, WordView};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::scene::{BoxPt, ItemKind, SceneItem, offset_item, scale_path};

use super::decorate::draw_float;
use super::{Sink, Units, WordLayout};
use crate::word::model::{
    Align, Block, DrawAt, Inline, Para, ParaProps, RunStyle, SectionProps, TableCell, TableRow, VectorDraw,
    VectorResult, plain_view,
};

/// Where the text of a box sits vertically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VAnchor {
    #[default]
    Top,
    Center,
    Bottom,
}

/// How a shape places its text.
#[derive(Clone, Debug, Default)]
pub struct TextBody {
    /// Insets: left, top, right, bottom.
    pub inset: [f64; 4],
    pub anchor: VAnchor,
    pub wrap: bool,
    /// Text colour of runs without their own.
    pub color: Option<String>,
    pub clip: bool,
    /// Autofit: the font scale and the line-spacing reduction.
    pub shrink: Option<(f64, f64)>,
}

/// One box of a chain of linked text boxes.
#[derive(Clone, Debug)]
pub struct LinkedBox {
    pub w: f64,
    pub h: f64,
    pub body: TextBody,
}

/// A rectangle moved.
fn moved_rect(r: RectPt, dx: f64, dy: f64) -> RectPt {
    RectPt { x: r.x + dx, y: r.y + dy, ..r }
}

/// A drawing moved by (dx, dy): primitives, text runs and links together.
#[must_use]
pub fn moved(mut r: VectorResult, dx: f64, dy: f64) -> VectorResult {
    // Every primitive moves
    r.items = r.items.iter().map(|i| offset_item(i, dx, dy)).collect();
    // The text layer moves with its glyphs
    for run in &mut r.runs {
        run.rect = moved_rect(run.rect, dx, dy);
        run.edges_pt.iter_mut().for_each(|e| *e += dx);
        if let Some(turn) = &mut run.turn {
            (turn.cx, turn.cy) = (turn.cx + dx, turn.cy + dy);
        }
    }
    r.links.iter_mut().for_each(|l| l.rect = moved_rect(l.rect, dx, dy));
    r
}

/// A drawing moved right by dx (aligned display equations).
pub(super) fn shifted(draw: VectorDraw, dx: f64) -> VectorDraw {
    Arc::new(move |fonts, at| moved(draw(fonts, at), dx, 0.0))
}

/// A drawing shrunk by s (inline objects wider than the text area).
pub(super) fn scaled(draw: VectorDraw, s: f64) -> VectorDraw {
    Arc::new(move |fonts, at| {
        let mut r = draw(fonts, at);
        let rect = |b: RectPt| RectPt { x: b.x * s, y: b.y * s, w: b.w * s, h: b.h * s };
        // Primitives shrink about the origin
        r.items = r.items.iter().map(|i| scale_item(i, s)).collect();
        // Run and link boxes shrink too, so selection and clicks still match
        for run in &mut r.runs {
            run.rect = rect(run.rect);
            run.edges_pt.iter_mut().for_each(|e| *e *= s);
            if let Some(turn) = &mut run.turn {
                (turn.cx, turn.cy) = (turn.cx * s, turn.cy * s);
            }
        }
        r.links.iter_mut().for_each(|l| l.rect = rect(l.rect));
        r
    })
}

/// Scales one primitive about the origin, its clip box with it; arc rotations and flags stay.
fn scale_item(item: &SceneItem, s: f64) -> SceneItem {
    let mut out = item.clone();
    // A clip box scales with its item
    out.clip = item.clip.map(|c| BoxPt { x: c.x * s, y: c.y * s, w: c.w * s, h: c.h * s });
    // Positions and sizes scale; text scales its font too
    match &mut out.kind {
        ItemKind::Rect(r) => (r.x, r.y, r.w, r.h) = (r.x * s, r.y * s, r.w * s, r.h * s),
        ItemKind::Image(i) => (i.x, i.y, i.w, i.h) = (i.x * s, i.y * s, i.w * s, i.h * s),
        ItemKind::Line(l) => (l.x1, l.y1, l.x2, l.y2) = (l.x1 * s, l.y1 * s, l.x2 * s, l.y2 * s),
        ItemKind::Path(p) => p.d = scale_path(&p.d, s),
        ItemKind::Text(t) => {
            (t.x, t.y, t.width) = (t.x * s, t.y * s, t.width * s);
            t.font.size *= s;
            t.origin = t.origin.map(|(x, y)| (x * s, y * s));
        }
    }
    out
}

/// Blocks with every run restyled and every paragraph changed; tables recurse (nesting is bounded by the reader).
fn restyled(
    blocks: &[Block],
    style: &dyn Fn(&Arc<RunStyle>) -> Arc<RunStyle>,
    para: &dyn Fn(&mut ParaProps),
) -> Vec<Block> {
    // Each styled inline gets the new style
    let inline = |i: &Inline| {
        let mut out = i.clone();
        match &mut out {
            Inline::Text { style: s, .. }
            | Inline::Tab { style: s }
            | Inline::Br { style: s, .. }
            | Inline::FieldBegin { style: s, .. }
            | Inline::NoteRef { style: s, .. } => *s = style(s),
            _ => {}
        }
        out
    };
    // Tables recurse into their cells
    let block = |b: &Block| match b {
        // Cells keep their geometry; only their blocks change
        Block::Table(t) => {
            let cell = |c: &TableCell| TableCell { blocks: restyled(&c.blocks, style, para), ..c.clone() };
            let row = |r: &TableRow| TableRow { cells: r.cells.iter().map(cell).collect(), ..r.clone() };
            let mut table = t.clone();
            table.rows = t.rows.iter().map(row).collect();
            Block::Table(table)
        }
        // Paragraphs change their properties and their inlines
        Block::Para(p) => {
            let mut props = p.props.clone();
            para(&mut props);
            Block::Para(Para { props, inlines: p.inlines.iter().map(inline).collect(), ..p.clone() })
        }
    };
    blocks.iter().map(block).collect()
}

fn total_height(units: &Units) -> f64 {
    units.iter().map(|u| u.h).sum()
}

/// The right edge of the text (and, with `boxes`, of the rectangles) drawn into a sink.
fn right_edge(sink: &Sink, boxes: bool) -> f64 {
    // Lines and paths are left out: only text and, when asked, boxes
    sink.items.iter().fold(0.0, |most, item| match &item.kind {
        ItemKind::Text(t) => most.max(t.x + t.width),
        ItemKind::Rect(r) if boxes => most.max(r.x + r.w),
        _ => most,
    })
}

/// The size blocks take when laid out at `width`: their stacked height, and `width` itself, or with `auto` the widest
/// line, as a frame without a stated width shrinks to.
#[must_use]
pub fn measure_blocks(blocks: &[Block], width: f64, fonts: &FontDb, auto: bool) -> (f64, f64) {
    // No hyphenation: the size only needs to be close, the drawing lays out again
    let lay = WordLayout::new(fonts, plain_view(), 1, None);
    let units = lay.block_units(blocks, width.max(12.0), 0, 0.0);
    let height = total_height(&units);
    if !auto {
        return (width, height);
    }
    // Auto width: draw once and take the right edge
    let mut sink = Sink { pages: 1, ..Sink::default() };
    let mut y = 0.0;
    for unit in &units {
        lay.draw_unit(&mut sink, unit, 0.0, y);
        y += unit.h;
    }
    (right_edge(&sink, true).ceil().max(12.0).min(width), height)
}

/// The sink of a box, showing the page it is drawn on.
fn box_sink(at: Option<&DrawAt>) -> Sink {
    // The page is passed on so fields in the box show it
    // The page is passed on so fields inside the box show it
    Sink {
        page: at.map_or(0, |a| a.page),
        pages: at.map_or(1, |a| a.pages),
        page_text: at.and_then(|a| a.page_text.clone()),
        ..Sink::default()
    }
}

/// The layout engine of a box's content.
fn box_layout<'f>(fonts: &'f FontDb, at: Option<&DrawAt>) -> WordLayout<'f> {
    let view: WordView = at.map_or_else(plain_view, |a| a.view);
    WordLayout::new(fonts, view, 1, at.and_then(|a| a.hyph.clone()))
}

/// Lays blocks out in a box of `size` points; primitives, runs and links are relative to its top-left corner. The
/// stack is anchored to the top, middle or bottom; what overflows is drawn anyway unless the body clips.
#[must_use]
pub fn layout_text_box(
    blocks: &[Block],
    size: (f64, f64),
    body: &TextBody,
    fonts: &FontDb,
    at: Option<&DrawAt>,
) -> VectorResult {
    let (box_w, box_h) = size;
    let [l, t, r, b] = body.inset;
    // Never narrower than 12 pt, so a huge inset cannot break line breaking
    let (inner_w, inner_h) = ((box_w - l - r).max(12.0), (box_h - t - b).max(0.0));
    // The shape's default colour and stored autofit shrink
    let restyle = body.color.is_some() || body.shrink.is_some();
    let changed = restyle.then(|| {
        let style = |s: &Arc<RunStyle>| {
            let mut out = (**s).clone();
            if out.color.is_none() {
                out.color.clone_from(&body.color);
            }
            if let Some((scale, _)) = body.shrink {
                out.size *= scale;
            }
            Arc::new(out)
        };
        let para = |p: &mut ParaProps| {
            if let Some((_, reduction)) = body.shrink {
                p.line_mul *= 1.0 - reduction;
            }
        };
        restyled(blocks, &style, &para)
    });
    let content = changed.as_deref().unwrap_or(blocks);
    let lay = box_layout(fonts, at);
    // wrap="none": the longest line unbroken (left aligned, so alignment cannot widen it), then laid out that wide
    let mut width = inner_w;
    if !body.wrap {
        let probe = restyled(content, &|s| s.clone(), &|p| p.align = Align::Left);
        let mut sink = box_sink(at);
        for unit in &lay.block_units(&probe, 20_000.0, 0, 0.0) {
            lay.draw_unit(&mut sink, unit, 0.0, 0.0);
        }
        width = inner_w.max(right_edge(&sink, false).ceil());
    }
    // Lay out at the final width
    let units = lay.block_units(content, width, 0, 0.0);
    let total = total_height(&units);
    let mut sink = box_sink(at);
    // Floats inside the box are placed against a section the size of the box
    let section = SectionProps { w: box_w, h: box_h, left: l, right: r, top: t, bottom: b, ..SectionProps::default() };
    // The stack starts where the anchor puts it
    let mut y = t + match body.anchor {
        VAnchor::Top => 0.0,
        VAnchor::Center => (inner_h - total) / 2.0,
        VAnchor::Bottom => inner_h - total,
    };
    for unit in &units {
        lay.draw_unit(&mut sink, unit, l, y);
        for float in &unit.floats {
            draw_float(&lay, &section, &mut sink, float, l, y);
        }
        y += unit.h;
    }
    result_of(sink, body.clip.then_some(size))
}

/// What a box sink holds, floats behind the text first, cut off at the box when one is given.
fn result_of(mut sink: Sink, clip: Option<(f64, f64)>) -> VectorResult {
    // Behind-text floats are painted first
    sink.behind.append(&mut sink.items);
    let mut items = sink.behind;
    if let Some((w, h)) = clip {
        // Intersected with an inner clip, so a box inside a box cannot escape either
        for item in &mut items {
            item.clip = Some(item.clip.map_or(BoxPt { x: 0.0, y: 0.0, w, h }, |c| {
                let (x0, y0, x1, y1) = (c.x.max(0.0), c.y.max(0.0), (c.x + c.w).min(w), (c.y + c.h).min(h));
                BoxPt { x: x0, y: y0, w: (x1 - x0).max(0.0), h: (y1 - y0).max(0.0) }
            }));
        }
    }
    VectorResult { items, runs: sink.runs, links: sink.links }
}

/// The part of a linked chain's story that box `index` shows: laid out at the first box's text width, lines dealt out
/// in order, each box taking what fits its height and the last one the rest.
#[must_use]
pub fn layout_linked_box(
    blocks: &[Block],
    boxes: &[LinkedBox],
    index: usize,
    fonts: &FontDb,
    at: Option<&DrawAt>,
) -> VectorResult {
    let (Some(first), Some(mine)) = (boxes.first(), boxes.get(index)) else { return VectorResult::default() };
    // The whole story is laid out once
    let lay = box_layout(fonts, at);
    let width = (first.w - first.body.inset[0] - first.body.inset[2]).max(12.0);
    let units = lay.block_units(blocks, width, 0, 0.0);
    // Each box takes whole lines while they fit, at least one so the chain always advances
    let (mut next, mut from) = (0usize, 0usize);
    // Deal to every box before this one, to find where this one starts
    for (i, b) in boxes.iter().enumerate().take(index.saturating_add(1)) {
        let available = b.h - b.body.inset[1] - b.body.inset[3];
        from = next;
        if i.saturating_add(1) == boxes.len() {
            next = units.len();
            continue;
        }
        let mut used = 0.0;
        while let Some(unit) = units.get(next).filter(|u| next == from || used + u.h <= available + 0.01) {
            used += unit.h;
            next = next.saturating_add(1);
        }
    }
    // This box draws its own lines from its top inset
    let mut sink = box_sink(at);
    let mut y = mine.body.inset[1];
    for unit in units.get(from..next).unwrap_or_default() {
        lay.draw_unit(&mut sink, unit, mine.body.inset[0], y);
        y += unit.h;
    }
    result_of(sink, mine.body.clip.then_some((mine.w, mine.h)))
}
