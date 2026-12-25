//! Keyboard and assistive technology: every documented shortcut, typing in fields, tooltips, names and roles of every
//! control, the order of Tab, activation from the keyboard, popovers and the text of a page.
// Ported: $SRC apps/desktop/e2e/specs/07-keyboard.spec.mjs

use std::thread;
use std::time::Duration;

use vd_e2e_client::{App, Case, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, open, page_box, text_layer, wait_zoom, zoom};

pub fn suites() -> Vec<Suite> {
    let launch = |_: &_| Ok(Launch::default());
    vec![Suite { spec: "07-keyboard", name: "Keyboard and accessibility", launch, body: keyboard }]
}

const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
const DECK: &str = "Pitch deck.pptx";
const GUIDE: &str = "Style guide.docx";
const NOTES: &str = "Notes.txt";

fn keyboard(session: &mut Session<'_>) -> Result {
    // Each of these opens and closes its own files
    word_keys(session);
    other_keys(session);
    typing(session);
    tooltips(session);
    names(session);
    // The last three use the guide that the first of them opens
    roles(session);
    order(session);
    popovers(session);
    Ok(())
}

/// Presses a key, which shows an element, and Escape, which takes it away.
fn opens(app: &mut App, key: &str, id: &str) -> Result {
    app.press(key)?;
    app.wait_for(id)?;
    // The same key closes everything
    app.press("Escape")?;
    app.wait_gone(id)
}

fn wait_level(app: &mut App, says: &str) -> Result {
    app.wait_until(&format!("the zoom {says}"), LIMIT, |app| Ok(app.text_of("zoom-level")?.contains(says)))
}

/// Beside the page, where nothing is under the pointer: the keys belong to the document afterwards.
fn click_beside(app: &mut App) -> Result {
    app.click_at("paged-viewport", 5.0, 5.0, None)
}

fn word_keys(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-110] every shortcut of the design system works in a Word document",
            input: "`Quarterly report.docx`; `Notes.txt` is what the file picker answers.",
            flow: "1) Ctrl+F, Ctrl+G, each with Escape. 2) Page Down, End, Home. 3) Ctrl+= and Ctrl+-, 0, 2, 1, Ctrl+0, \
                   Ctrl+1. 4) F4 twice, F11 twice, Ctrl+O. 5) F5, N and G.",
            purpose: "The app can be used without a mouse.",
            expected: "Each key does what the list of shortcuts says; the keys of slides do nothing in a text.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            // The two fields
            opens(app, "ControlOrMeta+f", "search-bar")?;
            opens(app, "ControlOrMeta+g", "goto-popover")?;
            // No field has the keyboard any more
            click_beside(app)?;
            for (key, page) in [("PageDown", 2), ("End", 8), ("Home", 1)] {
                app.press(key)?;
                app.expect_page(page)?;
            }
            check_zoom_keys(app)?;
            // The sidebar goes and comes
            app.press("F4")?;
            app.wait_gone("sidebar")?;
            app.press("F4")?;
            app.wait_for("sidebar")?;
            let title = app.window()?["title"].clone();
            check(title.as_str().is_some_and(|title| title.starts_with(REPORT)), format!("the title is {title}"))?;
            check_full_screen(app)?;
            // Open asks the system, which answers with a file
            app.pick(&[&fixtures.path("text")?])?;
            app.press("ControlOrMeta+o")?;
            app.expect_document(NOTES)?;
            app.dismiss_warnings()?;
            // Keys of slides
            for key in ["F5", "n", "g"] {
                app.press(key)?;
            }
            app.settle()?;
            let slides = [app.count("slideshow")?, app.count("notes-panel")?, app.count("slide-grid")?];
            check_eq(&slides, &[0, 0, 0], "show, notes and grid of a text")?;
            app.go_home()
        },
    );
}

fn check_zoom_keys(app: &mut App) -> Result {
    // One step up and one down
    app.press("ControlOrMeta+=")?;
    let stepped = zoom(app)?;
    app.press("ControlOrMeta+-")?;
    check(zoom(app)? < stepped, "Ctrl+- does not make it smaller")?;
    // The digits alone, and with Ctrl
    app.press("0")?;
    wait_zoom(app, "actual size", |zoom| (zoom - 1.0).abs() < 0.001)?;
    app.press("2")?;
    wait_level(app, "Fit page")?;
    app.press("1")?;
    wait_level(app, "Fit width")?;
    app.press("ControlOrMeta+0")?;
    wait_zoom(app, "actual size", |zoom| (zoom - 1.0).abs() < 0.001)?;
    app.press("ControlOrMeta+1")?;
    wait_level(app, "Fit width")
}

/// F11 asks the window for the whole screen, and gives it back.
fn check_full_screen(app: &mut App) -> Result {
    let before = app.full_screen_wishes()?.len();
    app.press("F11")?;
    app.wait_until("the wish", LIMIT, |app| Ok(app.full_screen_wishes()?.len() > before))?;
    check_eq(&app.full_screen_wishes()?.split_off(before), &vec![true], "asked by F11")?;
    // Asked for once more, whatever the test window did with the first wish
    app.press("F11")?;
    app.settle()
}

fn other_keys(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-111] shortcuts in Excel and PowerPoint: Find, Go to, zoom, sidebar; Present, notes, grid and \
                   arrows",
            input: "`Budget 2026.xlsx` and `Pitch deck.pptx`.",
            flow: "1) Workbook: Ctrl+F, Ctrl+G, Ctrl+=, 0, F4. 2) Slides: right arrow, N, G twice, F5 and F11 with Escape.",
            purpose: "The same keys everywhere, and the keys of a show.",
            expected: "Bars and fields open; 125 % and 100 %; the list of sheets; slide 2, the notes, the grid; F5 and F11 \
                       both start the show.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, "sheet-scroll")?;
            // The same two fields as in a text
            opens(app, "ControlOrMeta+f", "search-bar")?;
            opens(app, "ControlOrMeta+g", "goto-popover")?;
            // One step, and back to the actual size
            app.press("ControlOrMeta+=")?;
            wait_level(app, "125%")?;
            app.press("0")?;
            wait_level(app, "100%")?;
            app.press("F4")?;
            app.wait_for("sheet-list")?;
            app.press("F4")?;
            app.go_home()?;
            // Slides
            open(app, fixtures, "deck", DECK)?;
            click_beside(app)?;
            app.press("ArrowRight")?;
            app.expect_page(2)?;
            // Notes, and all slides at once
            app.press("n")?;
            app.wait_for("notes-body")?;
            app.press("g")?;
            app.wait_for("slide-grid")?;
            app.press("g")?;
            app.wait_gone("slide-grid")?;
            // The show is what fills the screen
            opens(app, "F5", "slideshow")?;
            opens(app, "F11", "slideshow")?;
            app.go_home()
        },
    );
}

fn typing(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-112] typing in a field never triggers a viewer shortcut",
            input: "`Pitch deck.pptx`.",
            flow: "1) Type \"ng012 \" and the left arrow in the search. 2) Type \"n0\" in the go-to field. 3) Type \"12\" in \
                   the page box.",
            purpose: "A letter in a field is a letter.",
            expected: "No notes, no grid, and the same zoom and slide each time; the text stands in the field.",
        },
        |app, fixtures| {
            open(app, fixtures, "deck", DECK)?;
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-input")?;
            // The bar takes some of the height, so the page was fitted anew
            let before = zoom(app)?;
            // Each of these is a key of the viewer
            app.type_text("ng012 ")?;
            app.press("ArrowLeft")?;
            check_eq(&(zoom(app)?, page_box(app)?), &(before, 1), "zoom and slide after the search")?;
            check_eq(&(app.count("notes-body")?, app.count("slide-grid")?), &(0, 0), "notes and grid")?;
            check_eq(&app.by_id("search-input")?.value(), &"ng012 ", "the search")?;
            app.press("Escape")?;
            app.wait_gone("search-bar")?;
            // The other two fields
            app.press("ControlOrMeta+g")?;
            app.wait_for("goto-input")?;
            let before = zoom(app)?;
            app.type_text("n0")?;
            check_eq(&(zoom(app)?, app.count("notes-body")?), &(before, 0), "zoom and notes after \"Go to\"")?;
            app.press("Escape")?;
            app.wait_gone("goto-popover")?;
            // The number in the bar
            let before = zoom(app)?;
            app.click("pager-input")?;
            app.press("ControlOrMeta+a")?;
            app.type_text("12")?;
            check_eq(&zoom(app)?, &before, "zoom after the page box")?;
            // Not gone to before Enter
            check_eq(&app.by_id("pager-input")?.value(), &"12", "the page box")?;
            app.press("Escape")?;
            app.go_home()
        },
    );
}

/// The tooltip of a control after the pointer has rested on it.
fn tooltip(app: &mut App, id: &str) -> Result<String> {
    // Away from the one before
    app.move_mouse(600.0, 500.0)?;
    app.wait_gone("tooltip")?;
    app.hover(id)?;
    app.wait_for("tooltip")?;
    app.text_of("tooltip")
}

fn tooltips(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-113] hovering an icon button shows its name and shortcut after about half a second",
            input: "The buttons of the top bar over `Quarterly report.docx`.",
            flow: "1) Rest the pointer on the search button and look after 0.15 s and after 1 s. 2) Move it away. 3) Do the \
                   same with the other buttons.",
            purpose: "Every icon can be explained, and its key learned.",
            expected: "Nothing at first, then \"Search Ctrl+F\"; gone with the pointer; the names and keys of the design on \
                       the others.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            app.move_mouse(600.0, 500.0)?;
            app.wait_gone("tooltip")?;
            // The delay is the behaviour
            app.hover("search-toggle")?;
            thread::sleep(Duration::from_millis(150));
            check_eq(&app.count("tooltip")?, &0, "tooltips at once")?;
            // A whole second in all
            thread::sleep(Duration::from_millis(850));
            check_eq(&app.text_of("tooltip")?, &"Search Ctrl+F".to_owned(), "the tooltip")?;
            check_eq(&app.by_id("tooltip")?.role(), &"Tooltip", "its role")?;
            // It goes with the pointer
            app.move_mouse(600.0, 500.0)?;
            app.wait_gone("tooltip")?;
            // The names and keys of the top bar
            let wanted = [
                ("sidebar-toggle", "Toggle sidebar F4"),
                ("pager-previous", "Previous page PgUp"),
                ("pager-next", "Next page PgDn"),
                ("zoom-out", "Zoom out Ctrl –"),
                ("zoom-in", "Zoom in Ctrl +"),
                ("fullscreen-button", "Full screen F11"),
                ("more-button", "More"),
            ];
            // Each after a rest of its own
            for (id, text) in wanted {
                check_eq(&tooltip(app, id)?, &text.to_owned(), id)?;
            }
            app.go_home()
        },
    );
}

/// Roles that a reader can act on.
const CONTROLS: [&str; 14] = [
    "Button",
    "CheckBox",
    "ComboBox",
    "Link",
    "ListBoxOption",
    "MenuItem",
    "MenuItemRadio",
    "PasswordInput",
    "SearchInput",
    "Slider",
    "SpinButton",
    "Tab",
    "TextInput",
    "TreeItem",
];

pub fn is_control(node: &Node) -> bool {
    CONTROLS.contains(&node.role())
}

/// Controls that a screen reader could not name.
pub fn unnamed(app: &mut App) -> Result<Vec<String>> {
    let nodes = app.nodes()?;
    let controls: Vec<&Node> = nodes.iter().filter(|node| is_control(node)).collect();
    // A screen without any control would pass; the smallest dialog has one
    check(!controls.is_empty(), "no control")?;
    let is_unnamed = |node: &&&Node| [node.label(), node.placeholder()].iter().all(|name| name.trim().is_empty());
    let say = |node: &&Node| format!("{} {}", node.role(), node.id().unwrap_or("without an id"));
    Ok(controls.iter().filter(is_unnamed).map(say).collect())
}

fn names(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-114] every control on every screen has an accessible name",
            input: "`Quarterly report.docx`, `Budget 2026.xlsx`, `Pitch deck.pptx` and the home screen.",
            flow: "1) On each screen look at every control; in the last two documents with the search and the More menu \
                   open.",
            purpose: "A screen reader can say what a control is.",
            expected: "None without a name.",
        },
        |app, fixtures| {
            let documents = [("report", REPORT, "page-canvas"), ("budget", BUDGET, "sheet-scroll"), ("deck", DECK, "page-canvas")];
            // As it opens, and with everything open
            for (key, name, element) in documents {
                app.open_and_wait(&fixtures.path(key)?, name, element)?;
                check_eq(&unnamed(app)?, &Vec::new(), name)?;
                // More of them
                app.press("ControlOrMeta+f")?;
                app.wait_for("search-bar")?;
                app.click("more-button")?;
                app.wait_for("more-menu")?;
                check_eq(&unnamed(app)?, &Vec::new(), &format!("{name}, search and menu"))?;
                // The menu, then the search
                app.press("Escape")?;
                app.press("Escape")?;
            }
            // And without a document
            app.go_home()?;
            check_eq(&unnamed(app)?, &Vec::new(), "home")
        },
    );
}

/// The role of an element and one of its states.
fn is_so(app: &mut App, id: &str, role: &str, state: &str, is_on: bool) -> Result {
    let node = app.by_id(id)?;
    check_eq(&(node.role(), node.is(state)), &(role, is_on), &format!("{id}, {state}"))
}

fn roles(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-115] roles and states: tabs, menus, toggles, search, progress and status are exposed",
            input: "`Style guide.docx`.",
            flow: "1) Look at the tabs of the sidebar and of the documents. 2) Open the outline, the More menu, the zoom \
                   menu and the search. 3) Read the text of the first page.",
            purpose: "A screen reader knows what a control does and how it stands.",
            expected: "Two lists of tabs, each with one selected tab; a tree with rows; a menu button that says whether it is \
                       open; toggles that say on or off; the count as a status; the words of the page.",
        },
        |app, fixtures| {
            open(app, fixtures, "guide", GUIDE)?;
            // Two lists of tabs
            is_so(app, "sidebar-tab-thumbs", "Tab", "selected", true)?;
            let lists = app.all_by_role("TabList")?;
            check_eq(&lists.len(), &2, "lists of tabs")?;
            check(lists.iter().any(|list| list.label() == "Open documents"), "no list \"Open documents\"")?;
            is_so(app, "doc-tab-select", "Tab", "selected", true)?;
            // The other tab
            app.click("sidebar-tab-outline")?;
            app.wait_for("outline-tree")?;
            is_so(app, "sidebar-tab-outline", "Tab", "selected", true)?;
            is_so(app, "sidebar-tab-thumbs", "Tab", "selected", false)?;
            check_eq(&app.by_id("outline-tree")?.role(), &"Tree", "outline")?;
            check_eq(&app.all_by_id("outline-row")?[0].role(), &"TreeItem", "row of the outline")?;
            check_menus(app)?;
            // On and off
            is_so(app, "sidebar-toggle", "Button", "toggled", true)?;
            is_so(app, "search-toggle", "Button", "toggled", false)?;
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-bar")?;
            is_so(app, "search-toggle", "Button", "toggled", true)?;
            check_eq(&app.by_id("search-bar")?.role(), &"Search", "search bar")?;
            // The number of matches is told
            app.type_text("paragraph")?;
            app.wait_for("search-count")?;
            check_eq(&app.by_id("search-count")?.role(), &"Status", "count")?;
            app.press("Escape")?;
            // What is on the page, in words
            app.click("sidebar-tab-thumbs")?;
            app.press("Home")?;
            app.wait_for("text-layer")?;
            let text = text_layer(app)?;
            check(text.contains("Introduction") && text.contains("Purpose paragraph 1"), format!("{} letters", text.len()))
        },
    );
}

/// The two menus of the top bar.
fn check_menus(app: &mut App) -> Result {
    is_so(app, "more-button", "Button", "expanded", false)?;
    // Open, and it says so
    app.click("more-button")?;
    app.wait_for("more-menu")?;
    is_so(app, "more-button", "Button", "expanded", true)?;
    check_eq(&app.by_id("more-menu")?.role(), &"Menu", "menu")?;
    check_eq(&app.by_id("more-layout")?.role(), &"MenuItem", "item")?;
    app.press("Escape")?;
    app.wait_gone("more-menu")?;
    // One choice at most is the current one
    app.click("zoom-level")?;
    app.wait_for("choice-zoom-1.5")?;
    let choices = app.all_by_role("MenuItemRadio")?;
    check(choices.len() > 5, format!("{} choices", choices.len()))?;
    check(choices.iter().filter(|choice| choice.is("toggled")).count() <= 1, "two current choices")?;
    app.press("Escape")?;
    app.wait_gone("choice-zoom-1.5")
}

/// Presses Tab until an element has the focus.
fn tab_to(app: &mut App, id: &str) -> Result {
    // A window has fewer controls than this
    for _ in 0..80 {
        if app.by_id(id)?.is("focused") {
            return Ok(());
        }
        // One further
        app.press("Tab")?;
    }
    Err(format!("Tab never reaches {id}"))
}

fn order(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-116] the top bar is reachable with Tab in a sensible order, and Enter or Space activates the \
                   focused control",
            input: "`Style guide.docx`, open.",
            flow: "1) From the sidebar button press Tab eleven times. 2) Press Enter on \"Zoom in\" and Space on \"Zoom \
                   out\".",
            purpose: "Every control can be reached and used without a mouse.",
            expected: "Sidebar, file, previous page, page box, next page, zoom out, zoom level, zoom in, fit, search, full \
                       screen, More, in this order. The zoom grows, then shrinks.",
        },
        |app, _| {
            tab_to(app, "sidebar-toggle")?;
            let wanted = [
                "sidebar-toggle", "file-chip", "pager-previous", "pager-input", "pager-next", "zoom-out", "zoom-level",
                "zoom-in", "fit-dropdown", "search-toggle", "fullscreen-button", "more-button",
            ];
            // "Previous page" is off on the first page, and Tab passes over it
            app.click("pager-next")?;
            tab_to(app, "sidebar-toggle")?;
            // Where the focus is after each press
            let mut stops = Vec::new();
            for _ in 0..wanted.len() {
                let nodes = app.nodes()?;
                let focused = nodes.iter().find(|node| node.is("focused"));
                stops.push(focused.and_then(Node::id).unwrap_or("nothing").to_owned());
                app.press("Tab")?;
            }
            // From left to right, none left out
            check_eq(&stops, &wanted.map(str::to_owned).to_vec(), "the stops")?;
            // Enter and Space are a click
            tab_to(app, "zoom-in")?;
            let before = zoom(app)?;
            app.press("Enter")?;
            wait_zoom(app, "a larger zoom", |zoom| zoom > before)?;
            tab_to(app, "zoom-out")?;
            let larger = zoom(app)?;
            app.press("Space")?;
            wait_zoom(app, "a smaller zoom", |zoom| zoom < larger)?;
            // As it was, for the case that follows
            app.press("ControlOrMeta+1")
        },
    );
}

fn popovers(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-117] popovers close on Escape, on an outside click and after a choice, and only one is open at a \
                   time",
            input: "`Style guide.docx`, open.",
            flow: "1) Open More and click the page. 2) Open the zoom menu, then More. 3) Choose \"Status bar\", twice.",
            purpose: "A menu is never in the way.",
            expected: "Each time the menu goes; only one is open; the status bar goes and comes back.",
        },
        |app, _| {
            // A click beside it
            app.click("more-button")?;
            app.wait_for("more-menu")?;
            app.click_at("paged-viewport", 300.0, 300.0, None)?;
            app.wait_gone("more-menu")?;
            // One takes the place of the other
            app.click("zoom-level")?;
            app.wait_for("choice-zoom-1.5")?;
            app.click("more-button")?;
            app.wait_gone("choice-zoom-1.5")?;
            app.wait_for("more-menu")?;
            // The key
            app.press("Escape")?;
            app.wait_gone("more-menu")?;
            // A choice closes it
            for bars in [0, 1] {
                app.click("more-button")?;
                app.click("more-status")?;
                app.wait_gone("more-menu")?;
                check_eq(&app.count("status-bar")?, &bars, "status bars")?;
            }
            app.go_home()
        },
    );
}
