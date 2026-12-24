//! One example of every component of the design (ARCHITECTURE §21.4), with the sample data of the design file. The
//! gallery shows them, and `cargo xtask design` puts each next to the same component of the design.

use std::collections::HashSet;

use eframe::egui::{Rect, Ui, Vec2, vec2};
use vd_contracts::{
    CivilDateTime, DocumentKind, ErrorDescription, OutlineItem, OutlineKind, OutlineTarget, RecentFile, SearchSignal,
    SheetSummary, SheetVisibility, SizePt, Snippet, TextRange, Warning, WarningCode,
};
use vd_ui_kit::icons::IconName;
use vd_ui_kit::paged_list::PageNoun;
use vd_ui_kit::theme::ColorToken;
use vd_ui_kit::thumbnails::{ThumbnailList, render_thumbnails};
use vd_ui_kit::widgets::{
    Banner, Button, CellBar, Confirm, DocumentDetails, DocumentTab, DocumentTabs, EmptyState, FileChip, GoTo, GoToNoun,
    IconButton, Look, NotesPanel, Pager, PagerNoun, Palette, SearchBar, SheetStats, SheetTabs, ShowBar, Sidebar,
    SidebarContent, SidebarTab, SlideGrid, StatusBar, TestId, TopBar, Zoom, render_banner, render_button,
    render_cell_bar, render_confirm, render_details_dialog, render_document_tabs, render_empty_state,
    render_engine_stopped, render_error_state, render_file_chip, render_fit_dropdown, render_go_to, render_icon_button,
    render_loading_bar, render_more_menu, render_notes, render_notifications, render_outline, render_outline_filter,
    render_page_indicator, render_page_input, render_palette, render_password_dialog, render_search_bar,
    render_sheet_list, render_sheet_tabs, render_shortcuts_dialog, render_show_bar, render_sidebar,
    render_sidebar_tabs, render_skeleton, render_slide_grid, render_status_bar, render_top_bar, render_view_only_badge,
    render_warnings_dialog, render_zoom,
};
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreAction, MoreItem};
use vd_viewer_model::outline::{OutlineRow, flatten_outline_rows};
use vd_viewer_model::palette::{PaletteAction, PaletteGroup, PaletteMode, PaletteRow, PaletteSection, Panel};

/// A component in a window of its own.
pub struct DesignPart {
    /// The name in the design file, where the design has the component
    pub name: &'static str,
    pub size: Vec2,
    /// It lies over the window, so the gallery shows it alone
    pub over_window: bool,
    pub draw: fn(&mut Ui, Look),
}

/// Every component in the order of ARCHITECTURE §21.4.
pub fn design_parts() -> Vec<DesignPart> {
    let new =
        |name, width, height, over_window, draw| DesignPart { name, size: vec2(width, height), over_window, draw };
    // Most lie in the page; the others take the whole window
    let part = |name, width, height, draw| new(name, width, height, false, draw);
    let over = |name, width, height, draw| new(name, width, height, true, draw);
    vec![
        // Controls
        part("Button", 420.0, 60.0, buttons),
        part("IconButton", 420.0, 60.0, icon_buttons),
        part("MoreMenu", 320.0, 170.0, more_menu),
        part("PageInput", 420.0, 60.0, page_input),
        part("GoToPopover", 320.0, 110.0, go_to),
        part("ZoomControl", 420.0, 60.0, zoom),
        part("FitDropdown", 420.0, 60.0, fit),
        part("ViewOnlyBadge", 420.0, 60.0, badge),
        // Feedback
        over("Toast", 460.0, 330.0, toasts),
        over("ConfirmModal", 560.0, 340.0, confirm),
        part("LoadingBar", 420.0, 40.0, loading),
        part("Skeleton", 420.0, 560.0, skeleton),
        // Chrome
        part("TopBar", 1000.0, 260.0, top_bars),
        part("SearchBar", 900.0, 130.0, search_bars),
        part("StatusBar", 900.0, 50.0, status_bar),
        part("CellBar", 900.0, 150.0, cell_bars),
        part("SheetTabs", 900.0, 60.0, sheet_tabs),
        part("SidebarTabs", 264.0, 60.0, sidebar_tabs),
        part("Sidebar", 820.0, 364.0, sidebars),
        part("OutlineTree", 264.0, 200.0, outline),
        part("SheetList", 264.0, 160.0, sheet_list),
        part("DocumentTabs", 900.0, 60.0, document_tabs),
        part("NotesPanel", 544.0, 200.0, notes),
        part("PageIndicator", 200.0, 60.0, page_indicator),
        part("Banner", 900.0, 60.0, banner),
        // Dialogs and states
        over("PasswordModal", 560.0, 340.0, password),
        over("WarningsModal", 560.0, 340.0, warnings),
        over("PropertiesModal", 620.0, 460.0, properties),
        over("ShortcutsModal", 620.0, 900.0, shortcuts),
        part("EmptyState", 800.0, 480.0, empty),
        part("ErrorState", 800.0, 324.0, error),
        part("EngineStopped", 800.0, 324.0, stopped),
        part("FileChip", 700.0, 60.0, chips),
        over("CommandPalette", 900.0, 640.0, palette),
        over("SlideshowOverlay", 900.0, 96.0, show_bar),
        part("SlideGrid", 900.0, 420.0, slide_grid),
        // Without pixels of the engine: only the frame of a thumbnail
        part("ThumbnailList", 200.0, 380.0, thumbnails),
    ]
}

/// Side by side with the space of the design's examples.
fn in_a_row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        // The gap of the examples in the design
        ui.spacing_mut().item_spacing.x = 12.0;
        content(ui);
    });
}

/// The surface of the sidebar around a part that has none of its own.
fn on_sidebar(ui: &mut Ui, look: Look, content: impl FnOnce(&mut Ui)) {
    let frame = eframe::egui::Frame::NONE.fill(ColorToken::Sidebar.color32(look.theme)).inner_margin(8.0);
    frame.show(ui, |ui| {
        // As wide as the sidebar, however short its rows are
        ui.set_min_width(ui.available_width());
        content(ui);
    });
}

fn buttons(ui: &mut Ui, look: Look) {
    // The label names it in the test id too
    let button = |label: &str, primary| Button {
        test_id: TestId::from(format!("gallery-{label}")),
        label: label.to_owned(),
        primary,
        enabled: true,
    };
    // Secondary, then the one action of a view
    in_a_row(ui, |ui| {
        render_button(ui, look, &button("Try again", false));
        render_button(ui, look, &button("Open", true));
    });
}

fn icon_buttons(ui: &mut Ui, look: Look) {
    // The label is only the tooltip here
    let icon = |id: &'static str, icon| IconButton::new(id, icon, "Search".into());
    // Plain, on, disabled
    in_a_row(ui, |ui| {
        render_icon_button(ui, look, &icon("plain", IconName::Search));
        render_icon_button(ui, look, &IconButton { active: Some(true), ..icon("on", IconName::Search) });
        render_icon_button(ui, look, &IconButton { enabled: false, ..icon("disabled", IconName::Info) });
        render_icon_button(ui, look, &icon("full", IconName::Full));
    });
}

fn more_items() -> Vec<MoreItem> {
    // What an item does is not asked here
    let item = |id, icon, label: &str, value: Option<&str>, shortcut| MoreItem {
        id,
        icon,
        label: label.into(),
        value: value.map(Into::into),
        shortcut,
        action: MoreAction::Properties,
    };
    // With a value, with nothing, with a shortcut
    vec![
        item("theme", "theme", "Theme", Some("Light"), None),
        item("properties", "info", "Document properties", None, None),
        item("shortcuts", "keyboard", "Keyboard shortcuts", None, Some("F1")),
    ]
}

fn more_menu(ui: &mut Ui, look: Look) {
    render_more_menu(ui, look, &more_items(), &mut Vec::new());
}

fn page_input(ui: &mut Ui, look: Look) {
    let accepts = |_: &str| true;
    let pager = |noun, value, total| Pager { noun, value, total, accepts: &accepts };
    // A document and a presentation
    in_a_row(ui, |ui| {
        ui.push_id("page", |ui| render_page_input(ui, look, &pager(PagerNoun::Page, 3, 24), &mut Vec::new()));
        ui.push_id("slide", |ui| render_page_input(ui, look, &pager(PagerNoun::Slide, 5, 30), &mut Vec::new()));
    });
}

fn go_to(ui: &mut Ui, look: Look) {
    render_go_to(ui, look, &GoTo { noun: GoToNoun::Cell, initial: "Sheet2!B3", accepts: &|_| true });
}

fn a_zoom() -> Zoom {
    Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: false }
}

fn zoom(ui: &mut Ui, look: Look) {
    render_zoom(ui, look, &a_zoom(), &mut Vec::new());
}

fn fit(ui: &mut Ui, look: Look) {
    render_fit_dropdown(ui, look, FitMode::Width, &mut Vec::new());
}

fn badge(ui: &mut Ui, look: Look) {
    render_view_only_badge(ui, look);
}

fn toasts(ui: &mut Ui, look: Look) {
    let within = ui.ctx().content_rect();
    render_notifications(ui.ctx(), look, within, &super::notifications(), &mut Vec::new());
}

fn confirm(ui: &mut Ui, look: Look) {
    render_confirm(ui.ctx(), look, &Confirm::large_file(84 * 1024 * 1024, "Budget_2026.xlsx"));
}

fn loading(ui: &mut Ui, look: Look) {
    render_loading_bar(ui, look, Some(35.0));
}

fn skeleton(ui: &mut Ui, look: Look) {
    render_skeleton(ui, look);
}

fn top_bars(ui: &mut Ui, look: Look) {
    // Nothing is typed in the pictures
    let accepts = |_: &str| true;
    let (zoom, more) = (a_zoom(), more_items());
    let pager = |noun, value, total| Pager { noun, value, total, accepts: &accepts };
    // Text document, sheet, presentation, phone
    let word = TopBar {
        kind: DocumentKind::Word,
        name: "Report_Q3.docx",
        phone: false,
        sidebar_open: true,
        search_open: false,
        pager: Some(pager(PagerNoun::Page, 3, 24)),
        zoom: Some(&zoom),
        fit: Some(FitMode::Width),
        can_fullscreen: true,
        more: &more,
    };
    // A sheet has no pages to step through
    let sheet = TopBar {
        kind: DocumentKind::Sheet,
        name: "Budget_2026.xlsx",
        sidebar_open: false,
        pager: None,
        fit: None,
        ..word
    };
    let slides = TopBar {
        kind: DocumentKind::Slides,
        name: "Pitch_Deck.pptx",
        sidebar_open: false,
        pager: Some(pager(PagerNoun::Slide, 5, 30)),
        ..word
    };
    // No room for zoom and fit
    let phone = TopBar { phone: true, sidebar_open: false, zoom: None, fit: None, ..word };
    // Each in the width it is made for
    for (index, (bar, width)) in [(word, 976.0), (sheet, 976.0), (slides, 976.0), (phone, 390.0)].iter().enumerate() {
        ui.push_id(index, |ui| {
            ui.set_max_width(*width);
            render_top_bar(ui, look, bar, &mut Vec::new());
        });
    }
}

fn search_bars(ui: &mut Ui, look: Look) {
    // The third of 17 hits
    let found = SearchBar {
        query: "budget forecast",
        match_case: false,
        total: 17,
        position: Some(2),
        searching: false,
        place: None,
        suggestions: &[],
        phone: false,
    };
    // Nothing found: said in words, with words of the document that come close
    let words = ["budget".to_owned(), "buzz".to_owned()];
    let none = SearchBar { query: "zzz", match_case: true, total: 0, position: None, suggestions: &words, ..found };
    ui.push_id("found", |ui| render_search_bar(ui, look, &found, &mut Vec::new()));
    ui.push_id("none", |ui| render_search_bar(ui, look, &none, &mut Vec::new()));
}

fn status_bar(ui: &mut Ui, look: Look) {
    let status = StatusBar { left: "Page 3 of 24", mode: Some("Continuous"), zoom: Some(1.0) };
    render_status_bar(ui, look, &status);
}

fn cell_bars(ui: &mut Ui, look: Look) {
    render_cell_bar(ui, look, &CellBar { address: "B6", formula: "=SUM(B2:B5)", phone: false });
}

fn sheets() -> Vec<SheetSummary> {
    let sheet = |name: &str, visibility| SheetSummary { name: name.into(), visibility, tab_color: None };
    // The last one is hidden in the file
    vec![
        sheet("Summary", SheetVisibility::Visible),
        sheet("Budget", SheetVisibility::Visible),
        sheet("Archive", SheetVisibility::Hidden),
    ]
}

fn sheet_tabs(ui: &mut Ui, look: Look) {
    let stats = SheetStats { sum: "10,140".into(), average: "2,535".into(), count: "4".into() };
    render_sheet_tabs(ui, look, &SheetTabs { sheets: &sheets(), active: 1, stats: Some(&stats) });
}

fn sidebar_tabs(ui: &mut Ui, look: Look) {
    render_sidebar_tabs(ui, look, SidebarTab::Thumbs);
}

/// The headings of the design's example.
fn outline_rows() -> Vec<OutlineRow> {
    let item = |title: &str, level, index, children| OutlineItem {
        title: title.into(),
        level,
        target: OutlineTarget { kind: OutlineKind::Page, index },
        children,
    };
    // Two levels, the second heading closed
    let items = [
        item("Quarterly report", 1, 0, vec![item("Summary", 2, 0, vec![]), item("Budget forecast", 2, 2, vec![])]),
        item("Appendix", 1, 5, vec![item("Sources", 2, 6, vec![])]),
    ];
    // The key of a heading is its path
    flatten_outline_rows(&items, &HashSet::from(["1".to_owned()]))
}

fn outline(ui: &mut Ui, look: Look) {
    on_sidebar(ui, look, |ui| render_outline(ui, look, &outline_rows(), Some("0.1"), &mut Vec::new()));
}

fn sheet_list(ui: &mut Ui, look: Look) {
    on_sidebar(ui, look, |ui| {
        render_sheet_list(ui, look, &sheets(), 1);
    });
}

/// Outline, slides and sheets side by side.
fn sidebars(ui: &mut Ui, look: Look) {
    ui.columns(3, |columns| {
        // Only text documents have two views
        let text = Sidebar { tab: Some(SidebarTab::Outline), drawer: false };
        let plain = Sidebar { tab: None, drawer: false };
        columns[0].push_id("text", |ui| {
            render_sidebar(ui, look, &text, SidebarContent::Flows, |ui| {
                render_outline_filter(ui, look, "");
                render_outline(ui, look, &outline_rows(), Some("0.1"), &mut Vec::new());
            })
        });
        // The thumbnails scroll on their own
        columns[1].push_id("slides", |ui| {
            render_sidebar(ui, look, &plain, SidebarContent::Scrolls, |ui| thumbnails(ui, look))
        });
        // The sheets of a workbook
        columns[2].push_id("sheets", |ui| {
            render_sidebar(ui, look, &plain, SidebarContent::Flows, |ui| render_sheet_list(ui, look, &sheets(), 1))
        });
    });
}

fn document_tabs(ui: &mut Ui, look: Look) {
    let tab =
        |name: &str, kind, active, changed| DocumentTab { id: name.into(), name: name.into(), kind, active, changed };
    // Active, changed on disk, plain, and one that is still opening
    let tabs = [
        tab("Quarterly report.docx", DocumentKind::Word, true, false),
        tab("Budget 2026.xlsx", DocumentKind::Sheet, false, true),
        tab("Roadmap.pptx", DocumentKind::Slides, false, false),
    ];
    // The strip scrolls when they do not fit
    let strip = DocumentTabs { tabs: &tabs, opening: &["Contract.pdf".into()], phone: false };
    render_document_tabs(ui, look, &strip, &mut Vec::new());
}

fn notes(ui: &mut Ui, look: Look) {
    let text = "Start with the forecast. Mention that travel is lower than planned.";
    // Open and closed
    ui.push_id("open", |ui| render_notes(ui, look, &NotesPanel { open: true, text }));
    ui.add_space(12.0);
    ui.push_id("closed", |ui| render_notes(ui, look, &NotesPanel { open: false, text }));
}

fn page_indicator(ui: &mut Ui, look: Look) {
    render_page_indicator(ui, look, 3, 24);
}

fn banner(ui: &mut Ui, look: Look) {
    let banner = Banner { text: "Report_Q3.docx has changed on disk.", action: "Reload", phone: false };
    render_banner(ui, look, &banner);
}

fn password(ui: &mut Ui, look: Look) {
    render_password_dialog(ui.ctx(), look, true);
}

fn warnings(ui: &mut Ui, look: Look) {
    let warnings =
        [Warning { code: WarningCode::ImageSkipped, count: 2 }, Warning { code: WarningCode::ChartNotDrawn, count: 1 }];
    render_warnings_dialog(ui.ctx(), look, &warnings, 3);
}

fn properties(ui: &mut Ui, look: Look) {
    let details = DocumentDetails {
        name: "Report_Q3.docx",
        kind: DocumentKind::Word,
        source_format: "docx",
        bytes: 1_300_000,
        count: 24,
        // Both come from the file itself
        title: Some("Quarterly report"),
        author: Some("Finance team"),
        encrypted: false,
        // Another open file, which can be shown from here
        others: &[("2".into(), "Budget_2026.xlsx".into())],
    };
    render_details_dialog(ui.ctx(), look, &details);
}

fn shortcuts(ui: &mut Ui, look: Look) {
    render_shortcuts_dialog(ui.ctx(), look);
}

/// The clock of the examples: seconds of 24 March 2026, a day less for each negative day.
fn at(millis: i64) -> CivilDateTime {
    let day = 24_i64.saturating_add(millis.div_euclid(86_400_000));
    CivilDateTime { year: 2026, month: 3, day: u8::try_from(day).unwrap_or(1), hour: 9, minute: 0, second: 0 }
}

fn empty(ui: &mut Ui, look: Look) {
    let recent = |name: &str, kind, opened_at| RecentFile {
        name: name.into(),
        source_id: name.into(),
        kind: Some(kind),
        opened_at,
    };
    // Today and yesterday
    let recents =
        [recent("Report_Q3.docx", DocumentKind::Word, 0), recent("Budget_2026.xlsx", DocumentKind::Sheet, -86_400_000)];
    // No file is being dragged
    let state = EmptyState { recents: &recents, over: false, now: at(0), to_local: &at };
    render_empty_state(ui, look, &state, &mut Vec::new());
}

fn error(ui: &mut Ui, look: Look) {
    let error = ErrorDescription { key: "error.corrupt".into(), params: Vec::new() };
    render_error_state(ui, look, &error, true);
}

fn stopped(ui: &mut Ui, look: Look) {
    render_engine_stopped(ui, look);
}

fn chips(ui: &mut Ui, look: Look) {
    let chip = |kind, name: &str, compact| FileChip { kind, name: name.into(), compact };
    // The last one without its badge, as on a phone
    // Name, and the width it may take
    let chips = [
        (chip(DocumentKind::Word, "Report_Q3.docx", false), 260.0),
        (chip(DocumentKind::Sheet, "Budget_2026.xlsx", false), 260.0),
        (chip(DocumentKind::Slides, "Pitch_Deck.pptx", true), 160.0),
    ];
    in_a_row(ui, |ui| {
        for (chip, width) in &chips {
            ui.push_id(&chip.name, |ui| render_file_chip(ui, look, chip, *width));
        }
    });
}

/// A command and two hits of the text search.
fn palette_sections() -> Vec<PaletteSection> {
    let row = |id: &str, group, icon, title: &str| PaletteRow {
        id: id.into(),
        group,
        icon,
        title: title.into(),
        title_marks: Vec::new(),
        detail: None,
        shortcut: None,
        snippet: None,
        signals: Vec::new(),
        action: PaletteAction::Panel(Panel::Shortcuts),
    };
    // An excerpt from the middle of a text
    let snippet = Snippet {
        text: "the budget forecast for the next quarter is lower than planned".into(),
        marks: vec![TextRange { start: 4, end: 10 }],
        cut_before: true,
        cut_after: true,
    };
    // With a shortcut; with place, excerpt and what found it
    let commands = vec![
        PaletteRow {
            shortcut: Some("Ctrl+F"),
            title_marks: vec![TextRange { start: 0, end: 4 }],
            ..row("find", PaletteGroup::Commands, "search", "Find in document")
        },
        // A command without a shortcut
        row("theme", PaletteGroup::Commands, "theme", "Dark theme"),
    ];
    // A hit in a document
    let content = vec![PaletteRow {
        detail: Some("Page 3".into()),
        snippet: Some(snippet),
        signals: vec![SearchSignal::Exact, SearchSignal::Lexical],
        ..row("hit", PaletteGroup::Content, "file", "Report_Q3.docx")
    }];
    // In the order of the app
    vec![
        PaletteSection { group: PaletteGroup::Commands, label: "Commands".into(), rows: commands },
        PaletteSection { group: PaletteGroup::Content, label: "In your documents".into(), rows: content },
    ]
}

fn palette(ui: &mut Ui, look: Look) {
    let sections = palette_sections();
    let status = ["Searched 1 of 2 documents".to_owned()];
    // The second row is the highlighted one
    // More hits than are listed
    let palette = Palette {
        mode: PaletteMode::All,
        query: "budget",
        sections: &sections,
        active: 1,
        searching: false,
        can_show_more: true,
        status: &status,
    };
    render_palette(ui.ctx(), look, &palette, &mut Vec::new());
}

fn show_bar(ui: &mut Ui, look: Look) {
    let stage: Rect = ui.ctx().content_rect();
    ui.painter().rect_filled(stage, 0.0, ColorToken::Stage.color32(look.theme));
    render_show_bar(ui, look, stage, &ShowBar { page: 5, total: 30, is_shown: true });
}

/// Slides of the usual shape.
const SLIDE: SizePt = SizePt { w: 960.0, h: 540.0 };

fn slide_grid(ui: &mut Ui, look: Look) {
    let grid = SlideGrid { sizes: &[SLIDE; 8], current: 4, hidden: &[false, true] };
    render_slide_grid(ui, look, &grid, &|_| None);
}

fn thumbnails(ui: &mut Ui, look: Look) {
    // Four slides, the third one hidden in the show
    let list = ThumbnailList {
        document: "gallery",
        noun: PageNoun::Slide,
        sizes: &[SLIDE; 4],
        current: 1,
        hidden: &[false, false, true],
    };
    // No engine here, so the frames stay empty
    render_thumbnails(ui, look, &list, &|_| None);
}
