//! Key presses and contexts for the keyboard tests.

use vd_viewer_model::keys::{KeyContext, KeyPress};

/// A key without modifiers.
pub fn key(name: &str) -> KeyPress<'_> {
    KeyPress { key: name, ..KeyPress::default() }
}

/// Ctrl + key.
pub fn ctrl(name: &str) -> KeyPress<'_> {
    KeyPress { ctrl: true, ..key(name) }
}

/// Cmd + key.
pub fn meta(name: &str) -> KeyPress<'_> {
    KeyPress { meta: true, ..key(name) }
}

/// A Word document with nothing else going on.
pub fn word() -> KeyContext {
    KeyContext { kind: Some(vd_contracts::DocumentKind::Word), ..KeyContext::default() }
}
