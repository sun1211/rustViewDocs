//! What the card asks beside the ported cases: every widget disabled, focused and in the dark theme, its test id in
//! AccessKit, and the limits of each. Expected values are those of `$SRC` and of the design sheet.

mod common;

use common::*;
use eframe::egui::accesskit::{HasPopup, Invalid, Role, Toggled};
use eframe::egui::{self, Event, Id, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use vd_contracts::{DocumentKind, PageLayoutMode, PaperTheme, ViewSettings};
use vd_ui_kit::icons::IconName;
use vd_ui_kit::theme::ColorToken;
use vd_ui_kit::widgets::*;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreAction, MoreContext, MoreItem, build_more_items};
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel};

const LOOKS: [Look; 2] = [LIGHT, DARK];

/// The role, name and disabled state of a node.
fn said<S>(h: &Harness<'_, S>, id: &str) -> (Role, Option<String>, bool) {
    let node = node(h, id).accesskit_node();
    (node.role(), node.label(), node.is_disabled())
}

/// A node as `said` reports it.
fn is(role: Role, name: &str, disabled: bool) -> (Role, Option<String>, bool) {
    (role, Some(name.to_owned()), disabled)
}

fn value<S>(h: &Harness<'_, S>, id: &str) -> Option<String> {
    node(h, id).accesskit_node().value()
}

fn invalid<S>(h: &Harness<'_, S>, id: &str) -> bool {
    node(h, id).accesskit_node().data().invalid() == Some(Invalid::True)
}

// Markup and the bars are shown
fn view() -> ViewSettings {
    // The settings of a first launch
    ViewSettings {
        // Actual size, continuous pages
        zoom: 1.0,
        layout: PageLayoutMode::Continuous,
        paper: PaperTheme::Light,
        app_theme: None,
        show_markup: true,
        show_field_codes: false,
        show_gridlines: true,
        show_formulas: false,
        show_sidebar: true,
        show_status_bar: true,
    }
}

fn word_items() -> Vec<MoreItem> {
    // A Word document has the longest menu: 8 rows
    let view = view();
    let context = MoreContext {
        kind: DocumentKind::Word,
        view: &view,
        capabilities: None,
        notes_open: false,
        embedded: false,
        can_reopen_as_text: false,
    };
    // Built as the shell builds them, with the catalog's words
    build_more_items(&context, &|key, _| vd_kernel::i18n::t(key, &[]))
}

/// Every widget that sits in the flow, once.
fn all_controls(ui: &mut egui::Ui, look: Look, state: &mut (PageInputState, SearchFieldState)) {
    // Secondary and primary button, icon button, badge
    button(ui, look, "plain", Button { label: "Cancel", primary: false, disabled: false });
    button(ui, look, "primary", Button { label: "Open", primary: true, disabled: false });
    let search = IconButton { shortcut: Some("Ctrl+F"), ..IconButton::new(IconName::Search, "Search") };
    icon_button(ui, look, "icon", search);
    view_only_badge(ui, look);
    // Pager, zoom, search, check box and bar
    page_input(ui, look, &mut state.0, (3, 24), Noun::Page, &mut |_| true);
    zoom_control(ui, look, ZoomControl { zoom: 1.0, fit: FitMode::None, label: "100%", merge_fit: false });
    fit_dropdown(ui, look, FitMode::Width);
    search_field(ui, look, &mut state.1, "renewal");
    check(ui, look, "check", "Match case", false);
    loading_bar(ui, look, Some(70.0));
}

const CONTROL_IDS: [&str; 15] = [
    "check",
    "fit-dropdown",
    "icon",
    "loading-bar",
    "pager-input",
    "pager-next",
    "pager-previous",
    "pager-total",
    "plain",
    "primary",
    "search-input",
    "view-only-badge",
    "zoom-in",
    "zoom-level",
    "zoom-out",
];

#[test]
fn every_control_writes_its_test_id_role_and_name_in_both_themes() {
    for look in LOOKS {
        // One frame holds every control of the flow
        let h = harness(Default::default(), move |ui, state| all_controls(ui, look, state));
        assert_eq!(test_ids(&h), CONTROL_IDS);
        // Roles and names, in the order of the frame
        assert_eq!(said(&h, "plain"), is(Role::Button, "Cancel", false));
        assert_eq!(said(&h, "primary"), is(Role::Button, "Open", false));
        assert_eq!(said(&h, "icon"), is(Role::Button, "Search", false));
        assert_eq!(said(&h, "pager-previous"), is(Role::Button, "Previous page", false));
        assert_eq!(said(&h, "pager-next"), is(Role::Button, "Next page", false));
        assert_eq!(said(&h, "pager-input").1.as_deref(), Some("Page number"));
        assert_eq!(value(&h, "pager-total").as_deref(), Some("/ 24"));
        assert_eq!(said(&h, "zoom-out"), is(Role::Button, "Zoom out", false));
        assert_eq!(said(&h, "zoom-level"), is(Role::Button, "Zoom level", false));
        assert_eq!(value(&h, "zoom-level").as_deref(), Some("100%"));
        assert_eq!(said(&h, "zoom-in"), is(Role::Button, "Zoom in", false));
        assert_eq!(said(&h, "fit-dropdown"), is(Role::Button, "Fit", false));
        assert_eq!(said(&h, "search-input").1.as_deref(), Some("Find in document"));
        assert_eq!(said(&h, "check"), is(Role::CheckBox, "Match case", false));
        assert_eq!(said(&h, "loading-bar"), is(Role::ProgressIndicator, "Loading", false));
        // The badge explains itself to a screen reader
        assert_eq!(value(&h, "view-only-badge").as_deref(), Some("View only"));
        let badge = node(&h, "view-only-badge").accesskit_node();
        assert_eq!(badge.description().as_deref(), Some("This viewer cannot edit or save documents."));
    }
}

#[test]
fn colours_follow_the_theme() {
    let [light, dark] = LOOKS.map(|look| {
        let h = harness(Default::default(), move |ui, state| all_controls(ui, look, state));
        // The primary button is filled with the action colour of the theme, the secondary with the top bar colour
        let primary = boxes(&h, token(look, ColorToken::Action));
        assert!(primary.contains(&rect_of(&h, "primary")), "{primary:?}");
        assert!(boxes(&h, token(look, ColorToken::Topbar)).contains(&rect_of(&h, "plain")));
        assert_eq!(text_color(&h, "Open"), Some(token(look, ColorToken::OnAction)));
        assert_eq!(text_color(&h, "Cancel"), Some(token(look, ColorToken::Text)));
        assert_eq!(text_color(&h, "View only"), Some(token(look, ColorToken::TextMuted)));
        (text_color(&h, "Cancel"), fills(&h))
    });
    // The two themes really differ
    assert_ne!(light.0, dark.0);
    assert_ne!(light.1, dark.1);
}

#[test]
fn the_sizes_are_those_of_the_design() {
    let h = harness(Default::default(), |ui, state| all_controls(ui, LIGHT, state));
    assert_eq!(rect_of(&h, "plain").height(), 36.0);
    assert_eq!(rect_of(&h, "icon").size(), Vec2::new(40.0, 40.0));
    assert_eq!(rect_of(&h, "view-only-badge").height(), 24.0);
    assert_eq!(rect_of(&h, "zoom-level").height(), 32.0);
    assert_eq!(rect_of(&h, "loading-bar").height(), 4.0);
    // The pill search field: 320 by 34; the number box: 48 by 32
    let pill = boxes(&h, token(LIGHT, ColorToken::Sidebar));
    assert!(pill.iter().any(|r| r.size() == Vec2::new(320.0, 34.0)), "{pill:?}");
    assert!(boxes(&h, token(LIGHT, ColorToken::Topbar)).iter().any(|r| r.size() == Vec2::new(48.0, 32.0)));
    // 18 px of padding and 1 px of border on each side of the label
    let label = texts(&h).into_iter().find(|(text, ..)| text == "Cancel").unwrap().2;
    assert!((rect_of(&h, "plain").width() - label.width() - 38.0).abs() < 0.6);
}

#[test]
fn a_disabled_area_disables_every_control_and_no_click_or_key_gets_through() {
    for look in LOOKS {
        // The state of the fields and everything any control asked for
        type State = ((PageInputState, SearchFieldState), Vec<String>);
        let mut h = harness(State::default(), move |ui, (state, log): &mut State| {
            ui.add_enabled_ui(false, |ui| {
                let plain = Button { label: "Cancel", primary: false, disabled: false };
                if button(ui, look, "plain", plain).clicked() {
                    log.push("button".to_owned());
                }
                if icon_button(ui, look, "icon", IconButton::new(IconName::Search, "Search")).clicked() {
                    log.push("icon".to_owned());
                }
                page_input(ui, look, &mut state.0, (3, 24), Noun::Page, &mut |t| {
                    log.push(t.to_owned());
                    true
                });
                let props = ZoomControl { zoom: 1.0, fit: FitMode::None, label: "100%", merge_fit: false };
                log.extend(zoom_control(ui, look, props).map(|e| format!("{e:?}")));
                log.extend(fit_dropdown(ui, look, FitMode::None).map(|e| format!("{e:?}")));
                log.extend(search_field(ui, look, &mut state.1, "q").iter().map(|e| format!("{e:?}")));
                log.extend(check(ui, look, "check", "Match case", false).map(|v| v.to_string()));
            });
        });
        // Buttons and triggers
        for id in ["plain", "icon", "pager-previous", "pager-next", "zoom-out", "zoom-level", "zoom-in"] {
            assert!(node(&h, id).accesskit_node().is_disabled(), "{id}");
            click(&mut h, id);
        }
        // Boxes and fields
        for id in ["fit-dropdown", "check", "pager-input", "search-input"] {
            assert!(node(&h, id).accesskit_node().is_disabled(), "{id}");
            click(&mut h, id);
        }
        // Keys reach none of them
        press(&mut h, Key::Enter);
        press(&mut h, Key::Escape);
        assert_eq!(h.state().1, Vec::<String>::new());
        // No menu opened either
        assert!(find(&h, "choice-menu").is_none());
    }
}

#[test]
fn a_disabled_button_is_faint_and_keeps_its_name() {
    let mut h = harness(0_u32, |ui, clicks: &mut u32| {
        let off = Button { label: "Cancel", primary: false, disabled: true };
        *clicks += u32::from(button(ui, LIGHT, "off", off).clicked());
        let icon = IconButton { disabled: true, ..IconButton::new(IconName::Close, "Close") };
        *clicks += u32::from(icon_button(ui, LIGHT, "shut", icon).clicked());
    });
    assert_eq!(said(&h, "off"), is(Role::Button, "Cancel", true));
    // Half opaque, as `.vd-btn[disabled]`
    let faint = token(LIGHT, ColorToken::Topbar).gamma_multiply(0.5);
    assert!(fills(&h).contains(&faint));
    click(&mut h, "off");
    click(&mut h, "shut");
    assert_eq!(*h.state(), 0);
    // A disabled button still explains itself
    node(&h, "shut").hover();
    h.run_steps(16);
    assert_eq!(said(&h, "tooltip").1.as_deref(), Some("Close"));
}

#[test]
fn a_focused_control_shows_the_ring_in_both_themes_and_an_unfocused_one_does_not() {
    for look in LOOKS {
        let mut h = harness(Default::default(), move |ui, state| all_controls(ui, look, state));
        // The search field takes the focus when its bar opens: its ring is the only one
        assert_eq!(rings(&h, look), [rings_around(rect_search(&h, look))]);
        for id in ["plain", "primary", "icon", "zoom-level", "fit-dropdown", "check", "zoom-in", "pager-next"] {
            focus(&mut h, id);
            assert!(node(&h, id).is_focused(), "{id}");
            let found = rings(&h, look);
            assert_eq!(found.len(), 1, "{id}: {found:?}");
            // The ring sits 1 px outside the control
            assert!(found[0].expand(0.1).contains_rect(rect_of(&h, id)), "{id}");
            assert!(found[0].width() - rect_of(&h, id).width() < 8.0, "{id}");
        }
        focus(&mut h, "pager-input");
        assert_eq!(rings(&h, look).len(), 1);
    }
}

/// The box of the pill field.
fn rect_search(h: &Harness<'_, (PageInputState, SearchFieldState)>, look: Look) -> Rect {
    let pill = boxes(h, token(look, ColorToken::Sidebar));
    pill.into_iter().find(|r| r.size() == Vec2::new(320.0, 34.0)).unwrap_or(Rect::NOTHING)
}

/// The ring of a box: the design's 1 px offset.
fn rings_around(rect: Rect) -> Rect {
    rect.expand(1.0)
}

#[test]
fn the_keyboard_presses_a_focused_button_and_check_box() {
    let mut h = harness(Vec::new(), |ui, log: &mut Vec<String>| {
        if button(ui, LIGHT, "go", Button { label: "Go", primary: true, disabled: false }).clicked() {
            log.push("go".to_owned());
        }
        log.extend(check(ui, LIGHT, "on", "On", true).map(|v| v.to_string()));
    });
    // Enter and Space both press
    focus(&mut h, "go");
    press(&mut h, Key::Enter);
    h.run_steps(2);
    press(&mut h, Key::Space);
    h.run_steps(2);
    focus(&mut h, "on");
    press(&mut h, Key::Space);
    h.run_steps(2);
    // A ticked box asks to be unticked
    // Two presses of the button, one of the box
    assert_eq!(h.state(), &["go", "go", "false"]);
    assert_eq!(node(&h, "on").accesskit_node().toggled(), Some(Toggled::True));
}

#[test]
fn hover_darkens_the_primary_button_and_tints_the_others() {
    for look in LOOKS {
        let mut h = harness(Default::default(), move |ui, state| all_controls(ui, look, state));
        node(&h, "primary").hover();
        h.run_steps(2);
        let [r, g, b, _] = token(look, ColorToken::Action).to_array();
        // `brightness(0.93)`
        let darker = |c: u8| (f32::from(c) * 0.93).round() as u8;
        assert!(boxes(&h, egui::Color32::from_rgb(darker(r), darker(g), darker(b))).contains(&rect_of(&h, "primary")));
        // The others take the hover colour
        for id in ["plain", "icon", "zoom-level"] {
            node(&h, id).hover();
            h.run_steps(2);
            assert!(boxes(&h, token(look, ColorToken::Hover)).contains(&rect_of(&h, id)), "{id}");
        }
    }
}

#[test]
fn an_icon_button_exposes_toggle_menu_and_shortcut_state() {
    // A released toggle, a closed and an open menu button, one with a shortcut
    let h = harness((), |ui, ()| {
        let off = IconButton { active: Some(false), ..IconButton::new(IconName::Search, "Off") };
        icon_button(ui, LIGHT, "off", off);
        let closed = IconButton { menu_open: Some(false), ..IconButton::new(IconName::Menu, "Closed") };
        icon_button(ui, LIGHT, "closed", closed);
        let open = IconButton { menu_open: Some(true), ..IconButton::new(IconName::Menu, "Open") };
        icon_button(ui, LIGHT, "open", open);
        let key = IconButton { shortcut: Some("PgUp"), ..IconButton::new(IconName::Left, "Back") };
        icon_button(ui, LIGHT, "key", key);
    });
    let data = |id: &'static str| node(&h, id).accesskit_node().data().clone();
    // Only toggles say pressed, only menu buttons say expanded
    assert_eq!(data("off").toggled(), Some(Toggled::False));
    assert_eq!(data("off").has_popup(), None);
    assert_eq!(data("off").is_expanded(), None);
    assert_eq!((data("closed").has_popup(), data("closed").is_expanded()), (Some(HasPopup::Menu), Some(false)));
    assert_eq!(data("open").is_expanded(), Some(true));
    assert_eq!(data("key").keyboard_shortcut(), Some("PgUp"));
    assert_eq!(data("off").keyboard_shortcut(), None);
    // Only the pressed tool has the accent tint
    assert!(!fills(&h).contains(&token(LIGHT, ColorToken::AccentTint)));
    // Its icon is drawn in the accent colour, that of the others is not
    for look in LOOKS {
        for (active, accent) in [(None, false), (Some(false), false), (Some(true), true)] {
            let h = harness((), move |ui, ()| {
                let tool = IconButton { active, ..IconButton::new(IconName::Search, "Tool") };
                icon_button(ui, look, "tool", tool);
            });
            let colors = line_colors(&h);
            assert!(!colors.is_empty());
            assert_eq!(colors.iter().all(|c| *c == token(look, ColorToken::Accent)), accent, "{active:?}");
        }
    }
}

#[test]
fn the_tooltip_waits_half_a_second_and_the_clock_restarts_when_the_pointer_leaves() {
    let mut h = harness((), |ui, ()| {
        icon_button(ui, LIGHT, "icon", IconButton::new(IconName::Search, "Search"));
    });
    node(&h, "icon").hover();
    // 10 frames of 50 ms: 450 ms after the pointer arrived
    h.run_steps(10);
    assert!(find(&h, "tooltip").is_none());
    h.run_steps(2);
    assert_eq!(said(&h, "tooltip"), is(Role::Tooltip, "Search", false));
    // Below the button and centred on it
    let (tip, button) = (rect_of(&h, "tooltip"), rect_of(&h, "icon"));
    assert!((tip.center().x - button.center().x).abs() < 1.0, "{tip:?} {button:?}");
    assert!((tip.min.y - button.max.y - 6.0).abs() < 1.0, "{tip:?} {button:?}");
    h.hover_at(Pos2::new(900.0, 600.0));
    h.run_steps(2);
    assert!(find(&h, "tooltip").is_none());
    node(&h, "icon").hover();
    h.run_steps(8);
    assert!(find(&h, "tooltip").is_none());
    // The focus alone brings it too
    h.hover_at(Pos2::new(900.0, 600.0));
    h.run_steps(2);
    focus(&mut h, "icon");
    h.run_steps(12);
    assert!(find(&h, "tooltip").is_some());
}

#[test]
fn the_tooltip_fades_in_and_less_motion_shows_it_at_once() {
    let run = |reduced_motion: bool| {
        let look = Look { reduced_motion, ..LIGHT };
        let mut h = harness((), move |ui, ()| {
            icon_button(ui, look, "icon", IconButton::new(IconName::Search, "Search"));
        });
        node(&h, "icon").hover();
        // How opaque the bubble is on each of the frames around the end of the delay
        let dark = token(look, ColorToken::Tooltip);
        let mut seen = Vec::new();
        for _ in 0..20 {
            h.step();
            let faded = fills(&h).into_iter().filter(|c| c.a() > 0);
            seen.extend(faded.filter(|c| *c == dark.gamma_multiply(f32::from(c.a()) / 255.0)).map(|c| c.a()));
        }
        seen
    };
    // Half way after 50 ms of the 100 ms fade, then solid
    // Without less motion a frame in between is seen
    let faded = run(false);
    assert!(faded.iter().any(|a| (100..=160).contains(a)), "{faded:?}");
    assert_eq!(faded.last(), Some(&255));
    let still = run(true);
    assert!(!still.is_empty() && still.iter().all(|a| *a == 255), "{still:?}");
}

#[test]
fn zoom_presets_are_checked_only_near_their_value_in_a_fixed_zoom() {
    let checked = |zoom: f64, fit: FitMode| {
        let found = zoom_choices(zoom, fit, false).into_iter().filter(|c| c.checked);
        found.map(|c| c.id).collect::<Vec<_>>()
    };
    // Half a percent point to either side
    assert_eq!(checked(1.0, FitMode::None), ["zoom-1"]);
    assert_eq!(checked(1.0049, FitMode::None), ["zoom-1"]);
    assert_eq!(checked(0.9951, FitMode::None), ["zoom-1"]);
    assert_eq!(checked(1.0051, FitMode::None), Vec::<String>::new());
    assert_eq!(checked(0.9949, FitMode::None), Vec::<String>::new());
    assert_eq!(checked(1.0, FitMode::Width), Vec::<String>::new());
    assert_eq!(checked(1.0, FitMode::Page), Vec::<String>::new());
    // A zoom that is no number checks nothing
    for bad in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        assert_eq!(checked(bad, FitMode::None), Vec::<String>::new(), "{bad}");
    }
}

#[test]
fn zoom_and_fit_entries_are_those_of_the_source() {
    // Seven presets, as `String(value)` names them
    let plain = zoom_choices(3.0, FitMode::None, false);
    let ids: Vec<&str> = plain.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["zoom-0.5", "zoom-0.75", "zoom-1", "zoom-1.25", "zoom-1.5", "zoom-2", "zoom-3"]);
    // With their percent labels
    let labels: Vec<&str> = plain.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["50%", "75%", "100%", "125%", "150%", "200%", "300%"]);
    assert_eq!(plain[0].event, ZoomEvent::Zoom(0.5));
    assert_eq!(plain[6].event, ZoomEvent::Zoom(3.0));
    assert!(plain[6].checked);
    // Fit entries: actual size is an action, never checked
    for (mode, width, page) in
        [(FitMode::None, false, false), (FitMode::Width, true, false), (FitMode::Page, false, true)]
    {
        let fit: Vec<(String, String, bool, ZoomEvent)> =
            fit_choices(mode).into_iter().map(|c| (c.id, c.label, c.checked, c.event)).collect();
        let row = |id: &str, label: &str, on, event| (id.to_owned(), label.to_owned(), on, event);
        assert_eq!(
            fit,
            [
                row("fit-width", "Fit width", width, ZoomEvent::Fit(FitMode::Width)),
                row("fit-page", "Fit page", page, ZoomEvent::Fit(FitMode::Page)),
                row("actual", "Actual size", false, ZoomEvent::Zoom(1.0)),
            ]
        );
    }
    // On tablet the fit entries follow the presets
    let merged = zoom_choices(1.0, FitMode::Page, true);
    assert_eq!(merged.len(), 10);
    assert_eq!(merged[8].id, "fit-page");
    assert!(merged[8].checked);
}

#[test]
fn the_zoom_buttons_and_the_fit_dropdown_answer_with_their_events() {
    let mut h = harness(Vec::new(), |ui, log: &mut Vec<ZoomEvent>| {
        let props = ZoomControl { zoom: 1.0, fit: FitMode::None, label: "100%", merge_fit: false };
        log.extend(zoom_control(ui, LIGHT, props));
        log.extend(fit_dropdown(ui, LIGHT, FitMode::Page));
    });
    // The two buttons answer at once
    click(&mut h, "zoom-out");
    click(&mut h, "zoom-in");
    click(&mut h, "zoom-level");
    // Without the merge only the presets are listed
    assert_eq!(count(&h, "choice-zoom-"), 7);
    assert!(find(&h, "choice-fit-width").is_none());
    // Only one popover at a time: opening the other one closes this one
    click(&mut h, "fit-dropdown");
    assert_eq!(count(&h, "choice-zoom-"), 0);
    assert_eq!(node(&h, "choice-fit-page").accesskit_node().toggled(), Some(Toggled::True));
    assert_eq!(node(&h, "fit-dropdown").accesskit_node().data().is_expanded(), Some(true));
    assert_eq!(node(&h, "zoom-level").accesskit_node().data().is_expanded(), Some(false));
    click(&mut h, "choice-actual");
    assert_eq!(h.state(), &[ZoomEvent::Out, ZoomEvent::In, ZoomEvent::Zoom(1.0)]);
}

/// Clicks a point with the primary button.
fn click_at<S>(h: &mut Harness<'_, S>, pos: Pos2) {
    // Press and release, one frame each
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.step();
    }
    h.run_steps(3);
}

#[test]
fn a_popover_opens_below_its_trigger_and_closes_by_trigger_outside_click_and_escape() {
    let mut h = harness((), |ui, ()| {
        ui.horizontal(|ui| {
            ui.add_space(400.0);
            let props = Button { label: "Trigger", primary: false, disabled: false };
            let right = button(ui, LIGHT, "right", props);
            popover(&right, false, |ui| check(ui, LIGHT, "inside-right", "A wide content of the panel", false));
            let props = Button { label: "Other", primary: false, disabled: false };
            let left = button(ui, LIGHT, "left", props);
            popover(&left, true, |ui| check(ui, LIGHT, "inside-left", "A wide content of the panel", false));
        });
    });
    // Closed until its trigger is clicked
    assert!(find(&h, "inside-right").is_none());
    click(&mut h, "right");
    let (panel, trigger) = (rect_of(&h, "inside-right"), rect_of(&h, "right"));
    // Right edges line up, 4 px below
    assert!((panel.max.x - trigger.max.x).abs() < 1.0, "{panel:?} {trigger:?}");
    assert!((panel.min.y - trigger.max.y - 4.0).abs() < 1.0, "{panel:?} {trigger:?}");
    click(&mut h, "right");
    assert!(find(&h, "inside-right").is_none());
    // Aligned to the left edge when asked
    click(&mut h, "left");
    let (panel, trigger) = (rect_of(&h, "inside-left"), rect_of(&h, "left"));
    assert!((panel.min.x - trigger.min.x).abs() < 1.0, "{panel:?} {trigger:?}");
    // A click inside keeps it open
    click(&mut h, "inside-left");
    assert!(find(&h, "inside-left").is_some());
    // A press outside, then Escape
    click_at(&mut h, Pos2::new(50.0, 650.0));
    assert!(find(&h, "inside-left").is_none());
    click(&mut h, "left");
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(find(&h, "inside-left").is_none());
    // One open at a time: the other trigger closes the first panel and opens its own
    click(&mut h, "left");
    assert!(find(&h, "inside-left").is_some());
    click(&mut h, "right");
    assert!(find(&h, "inside-left").is_none());
    assert!(find(&h, "inside-right").is_some());
}

#[test]
fn the_more_menu_shows_values_and_shortcuts_and_answers_with_the_action() {
    for look in LOOKS {
        let items = word_items();
        assert_eq!(items.len(), 8);
        let mut h = harness(Vec::new(), move |ui, log: &mut Vec<MoreAction>| {
            log.extend(more_menu(ui, look, &items));
        });
        // A row is named by its label and value
        assert_eq!(said(&h, "more-menu").0, Role::Menu);
        assert_eq!(said(&h, "more-layout"), is(Role::MenuItem, "Page layout Continuous", false));
        assert_eq!(node(&h, "more-layout").accesskit_node().toggled(), None);
        // 248 px at least, rows of 36 px
        assert_eq!(rect_of(&h, "more-menu").width(), 248.0);
        assert_eq!(rect_of(&h, "more-layout").height(), 36.0);
        assert_eq!(rect_of(&h, "more-menu").height(), 8.0 * 36.0 + 14.0);
        // Rows are reached and pressed like buttons
        focus(&mut h, "more-layout");
        assert_eq!(rings(&h, look).len(), 1);
        click(&mut h, "more-layout");
        assert_eq!(h.state(), &[word_items()[0].action]);
    }
}

#[test]
fn the_more_menu_stops_at_eight_rows_and_takes_an_empty_or_odd_list() {
    let base = word_items()[0].clone();
    // Nine rows with an icon name the set does not have
    let many: Vec<MoreItem> = (0..9)
        .map(|n| {
            let mut item = base.clone();
            item.label = format!("Row {n}");
            item.icon = "no-such-icon";
            item.value = None;
            item.shortcut = Some("?");
            item
        })
        .collect();
    let h = harness((), |ui, ()| {
        more_menu(ui, LIGHT, &many);
    });
    let labels = h.query_all_by(|n| n.role() == Role::MenuItem).map(|n| n.accesskit_node().label().unwrap());
    let labels: Vec<String> = labels.collect();
    // The ninth is not drawn
    assert_eq!(labels.len(), 8);
    assert_eq!(labels[0], "Row 0 ?");
    assert_eq!(labels[7], "Row 7 ?");
    // A row with a value and a shortcut shows the value
    let mut both = base.clone();
    both.label = "Both".to_owned();
    both.value = Some("On".to_owned());
    both.shortcut = Some("Ctrl+B");
    let h = harness((), |ui, ()| {
        more_menu(ui, LIGHT, std::slice::from_ref(&both));
    });
    assert!(texts(&h).iter().any(|(t, ..)| t == "On"));
    assert!(!texts(&h).iter().any(|(t, ..)| t == "Ctrl+B"));
    // An empty list is an empty box
    let mut h = harness(Vec::new(), |ui, log: &mut Vec<MoreAction>| log.extend(more_menu(ui, LIGHT, &[])));
    assert_eq!(rect_of(&h, "more-menu").height(), 14.0);
    click(&mut h, "more-menu");
    assert!(h.state().is_empty());
}

#[test]
fn a_choice_menu_marks_the_checked_row_and_answers_with_its_index() {
    let long = "A choice with a very long name that is wider than the menu at its minimum width";
    let mut h = harness(Vec::new(), move |ui, log: &mut Vec<usize>| {
        let rows = [Choice { id: "a", label: "One", checked: false }, Choice { id: "b", label: long, checked: true }];
        log.extend(choice_menu(ui, LIGHT, &rows));
    });
    assert_eq!(said(&h, "choice-a"), is(Role::MenuItemRadio, "One", false));
    assert_eq!(node(&h, "choice-a").accesskit_node().toggled(), Some(Toggled::False));
    assert_eq!(node(&h, "choice-b").accesskit_node().toggled(), Some(Toggled::True));
    // The menu grows with its longest row, the dot included
    let text = texts(&h).into_iter().find(|(t, ..)| t == long).unwrap().2;
    let row = rect_of(&h, "choice-b");
    assert!(row.contains_rect(text));
    assert!(row.max.x - 10.0 - text.max.x >= 20.0 - 0.6, "{row:?} {text:?}");
    // One dot, in the checked row
    let dots = circles(&h, token(LIGHT, ColorToken::Accent));
    assert_eq!(dots.len(), 1);
    assert!(row.contains_rect(dots[0]), "{row:?} {dots:?}");
    // The index, not the id, is returned
    click(&mut h, "choice-b");
    assert_eq!(h.state(), &[1]);
    let h = harness((), |ui, ()| {
        choice_menu(ui, LIGHT, &[Choice { id: "a", label: "1", checked: false }]);
    });
    // 120 px at least
    assert_eq!(rect_of(&h, "choice-menu").width(), 120.0);
}

/// The pager with what was submitted and the arrows pressed.
#[derive(Default)]
struct Pager {
    state: PageInputState,
    value: u64,
    total: u64,
    sent: Vec<String>,
    steps: Vec<PagerStep>,
}

fn pager<'a>(look: Look, noun: Noun, total: u64) -> Harness<'a, Pager> {
    // Only "7" is a page
    // The box is on page 3
    harness(Pager { value: 3, total, ..Pager::default() }, move |ui, p: &mut Pager| {
        let sent = &mut p.sent;
        let step = page_input(ui, look, &mut p.state, (p.value, p.total), noun, &mut |text| {
            sent.push(text.to_owned());
            text == "7"
        });
        p.steps.extend(step);
    })
}

#[test]
fn the_pager_arrows_answer_and_take_the_name_of_the_noun() {
    // The arrows are named after what is counted
    for (noun, word, previous, next) in
        [(Noun::Page, "page", "Previous page", "Next page"), (Noun::Slide, "slide", "Previous slide", "Next slide")]
    {
        assert_eq!(noun.word(), word);
        let mut h = pager(LIGHT, noun, 9);
        assert_eq!(said(&h, "pager-previous").1.as_deref(), Some(previous));
        assert_eq!(said(&h, "pager-next").1.as_deref(), Some(next));
        // With the keys that do the same
        let key = |id: &'static str| node(&h, id).accesskit_node().data().keyboard_shortcut().map(str::to_owned);
        assert_eq!((key("pager-previous").as_deref(), key("pager-next").as_deref()), (Some("PgUp"), Some("PgDn")));
        // Each arrow answers once
        click(&mut h, "pager-next");
        click(&mut h, "pager-previous");
        assert_eq!(h.state().steps, [PagerStep::Next, PagerStep::Previous]);
    }
    assert_eq!(Noun::Cell.word(), "cell");
}

#[test]
fn the_pager_rejects_empty_input_drops_unsent_text_and_takes_the_largest_total() {
    let mut h = pager(LIGHT, Noun::Page, u64::MAX);
    // A total beyond the message's number type saturates
    assert_eq!(value(&h, "pager-total"), Some(format!("/ {}", i64::MAX)));
    type_over(&mut h, "pager-input", "");
    press(&mut h, Key::Backspace);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().sent, [""]);
    assert!(invalid(&h, "pager-input"));
    assert_eq!(h.state().state.text(), "3");
    h.run_steps(4);
    // Typed but not sent: leaving the box puts the page back
    type_over(&mut h, "pager-input", "12");
    assert_eq!(h.state().state.text(), "12");
    focus(&mut h, "pager-next");
    assert_eq!(h.state().state.text(), "3");
    assert_eq!(h.state().sent, [""]);
    // A hostile length changes nothing but the text
    type_over(&mut h, "pager-input", &"9".repeat(5000));
    press(&mut h, Key::Enter);
    assert!(invalid(&h, "pager-input"));
    assert_eq!(value(&h, "pager-input").as_deref(), Some("3"));
}

#[test]
fn a_rejected_number_has_the_danger_border_and_shakes_for_150_ms() {
    for look in [LIGHT, DARK, Look { reduced_motion: true, ..LIGHT }] {
        let mut h = pager(look, Noun::Page, 9);
        // The border of `.vd-pageinput.is-invalid`
        let danger = token(look, ColorToken::Danger);
        let border = |h: &Harness<'_, Pager>| {
            strokes(h).into_iter().find(|(width, color, _)| *width == 1.0 && *color == danger).map(|s| s.2)
        };
        assert_eq!(border(&h), None);
        type_over(&mut h, "pager-input", "99");
        let rest = strokes(&h).into_iter().find(|(.., r)| r.size() == Vec2::new(48.0, 32.0)).unwrap().2;
        press(&mut h, Key::Enter);
        // One frame after Enter is 50 ms into the shake: a third of the way, 2 px to the left
        h.step();
        let moved = border(&h).unwrap().min.x - rest.min.x;
        if look.reduced_motion {
            assert_eq!(moved, 0.0);
        } else {
            assert!(moved.abs() > 0.5 && moved.abs() <= 3.0, "{moved}");
        }
        // Over after 150 ms
        h.run_steps(3);
        assert_eq!(border(&h), None);
        assert!(!invalid(&h, "pager-input"));
    }
}

#[test]
fn the_shake_follows_its_keyframes() {
    // 25% of 150 ms is 3 px left, 75% is 3 px right, straight lines between
    let near = |seconds: f64, expected: f32| {
        let found = shake_offset(seconds, false);
        assert!((found - expected).abs() < 0.01, "{seconds}: {found}");
    };
    // Keyframes and the points half way between them
    near(0.0, 0.0);
    near(0.01875, -1.5);
    near(0.0375, -3.0);
    near(0.075, 0.0);
    near(0.1125, 3.0);
    near(0.13125, 1.5);
    for outside in [-0.01, 0.15, 0.2, f64::NAN, f64::INFINITY] {
        assert_eq!(shake_offset(outside, false), 0.0, "{outside}");
    }
    assert_eq!(shake_offset(0.0375, true), 0.0);
}

/// The search field with a query the caller keeps.
type Search = (SearchFieldState, String, Vec<SearchEvent>);

fn search<'a>(look: Look, query: &str) -> Harness<'a, Search> {
    // The query is the caller's: it is updated from the events
    let state = (SearchFieldState::default(), query.to_owned(), Vec::new());
    // A button above gives the focus somewhere else to go
    harness(state, move |ui, (field, query, log): &mut Search| {
        button(ui, look, "before", Button { label: "Before", primary: false, disabled: false });
        for event in search_field(ui, look, field, query) {
            if let SearchEvent::Query(typed) = &event {
                query.clone_from(typed);
            }
            log.push(event);
        }
    })
}

#[test]
fn the_search_field_selects_its_text_when_it_opens_and_listens_only_with_the_focus() {
    let mut h = search(DARK, "old words");
    // Typing replaces the selected query
    h.event(Event::Text("n".to_owned()));
    h.step();
    assert_eq!(h.state().2, [SearchEvent::Query("n".to_owned())]);
    // The focus is taken once: it stays where the user puts it, and the keys are not for the field then
    focus(&mut h, "before");
    press(&mut h, Key::Escape);
    press(&mut h, Key::Enter);
    h.run_steps(3);
    assert!(!node(&h, "search-input").is_focused());
    assert_eq!(h.state().2.len(), 1);
    // An emptied query is reported as empty
    type_over(&mut h, "search-input", "");
    press(&mut h, Key::Backspace);
    assert_eq!(h.state().2.last(), Some(&SearchEvent::Query(String::new())));
}

#[test]
fn the_search_field_narrows_with_its_row() {
    // A window narrower than the 320 px of the field
    let h = sized(Vec2::new(200.0, 200.0), SearchFieldState::default(), |ui, state| {
        search_field(ui, LIGHT, state, "");
    });
    let pill = boxes(&h, token(LIGHT, ColorToken::Sidebar));
    assert!(pill.iter().any(|r| r.width() < 200.0 && r.height() == 34.0), "{pill:?}");
    assert!(texts(&h).iter().any(|(t, ..)| t == "Find in document"));
}

/// The go-to popover: its state, how often it asked to close and what was submitted.
type GoTo = (GoToState, u32, Vec<String>);

fn goto<'a>(look: Look, noun: Noun, initial: &'static str) -> Harness<'a, GoTo> {
    // Only B7 is a target
    harness(GoTo::default(), move |ui, (state, closed, sent): &mut GoTo| {
        // Count the frames that ask to close
        let done = go_to_popover(ui.ctx(), look, state, noun, initial, &mut |text| {
            sent.push(text.to_owned());
            text == "B7"
        });
        *closed += u32::from(done);
    })
}

#[test]
fn go_to_names_its_noun_sits_at_the_top_and_closes_by_escape_or_go() {
    // Each noun has its title and placeholder
    for (look, noun, title, hint) in [
        (LIGHT, Noun::Page, "Go to page", "Page number"),
        (DARK, Noun::Slide, "Go to slide", "Slide number"),
        (LIGHT, Noun::Cell, "Go to cell", "B7 or Sheet2!A1"),
    ] {
        let mut h = goto(look, noun, "");
        assert_eq!(said(&h, "goto-popover"), is(Role::Dialog, title, false));
        assert_eq!(said(&h, "goto-submit"), is(Role::Button, "Go", false));
        assert_eq!(said(&h, "goto-input").1.as_deref(), Some(noun.word()));
        assert!(texts(&h).iter().any(|(t, ..)| t == hint), "{hint}");
        // 8 px from the top, centred, 232 px wide
        let card = rect_of(&h, "goto-popover");
        assert_eq!((card.min.y, card.width()), (8.0, 232.0));
        assert!((card.center().x - 500.0).abs() < 1.0);
        // Escape submits nothing
        press(&mut h, Key::Escape);
        assert_eq!(h.state().1, 1);
        assert!(h.state().2.is_empty());
    }
}

#[test]
fn go_to_selects_the_initial_target_and_the_go_button_submits() {
    let mut h = goto(LIGHT, Noun::Cell, "A1");
    assert_eq!(h.state().0.text(), "A1");
    // The initial target is selected, so typing replaces it
    h.event(Event::Text("x".to_owned()));
    h.step();
    assert_eq!(h.state().0.text(), "x");
    // The Go button submits as Enter does
    click(&mut h, "goto-submit");
    assert_eq!((h.state().1, h.state().2.clone()), (0, vec!["x".to_owned()]));
    assert_eq!(h.state().0.text(), "");
    type_over(&mut h, "goto-input", "B7");
    click(&mut h, "goto-submit");
    assert_eq!(h.state().1, 1);
}

// Every card has an action
fn item(id: &str, level: NotificationLevel, title: Option<&str>, message: &str, count: u32) -> NotificationItem {
    NotificationItem {
        // The id also names the action, so a test can tell them apart
        id: id.to_owned(),
        level,
        title: title.map(str::to_owned),
        message: message.to_owned(),
        action_label: Some(format!("Act {id}")),
        count,
        // The countdown is not the widget's
        duration_ms: 0,
        stamp: 0,
    }
}

/// The stack: its cards and what it asked.
type Stack = (StackState, Vec<NotificationItem>, Vec<NotificationEvent>);

fn stack<'a>(look: Look, size: Vec2, items: Vec<NotificationItem>) -> Harness<'a, Stack> {
    sized(size, (StackState::default(), items, Vec::new()), move |ui, (state, items, log): &mut Stack| {
        log.extend(notification_stack(ui.ctx(), look, state, items));
    })
}

const WINDOW: Vec2 = Vec2::new(1000.0, 700.0);

fn every_level() -> Vec<NotificationItem> {
    // One card of each level; one stands for two
    vec![
        item("s", NotificationLevel::Success, None, "Saved nothing", 1),
        item("i", NotificationLevel::Info, Some("News"), "Something", 2),
        item("w", NotificationLevel::Warning, None, "Careful", 1),
        item("e", NotificationLevel::Error, Some("Broken"), "Damaged", 1),
    ]
}

/// The nodes with one test id, from top to bottom.
fn all_of<'t>(h: &'t Harness<'_, Stack>, id: &'static str) -> Vec<egui_kittest::Node<'t>> {
    let mut found: Vec<_> = h.query_all_by(move |n| n.author_id() == Some(id)).collect();
    found.sort_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y));
    found
}

#[test]
fn the_stack_announces_problems_at_once_and_colours_each_level() {
    for look in LOOKS {
        let h = stack(look, WINDOW, every_level());
        assert_eq!(said(&h, "toast-zone"), is(Role::Region, "Notifications", false));
        // Errors and warnings are alerts
        let roles: Vec<Role> = all_of(&h, "toast").iter().map(|n| n.accesskit_node().role()).collect();
        assert_eq!(roles, [Role::Status, Role::Status, Role::Alert, Role::Alert]);
        let levels: Vec<String> =
            all_of(&h, "toast-card").iter().map(|n| n.accesskit_node().label().unwrap()).collect();
        assert_eq!(levels, ["success", "info", "warning", "error"]);
        assert_eq!(all_of(&h, "toast")[3].accesskit_node().label().as_deref(), Some("Broken Damaged"));
        for color in [ColorToken::Success, ColorToken::Accent, ColorToken::HitCurrent, ColorToken::Danger] {
            assert!(boxes(&h, token(look, color)).iter().any(|r| r.size() == Vec2::new(28.0, 28.0)), "{color:?}");
        }
        // Only the card that folds two has a counter
        // A count of 1 has no counter
        assert_eq!(all_of(&h, "toast-count").len(), 1);
        let counter = all_of(&h, "toast-count")[0].accesskit_node();
        assert_eq!(counter.value().as_deref(), Some("×2"));
        assert_eq!(counter.description().as_deref(), Some("Repeated 2 times"));
    }
}

#[test]
fn the_stack_sits_above_the_status_bar_and_narrows_with_the_window() {
    // 380 px, or the window less 32
    for (window, width) in [(1000.0, 380.0), (412.0, 380.0), (411.0, 379.0), (300.0, 268.0)] {
        let h = stack(LIGHT, Vec2::new(window, 700.0), every_level());
        let cards: Vec<Rect> = all_of(&h, "toast-card").iter().map(|n| n.rect()).collect();
        for card in &cards {
            assert_eq!(card.width(), width, "{window}");
            assert_eq!(card.max.x, window - 16.0, "{window}");
        }
        // 28 px of status bar and 24 of air below, 8 between the cards
        assert_eq!(cards[3].max.y, 700.0 - 52.0);
        assert_eq!(cards[1].min.y - cards[0].max.y, 8.0);
    }
}

#[test]
fn the_buttons_of_a_card_answer_with_its_id_and_the_pointer_and_focus_hold_it() {
    let items = vec![
        item("one", NotificationLevel::Info, None, "First", 1),
        item("two", NotificationLevel::Error, None, "Second", 1),
    ];
    let held = |id: &str, held| NotificationEvent::Held { id: id.to_owned(), held };
    // Two cards, nothing held yet
    let mut h = stack(LIGHT, WINDOW, items);
    assert!(h.state().2.is_empty());
    let first = all_of(&h, "toast-card")[0].rect();
    h.hover_at(first.center());
    h.run_steps(5);
    // Held once, not at every frame
    assert_eq!(h.state().2, [held("one", true)]);
    h.hover_at(Pos2::new(10.0, 10.0));
    h.run_steps(3);
    assert_eq!(h.state().2[1..], [held("one", false)]);
    h.state_mut().2.clear();
    // The focus on a button holds the card too
    all_of(&h, "toast-action")[1].focus();
    h.run_steps(3);
    assert_eq!(h.state().2, [held("two", true)]);
    all_of(&h, "toast-close")[1].focus();
    h.run_steps(3);
    assert_eq!(h.state().2, [held("two", true)]);
    assert_eq!(rings(&h, LIGHT).len(), 1);
    // The cross answers from the keyboard
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().2.last(), Some(&NotificationEvent::Dismiss("two".to_owned())));
    all_of(&h, "toast-action")[0].focus();
    h.run_steps(2);
    press(&mut h, Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().2.last(), Some(&NotificationEvent::Action("one".to_owned())));
    // A card that leaves takes its hold with it, without an event; the same id later is held anew
    h.state_mut().2.clear();
    let gone = h.state_mut().1.remove(0);
    h.run_steps(3);
    assert!(h.state().2.is_empty(), "{:?}", h.state().2);
    h.state_mut().1.insert(0, gone);
    h.run_steps(2);
    assert!(h.state().2.is_empty(), "{:?}", h.state().2);
    let first = all_of(&h, "toast-card")[0].rect();
    h.hover_at(first.center());
    h.run_steps(3);
    assert!(h.state().2.contains(&held("one", true)), "{:?}", h.state().2);
}

#[test]
fn a_hostile_or_endless_message_stays_inside_its_card() {
    // Direction override, NUL, line breaks and very long words
    let hostile = format!("a\u{202e}\u{0}\n\n\tb {} {}", "x".repeat(2000), "word ".repeat(200));
    let h = stack(LIGHT, WINDOW, vec![item("h", NotificationLevel::Warning, Some(&hostile), &hostile, u32::MAX)]);
    let card = all_of(&h, "toast-card")[0].rect();
    assert_eq!(card.width(), 380.0);
    for (text, _, place) in texts(&h) {
        assert!(place.min.x >= card.min.x - 0.5 && place.max.x <= card.max.x + 0.5, "{text:.40}: {place:?}");
    }
    // Runs of blanks and line breaks are one space, as `white-space: normal`
    let h = stack(LIGHT, WINDOW, vec![item("c", NotificationLevel::Info, None, "  two \n\n  words\t", 1)]);
    assert!(texts(&h).iter().any(|(t, ..)| t == "two words"));
}

#[test]
fn a_card_without_title_action_or_close_has_none_of_them() {
    // The smallest card: a count of 0 and an empty message
    let mut h = harness(Vec::new(), |ui, log: &mut Vec<(Option<ToastClick>, bool)>| {
        let card = Toast {
            level: NotificationLevel::Info,
            title: None,
            message: "",
            count: 0,
            action: None,
            dismissable: false,
        };
        let (click, _, focused) = toast(ui, LIGHT, Id::unique("bare"), 380.0, card);
        log.push((click, focused));
    });
    // No title, counter, action or cross
    assert_eq!(test_ids(&h), ["toast-card", "toast-message"]);
    h.run_steps(2);
    assert!(h.state().iter().all(|seen| *seen == (None, false)));
}

#[test]
fn a_card_in_a_disabled_area_answers_to_nothing() {
    // Both buttons inside a disabled area
    let mut h = harness(Vec::new(), |ui, log: &mut Vec<ToastClick>| {
        ui.add_enabled_ui(false, |ui| {
            let card = Toast {
                level: NotificationLevel::Info,
                title: None,
                message: "Off",
                count: 1,
                action: Some("Act"),
                dismissable: true,
            };
            log.extend(toast(ui, LIGHT, Id::unique("off"), 380.0, card).0);
        });
    });
    // Neither is enabled
    for id in ["toast-action", "toast-close"] {
        assert!(node(&h, id).accesskit_node().is_disabled(), "{id}");
        click(&mut h, id);
    }
    // Nothing was asked
    assert!(h.state().is_empty());
}

#[test]
fn the_two_questions_say_what_the_source_says() {
    // The link question, field by field
    let link = link_confirm("mailto:a@example.com");
    assert_eq!(
        link,
        Confirm {
            title: "Open this link in your browser?".to_owned(),
            icon: IconName::Info,
            tone: ConfirmTone::Info,
            message: "This link goes outside the document. It will open in your browser.".to_owned(),
            detail: Some(Detail::Url("mailto:a@example.com".to_owned())),
            hint: Some("Opens in your default browser. The document never loads it.".to_owned()),
            confirm_label: "Open link".to_owned(),
            cancel_label: "Cancel".to_owned(),
            focus: ConfirmFocus::Cancel,
            test_id: "link-modal",
            cancel_id: "link-cancel",
            confirm_id: "link-open",
        }
    );
    // The large-file question without a name
    let large = large_file(80 * 1024 * 1024, None);
    assert_eq!(large.title, "Large file");
    assert_eq!(large.message, "This file is 80.0 MB. Opening it may take a while and use a lot of memory.");
    assert_eq!(large.hint.as_deref(), Some("Cancel and nothing is read from the file."));
    assert_eq!((large.icon, large.tone, large.focus), (IconName::Alert, ConfirmTone::Warning, ConfirmFocus::Confirm));
    assert_eq!((large.test_id, large.cancel_id, large.confirm_id), ("large-file-modal", "large-cancel", "large-open"));
    assert_eq!(large.detail, Some(Detail::Empty));
    // An empty name is no name
    assert_eq!(large_file(0, Some("")).detail, Some(Detail::Empty));
    // The largest size does not panic
    let named = large_file(u64::MAX, Some("a.docx"));
    assert!(matches!(named.detail, Some(Detail::File { ref name, .. }) if name == "a.docx"));
}

/// A button behind a dialog that is shown while `open`.
struct Behind {
    state: ModalState,
    question: Confirm,
    open: bool,
    answers: Vec<bool>,
    behind: u32,
}

fn dialog<'a>(look: Look, size: Vec2, question: Confirm, open: bool) -> Harness<'a, Behind> {
    // A new dialog state
    let first = Behind { state: ModalState::default(), question, open, answers: Vec::new(), behind: 0 };
    // The dialog is shown until it answers
    sized(size, first, move |ui, s: &mut Behind| {
        let props = Button { label: "Behind", primary: false, disabled: false };
        s.behind += u32::from(button(ui, look, "behind", props).clicked());
        if s.open
            && let Some(answer) = confirm_dialog(ui.ctx(), look, &mut s.state, &s.question)
        {
            s.answers.push(answer);
            s.open = false;
        }
    })
}

#[test]
fn a_dialog_is_modal_covers_the_window_and_gives_the_focus_back() {
    for look in LOOKS {
        let mut h = dialog(look, WINDOW, link_confirm("https://example.com/x"), false);
        // The focus is behind when the dialog opens
        focus(&mut h, "behind");
        h.state_mut().open = true;
        h.run_steps(4);
        assert!(node(&h, "link-cancel").is_focused());
        assert_eq!(rings(&h, look).len(), 1);
        let data = node(&h, "link-modal").accesskit_node().data().clone();
        assert_eq!((data.role(), data.is_modal()), (Role::Dialog, true));
        assert_eq!(said(&h, "link-modal").1.as_deref(), Some("Open this link in your browser?"));
        assert_eq!(rect_of(&h, "link-modal-scrim").size(), WINDOW);
        // The scrim takes the clicks and does not answer
        let at = rect_of(&h, "behind").center();
        click_at(&mut h, at);
        assert_eq!((h.state().behind, h.state().answers.len()), (0, 0));
        // Escape is the shell's, not the dialog's
        press(&mut h, Key::Escape);
        h.run_steps(2);
        assert!(h.state().open);
        click(&mut h, "link-open");
        assert_eq!(h.state().answers, [true]);
        assert!(node(&h, "behind").is_focused());
        assert_eq!(h.state().state, ModalState::default());
    }
}

#[test]
fn closing_a_dialog_without_an_answer_gives_the_focus_back() {
    let mut h = dialog(LIGHT, WINDOW, large_file(1, Some("a")), false);
    // The focus is behind when the dialog opens
    focus(&mut h, "behind");
    h.state_mut().open = true;
    h.run_steps(4);
    assert!(node(&h, "large-open").is_focused());
    // The shell closes it on Escape
    h.state_mut().open = false;
    let ctx = h.ctx.clone();
    h.state_mut().state.close(&ctx);
    h.run_steps(3);
    assert!(node(&h, "behind").is_focused());
    assert_eq!(h.state().state, ModalState::default());
    click(&mut h, "behind");
    assert_eq!(h.state().behind, 1);
}

#[test]
fn a_dialog_is_380_px_wide_at_most_and_its_parts_are_optional() {
    for (window, width) in [(1000.0, 380.0), (300.0, 300.0)] {
        let h = dialog(LIGHT, Vec2::new(window, 700.0), link_confirm(&"u".repeat(3000)), true);
        // The parts are as wide as the box less its padding and border
        assert_eq!(rect_of(&h, "confirm-detail").width(), width - 58.0);
        let inside = rect_of(&h, "confirm-detail").expand(0.5);
        assert!(inside.contains_rect(rect_of(&h, "link-url")));
    }
    // No hint, no detail box, the danger tone
    let mut bare = large_file(5, None);
    bare.hint = None;
    bare.detail = None;
    bare.tone = ConfirmTone::Danger;
    let h = dialog(LIGHT, WINDOW, bare, true);
    assert!(find(&h, "confirm-detail").is_none() && find(&h, "confirm-hint").is_none());
    let danger = token(LIGHT, ColorToken::Danger);
    assert_eq!(
        value(&h, "confirm-message").as_deref(),
        Some("This file is 5 B. Opening it may take a while and use a lot of memory.")
    );
    let badge = rect_of(&h, "modal-badge");
    assert_eq!(badge.size(), Vec2::new(40.0, 40.0));
    let tinted = vd_ui_kit::style::VD_MODAL_BADGE_IS_DANGER.background().and_then(|p| p.rgba(LIGHT.theme));
    assert!(boxes(&h, tinted.map_or(danger, |c| c.color32())).contains(&badge));
    // A large file without a name keeps an empty box
    let h = dialog(LIGHT, WINDOW, large_file(5, None), true);
    assert!(find(&h, "confirm-detail").is_some() && find(&h, "large-file-name").is_none());
}

#[test]
fn a_long_file_name_is_cut_with_an_ellipsis_and_keeps_the_size_visible() {
    let name = format!("{}.xlsx", "quarterly figures ".repeat(40));
    let h = dialog(DARK, WINDOW, large_file(80 * 1024 * 1024, Some(&name)), true);
    // One cut line, left of the size
    let drawn = texts(&h);
    let (_, cut, place) = drawn.iter().find(|(t, ..)| t.starts_with("quarterly figures")).unwrap();
    assert!(*cut);
    let (.., size) = drawn.iter().find(|(t, ..)| t == "80.0 MB").unwrap();
    assert!(place.max.x <= size.min.x, "{place:?} {size:?}");
    assert!(rect_of(&h, "confirm-detail").contains_rect(*size));
    // Assistive technology hears the whole name
    assert_eq!(value(&h, "large-file-name").as_deref(), Some(name.as_str()));
}

#[test]
fn the_progress_share_is_rounded_capped_and_falls_back_to_the_sheet() {
    // Rounding, the cap and the values that are not a width
    for (value, expected) in [
        (None, 40.0),
        (Some(0.0), 0.0),
        (Some(69.4), 69.0),
        (Some(69.5), 70.0),
        (Some(100.0), 100.0),
        (Some(101.0), 100.0),
        (Some(1e30), 100.0),
        (Some(-1.0), 40.0),
        (Some(f32::NAN), 40.0),
        (Some(f32::INFINITY), 40.0),
        (Some(f32::NEG_INFINITY), 40.0),
    ] {
        // Exact, not near
        assert_eq!(progress_percent(value), expected, "{value:?}");
    }
}

#[test]
fn the_loading_bar_fills_its_share_with_the_brand_gradient() {
    for look in LOOKS {
        for (value, share) in [(None, 0.4), (Some(70.0), 0.7), (Some(100.0), 1.0)] {
            let h = harness((), move |ui, ()| {
                loading_bar(ui, look, value);
            });
            let bar = rect_of(&h, "loading-bar");
            let [mesh] = mesh_bounds(&h)[..] else { panic!("one gradient") };
            // The round ends are outside the mesh
            assert!((mesh.width() + 4.0 - bar.width() * share).abs() < 0.5, "{value:?} {mesh:?} {bar:?}");
            assert_eq!(mesh.min.x, bar.min.x + 2.0);
            // Rose at the start, sky at the end
            let ends = fills(&h);
            let [r, _, b, _] = ends[ends.len() - 2].to_array();
            let [sr, _, sb, _] = ends[ends.len() - 1].to_array();
            assert!(r > sr && b < sb, "{ends:?}");
            let numeric = node(&h, "loading-bar").accesskit_node().data().numeric_value();
            assert_eq!(numeric, value.map(f64::from));
        }
        // An empty share draws nothing
        let h = harness((), move |ui, ()| {
            loading_bar(ui, look, Some(0.0));
        });
        assert!(mesh_bounds(&h).is_empty());
    }
}

#[test]
fn test_ids_come_from_fixed_and_built_strings() {
    assert_eq!(TestId::from("a").as_str(), "a");
    assert_eq!(TestId::from(String::from("choice-zoom-1")).as_str(), "choice-zoom-1");
    assert_eq!(TestId::from("a"), TestId::from(String::from("a")));
}

#[test]
fn a_search_field_takes_the_focus_only_once_it_is_enabled_and_loses_its_keys_when_disabled() {
    type State = (SearchFieldState, bool, Vec<SearchEvent>);
    // The field starts inside a disabled area
    let mut h = harness((SearchFieldState::default(), false, Vec::new()), |ui, (state, on, log): &mut State| {
        ui.add_enabled_ui(*on, |ui| log.extend(search_field(ui, LIGHT, state, "q")));
    });
    assert!(!node(&h, "search-input").is_focused());
    // The bar "opens" for the user when the field first works
    h.state_mut().1 = true;
    h.run_steps(3);
    assert!(node(&h, "search-input").is_focused());
    h.state_mut().1 = false;
    h.step();
    press(&mut h, Key::Enter);
    press(&mut h, Key::Escape);
    assert!(h.state().2.is_empty(), "{:?}", h.state().2);
}

#[test]
fn the_popover_of_go_to_and_the_toasts_appear_at_once() {
    // The boxes are asked for only after the harness has settled, so that their first frames are seen
    type State = (bool, GoToState, StackState);
    let items = every_level();
    for toasts in [false, true] {
        let shown = items.clone();
        let mut h = harness(State::default(), move |ui, (on, goto, stack): &mut State| {
            if *on && toasts {
                notification_stack(ui.ctx(), LIGHT, stack, &shown);
            } else if *on {
                go_to_popover(ui.ctx(), LIGHT, goto, Noun::Page, "1", &mut |_| true);
            }
        });
        let solid = token(LIGHT, ColorToken::Topbar);
        assert!(!fills(&h).contains(&solid));
        // `kittest` turns animations off; a fade of `egui`'s own can only show with them on
        h.ctx.all_styles_mut(|style| style.animation_time = 0.2);
        h.state_mut().0 = true;
        // The first frame of a new area only measures; the second shows it, with no fade of `egui`'s own
        h.run_steps(2);
        assert!(fills(&h).contains(&solid), "{toasts}: {:?}", fills(&h));
    }
}

#[test]
fn a_notification_stays_above_an_open_dialog_and_answers() {
    // A window so small that the card lies over the dialog and its scrim
    let state = (ModalState::default(), StackState::default(), Vec::new());
    let mut h = sized(Vec2::new(420.0, 360.0), state, |ui, (modal, stack, log)| {
        let items = [item("e", NotificationLevel::Error, None, "Broken", 1)];
        log.extend(notification_stack(ui.ctx(), LIGHT, stack, &items));
        confirm_dialog(ui.ctx(), LIGHT, modal, &link_confirm("https://example.com/x"));
    });
    h.run_steps(4);
    // The dialog has the focus, yet the card takes the click
    assert!(rect_of(&h, "link-modal-scrim").contains_rect(rect_of(&h, "toast-card")));
    let at = rect_of(&h, "toast-close").center();
    click_at(&mut h, at);
    assert!(h.state().2.contains(&NotificationEvent::Dismiss("e".to_owned())), "{:?}", h.state().2);
}
