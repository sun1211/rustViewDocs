//! What a command asks of a paged screen (`$SRC` `logic/screen-commands.ts`); the screen carries it out.

use crate::fit::FitMode;
use crate::keys::Command;

/// What the screen shows now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PagedState {
    pub count: u32,
    pub current: u32,
    pub search_open: bool,
    pub goto_open: bool,
    pub can_fullscreen: bool,
}

/// One thing for the screen to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PagedAction {
    OpenSearch,
    CloseSearch,
    SearchNext,
    SearchPrevious,
    OpenGoto,
    CloseGoto,
    /// May be one past an end; the pager clamps.
    GoTo(i64),
    ZoomIn,
    ZoomOut,
    SetZoom(f64),
    SetFit(FitMode),
    ToggleSidebar,
    Fullscreen,
}

/// The action of a command; `None` for a command the screen ignores.
#[must_use]
pub fn paged_action(command: Command, state: &PagedState) -> Option<PagedAction> {
    todo!()
}
