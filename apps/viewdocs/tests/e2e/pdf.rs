//! PDF documents: pages of several sizes, navigation, search, copy, bookmarks, links, tiles, paper, layouts, facts, and the
//! files that need care: protected, repaired, damaged, and one under another name.
// Ported: $SRC apps/desktop/e2e/specs/10-pdf.spec.mjs (cases 1–16)

use std::time::Duration;

use vd_e2e_client::{App, Case, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{
    LIMIT, PagePicture, VIEWPORT, bounds, check_copy, check_home, check_match_case, check_menu_and_facts, check_papers,
    check_refused, check_start, check_steps, check_total, click_named, click_thumbnail, close_search, cycle_more,
    frames, go_to, open, open_bad, page_box, paper, pixels_of, search, shape, show_page, shown, text_layer,
    thumbnail_shapes, type_page, wait_count, wait_heading, wait_rows, wait_zoom,
};

pub fn suites() -> Vec<Suite> {
    // One app: each case goes on where the one before ended, as in v1.0
    vec![Suite { spec: "10-pdf", name: "PDF", launch: |_| Ok(Launch::default()), body: pdf }]
}

const MANUAL: &str = "Field manual.pdf";
/// Points, all upright pages.
const WIDTH: f64 = 612.0;
const HEIGHT: f64 = 792.0;

fn pdf(session: &mut Session<'_>) -> Result {
    // In the order of v1.0
    reading(session);
    finding(session);
    contents(session);
    looks(session);
    // Each of these opens files of its own
    care(session);
    Ok(())
}

/// Pixels of a page that are dark in every channel: letters, not paper.
fn ink(app: &mut App) -> Result<usize> {
    app.settle()?;
    Ok(pixels_of(app, "page-canvas")?.iter().filter(|p| p[..3].iter().all(|value| *value < 100)).count())
}

fn reading(session: &mut Session<'_>) {
    session.setup(
        Case {
            name: "[F-PDF-01] [F-PDF-07] opens a PDF with real page pixels, the pager, the status bar and the thumbnails",
            input: "`Field manual.pdf` with five pages; a red square on page 1.",
            flow: "1) Open it. 2) Look at the bars, the thumbnails and the pixels of page 1.",
            purpose: "A PDF is read like any other document.",
            expected: "Page 1 of 5, \"Continuous\", \"Fit width\", five thumbnails; letters, a red square and white paper.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            open(app, fixtures, "manual", MANUAL)?;
            // Bars and sidebar, then what is drawn
            check_start(app, 5, "Fit width")?;
            check(app.text_of("status-bar")?.contains("Continuous"), "no layout in the status bar")?;
            let ink = ink(app)?;
            check(ink > 500, format!("{ink} dark pixels"))?;
            // A PDF counts from the lower edge; the middle of the square is meant
            let page = PagePicture::take(app, 1, WIDTH)?;
            page.check("the square", (450.0, HEIGHT - 590.0), [255, 0, 0], 40)?;
            page.check("the paper", (8.0, 8.0), [255, 255, 255], 9)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-06] pages can differ in size: the landscape page is wide and so is its thumbnail",
            input: "The manual, whose fourth page is landscape.",
            flow: "1) Go to page 4 and measure it, its neighbour and the thumbnails. 2) Click thumbnail 1.",
            purpose: "Each page keeps its own shape.",
            expected: "Page 4 and its thumbnail are wider than high, the others higher than wide.",
        },
        |app, _| {
            // The only landscape page
            show_page(app, 4)?;
            check_eq(&app.text_of("status-left")?, &"Page 4 of 5".to_owned(), "status bar")?;
            check(shape(app, 4)? < 1.0, "page 4 is not landscape")?;
            // Whichever neighbour is drawn
            let neighbour = if frames(app)?.contains_key(&3) { 3 } else { 5 };
            check(shape(app, neighbour)? > 1.0, format!("page {neighbour} is not upright"))?;
            let shapes = thumbnail_shapes(app)?;
            check(shapes[3] < 1.0 && shapes[0] > 1.0 && shapes[4] > 1.0, format!("thumbnails {shapes:?}"))?;
            click_thumbnail(app, 1)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-19] thumbnails jump to their page; the pager, Go to and the keys navigate",
            input: "The manual, on page 1.",
            flow: "1) Thumbnail 3, next, previous. 2) Type 5. 3) Go to 2, then 99. 4) End and Home.",
            purpose: "Every way to another page.",
            expected: "Each leads to its page and the status bar follows; there is no page 99, so nothing moves.",
        },
        |app, _| {
            // By its picture
            click_thumbnail(app, 3)?;
            check_eq(&app.text_of("status-left")?, &"Page 3 of 5".to_owned(), "status bar")?;
            app.click("pager-next")?;
            app.expect_page(4)?;
            app.click("pager-previous")?;
            app.expect_page(3)?;
            check(app.all_by_id("thumbnail")?[2].is("selected"), "the thumbnail did not follow")?;
            // By number, in both places
            type_page(app, "5")?;
            app.expect_page(5)?;
            go_to(app, 2)?;
            app.expect_page(2)?;
            check_refused(app, 2)?;
            // To the ends, with the focus on the list
            app.click_at(VIEWPORT, 5.0, 5.0, None)?;
            app.press("End")?;
            app.expect_page(5)?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
}

fn finding(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-PDF-17] search marks every match, steps with Enter and Shift+Enter, wraps, and finds a word on a later \
                   page",
            input: "\"torque\", four times on each of the five pages; \"Reference\", only on page 4.",
            flow: "1) Search and step with the keys. 2) The button for the next. 3) The other word. 4) Escape.",
            purpose: "A manual is read by its words.",
            expected: "20 matches with one current; before the first comes the last. The other word leads to page 4. \
                       Closing takes the marks away.",
        },
        |app, _| {
            app.press("Home")?;
            // Forwards, back, and over both ends
            check_steps(app, "torque", 20)?;
            check(app.count("search-hit")? >= 1, "no other marks")?;
            // Past the last comes the first
            app.click("search-next")?;
            wait_count(app, "1 of 20")?;
            // Pages that were never shown are searched as well
            search(app, "Reference", "1 of 1")?;
            app.expect_page(4)?;
            app.wait_for("search-hit-current")?;
            // Closed, and back to the beginning
            close_search(app)?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-17] Match case narrows the results and no results is said in words",
            input: "The manual, which has \"torque\" only in small letters.",
            flow: "Search for \"TORQUE\"; Match case on and off; Escape.",
            purpose: "Nothing found must be said.",
            expected: "20 matches, \"No results\" without a mark, and 20 again.",
        },
        // In capitals it is nowhere
        |app, _| check_match_case(app, "TORQUE", 20),
    );
    session.test(
        Case {
            name: "[F-PDF-17] selecting text and copying it puts the page's text on the clipboard",
            input: "The first line of the body on page 1.",
            flow: "1) Drag the mouse over the line. 2) Press Ctrl+C.",
            purpose: "Text can be taken out of a PDF.",
            expected: "The clipboard has the line; page 1 has ten runs of text or more.",
        },
        |app, _| {
            check_copy(app, "Tighten the bolt to the torque value")?;
            // The heading, the lines and the names of the links
            let runs = app.count("text-run")?;
            check(runs >= 10, format!("{runs} runs"))
        },
    );
}

fn contents(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-PDF-18] the bookmark outline shows two levels, collapses, follows the page, and jumps through explicit and \
                   named destinations",
            input: "The four bookmarks of the manual.",
            flow: "1) Open the outline tab. 2) Close and open \"Introduction\". 3) Click \"Procedures\", then \"Appendix\".",
            purpose: "Bookmarks are the headings of a PDF.",
            expected: "Four rows, \"Scope\" below \"Introduction\"; pages 3 and 5, and the mark follows.",
        },
        |app, _| {
            // Four bookmarks on two levels
            app.click("sidebar-tab-outline")?;
            wait_rows(app, 4)?;
            let rows = app.all_by_id("outline-row")?;
            let names: Vec<_> = rows.iter().map(Node::label).collect();
            check_eq(&names, &vec!["Introduction", "Scope", "Procedures", "Appendix"], "bookmarks")?;
            check_eq(&(rows[0].level(), rows[1].level()), &(Some(1), Some(2)), "levels")?;
            // The first one has something below it
            check(rows[0].is("expanded"), "open at first")?;
            app.click_nth("outline-toggle", 0)?;
            wait_rows(app, 3)?;
            app.click_nth("outline-toggle", 0)?;
            wait_rows(app, 4)?;
            // A place given by number, and one given by name
            for (name, page) in [("Procedures", 3), ("Appendix", 5)] {
                click_named(app, "outline-row", name)?;
                app.expect_page(page)?;
                wait_heading(app, name)?;
            }
            // As it was, for the cases that follow
            app.click("sidebar-tab-thumbs")?;
            app.wait_for("thumbnail")?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-18] links: web and mail ask first, scripts and files are blocked, a named destination navigates, a \
                   script action is no link",
            input: "The six link annotations of page 1, one of them with a script action.",
            flow: "1) The web link: cancel, then open. 2) The mail link: cancel. 3) The script and the file link. 4) The link \
                   to the appendix.",
            purpose: "A PDF cannot start anything by itself.",
            expected: "Five links. Only the confirmed address reaches the system; blocked ones show a message; the last one \
                       leads to page 5 without a question.",
        },
        |app, _| {
            const WEB: &str = "https://example.com/manual";
            // The sixth one would run a script
            app.wait_until("the links", LIMIT, |app| Ok(app.count("page-link")? == 5))?;
            let before = app.opened_links()?.len();
            // Declined: nothing leaves the app
            click_named(app, "page-link", WEB)?;
            app.wait_text("link-url", WEB)?;
            app.click("link-cancel")?;
            app.wait_gone("link-modal")?;
            check_eq(&app.opened_links()?.len(), &before, "addresses after Cancel")?;
            click_named(app, "page-link", WEB)?;
            app.click("link-open")?;
            app.wait_gone("link-modal")?;
            // Confirmed: exactly this one
            app.wait_until("the address", LIMIT, |app| Ok(app.opened_links()?.len() > before))?;
            check_eq(&app.opened_links()?.split_off(before), &vec![WEB.to_owned()], "opened")?;
            click_named(app, "page-link", "mailto:team@example.com")?;
            app.wait_text("link-url", "mailto:team@example.com")?;
            app.click("link-cancel")?;
            app.wait_gone("link-modal")?;
            // A message instead of a question
            for blocked in ["javascript:alert(1)", "file:///etc/passwd"] {
                click_named(app, "page-link", blocked)?;
                app.wait_text("toast", "blocked")?;
                check_eq(&app.count("link-modal")?, &0, "questions about a blocked link")?;
                app.wait_gone("toast")?;
            }
            check_eq(&app.opened_links()?.len(), &(before + 1), "opened in all")?;
            // Inside the document nobody is asked
            click_named(app, "page-link", "page")?;
            app.expect_page(5)?;
            check_eq(&app.count("link-modal")?, &0, "questions about an internal link")?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
}

fn looks(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-PDF-19] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap",
            input: "The manual, on page 1.",
            flow: "1) Ctrl+= 12 times. 2) Count the tiles. 3) Ctrl+1.",
            purpose: "Sharp text at any zoom without a picture of a size that no memory holds.",
            expected: "At a zoom of 6 or more there are 1 to 40 tiles, and no picture of a page has a side of 5000 pixels.",
        },
        |app, _| {
            // To the largest zooms
            for _ in 0..12 {
                app.press("ControlOrMeta+=")?;
            }
            wait_zoom(app, "a zoom of 6", |zoom| zoom >= 6.0)?;
            // Tiles come once the zoom has stood still
            app.wait_until("a tile", Duration::from_secs(20), |app| Ok(app.count("page-tile")? > 0))?;
            app.settle()?;
            let tiles = app.count("page-tile")?;
            check((1..=40).contains(&tiles), format!("{tiles} tiles"))?;
            let side = shown(app, "largestPicture")?;
            check(side > 0.0 && side < 5000.0, format!("a picture with a side of {side} pixels"))?;
            // Back to the width
            app.press("ControlOrMeta+1")?;
            wait_zoom(app, "a small zoom", |zoom| zoom < 3.0)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-19] paper colours: white by default, dark and sepia on request",
            input: "The manual, on page 1.",
            flow: "Choose Paper three times: Dark, Sepia, White.",
            purpose: "Reading at night.",
            expected: "White, dark, yellowish and white paper.",
        },
        |app, _| {
            // The corner of page 1 is plain paper
            app.press("Home")?;
            app.expect_page(1)?;
            check_papers(app, paper, 245, 80)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-19] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls",
            input: "The manual, on page 3.",
            flow: "1) Layout: Single page, and the next page. 2) Two pages. 3) Continuous.",
            purpose: "Three ways to read, also when pages differ in size.",
            expected: "Page 3, then the landscape page 4 alone. Then two pages in one row, both whole in the window. Then one \
                       page in each row.",
        },
        |app, _| {
            show_page(app, 3)?;
            cycle_more(app, "layout", "Single page")?;
            // The numbers of the pages that are drawn
            let only = |app: &mut App| -> Result<Vec<usize>> { Ok(frames(app)?.into_keys().collect()) };
            app.wait_until("page 3 alone", LIMIT, |app| Ok(only(app)? == [3]))?;
            check_eq(&page_box(app)?, &3, "page kept")?;
            app.click("pager-next")?;
            app.expect_page(4)?;
            app.wait_until("page 4 alone", LIMIT, |app| Ok(only(app)? == [4]))?;
            check(app.text_of("status-bar")?.contains("Single page"), "status bar")?;
            // Neighbours share a row
            cycle_more(app, "layout", "Two pages")?;
            app.wait_until("two pages", LIMIT, |app| Ok(frames(app)?.len() >= 2))?;
            let pages: Vec<[f64; 4]> = frames(app)?.into_values().collect();
            let is_pair = |a: &[f64; 4], b: &[f64; 4]| a[1] == b[1] && a[0] != b[0];
            check(pages.iter().any(|a| pages.iter().any(|b| is_pair(a, b))), format!("no two in a row: {pages:?}"))?;
            // Nothing is cut off at the right
            let [left, _, width, _] = bounds(&app.by_id(VIEWPORT)?)?;
            let is_inside = |page: &[f64; 4]| page[0] >= left - 1.0 && page[0] + page[2] <= left + width + 1.0;
            check(pages.iter().all(is_inside), format!("{pages:?} in {left}, {width}"))?;
            // All in one column again
            cycle_more(app, "layout", "Continuous")?;
            app.wait_until("one page in each row", LIMIT, |app| {
                let mut tops: Vec<i64> = frames(app)?.values().map(|page| page[1].round() as i64).collect();
                let count = tops.len();
                tops.dedup();
                Ok(count >= 2 && tops.len() == count)
            })?;
            // As it was, for the cases that follow
            app.press("Home")?;
            app.expect_page(1)
        },
    );
    session.test(
        Case {
            name: "[F-PDF-21] the More menu of a PDF has layout and paper but no review markup or field codes; properties lists \
                   the facts",
            input: "The manual, open.",
            flow: "1) Open the More menu. 2) Click the file name. 3) Escape.",
            purpose: "Only what a PDF has.",
            expected: "Six items. Name, PDF, a size in KB, five pages, the title and the author.",
        },
        // Title and author come from the file
        |app, _| check_menu_and_facts(app, &[MANUAL, "PDF", "KB", "Pages 5", "Field manual", "Maintenance team"]),
    );
}

fn care(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-PDF-05] a protected PDF asks for the password, reports a wrong one in words, and opens with the right one \
                   without keeping it",
            input: "`Secret.pdf`, whose password is \"ViewDocs1\".",
            flow: "1) Open it. 2) A wrong password, then the right one. 3) Open it again and cancel.",
            purpose: "Protected files open, and the password stays with the user.",
            expected: "\"Incorrect password. Try again.\", then the page. The password is neither in the window nor in the \
                       settings. Cancel opens nothing and is no error.",
        },
        |app, fixtures| {
            // From the home screen, without a document behind the question
            app.go_home()?;
            app.open_file(&fixtures.path("pdfSecret")?)?;
            app.wait_for("password-modal")?;
            // The field has the focus
            app.type_text("nope")?;
            app.press("Enter")?;
            app.wait_text("password-wrong", "Incorrect password. Try again.")?;
            // The field is empty again
            app.click("password-input")?;
            app.type_text("ViewDocs1")?;
            app.click("password-open")?;
            app.expect_document("Secret.pdf")?;
            app.wait_for("page-canvas")?;
            app.dismiss_warnings()?;
            let ink = ink(app)?;
            check(ink > 100, format!("{ink} dark pixels"))?;
            // Neither on the screen nor on the disk
            check(!format!("{:?}", app.nodes()?).contains("ViewDocs1"), "the password is in the window")?;
            let settings = std::fs::read_to_string(app.data_dir().join("settings.json")).map_err(|e| e.to_string())?;
            check(settings.contains("Secret.pdf") && !settings.contains("ViewDocs1"), "the password is in the settings")?;
            // Changed one's mind
            app.go_home()?;
            app.open_file(&fixtures.path("pdfSecret")?)?;
            app.click("password-cancel")?;
            app.wait_gone("password-modal")?;
            app.settle()?;
            check_eq(&(app.count("error-state")?, app.count("file-chip")?), &(0, 0), "errors and documents")
        },
    );
    session.test(
        Case {
            name: "[F-PDF-03] a PDF with a wrong cross-reference table is repaired: it opens, with a notice",
            input: "`Repaired.pdf`, whose table of places points nowhere.",
            flow: "Open it, read the notice and close it.",
            purpose: "A file with a small fault can still be read, and the reader knows about it.",
            expected: "\"repaired for viewing\", and a page with letters.",
        },
        |app, fixtures| {
            // Its notice comes with it
            app.open_file(&fixtures.path("pdfRepaired")?)?;
            app.expect_document("Repaired.pdf")?;
            app.wait_text("warnings-modal", "repaired for viewing")?;
            app.dismiss_warnings()?;
            // Drawn all the same
            app.wait_for("page-canvas")?;
            let ink = ink(app)?;
            check(ink > 100, format!("{ink} dark pixels"))?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-PDF-20] a damaged PDF shows one clear message and a good file clears it; a PDF under a .docx name opens by \
                   its content",
            input: "`Broken.pdf`, a header with nothing behind it; `Actually a PDF.docx`.",
            flow: "1) Open the first. 2) Open the second.",
            purpose: "What is in a file counts, not its name.",
            expected: "\"This file can't be opened.\" with a detail; then one page with letters and no message.",
        },
        |app, fixtures| {
            // What is left of it is no PDF
            open_bad(app, fixtures, "pdfBroken", "This file can't be opened.")?;
            let detail = app.text_of("error-detail")?;
            check(detail.contains("can't be opened") || detail.contains("damaged"), format!("it says {detail}"))?;
            open(app, fixtures, "pdfAsDocx", "Actually a PDF.docx")?;
            // The good file takes the message away
            check_eq(&app.count("error-state")?, &0, "error-state")?;
            check_total(app, 1)?;
            check(!text_layer(app)?.is_empty(), "no text")?;
            let ink = ink(app)?;
            check(ink > 100, format!("{ink} dark pixels"))?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-PDF-21] the home screen lists PDF among the formats, and a recent PDF reopens from it",
            input: "The home screen, after the manual was read.",
            flow: "Click the manual in the list of recent files.",
            purpose: "Going on with what was read before.",
            expected: "\"PDF\" among the formats; the manual opens with its five pages.",
        },
        // It was read at the start
        |app, _| check_home(app, "PDF", MANUAL, 5),
    );
}
