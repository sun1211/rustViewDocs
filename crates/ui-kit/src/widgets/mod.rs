//! The controls of the app (ARCHITECTURE §21.4). A widget draws only from its arguments, takes every number and colour
//! from `style` and `theme`, and writes its `TestId`, role, name and state into its AccessKit node. What the user does
//! comes back as a return value or in `out`; a widget changes nothing itself.
//! Text that is being typed, open menus and running countdowns live in `egui`'s memory, by test id.

mod badge;
mod button;
mod cell_bar;
mod confirm;
pub(crate) mod css;
mod dialogs;
mod document_tabs;
pub(crate) mod draw;
mod field;
mod layout;
mod menu;
mod modal;
mod notification;
mod palette;
mod pill;
mod progress;
mod search_bar;
mod sheet_tabs;
mod sidebar;
mod slide_show;
mod states;
mod strips;
mod top_bar;
mod viewer_shell;
mod zoom;

use std::borrow::Cow;

pub use badge::{FileChip, render_file_chip, render_view_only_badge};
pub use button::{Button, IconButton, render_button, render_icon_button};
pub use cell_bar::{CellBar, render_cell_bar};
pub use confirm::{Confirm, ConfirmDetail, ConfirmFocus, ConfirmTone, render_confirm};
pub use dialogs::{
    DetailsEvent, DocumentDetails, PasswordEvent, render_details_dialog, render_password_dialog,
    render_shortcuts_dialog, render_warnings_dialog, warning_lines,
};
pub use document_tabs::{DocumentTab, DocumentTabs, DocumentTabsEvent, render_document_tabs};
pub use draw::follow_input;
pub use field::{
    FieldEvent, GoTo, GoToEvent, GoToNoun, Pager, PagerEvent, PagerNoun, SearchField, render_checkbox, render_go_to,
    render_page_input, render_search_field,
};
pub use menu::{
    BarItem, BarMenu, Choice, close_popover, menu_bar_is_open, popover_is_open, render_choice_menu, render_menu_bar,
    render_more_menu, render_popover,
};
pub use modal::give_focus_back;
pub use notification::{NotificationEvent, render_notifications};
pub use palette::{Palette, PaletteEvent, render_palette};
pub use progress::render_loading_bar;
pub use search_bar::{SearchBar, SearchBarEvent, render_search_bar};
pub use sheet_tabs::{SheetStats, SheetTabs, render_sheet_list, render_sheet_tabs};
pub use sidebar::{
    OutlineEvent, Sidebar, SidebarContent, SidebarTab, render_outline, render_outline_filter, render_sidebar,
    render_sidebar_tabs, render_sidebar_text, sidebar_width,
};
pub use slide_show::{
    ShowBar, SlideGrid, SlideShowEvent, render_media_button, render_show_bar, render_show_frame, render_show_stage,
    render_slide_grid,
};
pub use states::{
    EmptyState, EmptyStateEvent, ErrorStateEvent, FILTERED_RECENT_LIMIT, HOME_RECENT_LIMIT, render_drop_veil,
    render_empty_state, render_engine_stopped, render_error_state, render_skeleton,
};
pub use strips::{
    Banner, BannerEvent, NotesPanel, StatusBar, render_banner, render_notes, render_page_indicator, render_status_bar,
};
pub use top_bar::{TopBar, TopBarEvent, render_home_bar, render_top_bar};
pub use viewer_shell::{
    BodyShown, render_above_notes, render_above_sheet_tabs, render_go_to_over, render_page_indicator_over,
    render_viewer_body, render_viewer_shell,
};
pub use zoom::{ZOOM_PRESETS, Zoom, ZoomEvent, fit_choices, render_fit_dropdown, render_zoom, zoom_choices};

use vd_kernel::i18n::{Param, t};
use vd_viewer_model::Arg;

use crate::style::app::{VD_TEXT_SELECTION, WHEEL_ZOOM_SPEED};
use crate::theme::AppTheme;

/// How every widget looks at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub theme: AppTheme,
    /// Transitions and the shake show their end state at once.
    pub reduced_motion: bool,
}

/// Takes away what `egui` has and the design does not: the shade at the end of a list, its own blue for selected text, and
/// a zoom of the whole window. Called once for a window, before its first frame.
pub fn prepare_context(ctx: &eframe::egui::Context) {
    // One colour in both themes, as on a page
    let look = Look { theme: AppTheme::Light, reduced_motion: false };
    let selection = css::Css::new(&[&VD_TEXT_SELECTION]).fill(look);
    ctx.all_styles_mut(|style| {
        style.spacing.scroll.fade.strength = 0.0;
        style.visuals.selection.bg_fill = selection;
    });
    ctx.options_mut(|options| {
        // The app has its own zoom; `egui` would enlarge the buttons as well
        options.zoom_with_keyboard = false;
        options.input_options.scroll_zoom_speed = WHEEL_ZOOM_SPEED;
    });
}

/// `egui` fades scroll bars, dialogs and tooltips by itself. Called with the look of each frame.
pub fn follow_motion(ctx: &eframe::egui::Context, look: Look) {
    let usual = eframe::egui::Style::default().animation_time;
    let time = if look.reduced_motion { 0.0 } else { usual };
    // Writing a style is work, so only a change is written
    if ctx.global_style().animation_time.to_bits() != time.to_bits() {
        ctx.all_styles_mut(|style| style.animation_time = time);
    }
}

/// The messages of the app for the helpers of `vd-viewer-model`, which know no catalog.
pub fn translate(key: &str, args: &[(&str, Arg<'_>)]) -> String {
    // The same values in the form the catalog takes
    let params = args.iter().map(|(name, arg)| match arg {
        Arg::Int(number) => (*name, Param::Int(*number)),
        Arg::Text(text) => (*name, Param::Text(text)),
    });
    t(key, &params.collect::<Vec<_>>())
}

/// The `$SRC` `data-testid` value of a widget; E2E scripts find it by this.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TestId(Cow<'static, str>);

impl TestId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&'static str> for TestId {
    fn from(id: &'static str) -> Self {
        Self(Cow::Borrowed(id))
    }
}

impl From<String> for TestId {
    fn from(id: String) -> Self {
        Self(Cow::Owned(id))
    }
}
