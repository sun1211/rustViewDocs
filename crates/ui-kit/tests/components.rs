//! The component cases of `$SRC` `packages/ui-dom/test/components.test.tsx` that belong to P5-02, on the widgets.

mod common;

use common::*;
use eframe::egui::accesskit::{Invalid, Role, Toggled};
use eframe::egui::{Key, Modifiers};
use vd_ui_kit::icons::IconName;
use vd_ui_kit::style;
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::*;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel};

/// Whether the node is marked as holding a wrong value.
fn is_invalid<S>(harness: &egui_kittest::Harness<'_, S>, test_id: &str) -> bool {
    use egui_kittest::kittest::NodeT;
    node(harness, test_id).accesskit_node().data().invalid() == Some(Invalid::True)
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-11] the page box follows the page, submits on Enter and shakes then resets on an invalid number"
#[test]
fn f_ui_11_the_page_box_follows_the_page_submits_on_enter_and_shakes_then_resets_on_an_invalid_number() {
    // The state: the pager, the current page and what was submitted
    type State = (PageInputState, u64, Vec<String>);
    let mut h = harness((PageInputState::default(), 3, Vec::new()), |ui, (state, page, sent): &mut State| {
        page_input(ui, LIGHT, state, (*page, 10), Noun::Page, &mut |text| {
            sent.push(text.to_owned());
            text == "7"
        });
    });
    assert_eq!(node(&h, "pager-input").value().as_deref(), Some("3"));
    type_over(&mut h, "pager-input", "7");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().2, ["7"]);
    assert!(!is_invalid(&h, "pager-input"));
    // An invalid number: the danger border for 150 ms, and the box returns to the current page
    type_over(&mut h, "pager-input", "99");
    press(&mut h, Key::Enter);
    assert!(is_invalid(&h, "pager-input"));
    assert_eq!(node(&h, "pager-input").value().as_deref(), Some("3"));
    h.run_steps(4);
    assert!(!is_invalid(&h, "pager-input"));
    // The box follows the document
    h.state_mut().1 = 4;
    h.run_steps(2);
    assert_eq!(node(&h, "pager-input").value().as_deref(), Some("4"));
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-11] the search field steps with Enter and Shift+Enter and closes with Escape"
#[test]
fn f_ui_11_the_search_field_steps_with_enter_and_shift_enter_and_closes_with_escape() {
    // The state: the field and what was asked
    type State = (SearchFieldState, Vec<String>);
    let mut h = harness((SearchFieldState::default(), Vec::new()), |ui, (state, calls): &mut State| {
        for event in search_field(ui, LIGHT, state, "x") {
            calls.push(match event {
                SearchEvent::Query(query) => format!("q:{query}"),
                SearchEvent::Next => "next".to_owned(),
                SearchEvent::Previous => "previous".to_owned(),
                SearchEvent::Close => "close".to_owned(),
            });
        }
        if let Some(on) = check(ui, LIGHT, "search-match-case", "Match case", false) {
            calls.push(format!("case:{on}"));
        }
    });
    // The field is focused when the bar opens
    assert!(node(&h, "search-input").is_focused());
    // Enter, Shift+Enter and Escape, in this order
    press(&mut h, Key::Enter);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    h.run_steps(2);
    press(&mut h, Key::Escape);
    type_over(&mut h, "search-input", "xy");
    click(&mut h, "search-match-case");
    assert_eq!(h.state().1, ["next", "previous", "close", "q:xy", "case:true"]);
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-11] Go to closes on a valid target and shakes and clears on an invalid one"
#[test]
fn f_ui_11_go_to_closes_on_a_valid_target_and_shakes_and_clears_on_an_invalid_one() {
    // A cell reference; only B7 exists
    type State = (GoToState, u32);
    let mut h = harness((GoToState::default(), 0), |ui, (state, closed): &mut State| {
        let done = go_to_popover(ui.ctx(), LIGHT, state, Noun::Cell, "A1", &mut |text| text == "B7");
        *closed += u32::from(done);
    });
    assert!(node(&h, "goto-input").is_focused());
    // A wrong target keeps the popover open and empties the field
    type_over(&mut h, "goto-input", "nope");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().1, 0);
    assert_eq!(node(&h, "goto-input").value().as_deref(), Some(""));
    assert!(is_invalid(&h, "goto-input"));
    type_over(&mut h, "goto-input", "B7");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().1, 1);
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-11] icon buttons announce their name and shortcut, and toggles expose their state"
#[test]
fn f_ui_11_icon_buttons_announce_their_name_and_shortcut_and_toggles_expose_their_state() {
    // A pressed tool, a disabled one and a plain button
    let mut h = harness(Vec::new(), |ui, clicks: &mut Vec<u8>| {
        let search =
            IconButton { shortcut: Some("Ctrl+F"), active: Some(true), ..IconButton::new(IconName::Search, "Search") };
        if icon_button(ui, LIGHT, "search", search).clicked() {
            clicks.push(1);
        }
        let close = IconButton { disabled: true, ..IconButton::new(IconName::Close, "Close") };
        if icon_button(ui, LIGHT, "close", close).clicked() {
            clicks.push(9);
        }
        if button(ui, LIGHT, "go", Button { label: "Go", primary: true, disabled: false }).clicked() {
            clicks.push(2);
        }
    });
    use egui_kittest::kittest::NodeT;
    let search = node(&h, "search").accesskit_node();
    // Name and pressed state are what a screen reader hears
    assert_eq!(search.label().as_deref(), Some("Search"));
    assert_eq!(search.toggled(), Some(Toggled::True));
    assert!(node(&h, "close").accesskit_node().is_disabled());
    // A plain action has no pressed state
    assert_eq!(node(&h, "close").accesskit_node().toggled(), None);
    // The tooltip shows the name and the shortcut
    node(&h, "search").hover();
    h.run_steps(16);
    assert_eq!(node(&h, "tooltip").accesskit_node().label().as_deref(), Some("Search Ctrl+F"));
    assert!(texts(&h).iter().any(|(text, ..)| text == "Ctrl+F"));
    // The disabled button does not answer
    click(&mut h, "search");
    click(&mut h, "close");
    click(&mut h, "go");
    assert_eq!(h.state(), &[1, 2]);
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-11] the zoom dropdown lists presets, merges the fit options on tablet, and applies a choice"
#[test]
fn f_ui_11_the_zoom_dropdown_lists_presets_merges_the_fit_options_on_tablet_and_applies_a_choice() {
    let mut h = harness(Vec::new(), |ui, calls: &mut Vec<ZoomEvent>| {
        let props = ZoomControl { zoom: 1.0, fit: FitMode::None, label: "100%", merge_fit: true };
        calls.extend(zoom_control(ui, LIGHT, props));
    });
    click(&mut h, "zoom-level");
    use egui_kittest::kittest::{NodeT, Queryable};
    // Presets and, on tablet, the fit options in one list
    assert_eq!(h.query_all_by(|n| n.role() == Role::MenuItemRadio).count(), 10);
    assert_eq!(node(&h, "choice-zoom-1").accesskit_node().toggled(), Some(Toggled::True));
    assert_eq!(node(&h, "choice-zoom-1.5").accesskit_node().toggled(), Some(Toggled::False));
    click(&mut h, "choice-zoom-1.5");
    click(&mut h, "zoom-in");
    assert_eq!(h.state(), &[ZoomEvent::Zoom(1.5), ZoomEvent::In]);
    // Choosing closes the menu
    assert_eq!(h.query_all_by(|n| n.role() == Role::Menu).count(), 0);
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-15] a toast shows level, title, count, action and close; the stack draws nothing when empty"
#[test]
fn f_ui_15_a_toast_shows_level_title_count_action_and_close_the_stack_draws_nothing_when_empty() {
    use egui_kittest::kittest::NodeT;
    // A fully loaded card: every optional part is present, so every part must be drawn
    let h = harness((), |ui, ()| {
        let card = Toast {
            level: NotificationLevel::Warning,
            title: Some("Careful"),
            message: "Something",
            count: 3,
            action: Some("Fix"),
            dismissable: true,
        };
        toast(ui, LIGHT, eframe::egui::Id::unique("card"), 380.0, card);
    });
    // The level names the card and sets the badge colour
    assert_eq!(node(&h, "toast-card").accesskit_node().label().as_deref(), Some("warning"));
    let warning = style::VD_TOAST_IS_WARNING.decls.iter().find_map(|decl| match decl {
        style::Decl::Tone(paint) => paint.rgba(AppTheme::Light),
        _ => None,
    });
    assert!(fills(&h).contains(&warning.unwrap().color32()));
    assert_eq!(node(&h, "toast-title").value().as_deref(), Some("Careful"));
    assert_eq!(node(&h, "toast-count").value().as_deref(), Some("×3"));
    assert_eq!(node(&h, "toast-action").accesskit_node().label().as_deref(), Some("Fix"));
    assert_eq!(node(&h, "toast-close").accesskit_node().label().as_deref(), Some("Dismiss notification"));
    // The parts are on screen, not only in the tree
    let drawn: Vec<String> = texts(&h).into_iter().map(|(text, ..)| text).collect();
    for part in ["Careful", "Something", "×3", "Fix"] {
        assert!(drawn.iter().any(|t| t == part), "{part} in {drawn:?}");
    }

    // Nothing to say: no empty region is left in the window
    let mut h = harness(Vec::new(), |ui, items: &mut Vec<NotificationItem>| {
        notification_stack(ui.ctx(), LIGHT, &mut StackState::default(), items);
    });
    // Not even the named region
    assert_eq!(test_ids(&h), Vec::<String>::new());
    // A success card is a polite live region
    h.state_mut().push(NotificationItem {
        id: "n1".to_owned(),
        level: NotificationLevel::Success,
        title: None,
        message: "Copied".to_owned(),
        action_label: None,
        count: 1,
        duration_ms: 3000,
        stamp: 0,
    });
    h.run_steps(3);
    assert_eq!(node(&h, "toast").accesskit_node().role(), Role::Status);
    assert_eq!(node(&h, "toast-message").value().as_deref(), Some("Copied"));
}

// Ported: packages/ui-dom/test/components.test.tsx "[F-UI-16] confirmations show a badge, the subject in a detail box and a hint; the safe button has the focus"
#[test]
fn f_ui_16_confirmations_show_a_badge_the_subject_in_a_detail_box_and_a_hint_the_safe_button_has_the_focus() {
    use egui_kittest::kittest::NodeT;
    type State = (ModalState, Vec<bool>);
    // The link dialog shows the URL in the detail box and a hint about what opening does
    let mut h = harness((ModalState::default(), Vec::new()), |ui, (state, answers): &mut State| {
        answers.extend(confirm_dialog(ui.ctx(), LIGHT, state, &link_confirm("https://example.com/x")));
    });
    // Every part of the dialog is there
    for id in ["modal-badge", "confirm-detail", "confirm-hint", "link-cancel", "link-open"] {
        assert!(find(&h, id).is_some(), "{id}");
    }
    assert_eq!(node(&h, "link-url").value().as_deref(), Some("https://example.com/x"));
    assert!(node(&h, "link-cancel").is_focused());
    assert!(!node(&h, "link-open").is_focused());
    // Enter on the focused safe button cancels
    press(&mut h, Key::Enter);
    assert_eq!(h.state().1.first(), Some(&false));

    let large = |ui: &mut eframe::egui::Ui, state: &mut State| {
        let question = large_file(80 * 1024 * 1024, Some("Big.xlsx"));
        state.1.extend(confirm_dialog(ui.ctx(), LIGHT, &mut state.0, &question));
    };
    let mut h = harness((ModalState::default(), Vec::new()), large);
    let badge = style::VD_MODAL_BADGE_IS_WARNING.background().and_then(|p| p.rgba(AppTheme::Light));
    assert!(fills(&h).contains(&badge.unwrap().color32()));
    assert_eq!(node(&h, "large-file-name").value().as_deref(), Some("Big.xlsx"));
    assert!(texts(&h).iter().any(|(text, ..)| text == "80.0 MB"));
    assert_eq!(node(&h, "large-open").accesskit_node().label().as_deref(), Some("Open anyway"));
    assert_eq!(node(&h, "large-cancel").accesskit_node().label().as_deref(), Some("Cancel"));
    // Opening is only slow, so the primary button has the focus
    assert!(node(&h, "large-open").is_focused());
    press(&mut h, Key::Enter);
    assert_eq!(h.state().1.first(), Some(&true));
}
