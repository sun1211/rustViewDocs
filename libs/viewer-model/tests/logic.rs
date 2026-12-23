//! The keyboard, pager, goto, formats, fit modes, More menu, viewport, lists and sheet selection of the DOM UI.

#[path = "common/keys.rs"]
mod press;
#[path = "common/translate.rs"]
mod translate;

use press::{ctrl, key, meta, word};
use std::collections::HashSet;
use translate::t;
use vd_contracts::{
    CivilDateTime, DocumentKind, ErrorParam, Freeze, OutlineItem, OutlineKind, OutlineTarget, PageLayoutMode,
    SheetGeometry, SizePt,
};
use vd_paged_view::layout::{PagedLayout, PagedOptions, VisiblePages, layout_pages};
use vd_viewer_model::capabilities::{PlatformCapabilities, Support, ViewerFeature};
use vd_viewer_model::fit::{FitMode, fit_reference_page, zoom_for_fit, zoom_label};
use vd_viewer_model::format::{describe_error_params, format_bytes, format_recent_date};
use vd_viewer_model::goto::{CellLocation, resolve_cell_location};
use vd_viewer_model::keys::{Command, KeyContext, KeyPress, command_for_key};
use vd_viewer_model::more_items::*;
use vd_viewer_model::outline::flatten_outline_rows;
use vd_viewer_model::pager::{clamp_index, page_input_text, parse_page_input};
use vd_viewer_model::sheet_selection::*;
use vd_viewer_model::view_settings::DEFAULT_VIEW_SETTINGS;
use vd_viewer_model::viewport::*;
use vd_viewer_model::virtual_list::{ItemRange, build_offsets, index_at_offset, visible_items};

fn slides() -> KeyContext {
    KeyContext { kind: Some(DocumentKind::Slides), ..word() }
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-03] maps the design's shortcuts to commands"
#[test]
fn f_ui_03_maps_the_designs_shortcuts_to_commands() {
    // Ctrl/Cmd chords first
    // Then the keys without a modifier
    // Each with the command of the design
    use Command::*;
    let chords = [
        ("f", Search),
        ("g", Goto),
        ("o", Open),
        ("=", ZoomIn),
        ("-", ZoomOut),
        ("0", ZoomActual),
        ("1", FitWidth),
        ("2", FitPage),
    ];
    // Ctrl and Cmd are equivalent
    for (name, command) in chords {
        assert_eq!(command_for_key(&ctrl(name), &word()), Some(command), "ctrl {name}");
        assert_eq!(command_for_key(&meta(name), &word()), Some(command), "meta {name}");
    }
    let plain = [
        ("F4", ToggleSidebar),
        ("F11", Fullscreen),
        ("PageDown", NextPage),
        ("PageUp", PreviousPage),
        ("Home", FirstPage),
        ("End", LastPage),
        ("Escape", Escape),
    ];
    for (name, command) in plain {
        assert_eq!(command_for_key(&key(name), &word()), Some(command), "{name}");
    }
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-14] tab keys: Ctrl/Cmd+W closes, Ctrl+Tab and Ctrl+PageDown/PageUp switch, Ctrl+T opens a file"
#[test]
fn f_ui_14_tab_keys() {
    use Command::*;
    // Both modifiers for every tab key
    for make in [ctrl, meta] {
        assert_eq!(command_for_key(&make("w"), &word()), Some(CloseTab));
        assert_eq!(command_for_key(&make("Tab"), &word()), Some(NextTab));
        assert_eq!(command_for_key(&KeyPress { shift: true, ..make("Tab") }, &word()), Some(PreviousTab));
        assert_eq!(command_for_key(&make("PageDown"), &word()), Some(NextTab));
        assert_eq!(command_for_key(&make("PageUp"), &word()), Some(PreviousTab));
        assert_eq!(command_for_key(&make("t"), &word()), Some(Open));
    }
    // An open dialog still owns the keyboard
    assert_eq!(command_for_key(&ctrl("w"), &KeyContext { modal: true, ..word() }), None);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-03] slides use arrows, N, G and F5; Word and Excel keep arrows for scrolling"
#[test]
fn f_ui_03_slides_use_arrows_n_g_and_f5() {
    // In a show-capable document
    use Command::*;
    let in_slides = |name| command_for_key(&key(name), &slides());
    assert_eq!(in_slides("ArrowRight"), Some(NextPage));
    assert_eq!(in_slides("ArrowLeft"), Some(PreviousPage));
    assert_eq!(in_slides("n"), Some(ToggleNotes));
    assert_eq!(in_slides("g"), Some(ToggleGrid));
    assert_eq!(in_slides("F5"), Some(Present));
    // Word keeps the arrows, and has no show, notes or grid
    for name in ["ArrowDown", "F5", "n"] {
        assert_eq!(command_for_key(&key(name), &word()), None, "{name}");
    }
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-03] typing in a field and open dialogs keep keys to themselves"
#[test]
fn f_ui_03_typing_and_dialogs_keep_keys_to_themselves() {
    use Command::*;
    let typing = KeyContext { typing: true, ..word() };
    assert_eq!(command_for_key(&key("n"), &KeyContext { typing: true, ..slides() }), None);
    assert_eq!(command_for_key(&key("0"), &typing), None);
    assert_eq!(command_for_key(&ctrl("f"), &typing), Some(Search));
    assert_eq!(command_for_key(&key("Escape"), &typing), Some(Escape));
    // A modal swallows everything except Escape
    let modal = KeyContext { modal: true, ..word() };
    assert_eq!(command_for_key(&ctrl("f"), &modal), None);
    assert_eq!(command_for_key(&key("PageDown"), &modal), None);
    assert_eq!(command_for_key(&key("Escape"), &modal), Some(Escape));
    // Enter steps through hits only while the find bar is open
    let searching = KeyContext { search_open: true, ..word() };
    assert_eq!(command_for_key(&key("Enter"), &searching), Some(SearchNext));
    assert_eq!(command_for_key(&KeyPress { shift: true, ..key("Enter") }, &searching), Some(SearchPrevious));
    assert_eq!(command_for_key(&key("Enter"), &word()), None);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-04] parses page numbers only when they are plain digits inside the document"
#[test]
fn f_ui_04_parses_page_numbers_only_when_plain_digits_inside_the_document() {
    // Pages are typed from 1 and kept from 0
    assert_eq!(parse_page_input("3", 10), Some(2));
    assert_eq!(parse_page_input(" 10 ", 10), Some(9));
    for bad in ["0", "11", "", "abc", "-2", "1e3", "3.5", "99999999"] {
        assert_eq!(parse_page_input(bad, 10), None, "{bad}");
    }
    // The box and the clamp
    assert_eq!(page_input_text(0), "1");
    assert_eq!(clamp_index(-5, 10), 0);
    assert_eq!(clamp_index(99, 10), 9);
    assert_eq!(clamp_index(3, 0), 0);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-04] resolves cell references with and without a sheet name"
#[test]
fn f_ui_04_resolves_cell_references_with_and_without_a_sheet_name() {
    // Without a name the current sheet is meant
    let sheets = ["Summary", "Budget 2026"];
    let at = |sheet, row, col| Some(CellLocation { sheet, row, col });
    assert_eq!(resolve_cell_location("D25", &sheets, 1), at(1, 24, 3));
    assert_eq!(resolve_cell_location("Summary!B3", &sheets, 1), at(0, 2, 1));
    assert_eq!(resolve_cell_location("summary!a1", &sheets, 1), at(0, 0, 0));
    // None of these name a cell
    for bad in ["", "Nope!A1", "A", "1A", "A0", "hello world"] {
        assert_eq!(resolve_cell_location(bad, &sheets, 0), None, "{bad}");
    }
}

/// A local date and time.
fn date(month: u8, day: u8, hour: u8) -> CivilDateTime {
    CivilDateTime { year: 2026, month, day, hour, minute: 0, second: 0 }
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-04] formats sizes, dates and error parameters"
#[test]
fn f_ui_04_formats_sizes_dates_and_error_parameters() {
    // Sizes first, then ages
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(50 * 1024 * 1024), "50.0 MB");
    // Month 11 here is `$SRC`'s zero-based 10
    let now = date(11, 4, 15);
    let when = |opened| format_recent_date(opened, now, &t);
    assert_eq!(when(date(11, 4, 9)), "Today");
    assert_eq!(when(date(11, 3, 23)), "Yesterday");
    assert_eq!(when(date(11, 1, 9)), "Sun");
    assert_eq!(when(date(9, 1, 9)), "Sep 1");
    let text = |s: &str| ErrorParam::Text(s.to_owned());
    // Only the byte limit becomes a size
    assert_eq!(
        describe_error_params(&[("limit", text("maxFileBytes")), ("max", ErrorParam::Number(52_428_800))]),
        [("limit", text("maxFileBytes")), ("max", text("50.0 MB"))]
    );
    let pages = [("limit", text("maxPages")), ("max", ErrorParam::Number(100))];
    assert_eq!(describe_error_params(&pages), pages);
}

const LETTER: SizePt = SizePt { w: 612.0, h: 792.0 };
const WIDE: SizePt = SizePt { w: 792.0, h: 612.0 };

// Ported: ui-dom/test/logic.test.ts "[F-UI-04] fit modes derive the zoom from the viewport and the user's zoom otherwise"
#[test]
fn f_ui_04_fit_modes_derive_the_zoom_from_the_viewport() {
    // The label follows the mode
    let viewport = (1000.0, 600.0);
    let wide = zoom_for_fit(FitMode::Width, 1.0, Some(LETTER), viewport, 0.0);
    let page = zoom_for_fit(FitMode::Page, 1.0, Some(LETTER), viewport, 0.0);
    // Fit page is limited by the height, fit width by the width
    assert!(wide > page);
    assert_eq!(zoom_for_fit(FitMode::None, 1.5, Some(LETTER), viewport, 0.0), 1.5);
    assert_eq!(zoom_for_fit(FitMode::Width, 1.25, Some(LETTER), (0.0, 0.0), 0.0), 1.25);
    assert_eq!(zoom_for_fit(FitMode::Width, 1.0, None, viewport, 0.0), 1.0);
    let label = |fit, zoom| zoom_label(fit, zoom, "Fit width", "Fit page");
    assert_eq!(label(FitMode::None, 1.256), "126%");
    assert_eq!(label(FitMode::Page, 1.0), "Fit page");
    // The widest page for fit width; the current one, clamped, for fit page
    let mixed = [LETTER, LETTER, WIDE];
    let pick = |fit, current| fit_reference_page(fit, &mixed, current, PageLayoutMode::Continuous);
    assert_eq!(pick(FitMode::Width, 0), Some(WIDE));
    assert_eq!(pick(FitMode::Page, 1), Some(LETTER));
    assert_eq!(pick(FitMode::Page, 99), Some(WIDE));
    assert_eq!(fit_reference_page(FitMode::Width, &[], 0, PageLayoutMode::Continuous), None);
}

/// A layout of `sizes` at a zoom, 16 px gaps, 1000 px viewport.
fn layout(sizes: &[SizePt], zoom: f64, mode: PageLayoutMode, current: Option<u32>) -> PagedLayout {
    let options =
        PagedOptions { zoom, gap_css: 16.0, viewport_width_css: 1000.0, mode, current, device_pixel_ratio: None };
    layout_pages(sizes, &options)
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-04] in the two-page layout fit width and fit page fit a whole spread, not one page"
#[test]
fn f_ui_04_in_the_two_page_layout_fits_a_whole_spread() {
    let pages = [LETTER, LETTER, LETTER, WIDE];
    let facing = |fit, current| fit_reference_page(fit, &pages, current, PageLayoutMode::Facing);
    assert_eq!(facing(FitMode::Width, 0), Some(SizePt { w: 1584.0, h: 612.0 }));
    // The cover alone, then 1-2, then the lone last page
    let spread = Some(SizePt { w: 1224.0, h: 792.0 });
    assert_eq!(facing(FitMode::Page, 0), spread);
    assert_eq!(facing(FitMode::Page, 1), spread);
    assert_eq!(facing(FitMode::Page, 2), spread);
    assert_eq!(facing(FitMode::Page, 3), Some(SizePt { w: 1584.0, h: 612.0 }));
    // The spread zoom is about half and the laid-out spread fits the viewport
    let viewport = (1000.0, 700.0);
    let reference = fit_reference_page(FitMode::Width, &pages, 0, PageLayoutMode::Continuous);
    let single = zoom_for_fit(FitMode::Width, 1.0, reference, viewport, 0.0);
    let double = zoom_for_fit(FitMode::Width, 1.0, facing(FitMode::Width, 0), viewport, 16.0);
    assert!(double < single * 0.6);
    let laid = layout(&pages, double, PageLayoutMode::Facing, Some(0));
    assert!(laid.width_css <= viewport.0 + 1.0);
}

/// The items of a kind with the default view and everything supported.
fn menu(kind: DocumentKind, capabilities: Option<&PlatformCapabilities>) -> Vec<MoreItem> {
    // Nothing embedded, notes closed
    let view = DEFAULT_VIEW_SETTINGS;
    let context =
        MoreContext { kind, view: &view, capabilities, notes_open: false, embedded: false, can_reopen_as_text: false };
    build_more_items(&context, &t)
}

fn recalc(support: Support) -> PlatformCapabilities {
    [(ViewerFeature::SheetRecalc, support)].into_iter().collect()
}

const KINDS: [DocumentKind; 3] = [DocumentKind::Word, DocumentKind::Sheet, DocumentKind::Slides];

// Ported: ui-dom/test/logic.test.ts "[F-UI-05] never holds more than eight items and has the right ones per format"
#[test]
fn f_ui_05_never_holds_more_than_eight_items() {
    // The cap holds for every kind
    let full = recalc(Support::Full);
    let ids = |kind| menu(kind, Some(&full)).iter().map(|i| i.id).collect::<Vec<_>>();
    for kind in KINDS {
        assert!(ids(kind).len() <= MAX_MORE_ITEMS);
    }
    // The exact lists
    assert_eq!(
        ids(DocumentKind::Word),
        ["layout", "markup", "field-codes", "paper", "status", "theme", "properties", "shortcuts"]
    );
    assert_eq!(ids(DocumentKind::Sheet), ["gridlines", "recalc", "status", "theme", "properties", "shortcuts"]);
    assert_eq!(ids(DocumentKind::Slides), ["notes", "slide-grid", "status", "theme", "properties", "shortcuts"]);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-05] offers recalculation only where the platform supports it, and cycles short lists"
#[test]
fn f_ui_05_offers_recalculation_only_where_supported_and_cycles_lists() {
    // Neither "none" nor unknown capabilities offer it
    // The layout item shows and cycles
    let none = recalc(Support::None);
    for caps in [Some(&none), None] {
        assert!(menu(DocumentKind::Sheet, caps).iter().all(|i| i.id != "recalc"));
    }
    assert_eq!(cycle(&["a", "b", "c"], "c"), "a");
    let first = &menu(DocumentKind::Word, None)[0];
    assert_eq!(first.value.as_deref(), Some("Continuous"));
    assert_eq!(first.action, MoreAction::Layout(PageLayoutMode::Single));
    // Nothing that edits, saves, shares or exports is offered
    let full = recalc(Support::Full);
    let labels: Vec<String> =
        KINDS.iter().flat_map(|k| menu(*k, Some(&full))).map(|i| i.label.to_lowercase()).collect();
    let labels = labels.join(" ");
    assert!(labels.contains("properties"), "labels are translated: {labels}");
    for word in ["save", "edit", "share", "export", "download", "print", "comment"] {
        assert!(!labels.contains(word), "{word} in {labels}");
    }
}

/// Twenty letter pages in a column.
fn column() -> PagedLayout {
    layout(&[LETTER; 20], 1.0, PageLayoutMode::Continuous, None)
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-06] mounts only the pages near the viewport and finds the page being read"
#[test]
fn f_ui_06_mounts_only_the_pages_near_the_viewport() {
    let layout_ = column();
    let state = compute_viewport_state(&layout_, 0.0, 800.0);
    assert_eq!(state.visible.map(|v| v.first), Some(0));
    assert_eq!(state.current, Some(0));
    let mounted = mounted_pages(&layout_, state.visible);
    assert!(mounted.len() < 8);
    assert_eq!(mounted.first(), Some(&0));
    // Far down the early pages are gone
    let down = compute_viewport_state(&layout_, layout_.height_css - 900.0, 800.0);
    assert!(!mounted_pages(&layout_, down.visible).contains(&0));
    assert_eq!(down.current, Some(19));
    // Single mode places one page only
    let single = layout(&[LETTER; 20], 1.0, PageLayoutMode::Single, Some(7));
    assert_eq!(mounted_pages(&single, Some(VisiblePages { first: 0, last: 3 })), Vec::<u32>::new());
    assert_eq!(mounted_pages(&single, Some(VisiblePages { first: 6, last: 8 })), [7]);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-06] scroll targets and zoom anchoring keep the reader's place"
#[test]
fn f_ui_06_scroll_targets_and_zoom_anchoring_keep_the_place() {
    // Page tops are 16 px below the viewport top
    let layout = column();
    let y = layout.pages[3].rect.y;
    assert_eq!(scroll_target_for(&layout, 0, 800.0, None), Some(0.0));
    assert_eq!(scroll_target_for(&layout, 3, 800.0, None), Some(y - 16.0));
    // A third of 900 is 300, which the offset cancels
    assert_eq!(scroll_target_for(&layout, 3, 900.0, Some(300.0)), Some(y));
    assert_eq!(scroll_target_for(&layout, 99, 800.0, None), None);
    assert_eq!(anchored_scroll_top(500.0, 1000.0, 2000.0), 1000.0);
    assert_eq!(anchored_scroll_top(500.0, 0.0, 2000.0), 0.0);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-06] finds list items by offset with binary search"
#[test]
fn f_ui_06_finds_list_items_by_offset() {
    // Offsets include the gap
    let offsets = build_offsets(&[100.0, 100.0, 200.0, 50.0], 10.0);
    assert_eq!(offsets, [0.0, 110.0, 220.0, 430.0, 490.0]);
    assert_eq!(index_at_offset(&offsets, 0.0), 0);
    assert_eq!(index_at_offset(&offsets, 109.0), 0);
    assert_eq!(index_at_offset(&offsets, 110.0), 1);
    assert_eq!(index_at_offset(&offsets, 10_000.0), 3);
    // Overscan widens by one item each side
    assert_eq!(visible_items(&offsets, 120.0, 50.0, 0), ItemRange { first: 1, last: 1 });
    assert_eq!(visible_items(&offsets, 120.0, 50.0, 1), ItemRange { first: 0, last: 2 });
    assert_eq!(visible_items(&[0.0], 0.0, 100.0, 2), ItemRange { first: 0, last: -1 });
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-06] flattens the outline to the visible rows and tracks collapsed branches"
#[test]
fn f_ui_06_flattens_the_outline_and_tracks_collapsed_branches() {
    // A heading with one child, then a leaf
    let item = |title: &str, level, index, children| OutlineItem {
        title: title.to_owned(),
        level,
        target: OutlineTarget { kind: OutlineKind::Page, index },
        children,
    };
    let tree = [item("A", 1, 0, vec![item("A.1", 2, 1, vec![])]), item("B", 1, 2, vec![])];
    let rows = flatten_outline_rows(&tree, &HashSet::new());
    let got: Vec<_> = rows.iter().map(|r| (r.title.as_str(), r.level, r.expandable)).collect();
    assert_eq!(got, [("A", 1, true), ("A.1", 2, false), ("B", 1, false)]);
    // Collapsing the first branch hides its child
    let collapsed = HashSet::from(["0".to_owned()]);
    let titles: Vec<_> = flatten_outline_rows(&tree, &collapsed).iter().map(|r| r.title.clone()).collect();
    assert_eq!(titles, ["A", "B"]);
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-07] moves within the used area and extends ranges from the anchor in any direction"
#[test]
fn f_ui_07_moves_within_the_used_area_and_extends_ranges() {
    // The used area is 100 by 10
    // Extending keeps the anchor
    use MoveKey::*;
    let at = |row, col| CellAddress { row, col };
    let go = |from, key, page| move_cell(from, key, page, 100, 10);
    assert_eq!(go(at(0, 0), ArrowUp, 10), at(0, 0));
    assert_eq!(go(at(0, 0), ArrowLeft, 10), at(0, 0));
    assert_eq!(go(at(99, 9), ArrowDown, 10), at(99, 9));
    assert_eq!(go(at(5, 2), PageDown, 20), at(25, 2));
    assert_eq!(go(at(5, 2), End, 20), at(5, 9));
    assert_eq!(go(at(5, 2), Home, 20), at(5, 0));
    let sel = extend_selection(&select_cell(at(5, 5)), at(2, 8));
    assert_eq!((sel.range.first_row, sel.range.last_row, sel.range.first_col, sel.range.last_col), (2, 5, 5, 8));
    assert_eq!(sel.active, at(5, 5));
    // The free end is the corner opposite the anchor
    assert_eq!(focus_cell(&select_cell(at(2, 2))), at(2, 2));
    assert_eq!(focus_cell(&sel), at(2, 8));
    let grown = extend_selection(&sel, go(focus_cell(&sel), ArrowDown, 10));
    assert_eq!(
        (grown.range.first_row, grown.range.last_row, grown.range.first_col, grown.range.last_col),
        (3, 5, 5, 8)
    );
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-07] scrolls the least needed to reveal a cell and never scrolls the frozen block"
#[test]
fn f_ui_07_scrolls_the_least_needed_and_never_the_frozen_block() {
    // One frozen row, 20 px rows
    // A cell in view does not move it
    let metrics = vd_grid_view::metrics::GridMetrics::new(SheetGeometry {
        col_widths_css: vec![],
        row_heights_css: vec![],
        default_col_width_css: 64.0,
        default_row_height_css: 20.0,
        hidden_cols: vec![],
        hidden_rows: vec![],
        freeze: Some(Freeze { rows: 1, cols: 0 }),
        merges: vec![],
        show_gridlines: true,
        show_headings: true,
        right_to_left: false,
        zoom: 1.0,
        used_rows: 100,
        used_cols: 10,
    });
    let reveal = |row, col, scroll| scroll_to_reveal(&metrics, CellAddress { row, col }, scroll, (400.0, 220.0));
    assert_eq!(reveal(3, 1, (0.0, 0.0)), (0.0, 0.0));
    // Row 50 ends at the bottom edge: 49*20+20 - (220-20-20)
    assert_eq!(reveal(50, 0, (0.0, 0.0)), (0.0, 820.0));
    assert_eq!(reveal(0, 0, (0.0, 300.0)), (0.0, 300.0));
}
