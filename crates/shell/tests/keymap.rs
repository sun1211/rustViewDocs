//! The rules behind the keys, ported from `$SRC`; `shell.rs` presses them in a window.
#![allow(clippy::unwrap_used)]

use vd_contracts::DocumentKind;
use vd_viewer_model::fit::FitMode;
use vd_viewer_model::keys::{Command, KeyContext, KeyPress, command_for_key};
use vd_viewer_model::screen_commands::{PagedAction, PagedState, paged_action};

// Ported: ui-dom/test/logic.test.ts "[F-UI-03] Ctrl/Cmd+C copies the text selected in a field, and the cell range only when nothing is selected there"
#[test]
fn f_ui_03_copy_leaves_the_text_selected_in_a_field_alone() {
    // The formula bar is a field; copying its selection must not be replaced by the copy of the cells
    let ctrl = |key| KeyPress { key, ctrl: true, ..KeyPress::default() };
    let cmd_c = KeyPress { key: "c", meta: true, ..KeyPress::default() };
    let sheet = KeyContext { kind: Some(DocumentKind::Sheet), ..KeyContext::default() };
    let selected = KeyContext { typing: true, field_selection: true, ..sheet };
    assert_eq!(command_for_key(&ctrl("c"), &selected), None);
    assert_eq!(command_for_key(&cmd_c, &selected), None);
    // A caret without a selection, or the focus outside a field, keeps the copy of the document
    let caret = KeyContext { field_selection: false, ..selected };
    assert_eq!(command_for_key(&ctrl("c"), &caret), Some(Command::Copy));
    assert_eq!(command_for_key(&ctrl("c"), &sheet), Some(Command::Copy));
    // The rule is only for copy
    let field = KeyContext { typing: true, field_selection: true, ..KeyContext::default() };
    assert_eq!(command_for_key(&ctrl("f"), &field), Some(Command::Search));
}

// Ported: ui-dom/test/logic.test.ts "[F-UI-03] the paged command handler drives navigation, zoom, search and Escape in order"
#[test]
fn f_ui_03_the_paged_commands_drive_navigation_zoom_search_and_escape() {
    use Command as C;
    use PagedAction as A;
    let state = PagedState { count: 10, current: 4, ..PagedState::default() };
    let order = [
        (C::NextPage, A::GoTo(5)),
        (C::PreviousPage, A::GoTo(3)),
        (C::FirstPage, A::GoTo(0)),
        (C::LastPage, A::GoTo(9)),
        // Zoom
        (C::ZoomIn, A::ZoomIn),
        (C::ZoomOut, A::ZoomOut),
        (C::ZoomActual, A::SetZoom(1.0)),
        (C::FitWidth, A::SetFit(FitMode::Width)),
        (C::FitPage, A::SetFit(FitMode::Page)),
        // What opens
        (C::Search, A::OpenSearch),
        (C::Goto, A::OpenGoto),
    ];
    for (command, action) in order {
        assert_eq!(paged_action(command, &state), Some(action), "{command:?}");
    }
    // Full screen is ignored when the host cannot do it
    assert_eq!(paged_action(C::Fullscreen, &state), None);
    // Escape closes go-to first, then search
    let both = PagedState { goto_open: true, search_open: true, ..state };
    assert_eq!(paged_action(C::Escape, &both), Some(A::CloseGoto));
    assert_eq!(paged_action(C::Escape, &PagedState { goto_open: false, ..both }), Some(A::CloseSearch));
}
