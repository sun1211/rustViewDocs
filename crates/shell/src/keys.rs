//! Which command a key press asks for (`$SRC` `useWindowKeys`): the events of `egui` in the terms of the keymap.

use eframe::egui::text_edit::TextEditState;
use eframe::egui::{Context, Event, Key, Modifiers};
use vd_contracts::DocumentKind;
use vd_viewer_model::keys::{Command, KeyContext, KeyPress, command_for_key};

/// The text field that has the focus, as far as the keymap cares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Field {
    is_typing: bool,
    has_selection: bool,
}

impl Field {
    /// Looked up before the screen is drawn: a field that Enter closes had the key.
    pub(crate) fn focused(ctx: &Context) -> Self {
        let focused = ctx.memory(|memory| memory.focused());
        // Only a text field keeps such a state; a button with the focus is no field
        let Some(state) = focused.and_then(|id| TextEditState::load(ctx, id)) else { return Self::default() };
        let has_selection = state.cursor.char_range().is_some_and(|range| !range.is_empty());
        Self { is_typing: true, has_selection }
    }
}

/// What the window asks of itself, apart from the keymap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    Command(Command),
    /// The menu shows this key, and nothing else listens to it.
    Minimize,
}

/// The commands of the keys that no widget has used, in order. Called after the screen is drawn.
pub(crate) fn pressed(ctx: &Context, field: Field, kind: Option<DocumentKind>, is_modal: bool) -> Vec<Pressed> {
    // A field that was opened in this frame counts too
    let is_typing = field.is_typing || ctx.text_edit_focused();
    // Enter belongs to the find bar itself, as in `$SRC`
    let context = KeyContext {
        kind,
        search_open: false,
        typing: is_typing,
        field_selection: field.has_selection,
        modal: is_modal,
    };
    ctx.input(|input| input.events.iter().filter_map(|event| pressed_by(event, &context)).collect())
}

fn pressed_by(event: &Event, context: &KeyContext) -> Option<Pressed> {
    let (key, with) = match event {
        // `egui` tells this chord only as what it means
        Event::Copy => (Key::C, Modifiers::COMMAND),
        Event::Key { key, pressed: true, modifiers, .. } => (*key, *modifiers),
        _ => return None,
    };
    // Also over a dialog, as every key that the menu shows
    if key == Key::M && with.command_only() {
        return Some(Pressed::Minimize);
    }
    let name = dom_name(key, with.shift);
    // On macOS `ctrl` is the control key; elsewhere there is no Cmd
    let press = KeyPress {
        key: &name,
        ctrl: with.ctrl || (with.command && !with.mac_cmd),
        meta: with.mac_cmd,
        shift: with.shift,
        alt: with.alt,
    };
    command_for_key(&press, context).map(Pressed::Command)
}

/// The name the keymap knows, which is that of a browser.
fn dom_name(key: Key, is_shifted: bool) -> String {
    // Signs by themselves, arrows by their long name
    match key {
        Key::Minus => "-".to_owned(),
        Key::Plus => "+".to_owned(),
        Key::Equals => "=".to_owned(),
        Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp => format!("Arrow{}", key.name()),
        // A letter is written as it would be typed; the other names are alike
        _ if key.name().len() == 1 && !is_shifted => key.name().to_lowercase(),
        _ => key.name().to_owned(),
    }
}
