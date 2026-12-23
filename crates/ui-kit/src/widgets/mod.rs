//! The controls of the app (ARCHITECTURE §21.4). A widget draws only from its arguments, takes every number and colour
//! from `style` and `theme`, and writes its `TestId`, role, name and state into its AccessKit node. What the user does
//! comes back as a return value or in `out`; a widget changes nothing itself.
//! Text that is being typed, open menus and running countdowns live in `egui`'s memory, by test id.

mod badge;
mod button;
mod confirm;
pub(crate) mod css;
pub(crate) mod draw;
mod field;
mod menu;
mod notification;
mod progress;
mod zoom;

use std::borrow::Cow;

pub use badge::{FileChip, render_file_chip, render_view_only_badge};
pub use button::{Button, IconButton, render_button, render_icon_button};
pub use confirm::{Confirm, ConfirmDetail, ConfirmFocus, ConfirmTone, give_focus_back, render_confirm};
pub use field::{
    FieldEvent, GoTo, GoToEvent, GoToNoun, Pager, PagerEvent, PagerNoun, SearchField, render_checkbox, render_go_to,
    render_page_input, render_search_field,
};
pub use menu::{Choice, close_popover, popover_is_open, render_choice_menu, render_more_menu, render_popover};
pub use notification::{NotificationEvent, render_notifications};
pub use progress::render_loading_bar;
pub use zoom::{ZOOM_PRESETS, Zoom, ZoomEvent, fit_choices, render_fit_dropdown, render_zoom, zoom_choices};

use crate::theme::AppTheme;

/// How every widget looks at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub theme: AppTheme,
    /// Transitions and the shake show their end state at once.
    pub reduced_motion: bool,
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
