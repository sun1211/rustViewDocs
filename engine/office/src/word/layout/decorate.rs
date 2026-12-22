//! Page geometry, floating objects and what is drawn around the text: borders, watermark, comment balloons.

use vd_contracts::{WordMode, WordView};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::js;
use vd_engine_base::scene::{FontSpec, ImageItem, ItemKind, SceneItem};

use super::atoms::INS_COLOR;
use super::draw::{emit, rect, rule_item, text_item};
use super::{Sink, WordLayout};
use crate::word::model::{
    AlignH, AlignV, Columns, FloatPos, Inline, PageBorderEdge, PageBorders, RelH, RelV, SectionProps, Watermark,
    WordModel,
};

/// Column geometry of a section.
pub(super) struct ColumnBox {
    pub width: f64,
    pub count: u32,
    pub space: f64,
}

/// Columns narrower than an inch are not usable: one column then.
pub(super) fn columns_of(sec: &SectionProps) -> ColumnBox {
    // Equal columns with the gap between them
    let count = sec.columns.count.max(1);
    let content = sec.w - sec.left - sec.right;
    let width = if count > 1 {
        (content - sec.columns.space * f64::from(count.saturating_sub(1))) / f64::from(count)
    } else {
        content
    };
    // An unusable width falls back to one column
    if width < 72.0 {
        ColumnBox { width: content, count: 1, space: 0.0 }
    } else {
        ColumnBox { width, count, space: sec.columns.space }
    }
}

/// x of a column inside the content area.
pub(super) fn column_x(sec: &SectionProps, column: u32) -> f64 {
    let c = columns_of(sec);
    f64::from(column) * (c.width + c.space)
}

/// The view's page geometry: web and read modes change the page.
pub(super) fn view_section(sec: &SectionProps, view: &WordView) -> SectionProps {
    let single = Columns { count: 1, space: 0.0 };
    match view.mode {
        // One endless page as wide as the viewport
        WordMode::Web => SectionProps {
            w: view.web_width_pt.unwrap_or(816.0),
            h: 1e7,
            top: 36.0,
            bottom: 36.0,
            left: 36.0,
            right: 36.0,
            columns: single,
            ..sec.clone()
        },
        // A small page for reading on screens
        WordMode::Read => SectionProps {
            w: 480.0,
            h: 680.0,
            top: 40.0,
            bottom: 40.0,
            left: 36.0,
            right: 36.0,
            columns: single,
            ..sec.clone()
        },
        // Print shows the document's own page
        WordMode::Print => sec.clone(),
    }
}

/// Page position of a floating object: the relative origin, then the alignment or the offset.
fn float_box(sec: &SectionProps, p: &FloatPos, w: f64, h: f64, column_x: f64, paragraph_y: f64) -> (f64, f64) {
    let (content_w, content_h) = (sec.w - sec.left - sec.right, sec.h - sec.top - sec.bottom);
    // Horizontal: origin and width of what the position is relative to
    let (ox, ow) = match p.rel_h {
        RelH::Page => (0.0, sec.w),
        RelH::Margin => (sec.left, content_w),
        _ => (column_x, content_w),
    };
    // Alignment wins over the offset
    let x = match p.align_h {
        Some(AlignH::Center) => ox + (ow - w) / 2.0,
        Some(AlignH::Right) => ox + ow - w,
        Some(AlignH::Left) => ox,
        None => ox + p.x,
    };
    // Vertical: page, margin, or the paragraph where the anchor sits
    let (oy, oh) = match p.rel_v {
        RelV::Page => (0.0, sec.h),
        RelV::Margin => (sec.top, content_h),
        _ => (paragraph_y, h),
    };
    let y = match p.align_v {
        Some(AlignV::Center) => oy + (oh - h) / 2.0,
        Some(AlignV::Bottom) => oy + oh - h,
        Some(AlignV::Top) => oy,
        None => oy + p.y,
    };
    (x, y)
}

/// The position and size of a floating object, if the inline is one.
fn float_of(f: &Inline) -> Option<(FloatPos, f64, f64)> {
    // Only pictures and drawings can float
    match f {
        Inline::Image(i) => i.float.map(|p| (p, i.w, i.h)),
        Inline::Vector(v) => v.float.map(|p| (p, v.w, v.h)),
        _ => None,
    }
}

/// The box text keeps out of for a wrapping float: its position plus the wrap distances.
pub(super) fn wrap_box(sec: &SectionProps, f: &Inline, column_x: f64, paragraph_y: f64) -> Option<[f64; 4]> {
    // Objects behind the text or without wrapping claim no room
    let (p, w, h) = float_of(f)?;
    let d = p.wrap.filter(|_| !p.behind)?;
    let (x, y) = float_box(sec, &p, w, h, column_x, paragraph_y);
    Some([x - d.left, y - d.top, w + d.left + d.right, h + d.top + d.bottom])
}

/// Places a floating object by its anchor (the paginator handles the wrapping).
pub(super) fn draw_float(
    lay: &WordLayout,
    sec: &SectionProps,
    sink: &mut Sink,
    f: &Inline,
    column_x: f64,
    paragraph_y: f64,
) {
    // The anchor gives the position
    let Some((p, w, h)) = float_of(f) else { return };
    let (x, y) = float_box(sec, &p, w, h, column_x, paragraph_y);
    let item: SceneItem = match f {
        // Vector objects (charts, SmartArt) emit their primitives and text runs
        Inline::Vector(v) => {
            let result = (v.draw)(lay.fonts, Some(&lay.draw_at(sink)));
            let into = if p.behind { &mut sink.behind } else { &mut sink.items };
            emit(into, &mut sink.runs, &mut sink.links, result, x, y);
            return;
        }
        // Pictures emit one image item
        Inline::Image(i) => ItemKind::Image(ImageItem {
            x,
            y,
            w,
            h,
            mime: i.mime.clone(),
            bytes: i.bytes.clone(),
            crop: i.crop,
            flip_h: i.flip_h,
            flip_v: i.flip_v,
            alpha: None,
            pixels: None,
        })
        .into(),
        _ => return,
    };
    // Behind-text objects go to their own layer
    if p.behind { sink.behind.push(item) } else { sink.items.push(item) }
}

/// Page borders from the page edge or around the text area, drawn behind everything.
pub(super) fn draw_page_borders(sink: &mut Sink, sec: &SectionProps, b: &PageBorders) {
    // Each edge keeps its own distance
    let space = |e: &Option<PageBorderEdge>, default: f64| e.as_ref().map_or(default, |e| e.space);
    // From the page edge inwards, or outwards from the margins
    let (x0, x1, y0, y1) = if b.from_page {
        let (l, r) = (space(&b.left, 24.0), space(&b.right, 24.0));
        (l, sec.w - r, space(&b.top, 24.0), sec.h - space(&b.bottom, 24.0))
    } else {
        (
            sec.left - space(&b.left, 4.0),
            sec.w - sec.right + space(&b.right, 4.0),
            sec.top - space(&b.top, 1.0),
            sec.h - sec.bottom + space(&b.bottom, 1.0),
        )
    };
    // One rule per visible edge, under the content
    let mut rule = |e: &Option<PageBorderEdge>, from: (f64, f64), to: (f64, f64)| {
        if let Some(e) = e {
            sink.behind.insert(0, rule_item(from, to, &e.line.color, e.line.width, false));
        }
    };
    rule(&b.top, (x0, y0), (x1, y0));
    rule(&b.bottom, (x0, y1), (x1, y1));
    rule(&b.left, (x0, y0), (x0, y1));
    rule(&b.right, (x1, y0), (x1, y1));
}

/// A text watermark stretched over its box, centred on the text area, turned 45° when diagonal.
pub(super) fn draw_watermark(sink: &mut Sink, sec: &SectionProps, wm: &Watermark, fonts: &FontDb) {
    // Box: the stored size, else half the page width (or diagonal) with a height from the character count
    // Turned about the centre of the text area
    let across = if wm.diagonal { js::hypot(sec.w, sec.h) } else { sec.w };
    let bw = wm.size.map_or_else(|| (across * 0.5).clamp(36.0, 2000.0), |s| s.0);
    let letters = wm.text.chars().count().max(1) as f64;
    let bh = wm.size.map_or_else(|| (bw / (0.55 * letters)).clamp(12.0, 400.0), |s| s.1);
    // Font size is the box height; the text is stretched to the box width
    let font = FontSpec { family: wm.font.clone(), size: bh.min(2000.0), bold: false, italic: false };
    let raw = fonts.measure(&wm.text, &font);
    if !(raw > 0.0) {
        return;
    }
    let v = fonts.vertical(&font);
    let cx = sec.left + (sec.w - sec.left - sec.right) / 2.0;
    let cy = sec.top + (sec.h - sec.top - sec.bottom) / 2.0;
    let alpha = js::round(wm.opacity * 255.0).clamp(0.0, 255.0) as u8;
    let y = cy + bh / 2.0 - (v.descent / (v.ascent + v.descent).max(1.0)) * bh;
    let color = format!("{}{alpha:02x}", wm.color);
    let mut item = text_item(cx - bw / 2.0, y, wm.text.clone(), &font, color, raw);
    item.stretch = Some(bw / raw);
    if wm.diagonal {
        (item.rotate, item.origin) = (Some(-45.0), Some((cx, cy)));
    }
    sink.behind.insert(0, ItemKind::Text(item).into());
}

/// Comment balloons in the right margin (markup view); a narrow margin gets a marker instead.
pub(super) fn draw_balloons(sink: &mut Sink, model: &WordModel, sec: &SectionProps, fonts: &FontDb) {
    let mut next_y = 0.0f64;
    // One balloon per comment on the page, stacked
    for (id, at) in std::mem::take(&mut sink.comments) {
        let Some(comment) = model.comments.get(&id) else { continue };
        let (bx, bw) = (sec.w - sec.right + 6.0, sec.right - 12.0);
        // A margin too narrow for text gets a marker
        if bw < 48.0 {
            sink.items.push(rect(sec.w - sec.right + 2.0, at, 4.0, 10.0, INS_COLOR));
            continue;
        }
        // Wrapped into the balloon at 7 pt, at most 6 lines
        let font = FontSpec { family: "Calibri".to_owned(), size: 7.0, bold: false, italic: false };
        let author = comment.author.as_deref().filter(|a| !a.is_empty());
        let text = format!("{}{}", author.map(|a| format!("{a}: ")).unwrap_or_default(), comment.text);
        let mut lines: Vec<String> = Vec::new();
        let mut current = String::new();
        for word in text.split(vd_doc_rules::find::is_js_space) {
            // Six lines are shown, so no more are built
            if lines.len() >= 6 {
                break;
            }
            let joined = if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
            if !current.is_empty() && fonts.measure(&joined, &font) > bw - 6.0 {
                lines.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = joined;
            }
        }
        if !current.is_empty() && lines.len() < 6 {
            lines.push(current);
        }
        // Level with the commented line, or below the previous balloon
        let (y, h) = (at.max(next_y), lines.len() as f64 * 8.5 + 4.0);
        let mut balloon = rect(bx, y, bw, h, "#fdf0f2");
        if let ItemKind::Rect(r) = &mut balloon.kind {
            (r.stroke, r.stroke_width) = (Some(INS_COLOR.to_owned()), Some(0.5));
        }
        sink.items.push(balloon);
        for (k, line) in lines.into_iter().enumerate() {
            let width = fonts.measure(&line, &font);
            let item = text_item(bx + 3.0, y + 9.0 + k as f64 * 8.5, line, &font, "#333333".to_owned(), width);
            sink.items.push(ItemKind::Text(item).into());
        }
        next_y = y + h + 4.0;
    }
}
