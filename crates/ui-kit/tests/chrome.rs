//! Bars, sidebar, tab strip, dialogs, states, palette and slide-show parts, driven through the accessibility tree as a
//! user or a screen reader meets them (card P5-03).
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::HashSet;

use common::{DARK, LIGHT, all, click, get, harness, label, press, shows, type_over, wait};
use eframe::egui::accesskit::Role;
use eframe::egui::{
    Color32, ColorImage, Context, Event, Key, Modifiers, PointerButton, Rect, TextureId, TextureOptions, Ui, pos2, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::NodeT;
use vd_contracts::{
    CivilDateTime, DocumentKind, ErrorDescription, ErrorParam, OutlineItem, OutlineKind, OutlineTarget, RecentFile,
    SearchSignal, SheetSummary, SheetVisibility, SizePt, Snippet, TextRange, Warning, WarningCode,
};
use vd_kernel::i18n::{Param, t};
use vd_ui_kit::theme::ColorToken;
use vd_ui_kit::widgets::*;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreContext, build_more_items};
use vd_viewer_model::outline::{OutlineRow, flatten_outline_rows};
use vd_viewer_model::palette::{PaletteAction, PaletteGroup, PaletteMode, PaletteRow, PaletteSection};
use vd_viewer_model::view_settings::DEFAULT_VIEW_SETTINGS;

/// Everything a screen reader could say about the widgets with this test id.
fn said<S>(h: &Harness<'_, S>, id: &str) -> Vec<String> {
    let texts = |node: egui_kittest::Node<'_>| {
        // Name, value and description, whichever it has
        let node = node.accesskit_node();
        [node.label(), node.value(), node.description()].into_iter().flatten().collect::<Vec<_>>().join(" ")
    };
    all(h, id).into_iter().map(texts).collect()
}

fn has<S>(h: &Harness<'_, S>, id: &str) -> bool {
    !all(h, id).is_empty()
}

/// The answer of a widget that nobody touches.
fn nothing<T>(_: T) {}

/// Draws something that answers nothing.
fn still<'a>(draw: impl Fn(&mut Ui) + 'a) -> Harness<'a, ()> {
    harness((), move |ui, ()| draw(ui))
}

// States

const NOW: CivilDateTime = CivilDateTime { year: 2026, month: 3, day: 24, hour: 9, minute: 0, second: 0 };

fn recents(count: i64) -> Vec<RecentFile> {
    // Newest first, as the feature keeps them
    let recent = |i| RecentFile {
        name: format!("file{i}.docx"),
        source_id: format!("id{i}"),
        kind: Some(DocumentKind::Word),
        opened_at: 1000 - i,
    };
    // As many as asked for
    (0..count).map(recent).collect()
}

/// The home screen with these files; the state collects what it reports.
fn home(files: Vec<RecentFile>, over: bool) -> Harness<'static, Vec<EmptyStateEvent>> {
    harness(Vec::new(), move |ui, out| {
        // The date is not what these tests are about
        let state = EmptyState { recents: &files, over, now: NOW, to_local: &|_| NOW };
        render_empty_state(ui, LIGHT, &state, out);
    })
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-08] the home state shows the drop zone, the three formats and no recents when there are none"
#[test]
fn f_ui_08_the_home_state_shows_the_drop_zone_the_formats_and_no_recents() {
    let mut h = home(Vec::new(), false);
    assert!(has(&h, "drop-zone"));
    assert_eq!(label(&h, "state-title"), "Drop a file here");
    assert_eq!(label(&h, "state-text"), "or open one from your device");
    // Icons only decorate, the names are read
    for (id, name) in [("format-word", "Word"), ("format-sheet", "Excel"), ("format-slides", "PowerPoint")] {
        assert_eq!(label(&h, id), name);
    }
    assert!(!has(&h, "recent-list") && !has(&h, "clear-recents"));
    // The one action
    click(&mut h, "open-file-button");
    assert_eq!(h.state(), &[EmptyStateEvent::Open]);
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-08] dragging over the zone highlights it and changes the hint; recents are listed newest first, at most five"
#[test]
fn f_ui_08_dragging_over_the_zone_changes_the_hint_and_five_recents_are_listed() {
    // A file is over the window
    let h = home(recents(7), true);
    assert_eq!(label(&h, "state-text"), "Release to open");
    assert_eq!(get(&h, "drop-zone").accesskit_node().is_selected(), Some(true));
    assert!(shows(&h, LIGHT, ColorToken::AccentTint));
    // The newest five, in their order
    let names: Vec<String> = all(&h, "recent-item").iter().map(|row| row.accesskit_node().label().unwrap()).collect();
    assert_eq!(names, ["file0.docx", "file1.docx", "file2.docx", "file3.docx", "file4.docx"]);
    assert_eq!(get(&home(Vec::new(), false), "drop-zone").accesskit_node().is_selected(), Some(false));
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-24] has no filter when every remembered file is already listed"
#[test]
fn the_filter_of_the_home_screen_reaches_files_the_list_does_not_show() {
    let mut h = home(recents(7), false);
    type_over(&mut h, "recent-filter", "file6");
    assert_eq!(said(&h, "recent-item").len(), 1);
    click(&mut h, "recent-item");
    // Nothing matches: said in words, and the list can still be cleared
    type_over(&mut h, "recent-filter", "zzz");
    assert!(!has(&h, "recent-item") && has(&h, "recent-filter-none"));
    click(&mut h, "clear-recents");
    assert_eq!(h.state(), &[EmptyStateEvent::OpenRecent("id6".into()), EmptyStateEvent::ClearRecents]);
    // Five files are all in the list, so there is nothing to look for
    assert!(!has(&home(recents(5), false), "recent-filter"));
}

// Ported: $SRC packages/ui-dom/test/search-app.test.tsx "[F-SEARCH-24] shows a filter when more files are remembered than listed, and finds the hidden ones by name, typos included"
#[test]
fn the_filter_of_the_home_screen_forgives_a_typo_and_ranks_what_it_finds() {
    let names = [
        "Budget 2026.xlsx",
        "Lease.docx",
        "Roadmap.pptx",
        "Handbook.pdf",
        "Logo.vectorcraft",
        "Screens.figcraft",
        "Notes.docx",
        "Archive.xlsx",
    ];
    let mut files = recents(8);
    files.iter_mut().zip(names).for_each(|(file, name)| file.name = name.to_owned());
    // The last three are not in the list
    let mut h = home(files, false);
    let listed = |h: &Harness<'static, Vec<EmptyStateEvent>>| -> Vec<String> {
        all(h, "recent-item").iter().map(|row| row.accesskit_node().label().unwrap()).collect()
    };
    assert_eq!(listed(&h), names[..5]);
    // One letter is missing
    type_over(&mut h, "recent-filter", "archve");
    assert_eq!(listed(&h), ["Archive.xlsx"]);
    // Several, among them one that the list hides
    type_over(&mut h, "recent-filter", "docx");
    let mut found = listed(&h);
    found.sort();
    assert_eq!(found, ["Lease.docx", "Notes.docx"]);
    // Cleared: the newest five
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    press(&mut h, Key::Backspace);
    assert_eq!(listed(&h), names[..5]);
}

/// The error screen; the state is the last answer.
fn error(error: ErrorDescription, can_retry: bool) -> Harness<'static, Vec<ErrorStateEvent>> {
    harness(Vec::new(), move |ui, out| out.extend(render_error_state(ui, LIGHT, &error, can_retry)))
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-08] the error state has one headline, a remediation line and its actions"
#[test]
fn f_ui_08_the_error_state_has_a_headline_a_remediation_line_and_its_actions() {
    // A failure with a size in its text
    let limit = ErrorDescription {
        key: "error.limit".into(),
        params: vec![("limit", ErrorParam::Text("maxFileBytes".into())), ("max", ErrorParam::Number(52_428_800))],
    };
    let mut h = error(limit, true);
    assert_eq!(label(&h, "state-title"), "This file can't be opened.");
    assert!(label(&h, "error-detail").contains("larger than this device can open (limit 50.0 MB)"));
    assert_eq!(get(&h, "error-state").accesskit_node().role(), Role::Alert);
    // Both actions, in the order of the screen
    assert_eq!(label(&h, "error-retry"), "Try again");
    assert_eq!(label(&h, "error-choose"), "Choose another file");
    click(&mut h, "error-retry");
    click(&mut h, "error-choose");
    assert_eq!(h.state(), &[ErrorStateEvent::Retry, ErrorStateEvent::Choose]);
    // Without a known file there is nothing to retry
    let unknown = error(ErrorDescription { key: "error.corrupt".into(), params: Vec::new() }, false);
    assert!(!has(&unknown, "error-retry") && has(&unknown, "error-choose"));
    assert!(has(&still(|ui| render_skeleton(ui, LIGHT)), "opening-skeleton"));
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-DESK-194] the stopped screen says the viewer stopped, offers one Restart button, and calls it"
#[test]
fn f_desk_194_the_stopped_screen_offers_one_restart_button() {
    let mut h = harness(0, |ui, restarts| *restarts += u32::from(render_engine_stopped(ui, LIGHT)));
    assert_eq!(label(&h, "state-title"), "The viewer stopped. Restart ViewDocs to continue.");
    assert_eq!(get(&h, "engine-stopped").accesskit_node().role(), Role::Alert);
    click(&mut h, "engine-restart");
    // One click, one start
    assert_eq!(*h.state(), 1);
}

// Dialogs

/// The password question; the state collects the answers.
fn password(retry: bool) -> Harness<'static, (bool, Vec<PasswordEvent>)> {
    harness((retry, Vec::new()), |ui, (retry, out)| out.extend(render_password_dialog(ui.ctx(), LIGHT, *retry)))
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-09] the password dialog asks, and a wrong password says so in words with an icon"
#[test]
fn f_ui_09_the_password_dialog_asks_and_says_that_a_password_was_wrong() {
    // The first time there is nothing wrong
    let first = password(false);
    assert_eq!(get(&first, "password-modal").accesskit_node().label().as_deref(), Some("Password required"));
    assert_eq!(get(&first, "password-input").accesskit_node().role(), Role::PasswordInput);
    assert!(!has(&first, "password-wrong"));
    // In words and read out at once
    let retry = password(true);
    let wrong = get(&retry, "password-wrong").accesskit_node();
    assert_eq!((wrong.label().as_deref(), wrong.role()), (Some("Incorrect password. Try again."), Role::Alert));
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-11] the password dialog submits what was typed, only when something was typed, and cancels"
#[test]
fn f_ui_11_the_password_dialog_submits_what_was_typed_and_cancels() {
    let mut h = password(false);
    // The field has the focus, and nothing typed is no password
    assert!(get(&h, "password-input").is_focused());
    assert!(get(&h, "password-open").accesskit_node().is_disabled());
    press(&mut h, Key::Enter);
    assert!(h.state().1.is_empty());
    get(&h, "password-input").type_text("s3cret");
    h.run_steps(2);
    press(&mut h, Key::Enter);
    assert!(h.state().1 == [PasswordEvent::Submit("s3cret".into())]);
    // Escape and the button both cancel
    press(&mut h, Key::Escape);
    click(&mut h, "password-cancel");
    assert!(h.state().1[1..] == [PasswordEvent::Cancel, PasswordEvent::Cancel]);
}

#[test]
fn a_password_is_forgotten_once_it_was_sent_and_never_printed() {
    let mut h = password(false);
    get(&h, "password-input").type_text("s3cret");
    h.run_steps(2);
    // Only dots are on the screen and in the accessibility tree
    assert!(!said(&h, "password-input")[0].contains("s3cret"));
    click(&mut h, "password-open");
    assert!(h.state().1 == [PasswordEvent::Submit("s3cret".into())]);
    // The field is empty at once, and undo does not bring the password back
    h.run_steps(2);
    assert!(get(&h, "password-open").accesskit_node().is_disabled());
    get(&h, "password-input").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert!(get(&h, "password-open").accesskit_node().is_disabled());
    assert_eq!(format!("{:?}", h.state().1), "[Submit(..)]");
    // After a wrong one the field is empty and has the focus again
    h.state_mut().0 = true;
    h.run_steps(3);
    assert!(get(&h, "password-input").is_focused() && get(&h, "password-open").accesskit_node().is_disabled());
}

fn details(kind: DocumentKind) -> DocumentDetails<'static> {
    DocumentDetails {
        name: "Report.docx",
        kind,
        source_format: "docx",
        bytes: 1536,
        count: 12,
        // What a file need not have
        title: None,
        author: None,
        encrypted: false,
        // The only open file
        others: &[],
    }
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-09] link, large-file, warnings, properties and shortcut dialogs show what they ask about"
#[test]
fn f_ui_09_the_dialogs_show_what_they_ask_about() {
    let link = Confirm::link("https://example.com/a?b=1".into());
    let h = still(|ui| nothing(render_confirm(ui.ctx(), LIGHT, &link)));
    assert_eq!(label(&h, "link-url"), "https://example.com/a?b=1");
    let large = Confirm::large_file(80 * 1024 * 1024, "");
    let h = still(|ui| nothing(render_confirm(ui.ctx(), LIGHT, &large)));
    assert!(label(&h, "confirm-message").contains("80.0 MB"));
    // One line each, and one for the fonts that the reader did not tell of
    let warnings =
        [Warning { code: WarningCode::ImageSkipped, count: 2 }, Warning { code: WarningCode::Repaired, count: 1 }];
    let mut h = harness(false, |ui, read| *read |= render_warnings_dialog(ui.ctx(), LIGHT, &warnings, 1));
    let lines = said(&h, "warning-line");
    assert_eq!(lines[0], "2 pictures couldn't be shown.");
    assert!(lines[1].contains("repaired for viewing"));
    assert!(lines[2].contains("1 font was replaced"));
    click(&mut h, "warnings-ok");
    assert!(*h.state());
    // The keys of the app
    let mut h = harness(false, |ui, read| *read |= render_shortcuts_dialog(ui.ctx(), LIGHT));
    let rows = said(&h, "shortcut-row");
    assert_eq!(rows.len(), 21);
    assert!(rows.contains(&"Search Ctrl/⌘ F".to_owned()), "{rows:?}");
    // The button has the focus, so Enter puts it away
    press(&mut h, Key::Enter);
    assert!(*h.state());
}

// Measured in `$SRC` apps/desktop/e2e/visual/baselines/darwin/dialog-{warnings,info,shortcuts}.light.png
#[test]
fn the_rows_of_a_dialog_stand_as_far_apart_as_in_v1() {
    // From the end of the last row to the button: the margins of both overlap, so it is the larger one
    let gap = |h: &Harness<'_, ()>, row: &str, button: &str| {
        get(h, button).rect().top() - all(h, row).last().unwrap().rect().bottom()
    };
    let replaced = [Warning { code: WarningCode::FontsSubstituted, count: 1 }];
    let h = still(|ui| nothing(render_warnings_dialog(ui.ctx(), LIGHT, &replaced, 1)));
    assert!((gap(&h, "warning-line", "warnings-ok") - 20.0).abs() < 0.5, "{}", gap(&h, "warning-line", "warnings-ok"));
    let alone = details(DocumentKind::Word);
    let h = still(|ui| nothing(render_details_dialog(ui.ctx(), LIGHT, &alone)));
    assert!((gap(&h, "info-row", "info-done") - 20.0).abs() < 0.5, "{}", gap(&h, "info-row", "info-done"));
    // The first row 8 under the title, the next one after a line of 20 and a gap of 6
    let (title, rows) = (get(&h, "modal-badge").rect(), all(&h, "info-row"));
    let (first, second) = (rows[0].rect().top(), rows[1].rect().top());
    assert!(
        (first - title.bottom() - 8.0).abs() < 0.5 && (second - first - 26.0).abs() < 0.5,
        "{title} {first} {second}"
    );
    // The list of the other files stands under the properties with the margin of those
    let others = [("d2".to_owned(), "Other.xlsx".to_owned())];
    let two = DocumentDetails { others: &others, ..details(DocumentKind::Word) };
    let h = still(|ui| nothing(render_details_dialog(ui.ctx(), LIGHT, &two)));
    assert!((gap(&h, "info-row", "open-files") - 16.0).abs() < 0.5, "{}", gap(&h, "info-row", "open-files"));
    // 6 of padding on both sides of a line of 20, and the line under it
    let h = still(|ui| nothing(render_shortcuts_dialog(ui.ctx(), LIGHT)));
    let rows = all(&h, "shortcut-row");
    let step = rows[1].rect().top() - rows[0].rect().top();
    assert!((step - 33.0).abs() < 0.1, "{step}");
}

#[test]
fn f_ui_09_the_properties_dialog_shows_what_is_known_and_the_other_files() {
    let others = [("d2".to_owned(), "Other.xlsx".to_owned())];
    // A protected file with title and author
    let known = DocumentDetails {
        encrypted: true,
        author: Some("A. Writer"),
        title: Some("Q3"),
        others: &others,
        ..details(DocumentKind::Word)
    };
    let mut h = harness(Vec::new(), |ui, out| out.extend(render_details_dialog(ui.ctx(), LIGHT, &known)));
    let rows = said(&h, "info-row").join("\n");
    for text in ["Report.docx", "DOCX", "1.5 KB", "Pages 12", "A. Writer", "Q3", "Password protected"] {
        assert!(rows.contains(text), "{text} in {rows}");
    }
    // Every way out
    click(&mut h, "open-file-item");
    click(&mut h, "info-close-file");
    click(&mut h, "info-done");
    assert_eq!(h.state(), &[DetailsEvent::Activate("d2".into()), DetailsEvent::CloseFile, DetailsEvent::Done]);
    // Without a title there is no row for it
    let slides = details(DocumentKind::Slides);
    let rows = said(&still(|ui| nothing(render_details_dialog(ui.ctx(), LIGHT, &slides))), "info-row").join("\n");
    assert!(rows.contains("Slides") && !rows.contains("Author"));
}

#[test]
fn fonts_are_told_once() {
    let told = [Warning { code: WarningCode::FontsSubstituted, count: 2 }];
    assert_eq!(warning_lines(&told, 5).len(), 1);
    assert_eq!(warning_lines(&[], 0), Vec::<String>::new());
}

// Bars

fn search<'a>() -> SearchBar<'a> {
    SearchBar {
        query: "budget",
        match_case: false,
        // The third of 17 hits, counted from 0
        total: 17,
        position: Some(2),
        searching: false,
        place: None,
        // Nothing special
        suggestions: &[],
        phone: false,
    }
}

/// The search bar; the state collects what it reports.
fn find(bar: SearchBar<'_>) -> Harness<'_, Vec<SearchBarEvent>> {
    harness(Vec::new(), move |ui, out| render_search_bar(ui, LIGHT, &bar, out))
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] the search bar shows the count, 'No results' in words, and the sheet of the hit"
#[test]
fn f_ui_10_the_search_bar_shows_the_count_no_results_and_the_sheet() {
    assert_eq!(label(&find(search()), "search-count"), "3 of 17");
    assert_eq!(label(&find(SearchBar { place: Some("Sheet2"), ..search() }), "search-count"), "3 of 17 in Sheet2");
    // Finished without a hit
    let none = SearchBar { total: 0, position: None, ..search() };
    let h = find(none);
    assert_eq!(label(&h, "search-count"), "No results");
    assert!(shows(&h, LIGHT, ColorToken::Danger));
    // While searching, and without a query, there is no verdict
    for bar in [SearchBar { searching: true, ..none }, SearchBar { query: "", ..none }] {
        assert!(!said(&find(bar), "search-count").concat().contains("No results"));
    }
}

#[test]
fn bars_below_one_another_are_apart_by_their_margins_alone() {
    let h = harness(Vec::new(), |ui, out| {
        render_search_bar(ui, LIGHT, &search(), out);
        // Ids of its own, as for another bar
        ui.push_id("second", |ui| render_search_bar(ui, LIGHT, &search(), out));
    });
    let bars = all(&h, "search-bar");
    // `.vd-search`: margin 8px 8px 0
    assert!((bars[1].rect().top() - bars[0].rect().bottom() - 8.0).abs() < 0.01, "{:?}", bars[1].rect());
}

#[test]
fn the_search_bar_reports_steps_case_words_and_closing() {
    let mut h = find(search());
    for id in ["search-next", "search-previous", "search-match-case", "search-close"] {
        click(&mut h, id);
    }
    // One event for each click
    let expected =
        [SearchBarEvent::Next, SearchBarEvent::Previous, SearchBarEvent::MatchCase(true), SearchBarEvent::Close];
    assert_eq!(h.state(), &expected);
    // Words are offered only when nothing was found, and then there is nothing to step to
    let words = ["budget".to_owned()];
    assert!(!has(&find(SearchBar { suggestions: &words, ..search() }), "search-suggestion"));
    let mut h = find(SearchBar { total: 0, position: None, suggestions: &words, ..search() });
    assert!(get(&h, "search-next").accesskit_node().is_disabled());
    click(&mut h, "search-suggestion");
    assert_eq!(h.state(), &[SearchBarEvent::Suggestion("budget".into())]);
}

fn sheets() -> Vec<SheetSummary> {
    let sheet = |name: &str, visibility| SheetSummary { name: name.into(), visibility, tab_color: None };
    vec![sheet("Summary", SheetVisibility::Visible), sheet("Archive", SheetVisibility::Hidden)]
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] the sheet tabs mark the active and hidden sheets and show Sum, Average and Count when there is a selection"
#[test]
fn f_ui_10_the_sheet_tabs_mark_active_and_hidden_sheets_and_show_the_figures() {
    let (sheets, stats) = (sheets(), SheetStats { sum: "10,140".into(), average: "2,535".into(), count: "4".into() });
    let tabs = SheetTabs { sheets: &sheets, active: 0, stats: Some(&stats) };
    let mut h = harness(None, |ui, chosen: &mut Option<u32>| *chosen = chosen.or(render_sheet_tabs(ui, LIGHT, &tabs)));
    let found = all(&h, "sheet-tab");
    let state: Vec<_> = found.iter().map(|tab| tab.accesskit_node().is_selected()).collect();
    assert_eq!(state, [Some(true), Some(false)]);
    // Hidden is told in words
    assert_eq!(said(&h, "sheet-tab"), ["Summary", "Archive hidden"]);
    assert_eq!(label(&h, "sheet-stats-sum"), "Sum: 10,140");
    assert_eq!(label(&h, "sheet-stats-average"), "Average: 2,535");
    assert_eq!(label(&h, "sheet-stats-count"), "Count: 4");
    // A hidden sheet can be chosen
    all(&h, "sheet-tab")[1].click();
    h.run_steps(2);
    assert_eq!(*h.state(), Some(1));
    // Without a selection there are no figures
    let plain = SheetTabs { stats: None, ..tabs };
    assert!(!has(&still(|ui| nothing(render_sheet_tabs(ui, LIGHT, &plain))), "sheet-stats-sum"));
    assert!(said(&still(|ui| nothing(render_sheet_list(ui, LIGHT, &sheets, 1))), "sheet-row")[1].contains("hidden"));
}

#[test]
fn the_scroll_buttons_move_the_sheet_tabs() {
    // More than fit
    let sheets: Vec<_> = (0..40).map(|i| SheetSummary { name: format!("Sheet {i}"), ..sheets()[0].clone() }).collect();
    let tabs = SheetTabs { sheets: &sheets, active: 0, stats: None };
    let mut h = still(|ui| nothing(render_sheet_tabs(ui, Look { reduced_motion: true, ..LIGHT }, &tabs)));
    let first = |h: &Harness<'_, ()>| all(h, "sheet-tab")[0].rect().left();
    let start = first(&h);
    // A step on, a step back
    click(&mut h, "sheet-tabs-right");
    assert_eq!(first(&h), start - 160.0);
    click(&mut h, "sheet-tabs-left");
    assert_eq!(first(&h), start);
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] notes, status, loading, indicator, toast, banner, cell bar and slide parts render"
#[test]
fn f_ui_10_the_thin_parts_render() {
    let notes = |open, text| move |ui: &mut Ui| nothing(render_notes(ui, LIGHT, &NotesPanel { open, text }));
    assert!(!has(&still(notes(false, "x")), "notes-body"));
    assert_eq!(label(&still(notes(true, "")), "notes-body"), "No notes for this slide.");
    assert_eq!(label(&still(notes(true, "Open with the problem")), "notes-body"), "Open with the problem");
    // Zoom is written in percent
    let status = StatusBar { left: "Page 3 of 24", mode: Some("Continuous"), zoom: Some(1.25) };
    let h = still(|ui| render_status_bar(ui, LIGHT, &status));
    let texts = ["status-left", "status-mode", "status-zoom"].map(|id| label(&h, id));
    assert_eq!(texts, ["Page 3 of 24", "Continuous", "125%"]);
    let h = still(|ui| nothing(render_loading_bar(ui, LIGHT, None)));
    assert_eq!(get(&h, "loading-bar").accesskit_node().role(), Role::ProgressIndicator);
    assert_eq!(label(&still(|ui| render_page_indicator(ui, LIGHT, 3, 24)), "page-indicator"), "3 / 24");
    // Said in words that nothing can be changed
    let cell = CellBar { address: "B7", formula: "=SUM(B2:B5)", phone: false };
    assert_eq!(label(&still(|ui| nothing(render_cell_bar(ui, LIGHT, &cell))), "cell-read-only"), "read-only");
    // One slide is the current one
    let size = SizePt { w: 960.0, h: 540.0 };
    let grid = SlideGrid { sizes: &[size; 2], current: 1, hidden: &[] };
    let h = still(|ui| nothing(render_slide_grid(ui, LIGHT, &grid, &|_| None)));
    let selected: Vec<_> = all(&h, "slide-grid-item").iter().map(|s| s.accesskit_node().is_selected()).collect();
    assert_eq!(selected, [Some(false), Some(true)]);
}

// `.vd-notes` has a line on top of its heading of 32 px. Drawn inside it, the slide above was 2 px wider than in v1.0
#[test]
fn the_line_of_the_notes_is_above_their_heading() {
    let h = still(|ui: &mut Ui| nothing(render_notes(ui, LIGHT, &NotesPanel { open: false, text: "x" })));
    let (strip, heading) = (get(&h, "notes-panel").rect(), get(&h, "notes-toggle").rect());
    assert_eq!((strip.height(), heading.height(), heading.top() - strip.top()), (33.0, 32.0, 1.0));
}

#[test]
fn the_banner_and_the_notes_answer_to_their_buttons() {
    // A file that has changed on disk
    let banner = Banner { text: "This file changed on disk.", action: "Reload", phone: false };
    let mut h = harness(Vec::new(), |ui, out| out.extend(render_banner(ui, LIGHT, &banner)));
    assert_eq!(said(&h, "banner"), ["This file changed on disk."]);
    assert_eq!(label(&h, "banner-action"), "Reload");
    click(&mut h, "banner-action");
    click(&mut h, "banner-dismiss");
    assert_eq!(h.state(), &[BannerEvent::Action, BannerEvent::Dismiss]);
    // The heading of the notes opens and closes them
    let mut h = harness(false, |ui, open| *open ^= render_notes(ui, LIGHT, &NotesPanel { open: *open, text: "x" }));
    click(&mut h, "notes-toggle");
    assert!(has(&h, "notes-body") && get(&h, "notes-toggle").accesskit_node().data().is_expanded() == Some(true));
}

#[test]
fn the_show_bar_steps_and_leaves_at_the_lower_edge() {
    let mut h = harness(Vec::new(), |ui, out| {
        let stage = ui.ctx().content_rect();
        out.extend(render_show_bar(ui, LIGHT, stage, &ShowBar { page: 5, total: 30, is_shown: true }));
    });
    assert_eq!(label(&h, "show-count"), "5 / 30");
    // In the middle, a little above the edge
    let bar = get(&h, "show-bar").rect();
    assert!((bar.center().x - 450.0).abs() <= 1.0 && bar.bottom() < 700.0 && bar.top() > 600.0, "{bar:?}");
    // Every button
    for id in ["show-next", "show-previous", "show-exit"] {
        click(&mut h, id);
    }
    assert_eq!(h.state(), &[SlideShowEvent::Next, SlideShowEvent::Previous, SlideShowEvent::Exit]);
}

#[test]
fn the_slide_grid_wants_only_the_slides_in_view() {
    let sizes = [SizePt { w: 960.0, h: 540.0 }; 500];
    let grid = SlideGrid { sizes: &sizes, current: 0, hidden: &[] };
    // The number of wanted slides, and the chosen one
    let mut h = harness((0, None), |ui, (wanted, chosen)| {
        let shown = render_slide_grid(ui, LIGHT, &grid, &|_| None);
        *wanted = shown.wanted.len();
        *chosen = chosen.or(shown.selected);
    });
    // Drawn and wanted are the same ones
    let drawn = all(&h, "slide-grid-item").len();
    assert!(drawn < 50 && h.state().0 == drawn, "{drawn}");
    all(&h, "slide-grid-item")[2].click();
    h.run_steps(2);
    assert_eq!(h.state().1, Some(2));
}

#[test]
fn a_slide_that_is_higher_than_its_place_in_the_grid_does_not_reach_the_next_row() {
    // 4:3, in more than one row
    let sizes = [SizePt { w: 720.0, h: 540.0 }; 12];
    let grid = SlideGrid { sizes: &sizes, current: 0, hidden: &[] };
    let red = |ctx: &Context| {
        let picture = ColorImage::filled([72, 54], Color32::RED);
        ctx.load_texture("slide", picture, TextureOptions::NEAREST)
    };
    let h = still(|ui| {
        let texture = red(ui.ctx());
        nothing(render_slide_grid(ui, LIGHT, &grid, &|_| Some(&texture)));
    });
    // What is seen of each picture lies inside its own place
    let places: Vec<Rect> = all(&h, "slide-grid-item").iter().map(|item| item.rect()).collect();
    let pictures = h.output().shapes.iter().filter(|clipped| clipped.shape.texture_id() != TextureId::default());
    let seen: Vec<Rect> = pictures.map(|c| c.shape.visual_bounding_rect().intersect(c.clip_rect)).collect();
    assert_eq!(seen.len(), 12);
    assert!(seen.iter().zip(&places).all(|(seen, place)| place.contains_rect(*seen)), "{seen:?} {places:?}");
}

// Outline and sidebar

fn outline_rows(collapsed: &[&str]) -> Vec<OutlineRow> {
    // One heading below another
    let item = |title: &str, level, index, children| OutlineItem {
        title: title.into(),
        level,
        target: OutlineTarget { kind: OutlineKind::Page, index },
        children,
    };
    let items = [item("Intro", 1, 0, vec![item("Goals", 2, 1, vec![])])];
    // Closed ones are named by their key
    flatten_outline_rows(&items, &collapsed.iter().map(|key| (*key).to_owned()).collect::<HashSet<_>>())
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] the outline tree indents by level and marks the current heading"
#[test]
fn f_ui_10_the_outline_tree_indents_by_level_and_marks_the_current_heading() {
    let rows = outline_rows(&[]);
    let mut h = harness(Vec::new(), |ui, out| render_outline(ui, LIGHT, &rows, Some("0.0"), out));
    let found: Vec<_> = all(&h, "outline-row").iter().map(|row| row.accesskit_node().is_selected()).collect();
    assert_eq!(found, [Some(false), Some(true)]);
    assert!(shows(&h, LIGHT, ColorToken::AccentTint));
    // The chevron closes, the row goes there; neither does the work of the other
    click(&mut h, "outline-toggle");
    all(&h, "outline-row")[1].click();
    h.run_steps(2);
    assert_eq!(h.state(), &[OutlineEvent::Toggle("0".into()), OutlineEvent::Select("0.0".into())]);
    // What is below a closed heading is not drawn
    let closed = outline_rows(&["0"]);
    let h = still(|ui| render_outline(ui, LIGHT, &closed, None, &mut Vec::new()));
    assert_eq!(get(&h, "outline-row").accesskit_node().data().is_expanded(), Some(false));
}

#[test]
fn the_sidebar_is_a_card_or_a_drawer_with_two_tabs() {
    let draw = |drawer| {
        harness(Vec::new(), move |ui: &mut Ui, out: &mut Vec<SidebarTab>| {
            let sidebar = Sidebar { tab: Some(SidebarTab::Outline), drawer };
            out.extend(render_sidebar(ui, LIGHT, &sidebar, SidebarContent::Flows, |_| ()).0);
        })
    };
    let mut h = draw(false);
    let (card, drawer) = (get(&h, "sidebar").rect(), draw(true));
    // The card keeps its distance from the page, the drawer lies on it
    assert_ne!(card, get(&drawer, "sidebar").rect());
    assert_eq!(get(&h, "sidebar-tab-outline").accesskit_node().is_selected(), Some(true));
    click(&mut h, "sidebar-tab-thumbs");
    assert_eq!(h.state(), &[SidebarTab::Thumbs]);
    // Slides and sheets have one view
    let plain = Sidebar { tab: None, drawer: false };
    let h = still(|ui| nothing(render_sidebar(ui, LIGHT, &plain, SidebarContent::Flows, |_| ())));
    assert!(has(&h, "sidebar") && !has(&h, "sidebar-tabs"));
}

// Top bar

fn yes(_: &str) -> bool {
    true
}

fn more(kind: DocumentKind) -> Vec<vd_viewer_model::more_items::MoreItem> {
    // No item of a menu has a value to fill in
    let translate = |key: &str, _: &[(&str, vd_viewer_model::Arg<'_>)]| t(key, &[] as &[(&str, Param<'_>)]);
    // The settings of a first start
    build_more_items(
        &MoreContext {
            kind,
            view: &DEFAULT_VIEW_SETTINGS,
            capabilities: None,
            notes_open: false,
            embedded: false,
            can_reopen_as_text: false,
        },
        &translate,
    )
}

// From `$SRC` viewer-app.tsx `HomeScreen`: a bar with the name of the app, on phones flat and over the full width
#[test]
fn the_bar_of_the_home_screen_shows_the_name_of_the_app() {
    // Width of the window, then where the bar begins and where it ends
    for (width, left, right) in [(1280.0, 8.0, 1272.0), (800.0, 8.0, 792.0), (767.0, 0.0, 767.0)] {
        let mut h = still(|ui| render_home_bar(ui, LIGHT));
        // The window of these tests has 8 px on each side that the app has not
        h.set_size(vec2(width + 16.0, 200.0));
        h.run_steps(3);
        let (bar, name) = (get(&h, "home-bar").rect(), get(&h, "app-name").rect());
        assert_eq!((bar.left() - 8.0, bar.right() - 8.0, bar.height()), (left, right, 52.0), "{width}");
        assert_eq!(label(&h, "app-name"), "ViewDocs");
        // 8 px of its own after the edge and the padding of the bar
        assert!((name.left() - bar.left() - 18.0).abs() <= 1.0, "{width}: {name:?}");
        assert!((name.center().y - bar.center().y).abs() <= 1.0, "{width}: {name:?}");
    }
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] the top bar adapts to each format: Excel has no pager, PowerPoint has Present, the phone keeps the essentials"
#[test]
fn f_ui_10_the_top_bar_adapts_to_format_and_width() {
    let zoom = Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: false };
    let items = more(DocumentKind::Word);
    // Everything a bar can have
    let word = TopBar {
        kind: DocumentKind::Word,
        name: "Contract.docx",
        phone: false,
        sidebar_open: true,
        search_open: false,
        pager: Some(Pager { noun: PagerNoun::Page, value: 2, total: 12, accepts: &yes }),
        zoom: Some(&zoom),
        fit: Some(FitMode::Width),
        can_fullscreen: true,
        more: &items,
    };
    let bar = |top: TopBar<'_>, present: &[&str], absent: &[&str]| {
        let h = still(|ui| render_top_bar(ui, LIGHT, &top, &mut Vec::new()));
        present.iter().for_each(|id| assert!(has(&h, id), "{id} is missing"));
        absent.iter().for_each(|id| assert!(!has(&h, id), "{id} is there"));
    };
    let all_tools = ["view-only-badge", "pager-input", "zoom-level", "fit-dropdown", "fullscreen-button"];
    bar(word, &all_tools, &["present-button"]);
    bar(word, &["more-button", "search-toggle", "sidebar-toggle", "file-chip"], &[]);
    // A sheet has no pages
    let excel = TopBar { kind: DocumentKind::Sheet, pager: None, fit: None, ..word };
    bar(excel, &["zoom-level", "fullscreen-button"], &["pager-input", "fit-dropdown", "present-button"]);
    // A presentation fills the screen in its own way
    bar(TopBar { kind: DocumentKind::Slides, ..word }, &["present-button"], &["fullscreen-button"]);
    // Phone: no zoom, no full screen, and the chip without its badge
    let phone = TopBar { phone: true, zoom: None, fit: None, ..word };
    bar(
        phone,
        &["pager-input", "search-toggle", "more-button"],
        &["zoom-level", "fullscreen-button", "view-only-badge"],
    );
    // The menu lists its items with their present values
    let h = still(|ui| render_more_menu(ui, LIGHT, &items, &mut Vec::new()));
    let menu: Vec<_> = items.iter().filter_map(|item| item.value.clone()).collect();
    assert!(menu.contains(&"Continuous".to_owned()) && has(&h, "more-menu"));
}

#[test]
fn two_bars_in_one_column_both_end_at_the_right_edge() {
    let zoom = Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: false };
    // The bars of a workbook: neither may take the measure of the other
    let top = TopBar {
        kind: DocumentKind::Sheet,
        name: "Budget.xlsx",
        phone: false,
        sidebar_open: false,
        search_open: false,
        pager: None,
        zoom: Some(&zoom),
        fit: None,
        can_fullscreen: true,
        more: &[],
    };
    let cell = CellBar { address: "B7", formula: "7", phone: false };
    // In one parent, as on the screen
    let h = still(|ui| {
        render_top_bar(ui, LIGHT, &top, &mut Vec::new());
        nothing(render_cell_bar(ui, LIGHT, &cell));
    });
    // The last part of each, inside its bar and near the edge
    for (bar, last) in [("top-bar", "more-button"), ("cell-bar", "cell-read-only")] {
        let left = get(&h, bar).rect().right() - get(&h, last).rect().right();
        assert!((0.0..20.0).contains(&left), "{left} px after {last}");
    }
}

#[test]
fn the_top_bar_reports_each_tool() {
    // The zoom at its actual size
    let zoom = Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: false };
    // A presentation
    let top = TopBar {
        kind: DocumentKind::Slides,
        name: "Deck.pptx",
        phone: false,
        sidebar_open: false,
        search_open: false,
        pager: Some(Pager { noun: PagerNoun::Slide, value: 2, total: 12, accepts: &yes }),
        zoom: Some(&zoom),
        fit: None,
        can_fullscreen: true,
        more: &[],
    };
    // Everything it reports is kept
    let mut h = harness(Vec::new(), |ui, out| render_top_bar(ui, LIGHT, &top, out));
    for id in ["sidebar-toggle", "file-chip", "pager-next", "zoom-in", "search-toggle", "present-button"] {
        click(&mut h, id);
    }
    // One event for each, in the same order
    let expected = [
        TopBarEvent::ToggleSidebar,
        TopBarEvent::File,
        TopBarEvent::Pager(PagerEvent::Next),
        TopBarEvent::Zoom(ZoomEvent::In),
        TopBarEvent::Search,
        TopBarEvent::Present,
    ];
    assert_eq!(h.state(), &expected);
}

// Cell bar

/// The cell bar over a cell that the test can change; the state holds address and text.
fn cell(address: &str, formula: &str) -> Harness<'static, (String, String, u32)> {
    harness((address.to_owned(), formula.to_owned(), 0), |ui, (address, formula, go_to)| {
        *go_to += u32::from(render_cell_bar(ui, LIGHT, &CellBar { address, formula, phone: false }));
    })
}

fn formula<S>(h: &Harness<'_, S>) -> String {
    get(h, "cell-formula").value().unwrap_or_default()
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] the formula bar keeps the whole text in a field with a caret, refuses every edit, and opens to show it all"
#[test]
fn f_ui_10_the_formula_bar_refuses_every_edit_and_opens() {
    let long = format!("=IF(A1>0,\"{}\",\"\")", "long text ".repeat(300));
    // Longer than any window
    let mut h = cell("B7", &long);
    assert!(get(&h, "cell-formula").accesskit_node().is_read_only());
    assert_eq!(formula(&h), long);
    // A screen reader and a test find it where it is seen
    assert!(get(&h, "cell-bar").rect().contains_rect(get(&h, "cell-formula").rect()));
    // Everything can be selected and copied
    get(&h, "cell-formula").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.step();
    h.event(Event::Copy);
    h.step();
    let copied = h
        .output()
        .platform_output
        .commands
        .iter()
        .any(|command| matches!(command, eframe::egui::OutputCommand::CopyText(text) if *text == long));
    assert!(copied);
    // Typing, pasting, cutting, deleting and undoing change nothing
    for edit in [Event::Text("x".into()), Event::Paste("x".into()), Event::Cut] {
        h.event(edit);
        // Already in the frame that gets the event
        h.step();
        assert_eq!(formula(&h), long);
    }
    for key in [Key::Backspace, Key::Delete, Key::Enter] {
        press(&mut h, key);
        assert_eq!(formula(&h), long);
    }
    // The toggle says what it will do next
    let closed = get(&h, "cell-bar").rect().height();
    assert_eq!(label(&h, "cell-formula-toggle"), "Show the whole text");
    click(&mut h, "cell-formula-toggle");
    assert!(get(&h, "cell-bar").rect().height() > closed * 2.0);
    let toggle = get(&h, "cell-formula-toggle").accesskit_node();
    assert_eq!((toggle.label().as_deref(), toggle.data().is_expanded()), (Some("Show one line"), Some(true)));
    // And back to one line
    click(&mut h, "cell-formula-toggle");
    assert_eq!(get(&h, "cell-bar").rect().height(), closed);
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-10] the formula bar keeps its open state when another cell is selected"
#[test]
fn f_ui_10_the_formula_bar_stays_open_for_another_cell() {
    let mut h = cell("A1", "first");
    click(&mut h, "cell-formula-toggle");
    (h.state_mut().0, h.state_mut().1) = ("A2".into(), "second\nline two".into());
    h.run_steps(3);
    assert_eq!(get(&h, "cell-formula-toggle").accesskit_node().data().is_expanded(), Some(true));
    // Line breaks arrive as they are
    assert_eq!(formula(&h), "second\nline two");
    // The address opens Go to
    assert_eq!(get(&h, "cell-address").value().as_deref(), Some("A2"));
    click(&mut h, "cell-address");
    assert_eq!(h.state().2, 1);
}

#[test]
fn a_formula_of_eight_thousand_characters_stays_in_its_bar() {
    let long = "=CONCATENATE(".to_owned() + &"A1,".repeat(2_662) + ")";
    assert_eq!(long.len(), 8_000);
    let mut h = cell("A1", &long);
    // Closed it is one line in the bar, however long the text is
    let (bar, toggle) = (get(&h, "cell-bar").rect(), get(&h, "cell-formula-toggle").rect());
    assert!(bar.width() <= 900.0 && bar.height() < 40.0, "{bar:?}");
    assert!(bar.contains_rect(toggle));
    assert_eq!(formula(&h), long);
    // Open it wraps and scrolls within the height of the design
    click(&mut h, "cell-formula-toggle");
    let open = get(&h, "cell-bar").rect();
    assert!(open.height() > 90.0 && open.height() < 130.0, "{open:?}");
    // The lower edge can be dragged
    let grip = pos2(open.center().x, open.bottom() - 3.0);
    h.drag_at(grip);
    h.step();
    h.hover_at(grip + vec2(0.0, 60.0));
    h.step();
    h.drop_at(grip + vec2(0.0, 60.0));
    h.run_steps(3);
    assert_eq!(get(&h, "cell-bar").rect().height(), open.height() + 60.0);
}

// Tab strip

fn tab(id: usize, active: usize, changed: bool) -> DocumentTab {
    DocumentTab {
        id: format!("d{id}"),
        // The name is not the id
        name: format!("Document {id}.docx"),
        kind: DocumentKind::Word,
        // One tab at most is active
        active: id == active,
        changed,
    }
}

/// What a test of the strip keeps: tabs, opening files, width of the strip, events.
struct Strip {
    tabs: Vec<DocumentTab>,
    opening: Vec<String>,
    width: f32,
    events: Vec<DocumentTabsEvent>,
}

/// The strip in a room of a given width; what is activated becomes the active one, as in the app.
fn strip(tabs: Vec<DocumentTab>, opening: &[&str], width: f32) -> Harness<'static, Strip> {
    let opening = opening.iter().map(|name| (*name).to_owned()).collect();
    harness(Strip { tabs, opening, width, events: Vec::new() }, |ui, strip| {
        ui.set_max_width(strip.width);
        // The events of this frame
        let mut out = Vec::new();
        let shown = DocumentTabs { tabs: &strip.tabs, opening: &strip.opening, phone: false };
        render_document_tabs(ui, LIGHT, &shown, &mut out);
        // The caller owns which one is active
        for event in &out {
            if let DocumentTabsEvent::Activate(id) = event {
                strip.tabs.iter_mut().for_each(|tab| tab.active = tab.id == *id);
            }
        }
        strip.events.extend(out);
    })
}

fn tab_rects(h: &Harness<'_, Strip>) -> Vec<Rect> {
    all(h, "doc-tab-select").iter().map(|tab| tab.rect()).collect()
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-14] the tab strip marks the active tab, the changed file and the opening placeholder, with + after the last tab"
#[test]
fn f_ui_14_the_tab_strip_marks_active_changed_and_opening_files() {
    // One of each
    let mut h = strip(vec![tab(0, 0, false), tab(1, 0, true)], &["Contract.pdf"], 900.0);
    let tabs: Vec<_> = all(&h, "doc-tab-select").iter().map(|tab| tab.accesskit_node().is_selected()).collect();
    assert_eq!(tabs, [Some(true), Some(false)]);
    assert_eq!(all(&h, "doc-tab-changed").len(), 1);
    assert!(said(&h, "doc-tab-pending")[0].contains("Contract.pdf"));
    // From left to right: tabs, the waiting one, "+"
    let (last, pending, add) = (tab_rects(&h)[1], get(&h, "doc-tab-pending").rect(), get(&h, "tab-add").rect());
    assert!(last.right() < pending.left() && pending.right() < add.left() && add.left() - pending.right() < 12.0);
    // Choosing, closing with the cross and with the middle button, adding
    all(&h, "doc-tab-select")[1].click();
    h.run_steps(2);
    all(&h, "doc-tab-close")[0].click();
    h.run_steps(2);
    // Press and release of the middle button
    let middle = tab_rects(&h)[1].center();
    for pressed in [true, false] {
        h.hover_at(middle);
        h.event(Event::PointerButton {
            pos: middle,
            button: PointerButton::Middle,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    click(&mut h, "tab-add");
    let expected = [
        DocumentTabsEvent::Activate("d1".into()),
        DocumentTabsEvent::Close("d0".into()),
        DocumentTabsEvent::Close("d1".into()),
        DocumentTabsEvent::Add,
    ];
    assert_eq!(h.state().events, expected);
}

/// Whether the whole pill, with its closing cross, lies in the visible part of the strip.
fn is_whole(h: &Harness<'_, Strip>, index: usize) -> bool {
    let (list, name, cross) =
        (get(h, "tab-strip-list").rect(), tab_rects(h)[index], all(h, "doc-tab-close")[index].rect());
    name.left() >= list.left() - 0.01 && cross.right() <= list.right() + 0.01
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-14] the active tab scrolls into view as a whole pill, close button included, so a crowded strip never clips it"
#[test]
fn f_ui_14_the_active_tab_scrolls_into_view_as_a_whole_pill() {
    let mut h = strip((0..12).map(|id| tab(id, 11, false)).collect(), &[], 900.0);
    // The last of twelve is active
    assert!(is_whole(&h, 11) && !is_whole(&h, 0));
    // Another one becomes active, then the strip gets narrower
    h.state_mut().tabs.iter_mut().for_each(|tab| tab.active = tab.id == "d5");
    h.run_steps(3);
    assert!(is_whole(&h, 5));
    // From the first one to this one the strip moves until it stands at the right edge, which the change cuts off
    for id in ["d0", "d8"] {
        h.state_mut().tabs.iter_mut().for_each(|tab| tab.active = tab.id == id);
        h.run_steps(3);
    }
    h.state_mut().width = 480.0;
    h.run_steps(3);
    assert!(is_whole(&h, 8));
}

#[test]
fn thirty_tabs_at_480_pixels_scroll_and_leave_the_plus_in_view() {
    let mut h = strip((0..30).map(|id| tab(id, 29, false)).collect(), &[], 480.0);
    let (strip_rect, add) = (get(&h, "tab-strip").rect(), get(&h, "tab-add").rect());
    assert!(strip_rect.width() <= 480.0 && strip_rect.contains_rect(add), "{strip_rect:?} {add:?}");
    assert!(is_whole(&h, 29));
    // Every pill has its smallest width, none lies on another
    let rects = tab_rects(&h);
    assert_eq!(rects.len(), 30);
    for pair in rects.windows(2) {
        assert!((pair[1].left() - pair[0].left() - 118.0).abs() < 0.01, "{pair:?}");
    }
    // Home goes to the first one and shows it
    get_active(&h).focus();
    h.run_steps(2);
    press(&mut h, Key::Home);
    h.run_steps(3);
    assert!(is_whole(&h, 0) && !is_whole(&h, 29));
    assert_eq!(h.state().events, [DocumentTabsEvent::Activate("d0".into())]);
}

fn get_active<'h>(h: &'h Harness<'_, Strip>) -> egui_kittest::Node<'h> {
    all(h, "doc-tab-select").into_iter().find(|tab| tab.accesskit_node().is_selected() == Some(true)).unwrap()
}

#[test]
fn the_arrows_walk_the_tabs_and_the_focus_follows() {
    let mut h = strip((0..3).map(|id| tab(id, 0, false)).collect(), &[], 900.0);
    get_active(&h).focus();
    h.run_steps(2);
    // Round at the end, to both sides
    for (key, id) in [(Key::ArrowRight, "d1"), (Key::End, "d2"), (Key::ArrowRight, "d0"), (Key::ArrowLeft, "d2")] {
        press(&mut h, key);
        assert_eq!(h.state().events.last(), Some(&DocumentTabsEvent::Activate(id.into())));
        assert!(get_active(&h).is_focused(), "{id}");
    }
    // The strip is one stop of the Tab key: next comes "+"
    press(&mut h, Key::Tab);
    assert!(get(&h, "tab-add").is_focused());
}

#[test]
fn the_arrows_go_on_from_the_tab_that_was_clicked() {
    let mut h = strip((0..3).map(|id| tab(id, 0, false)).collect(), &[], 900.0);
    // One in the background, and the active one itself
    for at in [1, 1] {
        all(&h, "doc-tab-select")[at].click();
        h.run_steps(3);
        assert!(get_active(&h).is_focused());
    }
    // From there to its neighbour
    press(&mut h, Key::ArrowRight);
    assert_eq!(h.state().events.last(), Some(&DocumentTabsEvent::Activate("d2".into())));
}

#[test]
fn the_tabs_share_the_strip_until_their_smallest_width() {
    let width =
        |count: usize| tab_rects(&strip((0..count).map(|id| tab(id, 0, false)).collect(), &[], 900.0))[0].width();
    let (few, many) = (width(2), width(7));
    assert!(few > many, "{few} {many}");
    // From there on the strip scrolls
    assert_eq!(width(8), width(20));
}

// Palette

fn rows() -> Vec<PaletteSection> {
    // A plain row
    let row = |id: &str, group, title: &str| PaletteRow {
        id: id.into(),
        group,
        icon: "search",
        title: title.into(),
        title_marks: Vec::new(),
        detail: None,
        shortcut: None,
        snippet: None,
        signals: Vec::new(),
        action: PaletteAction::Activate { doc_id: id.into() },
    };
    // Text that would be bold if it were read as markup
    let snippet = Snippet {
        text: "the <b>budget</b>".into(),
        marks: vec![TextRange { start: 7, end: 13 }],
        cut_before: true,
        cut_after: false,
    };
    // Everything a hit can have
    let hit = PaletteRow {
        snippet: Some(snippet),
        detail: Some("Page 3".into()),
        signals: vec![SearchSignal::Exact],
        ..row("c", PaletteGroup::Content, "Report.docx")
    };
    vec![
        // Two groups, so the arrows have a border to cross
        PaletteSection {
            group: PaletteGroup::Commands,
            label: "Commands".into(),
            rows: vec![row("a", PaletteGroup::Commands, "Find"), row("b", PaletteGroup::Commands, "Theme")],
        },
        PaletteSection { group: PaletteGroup::Content, label: "Documents".into(), rows: vec![hit] },
    ]
}

/// What a test of the palette keeps: query, highlighted row, events.
type Asked = (String, usize, Vec<PaletteEvent>);

fn palette(sections: Vec<PaletteSection>, query: &str, searching: bool) -> Harness<'static, Asked> {
    harness((query.to_owned(), 0, Vec::new()), move |ui, (query, active, events)| {
        // Always there, in the foot
        let status = ["Searched 1 of 2 documents".to_owned()];
        let palette = Palette {
            mode: PaletteMode::All,
            query,
            sections: &sections,
            active: *active,
            searching,
            can_show_more: true,
            status: &status,
        };
        let mut out = Vec::new();
        render_palette(ui.ctx(), LIGHT, &palette, &mut out);
        // The caller owns the query and the highlighted row
        for event in &out {
            match event {
                PaletteEvent::Highlight(row) => *active = *row,
                PaletteEvent::Query(text) => query.clone_from(text),
                _ => {}
            }
        }
        // Kept for the test
        events.extend(out);
    })
}

#[test]
fn the_palette_walks_all_groups_with_the_arrows_and_runs_a_row() {
    let mut h = palette(rows(), "budget", false);
    assert!(get(&h, "palette-input").is_focused());
    // Down through both groups and round to the first row
    let mut walked = Vec::new();
    for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowUp] {
        press(&mut h, key);
        walked.push(h.state().1);
    }
    assert_eq!(walked, [1, 2, 0, 2]);
    let selected: Vec<_> = all(&h, "palette-row").iter().map(|row| row.accesskit_node().is_selected()).collect();
    assert_eq!(selected, [Some(false), Some(false), Some(true)]);
    // Only what comes now
    h.state_mut().2.clear();
    press(&mut h, Key::Enter);
    press(&mut h, Key::Escape);
    let run = PaletteEvent::Run(PaletteAction::Activate { doc_id: "c".into() });
    assert_eq!(h.state().2, [run, PaletteEvent::Close]);
    // The shortcut that opened it closes it too, and a click runs a row
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    click(&mut h, "palette-more");
    assert_eq!(h.state().2[2..], [PaletteEvent::Close, PaletteEvent::ShowMore]);
    all(&h, "palette-row")[0].click();
    h.run_steps(2);
    let run = PaletteEvent::Run(PaletteAction::Activate { doc_id: "a".into() });
    assert_eq!(h.state().2.last(), Some(&run));
}

#[test]
fn the_palette_shows_text_of_a_document_as_text_and_types_a_query() {
    let mut h = palette(rows(), "", false);
    // Nothing is read as markup
    assert!(said(&h, "palette-row")[2].contains("the <b>budget</b>"));
    assert!(shows(&h, LIGHT, ColorToken::Hit));
    assert_eq!(said(&h, "palette-status"), ["Searched 1 of 2 documents"]);
    get(&h, "palette-input").type_text("x");
    h.run_steps(2);
    assert_eq!(h.state().0, "x");
    // No verdict while something may still be found
    assert!(!has(&palette(Vec::new(), "zzz", true), "palette-none"));
    assert!(has(&palette(Vec::new(), "zzz", false), "palette-none"));
    assert!(has(&palette(Vec::new(), "", false), "palette-empty"));
}

#[test]
fn a_long_palette_keeps_the_highlighted_row_in_view() {
    // Many more rows than fit
    let mut sections = rows();
    let row = sections[0].rows[0].clone();
    sections[0].rows = (0..60).map(|id| PaletteRow { id: format!("r{id}"), ..row.clone() }).collect();
    let mut h = palette(sections, "x", false);
    let list = get(&h, "palette-list").rect();
    assert!(get(&h, "palette").rect().height() < 700.0 * 0.75);
    for _ in 0..40 {
        press(&mut h, Key::ArrowDown);
    }
    // The list moves in the frame after the row has become the highlighted one
    h.step();
    let seen = all(&h, "palette-row")
        .iter()
        .any(|row| row.accesskit_node().is_selected() == Some(true) && list.expand(0.5).contains_rect(row.rect()));
    assert!(seen && h.state().1 == 40);
}

/// The palette with so many rows of commands.
fn palette_of(count: usize) -> Harness<'static, Asked> {
    // The first group gets them, the others stay
    let mut sections = rows();
    let row = sections[0].rows[0].clone();
    sections[0].rows = (0..count).map(|id| PaletteRow { id: format!("r{id}"), ..row.clone() }).collect();
    palette(sections, "", false)
}

// As in v1.0's pictures `palette-default` and `palette-hits`: a full list moves aside for its scroll bar and takes some
// of the height of the field
#[test]
fn a_full_palette_gives_its_scroll_bar_and_its_list_room() {
    let (short, full) = (palette_of(1), palette_of(30));
    let place = |h: &Harness<'_, Asked>, id| all(h, id)[0].rect();
    // Beside the bar, and up to the edge without one
    let widths = [&short, &full].map(|h| place(h, "palette").width() - place(h, "palette-row").width());
    assert_eq!(widths, [2.0, 17.0]);
    // From the top of the panel to its list
    let fields = [&short, &full].map(|h| place(h, "palette-list").top() - place(h, "palette").top() - 1.0);
    assert!((fields[0] - 52.0).abs() < 0.01 && (36.0..50.0).contains(&fields[1]), "{fields:?}");
    // And it is never higher than 70 % of the window
    let window = full.ctx.content_rect().height();
    assert!((place(&full, "palette").height() - window * 0.7).abs() < 0.6, "{}", place(&full, "palette").height());
}

// Closed, everything in the bar stands in the middle above its line; it lay 3.5 px too high
#[test]
fn the_cell_bar_centres_its_row() {
    let cell = CellBar { address: "B7", formula: "1", phone: false };
    let h = still(|ui: &mut Ui| nothing(render_cell_bar(ui, LIGHT, &cell)));
    // Each part against the bar around it
    let bar = get(&h, "cell-bar").rect();
    // One pixel of the bar is the line below it
    let middle = (bar.top() + bar.bottom() - 1.0) / 2.0;
    for id in ["cell-address", "cell-formula", "cell-formula-toggle"] {
        assert!((get(&h, id).rect().center().y - middle).abs() < 0.51, "{id} {:?} in {bar:?}", get(&h, id).rect());
    }
}

// All of them

/// Every component of this step in one theme draws the colours of that theme.
#[test]
fn the_parts_take_their_colours_from_the_theme() {
    for look in [LIGHT, DARK] {
        // A chip over the page
        let h = still(move |ui| render_page_indicator(ui, look, 3, 24));
        assert!(shows(&h, look, ColorToken::Topbar) || shows(&h, look, ColorToken::Text));
        // Mode and zoom are left out
        let status = StatusBar { left: "x", mode: None, zoom: None };
        let h = still(move |ui| render_status_bar(ui, look, &status));
        assert!(shows(&h, look, ColorToken::TextMuted) && !has(&h, "status-zoom"));
    }
}

#[test]
fn an_opening_tab_turns_and_stands_still_with_reduced_motion() {
    let turns = |reduced_motion| {
        // The setting of the operating system
        let look = Look { reduced_motion, ..LIGHT };
        let mut h = still(move |ui| {
            let strip = DocumentTabs { tabs: &[], opening: &["a.docx".into()], phone: false };
            render_document_tabs(ui, look, &strip, &mut Vec::new());
        });
        // Every shape of the frame, compared with a later one
        let before = format!("{:?}", h.output().shapes);
        wait(&mut h, 200);
        before != format!("{:?}", h.output().shapes)
    };
    assert!(turns(false) && !turns(true));
}

// The places of a document screen

/// What the body answered last, and whether a click beside the drawer was ever told.
type Body = (Option<BodyShown<()>>, bool);

fn body(sidebar: Option<Sidebar>) -> Harness<'static, Body> {
    harness((None, false), move |ui, (last, dismissed)| {
        let status = StatusBar { left: "Page 1 of 8", mode: None, zoom: None };
        // The page and the sidebar tell their room by a node
        let mark = |ui: &mut Ui, id: &'static str| {
            let button = Button { test_id: TestId::from(id), label: id.to_owned(), primary: false, enabled: true };
            render_button(ui, LIGHT, &button);
        };
        let shown = render_viewer_shell(ui, LIGHT, Some(&status), |ui| {
            render_viewer_body(ui, LIGHT, sidebar.as_ref(), |ui| mark(ui, "side"), |ui| mark(ui, "page"))
        });
        // A click is told in one frame only
        *dismissed |= shown.dismissed;
        *last = Some(shown);
    })
}

#[test]
fn the_sidebar_stands_beside_the_page_or_over_it() {
    let left = |h: &Harness<'_, Body>, id: &str| get(h, id).rect().left();
    let alone = body(None);
    // Alone the page has the whole width, and the bar stands at the lower edge
    let room = alone.state().0.unwrap().room;
    assert_eq!(left(&alone, "page"), room.left());
    assert!(!has(&alone, "sidebar"));
    assert!(get(&alone, "status-bar").rect().top() >= room.bottom());
    // Beside it the page starts where the sidebar ends
    let beside = Sidebar { tab: Some(SidebarTab::Thumbs), drawer: false };
    let h = body(Some(beside));
    assert_eq!(left(&h, "page"), room.left() + sidebar_width(&beside));
    assert!(!has(&h, "drawer-scrim"));
    // The list in it keeps 8 points from the edge of the card, whose line is 1 wide
    assert_eq!(left(&h, "side") - left(&h, "sidebar"), 9.0);
    // Over it the page keeps its place
    let h = body(Some(Sidebar { drawer: true, ..beside }));
    assert_eq!(left(&h, "page"), room.left());
    assert!(has(&h, "side"));
}

#[test]
fn a_click_beside_the_drawer_closes_it_and_one_inside_does_not() {
    let mut h = body(Some(Sidebar { tab: Some(SidebarTab::Thumbs), drawer: true }));
    // On the sidebar itself
    click(&mut h, "side");
    assert!(!h.state().1);
    // The dark part at the right
    let at = pos2(850.0, 300.0);
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    h.run_steps(3);
    assert!(h.state().1);
}

#[test]
fn go_to_over_the_page_has_the_focus_and_its_text_is_chosen() {
    let room = Rect::from_min_size(pos2(0.0, 60.0), vec2(900.0, 600.0));
    let mut h = harness(Vec::new(), move |ui, out| {
        let go_to = GoTo { noun: GoToNoun::Page, initial: "2", accepts: &|text| text == "5" };
        out.extend(render_go_to_over(ui.ctx(), LIGHT, room, &go_to));
    });
    assert!(get(&h, "goto-input").is_focused());
    // In the middle, at the top
    let popover = get(&h, "goto-popover").rect();
    assert!((popover.center().x - 450.0).abs() < 1.0 && popover.top() < 80.0, "{popover:?}");
    // Typing replaces the present page
    get(&h, "goto-input").type_text("5");
    press(&mut h, Key::Enter);
    assert_eq!(*h.state(), [GoToEvent::Submit("5".into())]);
}

#[test]
fn the_window_sleeps_behind_a_dialog() {
    // Both as the window does it in every frame
    let mut h = harness((), |ui, ()| {
        nothing(render_shortcuts_dialog(ui.ctx(), LIGHT));
        give_focus_back(ui.ctx());
    });
    // Long after it has opened
    h.run_steps(30);
    let delays: Vec<_> = h.output().viewport_output.values().map(|output| output.repaint_delay).collect();
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

#[test]
fn a_menu_item_announces_its_present_value() {
    let items = more(DocumentKind::Word);
    let paper = items.iter().find(|item| item.id == "paper").unwrap().value.clone();
    let h = still(move |ui| render_more_menu(ui, LIGHT, &items, &mut Vec::new()));
    let node = get(&h, "more-paper").accesskit_node();
    // The name stays the name of the setting
    assert_eq!((node.value(), node.label().is_some()), (paper, true));
}
