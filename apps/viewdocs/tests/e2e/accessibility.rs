//! Without eyes and without a mouse: every control of every screen has a name, Tab comes to each of them and round again,
//! and one can go from the home screen through every kind of document and dialog with the keyboard alone.

use std::collections::BTreeSet;

use vd_e2e_client::{App, Case, Fixtures, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::keyboard::{is_control, unnamed};
use crate::pages::LIMIT;
use crate::states::{all_states, start_state};

pub fn suites() -> Vec<Suite> {
    let launch = |_: &_| Ok(Launch::default());
    vec![
        // Each state starts an app of its own
        Suite { spec: "a11y_tree", name: "Names in every state", launch, body: tree },
        Suite { spec: "keyboard_paths", name: "Keyboard only", launch, body: paths },
    ]
}

fn tree(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "every control has a name in every state that v1.0 has a picture of",
            input: "The states of `fixtures/visual/states.toml`, in the light theme.",
            flow: "For each state: 1) Start the app. 2) Do the steps. 3) Look at every control.",
            purpose: "A screen reader can say what a control is, on every screen.",
            expected: "None without a name.",
        },
        |app, fixtures| {
            // What was found, with the name of the state
            let mut found = Vec::new();
            for state in all_states()? {
                // The theme changes no name
                start_state(app, fixtures, &state, "light")?;
                // All of them, so that one run says everything
                let unnamed = unnamed(app).map_err(|error| format!("{}: {error}", state.id))?;
                found.extend(unnamed.into_iter().map(|control| format!("{}: {control}", state.id)));
            }
            check_eq(&found, &Vec::new(), "controls without a name")
        },
    );
    Ok(())
}

fn paths(session: &mut Session<'_>) -> Result {
    travel(session);
    round(session);
    Ok(())
}

/// The id of the element that has the keyboard.
fn focused(app: &mut App) -> Result<Option<String>> {
    let nodes = app.nodes()?;
    Ok(nodes.iter().find(|node| node.is("focused")).and_then(Node::id).map(str::to_owned))
}

/// Presses Tab until an element has the keyboard.
fn tab_until(app: &mut App, id: &str) -> Result {
    // No screen has more stops than this
    for _ in 0..80 {
        // It may have it already
        if focused(app)?.as_deref() == Some(id) {
            return Ok(());
        }
        app.press("Tab")?;
    }
    Err(format!("Tab does not come to {id}"))
}

/// Opens a file with the key for it; the picker of the system answers.
fn open_by_key(app: &mut App, fixtures: &Fixtures, key: &str, name: &str, element: &str) -> Result {
    // Answered before it is asked
    app.pick(&[&fixtures.path(key)?])?;
    app.press("ControlOrMeta+o")?;
    app.expect_document(name)?;
    app.wait_for(element)?;
    close_notice(app)
}

/// The notice about fonts comes a moment after some documents. Its button has the keyboard.
fn close_notice(app: &mut App) -> Result {
    app.settle()?;
    // There can be more than one
    while app.count("warnings-modal")? > 0 {
        app.press("Enter")?;
        app.settle()?;
    }
    Ok(())
}

fn travel(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "from the home screen through Word, search, a workbook, a show and the dialogs without the mouse",
            input: "`Quarterly report.docx`, `Budget 2026.xlsx` and `Pitch deck.pptx`, which the picker answers with.",
            flow: "1) Tab to Open, Enter. 2) Page Down, Ctrl+F, a word, Enter, Escape. 3) Ctrl+O: the workbook; arrows, \
                   Ctrl+G and a cell. 4) Ctrl+O: the slides; F5, right arrow, Escape. 5) Tab to the file, Enter, Escape; \
                   ? and Escape. 6) Close every document from its properties.",
            purpose: "Nobody is stuck without a mouse.",
            expected: "Page 2; two matches at least; the cells that the arrows and Go to name; the next step of the show; each dialog opens and \
                       gives the keyboard back; at last the home screen, where Tab still works.",
        },
        |app, fixtures| {
            // Home, and a text
            tab_until(app, "open-file-button")?;
            app.pick(&[&fixtures.path("report")?])?;
            app.press("Enter")?;
            app.expect_document("Quarterly report.docx")?;
            app.wait_for("page-canvas")?;
            close_notice(app)?;
            app.press("PageDown")?;
            app.expect_page(2)?;
            // Each with the document of the step before still open
            search_by_key(app)?;
            walk_sheet(app, fixtures)?;
            walk_show(app, fixtures)?;
            walk_dialogs(app)?;
            // Three documents, each closed from its properties
            for _ in 0..3 {
                tab_until(app, "file-chip")?;
                // A click on the name of the file, by key
                app.press("Enter")?;
                app.wait_for("info-modal")?;
                tab_until(app, "info-close-file")?;
                app.press("Enter")?;
                app.wait_gone("info-modal")?;
            }
            // The last one leaves the home screen, which works as at the start
            app.wait_for("empty-state")?;
            tab_until(app, "open-file-button")
        },
    );
}

fn search_by_key(app: &mut App) -> Result {
    app.press("ControlOrMeta+f")?;
    app.wait_for("search-input")?;
    app.type_text("lorem")?;
    // The first match, then the one after it
    app.wait_until("the first match", LIMIT, |app| Ok(app.text_of("search-count")?.starts_with("1 of")))?;
    app.press("Enter")?;
    app.wait_until("the second match", LIMIT, |app| Ok(app.text_of("search-count")?.starts_with("2 of")))?;
    // And the bar goes away
    app.press("Escape")?;
    app.wait_gone("search-bar")
}

fn wait_cell(app: &mut App, address: &str) -> Result {
    app.wait_until(&format!("cell {address}"), LIMIT, |app| Ok(app.by_id("cell-address")?.value() == address))
}

fn walk_sheet(app: &mut App, fixtures: &Fixtures) -> Result {
    open_by_key(app, fixtures, "budget", "Budget 2026.xlsx", "sheet-scroll")?;
    // The grid has the keyboard, or Tab comes to it
    tab_until(app, "sheet-scroll")?;
    for (key, address) in [("ArrowRight", "B1"), ("ArrowDown", "B2")] {
        app.press(key)?;
        wait_cell(app, address)?;
    }
    // By its name
    app.press("ControlOrMeta+g")?;
    app.wait_for("goto-popover")?;
    app.type_text("D7")?;
    app.press("Enter")?;
    wait_cell(app, "D7")
}

fn walk_show(app: &mut App, fixtures: &Fixtures) -> Result {
    open_by_key(app, fixtures, "deck", "Pitch deck.pptx", "page-canvas")?;
    app.press("F5")?;
    app.wait_for("slideshow")?;
    // The next step: an effect of this slide, or the next slide
    app.press("ArrowRight")?;
    app.wait_until("the next step", LIMIT, |app| {
        let show = app.state("show")?;
        Ok(show["slide"].as_u64() > Some(0) || show["click"].as_u64() > Some(0))
    })?;
    // Back to the slides
    app.press("Escape")?;
    app.wait_gone("slideshow")
}

/// Opens each dialog with a key and closes it; the keyboard goes back to where it was.
fn walk_dialogs(app: &mut App) -> Result {
    tab_until(app, "file-chip")?;
    app.press("Enter")?;
    app.wait_for("info-modal")?;
    // Where it came from, not at the start of the window
    app.press("Escape")?;
    app.wait_gone("info-modal")?;
    app.settle()?;
    check_eq(&focused(app)?.as_deref(), &Some("file-chip"), "the keyboard after the properties")?;
    // The list of shortcuts, from the menu
    tab_until(app, "more-button")?;
    app.press("Enter")?;
    app.wait_for("more-menu")?;
    walk_menu_to(app, "more-shortcuts")?;
    app.press("Enter")?;
    app.wait_for("shortcuts-modal")?;
    app.press("Escape")?;
    app.wait_gone("shortcuts-modal")
}

/// Goes down an open menu with the arrows until an entry has the keyboard.
fn walk_menu_to(app: &mut App, id: &str) -> Result {
    for _ in 0..30 {
        // The first entry may be the one
        if focused(app)?.as_deref() == Some(id) {
            return Ok(());
        }
        // One further down
        app.press("ArrowDown")?;
    }
    Err(format!("the arrows do not come to {id}"))
}

/// The id and the name of the element that has the keyboard: the entries of a list share one id.
fn stop(app: &mut App) -> Result<Option<(String, String)>> {
    let nodes = app.nodes()?;
    let focused = nodes.iter().find(|node| node.is("focused"));
    Ok(focused.map(|node| (node.id().unwrap_or("without an id").to_owned(), node.label().to_owned())))
}

/// Presses Tab until the focus is where it began, and answers the ids of the stops.
fn stops(app: &mut App) -> Result<BTreeSet<String>> {
    // Somewhere on the screen, whatever had the keyboard before
    app.press("Tab")?;
    let first = stop(app)?.ok_or("Tab goes nowhere")?;
    let mut seen = BTreeSet::from([first.0.clone()]);
    for _ in 0..120 {
        app.press("Tab")?;
        // Between the last stop and the first one nothing has it for a moment
        let Some(now) = stop(app)? else { continue };
        if now == first {
            return Ok(seen);
        }
        seen.insert(now.0);
    }
    Err(format!("Tab never comes back to {}: {seen:?}", first.0))
}

/// Controls that can be used and that Tab passed over. Of tabs, rows and entries one is a stop, the arrows do the rest.
/// The cross on a tab is no stop in v1.0 either: Ctrl+W closes the document.
fn unreached(app: &mut App, stops: &BTreeSet<String>) -> Result<Vec<String>> {
    const BY_ARROWS: [&str; 5] = ["Tab", "ListBoxOption", "MenuItem", "MenuItemRadio", "TreeItem"];
    // Everything that a screen reader would call a control
    let nodes = app.nodes()?;
    let is_missed = |node: &&Node| {
        let id = node.id().unwrap_or_default();
        is_control(node)
            && !node.is("disabled")
            && id != "doc-tab-close"
            && !BY_ARROWS.contains(&node.role())
            && !stops.contains(id)
    };
    // Once for all that share an id
    let missed: BTreeSet<_> = nodes.iter().filter(is_missed).map(|node| node.id().unwrap_or("without an id")).collect();
    Ok(missed.into_iter().map(str::to_owned).collect())
}

fn round(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "Tab comes to every control of every screen and round again",
            input: "A text with its search bar, the properties of a file, a workbook, slides with notes, and the home screen with \
                    recent files.",
            flow: "On each screen: 1) Press Tab until the focus is where it began. 2) Compare the stops with the controls.",
            purpose: "No control is out of reach, and no place keeps the keyboard.",
            expected: "It comes round; every control that is not off was a stop.",
        },
        |app, fixtures| {
            // All screens first, then the verdict
            let mut missed = Vec::new();
            let mut look = |app: &mut App, screen: &str| -> Result {
                app.settle()?;
                let stops = stops(app).map_err(|error| format!("{screen}: {error}"))?;
                missed.extend(unreached(app, &stops)?.into_iter().map(|id| format!("{screen}: {id}")));
                Ok(())
            };
            // A text, with everything that lies around it
            app.open_and_wait(&fixtures.path("report")?, "Quarterly report.docx", "page-canvas")?;
            look(app, "text")?;
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-bar")?;
            look(app, "search")?;
            // A dialog keeps the focus inside, and still goes round
            app.press("Escape")?;
            app.click("file-chip")?;
            app.wait_for("info-modal")?;
            app.settle()?;
            let inside = stops(app)?;
            // What lies behind the dialog has to wait until it is closed
            check(inside.contains("info-close-file"), format!("not in the dialog: {inside:?}"))?;
            check(!inside.contains("more-button"), "Tab leaves the dialog")?;
            app.press("Escape")?;
            // The two other kinds
            app.open_and_wait(&fixtures.path("budget")?, "Budget 2026.xlsx", "sheet-scroll")?;
            look(app, "workbook")?;
            app.open_and_wait(&fixtures.path("deck")?, "Pitch deck.pptx", "page-canvas")?;
            // Its thumbnails and its notes are stops as well
            app.click("notes-toggle")?;
            look(app, "slides")?;
            // Home comes last, because only now it has recent files
            app.go_home()?;
            app.wait_for("clear-recents")?;
            look(app, "home")?;
            check(missed.is_empty(), format!("not reached: {missed:?}"))
        },
    );
}
