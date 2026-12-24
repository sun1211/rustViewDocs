//! Dialogs, notices and messages: password, font notice, questions about links and large files, properties, shortcuts,
//! notification cards, the banner of a changed file, a failed open beside a document, and the progress of an open.
// Ported: $SRC apps/desktop/e2e/specs/05-dialogs.spec.mjs

use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, bounds, click_named};

pub fn suites() -> Vec<Suite> {
    // The cards and the questions need an app without earlier messages
    vec![
        Suite { spec: "05-dialogs", name: "Dialogs and messages", launch: |_| Ok(Launch::default()), body: messages },
        Suite { spec: "05-dialogs", name: "Notification cards", launch: |_| Ok(Launch::default()), body: cards },
        Suite { spec: "05-dialogs", name: "Confirmation dialogs", launch: |_| Ok(limited_launch()), body: questions },
    ]
}

/// The guide is above this soft limit.
fn limited_launch() -> Launch {
    let limits = json!({ "softFileBytes": 1000, "maxFileBytes": 1_000_000 }).to_string();
    Launch { env: vec![("VIEWDOCS_E2E_LIMITS", limits)], ..Launch::default() }
}

const REPORT: &str = "Quarterly report.docx";
const GUIDE: &str = "Style guide.docx";
const PAGE: &str = "page-canvas";
/// Links that no document may open.
const SCRIPT: &str = "javascript:alert(1)";
const FILE: &str = "file:///etc/passwd";
const WEB: &str = "https://example.com/guide";
const PASSWORD: &str = "ViewDocs1";
/// Another program has written a file, and the watcher tells it.
const CHANGED: Duration = Duration::from_secs(15);

fn messages(session: &mut Session<'_>) -> Result {
    password(session);
    attempts(session);
    notice(session);
    // These two use the guide that the first of them opens
    behind(session);
    lists(session);
    repeats(session);
    // Beside an open document, and before there is one
    banner(session);
    failure(session);
    progress(session);
    Ok(())
}

/// At home, whatever a case before has left open.
fn fresh(app: &mut App) -> Result {
    app.dismiss_warnings()?;
    app.go_home()
}

/// The element that has the keyboard.
fn focused(app: &mut App) -> Result<Option<String>> {
    Ok(app.nodes()?.iter().find(|node| node.is("focused")).and_then(|node| node.id().map(str::to_owned)))
}

fn wait_focus(app: &mut App, id: &str) -> Result {
    app.wait_until(&format!("the focus on {id}"), LIMIT, |app| Ok(focused(app)?.as_deref() == Some(id)))
}

fn copy(fixtures: &Fixtures, key: &str, to: &Path) -> Result {
    let bytes = fs::read(fixtures.path(key)?).map_err(|error| error.to_string())?;
    fs::write(to, bytes).map_err(|error| error.to_string())
}

/// How many pages the document in front has.
fn pages(app: &mut App) -> Result<Value> {
    let documents = app.state("documents")?;
    // The last tab is the active one in these cases
    let list = documents["list"].as_array().and_then(|list| list.last()).ok_or("no document")?;
    Ok(list["count"].clone())
}

fn password(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-80] the password dialog is a labelled modal that takes focus, validates input, reports wrong \
                   passwords in words and opens with the right one",
            input: "`Secret.docx`.",
            flow: "1) Open it. 2) A wrong password and Enter. 3) The right one and Open. 4) Look for the password in \
                   every element, in the settings and in the log.",
            purpose: "The one secret the app ever sees.",
            expected: "A dialog \"Password required\" with the focus in a password field; Open is off while it is empty. \
                       \"Incorrect password. Try again.\" is an alert, and the field is empty and focused again. The \
                       document opens, and no trace of the password is left.",
        },
        |app, fixtures| {
            fresh(app)?;
            // It cannot be read without its password
            app.open_file(&fixtures.path("secret")?)?;
            app.wait_for("password-modal")?;
            let modal = app.by_id("password-modal")?;
            check_eq(&(modal.role(), modal.label()), &("Dialog", "Password required"), "the dialog")?;
            wait_focus(app, "password-input")?;
            check_eq(&app.by_id("password-input")?.role(), &"PasswordInput", "the field")?;
            check(app.by_id("password-open")?.is("disabled"), "Open is on while nothing is typed")?;
            // Wrong: said in words, and asked again
            app.type_text("nope")?;
            app.press("Enter")?;
            app.wait_text("password-wrong", "Incorrect password. Try again.")?;
            check_eq(&app.by_id("password-wrong")?.role(), &"Alert", "the message")?;
            wait_focus(app, "password-input")?;
            check(app.by_id("password-open")?.is("disabled"), "the wrong password is still there")?;
            // Right
            app.type_text(PASSWORD)?;
            app.click("password-open")?;
            // The file is read with it
            app.expect_document("Secret.docx")?;
            app.wait_for(PAGE)?;
            // Everything that could keep it
            let tree = app.call("ui.inspect", &Value::Null)?["nodes"].to_string();
            check(!tree.contains(PASSWORD), "an element has the password")?;
            check(!app.call("state.inspect", &Value::Null)?.to_string().contains(PASSWORD), "the state has it")?;
            check_files(app.data_dir())?;
            fresh(app)
        },
    );
}

/// No file of the app, the log among them, has the password.
fn check_files(folder: &Path) -> Result {
    for entry in fs::read_dir(folder).map_err(|error| error.to_string())?.flatten() {
        // The log has a folder of its own
        if entry.path().is_dir() {
            check_files(&entry.path())?;
            continue;
        }
        // As bytes: a database is no text
        let bytes = fs::read(entry.path()).unwrap_or_default();
        let is_there = bytes.windows(PASSWORD.len()).any(|part| part == PASSWORD.as_bytes());
        check(!is_there, format!("{} has the password", entry.path().display()))?;
    }
    Ok(())
}

fn attempts(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-81] cancelling the password dialog opens nothing and shows no error; five wrong passwords stop \
                   the attempts",
            input: "`Secret.docx`.",
            flow: "1) Open it, Cancel. 2) Open it, Escape. 3) Open it and answer wrongly until nobody asks any more. 4) \
                   \"Choose another file\", cancelled.",
            purpose: "The user may change their mind, and guessing ends.",
            expected: "No document and no error after the first two. After four wrong \
                       answers (the first of the five attempts had no password) the error says that the password is \
                       incorrect. Then the home screen.",
        },
        |app, fixtures| {
            // Asked, and answered with no
            let secret = fixtures.path("secret")?;
            for is_key in [false, true] {
                app.open_file(&secret)?;
                app.wait_for("password-modal")?;
                // The two ways to say no
                if is_key { app.press("Escape") } else { app.click("password-cancel") }?;
                app.wait_gone("password-modal")?;
                app.settle()?;
                check_eq(&(app.count("error-state")?, app.count("file-chip")?), &(0, 0), "errors and documents")?;
            }
            app.open_file(&secret)?;
            app.wait_for("password-modal")?;
            // Never more than eight, or a mistake would make this endless
            let mut asked = 0;
            while asked < 8 && app.count("password-modal")? > 0 {
                asked += 1;
                app.type_text(&format!("wrong {asked}"))?;
                app.press("Enter")?;
                // Another dialog takes the place of the one before: it says "wrong", and an empty field cannot be sent
                app.wait_until("an answer", LIMIT, |app| {
                    let is_new = app.count("password-wrong")? > 0 && app.by_id("password-open")?.is("disabled");
                    Ok(is_new || app.count("error-state")? > 0)
                })?;
                app.settle()?;
            }
            // The first of the five attempts was the one without a password
            check_eq(&asked, &4, "questions")?;
            // The fifth question never comes
            app.wait_text("error-detail", "password is incorrect")?;
            // The picker is cancelled
            app.call("platform.fake.pick", &Value::Null)?;
            app.click("error-choose")?;
            app.wait_for("empty-state")
        },
    );
}

fn notice(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-82] the font notice lists what was replaced, appears once per open, and closes with OK, Enter or \
                   Escape",
            input: "`Quarterly report.docx` with a font that is not installed; `Budget 2026.xlsx`.",
            flow: "1) Open the report, Enter. 2) Open it again, Escape. 3) Open the budget.",
            purpose: "The reader knows that the lines may break elsewhere than in Word.",
            expected: "\"1 font was replaced with similar fonts.\" with the focus on OK, for each open of the report; none \
                       for the budget.",
        },
        |app, fixtures| {
            // No document, so each open is a new one
            fresh(app)?;
            for key in ["Enter", "Escape"] {
                // Its font is not installed anywhere
                app.open_file(&fixtures.path("report")?)?;
                app.wait_for("warnings-modal")?;
                let nodes = app.nodes()?;
                let words: String = nodes.iter().map(|node| format!("{} {} ", node.label(), node.value())).collect();
                check(words.contains("Shown with some changes"), "no title")?;
                check(words.contains("1 font was replaced with similar fonts."), "the font is not named")?;
                // One key is enough
                wait_focus(app, "warnings-ok")?;
                app.press(key)?;
                app.wait_gone("warnings-modal")?;
                check_eq(&app.count("file-chip")?, &1, "file-chip")?;
            }
            // Nothing to say
            app.open_file(&fixtures.path("budget")?)?;
            app.expect_document("Budget 2026.xlsx")?;
            app.settle()?;
            check_eq(&app.count("warnings-modal")?, &0, "notices about the budget")?;
            app.go_home()
        },
    );
}

fn behind(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-83] while a dialog is open the viewer behind it ignores the keyboard, and Escape closes the \
                   dialog",
            input: "The question about the web link of `Style guide.docx`.",
            flow: "1) Click the link. 2) Press Ctrl+F, Ctrl+G, F4, Page Down, End, Ctrl+=, F11. 3) Escape.",
            purpose: "A key for the dialog never changes the document.",
            expected: "No search bar, no go-to field, the same page, the sidebar still there, no full screen. The dialog is \
                       in the middle, and Escape opens nothing.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("guide")?, GUIDE, PAGE)?;
            app.wait_for("page-link")?;
            // The question lies over the page
            click_named(app, "page-link", WEB)?;
            app.wait_for("link-modal")?;
            let (page, wishes) = (app.text_of("status-left")?, app.full_screen_wishes()?);
            for key in ["ControlOrMeta+f", "ControlOrMeta+g", "F4", "PageDown", "End", "ControlOrMeta+=", "F11"] {
                app.press(key)?;
            }
            app.settle()?;
            // Each key would have changed one of these
            check_eq(&(app.count("search-bar")?, app.count("goto-popover")?), &(0, 0), "bars and fields")?;
            check_eq(&(app.text_of("status-left")?, app.count("sidebar")?), &(page, 1), "page and sidebar")?;
            check_eq(&app.full_screen_wishes()?, &wishes, "full screen")?;
            // In the middle; the scrim around it takes the clicks
            let window = app.window()?;
            let side = |index: usize| window["size"][index].as_f64().unwrap_or_default();
            let [left, top, width, height] = bounds(&app.by_id("link-modal")?)?;
            check((left + width / 2.0 - side(0) / 2.0).abs() < 4.0, format!("{left}, {width} wide"))?;
            check((top + height / 2.0 - side(1) / 2.0).abs() < 60.0, format!("{top}, {height} high"))?;
            // Declined
            let links = app.opened_links()?;
            app.press("Escape")?;
            app.wait_gone("link-modal")?;
            check_eq(&app.opened_links()?, &links, "opened links")?;
            // Nothing else came in its place
            for modal in ["password-modal", "large-file-modal", "warnings-modal", "info-modal", "shortcuts-modal"] {
                check_eq(&app.count(modal)?, &0, modal)?;
            }
            Ok(())
        },
    );
}

fn lists(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-84] the shortcut list and the properties dialog open from the menu and the file chip and close \
                   with Escape or their button",
            input: "`Style guide.docx`, open.",
            flow: "1) More, Keyboard shortcuts, its button. 2) More, Properties, its button. 3) The file chip, Escape.",
            purpose: "Every key can be looked up.",
            expected: "The list names the 16 actions and their keys; each dialog closes.",
        },
        |app, _| {
            // From the menu, closed with its button
            app.click("more-button")?;
            app.click("more-shortcuts")?;
            app.wait_for("shortcuts-modal")?;
            let nodes = app.nodes()?;
            let words: String = nodes.iter().map(|node| format!("{} {} ", node.label(), node.value())).collect();
            // The names, and three of the keys
            let names = "Keyboard shortcuts|Open a file|Search|Go to|Zoom in or out|Actual size|Fit width|Fit page|\
                         Show or hide the sidebar|Full screen|Present|Show or hide notes|Slide grid|Copy the selection|\
                         Close or exit|Ctrl/⌘ F|F11|Esc";
            for expected in names.split('|') {
                check(words.contains(expected), format!("no \"{expected}\""))?;
            }
            // Closed with its own button
            app.click("shortcuts-done")?;
            app.wait_gone("shortcuts-modal")?;
            // The other one, from the same menu
            app.click("more-button")?;
            app.click("more-properties")?;
            app.wait_for("info-modal")?;
            app.click("info-done")?;
            app.wait_gone("info-modal")?;
            // From the name of the file, closed with the key
            app.click("file-chip")?;
            app.wait_for("info-modal")?;
            app.press("Escape")?;
            app.wait_gone("info-modal")
        },
    );
}

fn repeats(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-85] a notification says what happened, sits above the status bar, disappears by itself, and a \
                   repeat folds into the same card",
            input: "The script link and the file link of `Style guide.docx`.",
            flow: "1) Click the one, then the other. 2) Wait.",
            purpose: "Messages neither pile up nor stay.",
            expected: "An alert above the status bar; the second one makes it \"×2\"; it goes after some seconds.",
        },
        |app, _| {
            click_named(app, "page-link", SCRIPT)?;
            app.wait_for("toast")?;
            check_eq(&app.by_id("toast")?.role(), &"Alert", "the card")?;
            // It hides nothing of the bar
            let [_, top, _, height] = bounds(&app.by_id("toast")?)?;
            let [_, status, ..] = bounds(&app.by_id("status-bar")?)?;
            check(top + height <= status + 1.0, format!("{} below {status}", top + height))?;
            // The same message about another link
            click_named(app, "page-link", FILE)?;
            app.wait_text("toast-count", "×2")?;
            check_eq(&app.count("toast")?, &1, "cards")?;
            // Nobody has to close it
            app.wait_until("the card goes", Duration::from_secs(12), |app| Ok(app.count("toast")? == 0))
        },
    );
}

fn banner(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-86] the changed-on-disk banner offers Reload, can be dismissed, and comes back when the file \
                   changes again",
            input: "`Banner.docx`: the report, then the review draft, then the report, then the draft.",
            flow: "1) Open it and change it. 2) Dismiss. 3) Change it twice. 4) Reload.",
            purpose: "The reader decides which version is on screen.",
            expected: "The banner has text and \"Reload\"; the pages stay until Reload, which shows the newest version.",
        },
        |app, fixtures| {
            fresh(app)?;
            let live = fixtures.path("report")?.with_file_name("Banner.docx");
            copy(fixtures, "report", &live)?;
            // The first version
            app.open_and_wait(&live, "Banner.docx", PAGE)?;
            let first = pages(app)?;
            let wait_banner = |app: &mut App| app.wait_until("the banner", CHANGED, |app| Ok(app.count("banner")? == 1));
            // Changed once
            copy(fixtures, "features", &live)?;
            wait_banner(app)?;
            app.wait_text("banner", "This file changed on disk.")?;
            check_eq(&(app.by_id("banner-action")?.label(), pages(app)?), &("Reload", first.clone()), "action and pages")?;
            app.click("banner-dismiss")?;
            app.wait_gone("banner")?;
            check_eq(&pages(app)?, &first, "pages after Dismiss")?;
            // And again
            copy(fixtures, "report", &live)?;
            wait_banner(app)?;
            copy(fixtures, "features", &live)?;
            // The newest one is wanted
            app.click("banner-action")?;
            app.wait_until("the new version", CHANGED, |app| Ok(pages(app)? != first))?;
            fresh(app)
        },
    );
}

fn failure(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-87] a file that fails to open next to an open document is a message, and the open document stays",
            input: "`Quarterly report.docx` and `Broken.docx`.",
            flow: "1) Open the report. 2) Open the broken file.",
            purpose: "One bad file does not take the reader away from a good one.",
            expected: "A card with the headline and the reason; the report is still in front and there is no error screen.",
        },
        |app, fixtures| {
            // A good file first
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            app.open_file(&fixtures.path("broken")?)?;
            // A card in the corner says why
            app.wait_for("toast")?;
            check_eq(&app.text_of("toast-title")?, &"This file can't be opened.".to_owned(), "headline")?;
            check(app.text_of("toast-message")?.contains("can't be opened"), app.text_of("toast-message")?)?;
            // The reader stays where they were
            check(app.text_of("file-chip")?.contains(REPORT), "another document is in front")?;
            check_eq(&app.count("error-state")?, &0, "error-state")?;
            app.go_home()
        },
    );
}

fn progress(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-88] a large file shows progress while it opens: the loading bar and the page-shaped skeleton",
            input: "`Tall sheet.xlsx` with 200,000 rows.",
            flow: "1) Open it and look at the window meanwhile. 2) Wait for the cells.",
            purpose: "The app is seen to work.",
            expected: "A progress bar 4 px high, drawn with the colours of the brand, and an empty page. Both are gone when \
                       the cells are there.",
        },
        |app, fixtures| {
            fresh(app)?;
            // Large enough to be seen loading
            app.open_file(&fixtures.path("tall")?)?;
            // Asked without a pause: it takes a moment only
            app.wait_for("loading-bar")?;
            let bar = app.by_id("loading-bar")?;
            check_eq(&(bar.role(), bounds(&bar)?[3]), &("ProgressIndicator", 4.0), "the bar")?;
            check_eq(&app.count("opening-skeleton")?, &1, "opening-skeleton")?;
            // The document takes its place
            app.expect_document("Tall sheet.xlsx")?;
            app.wait_until("the cells", CHANGED, |app| Ok(app.count("sheet-scroll")? == 1))?;
            check_eq(&(app.count("loading-bar")?, app.count("opening-skeleton")?), &(0, 0), "progress")?;
            app.go_home()
        },
    );
}

fn cards(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "[F-DESK-177] a notification card has its parts (tone badge, message, close, countdown), pauses under the \
                   pointer, closes on request, and Try again folds into the same card",
            input: "The script link of `Style guide.docx`; `Broken.docx`.",
            flow: "1) Click the link, rest the pointer on the card for 7 seconds, and take it away. 2) Click the link and \
                   close the card. 3) Open the broken file and click \"Try again\".",
            purpose: "A message never goes while it is being read.",
            expected: "The card stays under the pointer although its time is 6 seconds, and goes afterwards. The close \
                       button takes it away at once. The error card has a title and \"Try again\"; the same error again is \
                       \"×2\" on the same card.",
        },
        |app, fixtures| {
            fresh(app)?;
            // Its links are refused with a message
            app.open_and_wait(&fixtures.path("guide")?, GUIDE, PAGE)?;
            app.wait_for("page-link")?;
            click_named(app, "page-link", SCRIPT)?;
            app.wait_for("toast")?;
            check_eq(&(app.count("toast-close")?, app.count("toast-action")?), &(1, 0), "close and action")?;
            // Longer than its time: the pause is what is tested
            app.hover("toast")?;
            thread::sleep(Duration::from_secs(7));
            check_eq(&app.count("toast")?, &1, "cards under the pointer")?;
            app.move_mouse(8.0, 400.0)?;
            app.wait_until("the card goes", Duration::from_secs(12), |app| Ok(app.count("toast")? == 0))?;
            // Closed by hand
            click_named(app, "page-link", SCRIPT)?;
            app.wait_for("toast")?;
            app.click("toast-close")?;
            app.wait_gone("toast")?;
            // An error is said at once, and offers a way on
            app.open_file(&fixtures.path("broken")?)?;
            app.wait_for("toast")?;
            check_eq(&app.by_id("toast")?.role(), &"Alert", "the card")?;
            let said = (app.text_of("toast-title")?, app.text_of("toast-action")?);
            check_eq(&said, &("This file can't be opened.".to_owned(), "Try again".to_owned()), "title and action")?;
            // It fails again in the same way
            app.click("toast-action")?;
            app.wait_text("toast-count", "×2")?;
            check_eq(&app.count("toast")?, &1, "cards")?;
            app.click("toast-close")?;
            app.go_home()
        },
    );
    Ok(())
}

fn questions(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "[F-DESK-176] the large-file and link questions follow the design: tone badge, one sentence, the subject \
                   in a box, a hint, the safe button focused",
            input: "`Style guide.docx` with a soft limit of 1,000 bytes, and its web link.",
            flow: "1) Open the guide, Enter. 2) Click the link, Enter.",
            purpose: "Enter never does something risky.",
            expected: "The first question has a warning badge, name and size, and the focus on \"Open anyway\": it opens. The \
                       second has an info badge, the address, and the focus on Cancel: nothing opens.",
        },
        |app, fixtures| {
            // First the question about the size
            app.open_file(&fixtures.path("guide")?)?;
            app.wait_for("large-file-modal")?;
            let head = (app.by_id("modal-badge")?.label().to_owned(), app.text_of("modal-title")?);
            check_eq(&head, &("warning".to_owned(), "Large file".to_owned()), "badge and title")?;
            let size = app.text_of("large-file-size")?;
            check_eq(&app.text_of("large-file-name")?, &GUIDE.to_owned(), "name")?;
            check(size.ends_with(" KB") && size.starts_with(|digit: char| digit.is_ascii_digit()), size)?;
            check_eq(&app.count("confirm-hint")?, &1, "hints")?;
            // What the buttons say, not only yes and no
            let buttons = (app.text_of("large-cancel")?, app.text_of("large-open")?);
            check_eq(&buttons, &("Cancel".to_owned(), "Open anyway".to_owned()), "buttons")?;
            // Opening is only slow
            wait_focus(app, "large-open")?;
            app.press("Enter")?;
            app.expect_document(GUIDE)?;
            app.dismiss_warnings()?;
            // Leaving the document is the risky choice
            app.wait_for("page-link")?;
            click_named(app, "page-link", WEB)?;
            app.wait_for("link-modal")?;
            check_eq(&app.by_id("modal-badge")?.label(), &"info", "badge")?;
            check_eq(&(app.text_of("link-url")?, app.count("confirm-hint")?), &(WEB.to_owned(), 1), "address and hint")?;
            // So Enter does nothing risky
            wait_focus(app, "link-cancel")?;
            app.press("Enter")?;
            app.wait_gone("link-modal")?;
            check_eq(&(app.opened_links()?.len(), app.count("toast")?), &(0, 0), "opened links and cards")?;
            app.go_home()
        },
    );
    Ok(())
}
