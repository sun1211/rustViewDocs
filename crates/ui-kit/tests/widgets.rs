//! The widgets, driven through the accessibility tree as a user or a screen reader meets them (card P5-02).
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{DARK, LIGHT, all, click, get, harness, label, press, shows, type_over, wait};
use eframe::egui::accesskit::{HasPopup, Live, Role, Toggled};
use eframe::egui::epaint::ClippedShape;
use eframe::egui::{Color32, Event, Key, Modifiers, PointerButton, Rect, Shape, Ui, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use vd_contracts::DocumentKind;
use vd_ui_kit::icons::IconName;
use vd_ui_kit::theme::{ColorToken, FOCUS_RING_COLOR};
use vd_ui_kit::widgets::{
    Button, Confirm, FieldEvent, FileChip, GoTo, GoToEvent, GoToNoun, IconButton, Look, NotificationEvent, Pager,
    PagerEvent, PagerNoun, SearchField, TestId, Zoom, ZoomEvent, follow_input, give_focus_back, render_button,
    render_checkbox, render_confirm, render_file_chip, render_fit_dropdown, render_go_to, render_icon_button,
    render_loading_bar, render_more_menu, render_notifications, render_page_input, render_popover, render_search_field,
    render_view_only_badge, render_zoom,
};
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreAction, MoreItem};
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel};

fn icon_button(id: &'static str) -> IconButton {
    IconButton::new(id, IconName::Search, "Search".into()).shortcut("Ctrl+F")
}

/// `accepts` of the page box in these tests: only 7 is a page.
fn only_seven(text: &str) -> bool {
    text == "7"
}

fn pager(value: u32) -> Pager<'static> {
    Pager { noun: PagerNoun::Page, value, total: 10, accepts: &only_seven }
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-11] the page box follows the page, submits on Enter and shakes then resets on an invalid number"
#[test]
fn f_ui_11_the_page_box_follows_the_page_submits_on_enter_and_shakes_on_a_wrong_number() {
    let mut h = harness((3, Vec::new()), |ui, (page, out)| render_page_input(ui, LIGHT, &pager(*page), out));
    assert_eq!(get(&h, "pager-input").value().as_deref(), Some("3"));
    type_over(&mut h, "pager-input", "7");
    // Nothing is submitted while typing
    assert_eq!(h.state().1, []);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().1, [PagerEvent::Submit("7".into())]);
    assert!(!shows(&h, LIGHT, ColorToken::Danger));
    // A wrong number: the danger border, and the box shows the present page again
    type_over(&mut h, "pager-input", "99");
    let place = get(&h, "pager-input").rect();
    press(&mut h, Key::Enter);
    assert!(shows(&h, LIGHT, ColorToken::Danger));
    assert_eq!(get(&h, "pager-input").value().as_deref(), Some("3"));
    // It is off its place while it shakes, and back after 200 ms
    h.step();
    assert_ne!(get(&h, "pager-input").rect().left(), place.left());
    wait(&mut h, 200);
    assert!(!shows(&h, LIGHT, ColorToken::Danger));
    assert_eq!(h.state().1.len(), 1);
    // The document moved on: the box follows
    h.state_mut().0 = 5;
    h.run_steps(2);
    assert_eq!(get(&h, "pager-input").value().as_deref(), Some("5"));
}

/// What the search field and its box report, in one list as in `$SRC`.
#[derive(Default)]
struct Search {
    query: String,
    calls: Vec<String>,
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-11] the search field steps with Enter and Shift+Enter and closes with Escape"
#[test]
fn f_ui_11_the_search_field_steps_with_enter_and_shift_enter_and_closes_with_escape() {
    let state = Search { query: "x".into(), ..Search::default() };
    let mut h = harness(state, |ui, state| {
        let mut out = Vec::new();
        render_search_field(ui, LIGHT, &SearchField { query: &state.query, width: 200.0 }, &mut out);
        // The words of the original test
        state.calls.extend(out.into_iter().map(|event| match event {
            FieldEvent::Next => "next".into(),
            FieldEvent::Previous => "previous".into(),
            FieldEvent::Close => "close".into(),
            FieldEvent::Query(query) => format!("q:{query}"),
        }));
        let changed = render_checkbox(ui, LIGHT, &TestId::from("match-case"), "Match case", false);
        state.calls.extend(changed.map(|on| format!("case:{on}")));
    });
    // The field has the focus when the bar opens
    assert!(get(&h, "search-input").is_focused());
    press(&mut h, Key::Enter);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    h.run_steps(2);
    press(&mut h, Key::Escape);
    // Its text is selected, so typing replaces it
    get(&h, "search-input").type_text("xy");
    h.step();
    click(&mut h, "match-case");
    assert_eq!(h.state().calls, ["next", "previous", "close", "q:xy", "case:true"]);
}

fn cell_b7(text: &str) -> bool {
    text == "B7"
}

const GO_TO_CELL: GoTo<'static> = GoTo { noun: GoToNoun::Cell, initial: "A1", accepts: &cell_b7 };

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-11] Go to closes on a valid target and shakes and clears on an invalid one"
#[test]
fn f_ui_11_go_to_closes_on_a_valid_target_and_shakes_and_clears_on_a_wrong_one() {
    let mut h = harness(Vec::new(), |ui, out| out.extend(render_go_to(ui, LIGHT, &GO_TO_CELL)));
    assert!(get(&h, "goto-input").is_focused());
    assert_eq!(get(&h, "goto-input").value().as_deref(), Some("A1"));
    // Not a cell
    get(&h, "goto-input").type_text("nope");
    press(&mut h, Key::Enter);
    // Still open, empty and marked
    assert_eq!(*h.state(), []);
    assert_eq!(get(&h, "goto-input").value().unwrap_or_default(), "");
    assert_eq!(get(&h, "goto-input").accesskit_node().placeholder(), Some("B7 or Sheet2!A1"));
    assert!(shows(&h, LIGHT, ColorToken::Danger));
    get(&h, "goto-input").type_text("B7");
    press(&mut h, Key::Enter);
    assert_eq!(*h.state(), [GoToEvent::Submit("B7".into())]);
}

#[test]
fn go_to_submits_with_its_button_and_closes_with_escape() {
    let mut h = harness(Vec::new(), |ui, out| out.extend(render_go_to(ui, LIGHT, &GO_TO_CELL)));
    get(&h, "goto-input").type_text("B7");
    h.run_steps(2);
    // Without the keyboard
    click(&mut h, "goto-submit");
    get(&h, "goto-input").focus();
    h.run_steps(2);
    press(&mut h, Key::Escape);
    assert_eq!(*h.state(), [GoToEvent::Submit("B7".into()), GoToEvent::Close]);
    // The button stands beside the field, under the title
    let (title, field, button) =
        (get(&h, "goto-title").rect(), get(&h, "goto-input").rect(), get(&h, "goto-submit").rect());
    assert!(title.bottom() <= field.top() && field.right() < button.left(), "{title} {field} {button}");
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-11] icon buttons announce their name and shortcut, and toggles expose their state"
#[test]
fn f_ui_11_icon_buttons_announce_their_name_and_shortcut_and_toggles_their_state() {
    let search = IconButton { active: Some(true), ..icon_button("search") };
    let close = IconButton { enabled: false, ..IconButton::new("close", IconName::Close, "Close".into()) };
    let go = Button { test_id: "go".into(), label: "Go".into(), primary: true, enabled: true };
    let mut h = harness(Vec::new(), move |ui, clicks| {
        // A number for each, as in the original
        let clicked = [render_icon_button(ui, LIGHT, &search), render_button(ui, LIGHT, &go)].map(|r| r.clicked());
        clicks.extend((1..).zip(clicked).filter(|(_, clicked)| *clicked).map(|(number, _)| number));
        if render_icon_button(ui, LIGHT, &close).clicked() {
            clicks.push(3);
        }
    });
    let node = get(&h, "search").accesskit_node();
    assert_eq!((node.label().as_deref(), node.toggled()), (Some("Search"), Some(Toggled::True)));
    assert_eq!(node.data().keyboard_shortcut(), Some("Ctrl+F"));
    // A plain action has no state, and this one cannot be used
    let node = get(&h, "close").accesskit_node();
    assert_eq!((node.toggled(), node.is_disabled()), (None, true));
    // The disabled one reports nothing
    for id in ["search", "go", "close"] {
        click(&mut h, id);
    }
    assert_eq!(*h.state(), [1, 2]);
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-11] the zoom dropdown lists presets, merges the fit options on tablet, and applies a choice"
#[test]
fn f_ui_11_the_zoom_menu_lists_presets_merges_the_fit_choices_and_applies_a_choice() {
    let zoom = Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: true };
    let mut h = harness(Vec::new(), move |ui, out| render_zoom(ui, LIGHT, &zoom, out));
    click(&mut h, "zoom-level");
    // Seven presets and three fit choices in one list
    let radios = |h: &Harness<'_, _>| h.query_all(by().role(Role::MenuItemRadio)).count();
    assert_eq!(radios(&h), 10);
    assert_eq!(get(&h, "choice-zoom-1").accesskit_node().toggled(), Some(Toggled::True));
    assert_eq!(get(&h, "choice-zoom-1.5").accesskit_node().toggled(), Some(Toggled::False));
    click(&mut h, "choice-zoom-1.5");
    // Choosing closes the menu
    assert_eq!((radios(&h), h.query_all(by().role(Role::Menu)).count()), (0, 0));
    click(&mut h, "zoom-in");
    click(&mut h, "zoom-out");
    assert_eq!(*h.state(), [ZoomEvent::Zoom(1.5), ZoomEvent::In, ZoomEvent::Out]);
}

fn card(id: &str, level: NotificationLevel, message: &str) -> NotificationItem {
    let (id, message) = (id.to_owned(), message.to_owned());
    NotificationItem { id, level, title: None, message, action_label: None, count: 1, duration_ms: 3000, stamp: 0 }
}

/// The cards on screen, and what they reported.
#[derive(Default)]
struct Cards {
    items: Vec<NotificationItem>,
    out: Vec<NotificationEvent>,
}

fn stack(items: Vec<NotificationItem>) -> Harness<'static, Cards> {
    harness(Cards { items, out: Vec::new() }, |ui, cards| {
        // In the corner of the whole window
        let within = ui.ctx().content_rect();
        render_notifications(ui.ctx(), LIGHT, within, &cards.items, &mut cards.out);
    })
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-15] a toast shows level, title, count, action and close; the stack draws nothing when empty"
#[test]
fn f_ui_15_a_toast_shows_all_its_parts_and_an_empty_stack_draws_nothing() {
    let full = NotificationItem {
        title: Some("Careful".into()),
        action_label: Some("Fix".into()),
        count: 3,
        ..card("n0", NotificationLevel::Warning, "Something")
    };
    let mut h = stack(vec![full]);
    // Every optional part is there, so every part is drawn
    for (id, text) in [("toast-title", "Careful"), ("toast-message", "Something"), ("toast-count", "×3")] {
        assert_eq!(label(&h, id), text);
    }
    assert_eq!(label(&h, "toast-action"), "Fix");
    assert!(shows(&h, LIGHT, ColorToken::HitCurrent));
    // A problem interrupts the reader
    let toast = get(&h, "toast").accesskit_node();
    assert_eq!((toast.role(), toast.live()), (Role::Alert, Live::Assertive));
    // Nothing to say: no empty region is left
    h.state_mut().items.clear();
    h.run_steps(2);
    assert_eq!((all(&h, "toast-zone").len(), all(&h, "toast").len()), (0, 0));
    // Success is told politely, without the optional parts
    h.state_mut().items = vec![card("n1", NotificationLevel::Success, "Copied")];
    h.run_steps(2);
    let toast = get(&h, "toast").accesskit_node();
    assert_eq!((toast.role(), toast.live()), (Role::Status, Live::Polite));
    assert_eq!(label(&h, "toast-message"), "Copied");
    for id in ["toast-title", "toast-count", "toast-action"] {
        assert!(all(&h, id).is_empty(), "{id}");
    }
}

fn held(id: &str, held: bool) -> NotificationEvent {
    NotificationEvent::Held { id: id.into(), held }
}

#[test]
fn a_toast_tells_once_that_it_is_held_by_the_pointer_or_the_focus() {
    let mut h = stack(vec![card("a", NotificationLevel::Success, "Copied")]);
    assert_eq!(h.state().out, []);
    // However long it is pointed at, it says so once
    let at = get(&h, "toast").rect().center();
    h.hover_at(at);
    wait(&mut h, 500);
    assert_eq!(h.state().out, [held("a", true)]);
    h.hover_at(pos2(5.0, 5.0));
    wait(&mut h, 500);
    assert_eq!(h.state().out, [held("a", true), held("a", false)]);
    // The keyboard holds it as well
    h.state_mut().out.clear();
    get(&h, "toast-close").focus();
    h.run_steps(3);
    assert_eq!(h.state().out, [held("a", true)]);
}

#[test]
fn a_toast_lies_above_an_open_dialog_and_can_be_closed() {
    let items = vec![card("a", NotificationLevel::Error, "Something")];
    let mut h = harness(Cards { items, out: Vec::new() }, |ui, cards| {
        // The dialog is drawn last, so only the order of the layers decides
        render_notifications(ui.ctx(), LIGHT, ui.ctx().content_rect(), &cards.items, &mut cards.out);
        assert_eq!(render_confirm(ui.ctx(), LIGHT, &Confirm::link("https://example.com/x".into())), None);
    });
    // The scrim would take the click if it lay above
    click(&mut h, "toast-close");
    assert!(h.state().out.contains(&NotificationEvent::Dismiss("a".into())), "{:?}", h.state().out);
}

#[test]
fn the_buttons_of_a_toast_name_the_card_they_belong_to() {
    let action = |id: &str| NotificationItem {
        action_label: Some("Fix".into()),
        duration_ms: 60_000,
        ..card(id, NotificationLevel::Error, "Something")
    };
    // Both cards have the same buttons
    let mut h = stack(vec![action("first"), action("second")]);
    // The newer card stands below
    let last = all(&h, "toast-action").into_iter().max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
    last.click();
    h.run_steps(3);
    let first = all(&h, "toast-close").into_iter().min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
    first.click();
    h.run_steps(3);
    let expected = [NotificationEvent::Action("second".into()), NotificationEvent::Dismiss("first".into())];
    // The pointer went over them, which they told as well
    h.state_mut().out.retain(|event| !matches!(event, NotificationEvent::Held { .. }));
    assert_eq!(h.state().out, expected);
}

/// A dialog over a button that had the focus.
fn dialog(confirm: Confirm) -> Harness<'static, (bool, Vec<bool>)> {
    let behind = Button { test_id: "behind".into(), label: "Behind".into(), primary: false, enabled: true };
    let mut h = harness((false, Vec::new()), move |ui, (open, answers)| {
        render_button(ui, LIGHT, &behind);
        // It is shown until it is answered, as the caller does it
        if *open && let Some(answer) = render_confirm(ui.ctx(), LIGHT, &confirm) {
            answers.push(answer);
            *open = false;
        }
        give_focus_back(ui.ctx());
    });
    // Where the user was before the question came
    get(&h, "behind").focus();
    h.run_steps(2);
    h.state_mut().0 = true;
    h.run_steps(3);
    h
}

// From `$SRC` viewdocs.css: the name shrinks and is cut, the size never is, and 8 points lie between them
#[test]
fn a_long_file_name_is_cut_before_the_size() {
    let h = dialog(Confirm::large_file(80 * 1024 * 1024, &"Quarterly report ".repeat(20)));
    let (icon_and_padding, name) = (get(&h, "confirm-detail").rect().left() + 41.0, get(&h, "large-file-name").rect());
    let free = get(&h, "large-file-size").rect().left() - name.right();
    // The cut falls between two letters, so up to one letter more is free
    assert!((7.5..24.0).contains(&free), "{free} points before the size");
    // 1 of edge, 14 of padding, 18 of icon and the same 8 again
    assert!((name.left() - icon_and_padding).abs() < 1.0, "{name}");
}

// Ported: $SRC packages/ui-dom/test/components.test.tsx "[F-UI-16] confirmations show a badge, the subject in a detail box and a hint; the safe button has the focus"
#[test]
fn f_ui_16_confirmations_show_their_subject_and_focus_the_safe_button() {
    let link = dialog(Confirm::link("https://example.com/x".into()));
    // The address in the box, and what opening it does
    for id in ["modal-badge", "confirm-detail", "confirm-hint", "link-cancel", "link-open"] {
        get(&link, id);
    }
    assert_eq!(label(&link, "link-url"), "https://example.com/x");
    // Leaving the document is the risky choice
    assert!(get(&link, "link-cancel").is_focused());
    let node = get(&link, "link-modal").accesskit_node();
    assert_eq!((node.role(), node.is_modal()), (Role::Dialog, true));
    // The size is told, and opening is the harmless choice
    let large = dialog(Confirm::large_file(80 * 1024 * 1024, "Big.xlsx"));
    assert_eq!(label(&large, "modal-badge"), "warning");
    assert_eq!(label(&large, "large-file-name"), "Big.xlsx");
    assert!(label(&large, "large-file-size").contains("80"));
    // The size stands at the right end of the box, 14 points of padding and a hairline from its edge
    let (row, size) = (get(&large, "confirm-detail").rect(), get(&large, "large-file-size").rect());
    assert!((row.right() - size.right() - 15.0).abs() < 1.0, "{row} {size}");
    assert_eq!(
        (label(&large, "large-open").as_str(), label(&large, "large-cancel").as_str()),
        ("Open anyway", "Cancel")
    );
    assert!(get(&large, "large-open").is_focused());
}

#[test]
fn a_dialog_answers_once_and_gives_the_focus_back() {
    // By the keyboard: the safe button has the focus
    let mut h = dialog(Confirm::link("https://example.com/x".into()));
    press(&mut h, Key::Enter);
    assert_eq!(h.state().1, [false]);
    assert!(all(&h, "link-modal").is_empty());
    assert!(get(&h, "behind").is_focused());
    // By the pointer; what lies behind the dialog takes no click
    let mut h = dialog(Confirm::link("https://example.com/x".into()));
    get(&h, "behind").click();
    h.run_steps(3);
    assert!(h.state().0, "still open");
    click(&mut h, "link-open");
    assert_eq!(h.state().1, [true]);
}

#[test]
fn a_dialog_closed_without_an_answer_gives_the_focus_back_too() {
    // The window closes it by Escape
    let mut h = dialog(Confirm::link("https://example.com/x".into()));
    assert!(!get(&h, "behind").is_focused());
    h.state_mut().0 = false;
    h.run_steps(4);
    assert!(get(&h, "behind").is_focused());
    // What the user moved to meanwhile is left alone: the focus is given back once
    press(&mut h, Key::Escape);
    h.run_steps(4);
    assert!(!get(&h, "behind").is_focused());
}

#[test]
fn a_tooltip_with_name_and_shortcut_comes_after_half_a_second() {
    let mut h = harness((), |ui, ()| {
        render_icon_button(ui, LIGHT, &icon_button("search"));
    });
    get(&h, "search").hover();
    // Just before the time
    wait(&mut h, 440);
    assert!(all(&h, "tooltip").is_empty());
    wait(&mut h, 120);
    assert_eq!(label(&h, "tooltip"), "Search Ctrl+F");
    // Leaving takes it away, and the wait starts again
    h.hover_at(pos2(500.0, 500.0));
    h.run_steps(3);
    assert!(all(&h, "tooltip").is_empty());
    get(&h, "search").hover();
    wait(&mut h, 440);
    assert!(all(&h, "tooltip").is_empty());
}

/// Two buttons, each with a popover that holds one button.
fn popovers() -> Harness<'static, ()> {
    harness((), |ui, ()| {
        for (trigger, inside) in [("one", "in-one"), ("two", "in-two")] {
            let button = Button { test_id: trigger.into(), label: trigger.into(), primary: false, enabled: true };
            let response = render_button(ui, LIGHT, &button);
            // What the popover holds
            let content = Button { test_id: inside.into(), label: inside.into(), primary: false, enabled: true };
            render_popover(&response, &button.test_id, true, |ui| render_button(ui, LIGHT, &content));
            // So the panel of the first does not cover the second
            ui.add_space(200.0);
        }
    })
}

#[test]
fn one_popover_is_open_at_a_time() {
    let mut h = popovers();
    let open = |h: &Harness<'_, ()>| (all(h, "in-one").len(), all(h, "in-two").len());
    assert_eq!(open(&h), (0, 0));
    click(&mut h, "one");
    assert_eq!(open(&h), (1, 0));
    // Under its trigger
    assert!(get(&h, "in-one").rect().top() >= get(&h, "one").rect().bottom());
    click(&mut h, "two");
    assert_eq!(open(&h), (0, 1));
    // A click inside is not one outside
    click(&mut h, "in-two");
    assert_eq!(open(&h), (0, 1));
    // The trigger closes it again
    click(&mut h, "two");
    assert_eq!(open(&h), (0, 0));
}

#[test]
fn a_popover_closes_by_escape_and_by_a_press_outside() {
    let mut h = popovers();
    click(&mut h, "one");
    // By the keyboard first
    press(&mut h, Key::Escape);
    assert!(all(&h, "in-one").is_empty());
    click(&mut h, "one");
    assert_eq!(all(&h, "in-one").len(), 1);
    // The press alone does it, before the release
    let (pos, modifiers) = (pos2(800.0, 600.0), Modifiers::NONE);
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers });
    h.run_steps(3);
    assert!(all(&h, "in-one").is_empty());
}

fn more_items() -> [MoreItem; 2] {
    // The icon does not matter here
    let item = |id, label: &str, value: Option<&str>, shortcut, action| {
        let (label, value) = (label.to_owned(), value.map(str::to_owned));
        MoreItem { id, icon: "info", label, value, shortcut, action }
    };
    // One with its present value, one with a shortcut
    [
        item("notes", "Notes", Some("On"), None, MoreAction::Notes),
        item("shortcuts", "Keyboard shortcuts", None, Some("F1"), MoreAction::Shortcuts),
    ]
}

#[test]
fn the_more_menu_answers_with_the_action_of_its_row() {
    let mut h = harness(Vec::new(), |ui, out| render_more_menu(ui, LIGHT, &more_items(), out));
    assert_eq!(get(&h, "more-menu").accesskit_node().role(), Role::Menu);
    let row = get(&h, "more-shortcuts").accesskit_node();
    assert_eq!((row.role(), row.label().as_deref()), (Role::MenuItem, Some("Keyboard shortcuts")));
    // An action is not a value, so it is neither on nor off
    assert_eq!(row.toggled(), None);
    // Each row its own action
    click(&mut h, "more-shortcuts");
    click(&mut h, "more-notes");
    assert_eq!(*h.state(), [MoreAction::Shortcuts, MoreAction::Notes]);
}

#[test]
fn the_fit_menu_marks_the_present_mode() {
    let mut h = harness(Vec::new(), |ui, out| render_fit_dropdown(ui, LIGHT, FitMode::Width, out));
    let expanded = |h: &Harness<'_, _>| get(h, "fit-dropdown").accesskit_node().data().is_expanded();
    assert_eq!(get(&h, "fit-dropdown").accesskit_node().has_popup(), Some(HasPopup::Menu));
    assert_eq!(expanded(&h), Some(false));
    // Open it
    click(&mut h, "fit-dropdown");
    assert_eq!(expanded(&h), Some(true));
    // Actual size is an action, so it is never the chosen one
    let states = ["choice-fit-width", "choice-fit-page", "choice-actual"]
        .map(|id| get(&h, id).accesskit_node().toggled() == Some(Toggled::True));
    assert_eq!(states, [true, false, false]);
    click(&mut h, "choice-fit-page");
    assert_eq!(*h.state(), [ZoomEvent::Fit(FitMode::Page)]);
}

#[test]
fn the_pager_steps_and_names_what_it_counts() {
    let mut h = harness(Vec::new(), |ui, out| render_page_input(ui, LIGHT, &pager(3), out));
    click(&mut h, "pager-previous");
    click(&mut h, "pager-next");
    assert_eq!(*h.state(), [PagerEvent::Previous, PagerEvent::Next]);
    assert_eq!(label(&h, "pager-total"), "/ 10");
    // The parts stand side by side
    let rects = ["pager-previous", "pager-input", "pager-total", "pager-next"].map(|id| get(&h, id).rect());
    assert!(rects.windows(2).all(|pair| pair[0].right() <= pair[1].left()), "{rects:?}");
    // A deck has slides, not pages
    let slides = harness((), |ui, ()| {
        render_page_input(ui, LIGHT, &Pager { noun: PagerNoun::Slide, ..pager(3) }, &mut Vec::new());
    });
    assert_ne!(label(&h, "pager-next"), label(&slides, "pager-next"));
}

#[test]
fn escape_gives_up_what_was_typed_into_the_page_box() {
    let mut h = harness(Vec::new(), |ui, out| render_page_input(ui, LIGHT, &pager(3), out));
    type_over(&mut h, "pager-input", "8");
    // Not the way to submit
    press(&mut h, Key::Escape);
    assert!(!get(&h, "pager-input").is_focused());
    assert_eq!(get(&h, "pager-input").value().as_deref(), Some("3"));
    assert_eq!(*h.state(), []);
}

/// The width of the filled part of a progress bar, and of the bar.
fn progress(value: Option<f32>) -> (f32, f32, Option<f64>) {
    let h = harness((), move |ui, ()| {
        render_loading_bar(ui, LIGHT, value);
    });
    let mut filled = Rect::NOTHING;
    for ClippedShape { shape, .. } in &h.output().shapes {
        if let Shape::Mesh(mesh) = shape {
            // Its soft edge is clear, so only visible corners count
            let seen = mesh.vertices.iter().filter(|vertex| vertex.color != Color32::TRANSPARENT);
            seen.for_each(|vertex| filled.extend_with(vertex.pos));
        }
    }
    // What a screen reader is told
    let node = get(&h, "loading-bar");
    let width = if filled.is_positive() { filled.width() } else { 0.0 };
    (width, node.rect().width(), node.accesskit_node().numeric_value())
}

#[test]
fn the_progress_bar_fills_its_share() {
    // Beyond either end is drawn as that end
    for (value, share) in [(0.0, 0.0), (25.0, 0.25), (100.0, 1.0), (140.0, 1.0), (-5.0, 0.0)] {
        let (filled, whole, told) = progress(Some(value));
        assert!((filled - whole * share).abs() < 1.0, "{value}: {filled} of {whole}");
        assert_eq!(told, Some(f64::from(value)));
    }
    // An unknown progress shows a part and tells no number
    let (filled, whole, told) = progress(None);
    assert!(filled > 0.0 && filled < whole);
    assert_eq!(told, None);
}

fn chip(name: &str, compact: bool) -> FileChip {
    FileChip { kind: DocumentKind::Word, name: name.into(), compact }
}

#[test]
fn the_file_chip_cuts_a_long_name_and_tells_it_in_full() {
    let long = "A very long name of a quarterly report that does not fit.docx";
    let mut h = harness(0, move |ui, clicks| {
        *clicks += usize::from(render_file_chip(ui, LIGHT, &chip(long, false), 260.0).clicked());
    });
    // Never wider than it may be, and the badge stays inside
    let rect = get(&h, "file-chip").rect();
    assert!(rect.width() <= 260.0 && rect.contains_rect(get(&h, "view-only-badge").rect()), "{rect}");
    assert_eq!(label(&h, "file-chip"), long);
    get(&h, "file-chip").click();
    h.run_steps(2);
    assert_eq!(*h.state(), 1);
    // The whole name on hover, over the icon because the badge has a tooltip of its own
    h.hover_at(rect.left_center() + vec2(12.0, 0.0));
    wait(&mut h, 600);
    assert_eq!(label(&h, "tooltip"), long);
    // A short name needs none; a phone leaves the badge out
    let mut h = harness((), |ui, ()| {
        render_file_chip(ui, LIGHT, &chip("a.docx", true), 260.0);
    });
    get(&h, "file-chip").hover();
    wait(&mut h, 600);
    assert_eq!((all(&h, "tooltip").len(), all(&h, "view-only-badge").len()), (0, 0));
}

type Draw = fn(&mut Ui, Look);

fn draw_icon_button(ui: &mut Ui, look: Look) {
    render_icon_button(ui, look, &icon_button("search"));
}

fn draw_button(ui: &mut Ui, look: Look) {
    render_button(ui, look, &Button { test_id: "go".into(), label: "Go".into(), primary: true, enabled: true });
}

fn draw_toast(ui: &mut Ui, look: Look) {
    let item = NotificationItem { action_label: Some("Fix".into()), ..card("n", NotificationLevel::Error, "No") };
    render_notifications(ui.ctx(), look, ui.ctx().content_rect(), &[item], &mut Vec::new());
}

fn draw_checkbox(ui: &mut Ui, look: Look) {
    render_checkbox(ui, look, &TestId::from("case"), "Match case", true);
}

fn draw_chip(ui: &mut Ui, look: Look) {
    render_file_chip(ui, look, &chip("a.docx", false), 260.0);
}

fn draw_more(ui: &mut Ui, look: Look) {
    render_more_menu(ui, look, &more_items(), &mut Vec::new());
}

fn draw_zoom(ui: &mut Ui, look: Look) {
    let zoom = Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: false };
    render_zoom(ui, look, &zoom, &mut Vec::new());
}

/// Each widget: its test ids, and the colours that stand for it in either theme.
fn widgets() -> Vec<(Draw, &'static [&'static str], &'static [ColorToken])> {
    use ColorToken::{Accent, Danger, Text, TextMuted, Topbar};
    vec![
        // Buttons
        (draw_button, &["go"], &[Text]),
        (draw_icon_button, &["search"], &[]),
        (draw_zoom, &["zoom-out", "zoom-level", "zoom-in"], &[Text]),
        (|ui, look| render_fit_dropdown(ui, look, FitMode::Width, &mut Vec::new()), &["fit-dropdown"], &[Text]),
        // Fields
        (
            |ui, look| render_page_input(ui, look, &pager(3), &mut Vec::new()),
            &["pager-previous", "pager-input", "pager-next"],
            &[Text, TextMuted],
        ),
        (
            |ui, look| render_search_field(ui, look, &SearchField { query: "", width: 200.0 }, &mut Vec::new()),
            // Its border; the hint has one grey in both themes
            &["search-input"],
            &[Accent],
        ),
        (draw_checkbox, &["case"], &[Accent]),
        (|ui, look| drop(render_go_to(ui, look, &GO_TO_CELL)), &["goto-input", "goto-submit"], &[Text, Topbar]),
        // Menus, cards, dialogs
        (draw_more, &["more-notes", "more-shortcuts"], &[Text, TextMuted, Topbar]),
        (draw_toast, &["toast-action", "toast-close"], &[Danger, Topbar]),
        (
            |ui, look| _ = render_confirm(ui.ctx(), look, &Confirm::link("https://example.com".into())),
            &["link-cancel", "link-open"],
            &[Text, TextMuted, Topbar],
        ),
        // The chip of the top bar
        (draw_chip, &["file-chip"], &[Text]),
    ]
}

/// The colour of the focus ring is that of links too, so a ring is told by its shape: a frame around the control.
fn has_ring<S>(harness: &Harness<'_, S>, look: Look, id: &str) -> bool {
    let control = get(harness, id).rect();
    let ring = |shape: &Shape| match shape {
        // Not filled, in the colour of the ring, and larger than the control
        Shape::Rect(rect) => {
            let is_ring =
                rect.fill == Color32::TRANSPARENT && rect.stroke.color == FOCUS_RING_COLOR.color32(look.theme);
            is_ring && rect.rect.center().distance(control.center()) < 12.0 && rect.rect.height() > 0.0
        }
        _ => false,
    };
    // On any layer
    harness.output().shapes.iter().any(|clipped| ring(&clipped.shape))
}

#[test]
fn every_control_shows_the_focus_in_both_themes() {
    for (draw, ids, _) in widgets() {
        for look in [LIGHT, DARK] {
            for id in ids {
                let mut h = harness((), move |ui, ()| draw(ui, look));
                // A field or dialog may take the focus when it opens; give it to another one first
                h.key_press(Key::Escape);
                h.run_steps(2);
                get(&h, id).focus();
                h.run_steps(3);
                assert!(get(&h, id).is_focused(), "{id}");
                assert!(has_ring(&h, look, id), "{id} {look:?}");
                // One ring, on this control only
                let others = ids.iter().filter(|other| *other != id && has_ring(&h, look, other));
                assert_eq!(others.count(), 0, "{id} {look:?}");
            }
        }
    }
}

#[test]
fn every_widget_takes_its_colours_from_the_theme() {
    for (draw, ids, tokens) in widgets() {
        for (look, other) in [(LIGHT, DARK), (DARK, LIGHT)] {
            let h = harness((), move |ui, ()| draw(ui, look));
            // Each colour that stands for the widget
            for token in tokens {
                assert!(shows(&h, look, *token), "{ids:?} {token:?} {look:?}");
                // Unless another colour of this theme is the same
                let same = ColorToken::ALL.iter().any(|t| t.color32(look.theme) == token.color32(other.theme));
                assert!(same || !shows(&h, other, *token), "{ids:?} {token:?} of the other theme");
            }
        }
    }
}

#[test]
fn a_control_that_cannot_be_used_is_dimmed_and_takes_neither_click_nor_focus() {
    for look in [LIGHT, DARK] {
        // The two controls that can be switched off
        let icon = IconButton { enabled: false, ..icon_button("icon") };
        let text = Button { test_id: "text".into(), label: "Go".into(), primary: false, enabled: false };
        let mut h = harness(0, move |ui, clicks| {
            let clicked = [render_button(ui, look, &text).clicked(), render_icon_button(ui, look, &icon).clicked()];
            *clicks += clicked.into_iter().filter(|clicked| *clicked).count();
        });
        // No text in the full colour is left
        assert!(!shows(&h, look, ColorToken::Text));
        for id in ["text", "icon"] {
            assert!(get(&h, id).accesskit_node().is_disabled(), "{id}");
            // Neither the pointer nor the keyboard gets through
            click(&mut h, id);
            get(&h, id).focus();
            h.run_steps(2);
            assert!(!get(&h, id).is_focused(), "{id}");
        }
        assert_eq!(*h.state(), 0);
    }
}

#[test]
fn the_view_only_badge_explains_itself() {
    for look in [LIGHT, DARK] {
        let mut h = harness((), move |ui, ()| {
            render_view_only_badge(ui, look);
        });
        assert_eq!(label(&h, "view-only-badge"), "View only");
        assert!(shows(&h, look, ColorToken::TextMuted));
        // The reason is told on hover
        get(&h, "view-only-badge").hover();
        wait(&mut h, 600);
        // The words of the message catalog
        assert_eq!(label(&h, "tooltip"), vd_kernel::i18n::t("ui.view-only-hint", &[]));
    }
}

#[test]
fn reduced_motion_keeps_a_wrong_value_in_its_place() {
    let look = Look { reduced_motion: true, ..LIGHT };
    let mut h = harness(Vec::new(), move |ui, out| render_page_input(ui, look, &pager(3), out));
    // Not a page
    type_over(&mut h, "pager-input", "99");
    let place = get(&h, "pager-input").rect();
    press(&mut h, Key::Enter);
    // The border tells it, without a movement
    for _ in 0..4 {
        assert!(shows(&h, look, ColorToken::Danger));
        assert_eq!(get(&h, "pager-input").rect().left(), place.left());
        h.step();
    }
}

#[test]
fn a_bar_of_the_grid_takes_room_only_where_something_does_not_fit() {
    let outer = vec2(300.0, 200.0);
    let room = |width, height| vd_ui_kit::grid_area::grid_room(outer, vec2(width, height));
    assert_eq!(room(300.0, 200.0), outer);
    // One bar of 15 px at the side, or below
    assert_eq!((room(200.0, 201.0), room(301.0, 100.0)), (vec2(285.0, 200.0), vec2(300.0, 185.0)));
    // It fits without the other bar, and no longer with it
    assert_eq!((room(290.0, 201.0), room(301.0, 190.0)), (vec2(285.0, 185.0), vec2(285.0, 185.0)));
}

// From `$SRC` viewdocs.css: `:focus-visible{outline:2px solid var(--accent)}`
#[test]
fn the_ring_shows_for_the_keyboard_and_not_for_the_pointer() {
    let button = Button { test_id: "one".into(), label: "One".into(), primary: false, enabled: true };
    let mut h = harness((), move |ui, ()| {
        follow_input(ui.ctx());
        render_button(ui, LIGHT, &button);
    });
    // Without any input yet, as in a dialog that opened by itself
    get(&h, "one").focus();
    h.run_steps(2);
    assert!(get(&h, "one").is_focused() && !has_ring(&h, LIGHT, "one"));
    // A command says nothing about how somebody moves
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    assert!(!has_ring(&h, LIGHT, "one"));
    // A key does
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    assert!(has_ring(&h, LIGHT, "one"));
    // Until the mouse is used
    click(&mut h, "one");
    get(&h, "one").focus();
    h.run_steps(2);
    assert!(get(&h, "one").is_focused() && !has_ring(&h, LIGHT, "one"));
}

#[test]
fn a_dialog_tells_its_place_on_a_scaled_screen() {
    let mut h = dialog(Confirm::link("https://example.com/x".into()));
    for scale in [1.0, 2.0] {
        // In this window without a screen, twice the scale leaves room for half as many points
        h.set_pixels_per_point(scale);
        h.run_steps(3);
        let (place, button) = (get(&h, "link-modal").rect(), get(&h, "link-open").rect());
        // In points it is as large as before, in the middle of the window, and its buttons lie in it
        assert!((place.size() - vec2(380.0, 304.0)).length() < 2.0, "{scale}: {place}");
        assert!((place.center() - h.ctx.content_rect().center()).length() < 2.0, "{scale}: {place}");
        assert!(place.contains_rect(button), "{scale}: {place} {button}");
    }
}
