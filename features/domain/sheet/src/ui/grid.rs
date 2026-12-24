//! The grid in its scrolling room: what is in view, the pointer and the keys over it, and the pictures as textures.
// Ported: $SRC packages/ui-dom/src/viewers/{sheet-viewer.tsx,object-images.ts}

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{Event, EventFilter, Key, Modifiers, Rect, Response, TextureHandle, Ui, Vec2, vec2};
use serde_json::json;
use vd_contracts::{CellRange, LinkTarget, SheetPicture};
use vd_grid_view::metrics::GridViewport;
use vd_grid_view::selection::{
    CellAddress, MoveKey, extend_selection, focus_cell, move_cell, scroll_to_reveal, select_cell,
};
use vd_kernel::CommandRequest;
use vd_ui_kit::Intents;
use vd_ui_kit::grid_area::{GridArea, render_grid_area, render_sheet_note};
use vd_ui_kit::painter::upload;
use vd_ui_kit::style::app::{LEAST_LENGTH, NO_ZOOM, PAGE_KEEP_ROWS};
use vd_ui_kit::theme::ColorToken;
use vd_ui_kit::widgets::Look;
use vd_viewer_model::links::parse_sheet_location;

use super::painter::{Cells, SheetPaint, paint_sheet};
use super::{SheetParts, SheetScreenVm};
use crate::{DrawnPicture, LookParams, Select, SelectParams, SheetData, SheetView, Tiles};

/// Empty lines after the last cell that is used, as in `$SRC`.
const EXTRA_ROWS: u32 = 20;
const EXTRA_COLS: u32 = 5;

/// What the window remembers about the grid of one workbook.
#[derive(Default)]
pub(super) struct GridUi {
    sheet: Option<u32>,
    /// The place in the sheet and the room for it, in CSS px of the sheet.
    scroll: (f64, f64),
    room: (f64, f64),
    zoom: f64,
    /// A key moved the place, which the scroll area does not know yet.
    is_moved: bool,
    /// The sheet and the jump of the press that a drag began with.
    drag: Option<(Option<u32>, u64)>,
    /// The last jump that was followed.
    revealed: u64,
    /// What was told about the cells in view.
    looked: Option<LookParams>,
    /// The pictures on the graphics card, and where they came from.
    drawn: Arc<BTreeMap<SheetPicture, DrawnPicture>>,
    textures: BTreeMap<SheetPicture, TextureHandle>,
}

/// The keys that move the active cell.
fn move_key(key: Key) -> Option<MoveKey> {
    // By one cell
    Some(match key {
        Key::ArrowUp => MoveKey::ArrowUp,
        Key::ArrowDown => MoveKey::ArrowDown,
        Key::ArrowLeft => MoveKey::ArrowLeft,
        Key::ArrowRight => MoveKey::ArrowRight,
        // The rest go further than one cell
        Key::PageUp => MoveKey::PageUp,
        Key::PageDown => MoveKey::PageDown,
        Key::Home => MoveKey::Home,
        Key::End => MoveKey::End,
        _ => return None,
    })
}

/// Takes the presses of those keys out of the input, so that nothing else follows them.
fn take_moves(ui: &Ui, grid: &Response) -> Vec<(MoveKey, Modifiers)> {
    if !grid.has_focus() {
        return Vec::new();
    }
    // Else `egui` would move the focus to another widget
    let filter = EventFilter { vertical_arrows: true, horizontal_arrows: true, ..EventFilter::default() };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(grid.id, filter));
    // In the order they were pressed
    let mut moves = Vec::new();
    ui.input_mut(|input| {
        input.events.retain(|event| {
            let Event::Key { key, pressed: true, modifiers, .. } = event else { return true };
            let Some(key) = move_key(*key) else { return true };
            moves.push((key, *modifiers));
            false
        });
    });
    moves
}

/// The link target that `links` understands: an internal one names a cell, others are URLs.
fn link_target(target: &str, is_internal: bool) -> LinkTarget {
    // `links` checks the address
    if !is_internal {
        return LinkTarget::Url { url: target.to_owned() };
    }
    // A bare reference stays on this sheet, which an empty name says
    match parse_sheet_location(target) {
        Some(place) => LinkTarget::Cell { sheet: place.sheet, reference: place.reference },
        None => LinkTarget::Cell { sheet: String::new(), reference: target.to_owned() },
    }
}

/// What the pointer finds in the grid.
struct Pointed<'a> {
    data: &'a SheetData,
    response: &'a Response,
    place: GridViewport,
    zoom: f64,
}

impl Pointed<'_> {
    /// The cell under the pointer; `None` over the headings.
    fn cell(&self, ui: &Ui) -> Option<CellAddress> {
        // Also outside of the grid while a drag goes on
        let at = ui.input(|input| input.pointer.interact_pos())? - self.response.rect.min;
        let (x, y) = (f64::from(at.x) / self.zoom, f64::from(at.y) / self.zoom);
        self.data.metrics.hit_test(&self.place, x, y).map(|(row, col)| CellAddress { row, col })
    }

    /// The button went down over the grid. A fast click has its release in the same frame.
    fn is_pressed(&self, ui: &Ui) -> bool {
        ui.input(|input| input.pointer.any_pressed())
            && (self.response.is_pointer_button_down_on() || self.response.clicked())
    }

    /// Whether the button went down with Shift. The event says it: a fast click has let go of the key in the same frame.
    fn is_extending(ui: &Ui) -> bool {
        // Any press counts: there is one button that selects
        let is_press = |event: &Event| match event {
            Event::PointerButton { pressed, modifiers, .. } => *pressed && modifiers.shift,
            _ => false,
        };
        ui.input(|input| input.events.iter().any(is_press))
    }

    /// The pointer moved while the button that was pressed here is still down.
    fn is_dragged(&self, ui: &Ui) -> bool {
        self.response.is_pointer_button_down_on() && ui.input(|input| input.pointer.is_moving())
    }

    /// The comment of the cell under the pointer, with its author.
    fn note(&self, ui: &Ui) -> Option<String> {
        // The pointer may be over a bar or a popover
        if !self.response.contains_pointer() {
            return None;
        }
        let cell = self.cell(ui)?;
        let comment = self.data.objects.comments.iter().find(|note| (note.row, note.col) == (cell.row, cell.col))?;
        // Many programs leave the author out
        let author = comment.author.as_deref().filter(|author| !author.is_empty());
        Some(author.map_or_else(|| comment.text.clone(), |author| format!("{author}: {}", comment.text)))
    }
}

impl GridUi {
    /// The grid, and everything that happens in it.
    pub(super) fn render_grid(
        &mut self,
        ui: &mut Ui,
        look: Look,
        vm: &SheetScreenVm,
        parts: SheetParts<'_>,
        out: &mut Intents,
    ) {
        // Everything is read from the state
        let Some(cells) = parts.view.document::<SheetView>(vm.doc) else { return };
        let Some(tiles) = parts.view.slice::<Tiles>() else { return };
        self.follow_pictures(ui, cells);
        let zoom = vm.shown.zoom;
        let data = cells.data.clone();
        // 1. Where to be: at the start of another sheet, at a cell that was jumped to, or where it was before a zoom
        let scroll_to = self.place(cells, data.as_deref(), zoom);
        let content = data.as_ref().map_or(Vec2::ZERO, |data| {
            let (width, height) = data.metrics.content_size(EXTRA_ROWS, EXTRA_COLS);
            let size = (width + data.metrics.row_header_width_css(), height + data.metrics.col_header_height_css());
            vec2((size.0 * zoom) as f32, (size.1 * zoom) as f32)
        });
        // 2. The cells in view
        let scale = f64::from(ui.pixels_per_point());
        let to_place = |offset: Vec2, room: Vec2| {
            // Whole device pixels, so the edges of cells stay sharp while scrolling
            let css = |points: f32| (f64::from(points) * scale).round() / scale / zoom;
            let (width_css, height_css) = (f64::from(room.x) / zoom, f64::from(room.y) / zoom);
            GridViewport { scroll_x_css: css(offset.x), scroll_y_css: css(offset.y), width_css, height_css }
        };
        let textures = &self.textures;
        let area = GridArea { document: &vm.doc.0.to_string(), content, scroll_to };
        let shown = render_grid_area(ui, &area, |ui, rect, offset| {
            let texture = |picture: SheetPicture| textures.get(&picture);
            // Nothing here asks the engine: what is not read yet is left out
            let paint = data.as_deref().zip(cells.sheet).map(|(data, sheet)| SheetPaint {
                painter: ui.painter(),
                area: rect,
                view: to_place(offset, rect.size()),
                zoom,
                data,
                cells: Cells { tiles, doc: vm.doc, sheet },
                texture: &texture,
                theme: look.theme,
                show_gridlines: vm.show_gridlines,
                selection: cells.selection,
                marks: (parts.marks)(sheet),
            });
            render_cells(ui, look, rect, paint.as_ref());
        });
        let place = to_place(shown.offset, shown.response.rect.size());
        // Kept for the keys, which scroll from here
        (self.scroll, self.room) = ((place.scroll_x_css, place.scroll_y_css), (place.width_css, place.height_css));
        // 3. What was done in it
        self.tell_look(vm, cells, place, scale, out);
        let pointed = data.as_deref().map(|data| Pointed { data, response: &shown.response, place, zoom });
        pointed.iter().for_each(|pointed| self.follow_input(ui, vm, cells, pointed, out));
        render_note(ui, look, pointed.and_then(|pointed| pointed.note(ui)));
    }

    /// The place to scroll to before the grid is drawn, in points; `None` stays where the reader is.
    fn place(&mut self, cells: &SheetView, data: Option<&SheetData>, zoom: f64) -> Option<Vec2> {
        let points = |(x, y): (f64, f64)| vec2((x * zoom) as f32, (y * zoom) as f32);
        let mut to = std::mem::take(&mut self.is_moved).then_some(self.scroll);
        if self.sheet != cells.sheet {
            // A new sheet starts at its first cell
            (self.sheet, self.scroll) = (cells.sheet, (0.0, 0.0));
            to = Some(self.scroll);
        }
        if self.zoom.total_cmp(&zoom).is_ne() {
            // The same cell stays in the corner. The room holds more or fewer cells
            let factor = if self.zoom > 0.0 { self.zoom / zoom } else { NO_ZOOM };
            (self.zoom, self.room) = (zoom, (self.room.0 * factor, self.room.1 * factor));
            to = Some(self.scroll);
        }
        // A jump waits until the sizes of its sheet are read, and the room is known
        let is_new = self.revealed != cells.reveal.number && self.room.0 > 0.0;
        if let Some(data) = data.filter(|_| is_new) {
            self.revealed = cells.reveal.number;
            self.scroll = scroll_to_reveal(&data.metrics, cells.reveal.cell, self.scroll, self.room);
            to = Some(self.scroll);
        }
        to.map(points)
    }

    /// Tells which cells are in view, when they changed.
    fn tell_look(&mut self, vm: &SheetScreenVm, cells: &SheetView, place: GridViewport, scale: f64, out: &mut Intents) {
        let sheet = vm.shown.sheet;
        // Of another sheet nobody knows yet how large its cells are
        let data = cells.data.as_ref().filter(|_| cells.sheet == Some(sheet));
        let ranges: Vec<CellRange> = data.map_or_else(Vec::new, |data| {
            let body = data.metrics.visible_range(&place);
            [body].into_iter().chain(data.metrics.frozen_ranges(&place)).collect()
        });
        // Said once: the frame is drawn far more often than this changes
        let looked = Some(LookParams { doc: vm.doc, sheet, ranges, scale: scale * vm.shown.zoom });
        if self.looked != looked {
            self.looked = looked;
            out.extend(self.looked.clone().map(CommandRequest::of::<crate::Look>));
        }
    }

    /// The pointer and the keys: a selection, a link, and a scroll that follows the active cell.
    fn follow_input(&mut self, ui: &Ui, vm: &SheetScreenVm, cells: &SheetView, at: &Pointed<'_>, out: &mut Intents) {
        let mut selection = cells.selection;
        // 1. A press selects at once, with Shift as far as the cell
        if let Some(cell) = at.cell(ui).filter(|_| at.is_pressed(ui)) {
            selection = if Pointed::is_extending(ui) { extend_selection(&selection, cell) } else { select_cell(cell) };
            self.drag = Some((cells.sheet, cells.reveal.number));
            let links = &at.data.objects.links;
            let link = links.iter().find(|link| (link.row, link.col) == (cell.row, cell.col));
            // `links` asks before it leaves the app
            out.extend(link.map(|link| {
                let target = link_target(&link.target, link.internal);
                CommandRequest::named("links.activate", json!({ "doc": vm.doc, "target": target }))
            }));
        }
        // 2. A drag extends the selection, but not that of a sheet or cell which the press led to
        let is_same_place = self.drag == Some((cells.sheet, cells.reveal.number));
        if let Some(cell) = at.cell(ui).filter(|_| is_same_place && at.is_dragged(ui)) {
            selection = extend_selection(&selection, cell);
        }
        // 3. The keys, one after the other
        let geometry = at.data.metrics.geometry();
        let rows = (at.place.height_css / geometry.default_row_height_css.max(LEAST_LENGTH)).floor() - PAGE_KEEP_ROWS;
        for (key, modifiers) in take_moves(ui, at.response) {
            // Shift moves the free end of the range, so that it can grow both ways
            let from = if modifiers.shift { focus_cell(&selection) } else { selection.active };
            let to = move_cell(from, key, (rows as u32).max(1), geometry.used_rows, geometry.used_cols);
            selection = if modifiers.shift { extend_selection(&selection, to) } else { select_cell(to) };
            self.scroll = scroll_to_reveal(&at.data.metrics, to, self.scroll, self.room);
            self.is_moved = true;
        }
        if selection != cells.selection {
            let CellAddress { row, col } = selection.active;
            let params = SelectParams { doc: vm.doc, row, col, range: selection.range };
            out.push(CommandRequest::of::<Select>(params));
        }
    }

    /// Uploads the pictures that are new and lets go of those that scrolled away.
    fn follow_pictures(&mut self, ui: &Ui, cells: &SheetView) {
        if Arc::ptr_eq(&self.drawn, &cells.pictures) {
            return;
        }
        // Those of another sheet, or out of view
        let (before, now) = (std::mem::replace(&mut self.drawn, cells.pictures.clone()), &cells.pictures);
        self.textures.retain(|at, _| now.contains_key(at));
        for (at, picture) in now.iter() {
            // The same pixels are not uploaded twice
            let is_same = before.get(at).is_some_and(|old| Arc::ptr_eq(&old.bitmap.rgba, &picture.bitmap.rgba));
            let texture = if is_same { None } else { upload(ui.ctx(), "sheet-picture", &picture.bitmap) };
            self.textures.extend(texture.map(|texture| (*at, texture)));
        }
    }
}

/// The cells, or an empty page until they are read.
fn render_cells(ui: &Ui, look: Look, rect: Rect, paint: Option<&SheetPaint<'_>>) {
    // The sizes and the cells come from a job
    match paint {
        Some(paint) => render_sheet(paint),
        None => render_blank(ui, look, rect),
    }
}

fn render_sheet(paint: &SheetPaint<'_>) {
    paint_sheet(paint);
}

fn render_blank(ui: &Ui, look: Look, rect: Rect) {
    ui.painter().rect_filled(rect, 0.0, ColorToken::Page.color32(look.theme));
}

fn render_note(ui: &Ui, look: Look, text: Option<String>) {
    // Next to the pointer, which may have left the window
    let pointer = ui.input(|input| input.pointer.latest_pos());
    if let Some((text, pointer)) = text.zip(pointer) {
        render_sheet_note(ui.ctx(), look, pointer, &text);
    }
}
