//! Every widget of `vd-ui-kit` in each state: `cargo run -p vd-ui-kit --example kit-gallery -- [light|dark] [page]`,
//! where `page` is `controls` (default), `menus`, `toasts`, `goto`, `link` or `large`. A tool for looking at the
//! widgets; nothing of it is in the application.

use eframe::egui::{self, Frame, Margin, ViewportBuilder};
use vd_contracts::{AppTheme, DocumentKind, PageLayoutMode, PaperTheme, ViewSettings};
use vd_kernel::i18n::t;
use vd_ui_kit::fonts;
use vd_ui_kit::icons::IconName;
use vd_ui_kit::theme::{ColorToken, SPACE_3, SPACE_5};
use vd_ui_kit::widgets::*;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::more_items::{MoreContext, build_more_items};
use vd_viewer_model::notifications::{NotificationInput, NotificationItem, NotificationLevel, push_notification};

/// What the pages keep between frames.
#[derive(Default)]
struct Gallery {
    page: String,
    pager: PageInputState,
    rejected: PageInputState,
    search: SearchFieldState,
    goto: GoToState,
    stack: StackState,
    modal: ModalState,
}

/// Four cards, one of each level, with the optional parts spread over them.
fn cards() -> Vec<NotificationItem> {
    let mut items = Vec::new();
    // Level, title, message, action
    let inputs = [
        (NotificationLevel::Success, None, "Copied", None),
        (NotificationLevel::Info, Some("The viewer restarted"), "Your documents were opened again.", None),
        (
            NotificationLevel::Warning,
            Some("Careful"),
            "A very long file name: annual-report-of-the-whole-company-2026-final-version-reviewed-and-approved-by-everyone-involved.docx",
            Some("Fix"),
        ),
        (NotificationLevel::Error, Some("This file can't be opened."), "It is damaged.", Some("Try again")),
    ];
    // Pushed as the feature would push them
    for (index, (level, title, message, action)) in inputs.into_iter().enumerate() {
        let input = NotificationInput {
            level,
            message: message.to_owned(),
            title: title.map(str::to_owned),
            action_label: action.map(str::to_owned),
        };
        // The newest card goes last
        items = push_notification(&items, &input, &format!("n{index}"));
        // The error is shown twice, to draw the fold counter
        if level == NotificationLevel::Error {
            items = push_notification(&items, &input, "again");
        }
    }
    items
}

/// A named row of one or more widgets.
fn row(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    // The name in egui's own small type
    ui.horizontal(|ui| {
        ui.add_sized([SPACE_5 * 6.0, SPACE_5], egui::Label::new(name));
        add(ui);
    });
    ui.add_space(SPACE_3);
}

/// Buttons, icon buttons, badge, pager, zoom, search and progress.
fn controls(ui: &mut egui::Ui, look: Look, state: &mut Gallery) {
    // Secondary and primary, each enabled and disabled
    row(ui, "Button", |ui| {
        for (id, label, primary, disabled) in [
            ("a", "Cancel", false, false),
            ("b", "Open", true, false),
            ("c", "Cancel", false, true),
            ("d", "Open", true, true),
        ] {
            button(ui, look, id, Button { label, primary, disabled });
        }
    });
    // Plain, pressed toggle, released toggle, disabled
    row(ui, "IconButton", |ui| {
        let plain = IconButton::new(IconName::Search, "Search");
        icon_button(ui, look, "e", IconButton { shortcut: Some("Ctrl+F"), ..plain });
        icon_button(ui, look, "f", IconButton { active: Some(true), ..plain });
        icon_button(ui, look, "g", IconButton { active: Some(false), ..plain });
        icon_button(ui, look, "h", IconButton { disabled: true, ..plain });
    });
    row(ui, "ViewOnlyBadge", |ui| {
        view_only_badge(ui, look);
    });
    // The controls of the top bar
    row(ui, "PageInput", |ui| {
        page_input(ui, look, &mut state.pager, (3, 24), Noun::Page, &mut |_| true);
    });
    // Zoom and fit, closed
    row(ui, "Zoom", |ui| {
        let props = ZoomControl { zoom: 1.0, fit: FitMode::None, label: "100%", merge_fit: false };
        zoom_control(ui, look, props);
        fit_dropdown(ui, look, FitMode::Width);
    });
    row(ui, "SearchField", |ui| {
        search_field(ui, look, &mut state.search, "renewal");
        check(ui, look, "search-match-case", &t("ui.search.match-case", &[]), false);
        check(ui, look, "i", "Checked", true);
    });
    // The same widgets inside a disabled area
    row(ui, "Disabled", |ui| {
        ui.add_enabled_ui(false, |ui| {
            page_input(ui, look, &mut state.rejected, (1, 1), Noun::Slide, &mut |_| true);
            zoom_control(ui, look, ZoomControl { zoom: 1.0, fit: FitMode::Width, label: "Fit width", merge_fit: true });
            check(ui, look, "j", "Disabled", true);
        });
    });
    // The bar with an unknown and a known value
    for (name, value) in [("Progress (unknown)", None), ("Progress 70", Some(70.0))] {
        row(ui, name, |ui| {
            loading_bar(ui, look, value);
        });
    }
}

/// The More menu and the zoom choices, drawn open.
fn menus(ui: &mut egui::Ui, look: Look) {
    // The settings of a first launch
    let view = ViewSettings {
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
    };
    // A Word document has the longest menu
    let context = MoreContext {
        kind: DocumentKind::Word,
        view: &view,
        capabilities: None,
        notes_open: false,
        embedded: false,
        can_reopen_as_text: false,
    };
    let items = build_more_items(&context, &|key, _| t(key, &[]));
    // Side by side, without their triggers
    ui.horizontal_top(|ui| {
        // The overflow menu
        more_menu(ui, look, &items);
        // The merged zoom and fit choices of a tablet
        let choices = zoom_choices(1.0, FitMode::None, true);
        let rows: Vec<Choice<'_>> =
            choices.iter().map(|c| Choice { id: &c.id, label: &c.label, checked: c.checked }).collect();
        choice_menu(ui, look, &rows);
    });
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The theme is the one set on the context
        let ctx = ui.ctx().clone();
        let theme = if ctx.theme() == egui::Theme::Dark { AppTheme::Dark } else { AppTheme::Light };
        let look = Look { theme, reduced_motion: false };
        // On the canvas colour of the app
        let canvas = Frame::new().fill(ColorToken::Canvas.color32(theme)).inner_margin(Margin::same(24));
        let page = self.page.clone();
        // Dialogs and stacks cover the window, so each has its own page
        egui::CentralPanel::default().frame(canvas).show(ui, |ui| match page.as_str() {
            "menus" => menus(ui, look),
            "toasts" => {
                notification_stack(&ctx, look, &mut self.stack, &cards());
            }
            "goto" => {
                go_to_popover(&ctx, look, &mut self.goto, Noun::Cell, "A1", &mut |_| true);
            }
            "link" => {
                confirm_dialog(
                    &ctx,
                    look,
                    &mut self.modal,
                    &link_confirm(
                        "https://example.com/a/very/long/path/that/goes/on/and/on/and/on?query=value&more=values",
                    ),
                );
            }
            // The size above which the app asks first
            "large" => {
                let name = "Quarterly figures of every region with all the supporting details 2026.xlsx";
                confirm_dialog(&ctx, look, &mut self.modal, &large_file(80 * 1024 * 1024, Some(name)));
            }
            _ => controls(ui, look, self),
        });
    }
}

fn main() -> eframe::Result {
    // Theme, then page
    let mut args = std::env::args().skip(1);
    let theme = if args.next().as_deref() == Some("dark") { egui::Theme::Dark } else { egui::Theme::Light };
    let page = args.next().unwrap_or_default();
    // The window of the visual baselines
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_inner_size([1280.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "kit-gallery",
        options,
        Box::new(move |creation| {
            // The fonts the app installs
            creation.egui_ctx.set_fonts(fonts::definitions(fonts::bundled_inter()));
            creation.egui_ctx.set_theme(theme);
            Ok(Box::new(Gallery { page, ..Gallery::default() }))
        }),
    )
}
