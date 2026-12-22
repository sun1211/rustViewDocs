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
    // Copy, open and the tab commands belong to the shell
    let current = i64::from(state.current);
    // Search and navigation first, then zoom
    match command {
        Command::Search => Some(PagedAction::OpenSearch),
        Command::SearchNext => Some(PagedAction::SearchNext),
        Command::SearchPrevious => Some(PagedAction::SearchPrevious),
        Command::Goto => Some(PagedAction::OpenGoto),
        Command::NextPage => Some(PagedAction::GoTo(current + 1)),
        Command::PreviousPage => Some(PagedAction::GoTo(current - 1)),
        Command::FirstPage => Some(PagedAction::GoTo(0)),
        Command::LastPage => Some(PagedAction::GoTo(i64::from(state.count) - 1)),
        Command::ZoomIn => Some(PagedAction::ZoomIn),
        Command::ZoomOut => Some(PagedAction::ZoomOut),
        Command::ZoomActual => Some(PagedAction::SetZoom(1.0)),
        Command::FitWidth => Some(PagedAction::SetFit(FitMode::Width)),
        Command::FitPage => Some(PagedAction::SetFit(FitMode::Page)),
        Command::ToggleSidebar => Some(PagedAction::ToggleSidebar),
        Command::Fullscreen => state.can_fullscreen.then_some(PagedAction::Fullscreen),
        // Escape closes the innermost thing first: go-to, then search
        Command::Escape if state.goto_open => Some(PagedAction::CloseGoto),
        Command::Escape if state.search_open => Some(PagedAction::CloseSearch),
        _ => None,
    }
}
