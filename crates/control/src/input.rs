//! Input as `egui` gets it from a window. Keys have the names that the v1.0 tests use (`ControlOrMeta+f`).

use eframe::egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, vec2};

/// `Shift+Tab` as a key with its modifiers.
fn chord(spec: &str) -> Result<(Key, &str, Modifiers), String> {
    // The plus key itself is the last character of `ControlOrMeta++`
    let split = if spec.ends_with('+') { spec.strip_suffix('+').unwrap_or("").rfind('+') } else { spec.rfind('+') };
    let (before, name) = split.map_or(("", spec), |at| (&spec[..at], &spec[at + 1..]));
    let mut modifiers = Modifiers::NONE;
    for part in before.split('+').filter(|part| !part.is_empty()) {
        modifiers |= match part {
            "ControlOrMeta" => Modifiers::COMMAND,
            // On Windows and Linux the control key is the command key
            "Control" if cfg!(not(target_os = "macos")) => Modifiers::COMMAND,
            "Control" => Modifiers::CTRL,
            "Shift" => Modifiers::SHIFT,
            "Alt" => Modifiers::ALT,
            other => return Err(format!("unknown modifier {other}")),
        };
    }
    // `f` and `F` are one key
    let key = Key::from_name(name).or_else(|| Key::from_name(&name.to_uppercase()));
    Ok((key.ok_or_else(|| format!("unknown key {name}"))?, name, modifiers.with_ctrl_of_command()))
}

/// Windows and Linux report the control key twice: as itself and as the command key.
trait WithCtrl {
    fn with_ctrl_of_command(self) -> Self;
}

impl WithCtrl for Modifiers {
    fn with_ctrl_of_command(mut self) -> Self {
        // macOS has a key of its own for commands
        if cfg!(target_os = "macos") {
            self.mac_cmd = self.command;
        } else {
            self.ctrl |= self.command;
        }
        self
    }
}

/// One key press, as the window reports it.
pub(crate) fn key(spec: &str) -> Result<Vec<Event>, String> {
    let (key, name, modifiers) = chord(spec)?;
    // The window turns these two into events of their own
    if modifiers.command_only() && key == Key::C {
        return Ok(vec![Event::Copy]);
    }
    if modifiers.command_only() && key == Key::X {
        return Ok(vec![Event::Cut]);
    }
    let press = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    // Modifiers are held around the key
    let mut events = vec![Event::ModifiersChanged(modifiers), press(true)];
    let is_typed = name.chars().count() == 1 && !modifiers.command && !modifiers.alt;
    // A key that writes a character reports it as well
    events.extend(is_typed.then(|| Event::Text(name.to_owned())));
    events.extend([press(false), Event::ModifiersChanged(Modifiers::NONE)]);
    Ok(events)
}

/// A text as a hand types it: each letter is a key press that also writes. Without the presses no test could tell that a
/// shortcut listens while somebody types.
pub(crate) fn typed(text: &str) -> Vec<Event> {
    let one = |letter: char| {
        let written = Event::Text(letter.to_string());
        // The space bar has a name; what no key writes arrives as text only, as from an input method
        let key = if letter == ' ' { Some(Key::Space) } else { chord(&letter.to_string()).ok().map(|(key, ..)| key) };
        let Some(key) = key else { return vec![written] };
        // A capital needs Shift
        let modifiers = if letter.is_uppercase() { Modifiers::SHIFT } else { Modifiers::NONE };
        let press = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        vec![press(true), written, press(false)]
    };
    // One after the other, all in one frame
    text.chars().flat_map(one).collect()
}

/// Modifiers alone, for a click while they are held.
pub(crate) fn held(spec: Option<&str>) -> Result<Modifiers, String> {
    // Any key will do to read them
    spec.map_or(Ok(Modifiers::NONE), |spec| chord(&format!("{spec}+A")).map(|(_, _, modifiers)| modifiers))
}

/// `count` clicks of a button at one place.
pub(crate) fn clicks(pos: Pos2, button: PointerButton, count: u64, modifiers: Modifiers) -> Vec<Event> {
    let mut events = vec![Event::ModifiersChanged(modifiers), Event::PointerMoved(pos)];
    // Press and release, as often as asked
    for _ in 0..count {
        events.extend([true, false].map(|pressed| Event::PointerButton { pos, button, pressed, modifiers }));
    }
    events.push(Event::ModifiersChanged(Modifiers::NONE));
    events
}

/// A turn of the wheel over a place, in points; positive `dy` shows what is further down, as in a browser.
pub(crate) fn wheel(pos: Pos2, dx: f32, dy: f32, modifiers: Modifiers) -> Vec<Event> {
    // A browser counts down as positive, `egui` as negative
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0 - dx, 0.0 - dy),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers,
    };
    // The place first: the wheel goes to what is under the pointer
    vec![Event::ModifiersChanged(modifiers), Event::PointerMoved(pos), wheel, Event::ModifiersChanged(Modifiers::NONE)]
}
