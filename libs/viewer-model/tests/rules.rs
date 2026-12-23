//! Limits, invalid input and the rules the ported cases do not reach.

#[path = "common/translate.rs"]
mod translate;

use std::collections::HashSet;
use translate::t;
use vd_contracts::*;
use vd_paged_view::layout::{PagedOptions, VisiblePages, layout_pages};
use vd_viewer_model::capabilities::*;
use vd_viewer_model::fit::{FitMode, fit_reference_page, zoom_for_fit, zoom_label};
use vd_viewer_model::format::*;
use vd_viewer_model::goto::resolve_cell_location;
use vd_viewer_model::keys::Command;
use vd_viewer_model::links::*;
use vd_viewer_model::more_items::*;
use vd_viewer_model::notifications::*;
use vd_viewer_model::outline::*;
use vd_viewer_model::pager::{clamp_index, parse_page_input};
use vd_viewer_model::palette::*;
use vd_viewer_model::recents::add_recent;
use vd_viewer_model::screen_commands::{PagedAction, PagedState, paged_action};
use vd_viewer_model::slide_show::{auto_advance_delay_ms, step_progress};
use vd_viewer_model::tabs::step_tab;
use vd_viewer_model::view_settings::*;
use vd_viewer_model::viewport::{compute_viewport_state, mounted_pages};
use vd_viewer_model::virtual_list::{ItemRange, build_offsets, index_at_offset, visible_items};

#[test]
fn paged_commands_drive_navigation_zoom_search_and_escape_in_order() {
    // Page 5 of 10 is shown
    // Escape closes the innermost thing
    // With full screen available
    // `$SRC` logic.test.ts "the paged command handler drives navigation, zoom, search and Escape in order"
    let state = PagedState { count: 10, current: 4, ..PagedState::default() };
    let commands = [
        Command::NextPage,
        Command::PreviousPage,
        Command::FirstPage,
        Command::LastPage,
        Command::ZoomIn,
        Command::ZoomOut,
        Command::ZoomActual,
        Command::FitWidth,
        Command::FitPage,
        Command::Search,
        Command::Goto,
        Command::Fullscreen,
    ];
    let got: Vec<PagedAction> = commands.iter().filter_map(|c| paged_action(*c, &state)).collect();
    use PagedAction::*;
    // Full screen is ignored when the host cannot do it
    assert_eq!(
        got,
        [
            GoTo(5),
            GoTo(3),
            GoTo(0),
            GoTo(9),
            ZoomIn,
            ZoomOut,
            SetZoom(1.0),
            SetFit(FitMode::Width),
            SetFit(FitMode::Page),
            OpenSearch,
            OpenGoto
        ]
    );
    let escape =
        |goto_open, search_open| paged_action(Command::Escape, &PagedState { goto_open, search_open, ..state });
    assert_eq!(escape(true, true), Some(CloseGoto));
    assert_eq!(escape(false, true), Some(CloseSearch));
    assert_eq!(escape(false, false), None);
    let can = PagedState { can_fullscreen: true, ..state };
    assert_eq!(paged_action(Command::Fullscreen, &can), Some(Fullscreen));
    // The shell's own commands, and an empty document
    for command in [Command::Open, Command::Copy, Command::Present, Command::ToggleNotes] {
        assert_eq!(paged_action(command, &can), None);
    }
    assert_eq!(paged_action(Command::LastPage, &PagedState::default()), Some(GoTo(-1)));
    assert_eq!(paged_action(Command::ToggleSidebar, &can), Some(ToggleSidebar));
    assert_eq!(paged_action(Command::SearchNext, &can), Some(SearchNext));
    assert_eq!(paged_action(Command::SearchPrevious, &can), Some(SearchPrevious));
}

#[test]
fn sizes_round_halves_up_and_change_unit_at_1024() {
    // 1280 B is exactly 1.25 KB: a tie
    // Values of `$SRC` `formatBytes` (`toFixed`)
    for (bytes, text) in [
        (0, "0 B"),
        (1023, "1023 B"),
        (1024, "1.0 KB"),
        (1280, "1.3 KB"),
        (1_048_575, "1024.0 KB"),
        (1_048_576, "1.0 MB"),
        (1_073_741_824, "1.0 GB"),
        (1 << 40, "1024.0 GB"),
    ] {
        assert_eq!(format_bytes(bytes), text);
    }
}

#[test]
fn numbers_are_grouped_with_two_decimals() {
    // Ties round away from zero
    // Special values keep their sign
    // Values of `n.toLocaleString("en", { maximumFractionDigits: 2 })`
    for (value, text) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (-0.001, "-0"),
        (1.005, "1.01"),
        (2.675, "2.68"),
        (-1.005, "-1.01"),
        (0.125, "0.13"),
        (999.995, "1,000"),
        (1_234_567.891, "1,234,567.89"),
        (100.0, "100"),
        (-2.5, "-2.5"),
        (1e21, "1,000,000,000,000,000,000,000"),
        (f64::NAN, "NaN"),
        (f64::INFINITY, "∞"),
        (f64::NEG_INFINITY, "-∞"),
    ] {
        assert_eq!(format_number(value), text, "{value}");
    }
}

#[test]
fn recent_dates_change_form_after_a_day_and_after_a_week() {
    // Six days back is a weekday, seven a date
    let day = |month, day| CivilDateTime { year: 2028, month, day, hour: 0, minute: 0, second: 0 };
    // 2028 is a leap year: 29 February lies between
    let when = |opened| format_recent_date(opened, day(3, 3), &t);
    assert_eq!(when(day(3, 4)), "Today");
    assert_eq!(when(day(3, 2)), "Yesterday");
    assert_eq!(when(day(3, 1)), "Wed");
    assert_eq!(when(day(2, 26)), "Sat");
    assert_eq!(when(day(2, 25)), "Feb 25");
}

#[test]
fn recent_files_are_labelled_and_capped() {
    let file = |id: &str, opened_at| RecentFile { name: id.into(), source_id: id.into(), kind: None, opened_at };
    let list = [file("a", 1), file("b", 2)];
    let now = CivilDateTime { year: 2028, month: 3, day: 3, hour: 12, minute: 0, second: 0 };
    // The stored time reaches the converter; here 1 is today and 2 yesterday
    let local = |ms: i64| CivilDateTime { day: if ms == 1 { 3 } else { 2 }, ..now };
    let described = describe_recents(&list, now, 1, local, &t);
    assert_eq!(described, [(&list[0], "Today".to_owned())]);
    assert_eq!(describe_recents(&list, now, 5, local, &t)[1].1, "Yesterday");
    // The newest first, without duplicates, at most `max`
    assert_eq!(add_recent(&list, file("c", 3), 2), [file("c", 3), file("a", 1)]);
    assert_eq!(add_recent(&list, file("b", 9), 20), [file("b", 9), file("a", 1)]);
    assert_eq!(add_recent(&[], file("a", 1), 0), []);
}

#[test]
fn kinds_have_product_names_and_icons() {
    // The design kind's name is whatever the catalog says
    // Icons follow the kind
    use DocumentKind::*;
    let kinds = [Word, Sheet, Slides, Pdf, Vector, Design];
    let labels: Vec<String> = kinds.iter().map(|k| format_kind_label(*k, &t)).collect();
    assert_eq!(
        labels,
        ["Word", "Excel", "PowerPoint", "PDF", "VectorCraft"]
            .iter()
            .copied()
            .chain([labels[5].as_str()])
            .collect::<Vec<_>>()
    );
    assert_eq!(labels[5], vd_kernel::i18n::t("ui.format.design", &[]));
    assert_eq!(kinds.map(icon_for_kind), ["file", "sheet", "slides", "pdf", "vector", "design"]);
}

#[test]
fn the_outline_stops_at_level_three_and_depth_eight() {
    // A chain of twelve nested headings
    let mut tree: Vec<OutlineItem> = Vec::new();
    for level in (1..=12).rev() {
        let target = OutlineTarget { kind: OutlineKind::Page, index: level * 2 };
        tree = vec![OutlineItem { title: level.to_string(), level, target, children: tree }];
    }
    let rows = flatten_outline_rows(&tree, &HashSet::new());
    assert_eq!(rows.len(), 9);
    assert_eq!(rows.iter().map(|r| r.level).collect::<Vec<_>>(), [1, 2, 3, 3, 3, 3, 3, 3, 3]);
    assert_eq!(rows[1].key, "0.0");
    // The last heading at or before the page holds it
    assert_eq!(active_outline_key(&rows, 1), None);
    assert_eq!(active_outline_key(&rows, 4), Some("0.0"));
    assert_eq!(active_outline_key(&rows, 5), Some("0.0"));
    assert_eq!(flatten_outline_rows(&[], &HashSet::new()), []);
}

#[test]
fn links_and_locations_refuse_what_names_nothing() {
    // Internal targets pass through
    // Cells outside the grid name nothing
    let none = |_: &str| None;
    let url = LinkTarget::Url { url: "https://example.com".into() };
    assert_eq!(resolve_navigation(&url, none), None);
    let bad = LinkTarget::Cell { sheet: "S".into(), reference: "nope".into() };
    assert_eq!(resolve_navigation(&bad, none), None);
    assert_eq!(resolve_navigation(&LinkTarget::Page { page: 3 }, none), Some(NavigationTarget::Page { page: 3 }));
    assert_eq!(resolve_navigation(&LinkTarget::Slide { slide: 2 }, none), Some(NavigationTarget::Slide { slide: 2 }));
    let end = LinkTarget::Action { action: ShowAction::EndShow };
    assert_eq!(resolve_navigation(&end, none), Some(NavigationTarget::ShowAction { action: ShowAction::EndShow }));
    // The last "!" separates; a lone quote is part of the name
    assert_eq!(parse_sheet_location("B3"), None);
    let split = |s| parse_sheet_location(s).map(|l| (l.sheet, l.reference));
    assert_eq!(split("a!b!C1"), Some(("a!b".into(), "C1".into())));
    assert_eq!(split("'x!A1"), Some(("'x".into(), "A1".into())));
    assert_eq!(split("'a\nb'!A1"), Some(("'a\nb'".into(), "A1".into())));
    assert_eq!(resolve_cell_location("XFE1", &["S"], 0), None);
    assert_eq!(resolve_cell_location("A1048577", &["S"], 0), None);
    assert_eq!(resolve_cell_location("XFD1048576", &["S"], 0).map(|c| (c.row, c.col)), Some((1_048_575, 16_383)));
}

#[test]
fn page_numbers_are_at_most_seven_digits() {
    // The limit and one past it
    assert_eq!(parse_page_input("0000001", u32::MAX), Some(0));
    assert_eq!(parse_page_input("00000001", u32::MAX), None);
    assert_eq!(parse_page_input("9999999", u32::MAX), Some(9_999_998));
    assert_eq!(parse_page_input("1", 0), None);
    assert_eq!(clamp_index(i64::MIN, i64::MIN), 0);
    assert_eq!(clamp_index(i64::MAX, i64::MAX), i64::MAX - 1);
}

#[test]
fn timings_and_zoom_survive_hostile_numbers() {
    // Progress stays in 0..1
    // Without a page the user's zoom is kept, clamped
    let step = |duration_ms, auto_advance_ms| ShowStep {
        slide: 0,
        click: 0,
        clicks: 0,
        transition: None,
        duration_ms,
        auto_advance_ms,
    };
    assert_eq!(auto_advance_delay_ms(&step(5.0, None), true), None);
    assert!(auto_advance_delay_ms(&step(f64::NAN, Some(1.0)), true).is_some_and(f64::is_nan));
    assert_eq!(step_progress(-1.0, 10.0), 0.0);
    assert_eq!(step_progress(99.0, 10.0), 1.0);
    // Zoom outside 0.1..8 and not a number
    let zoomed = |z| {
        update_view_settings(&DEFAULT_VIEW_SETTINGS, &ViewSettingsPatch { zoom: Some(z), ..Default::default() }).zoom
    };
    assert_eq!(zoomed(0.0), 0.1);
    assert_eq!(zoomed(f64::NAN), 1.0);
    assert_eq!(zoom_for_fit(FitMode::Page, 99.0, None, (0.0, 0.0), 0.0), 8.0);
    assert_eq!(zoom_label(FitMode::Width, 2.0, "W", "P"), "W");
    assert_eq!(zoom_label(FitMode::None, 1.125, "W", "P"), "113%");
    let page = SizePt { w: 10.0, h: 20.0 };
    assert_eq!(fit_reference_page(FitMode::Page, &[page], -3, PageLayoutMode::Single), Some(page));
}

#[test]
fn a_patch_changes_only_what_it_names_and_the_word_view_follows() {
    // Compared as a whole
    // Four fields are patched
    // The rest stay at their defaults
    // The Word view takes the mode it is given
    let patch = ViewSettingsPatch {
        layout: Some(PageLayoutMode::Facing),
        app_theme: Some(AppTheme::Dark),
        show_markup: Some(false),
        show_field_codes: Some(true),
        ..ViewSettingsPatch::default()
    };
    let view = update_view_settings(&DEFAULT_VIEW_SETTINGS, &patch);
    let expected = ViewSettings {
        layout: PageLayoutMode::Facing,
        app_theme: Some(AppTheme::Dark),
        show_markup: false,
        show_field_codes: true,
        ..DEFAULT_VIEW_SETTINGS
    };
    assert_eq!(view, expected);
    let word = word_view_from(&view, WordMode::Read);
    assert_eq!(
        word,
        WordView {
            mode: WordMode::Read,
            markup: false,
            field_codes: true,
            paper: PaperTheme::Light,
            web_width_pt: None
        }
    );
}

#[test]
fn capabilities_cover_every_feature_and_only_none_hides() {
    // A missing entry is not "none"
    assert_eq!(VIEWER_FEATURES.len(), 31);
    assert_eq!(VIEWER_FEATURES.iter().map(|f| f.id()).collect::<HashSet<_>>().len(), 31);
    // An engine that reads nothing caps every open and the recalculation
    let all: PlatformCapabilities = VIEWER_FEATURES.iter().map(|f| (*f, Support::Partial)).collect();
    let caps = derive_capabilities(&all, &EngineCapabilities::default());
    let hidden: Vec<&str> =
        VIEWER_FEATURES.iter().filter(|f| !is_feature_visible(&caps, **f)).map(|f| f.id()).collect();
    assert_eq!(hidden, ["open.word", "open.sheet", "open.slides", "open.password", "open.legacy", "sheet.recalc"]);
    assert!(is_feature_visible(&PlatformCapabilities::new(), ViewerFeature::Print));
}

#[test]
fn the_menu_cuts_at_eight_and_follows_the_embedding_shell() {
    // The embedding shell drops the theme
    // A PDF has no markup items
    let view = DEFAULT_VIEW_SETTINGS;
    let context = MoreContext {
        kind: DocumentKind::Word,
        view: &view,
        capabilities: None,
        notes_open: false,
        embedded: false,
        can_reopen_as_text: true,
    };
    let ids = |c: &MoreContext<'_>| build_more_items(c, &t).iter().map(|i| i.id).collect::<Vec<_>>();
    // Nine rows would fit a Word document: the ninth is cut
    assert_eq!(ids(&context).len(), 8);
    assert!(!ids(&context).contains(&"reopen-as-text"));
    let embedded = MoreContext { embedded: true, ..context };
    assert_eq!(
        ids(&embedded),
        ["layout", "markup", "field-codes", "paper", "status", "properties", "shortcuts", "reopen-as-text"]
    );
    let pdf = MoreContext { kind: DocumentKind::Pdf, ..context };
    assert_eq!(ids(&pdf), ["layout", "paper", "status", "theme", "properties", "shortcuts", "reopen-as-text"]);
    assert_eq!(cycle(&[1, 2], 7), 1);
    assert_eq!(cycle::<u8>(&[], 7), 7);
}

#[test]
fn notifications_show_four_and_count_without_overflow() {
    // The count saturates
    let input = |m: &str| NotificationInput {
        level: NotificationLevel::Info,
        message: m.into(),
        title: None,
        action_label: None,
    };
    let mut list = Vec::new();
    for m in ["1", "2", "3", "4"] {
        list = push_notification(&list, &input(m), m);
    }
    // Four fit, the fifth pushes the first out, a repeat does not
    assert_eq!(list.len(), 4);
    assert_eq!(push_notification(&list, &input("5"), "5")[0].id, "2");
    assert_eq!(push_notification(&list, &input("1"), "x")[0].count, 2);
    list[0].count = u32::MAX;
    assert_eq!(push_notification(&list, &input("1"), "x")[0].count, u32::MAX);
}

#[test]
fn palette_offers_unknown_ids_nothing_and_cuts_on_utf16_offsets() {
    assert_eq!(command_action("no-such"), None);
    assert_eq!(command_action("properties"), Some(PaletteAction::Panel(Panel::Info)));
    assert_eq!(command_action("theme-dark"), Some(PaletteAction::Theme(AppTheme::Dark)));
    // The emoji takes two units: "cd" starts at 4
    let parts = text_parts("ab😀cd", &[TextRange { start: 4, end: 6 }]);
    assert_eq!(parts.iter().map(|p| (p.text.as_str(), p.marked)).collect::<Vec<_>>(), [("ab😀", false), ("cd", true)]);
    assert_eq!(move_active(i64::MAX, 1, 3), i64::MAX.rem_euclid(3));
}

#[test]
fn lists_without_items_have_one_offset() {
    // Nothing to search, so the first index
    assert_eq!(build_offsets(&[], 10.0), [0.0]);
    assert_eq!(index_at_offset(&[0.0], 50.0), 0);
    assert_eq!(index_at_offset(&[], 50.0), 0);
    assert_eq!(index_at_offset(&[0.0, 10.0, 20.0], -5.0), 0);
}

#[test]
fn a_gap_in_the_middle_reads_the_first_visible_page_and_two_pages_stay_mounted_each_side() {
    // Nine pages of 100 CSS px with gaps of 16: tops at 16, 132, 248, 364, 480; every expected value is `$SRC`'s
    let size = SizePt { w: 75.0, h: 75.0 };
    let mode = PageLayoutMode::Continuous;
    let options = PagedOptions {
        zoom: 1.0,
        gap_css: 16.0,
        viewport_width_css: 1000.0,
        mode,
        current: None,
        device_pixel_ratio: None,
    };
    let layout = layout_pages(&[size; 9], &options);
    // One page fills the viewport: two neighbours on each side
    let one = compute_viewport_state(&layout, 480.0, 100.0);
    assert_eq!((one.current, mounted_pages(&layout, one.visible)), (Some(4), vec![2, 3, 4, 5, 6]));
    // The middle, 240, is in the gap between the second and the third page
    let gap = compute_viewport_state(&layout, 180.0, 120.0);
    assert_eq!(gap.visible, Some(VisiblePages { first: 1, last: 2 }));
    assert_eq!((gap.current, mounted_pages(&layout, gap.visible)), (Some(1), vec![0, 1, 2, 3, 4]));
    // Only a gap in view
    let none = compute_viewport_state(&layout, 118.0, 10.0);
    assert_eq!((none.visible, none.current, mounted_pages(&layout, none.visible)), (None, None, vec![]));
}

#[test]
fn a_list_range_ends_with_the_last_item_and_a_step_of_zero_starts_at_the_first_tab() {
    // Values of `$SRC` `visibleItems` for items of 10, 20 and 30 px with gaps of 5
    let offsets = build_offsets(&[10.0, 20.0, 30.0], 5.0);
    assert_eq!(visible_items(&offsets, 60.0, 50.0, 1), ItemRange { first: 1, last: 2 });
    // `stepTab` without an active tab: zero counts as forward
    assert_eq!(step_tab(&["a", "b", "c"], None, 0), Some("a"));
    assert_eq!(step_tab(&["a", "b", "c"], Some("b"), 0), Some("b"));
}
