//! The card's keymap rule (every chord resolves to one command per scope) and the keys of the focused parts.

#[path = "common/keys.rs"]
mod press;

use press::{ctrl, key, meta, word};
use std::collections::HashSet;
use vd_contracts::DocumentKind;
use vd_viewer_model::keys::*;
use vd_viewer_model::scope_keys::{Scope, ScopeCommand, command_in_scope, scope_bindings};
use vd_viewer_model::sheet_selection::MoveKey;

/// The Shift states a binding covers.
fn states(shift: Shift) -> Vec<bool> {
    [false, true].into_iter().filter(|s| shift.matches(*s)).collect()
}

/// Every viewer context without a dialog.
fn contexts() -> Vec<KeyContext> {
    // Every document kind, with and without search, field and selection
    let kinds = [None, Some(DocumentKind::Word), Some(DocumentKind::Sheet), Some(DocumentKind::Slides)];
    let mut out = Vec::new();
    // All combinations of what is on screen
    for kind in kinds {
        for bits in 0..8 {
            let (search_open, typing, field_selection) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            out.push(KeyContext { kind, search_open, typing, field_selection, modal: false });
        }
    }
    out
}

#[test]
fn every_viewer_chord_is_bound_once_per_context() {
    // A chord is its modifier, key and Shift state
    // Two bindings may share a chord only if no context makes both apply
    for context in contexts() {
        let mut seen = HashSet::new();
        for b in VIEWER_KEYS {
            let applies = match b.only {
                Only::Always => true,
                Only::Slides => context.kind == Some(DocumentKind::Slides),
                Only::SearchOpen => context.search_open,
            };
            for shift in states(b.shift).into_iter().filter(|_| applies) {
                assert!(seen.insert((b.primary, b.key, shift)), "twice: {b:?} {context:?}");
            }
        }
    }
}

#[test]
fn every_viewer_chord_resolves_to_its_command() {
    // Ctrl and Cmd give the same command
    let context = KeyContext { kind: Some(DocumentKind::Slides), search_open: true, ..KeyContext::default() };
    // 21 chords and 21 plain keys, as in `$SRC` `keys.ts`
    assert_eq!(VIEWER_KEYS.iter().filter(|b| b.primary).count(), 21);
    assert_eq!(VIEWER_KEYS.len(), 42);
    for b in VIEWER_KEYS {
        for shift in states(b.shift) {
            let press = KeyPress { shift, ..if b.primary { ctrl(b.key) } else { key(b.key) } };
            assert_eq!(command_for_key(&press, &context), Some(b.command), "{b:?}");
            if b.primary {
                let press = KeyPress { shift, ..meta(b.key) };
                assert_eq!(command_for_key(&press, &context), Some(b.command), "{b:?}");
            }
        }
    }
}

#[test]
fn every_part_chord_resolves_to_one_command_per_scope() {
    // The same chord may mean different things in different scopes
    let mut seen = HashSet::new();
    for b in scope_bindings() {
        for shift in states(b.shift) {
            assert!(seen.insert((b.scope, b.key, b.primary, shift)), "twice: {b:?}");
            let press = KeyPress { shift, ..if b.primary { meta(b.key) } else { key(b.key) } };
            assert_eq!(command_in_scope(b.scope, &press), Some(b.command), "{b:?}");
        }
    }
    // Grid 8 keys x 2, show 12, palette 5, find 3, go-to 2, page 1, tabs 4, filter 1, row 1, popover 1
    assert_eq!(scope_bindings().count(), 46);
}

#[test]
fn show_keys_are_those_of_the_slide_show_screen() {
    // Space and Enter advance like a click
    let of = |name| command_in_scope(Scope::Show, &key(name));
    for name in ["ArrowRight", "ArrowDown", "PageDown", " ", "Enter"] {
        assert_eq!(of(name), Some(ScopeCommand::ShowNext), "{name:?}");
    }
    for name in ["ArrowLeft", "ArrowUp", "PageUp", "Backspace"] {
        assert_eq!(of(name), Some(ScopeCommand::ShowPrevious), "{name}");
    }
    assert_eq!(of("Home"), Some(ScopeCommand::ShowFirst));
    assert_eq!(of("End"), Some(ScopeCommand::ShowLast));
    assert_eq!(of("Escape"), Some(ScopeCommand::ShowExit));
    // Modifiers are not looked at; other keys are not the show's
    assert_eq!(command_in_scope(Scope::Show, &ctrl("ArrowRight")), Some(ScopeCommand::ShowNext));
    assert_eq!(of("n"), None);
    assert_eq!(of(""), None);
}

#[test]
fn part_keys_follow_their_components() {
    // The other scopes, one or two keys each
    use ScopeCommand::*;
    let shift = |name| KeyPress { shift: true, ..key(name) };
    let of = |scope, press: KeyPress<'_>| command_in_scope(scope, &press);
    // Grid: arrows move, Shift extends
    assert_eq!(of(Scope::SheetGrid, key("ArrowLeft")), Some(MoveCell(MoveKey::ArrowLeft)));
    assert_eq!(of(Scope::SheetGrid, shift("PageDown")), Some(ExtendCell(MoveKey::PageDown)));
    assert_eq!(of(Scope::SheetGrid, key("Escape")), None);
    // Palette: Ctrl/Cmd+K closes, in either case; a plain k is typed
    for press in [ctrl("k"), meta("K")] {
        assert_eq!(of(Scope::Palette, press), Some(PaletteClose));
    }
    assert_eq!(of(Scope::Palette, key("k")), None);
    assert_eq!(of(Scope::Palette, key("ArrowUp")), Some(PaletteUp));
    assert_eq!(of(Scope::FindBar, shift("Enter")), Some(FindPrevious));
    assert_eq!(of(Scope::FindBar, key("Enter")), Some(FindNext));
    assert_eq!(of(Scope::PageBox, key("Escape")), None);
    assert_eq!(of(Scope::TabStrip, key("ArrowLeft")), Some(TabPrevious));
    assert_eq!(of(Scope::OutlineFilter, key("Escape")), Some(ClearFilter));
    assert_eq!(of(Scope::Popover, key("Enter")), None);
}

#[test]
fn copy_leaves_a_field_selection_alone() {
    // Only copy is held back
    // `$SRC` logic.test.ts "Ctrl/Cmd+C copies the text selected in a field"
    let sheet = KeyContext { kind: Some(DocumentKind::Sheet), ..KeyContext::default() };
    let field = |field_selection| KeyContext { typing: true, field_selection, ..sheet };
    assert_eq!(command_for_key(&ctrl("c"), &field(true)), None);
    assert_eq!(command_for_key(&meta("c"), &field(true)), None);
    assert_eq!(command_for_key(&ctrl("c"), &field(false)), Some(Command::Copy));
    assert_eq!(command_for_key(&ctrl("c"), &sheet), Some(Command::Copy));
    assert_eq!(command_for_key(&ctrl("f"), &field(true)), Some(Command::Search));
}

#[test]
fn alt_gr_counts_as_a_plain_key_and_unknown_keys_are_not_ours() {
    // Ctrl with Alt is how AltGr arrives
    let alt_gr = |name| KeyPress { alt: true, ..ctrl(name) };
    assert_eq!(command_for_key(&alt_gr("f"), &word()), None);
    assert_eq!(command_for_key(&alt_gr("F4"), &word()), Some(Command::ToggleSidebar));
    // A chord that is not bound does not fall through to the plain key
    assert_eq!(command_for_key(&ctrl("F4"), &word()), None);
    for name in ["", "x", "F12"] {
        assert_eq!(command_for_key(&key(name), &word()), None, "{name}");
    }
}
