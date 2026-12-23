//! The widgets (ARCHITECTURE §21.4): controls and feedback. Each draws from its arguments and from state the caller
//! keeps, reads no clock (time is `egui`'s input time) and writes its `TestId`, role, name and state into its
//! AccessKit node. Colours and sizes come from `theme` and `style`.

mod badge;
mod button;
mod confirm;
mod goto;
mod icon_button;
mod menu;
mod notifications;
mod page_input;
mod paint;
mod popover;
mod progress;
mod search_field;
mod zoom_controls;

use std::borrow::Cow;

pub use badge::view_only_badge;
pub use button::{Button, button};
pub use confirm::{Confirm, ConfirmFocus, ConfirmTone, Detail, ModalState, confirm_dialog, large_file, link_confirm};
pub use goto::{GoToState, go_to_popover};
pub use icon_button::{IconButton, icon_button, tooltip};
pub use menu::{Choice, choice_menu, more_menu};
pub use notifications::{NotificationEvent, StackState, Toast, ToastClick, notification_stack, toast};
pub use page_input::{Noun, PageInputState, PagerStep, page_input, shake_offset};
pub use popover::popover;
pub use progress::{loading_bar, progress_percent};
pub use search_field::{SearchEvent, SearchFieldState, check, search_field};
pub use zoom_controls::{ZoomChoice, ZoomControl, ZoomEvent, fit_choices, fit_dropdown, zoom_choices, zoom_control};

use crate::theme::AppTheme;

/// What every widget needs to know about the window it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub theme: AppTheme,
    /// The system asks for less motion: animations show their end state.
    pub reduced_motion: bool,
}

/// The `$SRC` `data-testid` of a widget; it is the `author_id` of its AccessKit node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestId(Cow<'static, str>);

impl TestId {
    pub fn as_str(&self) -> &str {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

impl From<&'static str> for TestId {
    fn from(id: &'static str) -> Self {
        // Interface only: the body comes with the implementation
        todo!()
    }
}

impl From<String> for TestId {
    fn from(id: String) -> Self {
        // Interface only: the body comes with the implementation
        todo!()
    }
}
