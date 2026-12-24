//! Draws the cells in view: fills, gridlines, text, borders, charts and pictures, headings and the selection. Which cells
//! are in view, how wide they are and where text runs over is for `vd-grid-view` to say; this file only draws.
// Ported: $SRC packages/ui-dom/src/viewers/sheet-painter.ts

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
    TextureHandle, pos2, vec2,
};
use vd_contracts::{
    AppTheme, BorderEdge, CellRange, CellView, RectCss, SheetPicture, Sparkline, SparklineKind, StyleRecord,
};
use vd_doc_rules::a1::{col_label, range_contains};
use vd_grid_view::metrics::{GridMetrics, GridViewport};
use vd_grid_view::selection::SheetSelection;
use vd_grid_view::text_layout::{HorizontalAlign, effective_align, overflow_columns, should_show_hashes};
use vd_ui_kit::fonts::medium;
use vd_ui_kit::painter::{Picture, fit_rect, paint_picture, snap_to_pixel};
use vd_ui_kit::style::app::{
    ACTIVE_OUTLINE, BORDER_THICK, BORDER_THIN, CELL_FONT_PT, CELL_INDENT, CELL_LINE, CELL_PX_PER_PT, CELL_TEXT_EDGE,
    CELL_TEXT_INSET, CELL_TEXT_ROOM, CELL_UNDERLINE, DATA_BAR_INSET, DATA_BAR_OPACITY, HEADING_FONT, LEAST_LENGTH,
    SELECTION_OPACITY, SPARKLINE_GAP, SPARKLINE_INSET, SPARKLINE_WIDTH,
};
use vd_ui_kit::theme::{ColorToken, DEVICE_PIXEL};

use crate::{SheetData, Tiles};

/// The cells that the search found on this sheet, by row and column.
#[derive(Clone, Copy, Debug)]
pub struct Marks<'a> {
    pub hits: &'a BTreeSet<(u32, u32)>,
    pub current: Option<(u32, u32)>,
}

/// Where the cells are read.
#[derive(Clone, Copy)]
pub(super) struct Cells<'a> {
    pub tiles: &'a Tiles,
    pub doc: vd_contracts::DocId,
    pub sheet: u32,
}

impl<'a> Cells<'a> {
    fn at(&self, row: u32, col: u32) -> Option<&'a CellView> {
        self.tiles.cell(self.doc, self.sheet, row, col)
    }
}

/// Everything that one frame draws from.
pub(super) struct SheetPaint<'a> {
    pub painter: &'a Painter,
    /// The grid on the screen, its headings included.
    pub area: Rect,
    /// The part of the sheet in view, in CSS px of the sheet.
    pub view: GridViewport,
    pub zoom: f64,
    pub data: &'a SheetData,
    pub cells: Cells<'a>,
    pub texture: &'a dyn Fn(SheetPicture) -> Option<&'a TextureHandle>,
    pub theme: AppTheme,
    pub show_gridlines: bool,
    pub selection: SheetSelection,
    pub marks: Marks<'a>,
}

/// A colour of the document; one that cannot be read is no colour.
fn color(hex: &str) -> Option<Color32> {
    Color32::from_hex(hex).ok()
}

impl SheetPaint<'_> {
    fn metrics(&self) -> &GridMetrics {
        &self.data.metrics
    }

    fn token(&self, token: ColorToken) -> Color32 {
        token.color32(self.theme)
    }

    /// Sheet px to screen px, for a length.
    fn len(&self, css: f64) -> f32 {
        (css * self.zoom) as f32
    }

    /// A corner on the whole device pixel nearest to it. Neighbours that touch share their corners, so they keep touching.
    fn corner(&self, x: f64, y: f64) -> Pos2 {
        let at = self.area.min + vec2(self.len(x), self.len(y));
        snap_to_pixel(at, self.painter.pixels_per_point())
    }

    fn rect(&self, at: RectCss) -> Rect {
        Rect::from_min_max(self.corner(at.x, at.y), self.corner(at.x + at.w, at.y + at.h))
    }

    /// One CSS px of the sheet, and a device pixel at least.
    fn hairline(&self) -> f32 {
        let scale = self.painter.pixels_per_point();
        (self.zoom as f32 * scale).round().max(DEVICE_PIXEL) / scale
    }

    /// Frozen columns stay where they are, the others follow the scroll.
    fn x_of(&self, col: u32) -> f64 {
        let scrolled = if col < self.metrics().freeze_cols() { 0.0 } else { self.view.scroll_x_css };
        self.metrics().row_header_width_css() + self.metrics().col_x(col) - scrolled
    }

    fn y_of(&self, row: u32) -> f64 {
        let scrolled = if row < self.metrics().freeze_rows() { 0.0 } else { self.view.scroll_y_css };
        self.metrics().col_header_height_css() + self.metrics().row_y(row) - scrolled
    }

    /// A cell on the screen; a merge has its place in its first cell, the others are empty.
    fn cell_rect(&self, row: u32, col: u32) -> RectCss {
        let RectCss { w, h, .. } = self.metrics().cell_rect(row, col);
        RectCss { x: self.x_of(col), y: self.y_of(row), w, h }
    }

    fn style(&self, cell: &CellView) -> Option<&StyleRecord> {
        self.data.styles.get(cell.style_id as usize)
    }

    /// The colour behind a cell. A search mark wins over a conditional format, and that over the cell's own.
    fn fill_of(&self, cell: &CellView) -> Option<Color32> {
        // 1. Found by the search
        let at = (cell.row, cell.col);
        if self.marks.current == Some(at) {
            return Some(self.token(ColorToken::HitCurrent));
        }
        if self.marks.hits.contains(&at) {
            return Some(self.token(ColorToken::Hit));
        }
        // 2. A colour scale, a rule, the style
        let by_rule = cell.cf.as_ref().and_then(|cf| cf.scale_fill.as_deref().or(cf.fill.as_deref()));
        by_rule.or_else(|| self.style(cell)?.fill.as_deref()).and_then(color)
    }

    /// The four parts of the grid with the cells in them: the scrolling one first, for the frozen ones lie over it.
    fn regions(&self) -> Vec<(Rect, CellRange)> {
        let metrics = self.metrics();
        let (left, top) = (metrics.row_header_width_css(), metrics.col_header_height_css());
        // Where the frozen cells end
        let split =
            self.corner(left + metrics.col_x(metrics.freeze_cols()), top + metrics.row_y(metrics.freeze_rows()));
        let start = self.corner(left, top);
        let body = (Rect::from_min_max(split, self.area.max), metrics.visible_range(&self.view));
        let frozen = metrics.frozen_ranges(&self.view).into_iter().map(|range| {
            // Rows above the split, columns left of it, or the corner
            let is_top = range.last_row < metrics.freeze_rows();
            let is_left = range.last_col < metrics.freeze_cols();
            let min = pos2(if is_left { start.x } else { split.x }, if is_top { start.y } else { split.y });
            let end = self.area.max;
            let max = pos2(if is_left { split.x } else { end.x }, if is_top { split.y } else { end.y });
            (Rect::from_min_max(min, max), range)
        });
        std::iter::once(body).chain(frozen).collect()
    }

    fn clipped(&self, clip: Rect) -> Painter {
        // A window smaller than the frozen part leaves nothing of the others
        let clip = Rect::from_min_max(clip.min, clip.max.max(clip.min));
        self.painter.with_clip_rect(clip.intersect(self.painter.clip_rect()))
    }
}

/// The whole grid. Answers the places of the headings only through the pixels: nothing here takes a click.
pub(super) fn paint_sheet(p: &SheetPaint<'_>) {
    p.painter.rect_filled(p.area, CornerRadius::ZERO, p.token(ColorToken::Page));
    let regions = p.regions();
    for (clip, range) in &regions {
        // What scrolls under a frozen strip is covered by it
        let painter = p.clipped(*clip);
        painter.rect_filled(*clip, CornerRadius::ZERO, p.token(ColorToken::Page));
        paint_region(p, &painter, *range);
    }
    // Charts and pictures scroll with the body
    if let Some((clip, _)) = regions.first() {
        paint_objects(p, &p.clipped(*clip));
    }
    paint_sparklines(p, &regions);
    paint_selection(p);
    if p.metrics().geometry().show_headings {
        paint_headings(p);
    }
}

/// The cells of one part. Fills come first and gridlines over them, then text and borders.
fn paint_region(p: &SheetPaint<'_>, painter: &Painter, range: CellRange) {
    let merges: Vec<CellRange> = p.metrics().merges_in(range).collect();
    // Cells below a merge are not seen, and hidden rows and columns have no room
    let single = |cell: &&CellView| {
        let at = p.cell_rect(cell.row, cell.col);
        at.w > 0.0 && at.h > 0.0 && !merges.iter().any(|merge| range_contains(merge, cell.row, cell.col))
    };
    let cells: Vec<&CellView> = p.cells.tiles.cells_in(p.cells.doc, p.cells.sheet, range).filter(single).collect();
    // All fills before any line or text
    for cell in &cells {
        if let Some(fill) = p.fill_of(cell) {
            painter.rect_filled(p.rect(p.cell_rect(cell.row, cell.col)), CornerRadius::ZERO, fill);
        }
    }
    if p.show_gridlines {
        paint_gridlines(p, painter, range);
    }
    // A merge covers the lines between its cells, also when its first cell is out of view
    let anchors: Vec<&CellView> = merges.iter().filter_map(|m| p.cells.at(m.first_row, m.first_col)).collect();
    // Then its own box over the lines
    for merge in &merges {
        paint_merge(p, painter, *merge);
    }
    for cell in cells.into_iter().chain(anchors) {
        let at = p.cell_rect(cell.row, cell.col);
        paint_cell(p, painter, cell, at);
        if let Some(style) = p.style(cell) {
            paint_borders(p, painter, style, at);
        }
    }
}

/// A line at the right edge of each column and at the lower edge of each row.
fn paint_gridlines(p: &SheetPaint<'_>, painter: &Painter, range: CellRange) {
    let (metrics, line, ink) = (p.metrics(), p.hairline(), p.token(ColorToken::Gridline));
    // As long as the cells in view
    let from = p.corner(p.x_of(range.first_col), p.y_of(range.first_row));
    let to = p.corner(
        p.x_of(range.last_col) + metrics.col_w(range.last_col),
        p.y_of(range.last_row) + metrics.row_h(range.last_row),
    );
    // Inside its own cell, so the fill of the next one does not touch it
    for col in (range.first_col..=range.last_col).filter(|col| metrics.col_w(*col) > 0.0) {
        let right = p.corner(p.x_of(col) + metrics.col_w(col), 0.0).x;
        painter.rect_filled(Rect::from_min_max(pos2(right - line, from.y), pos2(right, to.y)), CornerRadius::ZERO, ink);
    }
    for row in (range.first_row..=range.last_row).filter(|row| metrics.row_h(*row) > 0.0) {
        let bottom = p.corner(0.0, p.y_of(row) + metrics.row_h(row)).y;
        let line = Rect::from_min_max(pos2(from.x, bottom - line), pos2(to.x, bottom));
        painter.rect_filled(line, CornerRadius::ZERO, ink);
    }
}

/// The box of a merge, over the gridlines of its cells.
fn paint_merge(p: &SheetPaint<'_>, painter: &Painter, merge: CellRange) {
    // All its rows or columns may be hidden
    let rect = p.rect(p.cell_rect(merge.first_row, merge.first_col));
    if !rect.is_positive() {
        return;
    }
    // Its first cell says how it looks
    let fill = p.cells.at(merge.first_row, merge.first_col).and_then(|cell| p.fill_of(cell));
    painter.rect_filled(rect, CornerRadius::ZERO, fill.unwrap_or(p.token(ColorToken::Page)));
    if p.show_gridlines {
        paint_edges(p, painter, rect, p.token(ColorToken::Gridline));
    }
}

/// Lines inside the right and the lower edge of a box.
fn paint_edges(p: &SheetPaint<'_>, painter: &Painter, rect: Rect, ink: Color32) {
    let line = p.hairline();
    painter.rect_filled(rect.with_min_x(rect.right() - line), CornerRadius::ZERO, ink);
    painter.rect_filled(rect.with_min_y(rect.bottom() - line), CornerRadius::ZERO, ink);
}

/// The font of a cell in the size it is seen in. The fonts of the file are not looked for: `$SRC` falls back to that of
/// the app as well.
fn format_of(p: &SheetPaint<'_>, style: Option<&StyleRecord>, ink: Color32) -> TextFormat {
    // Points to whole CSS px, then the zoom
    let font = style.map(|style| &style.font);
    let px = (font.map_or(CELL_FONT_PT, |font| font.size) * CELL_PX_PER_PT).round();
    let family = if font.is_some_and(|font| font.bold) { medium() } else { FontFamily::Proportional };
    // Slanted, as the app font has no italic letters
    TextFormat {
        italics: font.is_some_and(|font| font.italic),
        ..TextFormat::simple(FontId::new(p.len(px), family), ink)
    }
}

/// One line. A line break inside a cell that does not wrap is a space, as on a canvas.
fn line_of(painter: &Painter, text: &str, format: TextFormat) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(&text.replace(['\n', '\r'], " "), 0.0, format);
    painter.layout_job(job)
}

/// The data bar and the text of a cell.
fn paint_cell(p: &SheetPaint<'_>, painter: &Painter, cell: &CellView, at: RectCss) {
    // 1. A bar as long as its value, behind the text
    if let Some(bar) = cell.cf.as_ref().and_then(|cf| cf.bar.as_ref()) {
        let (w, h) = (at.w - DATA_BAR_INSET * 2.0, at.h - DATA_BAR_INSET * 2.0);
        let bar_rect =
            RectCss { x: at.x + DATA_BAR_INSET, y: at.y + DATA_BAR_INSET, w: (w * bar.frac).max(LEAST_LENGTH), h };
        let ink = color(&bar.color).unwrap_or(Color32::TRANSPARENT).gamma_multiply(DATA_BAR_OPACITY);
        painter.rect_filled(p.rect(bar_rect), CornerRadius::ZERO, ink);
    }
    if cell.text.is_empty() || cell.cf.as_ref().is_some_and(|cf| cf.hide_value == Some(true)) {
        return;
    }
    // 2. The colour: of a rule, of the number format, of the style
    let style = p.style(cell);
    let by_rule = cell.cf.as_ref().and_then(|cf| cf.font_color.as_deref());
    let ink = by_rule.or(cell.color.as_deref()).or(style.map(|style| &*style.font.color)).and_then(color);
    let format = format_of(p, style, ink.unwrap_or(p.token(ColorToken::PageInk)));
    let align = effective_align(cell, style.map_or("general", |style| &style.align.h));
    // 3. Wrapped inside its cell, or one line
    if style.is_some_and(|style| style.align.wrap) {
        paint_wrapped(p, painter, &cell.text, format, align, at);
        return;
    }
    paint_line(p, painter, cell, format, align, at);
}

/// Words wrapped to the width of the cell. A block that fits stands in the middle of the height, others begin at the top.
fn paint_wrapped(
    p: &SheetPaint<'_>,
    painter: &Painter,
    text: &str,
    format: TextFormat,
    align: HorizontalAlign,
    at: RectCss,
) {
    // Lines of one height, whatever the font says
    let mut job = LayoutJob::default();
    job.append(text, 0.0, TextFormat { line_height: Some(p.len(CELL_LINE)), ..format });
    job.wrap.max_width = p.len((at.w - CELL_TEXT_INSET * 2.0).max(LEAST_LENGTH));
    // The place of the block is that of its aligned side
    let x = match align {
        HorizontalAlign::Left => at.x + CELL_TEXT_INSET,
        HorizontalAlign::Center => at.x + at.w / 2.0,
        HorizontalAlign::Right => at.x + at.w - CELL_TEXT_INSET,
    };
    job.halign = match align {
        HorizontalAlign::Left => Align::LEFT,
        HorizontalAlign::Center => Align::Center,
        HorizontalAlign::Right => Align::RIGHT,
    };
    // The rest of a text that is too high is cut
    let galley = painter.layout_job(job);
    let rect = p.rect(at);
    let top = rect.top() + ((rect.height() - galley.size().y) / 2.0).max(0.0);
    painter.with_clip_rect(rect.intersect(painter.clip_rect())).galley(
        pos2(p.corner(x, 0.0).x, top),
        galley,
        Color32::PLACEHOLDER,
    );
}

/// One line: cut at the edges of its cell, or running over the empty cells after it.
fn paint_line(
    p: &SheetPaint<'_>,
    painter: &Painter,
    cell: &CellView,
    format: TextFormat,
    align: HorizontalAlign,
    at: RectCss,
) {
    let mut galley = line_of(painter, &cell.text, format.clone());
    let width = f64::from(galley.size().x) / p.zoom;
    // A number that does not fit shows hashes: a part of it would be another number
    let room = at.w - CELL_TEXT_ROOM;
    if should_show_hashes(cell, width, room) {
        let hash = f64::from(line_of(painter, "#", format.clone()).size().x) / p.zoom;
        let count = ((room / hash.max(LEAST_LENGTH)).floor() as usize).max(1);
        galley = line_of(painter, &"#".repeat(count), format.clone());
    }
    let is_empty = |row, col| p.cells.at(row, col).is_none_or(|cell| cell.text.is_empty());
    let over = match align {
        HorizontalAlign::Left => overflow_columns(p.metrics(), cell.row, cell.col, width + CELL_TEXT_ROOM, is_empty),
        HorizontalAlign::Center | HorizontalAlign::Right => 0,
    };
    // Beside a merge the cell itself is wider than its column
    let over_width = p.metrics().col_x(cell.col + over + 1) - p.metrics().col_x(cell.col);
    let clip = p.rect(RectCss { w: at.w.max(if over > 0 { over_width } else { 0.0 }), ..at });
    let style = p.style(cell);
    // The middle of the line
    let y = match style.map(|style| &*style.align.v) {
        Some("top") => at.y + CELL_TEXT_EDGE,
        Some("bottom") | None => at.y + at.h - CELL_TEXT_EDGE,
        Some(_) => at.y + at.h / 2.0,
    };
    // Only the left side is indented
    let indent = style.map_or(0.0, |style| style.align.indent) * CELL_INDENT;
    let left = match align {
        HorizontalAlign::Left => p.corner(at.x + CELL_TEXT_INSET + indent, 0.0).x,
        HorizontalAlign::Center => p.corner(at.x + at.w / 2.0, 0.0).x - galley.size().x / 2.0,
        HorizontalAlign::Right => p.corner(at.x + at.w - CELL_TEXT_INSET, 0.0).x - galley.size().x,
    };
    let middle = p.corner(0.0, y).y;
    let painter = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    let (size, ink) = (galley.size(), format.color);
    painter.galley(pos2(left, middle - size.y / 2.0), galley, Color32::PLACEHOLDER);
    // Lines under and through the text
    let font = style.map(|style| &style.font);
    let under = font.is_some_and(|font| !font.underline.is_empty() && font.underline != "none");
    let through = font.is_some_and(|font| font.strike);
    let lines = [under.then(|| middle + p.len(CELL_UNDERLINE)), through.then_some(middle)];
    for top in lines.into_iter().flatten() {
        let line = Rect::from_min_size(pos2(left, top), vec2(size.x, p.hairline()));
        painter.rect_filled(line, CornerRadius::ZERO, ink);
    }
}

/// How thick a border is, in CSS px; `None` when there is none.
fn border_width(edge: &BorderEdge) -> Option<f64> {
    // Other names are kinds of thin lines
    match &*edge.style {
        "none" => None,
        "thick" | "double" | "medium" => Some(BORDER_THICK),
        _ => Some(BORDER_THIN),
    }
}

/// Horizontal borders grow downwards from their line, vertical ones to the right.
fn paint_borders(p: &SheetPaint<'_>, painter: &Painter, style: &StyleRecord, at: RectCss) {
    let borders = &style.borders;
    let edge = |edge: &Option<BorderEdge>, place: &dyn Fn(f64) -> RectCss| {
        let Some((width, ink)) = edge.as_ref().and_then(|edge| Some((border_width(edge)?, color(&edge.color)?))) else {
            return;
        };
        let rect = p.rect(place(width));
        // Never thinner than a device pixel
        let size = rect.size().max(vec2(p.hairline(), p.hairline()));
        painter.rect_filled(Rect::from_min_size(rect.min, size), CornerRadius::ZERO, ink);
    };
    // Each one lies on the edge of its cell
    edge(&borders.top, &|h| RectCss { h, ..at });
    edge(&borders.bottom, &|h| RectCss { y: at.y + at.h - BORDER_THIN, h, ..at });
    edge(&borders.left, &|w| RectCss { w, ..at });
    edge(&borders.right, &|w| RectCss { x: at.x + at.w - BORDER_THIN, w, ..at });
}

/// Charts and pictures that are drawn already.
fn paint_objects(p: &SheetPaint<'_>, painter: &Painter) {
    // They have places in the sheet and scroll with it
    let (dx, dy) = (
        p.metrics().row_header_width_css() - p.view.scroll_x_css,
        p.metrics().col_header_height_css() - p.view.scroll_y_css,
    );
    let charts = (0..).zip(&p.data.objects.charts).map(|(at, chart)| (SheetPicture::Chart(at), chart.rect));
    let images = (0..).zip(&p.data.objects.images).map(|(at, image)| (SheetPicture::Image(at), image.rect));
    for (picture, rect) in charts.chain(images) {
        let Some(texture) = (p.texture)(picture) else { continue };
        let area = p.rect(RectCss { x: rect.x + dx, y: rect.y + dy, ..rect });
        // Pixel by pixel when it was drawn for this scale
        let rect = fit_rect(texture, area, painter.pixels_per_point());
        paint_picture(painter, Picture { texture, rect }, CornerRadius::ZERO);
    }
}

/// Sparklines lie in their cells, so each is drawn in the part of the grid that has the cell.
fn paint_sparklines(p: &SheetPaint<'_>, regions: &[(Rect, CellRange)]) {
    for (clip, range) in regions {
        // Cut where the frozen cells begin
        let painter = p.clipped(*clip);
        // One without values draws nothing
        let inside = |line: &&Sparkline| range_contains(range, line.row, line.col) && !line.values.is_empty();
        for line in p.data.objects.sparklines.iter().filter(inside) {
            paint_sparkline(p, &painter, line, p.cell_rect(line.row, line.col));
        }
    }
}

/// The values between the least and the greatest of them, over the whole cell.
fn paint_sparkline(p: &SheetPaint<'_>, painter: &Painter, line: &Sparkline, at: RectCss) {
    let Some(ink) = color(&line.color).filter(|_| at.w > 0.0 && at.h > 0.0) else { return };
    let least = line.values.iter().copied().fold(f64::INFINITY, f64::min);
    let most = line.values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Equal values stand on the base line
    let span = if most > least { most - least } else { LEAST_LENGTH };
    let (w, h) = (at.w - SPARKLINE_INSET * 2.0, at.h - SPARKLINE_INSET * 2.0);
    let (left, bottom) = (at.x + SPARKLINE_INSET, at.y + at.h - SPARKLINE_INSET);
    let count = line.values.len() as f64;
    // A line has one step less than points
    let steps = if line.kind == SparklineKind::Line { count - LEAST_LENGTH } else { count };
    let step = w / steps.max(LEAST_LENGTH);
    let height = |value: f64| (value - least) / span * h;
    let placed = (0u32..).zip(&line.values).map(|(at, value)| (left + f64::from(at) * step, *value));
    if line.kind == SparklineKind::Line {
        let point = |(x, value): (f64, f64)| p.area.min + vec2(p.len(x), p.len(bottom - height(value)));
        painter.add(Shape::line(placed.map(point).collect(), Stroke::new(p.len(SPARKLINE_WIDTH), ink)));
        return;
    }
    let (middle, half) = (at.y + at.h / 2.0, h / 2.0);
    for (x, value) in placed {
        let w = (step - SPARKLINE_GAP).max(LEAST_LENGTH);
        let bar = match line.kind {
            // Wins above the middle, losses below it
            SparklineKind::Winloss if value >= 0.0 => RectCss { x, y: middle - half, w, h: half },
            SparklineKind::Winloss => RectCss { x, y: middle, w, h: half },
            // The least one is still seen as a line
            _ => RectCss { x, y: bottom - height(value), w, h: height(value) + LEAST_LENGTH },
        };
        painter.rect_filled(p.rect(bar), CornerRadius::ZERO, ink);
    }
}

/// The wash over the selected cells and the outline of the active one, below the headings.
fn paint_selection(p: &SheetPaint<'_>) {
    let (metrics, accent) = (p.metrics(), p.token(ColorToken::Accent));
    let SheetSelection { active, range } = p.selection;
    let painter = p.clipped(p.area);
    if range.first_row != range.last_row || range.first_col != range.last_col {
        let from = p.corner(p.x_of(range.first_col), p.y_of(range.first_row));
        let to = p.corner(
            p.x_of(range.last_col) + metrics.col_w(range.last_col),
            p.y_of(range.last_row) + metrics.row_h(range.last_row),
        );
        // Text below keeps its contrast
        painter.rect_filled(Rect::from_min_max(from, to), CornerRadius::ZERO, accent.gamma_multiply(SELECTION_OPACITY));
    }
    // Around a whole merge
    let rect = p.rect(p.cell_rect(active.row, active.col));
    painter.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(p.len(ACTIVE_OUTLINE), accent), StrokeKind::Inside);
}

/// Letters over the columns, numbers beside the rows. Those of the selection are tinted.
fn paint_headings(p: &SheetPaint<'_>) {
    // 1. Both strips, over everything that scrolled below them
    let (metrics, body) = (p.metrics(), p.metrics().visible_range(&p.view));
    let (width, height) = (metrics.row_header_width_css(), metrics.col_header_height_css());
    let corner = Rect::from_min_max(p.area.min, p.corner(width, height));
    let strip = p.token(ColorToken::Sidebar);
    let (across, down) = (p.area.with_max_y(corner.bottom()), p.area.with_max_x(corner.right()));
    for rect in [across, down] {
        p.painter.rect_filled(rect, CornerRadius::ZERO, strip);
    }
    let selected = p.selection.range;
    // 2. Letters: what scrolls first, the frozen ones over it
    let split = p.corner(width + metrics.col_x(metrics.freeze_cols()), height + metrics.row_y(metrics.freeze_rows()));
    let cols =
        [(body.first_col.max(metrics.freeze_cols())..=body.last_col, split.x), (frozen(metrics.freeze_cols()), 0.0)];
    for (cols, left) in cols {
        let painter = p.clipped(across.with_min_x(left.max(corner.right())));
        for col in cols.filter(|col| metrics.col_w(*col) > 0.0) {
            let at = RectCss { x: p.x_of(col), y: 0.0, w: metrics.col_w(col), h: height };
            let is_selected = (selected.first_col..=selected.last_col).contains(&col);
            paint_heading(p, &painter, &col_label(col), at, is_selected);
        }
    }
    // 3. Numbers, in the same order
    let rows =
        [(body.first_row.max(metrics.freeze_rows())..=body.last_row, split.y), (frozen(metrics.freeze_rows()), 0.0)];
    for (rows, top) in rows {
        let painter = p.clipped(down.with_min_y(top.max(corner.bottom())));
        for row in rows.filter(|row| metrics.row_h(*row) > 0.0) {
            let at = RectCss { x: 0.0, y: p.y_of(row), w: width, h: metrics.row_h(row) };
            let is_selected = (selected.first_row..=selected.last_row).contains(&row);
            paint_heading(p, &painter, &(row + 1).to_string(), at, is_selected);
        }
    }
    // 4. The corner between both
    p.painter.rect_filled(corner, CornerRadius::ZERO, strip);
    paint_edges(p, p.painter, corner, p.token(ColorToken::Border));
}

/// The first `count` rows or columns; an empty range for none.
#[expect(clippy::reversed_empty_ranges, reason = "a range type that both sides share")]
fn frozen(count: u32) -> std::ops::RangeInclusive<u32> {
    count.checked_sub(1).map_or(1..=0, |last| 0..=last)
}

fn paint_heading(p: &SheetPaint<'_>, painter: &Painter, label: &str, at: RectCss, is_selected: bool) {
    // Tinted when its row or column is selected
    let rect = p.rect(at);
    let ink = p.token(if is_selected { ColorToken::Accent } else { ColorToken::TextMuted });
    if is_selected {
        painter.rect_filled(rect, CornerRadius::ZERO, p.token(ColorToken::AccentTint));
    }
    // In the middle of its box
    let galley = line_of(painter, label, TextFormat::simple(FontId::new(p.len(HEADING_FONT), medium()), ink));
    painter.galley(rect.center() - galley.size() / 2.0, galley, Color32::PLACEHOLDER);
    paint_edges(p, painter, rect, p.token(ColorToken::Border));
}
