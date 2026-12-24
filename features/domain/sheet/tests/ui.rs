//! The screen of a workbook without a window: what a frame draws, and what the pointer and the keys do in it.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use eframe::egui::{Color32, Event, Key, Modifiers, Pos2, Rect, Shape, Ui, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::{
    BorderEdge, Borders, CellAlign, CellFont, CellRange, CellView, CfBar, CfLook, DocId, EngineCapabilities, Freeze,
    KindCapabilities, OpenDocuments, Origin, RectCss, SheetComment, SheetGeometry, SheetImage, SheetLink,
    SheetVisibility, Sparkline, SparklineKind, StyleRecord, ViewSettings,
};
use vd_feature_documents::{CloseAll, DocumentsFeature, Open, OpenParams};
use vd_feature_interaction::InteractionFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_selection::SelectionFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::ui::{
    Left, Marks, SheetEvent, SheetParts, SheetScreenVm, SheetUi, Shown, answer, event_of_key, render_sheet_screen,
    sheet_screen_vm,
};
use vd_feature_sheet::{GoTo, GoToParams, SheetFeature, SheetView, Tiles};
use vd_feature_view::{View, ViewFeature, Zoom, ZoomChange, ZoomParams};
use vd_formats::{LimitsProfile, limits_for};
use vd_kernel::CommandRequest;
use vd_platform::fake::FakePlatform;
use vd_test_support::documents::{DrawnSheet, FakeSheet};
use vd_test_support::kernel::{FakeEngine, TestKernel, TestKernelBuilder};
use vd_ui_kit::theme::{AppTheme, Breakpoint, ColorToken};
use vd_ui_kit::widgets::Look;
use vd_viewer_model::keys::Command;
use vd_viewer_model::more_items::MoreAction;
use vd_viewer_model::screen_commands::PagedAction;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };
/// The headings: 46 px of row numbers, 20 px of letters.
const LEFT: f32 = 46.0;
const TOP: f32 = 20.0;

/// The kernel and what the window remembers.
struct Screen {
    k: TestKernel,
    state: SheetUi,
    size: Breakpoint,
    hits: BTreeSet<(u32, u32)>,
    current: Option<(u32, u32)>,
    /// What the screen left to others.
    left: Vec<Left>,
    /// The commands of all frames.
    asked: Vec<String>,
    /// The engine is busy: the frames do not wait for the answers.
    is_busy: bool,
}

type Window = Harness<'static, Screen>;

impl Screen {
    fn vm(&mut self) -> Option<SheetScreenVm> {
        let view = self.k.kernel.read();
        // As the app does it: the tab, the zoom and the panel come from `view`
        let shown = |doc: DocId| {
            let shown = view.document::<View>(doc)?;
            Some(Shown { sheet: shown.sheet, zoom: shown.zoom, is_sidebar_open: shown.is_sheet_sidebar_open })
        };
        sheet_screen_vm(&view, &mut self.state, shown, self.size)
    }

    fn run(&mut self, request: CommandRequest) {
        if self.is_busy {
            // As the shell does it: what the jobs answer comes with a later frame
            self.k.kernel.inbox().post(request, Origin::Ui);
            self.k.kernel.pump();
            return;
        }
        // Nothing that it caused may go wrong unseen
        for outcome in self.k.run(request).unwrap() {
            assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
        }
    }

    fn act(&mut self, event: SheetEvent) {
        let (vm, mut out) = (self.vm().unwrap(), Vec::new());
        self.left.extend(answer(event, &vm, &mut self.state, &mut out));
        // Every command is known, and none fails
        out.into_iter().for_each(|request| self.run(request));
    }

    fn key(&mut self, key: Command) {
        let event = event_of_key(key, &self.vm().unwrap()).unwrap();
        self.act(event);
    }
}

/// One frame as the app draws it, and then the commands it asked for.
fn draw(ui: &mut Ui, screen: &mut Screen) {
    let Some(vm) = screen.vm() else { return };
    let (view, mut out) = (screen.k.kernel.read(), Vec::new());
    // The marks belong to another feature; here they are of every sheet
    let marks = |_| Marks { hits: &screen.hits, current: screen.current };
    let parts = SheetParts { view: &view, marks: &marks };
    let events = render_sheet_screen(ui, LOOK, &vm, &mut screen.state, parts, |_| {}, &mut out);
    screen.asked.extend(out.iter().map(|request| request.id().to_owned()));
    // `links` is not in this test
    out.into_iter().filter(|request| request.id() != "links.activate").for_each(|request| screen.run(request));
    events.into_iter().for_each(|event| screen.act(event));
}

/// The app with this workbook open.
fn kernel(book: &FakeSheet) -> TestKernel {
    let platform = FakePlatform::default();
    // A valid package; the engine decides what is in it
    let file = std::fs::read(vd_test_support::fixtures().join("corpus/word/a-ab5c44b9.docx")).unwrap();
    platform.files.add("/a.docx", "a.docx", &file);
    let word = KindCapabilities { formats: vec!["docx".into()], ..KindCapabilities::default() };
    let capabilities = EngineCapabilities { word, ..EngineCapabilities::default() };
    let book = book.clone();
    let engine = FakeEngine::default().with_capabilities(capabilities).with_open(move |_, _| Ok(book.clone().open()));
    // What an open needs, what a sheet talks to, and the feature under test
    let limits = limits_for(LimitsProfile::Desktop);
    let builder = TestKernelBuilder::default().platform(platform).engine(Arc::new(engine));
    let builder = builder.feature(DocumentsFeature::new(limits)).feature(InteractionFeature).feature(SettingsFeature);
    let builder = builder.feature(RecentsFeature).feature(ViewFeature).feature(NotificationsFeature);
    let mut k = builder.feature(SelectionFeature).feature(SheetFeature::new(limits)).build().unwrap();
    k.run(CommandRequest::of::<Open>(OpenParams { paths: vec!["/a.docx".into()] })).unwrap();
    k
}

fn window(book: &FakeSheet) -> Window {
    // Nothing is found, asked or left yet
    let screen = Screen {
        k: kernel(book),
        state: SheetUi::default(),
        size: Breakpoint::Desktop,
        hits: BTreeSet::new(),
        current: None,
        left: Vec::new(),
        asked: Vec::new(),
        is_busy: false,
    };
    // The cells are measured in the font of the app
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    let builder = Harness::builder().with_size(vec2(1000.0, 500.0)).with_step_dt(0.02);
    let builder = builder.with_context_setup(move |ctx| ctx.set_fonts(fonts));
    let mut window = builder.build_ui_state(draw, screen);
    // The sizes, the cells, the fonts
    window.run_steps(5);
    window
}

fn plain() -> StyleRecord {
    // Centred, as in the tests of v1.0
    let font = CellFont {
        name: "Carlito".into(),
        size: 11.0,
        bold: false,
        italic: false,
        underline: "none".into(),
        strike: false,
        color: "#000000".into(),
    };
    // Numbers to the right, words to the left
    let (h, v) = ("general".into(), "center".into());
    let align = CellAlign { h, v, wrap: false, shrink: false, indent: 0.0, rotation: 0.0 };
    StyleRecord { font, fill: None, borders: Borders::default(), align, num_fmt: "General".into() }
}

/// 1,000 rows of 12 columns, 80 by 20 px, the first row frozen.
fn geometry() -> SheetGeometry {
    SheetGeometry {
        col_widths_css: Vec::new(),
        row_heights_css: Vec::new(),
        default_col_width_css: 80.0,
        default_row_height_css: 20.0,
        // Nothing is hidden
        hidden_cols: Vec::new(),
        hidden_rows: Vec::new(),
        freeze: Some(Freeze { rows: 1, cols: 0 }),
        merges: Vec::new(),
        // The view of a new workbook
        show_gridlines: true,
        show_headings: true,
        right_to_left: false,
        zoom: 1.0,
        // The used part
        used_rows: 1000,
        used_cols: 12,
    }
}

fn cell(row: u32, col: u32, text: &str) -> CellView {
    CellView { row, col, text: text.into(), numeric: false, color: None, style_id: 0, cf: None, error: None }
}

/// `r3c1` in the cell at row 3, column 1, and numbers in column 2.
fn labelled(row: u32, col: u32) -> Option<CellView> {
    let text = if col == 2 { (row * 1000).to_string() } else { format!("r{row}c{col}") };
    (row < 1000 && col < 12).then(|| CellView { numeric: col == 2, ..cell(row, col, &text) })
}

fn book(
    geometry: SheetGeometry,
    styles: Vec<StyleRecord>,
    cell: impl Fn(u32, u32) -> Option<CellView> + Send + Sync + 'static,
) -> FakeSheet {
    let mut book = FakeSheet::default();
    // Two tabs of the same look
    book.drawn = Some(DrawnSheet { geometry, styles, cell: Arc::new(cell) });
    book
}

fn labels() -> FakeSheet {
    book(geometry(), vec![plain()], labelled)
}

/// Only these cells.
fn with_cells(styles: Vec<StyleRecord>, cells: Vec<CellView>) -> FakeSheet {
    book(geometry(), styles, move |row, col| cells.iter().find(|at| (at.row, at.col) == (row, col)).cloned())
}

/// The grid on the screen.
fn area(window: &Window) -> Rect {
    window.get(by().predicate(|node| node.author_id() == Some("sheet-scroll"))).rect()
}

/// Every shape of the last frame that is drawn in the grid, with the part of it that is seen.
fn shapes(window: &Window) -> Vec<(Shape, Rect)> {
    fn flat(shape: &Shape, clip: Rect, out: &mut Vec<(Shape, Rect)>) {
        // A shape can be a list of shapes
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| flat(shape, clip, out)),
            shape => out.push((shape.clone(), clip.intersect(shape.visual_bounding_rect()))),
        }
    }
    // Only the grid
    let (mut out, area) = (Vec::new(), area(window));
    // The bars around the grid have shapes of their own
    window.output().shapes.iter().for_each(|at| flat(&at.shape, at.clip_rect, &mut out));
    out.retain(|(_, seen)| seen.is_positive() && area.expand(1.0).contains_rect(*seen));
    out
}

/// The texts in view with their places, from the corner of the grid.
fn texts(window: &Window) -> Vec<(String, Rect)> {
    // Without the parts that are cut off
    let corner = area(window).min.to_vec2();
    let text = |(shape, seen): (Shape, Rect)| match shape {
        Shape::Text(text) => Some((text.galley.text().to_owned(), seen.translate(-corner))),
        _ => None,
    };
    shapes(window).into_iter().filter_map(text).collect()
}

fn text(window: &Window, wanted: &str) -> Rect {
    let found = texts(window).into_iter().find(|(text, _)| text == wanted);
    found.unwrap_or_else(|| panic!("{wanted} is not drawn: {:?}", texts(window))).1
}

fn has_text(window: &Window, wanted: &str) -> bool {
    texts(window).iter().any(|(text, _)| text == wanted)
}

/// The areas filled with a colour, from the corner of the grid.
fn fills(window: &Window, color: Color32) -> Vec<Rect> {
    // Without the parts that are cut off
    let corner = area(window).min.to_vec2();
    let fill = |(shape, seen): (Shape, Rect)| match shape {
        Shape::Rect(rect) if rect.fill == color => Some(seen.translate(-corner)),
        _ => None,
    };
    shapes(window).into_iter().filter_map(fill).collect()
}

fn token(token: ColorToken) -> Color32 {
    token.color32(AppTheme::Light)
}

/// The place of a cell of 80 by 20 px while nothing is scrolled, from the corner of the grid.
fn cell_rect(row: u8, col: u8) -> Rect {
    Rect::from_min_size(pos2(LEFT + f32::from(col) * 80.0, TOP + f32::from(row) * 20.0), vec2(80.0, 20.0))
}

fn point(window: &Window, row: u8, col: u8) -> Pos2 {
    area(window).min + cell_rect(row, col).center().to_vec2()
}

fn sheet(window: &Window) -> SheetView {
    let view = window.state().k.kernel.read();
    // The one document
    let doc = view.slice::<OpenDocuments>().unwrap().active.unwrap();
    view.document::<SheetView>(doc).unwrap().clone()
}

/// The active cell, and the first and last cell of the range.
fn selected(window: &Window) -> ((u32, u32), [u32; 4]) {
    let selection = sheet(window).selection;
    let CellRange { first_row, first_col, last_row, last_col } = selection.range;
    ((selection.active.row, selection.active.col), [first_row, first_col, last_row, last_col])
}

fn press(window: &mut Window, at: Pos2, modifiers: Modifiers, is_down: bool) {
    // The pointer comes first, as from a mouse
    let button = eframe::egui::PointerButton::Primary;
    window.event(Event::PointerMoved(at));
    window.event_modifiers(Event::PointerButton { pos: at, button, pressed: is_down, modifiers }, modifiers);
    window.step();
}

fn click(window: &mut Window, (row, col): (u8, u8), modifiers: Modifiers) {
    let at = point(window, row, col);
    // Down and up in two frames
    press(window, at, modifiers, true);
    press(window, at, modifiers, false);
    window.run_steps(2);
}

fn keys(window: &mut Window, keys: &[Key], modifiers: Modifiers) {
    // One by one, each with its frames
    for key in keys {
        window.key_press_modifiers(modifiers, *key);
        window.run_steps(2);
    }
}

fn go_to(window: &mut Window, row: u32, col: u32) {
    let doc = window.state().k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    window.state_mut().run(CommandRequest::of::<GoTo>(GoToParams { doc, sheet: 0, row, col }));
    window.run_steps(3);
}

// Ported: $SRC packages/ui-dom/test/painter.test.ts "[F-UI-13] draws only the cells in the viewport, however large the sheet is"
#[test]
fn only_the_cells_in_view_are_drawn() {
    let mut window = window(&labels());
    go_to(&mut window, 500, 0);
    // The rows of the first column that are drawn
    let rows: BTreeSet<u32> = texts(&window)
        .iter()
        .filter_map(|(text, _)| text.strip_prefix('r')?.strip_suffix("c0")?.parse().ok())
        .collect();
    // As many as have room, and the frozen one
    let room = (area(&window).height() / 20.0) as usize;
    assert!((room - 3..=room + 1).contains(&rows.len()), "{} rows in {room}", rows.len());
    assert!(rows.contains(&500) && rows.iter().nth(1).is_some_and(|row| *row > 400), "{rows:?}");
}

// Ported: $SRC packages/ui-dom/test/painter.test.ts "[F-UI-13] keeps the frozen header row on screen while the body scrolls"
#[test]
fn the_frozen_row_stays_and_covers_what_scrolls_below_it() {
    let mut window = window(&labels());
    let before = text(&window, "r0c0");
    go_to(&mut window, 500, 0);
    assert_eq!(text(&window, "r0c0"), before);
    // No other cell is seen above its lower edge
    let above = |(text, seen): &(String, Rect)| text.starts_with('r') && seen.top() < TOP + 20.0 - 0.5;
    assert!(texts(&window).iter().filter(|at| above(at)).all(|(text, _)| text.starts_with("r0")));
}

// Ported: $SRC packages/ui-dom/test/painter.test.ts "[F-UI-13] draws column letters and row numbers as headings"
#[test]
fn letters_and_numbers_stand_at_the_edges_unless_the_sheet_hides_them() {
    let shown = window(&labels());
    // In the middle of their boxes
    assert!((text(&shown, "B").center().x - (LEFT + 120.0)).abs() < 1.0);
    assert!((text(&shown, "2").center() - pos2(LEFT / 2.0, TOP + 30.0)).length() < 2.0);
    let hidden = window(&book(SheetGeometry { show_headings: false, ..geometry() }, vec![plain()], labelled));
    assert!(!has_text(&hidden, "A") && !has_text(&hidden, "2"));
    // And the cells take their room
    assert!(text(&hidden, "r0c0").left() < 10.0);
}

// Ported: $SRC packages/ui-dom/test/painter.test.ts "[F-UI-13] numbers that do not fit their column show hashes, like Excel"
#[test]
fn a_number_without_room_becomes_hashes_and_a_word_is_cut() {
    let narrow = SheetGeometry { col_widths_css: vec![80.0, 30.0, 30.0], ..geometry() };
    let window = window(&book(narrow, vec![plain()], labelled));
    let shown = texts(&window);
    assert!(shown.iter().any(|(text, _)| text.starts_with('#') && text.trim_matches('#').is_empty()), "{shown:?}");
    assert!(!has_text(&window, "1000"));
    // The word next to it is whole, but not all of it is seen
    assert!(text(&window, "r1c1").width() <= 27.5);
}

// Ported: $SRC packages/ui-dom/test/painter.test.ts "[F-UI-13] marks search hits yellow and the current hit orange, and outlines the active cell in the accent colour"
#[test]
fn hits_and_the_active_cell_are_marked() {
    let mut window = window(&labels());
    window.state_mut().hits = BTreeSet::from([(3, 0), (4, 0)]);
    window.state_mut().current = Some((3, 0));
    window.step();
    // Over the whole cell, whatever its own colour is
    assert_eq!(fills(&window, token(ColorToken::HitCurrent)), [cell_rect(3, 0)]);
    assert_eq!(fills(&window, token(ColorToken::Hit)), [cell_rect(4, 0)]);
    // The outline lies inside the cell A1
    let corner = area(&window).min.to_vec2();
    let is_outline = |(shape, _): &(Shape, Rect)| {
        let Shape::Rect(rect) = shape else { return false };
        let is_accent = rect.stroke.color == token(ColorToken::Accent) && rect.stroke.width.round() == 2.0;
        is_accent && rect.rect.translate(-corner) == cell_rect(0, 0)
    };
    assert_eq!(shapes(&window).iter().filter(|shape| is_outline(shape)).count(), 1);
}

// Ported: $SRC packages/ui-dom/test/painter.test.ts "[F-UI-13] gridlines can be turned off, and a selected range is tinted without hiding its text"
#[test]
fn gridlines_go_with_the_preference_and_a_selected_range_is_tinted() {
    let mut window = window(&labels());
    let lines = |window: &Window| fills(window, token(ColorToken::Gridline)).len();
    // One for each row and column
    assert!(lines(&window) > 25, "{}", lines(&window));
    let off = CommandRequest::named("settings.update", serde_json::json!({ "showGridlines": false }));
    window.state_mut().run(off);
    window.step();
    assert_eq!(lines(&window), 0);
    // C3 to D6
    click(&mut window, (2, 1), Modifiers::NONE);
    click(&mut window, (5, 3), Modifiers::SHIFT);
    let accent = token(ColorToken::Accent);
    let wash = |(shape, _): &(Shape, Rect)| match shape {
        // See-through, so the text below can be read
        Shape::Rect(rect) => rect.fill != Color32::TRANSPARENT && rect.fill == accent.gamma_multiply(0.14),
        _ => false,
    };
    let washed: Vec<Rect> = shapes(&window).into_iter().filter(wash).map(|(_, seen)| seen).collect();
    let corner = area(&window).min.to_vec2();
    assert_eq!(washed, [cell_rect(2, 1).union(cell_rect(5, 3)).translate(corner)]);
    assert!(has_text(&window, "r3c1"));
    // The letters B to D and the numbers 3 to 6 have the tint, the others have not
    let tinted = fills(&window, token(ColorToken::AccentTint));
    let (across, down): (Vec<Rect>, Vec<Rect>) = tinted.iter().partition(|rect| rect.top() < TOP);
    assert_eq!((across.len(), down.len()), (3, 4), "{tinted:?}");
    assert!(across.iter().all(|rect| rect.left() >= LEFT + 80.0) && down.iter().all(|rect| rect.top() >= TOP + 40.0));
}

#[test]
fn a_frame_that_changes_nothing_asks_for_nothing() {
    let mut window = window(&labels());
    click(&mut window, (2, 1), Modifiers::NONE);
    window.state_mut().asked.clear();
    // Every command leads to another frame, so one of these would keep the app busy for ever
    window.run_steps(5);
    assert!(window.state().asked.is_empty(), "{:?}", window.state().asked);
}

#[test]
fn a_drag_does_not_go_on_in_the_cells_that_a_jump_brought() {
    let mut window = window(&labels());
    let (from, to) = (point(&window, 3, 1), point(&window, 6, 3));
    press(&mut window, from, Modifiers::NONE, true);
    // The press can lead away: a link, or a search that ends now. The button is still down
    go_to(&mut window, 500, 2);
    // Over the cells that are there now
    window.hover_at(to);
    window.run_steps(2);
    assert_eq!(selected(&window), ((500, 2), [500, 2, 500, 2]));
}

#[test]
fn a_sheet_that_has_no_gridlines_shows_none() {
    let window = window(&book(SheetGeometry { show_gridlines: false, ..geometry() }, vec![plain()], labelled));
    assert!(window.state().k.kernel.read().slice::<ViewSettings>().unwrap().show_gridlines);
    assert!(fills(&window, token(ColorToken::Gridline)).is_empty());
}

#[test]
fn text_runs_over_empty_cells_and_stops_at_a_full_one() {
    let long = "a long sentence that needs much more room than one single column has";
    // The first has nothing beside it, the second has a cell two columns on
    let cells = vec![cell(1, 0, long), cell(2, 0, long), cell(2, 2, "stop")];
    let window = window(&with_cells(vec![plain()], cells));
    let seen: Vec<Rect> = texts(&window).into_iter().filter(|(text, _)| text == long).map(|(_, seen)| seen).collect();
    assert!(seen[0].right() > LEFT + 240.0, "{seen:?}");
    assert!((seen[1].right() - (LEFT + 160.0)).abs() < 0.5, "{seen:?}");
    // The free one hides no text under the gridlines of its neighbours
    assert!(has_text(&window, "stop"));
}

#[test]
fn a_merge_is_one_cell_also_when_its_first_cell_is_out_of_view() {
    let merge = CellRange { first_row: 2, first_col: 0, last_row: 60, last_col: 1 };
    let green = Color32::from_rgb(0, 128, 0);
    let style = StyleRecord { fill: Some("#008000".into()), ..plain() };
    let sheet = SheetGeometry { merges: vec![merge], ..geometry() };
    // The engine has a cell below it, which nobody can see
    let cells = |row, col| (row, col).eq(&(2, 0)).then(|| CellView { style_id: 1, ..cell(row, col, "head") });
    let below = move |row, col| cells(row, col).or_else(|| (row == 5 && col == 1).then(|| cell(row, col, "below")));
    let mut window = window(&book(sheet, vec![plain(), style], below));
    let filled = |window: &Window| fills(window, green).first().copied().unwrap();
    assert!((filled(&window).width() - 160.0).abs() < 0.5 && !has_text(&window, "below"));
    // Its rows go on below the window; now only its lower part is in view
    go_to(&mut window, 58, 5);
    assert!((filled(&window).width() - 160.0).abs() < 0.5, "{:?}", filled(&window));
}

#[test]
fn a_rule_wins_over_the_style_and_the_number_format() {
    let style = StyleRecord { fill: Some("#0000ff".into()), ..plain() };
    let look = |cf| CellView { style_id: 1, cf: Some(cf), ..cell(1, 0, "text") };
    // A fill, a colour scale over a fill, a bar without its value
    let fill = CfLook { fill: Some("#ff0000".into()), font_color: Some("#00ff00".into()), ..CfLook::default() };
    let scale = CfLook { scale_fill: Some("#ffff00".into()), ..fill.clone() };
    let bar = CfBar { frac: 0.5, color: "#112233".into(), gradient: false };
    let bar = CfLook { bar: Some(bar), hide_value: Some(true), ..CfLook::default() };
    let cells = vec![
        look(fill),
        CellView { col: 1, ..look(scale) },
        CellView { col: 2, ..look(bar) },
        CellView { col: 3, cf: None, color: Some("#445566".into()), ..look(CfLook::default()) },
    ];
    let window = window(&with_cells(vec![plain(), style], cells));
    // The cell's own colour is only where no rule has one
    assert_eq!(fills(&window, Color32::from_rgb(255, 0, 0)), [cell_rect(1, 0)]);
    assert_eq!(fills(&window, Color32::from_rgb(255, 255, 0)), [cell_rect(1, 1)]);
    assert_eq!(fills(&window, Color32::from_rgb(0, 0, 255)), [cell_rect(1, 2), cell_rect(1, 3)]);
    // Half of the 76 px between its edges
    let bar = fills(&window, Color32::from_rgb(0x11, 0x22, 0x33).gamma_multiply(0.45));
    assert_eq!(bar, [Rect::from_min_size(cell_rect(1, 2).min + vec2(2.0, 2.0), vec2(38.0, 16.0))]);
    let ink = |shape: &Shape| match shape {
        Shape::Text(text) if text.galley.text() == "text" => Some(text.galley.job.sections[0].format.color),
        _ => None,
    };
    let inks: Vec<Color32> = shapes(&window).iter().filter_map(|(shape, _)| ink(shape)).collect();
    let (green, gray) = (Color32::from_rgb(0, 255, 0), Color32::from_rgb(0x44, 0x55, 0x66));
    // Three texts: the bar hides its value
    assert_eq!(inks, [green, green, gray]);
}

#[test]
fn text_stands_where_its_style_says() {
    let align = |h: &str, v: &str, indent, wrap| {
        let align = CellAlign { h: h.into(), v: v.into(), wrap, indent, ..plain().align };
        StyleRecord { align, ..plain() }
    };
    let styles = vec![
        plain(),
        align("right", "center", 0.0, false),
        align("center", "center", 0.0, false),
        align("left", "center", 2.0, false),
        align("left", "center", 0.0, true),
    ];
    // Row 1: one style in each column, and a text of two lines in the last
    let words = ["ab", "cd", "ef", "wrapped words here"];
    let cells = (0u32..).zip(words).map(|(col, text)| CellView { style_id: col + 1, ..cell(1, col, text) }).collect();
    let high = SheetGeometry { row_heights_css: vec![20.0, 60.0], ..geometry() };
    let cells: Vec<CellView> = cells;
    let at = move |row, col| cells.iter().find(|at| (at.row, at.col) == (row, col)).cloned();
    let window = window(&book(high, styles, at));
    // 3 px from the edge, in the middle, and two steps of 8 px after the 3
    assert!((text(&window, "ab").right() - (LEFT + 77.0)).abs() < 1.5);
    assert!((text(&window, "cd").center().x - (LEFT + 120.0)).abs() < 1.5);
    assert!((text(&window, "ef").left() - (LEFT + 160.0 + 19.0)).abs() < 1.5);
    // Two lines or more of 15 px, in the middle of the height
    let wrapped = text(&window, "wrapped words here");
    assert!(wrapped.height() > 25.0 && wrapped.width() < 75.0, "{wrapped:?}");
    assert!((wrapped.center().y - (TOP + 20.0 + 30.0)).abs() < 3.0, "{wrapped:?}");
}

#[test]
fn borders_and_sparklines_lie_in_their_cells() {
    let edge = |style: &str, color: &str| Some(BorderEdge { style: style.into(), color: color.into() });
    let borders = Borders { top: edge("thin", "#aa0000"), left: edge("thick", "#00aa00"), ..Borders::default() };
    let none = Borders { bottom: edge("none", "#0000aa"), ..borders };
    let cells = vec![CellView { style_id: 1, ..cell(2, 1, "") }];
    let mut book = with_cells(vec![plain(), StyleRecord { borders: none, ..plain() }], cells);
    // Two values up, one down
    let line = |col, kind| Sparkline { row: 4, col, kind, values: vec![1.0, -1.0, 3.0], color: "#123456".into() };
    book.objects.sparklines = vec![line(0, SparklineKind::Winloss), line(1, SparklineKind::Line)];
    let window = window(&book);
    let at = cell_rect(2, 1);
    assert_eq!(fills(&window, Color32::from_rgb(0xAA, 0, 0)), [Rect::from_min_size(at.min, vec2(80.0, 1.0))]);
    assert_eq!(fills(&window, Color32::from_rgb(0, 0xAA, 0)), [Rect::from_min_size(at.min, vec2(2.0, 20.0))]);
    assert!(fills(&window, Color32::from_rgb(0, 0, 0xAA)).is_empty());
    // Three columns: up, down, up, each on its side of the middle
    let bars = fills(&window, Color32::from_rgb(0x12, 0x34, 0x56));
    let middle = cell_rect(4, 0).center().y;
    let sides: Vec<bool> = bars.iter().map(|bar| bar.center().y < middle).collect();
    assert_eq!(sides, [true, false, true]);
    // The line has a point for each value, the first at the left and the last at the right
    let is_line = |(shape, _): &&(Shape, Rect)| matches!(shape, Shape::Path(path) if path.points.len() == 3);
    let seen = shapes(&window).iter().find(is_line).unwrap().1.translate(-area(&window).min.to_vec2());
    assert!(cell_rect(4, 1).contains_rect(seen) && seen.width() > 70.0, "{seen:?}");
}

/// A picture over B3 to D7.
fn with_picture() -> FakeSheet {
    // Over cells that have text
    let mut book = labels();
    let rect = RectCss { x: 80.0, y: 40.0, w: 240.0, h: 100.0 };
    book.objects.images = vec![SheetImage { rect, mime: "image/png".into(), bytes: b"png".as_slice().into() }];
    book
}

/// The places of the pictures in view.
fn pictures(window: &Window) -> Vec<Rect> {
    // They are the only shapes with a texture
    let corner = area(window).min.to_vec2();
    let picture = |(shape, seen): (Shape, Rect)| match shape {
        Shape::Rect(rect) if rect.brush.is_some() => Some(seen.translate(-corner)),
        _ => None,
    };
    shapes(window).into_iter().filter_map(picture).collect()
}

// Ported: $SRC packages/ui-dom/test/object-images.test.ts "[F-UI-19] keeps the blob URL until the picture has loaded, then gives it back and hands the image over"
#[test]
fn a_picture_is_drawn_in_its_place_and_let_go_when_it_leaves() {
    let book = with_picture();
    let mut window = window(&book);
    let place = Rect::from_min_size(pos2(LEFT + 80.0, TOP + 40.0), vec2(240.0, 100.0));
    assert_eq!(pictures(&window), [place]);
    let textures = |window: &Window| window.ctx.tex_manager().read().num_allocated();
    let with = textures(&window);
    // Far away its pixels are given back, and the texture with them
    go_to(&mut window, 500, 0);
    window.run_steps(3);
    assert!(pictures(&window).is_empty());
    assert_eq!(textures(&window), with - 1);
    // Back again it is asked for once more
    go_to(&mut window, 1, 0);
    window.run_steps(3);
    assert_eq!(pictures(&window), [place]);
    assert_eq!(book.pictures.lock().unwrap().len(), 2);
}

// Ported: $SRC packages/ui-dom/test/object-images.test.ts "[F-UI-19] gives the URL back when the load fails, without handing anything over, and never revokes a URL it does not own"
#[test]
fn a_picture_that_cannot_be_drawn_leaves_the_cells_below_it() {
    let mut book = with_picture();
    book.is_picture_damaged = true;
    let window = window(&book);
    // The text of a cell below it
    assert!(pictures(&window).is_empty());
    assert!(has_text(&window, "r3c1"));
}

#[test]
fn a_press_selects_shift_extends_and_a_drag_goes_on() {
    let mut window = window(&labels());
    click(&mut window, (3, 2), Modifiers::NONE);
    assert_eq!(selected(&window), ((3, 2), [3, 2, 3, 2]));
    // Up and to the left as well
    click(&mut window, (1, 1), Modifiers::SHIFT);
    assert_eq!(selected(&window), ((3, 2), [1, 1, 3, 2]));
    // The press alone selects; the pointer then moves with the button down
    let (from, to) = (point(&window, 5, 1), point(&window, 7, 3));
    press(&mut window, from, Modifiers::NONE, true);
    assert_eq!(selected(&window), ((5, 1), [5, 1, 5, 1]));
    window.hover_at(to);
    window.run_steps(2);
    assert_eq!(selected(&window), ((5, 1), [5, 1, 7, 3]));
    press(&mut window, to, Modifiers::NONE, false);
    // And no more once it is up
    window.hover_at(point(&window, 9, 4));
    window.run_steps(2);
    assert_eq!(selected(&window), ((5, 1), [5, 1, 7, 3]));
    // The headings select nothing
    let heading = area(&window).min + vec2(10.0, 90.0);
    press(&mut window, heading, Modifiers::NONE, true);
    press(&mut window, heading, Modifiers::NONE, false);
    assert_eq!(selected(&window).0, (5, 1));
}

#[test]
fn the_keys_move_the_active_cell_and_the_grid_follows() {
    let mut window = window(&labels());
    // Without the focus they belong to others
    keys(&mut window, &[Key::ArrowDown], Modifiers::NONE);
    assert_eq!(selected(&window).0, (0, 0));
    click(&mut window, (0, 0), Modifiers::NONE);
    keys(&mut window, &[Key::ArrowUp, Key::ArrowDown, Key::ArrowRight, Key::End, Key::ArrowRight], Modifiers::NONE);
    // The last used column is the end, and it is in view
    assert_eq!(selected(&window).0, (1, 11));
    assert!(has_text(&window, "r1c11") && !has_text(&window, "r1c0"));
    keys(&mut window, &[Key::Home], Modifiers::NONE);
    assert!(selected(&window).0 == (1, 0) && has_text(&window, "r1c0"));
    // A page keeps two rows of the one before
    let rows = (area(&window).height() / 20.0).floor() as u32 - 2;
    keys(&mut window, &[Key::PageDown, Key::PageDown], Modifiers::NONE);
    assert_eq!(selected(&window).0, (1 + 2 * rows, 0));
    assert!(has_text(&window, &format!("r{}c0", 1 + 2 * rows)));
    keys(&mut window, &[Key::PageUp, Key::PageUp], Modifiers::NONE);
    // With Shift the other end moves, in both directions
    keys(&mut window, &[Key::ArrowRight, Key::ArrowDown, Key::ArrowDown], Modifiers::SHIFT);
    assert_eq!(selected(&window), ((1, 0), [1, 0, 3, 1]));
}

#[test]
fn a_fast_shift_click_extends_although_shift_is_already_up() {
    let mut window = window(&labels());
    click(&mut window, (3, 2), Modifiers::NONE);
    // Down, up and the key let go, all in one frame
    let pos = point(&window, 1, 1);
    let button = |pressed| Event::PointerButton {
        pos,
        button: eframe::egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::SHIFT,
    };
    // The pointer is there before
    window.hover_at(pos);
    window.step();
    window.input_mut().events.extend([button(true), button(false), Event::ModifiersChanged(Modifiers::NONE)]);
    window.run_steps(2);
    assert_eq!(selected(&window), ((3, 2), [1, 1, 3, 2]));
}

#[test]
fn two_keys_in_one_frame_both_count() {
    let mut window = window(&labels());
    click(&mut window, (0, 0), Modifiers::NONE);
    // The second goes on from the first, which nobody has answered yet
    window.key_press(Key::ArrowDown);
    window.key_press(Key::ArrowDown);
    window.run_steps(2);
    assert_eq!(selected(&window).0, (2, 0));
}

#[test]
fn a_linked_cell_is_followed_once_and_a_note_shows_while_the_pointer_is_there() {
    // A link in B3, notes in A5 and B5
    let mut book = labels();
    let link = |col, target: &str, internal| SheetLink { row: 2, col, target: target.into(), internal, tooltip: None };
    book.objects.links = vec![link(1, "Archive!A2", true)];
    let comment = |col, author| SheetComment { row: 4, col, author, text: "Look here".into() };
    book.objects.comments = vec![comment(0, Some("Ann".into())), comment(1, None)];
    let mut window = window(&book);
    // The press asks, the release does not
    let at = point(&window, 2, 1);
    let followed = |window: &Window| window.state().asked.iter().filter(|id| *id == "links.activate").count();
    press(&mut window, at, Modifiers::NONE, true);
    assert_eq!(followed(&window), 1);
    press(&mut window, at, Modifiers::NONE, false);
    // The keys walk over it
    keys(&mut window, &[Key::ArrowLeft, Key::ArrowRight], Modifiers::NONE);
    assert_eq!((followed(&window), selected(&window).0), (1, (2, 1)));
    let note = |window: &Window| {
        let note = window.query(by().predicate(|node| node.author_id() == Some("sheet-note")));
        note.map(|node| node.accesskit_node().label().unwrap_or_default())
    };
    for (col, said) in [(0, Some("Ann: Look here")), (1, Some("Look here")), (2, None)] {
        window.hover_at(point(&window, 4, col));
        window.run_steps(3);
        assert_eq!(note(&window).as_deref(), said);
    }
}

#[test]
fn a_jump_scrolls_once_and_only_as_far_as_needed() {
    let mut window = window(&labels());
    go_to(&mut window, 500, 11);
    // The row is the last one in view
    let shown = text(&window, "r500c11");
    assert!(shown.bottom() > area(&window).height() - 25.0, "{shown:?}");
    // The reader scrolls on, and the jump does not pull the grid back
    window.hover_at(point(&window, 5, 3));
    window.event(Event::MouseWheel {
        source: eframe::egui::MouseWheelSource::Wheel,
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -2000.0),
        phase: eframe::egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    // The wheel glides for some frames
    window.run_steps(60);
    assert!(!has_text(&window, "r500c11"));
    // Another sheet begins at its first cell
    window.state_mut().act(SheetEvent::Sheet(1));
    window.run_steps(4);
    assert_eq!((selected(&window).0, sheet(&window).sheet), ((0, 0), Some(1)));
    assert!(has_text(&window, "r1c0"));
}

#[test]
fn a_zoom_keeps_the_first_cell_in_the_corner() {
    let mut window = window(&labels());
    // Two screens down
    go_to(&mut window, 500, 0);
    let first = |window: &Window| {
        let rows = texts(window).into_iter().filter(|(text, _)| text.ends_with("c0") && text != "r0c0");
        rows.min_by(|a, b| a.1.top().total_cmp(&b.1.top())).unwrap().0
    };
    let before = first(&window);
    let doc = window.state().k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    let zoom = |to| CommandRequest::of::<Zoom>(ZoomParams { doc, change: ZoomChange::To(to) });
    window.state_mut().run(zoom(2.0));
    window.run_steps(3);
    assert_eq!(first(&window), before);
    // The letters grow with the cells
    assert!((text(&window, "B").center().x - 2.0 * (LEFT + 120.0)).abs() < 2.0);
}

/// Scrolling never waits for the engine: the frames go on while it is busy, and draw what is there.
#[test]
fn frames_go_on_while_the_engine_reads_cells() {
    static GO_ON: LazyLock<Arc<AtomicBool>> = LazyLock::new(Arc::default);
    // From the second screen on every window blocks until the test ends
    let book = labels().on_window(|_, range| {
        while range.first_row > 200 && !GO_ON.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        Ok(())
    });
    let mut window = window(&book);
    let read = book.windows.lock().unwrap().len();
    let doc = window.state().k.kernel.read().slice::<OpenDocuments>().unwrap().active.unwrap();
    // From now on the frames do not wait for it
    window.state_mut().is_busy = true;
    window.state_mut().run(CommandRequest::of::<GoTo>(GoToParams { doc, sheet: 0, row: 800, col: 0 }));
    window.run_steps(20);
    // The numbers of the rows are there, their cells are not, and the frozen row still is
    assert!(has_text(&window, "801") && has_text(&window, "r0c0") && !has_text(&window, "r800c0"));
    GO_ON.store(true, Ordering::SeqCst);
    window.state_mut().is_busy = false;
    window.state_mut().k.settle().unwrap();
    window.run_steps(3);
    assert!(has_text(&window, "r800c0"));
    assert!(book.windows.lock().unwrap().len() > read);
    assert!(window.state().k.kernel.read().slice::<Tiles>().unwrap().count() > 0);
}

#[test]
fn the_bars_say_what_is_selected_and_shown() {
    let mut window = window(&FakeSheet::default());
    // The small block: numbers in B2 to C4
    click(&mut window, (1, 1), Modifiers::NONE);
    let vm = window.state_mut().vm().unwrap();
    assert_eq!((vm.address.as_str(), vm.formula.as_str(), vm.stats.is_none()), ("B2", "=1*10+1", true));
    assert_eq!(vm.status.as_deref(), Some("Summary, 4 rows × 3 columns"));
    // Labels count, but add nothing up
    window.state_mut().act(SheetEvent::Sheet(0));
    let doc = vm.doc;
    let select = |range| {
        let params = vd_feature_sheet::SelectParams { doc, row: 1, col: 0, range };
        CommandRequest::of::<vd_feature_sheet::Select>(params)
    };
    let sums = [([1, 0, 3, 0], ["0", "–", "3"]), ([1, 0, 2, 2], ["66", "16.5", "6"])];
    for ([first_row, first_col, last_row, last_col], said) in sums {
        window.state_mut().run(select(CellRange { first_row, first_col, last_row, last_col }));
        let stats = window.state_mut().vm().unwrap().stats.unwrap();
        assert_eq!([stats.sum.as_str(), &stats.average, &stats.count], said);
    }
    // The second tab is hidden in the file, and can be read all the same
    window.state_mut().act(SheetEvent::Sheet(1));
    window.run_steps(3);
    let vm = window.state_mut().vm().unwrap();
    assert_eq!((vm.shown.sheet, vm.sheets[1].visibility), (1, SheetVisibility::Hidden));
    assert!(vm.status.unwrap().starts_with("Archive"));
}

#[test]
fn the_keys_of_the_screen_do_what_a_workbook_has() {
    let mut window = window(&FakeSheet::default());
    let screen = window.state_mut();
    // Pages and fits are not of a sheet
    let vm = screen.vm().unwrap();
    for key in [Command::NextPage, Command::FirstPage, Command::FitWidth] {
        assert_eq!(event_of_key(key, &vm), None, "{key:?}");
    }
    screen.key(Command::ZoomIn);
    assert_eq!(screen.vm().unwrap().shown.zoom, 1.25);
    screen.key(Command::ZoomActual);
    screen.key(Command::ZoomOut);
    assert_eq!(screen.vm().unwrap().shown.zoom, 0.75);
    // The sheet list is closed at first; the drawer of a narrow window is another one
    assert!(!screen.vm().unwrap().is_sidebar_open);
    screen.key(Command::ToggleSidebar);
    assert!(screen.vm().unwrap().is_sidebar_open);
    screen.size = Breakpoint::Tablet;
    assert!(!screen.vm().unwrap().is_sidebar_open);
    screen.key(Command::ToggleSidebar);
    assert!(screen.vm().unwrap().is_sidebar_open);
    screen.act(SheetEvent::CloseDrawer);
    assert!(!screen.vm().unwrap().is_sidebar_open);
    // Go to opens over the grid, and Escape closes it
    screen.key(Command::Goto);
    assert!(screen.vm().unwrap().is_goto_open);
    screen.key(Command::Escape);
    assert!(!screen.vm().unwrap().is_goto_open && screen.left.is_empty());
    // The search and the menu are for others
    screen.key(Command::Search);
    screen.act(SheetEvent::More(MoreAction::Recalc));
    assert_eq!(screen.left, [Left::Do(PagedAction::OpenSearch), Left::More(MoreAction::Recalc)]);
}

#[test]
fn without_a_workbook_there_is_no_such_screen() {
    // The home screen comes then
    let mut window = window(&FakeSheet::default());
    assert!(window.state_mut().vm().is_some());
    window.state_mut().k.run(CommandRequest::of::<CloseAll>(())).unwrap();
    assert!(window.state_mut().vm().is_none());
}
