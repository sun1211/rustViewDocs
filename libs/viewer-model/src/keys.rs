//! Keyboard shortcuts of the viewer (`$SRC` `logic/keys.ts`): a key press and the screen state → a command.
//! The bindings are a table. Ctrl and Cmd are alike on every platform, as in `$SRC`.

use vd_contracts::DocumentKind;

macro_rules! commands {
    ($($variant:ident => $id:literal),+ $(,)?) => {
        /// What a key press can ask for.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Command { $($variant),+ }

        impl Command {
            /// The `$SRC` id.
            #[must_use]
            pub fn id(self) -> &'static str {
                match self { $(Self::$variant => $id),+ }
            }
        }
    };
}

commands!(
    Open => "open", CloseTab => "close-tab", NextTab => "next-tab", PreviousTab => "previous-tab",
    Palette => "palette", SearchAll => "search-all", Search => "search", SearchNext => "search-next",
    SearchPrevious => "search-previous", Goto => "goto", NextPage => "next-page",
    PreviousPage => "previous-page", FirstPage => "first-page", LastPage => "last-page", ZoomIn => "zoom-in",
    ZoomOut => "zoom-out", ZoomActual => "zoom-actual", FitWidth => "fit-width", FitPage => "fit-page",
    ToggleSidebar => "toggle-sidebar", Fullscreen => "fullscreen", Present => "present",
    ToggleNotes => "toggle-notes", ToggleGrid => "toggle-grid", Escape => "escape", Copy => "copy",
);

/// The parts of a keyboard event the mapping needs; `key` is the DOM key name ("PageDown", "f").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyPress<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub alt: bool,
}

/// What is on screen, because a key means different things in different places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyContext {
    pub kind: Option<DocumentKind>,
    pub search_open: bool,
    /// A text field has focus: plain keys go to it.
    pub typing: bool,
    /// Text is selected inside the focused field.
    pub field_selection: bool,
    /// A dialog is open: only Escape is handled.
    pub modal: bool,
}

/// The Shift state a binding asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Any,
    Up,
    Down,
}

impl Shift {
    #[must_use]
    pub fn matches(self, pressed: bool) -> bool {
        // `Any` ignores the key's state
        match self {
            Self::Any => true,
            Self::Up => !pressed,
            Self::Down => pressed,
        }
    }
}

/// Where a binding applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Only {
    Always,
    /// PowerPoint documents only.
    Slides,
    /// While the find bar is open.
    SearchOpen,
}

/// One chord of the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// Ctrl or Cmd (without Alt).
    pub primary: bool,
    /// With `primary` in lower case; without it exactly as the event names it.
    pub key: &'static str,
    pub shift: Shift,
    pub only: Only,
    pub command: Command,
}

/// A Ctrl/Cmd chord.
const fn chord(key: &'static str, shift: Shift, command: Command) -> Binding {
    Binding { primary: true, key, shift, only: Only::Always, command }
}

/// A key without Ctrl/Cmd.
const fn plain(key: &'static str, only: Only, command: Command) -> Binding {
    Binding { primary: false, key, shift: Shift::Any, only, command }
}

/// Every shortcut of the viewer.
pub const VIEWER_KEYS: &[Binding] = &[
    chord("o", Shift::Any, Command::Open),
    // Ctrl+T ("new tab") opens the file picker: a new tab is always a new file
    chord("t", Shift::Any, Command::Open),
    chord("w", Shift::Any, Command::CloseTab),
    chord("tab", Shift::Up, Command::NextTab),
    chord("tab", Shift::Down, Command::PreviousTab),
    chord("pagedown", Shift::Any, Command::NextTab),
    chord("pageup", Shift::Any, Command::PreviousTab),
    // Shift+F searches every open document, plain F this one
    chord("f", Shift::Up, Command::Search),
    chord("f", Shift::Down, Command::SearchAll),
    chord("k", Shift::Any, Command::Palette),
    chord("g", Shift::Any, Command::Goto),
    chord("c", Shift::Any, Command::Copy),
    chord("=", Shift::Any, Command::ZoomIn),
    chord("+", Shift::Any, Command::ZoomIn),
    chord("-", Shift::Any, Command::ZoomOut),
    chord("_", Shift::Any, Command::ZoomOut),
    chord("0", Shift::Any, Command::ZoomActual),
    chord("1", Shift::Any, Command::FitWidth),
    chord("2", Shift::Any, Command::FitPage),
    chord("enter", Shift::Up, Command::SearchNext),
    chord("enter", Shift::Down, Command::SearchPrevious),
    plain("F4", Only::Always, Command::ToggleSidebar),
    plain("F5", Only::Slides, Command::Present),
    plain("F11", Only::Always, Command::Fullscreen),
    plain("Escape", Only::Always, Command::Escape),
    plain("PageDown", Only::Always, Command::NextPage),
    plain("PageUp", Only::Always, Command::PreviousPage),
    plain("Home", Only::Always, Command::FirstPage),
    plain("End", Only::Always, Command::LastPage),
    // Arrows page through slides; in Word and Excel they scroll
    plain("ArrowRight", Only::Slides, Command::NextPage),
    plain("ArrowDown", Only::Slides, Command::NextPage),
    plain("ArrowLeft", Only::Slides, Command::PreviousPage),
    plain("ArrowUp", Only::Slides, Command::PreviousPage),
    Binding { primary: false, key: "Enter", shift: Shift::Up, only: Only::SearchOpen, command: Command::SearchNext },
    Binding {
        primary: false,
        key: "Enter",
        shift: Shift::Down,
        only: Only::SearchOpen,
        command: Command::SearchPrevious,
    },
    plain("n", Only::Slides, Command::ToggleNotes),
    plain("N", Only::Slides, Command::ToggleNotes),
    plain("g", Only::Slides, Command::ToggleGrid),
    plain("G", Only::Slides, Command::ToggleGrid),
    plain("0", Only::Always, Command::ZoomActual),
    plain("1", Only::Always, Command::FitWidth),
    plain("2", Only::Always, Command::FitPage),
];

/// The binding of a chord in this context.
fn lookup(primary: bool, key: &str, shift: bool, context: &KeyContext) -> Option<Command> {
    // Which conditions hold now
    // The first binding that fits; the table has no two that do
    let applies = |only: Only| match only {
        Only::Always => true,
        Only::Slides => context.kind == Some(DocumentKind::Slides),
        Only::SearchOpen => context.search_open,
    };
    let found =
        VIEWER_KEYS.iter().find(|b| b.primary == primary && b.key == key && b.shift.matches(shift) && applies(b.only));
    found.map(|b| b.command)
}

/// The command of a key press; `None` when the key is not ours.
#[must_use]
pub fn command_for_key(press: &KeyPress<'_>, context: &KeyContext) -> Option<Command> {
    // A modal owns the keyboard: only Escape, nothing leaks to the viewer behind it
    if context.modal {
        return (press.key == "Escape").then_some(Command::Escape);
    }
    // Ctrl/Cmd chords work everywhere, also in a text field; Ctrl+Alt is AltGr and counts as plain
    if (press.ctrl || press.meta) && !press.alt {
        let command = lookup(true, &press.key.to_lowercase(), press.shift, context);
        // With text selected in a field, the viewer's copy would replace what the user selected
        let field_copy = command == Some(Command::Copy) && context.typing && context.field_selection;
        return command.filter(|_| !field_copy);
    }
    // While typing, other keys belong to the field
    if context.typing {
        return (press.key == "Escape").then_some(Command::Escape);
    }
    lookup(false, press.key, press.shift, context)
}
