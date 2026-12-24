//! Search across the app: the palette (Ctrl+K), the text of all open documents (Ctrl+Shift+F) and what choosing a hit does,
//! other spellings in the find bar, and the filters of the outline and of the recent files.
// Ported: $SRC apps/desktop/e2e/specs/15-search.spec.mjs

use vd_e2e_client::{App, Case, Fixtures, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, bounds, page_box, pixels_of, wait_count, wait_rows};

pub fn suites() -> Vec<Suite> {
    vec![Suite { spec: "15-search", name: "Search", launch: |_| Ok(Launch::default()), body: search }]
}

const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
const DECK: &str = "Pitch deck.pptx";
/// `hit`: the colour behind a word that matched.
const MARK: [u8; 3] = [0xFF, 0xF4, 0x75];

fn search(session: &mut Session<'_>) -> Result {
    // Each case begins at home
    palette_of_commands(session);
    text_of_all(session);
    choosing(session);
    spellings(session);
    // The two filters
    outline(session);
    recents(session);
    // The look; the last one leaves the window as large as it was
    look(session);
    phone(session);
    Ok(())
}

/// At home, whatever a case before has left open.
fn fresh(app: &mut App) -> Result {
    app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
    // It would lie over every button
    if app.count("palette")? > 0 {
        app.press("Escape")?;
    }
    app.dismiss_warnings()?;
    app.go_home()
}

fn open(app: &mut App, fixtures: &Fixtures, key: &str, name: &str) -> Result {
    let element = if name.ends_with(".xlsx") { "sheet-scroll" } else { "page-canvas" };
    app.open_and_wait(&fixtures.path(key)?, name, element)
}

/// A Word file, a workbook and a deck, in this order.
fn open_three(app: &mut App, fixtures: &Fixtures) -> Result {
    open(app, fixtures, "report", REPORT)?;
    open(app, fixtures, "budget", BUDGET)?;
    open(app, fixtures, "deck", DECK)
}

fn open_palette(app: &mut App, key: &str) -> Result {
    app.press(key)?;
    app.wait_for("palette")
}

/// Replaces the text of the field that has the focus.
fn retype(app: &mut App, text: &str) -> Result {
    app.press("ControlOrMeta+a")?;
    app.type_text(text)
}

/// Waits until a row says this in its description: place, excerpt and what found it. The rows of the question before
/// stay until the answer, so their number proves nothing.
fn wait_row(app: &mut App, what: &str, is_it: impl Fn(&Node) -> bool) -> Result {
    app.wait_until(&format!("a row with {what}"), LIMIT * 2, |app| Ok(app.all_by_id("palette-row")?.iter().any(&is_it)))
}

/// Waits for a hit at a place such as "Page 3".
fn wait_place(app: &mut App, place: &str) -> Result {
    wait_row(app, place, |row| row.description().starts_with(&format!("{place}, ")))
}

/// The place of the highlighted row in the list.
fn highlighted(app: &mut App) -> Result<Option<usize>> {
    Ok(app.all_by_id("palette-row")?.iter().position(|row| row.is("selected")))
}

/// Waits until a field has this text, in small or capital letters.
fn wait_field(app: &mut App, id: &str, text: &str) -> Result {
    app.wait_until(&format!("{id}: {text}"), LIMIT, |app| Ok(app.by_id(id)?.value().to_lowercase() == text))
}

/// The page or slide in "Page 4, ..."; `None` for a row that is no hit on a page.
fn page_of(row: &Node) -> Option<usize> {
    let rest = row.description().strip_prefix("Page ")?;
    rest.split(',').next()?.parse().ok()
}

fn palette_of_commands(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-184] Ctrl/⌘ K opens the palette with a short list of commands, narrows it as you type, runs one with Enter and closes with Escape",
            input: "The report, fitted to the width.",
            flow: "1) Ctrl+K. 2) Type \"zoom in\", Enter. 3) Ctrl+K twice, then once and Escape. 4) Ctrl+K and Down.",
            purpose: "Every command is found by its name.",
            expected: "The field has the focus; the document is enlarged and the palette is gone; each way closes it and the document stays on page 1; Down moves the highlight.",
        },
        |app, fixtures| {
            fresh(app)?;
            // 1. The field takes what is typed
            open(app, fixtures, "report", REPORT)?;
            open_palette(app, "ControlOrMeta+k")?;
            check(app.by_id("palette-input")?.is("focused"), "the field has no focus")?;
            let groups = (app.count("palette-group-commands")?, app.count("palette-group-documents")?);
            check_eq(&groups, &(1, 1), "commands and documents")?;
            // 2. The command leaves "Fit width"
            check(app.text_of("zoom-level")?.contains("Fit width"), "the zoom at the start")?;
            app.type_text("zoom in")?;
            app.wait_until("Zoom in", LIMIT, |app| {
                Ok(app.all_by_id("palette-row")?.first().is_some_and(|row| row.label() == "Zoom in"))
            })?;
            // It is the highlighted row
            app.press("Enter")?;
            app.wait_gone("palette")?;
            app.wait_until("another zoom", LIMIT, |app| Ok(!app.text_of("zoom-level")?.contains("Fit width")))?;
            // 3. The same key again, and Escape
            for key in ["ControlOrMeta+k", "Escape"] {
                open_palette(app, "ControlOrMeta+k")?;
                app.press(key)?;
                app.wait_gone("palette")?;
            }
            check_eq(&page_box(app)?, &1, "page")?;
            // 4. The first row is highlighted at the start
            open_palette(app, "ControlOrMeta+k")?;
            check_eq(&highlighted(app)?, &Some(0), "at first")?;
            app.press("ArrowDown")?;
            app.settle()?;
            check_eq(&highlighted(app)?, &Some(1), "after Down")?;
            app.press("Escape")?;
            app.wait_gone("palette")
        },
    );
}

/// How many pixels of the palette have the colour behind a match.
fn marked(app: &mut App) -> Result<usize> {
    Ok(pixels_of(app, "palette-list")?.iter().filter(|pixel| pixel[..3] == MARK).count())
}

fn text_of_all(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-185] Ctrl/⌘ Shift+F finds text in every open document: pages, slide notes and sheet cells, with excerpts, places and badges, typos included",
            input: "The report, the budget and the deck.",
            flow: "1) Ctrl+Shift+F, \"incididunt\". 2) \"customer\", \"dollars\". 3) \"incididnt\". 4) The first word with kind:xlsx, then kind:nonsense. 5) Escape.",
            purpose: "A text is found without knowing in which file it stands.",
            expected: "Pages of the report with the word marked in the excerpt; slide 1, notes; Notes, A2; the typo is found as a similar word; nothing in workbooks, and the unknown filter is named; three tabs as before.",
        },
        |app, fixtures| {
            fresh(app)?;
            open_three(app, fixtures)?;
            open_palette(app, "ControlOrMeta+Shift+f")?;
            check_eq(&app.count("palette-group-commands")?, &0, "commands among the texts")?;
            check_eq(&marked(app)?, &0, "marks before the question")?;
            // 1. The documents are read first
            app.type_text("incididunt")?;
            wait_row(app, "incididunt", |row| row.description().contains("incididunt"))?;
            let rows = app.all_by_id("palette-row")?;
            check(rows.iter().all(|row| row.label() == REPORT && page_of(row).is_some()), "a hit is not in the report")?;
            check(marked(app)? > 0, "no word is marked")?;
            // 2. Notes of a slide and a cell
            retype(app, "customer")?;
            wait_place(app, "Slide 1, notes")?;
            retype(app, "dollars")?;
            wait_place(app, "Notes, A2")?;
            // 3. The badge says how sure it is
            retype(app, "incididnt")?;
            wait_row(app, "Similar", |row| row.description().ends_with("Found by: Similar"))?;
            // 4. A filter, and one that does not exist
            retype(app, "incididunt kind:xlsx")?;
            app.wait_for("palette-none")?;
            retype(app, "incididunt kind:nonsense")?;
            app.wait_text("palette-status", "kind:nonsense")?;
            // 5. Searching has changed nothing
            app.press("Escape")?;
            app.wait_gone("palette")?;
            check_eq(&app.count("doc-tab-select")?, &3, "tabs")
        },
    );
}

fn choosing(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-186] choosing a hit opens its document at the place with the find bar on the matched word: a note's slide, a sheet's cell, a Word page",
            input: "The report, the budget and the deck.",
            flow: "1) Search \"dollars\", Enter. 2) \"customer\", Enter. 3) \"labore\", click a hit on page 4 or later.",
            purpose: "From the hit straight to its place.",
            expected: "The Notes sheet with A2 and \"1 of 1 in Notes\"; the deck on slide 1; the report on the page of the hit with the find bar on the word; three tabs.",
        },
        |app, fixtures| {
            fresh(app)?;
            open_three(app, fixtures)?;
            // 1. The cell is selected on its sheet
            open_palette(app, "ControlOrMeta+Shift+f")?;
            app.type_text("dollars")?;
            wait_place(app, "Notes, A2")?;
            app.press("Enter")?;
            app.expect_document(BUDGET)?;
            app.wait_text("cell-address", "A2")?;
            wait_field(app, "search-input", "dollars")?;
            app.wait_text("search-count", "1 of 1")?;
            // The first sheet was in front before
            let sheets = app.all_by_id("sheet-tab")?;
            let shown: Vec<_> = sheets.iter().filter(|tab| tab.is("selected")).map(Node::label).collect();
            check_eq(&shown, &vec!["Notes"], "the sheet")?;
            // 2. The slide of the note
            open_palette(app, "ControlOrMeta+Shift+f")?;
            app.type_text("customer")?;
            wait_place(app, "Slide 1, notes")?;
            app.press("Enter")?;
            app.expect_document(DECK)?;
            app.wait_text("status-left", "Slide 1 of")?;
            // 3. A page far from the first
            open_palette(app, "ControlOrMeta+Shift+f")?;
            app.type_text("labore")?;
            wait_row(app, "labore", |row| row.description().contains("labore"))?;
            let rows = app.all_by_id("palette-row")?;
            let far = rows.iter().enumerate().find_map(|(nth, row)| Some((nth, page_of(row).filter(|page| *page >= 4)?)));
            let (nth, page) = far.ok_or("no hit on page 4 or later")?;
            click_row(app, nth)?;
            // The bar has the word that matched, and the page is that of the hit
            app.expect_document(REPORT)?;
            wait_field(app, "search-input", "labore")?;
            app.expect_page(page)?;
            app.wait_until("a count", LIMIT, |app| Ok(app.text_of("search-count")?.contains(" of ")))?;
            // 4. The palette is gone and the tabs are the same
            check_eq(&(app.count("palette")?, app.count("doc-tab-select")?), &(0, 3), "palettes and tabs")?;
            app.press("Escape")
        },
    );
}

/// Clicks a row of the palette, which may lie below what the list shows.
fn click_row(app: &mut App, nth: usize) -> Result {
    let [_, top, _, height] = bounds(&app.all_by_id("palette-row")?[nth])?;
    let [_, list, _, shown] = bounds(&app.by_id("palette-list")?)?;
    // A click goes to the middle of the row
    let below = top + height - (list + shown);
    // Only as far as needed
    if below > 0.0 {
        app.wheel("palette-list", below, None)?;
        app.settle()?;
    }
    app.click_nth("palette-row", nth)
}

fn spellings(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-187] the find bar offers the document's own words when nothing was found, and clicking one runs the corrected search",
            input: "The report.",
            flow: "1) Ctrl+F, \"incididnt\". 2) Click the word that is offered.",
            purpose: "A typing error is no dead end.",
            expected: "\"No results\" and \"Did you mean\" with incididunt; after the click its matches are counted and the offer is gone.",
        },
        |app, fixtures| {
            fresh(app)?;
            open(app, fixtures, "report", REPORT)?;
            // 1. A letter is missing
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-bar")?;
            app.type_text("incididnt")?;
            wait_count(app, "No results")?;
            // The document is read for its words first
            app.wait_until("a word", LIMIT * 2, |app| Ok(app.count("search-suggestion")? > 0))?;
            // Introduced in words
            app.wait_text("search-suggestions", "Did you mean")?;
            check_eq(&app.all_by_id("search-suggestion")?[0].label(), &"incididunt", "the word")?;
            // 2. The word goes into the field
            app.click_nth("search-suggestion", 0)?;
            app.wait_until("a count", LIMIT, |app| Ok(app.text_of("search-count")?.contains(" of ")))?;
            wait_field(app, "search-input", "incididunt")?;
            check_eq(&app.count("search-suggestions")?, &0, "offers")?;
            app.press("Escape")
        },
    );
}

/// The headings that the outline shows.
fn headings(app: &mut App) -> Result<Vec<String>> {
    Ok(app.all_by_id("outline-row")?.iter().map(|row| row.label().to_owned()).collect())
}

fn outline(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-188] the outline filter keeps the matching headings and their parents, forgives typos, and says when none match",
            input: "The style guide.",
            flow: "1) Outline, filter \"summary\". 2) \"discusion\", click the heading. 3) \"zzzzzz\". 4) Clear it.",
            purpose: "A heading of a long document is found by its name.",
            expected: "Results and below it Summary; Discussion, and its page; a note; all headings again.",
        },
        |app, fixtures| {
            fresh(app)?;
            open(app, fixtures, "guide", "Style guide.docx")?;
            app.click("sidebar-tab-outline")?;
            app.wait_until("the headings", LIMIT, |app| Ok(app.count("outline-row")? >= 6))?;
            let all = headings(app)?;
            // 1. With the heading it stands below
            app.click("outline-filter")?;
            app.type_text("summary")?;
            wait_rows(app, 2)?;
            check_eq(&headings(app)?, &["Results", "Summary"].map(str::to_owned).to_vec(), "headings")?;
            // 2. One letter is missing
            retype(app, "discusion")?;
            wait_rows(app, 1)?;
            check_eq(&headings(app)?, &vec!["Discussion".to_owned()], "headings")?;
            app.click_nth("outline-row", 0)?;
            app.wait_until("a later page", LIMIT, |app| Ok(page_box(app)? > 1))?;
            // 3. The click took the focus
            app.click("outline-filter")?;
            retype(app, "zzzzzz")?;
            app.wait_for("outline-filter-none")?;
            // 4. Everything is back
            app.press("ControlOrMeta+a")?;
            app.press("Backspace")?;
            wait_rows(app, all.len())?;
            check_eq(&headings(app)?, &all, "headings")
        },
    );
}

fn recents(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-189] the home screen filters the remembered files by name, typos included, once more are remembered than listed",
            input: "Seven files, opened one after the other.",
            flow: "1) Go home. 2) Filter \"quartrly\". 3) \"zzzz\". 4) \"manual\", click it.",
            purpose: "Older files are reached without the file picker.",
            expected: "Five are listed; the oldest one is found; a note; the manual opens.",
        },
        |app, fixtures| {
            fresh(app)?;
            // Each is remembered when it opens
            for (key, name) in [
                ("report", REPORT),
                ("budget", BUDGET),
                ("deck", DECK),
                ("guide", "Style guide.docx"),
                ("features", "Review draft.docx"),
                ("manual", "Field manual.pdf"),
                ("tall", "Tall sheet.xlsx"),
            ] {
                open(app, fixtures, key, name)?;
            }
            // 1. The other two are only remembered
            app.go_home()?;
            check_eq(&app.count("recent-item")?, &5, "recent files")?;
            // 2. The list does not show it
            app.click("recent-filter")?;
            app.type_text("quartrly")?;
            app.wait_until("one file", LIMIT, |app| Ok(app.count("recent-item")? == 1))?;
            check_eq(&app.by_id("recent-item")?.label(), &REPORT, "the file")?;
            // 3. No file is called so
            retype(app, "zzzz")?;
            app.wait_for("recent-filter-none")?;
            // 4. The best match first
            retype(app, "manual")?;
            app.wait_until("a file", LIMIT, |app| Ok(app.count("recent-item")? > 0))?;
            app.click_nth("recent-item", 0)?;
            app.expect_document("Field manual.pdf")?;
            app.go_home()
        },
    );
}

fn look(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-190] the palette is a panel near the top with a field and grouped rows, in the light and the dark theme",
            input: "The report, the budget and the deck in a window of 1280 by 800.",
            flow: "In each theme: 1) Ctrl+K, measure the panel. 2) Type \"customer\". 3) Escape.",
            purpose: "It looks the same whatever is behind it.",
            expected: "In the middle and in the upper part, with commands, documents and recent files, then hits; the panel is light or dark. The pictures are those of `cargo xtask visual`.",
        },
        |app, fixtures| {
            fresh(app)?;
            app.resize(1280.0, 800.0)?;
            open_three(app, fixtures)?;
            for is_dark in [false, true] {
                let theme = if is_dark { "dark" } else { "light" };
                app.execute("settings.update", serde_json::json!({ "appTheme": theme }))?;
                // 1. Before anything is typed
                open_palette(app, "ControlOrMeta+k")?;
                let [left, top, width, _] = bounds(&app.by_id("palette")?)?;
                check((left + width / 2.0 - 640.0).abs() <= 1.0, format!("from {left}, {width} wide"))?;
                check(top > 0.0 && top < 200.0, format!("{top} from the top"))?;
                for group in ["palette-group-commands", "palette-group-documents", "palette-group-recent"] {
                    check_eq(&app.count(group)?, &1, group)?;
                }
                // Without a status beside it, the hint begins at the left
                let hint = bounds(&app.by_id("palette-hint")?)?[0] - left;
                check(hint < 32.0, format!("the hint is {hint} from the left"))?;
                // The corner of the field, left of the icon
                let panel = app.pixel_at("palette", 6.0, 12.0)?;
                check((panel[0] < 0x80) == is_dark, format!("{theme}: {panel:?}"))?;
                // 2. A hit in the notes of the deck
                app.type_text("customer")?;
                wait_place(app, "Slide 1, notes")?;
                check_eq(&app.count("palette-group-content")?, &1, "hits")?;
                // Closed, so that the next theme begins with an empty field
                app.press("Escape")?;
                app.wait_gone("palette")?;
            }
            // For whoever comes next
            app.execute("settings.update", serde_json::json!({ "appTheme": "light" }))?;
            app.go_home()
        },
    );
}

fn phone(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-191] at phone width the palette fits the window and its rows stay readable",
            input: "The report in a window of 480 by 800.",
            flow: "1) Ctrl+K. 2) Measure the panel and the rows. 3) Escape, and the window as before.",
            purpose: "A narrow window has the palette as well.",
            expected: "Nothing of the panel is outside; rows are listed inside it.",
        },
        |app, fixtures| {
            fresh(app)?;
            open(app, fixtures, "report", REPORT)?;
            // 1. As narrow as a phone
            app.resize(480.0, 800.0)?;
            open_palette(app, "ControlOrMeta+k")?;
            // 2. It shrinks and does not run over
            let [left, _, width, _] = bounds(&app.by_id("palette")?)?;
            check(left >= 0.0 && left + width <= 480.0, format!("from {left}, {width} wide"))?;
            let rows = app.all_by_id("palette-row")?;
            check(!rows.is_empty(), "no rows")?;
            // Each inside the panel
            for row in &rows {
                let [row_left, _, row_width, _] = bounds(row)?;
                check(row_left >= left && row_left + row_width <= left + width, format!("{} runs over", row.label()))?;
            }
            // 3. For whoever comes next
            app.press("Escape")?;
            app.wait_gone("palette")?;
            app.resize(1280.0, 800.0)
        },
    );
}
