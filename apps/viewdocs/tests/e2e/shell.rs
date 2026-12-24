//! The app shell: home screen, files dragged and dropped, every text and data format, the title of the window, several
//! documents, recent files, the menu, and what is kept when the app ends and starts again.
// Ported: $SRC apps/desktop/e2e/specs/01-shell.spec.mjs

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use vd_e2e_client::{App, Case, Fixtures, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, cycle_more, type_page};

pub fn suites() -> Vec<Suite> {
    // The second suite starts the app again, so it has one of its own
    vec![
        Suite { spec: "01-shell", name: "App shell", launch: |_| Ok(Launch::default()), body: shell },
        Suite { spec: "01-shell", name: "Launch and restart", launch: |_| Ok(Launch::default()), body: restart },
        Suite { spec: "01-shell", name: "Size limits", launch: |_| Ok(limited()), body: limits },
    ]
}

/// Limits that small files exceed.
fn limited() -> Launch {
    let limits = json!({ "softFileBytes": 1000, "maxFileBytes": 6000 }).to_string();
    Launch { env: vec![("VIEWDOCS_E2E_LIMITS", limits)], ..Launch::default() }
}

const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
const DECK: &str = "Pitch deck.pptx";
const NOTES: &str = "Notes.txt";
const PAGE: &str = "page-canvas";
/// The cells of a workbook.
const GRID: &str = "sheet-scroll";

fn shell(session: &mut Session<'_>) -> Result {
    // The first case needs an app that has opened nothing yet
    home(session);
    drops(session);
    formats(session);
    // Each case leaves the home screen behind
    documents(session);
    recents(session);
    // What goes wrong, and what the window does by itself
    problems(session);
    crash(session);
    changed(session);
    full_screen(session);
    menu(session);
    Ok(())
}

fn restart(session: &mut Session<'_>) -> Result {
    settings(session);
    arguments(session);
    Ok(())
}

fn wait_title(app: &mut App, title: &str) -> Result {
    app.wait_until(&format!("the title {title}"), LIMIT, |app| Ok(app.window()?["title"] == json!(title)))
}

fn names(app: &mut App, id: &str) -> Result<Vec<String>> {
    Ok(app.all_by_id(id)?.iter().map(|node| node.label().to_owned()).collect())
}

/// Clicks the entry whose name has this part.
fn click_part(app: &mut App, id: &str, part: &str) -> Result {
    let names = names(app, id)?;
    let nth = names.iter().position(|name| name.contains(part)).ok_or_else(|| format!("no {part} in {names:?}"))?;
    app.click_nth(id, nth)
}

fn home(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-01] the home screen has the drop zone, the formats, an Open button and nothing else",
            input: "None; the first start with a new data folder.",
            flow: "1) Start. 2) Read every element of the window and its title.",
            purpose: "The home screen is quiet: no advertising, and no tools that need a document.",
            expected: "Drop zone, \"Open file\", Word, Excel and PowerPoint among the formats. No recent list, page \
                       field, More or search button; none of the words upgrade, cloud, sign in, premium, assistant, \
                       share. The title is \"ViewDocs\".",
        },
        |app, _| {
            // The way in: a button and the formats
            app.wait_for("empty-state")?;
            check(app.text_of("open-file-button")?.contains("Open file"), "the button")?;
            let formats = ["format-word", "format-sheet", "format-slides"].map(|id| app.text_of(id));
            let formats = formats.into_iter().collect::<Result<Vec<_>>>()?;
            check_eq(&formats, &["Word", "Excel", "PowerPoint"].map(str::to_owned).to_vec(), "formats")?;
            // Nothing of a document, and nothing remembered
            for id in ["recent-list", "pager-input", "more-button", "search-toggle"] {
                check_eq(&app.count(id)?, &0, id)?;
            }
            let words = |node: &Node| format!("{} {}", node.label(), node.value()).to_lowercase();
            let text: String = app.nodes()?.iter().map(words).collect();
            // A viewer sells nothing and asks for no account
            for banned in ["upgrade", "cloud", "sign in", "premium", "assistant", "share"] {
                check(!text.contains(banned), format!("\"{banned}\" is on the home screen"))?;
            }
            // No document has given its name
            wait_title(app, "ViewDocs")
        },
    );
}

fn drops(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-02] dragging files over the window highlights the drop zone and leaving removes it",
            input: "`Notes.txt`, held over the window.",
            flow: "1) Hold the file over the window. 2) Take it away.",
            purpose: "The window says that it takes the file before it is let go.",
            expected: "The drop zone says \"Release to open\" and has another colour; both are gone afterwards. Dragged \
                       text never reaches the app as a file: the window system sends it as something else.",
        },
        |app, fixtures| {
            // How it looks before
            let (hint, colour) = (app.text_of("state-text")?, app.pixel_at("drop-zone", 12.0, 12.0)?);
            app.drag_over(&[&fixtures.path("text")?])?;
            app.wait_until("the hint", LIMIT, |app| Ok(app.text_of("state-text")?.contains("Release to open")))?;
            check(app.pixel_at("drop-zone", 12.0, 12.0)? != colour, "the zone looks the same")?;
            // The home screen has the zone itself, so there is no veil
            check_eq(&app.count("drop-veil")?, &0, "drop-veil")?;
            // Taken away without letting go
            app.drag_leave()?;
            app.wait_until("the usual hint", LIMIT, |app| Ok(app.text_of("state-text")? == hint))?;
            check_eq(&app.pixel_at("drop-zone", 12.0, 12.0)?, &colour, "the zone")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-03] dropping a file opens it, and a drop over an open document shows the veil first",
            input: "`Quarterly report.docx`, `Notes.txt` and a path that ends in `.exe`.",
            flow: "1) Drop the report. 2) Hold the notes over it. 3) Drop them. 4) Drop the `.exe`.",
            purpose: "Opening files by drag and drop, at home and beside a document.",
            expected: "The report shows a page. The veil shows while the notes are held and goes with the drop; the notes \
                       are in front. The `.exe` changes nothing.",
        },
        |app, fixtures| {
            // On the home screen
            app.drop_files(&[&fixtures.path("report")?])?;
            app.expect_document(REPORT)?;
            app.wait_for(PAGE)?;
            app.dismiss_warnings()?;
            // Beside a document
            let notes = fixtures.path("text")?;
            app.drag_over(&[&notes])?;
            app.wait_for("drop-veil")?;
            app.drop_files(&[&notes])?;
            app.expect_document(NOTES)?;
            app.wait_gone("drop-veil")?;
            app.dismiss_warnings()?;
            // Its ending says that it is no document
            app.drop_files(&[&notes.with_file_name("does-not-exist.exe")])?;
            app.settle()?;
            check(app.text_of("file-chip")?.contains(NOTES), "another document")?;
            check_eq(&(app.count("doc-tab-select")?, app.count("toast")?), &(2, 0), "tabs and cards")?;
            app.go_home()
        },
    );
}

/// Opens the file, and checks that it is shown as a sheet or as pages.
fn check_kind(app: &mut App, fixtures: &Fixtures, key: &str, name: &str, is_sheet: bool) -> Result {
    app.open_and_wait(&fixtures.path(key)?, name, if is_sheet { GRID } else { PAGE })?;
    // The bar of the cells or the field with the page number, never both
    let shown = (app.count("cell-address")?, app.count("pager-input")?);
    check_eq(&shown, &if is_sheet { (1, 0) } else { (0, 1) }, name)?;
    app.go_home()
}

fn formats(session: &mut Session<'_>) {
    session.test(
        Case {
            // By their ending
            name: "[F-DESK-04] every supported text and data format opens in the right viewer",
            input: "`Notes.txt`, `Readme.md`, `Page.html`, `Memo.rtf`, `Data.csv`, `Data.tsv`.",
            flow: "Open each one and close it.",
            purpose: "Texts are read as pages, tables as sheets.",
            expected: "The first four have a page field and no cell bar; the two tables the other way round.",
        },
        |app, fixtures| {
            let texts = [("text", NOTES), ("markdown", "Readme.md"), ("html", "Page.html"), ("rtf", "Memo.rtf")];
            // Texts have pages
            for (key, name) in texts {
                check_kind(app, fixtures, key, name, false)?;
            }
            // Tables have cells
            for (key, name) in [("csv", "Data.csv"), ("tsv", "Data.tsv")] {
                check_kind(app, fixtures, key, name, true)?;
            }
            Ok(())
        },
    );
    session.test(
        Case {
            // By what is inside
            name: "[F-DESK-05] a file is routed by its content, not its extension",
            input: "`Actually a workbook.docx`: a workbook with the name of a text.",
            flow: "Open it.",
            purpose: "A wrong ending must not keep a good file from being read.",
            expected: "It is shown as a sheet, with the cell bar.",
        },
        |app, fixtures| check_kind(app, fixtures, "renamed", "Actually a workbook.docx", true),
    );
}

/// Three files, the last one in front.
fn open_three(app: &mut App, fixtures: &Fixtures) -> Result {
    app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
    app.open_and_wait(&fixtures.path("budget")?, BUDGET, GRID)?;
    app.open_and_wait(&fixtures.path("deck")?, DECK, PAGE)
}

fn documents(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-06] the window title follows the open document",
            input: "`Quarterly report.docx` and `Budget 2026.xlsx`.",
            flow: "1) Open the report. 2) Open the budget. 3) Close both.",
            purpose: "The task bar shows which document a window has.",
            expected: "\"<name> – ViewDocs\" for the one in front, \"ViewDocs\" at home.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            // The first one names the window
            wait_title(app, "Quarterly report.docx – ViewDocs")?;
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, GRID)?;
            // The newer one is in front
            wait_title(app, "Budget 2026.xlsx – ViewDocs")?;
            app.go_home()?;
            wait_title(app, "ViewDocs")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-07] several documents can be open: switch from the properties dialog, and closing one selects \
                   the tab that slides into its place",
            input: "`Quarterly report.docx`, `Budget 2026.xlsx`, `Pitch deck.pptx`.",
            flow: "1) Open all three. 2) Open the properties and choose the report. 3) Close it there.",
            purpose: "The dialog is a second way between documents.",
            expected: "The dialog lists the other two. The report comes to the front with its page field; after closing \
                       it, its right neighbour, the budget, is in front.",
        },
        |app, fixtures| {
            open_three(app, fixtures)?;
            app.click("file-chip")?;
            app.wait_for("open-file-item")?;
            check_eq(&names(app, "open-file-item")?, &vec![REPORT.to_owned(), BUDGET.to_owned()], "other files")?;
            // Chosen by its name
            click_part(app, "open-file-item", "Quarterly")?;
            app.expect_document(REPORT)?;
            check_eq(&app.count("pager-input")?, &1, "pager-input")?;
            // The dialog may have closed with the choice
            app.settle()?;
            app.click("file-chip")?;
            // Its right neighbour takes over
            app.click("info-close-file")?;
            app.expect_document(BUDGET)?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-DESK-08] opening a file that was already open again does not break the view",
            input: "`Quarterly report.docx`, twice.",
            flow: "1) Open it and go to page 3. 2) Open it again. 3) Go back to the first tab.",
            purpose: "Each open is a document with a place of its own.",
            expected: "The second one starts at page 1; the first one is still at page 3.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            // A place in the first one
            type_page(app, "3")?;
            app.expect_page(3)?;
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            app.wait_until("two tabs", LIMIT, |app| Ok(app.count("doc-tab-select")? == 2))?;
            app.expect_page(1)?;
            // The first one has kept its place
            // Back by its tab
            app.click_nth("doc-tab-select", 0)?;
            app.expect_page(3)?;
            app.go_home()
        },
    );
}

fn recents(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-09] the home screen lists recent files newest first (five at most), reopens one, and clears \
                   the list",
            input: "The report, the budget, the deck, `Notes.txt`, `Data.csv` and `Readme.md`.",
            flow: "1) Open all six in turn. 2) Go home. 3) Click `Data.csv`. 4) Go home and clear the list.",
            purpose: "The way back to what was read before.",
            expected: "Five entries: `Readme.md` first with \"Today\", `Data.csv` second, no report. The click opens the \
                       file. After clearing there is no list.",
        },
        |app, fixtures| {
            // Six files, one more than the list holds
            open_three(app, fixtures)?;
            for (key, name, element) in [("text", NOTES, PAGE), ("csv", "Data.csv", GRID), ("markdown", "Readme.md", PAGE)] {
                app.open_and_wait(&fixtures.path(key)?, name, element)?;
            }
            app.go_home()?;
            // A name and a day in each row
            let rows = app.all_by_id("recent-item")?;
            let listed: Vec<String> = rows.iter().map(|row| format!("{} {}", row.label(), row.description())).collect();
            check_eq(&listed.len(), &5, "recent files")?;
            check(listed[0].contains("Readme.md") && listed[0].contains("Today"), listed[0].clone())?;
            check(listed[1].contains("Data.csv"), listed[1].clone())?;
            check(!listed.iter().any(|row| row.contains("Quarterly")), format!("{listed:?}"))?;
            // It opens from the list alone
            click_part(app, "recent-item", "Data.csv")?;
            app.expect_document("Data.csv")?;
            app.go_home()?;
            // The list goes at once
            app.click("clear-recents")?;
            app.wait_gone("recent-list")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-10] a recent file whose file was deleted reports that it cannot be found",
            input: "`Temporary.txt`, made and deleted by the test.",
            flow: "1) Open it and go home. 2) Delete it. 3) Click it in the list. 4) \"Choose another file\", cancelled.",
            purpose: "The list may name files that are gone.",
            expected: "The error says that the file can't be found. The cancelled picker leaves a clean home screen.",
        },
        |app, fixtures| {
            let copy = fixtures.path("text")?.with_file_name("Temporary.txt");
            fs::write(&copy, "short lived").map_err(|error| error.to_string())?;
            app.open_and_wait(&copy, "Temporary.txt", PAGE)?;
            app.go_home()?;
            // Gone behind the back of the app
            fs::remove_file(&copy).map_err(|error| error.to_string())?;
            click_part(app, "recent-item", "Temporary.txt")?;
            app.wait_text("error-detail", "can't be found")?;
            // The picker is cancelled
            app.call("platform.fake.pick", &Value::Null)?;
            app.click("error-choose")?;
            app.wait_for("empty-state")?;
            check_eq(&app.count("error-state")?, &0, "error-state")
        },
    );
}

fn menu(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-15] the application menu offers Open, and choosing it opens the scripted file",
            input: "`Notes.txt`, the answer of the picker.",
            flow: "1) Read the menu that the app gave the system. 2) Choose File > Open….",
            purpose: "The menu does what the keys do.",
            expected: "Menus File, Edit, View and Window. \"Open…\" has a shortcut with O, and opens the file.",
        },
        |app, fixtures| {
            let menus = app.call("platform.fake.menu", &Value::Null)?;
            let menus = menus.as_array().ok_or("no menu")?;
            // The names that a person sees
            for label in ["File", "Edit", "View", "Window"] {
                check(menus.iter().any(|menu| menu["label"] == json!(label)), format!("no menu {label}: {menus:?}"))?;
            }
            // The entry with its key
            let file = menus.iter().find(|menu| menu["label"] == json!("File")).ok_or("no menu File")?;
            let items = file["items"].as_array().ok_or("no items")?;
            let open = items.iter().find(|item| item["label"] == json!("Open…")).ok_or(format!("{items:?}"))?;
            check(open["accelerator"].as_str().is_some_and(|keys| keys.ends_with("+O")), open.to_string())?;
            // Chosen as the system tells it
            app.pick(&[&fixtures.path("text")?])?;
            app.call("platform.fake.menuClick", &json!({ "id": open["id"] }))?;
            app.expect_document(NOTES)?;
            app.go_home()
        },
    );
}

fn settings(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-16] settings and recent files survive quitting and reopening the app",
            input: "`Quarterly report.docx`, `Budget 2026.xlsx`; a light system.",
            flow: "1) Open the report, choose the dark theme, close the sidebar with F4. 2) Open the budget. 3) Quit and \
                   start with the same data folder. 4) Click the report in the list.",
            purpose: "Choices are made once.",
            expected: "The app is dark on a light system, lists the budget and then the report, opens the report from the \
                       list, and its sidebar is closed.",
        },
        |app, fixtures| {
            // Three choices: the theme, the sidebar and the files
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            cycle_more(app, "theme", "Dark")?;
            // Open until now
            app.wait_for("sidebar")?;
            app.press("F4")?;
            app.wait_gone("sidebar")?;
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, GRID)?;
            app.relaunch(&Launch::default())?;
            app.wait_for("recent-item")?;
            check_eq(&app.state("settings")?["appTheme"], &json!("dark"), "theme")?;
            // Drawn as well as saved
            let corner = app.pixel_at("empty-state", 4.0, 4.0)?;
            check(corner.iter().all(|channel| *channel < 80), format!("not dark: {corner:?}"))?;
            check_eq(&names(app, "recent-item")?, &vec![BUDGET.to_owned(), REPORT.to_owned()], "recent files")?;
            // It opens without its sidebar
            click_part(app, "recent-item", "Quarterly")?;
            app.expect_document(REPORT)?;
            app.wait_for(PAGE)?;
            app.dismiss_warnings()?;
            check_eq(&app.count("sidebar")?, &0, "sidebar")?;
            app.go_home()
        },
    );
}

fn arguments(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-17] a document passed on the command line opens at startup",
            input: "`Budget 2026.xlsx`; then the report, `Notes.txt`, a relative path and an `.exe`.",
            flow: "1) Start with the budget. 2) Start with the four others.",
            purpose: "\"Open with\" and a double click start the app like this.",
            expected: "The budget shows its cells. Then the notes are in front, the last good argument, and the report is \
                       the only other document.",
        },
        |app, fixtures| {
            let text = |path: &Path| path.display().to_string();
            // One good file
            let budget = text(&fixtures.path("budget")?);
            app.relaunch(&Launch { args: vec![budget], ..Launch::default() })?;
            app.expect_document(BUDGET)?;
            app.wait_for(GRID)?;
            // Two of these are no documents
            let notes = fixtures.path("text")?;
            let program = text(&notes.with_file_name("readme.exe"));
            let args = vec![text(&fixtures.path("report")?), text(&notes), "relative/not-opened.docx".to_owned(), program];
            // The last good one is in front
            app.relaunch(&Launch { args, ..Launch::default() })?;
            app.expect_document(NOTES)?;
            app.dismiss_warnings()?;
            check_eq(&names(app, "doc-tab-select")?, &vec![REPORT.to_owned(), NOTES.to_owned()], "documents")
        },
    );
}

fn problems(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-11] a file the viewer cannot read shows one clear message per kind of problem",
            input: "`Broken.docx`, `Empty.docx`, `Old deck.ppt` and `Notes.txt`.",
            flow: "1) Open the first three in turn. 2) Try the last one again. 3) Open the notes.",
            purpose: "The reader learns what is wrong and what helps.",
            expected: "The same headline each time; for the first two that this is no file of its type, for the third the old \
                       format and what to do, also when tried again. The notes take the message away.",
        },
        |app, fixtures| {
            let old = "old binary";
            // Neither holds a document, so the ending is all there is to name
            let foreign = "This file type can't be opened (docx).";
            // The message of the file before looks the same, so its number is compared
            let number = |app: &mut App| Ok::<_, String>(app.state("documents")?["failure"].as_u64());
            let mut last = None;
            for (key, says) in [("broken", foreign), ("empty", foreign), ("legacy", old)] {
                app.open_file(&fixtures.path(key)?)?;
                app.wait_until(&format!("the failure of {key}"), LIMIT, |app| {
                    Ok(number(app)?.is_some_and(|number| Some(number) != last))
                })?;
                last = number(app)?;
                // Drawn a frame later
                app.wait_text("error-detail", says)?;
                check_eq(&app.text_of("state-title")?, &"This file can't be opened.".to_owned(), key)?;
            }
            check(app.text_of("error-detail")?.contains("Save it in the current format"), "no way out is named")?;
            // It fails in the same way
            app.click("error-retry")?;
            app.wait_until("another failure", LIMIT, |app| {
                Ok(number(app)?.is_some_and(|number| Some(number) != last))
            })?;
            app.wait_text("error-detail", old)?;
            // A good file takes the message away
            app.open_and_wait(&fixtures.path("text")?, NOTES, PAGE)?;
            check_eq(&app.count("error-state")?, &0, "error-state")?;
            app.go_home()
        },
    );
}

fn crash(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-12] the engine process can crash and the app recovers",
            input: "`Quarterly report.docx`, open.",
            flow: "1) Kill the engine. 2) Wait for the home screen. 3) Open the report again.",
            purpose: "A document can crash the engine, never the app.",
            expected: "No page is left on screen; the report opens and is drawn again.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            // As a document would make it crash
            app.kill_engine()?;
            app.wait_until("the home screen", LIMIT * 4, |app| {
                Ok(app.count("empty-state")? == 1 && app.state("engine")? == json!("Ready"))
            })?;
            // Nothing of the old document
            check_eq(&(app.count("file-chip")?, app.count(PAGE)?), &(0, 0), "documents and pages")?;
            // The new engine reads the same file
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            app.go_home()
        },
    );
}

fn changed(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-13] a file that changes on disk shows a banner; Reload shows the new content",
            input: "`Live.docx`: the report (8 pages), later `Review draft.docx`.",
            flow: "1) Open it. 2) Write the draft over it. 3) Click Reload.",
            purpose: "Nothing on screen is replaced without asking.",
            expected: "The banner says that the file changed, and the document still has 8 pages. After Reload it has another \
                       number, and the banner is gone.",
        },
        |app, fixtures| {
            let write = |from: &str, to: &Path| {
                let bytes = fs::read(fixtures.path(from)?).map_err(|error| error.to_string())?;
                fs::write(to, bytes).map_err(|error| error.to_string())
            };
            let live = fixtures.path("report")?.with_file_name("Live.docx");
            write("report", &live)?;
            // Eight pages
            app.open_and_wait(&live, "Live.docx", PAGE)?;
            let count = |app: &mut App| Ok::<_, String>(app.state("documents")?["list"][0]["count"].clone());
            let before = count(app)?;
            // Another program saves the file
            write("features", &live)?;
            app.wait_until("the banner", LIMIT * 3, |app| Ok(app.count("banner")? == 1))?;
            // The old pages stay until the reader asks
            app.wait_text("banner", "This file changed on disk.")?;
            check_eq(&count(app)?, &before, "pages before Reload")?;
            // Asked for
            app.click("banner-action")?;
            app.wait_until("the new pages", LIMIT * 3, |app| Ok(count(app)? != before))?;
            app.wait_gone("banner")?;
            app.dismiss_warnings()?;
            app.go_home()
        },
    );
}

fn full_screen(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-14] full screen toggles from F11 and from the top-bar button",
            input: "`Quarterly report.docx`; what the app asks of the window is recorded, not carried out.",
            flow: "1) Press F11 twice. 2) Click the button in the bar twice.",
            purpose: "Reading without anything around the page.",
            expected: "On, off, on, off.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("report")?, REPORT, PAGE)?;
            let before = app.full_screen_wishes()?.len();
            for _ in 0..2 {
                // On and off with the key
                app.press("F11")?;
            }
            for _ in 0..2 {
                // And with the button
                app.click("fullscreen-button")?;
            }
            // Only what this case asked for
            app.settle()?;
            check_eq(&app.full_screen_wishes()?[before..].to_vec(), &vec![true, false, true, false], "full screen")?;
            app.go_home()
        },
    );
}

fn limits(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "[F-DESK-18] a file above the soft limit asks first: Cancel opens nothing, Open anyway opens it",
            input: "The report (4,818 bytes) with a soft limit of 1,000 bytes.",
            flow: "1) Open it and cancel. 2) Open it and click \"Open anyway\".",
            purpose: "A large file is slow; the reader decides.",
            expected: "The question names the size. Cancelling is no error and opens nothing; the button opens the report.",
        },
        |app, fixtures| {
            // The question comes before anything is read
            app.open_file(&fixtures.path("report")?)?;
            app.wait_for("large-file-modal")?;
            check(app.text_of("large-file-size")?.contains("4.7 KB"), app.text_of("large-file-size")?)?;
            // No is an answer, not an error
            app.click("large-cancel")?;
            app.wait_gone("large-file-modal")?;
            app.settle()?;
            check_eq(&(app.count("file-chip")?, app.count("error-state")?), &(0, 0), "documents and errors")?;
            // The second time it opens
            app.open_file(&fixtures.path("report")?)?;
            app.wait_for("large-file-modal")?;
            // Yes
            app.click("large-open")?;
            app.expect_document(REPORT)?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-DESK-19] a file above the hard limit is refused with the limit in the message",
            input: "The budget (7.5 KB) with a hard limit of 6,000 bytes.",
            flow: "Open it.",
            purpose: "What cannot be opened is said at once.",
            expected: "The error names the limit, 5.9 KB. Nobody is asked.",
        },
        |app, fixtures| {
            // Above both limits
            app.open_file(&fixtures.path("budget")?)?;
            app.wait_text("error-detail", "larger than this device can open (limit 5.9 KB)")?;
            check_eq(&app.count("large-file-modal")?, &0, "large-file-modal")
        },
    );
    Ok(())
}
