//! The keys a focused part handles itself, as one table by scope (`$SRC` `viewers/{slideshow-screen,sheet-viewer}.tsx`,
//! `components/{command-palette,bars,page-input,document-tabs,sidebar}.tsx`, `dom-hooks.ts` `useDismiss`).

use crate::keys::{KeyPress, Shift};
use vd_grid_view::selection::MoveKey;

/// Who has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// A running slide show.
    Show,
    /// The focused sheet grid.
    SheetGrid,
    /// The command palette's field.
    Palette,
    /// The find bar's field.
    FindBar,
    /// The "Go to" popover's field.
    GoTo,
    /// The page box.
    PageBox,
    /// The tab strip.
    TabStrip,
    /// The outline filter while it holds text; empty, Escape goes on to the viewer.
    OutlineFilter,
    /// A row of the sheet list.
    SheetRow,
    /// An open popover or menu.
    Popover,
}

/// What the key asks of that part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeCommand {
    ShowNext,
    ShowPrevious,
    ShowFirst,
    ShowLast,
    ShowExit,
    MoveCell(MoveKey),
    /// Shift: the free end of the selection moves.
    ExtendCell(MoveKey),
    PaletteDown,
    PaletteUp,
    PaletteRun,
    PaletteClose,
    FindNext,
    FindPrevious,
    FindClose,
    GoToSubmit,
    GoToClose,
    PageSubmit,
    TabNext,
    TabPrevious,
    TabFirst,
    TabLast,
    ClearFilter,
    OpenSheet,
    Dismiss,
}

/// One chord of a scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeBinding {
    pub scope: Scope,
    /// As the event names it; with `primary`, in lower case.
    pub key: &'static str,
    /// Needs Ctrl or Cmd; a binding without it ignores them.
    pub primary: bool,
    pub shift: Shift,
    pub command: ScopeCommand,
}

/// A key that ignores the modifiers.
const fn any(scope: Scope, key: &'static str, command: ScopeCommand) -> ScopeBinding {
    ScopeBinding { scope, key, primary: false, shift: Shift::Any, command }
}

/// A key whose meaning depends on Shift.
const fn shifted(scope: Scope, key: &'static str, shift: Shift, command: ScopeCommand) -> ScopeBinding {
    ScopeBinding { scope, key, primary: false, shift, command }
}

/// The two bindings of a grid key: move, or with Shift extend.
const fn grid(key: &'static str, to: MoveKey) -> [ScopeBinding; 2] {
    // Shift picks between the two
    [
        shifted(Scope::SheetGrid, key, Shift::Up, ScopeCommand::MoveCell(to)),
        shifted(Scope::SheetGrid, key, Shift::Down, ScopeCommand::ExtendCell(to)),
    ]
}

/// The keys of the sheet grid.
pub const GRID_KEYS: [[ScopeBinding; 2]; 8] = [
    grid("ArrowUp", MoveKey::ArrowUp),
    grid("ArrowDown", MoveKey::ArrowDown),
    grid("ArrowLeft", MoveKey::ArrowLeft),
    grid("ArrowRight", MoveKey::ArrowRight),
    grid("PageUp", MoveKey::PageUp),
    grid("PageDown", MoveKey::PageDown),
    grid("Home", MoveKey::Home),
    grid("End", MoveKey::End),
];

/// The keys of the other scopes.
pub const PART_KEYS: &[ScopeBinding] = &[
    any(Scope::Show, "ArrowRight", ScopeCommand::ShowNext),
    any(Scope::Show, "ArrowDown", ScopeCommand::ShowNext),
    any(Scope::Show, "PageDown", ScopeCommand::ShowNext),
    any(Scope::Show, " ", ScopeCommand::ShowNext),
    any(Scope::Show, "Enter", ScopeCommand::ShowNext),
    any(Scope::Show, "ArrowLeft", ScopeCommand::ShowPrevious),
    any(Scope::Show, "ArrowUp", ScopeCommand::ShowPrevious),
    any(Scope::Show, "PageUp", ScopeCommand::ShowPrevious),
    any(Scope::Show, "Backspace", ScopeCommand::ShowPrevious),
    any(Scope::Show, "Home", ScopeCommand::ShowFirst),
    any(Scope::Show, "End", ScopeCommand::ShowLast),
    any(Scope::Show, "Escape", ScopeCommand::ShowExit),
    any(Scope::Palette, "ArrowDown", ScopeCommand::PaletteDown),
    any(Scope::Palette, "ArrowUp", ScopeCommand::PaletteUp),
    any(Scope::Palette, "Enter", ScopeCommand::PaletteRun),
    any(Scope::Palette, "Escape", ScopeCommand::PaletteClose),
    // Ctrl/Cmd+K closes what it opened
    ScopeBinding {
        scope: Scope::Palette,
        key: "k",
        primary: true,
        shift: Shift::Any,
        command: ScopeCommand::PaletteClose,
    },
    shifted(Scope::FindBar, "Enter", Shift::Up, ScopeCommand::FindNext),
    shifted(Scope::FindBar, "Enter", Shift::Down, ScopeCommand::FindPrevious),
    any(Scope::FindBar, "Escape", ScopeCommand::FindClose),
    any(Scope::GoTo, "Enter", ScopeCommand::GoToSubmit),
    any(Scope::GoTo, "Escape", ScopeCommand::GoToClose),
    any(Scope::PageBox, "Enter", ScopeCommand::PageSubmit),
    any(Scope::TabStrip, "ArrowRight", ScopeCommand::TabNext),
    any(Scope::TabStrip, "ArrowLeft", ScopeCommand::TabPrevious),
    any(Scope::TabStrip, "Home", ScopeCommand::TabFirst),
    any(Scope::TabStrip, "End", ScopeCommand::TabLast),
    any(Scope::OutlineFilter, "Escape", ScopeCommand::ClearFilter),
    any(Scope::SheetRow, "Enter", ScopeCommand::OpenSheet),
    any(Scope::Popover, "Escape", ScopeCommand::Dismiss),
];

/// Every binding of every scope.
pub fn scope_bindings() -> impl Iterator<Item = &'static ScopeBinding> {
    GRID_KEYS.iter().flatten().chain(PART_KEYS)
}

/// The command of a key in a scope; `None` when the part does not handle it.
#[must_use]
pub fn command_in_scope(scope: Scope, press: &KeyPress<'_>) -> Option<ScopeCommand> {
    let primary = press.ctrl || press.meta;
    // A Ctrl/Cmd binding compares without case; the others take the key as named
    let is_key = |b: &ScopeBinding| {
        if b.primary { primary && press.key.to_lowercase() == b.key } else { press.key == b.key }
    };
    scope_bindings().find(|b| b.scope == scope && is_key(b) && b.shift.matches(press.shift)).map(|b| b.command)
}
