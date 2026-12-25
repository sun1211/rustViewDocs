//! The look of every screen, menu, dialog and narrow window next to the pictures of v1.0 (README D8): the document must
//! be the same, what is around it close to it. The pictures were taken on a Mac, whose font is another one, so this runs
//! only by its name.
// Ported: $SRC apps/desktop/e2e/specs/08-visual.spec.mjs

use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check};
use xtask::visual::{State, check as compare};

use crate::states::{all_states, draw_state};

pub fn suites() -> Vec<Suite> {
    // Each state starts an app of its own
    vec![Suite { spec: "08-visual", name: "Look", launch: |_| Ok(Launch::default()), body: look }]
}

/// The cases of v1.0 and the states each of them took pictures of. `dialog-shortcuts` has no state: in v1.0's picture that
/// dialog is cut off by the window.
const CASES: [(&str, &[&str]); 12] = [
    ("[F-DESK-140] home screen, empty and with recent files, light and dark", &["home-empty", "home-recents"]),
    ("[F-DESK-141] the drop veil over an open document", &["drop-veil"]),
    ("[F-DESK-142] the error screen for a file that cannot be read", &["error-corrupt"]),
    (
        "[F-DESK-143] Word: continuous view with thumbnails, the outline, search highlights",
        &["word-continuous", "word-outline", "word-search"],
    ),
    (
        "[F-DESK-144] Word: single page, two pages, dark and sepia paper, the status bar",
        &["word-single", "word-facing", "word-paper-dark", "word-paper-sepia", "word-status-bar"],
    ),
    (
        "[F-DESK-145] Word: the zoom menu, the More menu, the Go to popover",
        &["word-zoom-menu", "word-more-menu", "word-goto"],
    ),
    (
        "[F-DESK-146] Excel: a workbook, a selection, a chart workbook, search, the More menu",
        &["sheet-budget", "sheet-selection", "sheet-search", "sheet-more-menu", "sheet-features"],
    ),
    (
        "[F-DESK-147] PowerPoint: the slide, notes, the slide grid, the slide show",
        &["slides-deck", "slides-notes", "slides-grid", "slides-show"],
    ),
    (
        "[F-DESK-148] dialogs: password (also wrong), link, font notice, properties, shortcuts",
        &[
            "dialog-password-scrim",
            "dialog-password",
            "dialog-password-wrong",
            "dialog-warnings",
            "dialog-info",
            "dialog-link",
        ],
    ),
    ("[F-DESK-149] the large-file question", &["dialog-large"]),
    (
        "[F-DESK-150] tablet: Word with the sidebar drawer, a workbook, a deck",
        &["tablet-word", "tablet-word-drawer", "tablet-home", "tablet-sheet", "tablet-slides"],
    ),
    (
        "[F-DESK-151] phone: home, Word, a workbook, a deck, the More menu",
        &["phone-home", "phone-word", "phone-more-menu", "phone-sheet", "phone-slides"],
    ),
];

fn look(session: &mut Session<'_>) -> Result {
    // Read once for all cases
    let states = all_states()?;
    for (name, ids) in CASES {
        // What each of them does is the same, only the states differ
        let case = Case {
            name,
            input: "The states of `fixtures/visual/states.toml` with these names, and v1.0's pictures of them.",
            flow: "For each state and theme: 1) Start the app. 2) Do the steps. 3) Compare the picture.",
            purpose: "The app looks as v1.0 did.",
            expected: "At most 0.4 % of the document and 3 % of the rest have changed.",
        };
        session.test(case, |app, fixtures| compare_all(app, fixtures, &states, ids));
    }
    Ok(())
}

/// Draws the states and compares them; all are looked at, so that one run says everything that is over.
fn compare_all(app: &mut App, fixtures: &Fixtures, states: &[State], ids: &[&str]) -> Result {
    let root = vd_test_support::fixtures().join("..");
    let folder = root.join("target/visual");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    // The lines of those that are over a limit
    let mut over = Vec::new();
    for id in ids {
        let state = states.iter().find(|state| state.id == *id).ok_or_else(|| format!("no state {id}"))?;
        // In each theme that v1.0 has a picture of
        for theme in state.themes(&root) {
            draw_state(app, fixtures, state, theme, &folder)?;
            let (line, masks) = compare(&root, &folder, state, theme)?;
            over.extend((!masks.is_empty()).then_some(line));
        }
    }
    check(over.is_empty(), over.join("; "))
}
