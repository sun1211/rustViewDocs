//! The shape tree walk: groups, graphic frames (tables, charts, SmartArt) (`$SRC` `slides/render.ts`).

use std::sync::Arc;

use vd_contracts::{EngineError, RectPt, WarningCode};
use vd_engine_base::color::mix;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path};
use vd_engine_base::scene::{Anchor, FontSpec, ItemKind, Paint, RectItem, SceneItem, TextItem, offset_item};

use super::query::find_desc;
use super::shape::{draw_picture, draw_shape, map_xf, paint_of, read_xfrm, shape_id};
use super::shapes::Placement;
use super::text::{TextProps, draw_text};
use super::theme::{EMU_PER_PT, Fill, fill_of};
use super::{DrawContext, GroupMap, PlacedShape};
use crate::chart::chart_drawing;

/// Groups nested deeper than this are not drawn.
const MAX_GROUP_DEPTH: u32 = 32;

/// A group's mapping from its child space: scale is `ext / chExt`, and the offsets align the origins.
fn group_map(group: &XNode, outer: GroupMap) -> Option<GroupMap> {
    // All four of offset, extent and their child twins are needed
    let xfrm = kid(kid(Some(group), "grpSpPr"), "xfrm");
    let (off, ext) = (kid(xfrm, "off")?, kid(xfrm, "ext")?);
    let (child_off, child_ext) = (kid(xfrm, "chOff")?, kid(xfrm, "chExt")?);
    // A zero child extent counts as one, to keep the scale finite
    let size = |name: &str| num_attr(Some(child_ext), name).filter(|&v| v != 0.0).unwrap_or(1.0);
    let (cw, ch) = (size("cx"), size("cy"));
    let kx = num_attr(Some(ext), "cx").unwrap_or(cw) / cw;
    let ky = num_attr(Some(ext), "cy").unwrap_or(ch) / ch;
    let emu = |n: &XNode, a: &str| num_attr(Some(n), a).unwrap_or(0.0) / EMU_PER_PT;
    Some(GroupMap {
        sx: kx * outer.sx,
        sy: ky * outer.sy,
        ox: outer.ox + (emu(off, "x") - emu(child_off, "x") * kx) * outer.sx,
        oy: outer.oy + (emu(off, "y") - emu(child_off, "y") * ky) * outer.sy,
    })
}

pub(crate) fn draw_tree(
    c: &mut DrawContext<'_, '_>,
    tree: Option<&XNode>,
    map: GroupMap,
    depth: u32,
) -> Result<(), EngineError> {
    if depth > MAX_GROUP_DEPTH {
        return Ok(());
    }
    let deeper = depth.saturating_add(1);
    // Later shapes draw on top
    for node in kids(tree, None) {
        match node.name.as_str() {
            "sp" | "wsp" | "cxnSp" => draw_shape(c, node, map)?,
            "pic" => draw_picture(c, node, map)?,
            "graphicFrame" => draw_frame(c, node, map)?,
            "grpSp" | "wgp" => draw_tree(c, Some(node), group_map(node, map).unwrap_or(map), deeper)?,
            // Markup compatibility: the first choice
            "AlternateContent" => draw_tree(c, kid(Some(node), "Choice").or(Some(node)), map, deeper)?,
            _ => {}
        }
    }
    Ok(())
}

/// The drawing PowerPoint saves beside a SmartArt diagram's data: its part and shape tree.
fn smart_art(c: &mut DrawContext<'_, '_>, data: Option<&XNode>) -> Result<Option<(String, Arc<XNode>)>, EngineError> {
    let Some(ids) = kid(data, "relIds") else { return Ok(None) };
    // The data part names its drawing; else the only drawing of this part
    let dm = c.rel(ids.attr("r:dm").or_else(|| ids.attr("dm")))?.filter(|r| !r.external);
    let data_part = match dm {
        Some(dm) => c.pkg.xml(&dm.target)?,
        None => None,
    };
    let ext = attr(find_desc(data_part.as_deref(), |x| x.name == "dataModelExt"), "relId");
    let by_id = c.rel(ext)?;
    let drawing = match by_id {
        Some(drawing) => Some(drawing),
        None => c.pkg.rels(&c.part)?.into_iter().find(|r| r.kind.ends_with("diagramDrawing") && !r.external),
    };
    // A linked drawing is never fetched
    let Some(drawing) = drawing.filter(|d| !d.external) else { return Ok(None) };
    let root = c.pkg.xml(&drawing.target)?;
    Ok(root.filter(|r| kid(Some(r), "spTree").is_some()).map(|root| (drawing.target, root)))
}

/// The labelled box of an object that cannot be shown.
fn placeholder(c: &mut DrawContext<'_, '_>, rect: RectPt) {
    // A grey box the size of the frame
    let grey = |g: &str| Some(Paint::Color(g.to_owned()));
    let item = RectItem {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
        fill: grey("#f3f3f3"),
        stroke: Some("#bbbbbb".to_owned()),
        stroke_width: Some(0.75),
        ..RectItem::default()
    };
    // The box goes under the label
    c.emit(ItemKind::Rect(item).into());
    // With a centred italic label in the theme body font
    let font = FontSpec { family: c.theme.minor.clone(), size: 12.0, bold: false, italic: true };
    let label = "Object not shown";
    let width = c.fonts.measure(label, &font);
    // Anchored at the middle, so the point is the box centre
    let text = TextItem {
        x: rect.x + rect.w / 2.0,
        y: rect.y + rect.h / 2.0,
        text: label.to_owned(),
        font,
        color: "#666666".to_owned(),
        width,
        underline: false,
        strike: false,
        anchor: Some(Anchor::Middle),
        stretch: None,
        tracking: None,
        underline_style: None,
        underline_color: None,
        rotate: None,
        origin: None,
    };
    c.emit(ItemKind::Text(text).into());
    // The reader reports what it could not show
    c.out.warn(WarningCode::ObjectNotDrawn);
}

/// A chart part, drawn into the frame; false when there is nothing to draw it in.
fn draw_chart(c: &mut DrawContext<'_, '_>, reference: &XNode, rect: RectPt) -> Result<bool, EngineError> {
    // The frame names the chart part by relationship; external ones are not fetched
    let id = reference.attr("r:id").or_else(|| reference.attr("id"));
    let Some(rel) = c.rel(id)?.filter(|r| !r.external) else { return Ok(false) };
    let Some(part) = c.pkg.xml(&rel.target)? else { return Ok(false) };
    if !(rect.w > 4.0 && rect.h > 4.0) {
        return Ok(false);
    }
    // Chart primitives are drawn at the frame origin, then moved into place
    for item in &chart_drawing(&part, rect.w, rect.h).drawing.items {
        c.emit(offset_item(&SceneItem::from(item), rect.x, rect.y));
    }
    Ok(true)
}

/// A graphic frame: table, chart, SmartArt, else a labelled box.
fn draw_frame(c: &mut DrawContext<'_, '_>, frame: &XNode, map: GroupMap) -> Result<(), EngineError> {
    let Some(stored) = read_xfrm(kid(Some(frame), "xfrm")) else { return Ok(()) };
    let at = map_xf(stored, map);
    let rect = RectPt { x: at.x, y: at.y, w: at.w, h: at.h };
    // The frame is a hit target even when its content is a placeholder
    let c_nv_pr = path(Some(frame), &["nvGraphicFramePr", "cNvPr"]);
    let id = shape_id(c_nv_pr);
    let name = attr(c_nv_pr, "name").filter(|n| !n.is_empty()).map(str::to_owned);
    c.shape = Some(id);
    c.place(PlacedShape { shape_id: id, rect, link: None, name, text: None });
    // Graphic data decides what the frame holds
    let data = path(Some(frame), &["graphic", "graphicData"]);
    let done = frame_content(c, data, &at, &stored, (id, map));
    c.shape = None;
    done
}

fn frame_content(
    c: &mut DrawContext<'_, '_>,
    data: Option<&XNode>,
    at: &Placement,
    stored: &Placement,
    (id, map): (u32, GroupMap),
) -> Result<(), EngineError> {
    if let Some(table) = kid(data, "tbl") {
        return draw_table(c, table, at, stored);
    }
    let rect = RectPt { x: at.x, y: at.y, w: at.w, h: at.h };
    // A frame too small for a chart falls through to the placeholder
    if let Some(chart) = kid(data, "chart")
        && draw_chart(c, chart, rect)?
    {
        return Ok(());
    }
    // SmartArt's saved drawing, owned by the frame: one hit area, one animation target
    if let Some((part, root)) = smart_art(c, data)?
        && c.owner.is_none()
    {
        let outer = std::mem::replace(&mut c.part, part);
        c.owner = Some(id);
        let inner = GroupMap { ox: at.x, oy: at.y, sx: map.sx, sy: map.sy };
        let done = draw_tree(c, kid(Some(&root), "spTree"), inner, 1);
        c.part = outer;
        c.owner = None;
        return done;
    }
    // Nothing disappears silently
    placeholder(c, rect);
    Ok(())
}

/// `Array.prototype.slice` bounds: truncated, negative counts from the end.
fn slice_bound(value: f64, len: usize) -> usize {
    // NaN is zero and fractions are dropped, as in JavaScript
    let len_f = f64::from(u32::try_from(len).unwrap_or(u32::MAX));
    let v = if value.is_nan() { 0.0 } else { value.trunc() };
    let v = if v < 0.0 { (len_f + v).max(0.0) } else { v.min(len_f) };
    usize::try_from(vd_engine_base::js::to_u32(v)).unwrap_or(len)
}

/// A table with explicit cell fills, or an approximated table style (accent header, banded rows).
fn draw_table(
    c: &mut DrawContext<'_, '_>,
    table: &XNode,
    at: &Placement,
    stored: &Placement,
) -> Result<(), EngineError> {
    // Column widths follow the placed frame
    let grid: Vec<f64> = kids(kid(Some(table), "tblGrid"), Some("gridCol"))
        .iter()
        .map(|q| (num_attr(Some(q), "w").unwrap_or(0.0) / EMU_PER_PT) * (at.w / stored.w.max(1.0)))
        .collect();
    // Table-level switches pick the approximated style
    let pr = kid(Some(table), "tblPr");
    let first_row = attr(pr, "firstRow") == Some("1");
    let banded = attr(pr, "bandRow") == Some("1");
    let styled = attr(pr, "tableStyleId").is_some_and(|s| !s.is_empty()) || first_row;
    let accent = c.theme.colors.get("accent1").cloned().unwrap_or_else(|| "#4472c4".to_owned());
    // The column at a position that may be fractional or past either end
    let column = |i: f64| {
        let whole = i >= 0.0 && i.fract() == 0.0;
        let at = usize::try_from(vd_engine_base::js::to_u32(i)).ok().filter(|_| whole);
        at.and_then(|i| grid.get(i)).copied().unwrap_or(0.0)
    };
    let mut y = at.y;
    // Rows stack downward at heights scaled with the frame
    for (ri, tr) in kids(Some(table), Some("tr")).into_iter().enumerate() {
        let h = (num_attr(Some(tr), "h").unwrap_or(370_840.0) / EMU_PER_PT) * (at.h / stored.h.max(1.0));
        let mut x = at.x;
        let mut col = 0.0;
        for tc in kids(Some(tr), Some("tc")) {
            let span = num_attr(Some(tc), "gridSpan").unwrap_or(1.0);
            // A cell swallowed by a merge draws nothing
            if tc.attr("hMerge") == Some("1") || tc.attr("vMerge") == Some("1") {
                col += 1.0;
                x += column(col - 1.0);
                continue;
            }
            // A spanning cell is as wide as the columns it covers
            let from = slice_bound(col, grid.len());
            let to = slice_bound(col + span, grid.len());
            let w: f64 = grid.get(from..to).unwrap_or_default().iter().fold(0.0, |a, b| a + b);
            col += span;
            // An explicit fill wins over the style
            let explicit = fill_of(kid(Some(tc), "tcPr"), c.theme, None);
            let header = first_row && ri == 0;
            let style_fill = match () {
                () if !styled => None,
                () if header => Some(accent.clone()),
                () if banded => Some(mix(&accent, "#ffffff", if ri % 2 == 0 { 0.9 } else { 0.8 })),
                () => None,
            };
            let fill = match explicit {
                Some(Fill::None) => None,
                _ => paint_of(explicit.as_ref()).or(style_fill.map(Paint::Color)),
            };
            // Every cell has a thin grey border
            let cell = RectItem {
                x,
                y,
                w,
                h,
                fill,
                stroke: Some("#999999".to_owned()),
                stroke_width: Some(0.5),
                ..RectItem::default()
            };
            c.emit(ItemKind::Rect(cell).into());
            if let Some(tx) = kid(Some(tc), "txBody") {
                // Header text is bold white on the accent colour unless the cell has its own fill
                let mut defaults = TextProps { size: Some(14.0), ..TextProps::default() };
                if header && explicit.is_none() {
                    (defaults.bold, defaults.color) = (Some(true), Some("#ffffff".to_owned()));
                }
                draw_text(c, tx, None, RectPt { x, y, w, h }, true, defaults)?;
            }
            x += w;
        }
        y += h;
    }
    Ok(())
}
