//! Every widget of `ui-kit` in each state, light and dark side by side. For looking at, never part of a release.
//! Run: `cargo run -p vd-ui-kit --example kit-gallery` (`-- link` or `-- large` starts with that dialog open).
//! `-- --sheet <folder>` opens no window and writes a picture of every component of the design instead; that is what
//! `cargo xtask design` calls.

mod parts;
mod sheet;

use eframe::egui::{Context, Frame, Id, Rect, ScrollArea, Ui, vec2};
use vd_contracts::DocumentKind;
use vd_ui_kit::icons::IconName;
use vd_ui_kit::theme::{AppTheme, ColorToken};
use vd_ui_kit::widgets::{
    Button, Confirm, FileChip, GoTo, GoToNoun, IconButton, Look, NotificationEvent, Pager, PagerEvent, PagerNoun,
    SearchField, TestId, Zoom, give_focus_back, render_button, render_checkbox, render_choice_menu, render_confirm,
    render_file_chip, render_fit_dropdown, render_go_to, render_icon_button, render_loading_bar, render_more_menu,
    render_notifications, render_page_input, render_popover, render_search_field, render_view_only_badge, render_zoom,
    zoom_choices,
};
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreAction, MoreItem};
use vd_viewer_model::notifications::{NotificationItem, NotificationLevel, get_notification_duration};

/// What the gallery remembers between frames.
struct Gallery {
    page: u32,
    match_case: bool,
    dark_overlays: bool,
    notifications: Vec<NotificationItem>,
    confirm: Option<Confirm>,
    /// A component that lies over the window, by name; Escape puts it away
    over: Option<&'static str>,
}

impl Gallery {
    fn new(dialog: Option<&str>) -> Self {
        // The dialog covers the window, so it only opens when asked for
        let confirm = dialog.map(|dialog| match dialog {
            "large" => large_file(),
            _ => link(),
        });
        Self { page: 3, match_case: true, dark_overlays: false, notifications: notifications(), confirm, over: None }
    }
}

fn link() -> Confirm {
    Confirm::link("https://example.com/a/rather/long/address?with=parameters".into())
}

fn large_file() -> Confirm {
    Confirm::large_file(80 * 1024 * 1024, "Big.xlsx")
}

/// One card per level; between them they have every optional part.
fn notifications() -> Vec<NotificationItem> {
    // The level decides how long a card stays
    let card = |id: &str, level, title: Option<&str>, message: &str, action: Option<&str>, count| NotificationItem {
        id: id.into(),
        level,
        title: title.map(Into::into),
        message: message.into(),
        action_label: action.map(Into::into),
        count,
        duration_ms: get_notification_duration(level, action.is_some()),
        stamp: 0,
    };
    // The most that are ever shown at once
    vec![
        card("copied", NotificationLevel::Success, None, "Copied", None, 1),
        card("restarted", NotificationLevel::Info, None, "The viewer was restarted", None, 1),
        // This one has a title, an action and a count
        card("changed", NotificationLevel::Warning, Some("The file has changed"), "Reload it?", Some("Reload"), 3),
        card("failed", NotificationLevel::Error, None, "The page could not be drawn", Some("Try again"), 1),
    ]
}

/// One state of a widget, ready to be drawn.
type Part<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A row of parts of the same kind. The states share test ids, so each one gets a scope.
fn row(ui: &mut Ui, title: &str, parts: Vec<Part<'_>>) {
    ui.label(title);
    ui.horizontal(|ui| {
        for (index, part) in parts.into_iter().enumerate() {
            // Equal test ids in one parent would clash
            ui.push_id((title, index), part);
        }
    });
    // Air before the next heading
    ui.add_space(12.0);
}

/// Buttons in each state; hover, press and focus come from the mouse and the Tab key.
fn buttons(ui: &mut Ui, look: Look) {
    let button = |label: &str, primary, enabled| Button {
        test_id: TestId::from(format!("gallery-{label}")),
        label: label.to_owned(),
        primary,
        enabled,
    };
    // Secondary and primary, each also disabled
    let plain = [
        button("Plain", false, true),
        button("Primary", true, true),
        button("Disabled", false, false),
        button("Primary disabled", true, false),
    ];
    row(
        ui,
        "Button",
        vec![Box::new(|ui: &mut Ui| plain.iter().for_each(|button| drop(render_button(ui, look, button))))],
    );
    // Plain, on, off, disabled, with a menu that is open
    // The label is the tooltip as well
    let icon = |icon, label: &str| IconButton::new(format!("gallery-{label}"), icon, label.to_owned());
    let icons = [
        icon(IconName::Search, "Search").shortcut("Ctrl+F"),
        IconButton { active: Some(true), ..icon(IconName::Info, "On") },
        IconButton { active: Some(false), ..icon(IconName::Info, "Off") },
        IconButton { enabled: false, ..icon(IconName::Close, "Unavailable") },
        IconButton { expanded: Some(true), ..icon(IconName::Down, "Menu") },
    ];
    // Both rows are only looked at, so the clicks are dropped
    let draw = |ui: &mut Ui| icons.iter().for_each(|button| drop(render_icon_button(ui, look, button)));
    row(ui, "Icon button", vec![Box::new(draw)]);
}

/// Pager, search field, tick boxes, Go to.
fn fields(ui: &mut Ui, look: Look, gallery: &mut Gallery) {
    let mut paged = Vec::new();
    let accepts = |text: &str| text.parse::<u32>().is_ok_and(|page| (1..=12).contains(&page));
    let pager = Pager { noun: PagerNoun::Page, value: gallery.page, total: 12, accepts: &accepts };
    row(ui, "Page input (99 shakes)", vec![Box::new(|ui: &mut Ui| render_page_input(ui, look, &pager, &mut paged))]);
    // The gallery is the caller here, so it moves the page
    for event in paged {
        gallery.page = match event {
            PagerEvent::Previous => (gallery.page - 1).max(1),
            PagerEvent::Next => (gallery.page + 1).min(12),
            PagerEvent::Submit(text) => text.parse().unwrap_or(gallery.page),
        };
    }
    // Filled and empty; the caller keeps the query, so typing changes nothing here
    let filled = SearchField { query: "budget", width: 220.0 };
    let empty = SearchField { query: "", width: 220.0 };
    let field =
        |search: SearchField<'static>| move |ui: &mut Ui| render_search_field(ui, look, &search, &mut Vec::new());
    row(ui, "Search field", vec![Box::new(field(filled)), Box::new(field(empty))]);
    let mut toggled = None;
    // One box follows the clicks, the other shows the opposite
    let checked = gallery.match_case;
    let tick = |ui: &mut Ui| toggled = render_checkbox(ui, look, &TestId::from("gallery-case"), "Match case", checked);
    let other = |ui: &mut Ui| {
        render_checkbox(ui, look, &TestId::from("gallery-case"), "Match case", !checked);
    };
    row(ui, "Tick box", vec![Box::new(tick), Box::new(other)]);
    gallery.match_case = toggled.unwrap_or(checked);
    // Drawn in place; in the app it stands in a popover
    let go_to = GoTo { noun: GoToNoun::Cell, initial: "A1", accepts: &|text: &str| text == "B7" };
    row(ui, "Go to (B7 is valid)", vec![Box::new(|ui: &mut Ui| drop(render_go_to(ui, look, &go_to)))]);
}

/// The menus as panels, and the controls that open them.
fn menus(ui: &mut Ui, look: Look) {
    let item = |id, icon, label: &str, value: Option<&str>, shortcut| MoreItem {
        id,
        icon,
        label: label.into(),
        value: value.map(Into::into),
        shortcut,
        action: MoreAction::Properties,
    };
    // With a value, with a shortcut, with neither
    let items = [
        item("theme", "theme", "Theme", Some("Light"), None),
        item("shortcuts", "info", "Keyboard shortcuts", None, Some("F1")),
        item("properties", "file", "Properties", None, None),
    ];
    // Tablet widths have the fit choices in the zoom menu
    let zoom = Zoom { zoom: 1.0, fit: FitMode::None, label: "100%".into(), merge_fit: true };
    let bar = |ui: &mut Ui| {
        render_zoom(ui, look, &zoom, &mut Vec::new());
        render_fit_dropdown(ui, look, FitMode::Width, &mut Vec::new());
        // The overflow menu behind its button
        let more = IconButton::new("gallery-more", IconName::Down, "More".into());
        let trigger = render_icon_button(ui, look, &more);
        render_popover(&trigger, &more.test_id, false, |ui| render_more_menu(ui, look, &items, &mut Vec::new()));
    };
    row(ui, "Zoom, fit, more", vec![Box::new(bar)]);
    // The same panels without a trigger, so they are always seen
    let overflow = |ui: &mut Ui| render_more_menu(ui, look, &items, &mut Vec::new());
    let choices = |ui: &mut Ui| {
        render_choice_menu(ui, look, &TestId::from("gallery-zoom"), &zoom_choices(&zoom));
    };
    row(ui, "Menus", vec![Box::new(overflow), Box::new(choices)]);
}

/// File chip, badge and progress.
fn states(ui: &mut Ui, look: Look) {
    let chip = |name: &str, kind, compact| FileChip { kind, name: name.into(), compact };
    // One that fits, one that is cut, one without the badge
    let chips = [
        (chip("Budget.xlsx", DocumentKind::Sheet, false), 260.0),
        (chip("A very long name of a quarterly report.docx", DocumentKind::Word, false), 260.0),
        (chip("Deck.pptx", DocumentKind::Slides, true), 160.0),
    ];
    // Side by side, each at most as wide as it may be
    let parts = chips.iter().map(|(chip, width)| -> Box<dyn FnOnce(&mut Ui)> {
        Box::new(|ui| drop(render_file_chip(ui, look, chip, *width)))
    });
    row(ui, "File chip", parts.collect());
    row(ui, "Badge", vec![Box::new(|ui: &mut Ui| drop(render_view_only_badge(ui, look)))]);
    // Unknown, empty, part, full
    ui.label("Progress");
    for (index, value) in [None, Some(0.0), Some(3.0), Some(60.0), Some(100.0)].into_iter().enumerate() {
        ui.push_id(("progress", index), |ui| render_loading_bar(ui, look, value));
        ui.add_space(6.0);
    }
}

/// Everything that stands in the page, in one theme.
fn column(ui: &mut Ui, theme: AppTheme, gallery: &mut Gallery) {
    let look = Look { theme, reduced_motion: false };
    // The surface the widgets stand on in the app
    let frame = Frame::NONE.fill(ColorToken::Topbar.color32(theme)).inner_margin(16.0);
    ui.push_id(theme == AppTheme::Dark, |ui| {
        frame.show(ui, |ui| {
            // Plain labels of `egui` name the rows, in the text colour of the theme
            ui.visuals_mut().override_text_color = Some(ColorToken::Text.color32(theme));
            buttons(ui, look);
            fields(ui, look, gallery);
            states(ui, look);
            menus(ui, look);
            chrome(ui, look);
        });
    });
}

/// Cards and dialogs lie over the window, so they show one theme at a time.
fn overlays(ctx: &Context, within: Rect, gallery: &mut Gallery) {
    let theme = if gallery.dark_overlays { AppTheme::Dark } else { AppTheme::Light };
    let look = Look { theme, reduced_motion: false };
    let mut events = Vec::new();
    render_notifications(ctx, look, within, &gallery.notifications, &mut events);
    // Both answers take the card away; the time is counted by a feature that the gallery does not have
    for event in events {
        if let NotificationEvent::Dismiss(id) | NotificationEvent::Action(id) = event {
            gallery.notifications.retain(|item| item.id != id);
        }
    }
    // One dialog at a time, until it is answered
    let answered = gallery.confirm.as_ref().is_some_and(|confirm| render_confirm(ctx, look, confirm).is_some());
    if answered {
        gallery.confirm = None;
    }
    // The panels of the design; what they answer is not kept, so Escape is the way out
    if ctx.input(|input| input.key_pressed(eframe::egui::Key::Escape)) {
        gallery.over = None;
    }
    give_focus_back(ctx);
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // What opens the overlays
        ui.painter().rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.dark_overlays, "Dark cards and dialogs");
            if ui.button("Cards again").clicked() {
                self.notifications = notifications();
            }
            if ui.button("Link dialog").clicked() {
                self.confirm = Some(link());
            }
            if ui.button("Large file dialog").clicked() {
                self.confirm = Some(large_file());
            }
            for part in parts::design_parts().iter().filter(|part| part.over_window) {
                if ui.button(part.name).clicked() {
                    self.over = Some(part.name);
                }
            }
        });
        // Light at the left, dark at the right
        ScrollArea::both().id_salt(Id::unique("gallery")).show(ui, |ui| {
            ui.columns(2, |columns| {
                column(&mut columns[0], AppTheme::Light, self);
                column(&mut columns[1], AppTheme::Dark, self);
            });
        });
        // Last, so they lie on top
        let ctx = ui.ctx().clone();
        overlays(&ctx, ctx.content_rect(), self);
        let theme = if self.dark_overlays { AppTheme::Dark } else { AppTheme::Light };
        // One panel at a time
        if let Some(part) = parts::design_parts().iter().find(|part| self.over == Some(part.name)) {
            (part.draw)(ui, Look { theme, reduced_motion: false });
        }
    }
}

/// The components of the design that lie in the page.
fn chrome(ui: &mut Ui, look: Look) {
    for part in parts::design_parts().iter().filter(|part| !part.over_window) {
        ui.label(part.name);
        // Each in a room of the size it is made for
        // The components share test ids
        ui.push_id(part.name, |ui| {
            ui.allocate_ui(part.size, |ui| {
                ui.set_max_size(part.size);
                (part.draw)(ui, look);
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dialog = args.next();
    // Pictures instead of a window
    if dialog.as_deref() == Some("--sheet") {
        let folder = args.next().ok_or("--sheet needs a folder")?;
        return Ok(sheet::write(std::path::Path::new(&folder))?);
    }
    let viewport = eframe::egui::ViewportBuilder::default().with_inner_size(vec2(1500.0, 980.0));
    // Any backend will do
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    // The bundled faces, as on a computer without Inter
    let create = move |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, _> {
        cc.egui_ctx.set_fonts(vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter()));
        vd_ui_kit::widgets::prepare_context(&cc.egui_ctx);
        Ok(Box::new(Gallery::new(dialog.as_deref())))
    };
    Ok(eframe::run_native("ViewDocs kit gallery", options, Box::new(create))?)
}
