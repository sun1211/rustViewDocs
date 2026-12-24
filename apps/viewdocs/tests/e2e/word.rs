//! Word documents: pages, thumbnails, navigation, zoom, tiles, layouts, paper, properties, the sidebar and its keys.
// Ported: $SRC apps/desktop/e2e/specs/02-word.spec.mjs (cases 1–20)

use std::collections::BTreeMap;
use std::time::Duration;

use vd_e2e_client::{App, Case, Fixtures, Launch, Node, Result, Session, Suite, check, check_eq};
use vd_test_support::images::read_png;

pub fn suites() -> Vec<Suite> {
    // One app: each case goes on where the one before ended, as in v1.0
    vec![Suite { spec: "02-word", name: "Word", launch: |_| Ok(Launch::default()), body: word }]
}

const LIMIT: Duration = Duration::from_secs(10);
/// Between two pages, in points.
const GAP: f64 = 16.0;
/// `.vd-thumb`: the width of the picture, and what the space and the number add to its height.
const THUMBNAIL_WIDTH: f64 = 120.0;
const THUMBNAIL_FRAME: f64 = 6.0 + 4.0 + 16.0 + 6.0;
const VIEWPORT: &str = "paged-viewport";

fn word(session: &mut Session<'_>) -> Result {
    // In the order of v1.0, so each case finds what it expects
    reading(session);
    moving(session);
    searching(session);
    zooming(session);
    // The cases after a zoom leave the document fitted to the width
    contents(session);
    looks(session);
    around(session);
    Ok(())
}

// What a case reads

/// One value of the active document.
fn shown(app: &mut App, key: &str) -> Result<f64> {
    let documents = app.state("documents")?;
    let list = documents["list"].as_array().cloned().unwrap_or_default();
    // The state lists all open documents
    let active = list.iter().find(|document| document["id"] == documents["active"]);
    active.and_then(|document| document[key].as_f64()).ok_or_else(|| format!("no {key}"))
}

fn zoom(app: &mut App) -> Result<f64> {
    // A fit follows the size of the window a frame or two later
    app.settle()?;
    shown(app, "zoom")
}

fn wait_zoom(app: &mut App, what: &str, is_so: impl Fn(f64) -> bool) -> Result {
    app.wait_until(what, LIMIT, |app| Ok(is_so(shown(app, "zoom")?)))
}

fn bounds(node: &Node) -> Result<[f64; 4]> {
    node.bounds().ok_or_else(|| "an element without a place".to_owned())
}

/// The page number in a name such as "Page 3".
fn number_in(node: &Node) -> usize {
    let digits: String = node.label().chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

/// The drawn pages by their number, with left, top, width and height.
fn frames(app: &mut App) -> Result<BTreeMap<usize, [f64; 4]>> {
    app.settle()?;
    let nodes = app.all_by_id("page-frame")?;
    nodes.iter().map(|node| Ok((number_in(node), bounds(node)?))).collect()
}

/// How far the list is scrolled, reckoned from the place of a page. Only for pages of one size below one another.
fn scroll_top(app: &mut App) -> Result<f64> {
    let [_, top, ..] = bounds(&app.by_id(VIEWPORT)?)?;
    // Any drawn page will do: all are of one height
    let frames = frames(app)?;
    let (number, [_, page, _, height]) = frames.first_key_value().ok_or("no page")?;
    Ok(top + (*number as f64 - 1.0) * (height + GAP) - page)
}

fn page_box(app: &mut App) -> Result<usize> {
    let value = app.by_id("pager-input")?.value().to_owned();
    value.parse().map_err(|_| format!("the page box says {value}"))
}

/// The pixels of the window inside an element, red, green, blue and alpha.
fn pixels_of(app: &mut App, id: &str) -> Result<Vec<[u8; 4]>> {
    let [left, top, width, height] = bounds(&app.by_id(id)?)?;
    // Elements are placed in points, the picture is in pixels
    let scale = app.window()?["scale"].as_f64().ok_or("no scale")?;
    let path = std::env::temp_dir().join(format!("viewdocs-word-{}.png", std::process::id()));
    app.shot(&path)?;
    let window = read_png(&path).map_err(|error| error.to_string())?;
    std::fs::remove_file(&path).ok();
    // Only what is inside the window
    let line = |from: f64, size: f64, end: u32| {
        let clamp = |at: f64| (at * scale).round().clamp(0.0, f64::from(end)) as usize;
        clamp(from)..clamp(from + size)
    };
    let (columns, rows) = (line(left, width, window.width), line(top, height, window.height));
    let at = |x: usize, y: usize| (y * window.width as usize + x) * 4;
    let pixel = |x, y| <[u8; 4]>::try_from(&window.rgba[at(x, y)..at(x, y) + 4]).unwrap_or_default();
    Ok(rows.flat_map(|y| columns.clone().map(move |x| (x, y))).map(|(x, y)| pixel(x, y)).collect())
}

/// The colour of the paper, near the corner of the page and away from any text.
fn paper(app: &mut App) -> Result<[u8; 3]> {
    app.pixel_at("page-canvas", 8.0, 8.0)
}

fn is_white(colour: [u8; 3]) -> bool {
    colour.iter().all(|value| *value > 245)
}

// What a case does

/// Types over what stands in the page box.
fn type_page(app: &mut App, text: &str) -> Result {
    app.click("pager-input")?;
    // The old number is replaced, not added to
    app.press("ControlOrMeta+a")?;
    app.type_text(text)?;
    app.press("Enter")
}

/// Chooses an item of the More menu, which changes its value, and waits until the menu shows the new one.
fn cycle_more(app: &mut App, item: &str, value: &str) -> Result {
    let id = format!("more-{item}");
    // A choice closes the menu
    app.click("more-button")?;
    app.click(&id)?;
    app.click("more-button")?;
    // The menu closes with each choice, so it is opened again to see the value
    app.wait_text(&id, value)?;
    app.press("Escape")?;
    app.wait_gone(&id)
}

fn open(app: &mut App, fixtures: &Fixtures, key: &str, name: &str) -> Result {
    app.open_and_wait(&fixtures.path(key)?, name, "page-canvas")
}

const REPORT: &str = "Quarterly report.docx";

fn reading(session: &mut Session<'_>) {
    session.setup(
        Case {
            name: "[F-DESK-20] opens a Word document with real page pixels, the pager, the status bar and the thumbnails",
            input: "`Quarterly report.docx` (8 pages).",
            flow: "1) Open the file. 2) Look at the bars, the pixels of the page and the thumbnails.",
            purpose: "What a reader sees first: a page with text and where they are in the document.",
            expected: "The name with \"View only\", page 1 of 8, \"Continuous\", \"Fit width\", more than 500 dark pixels on \
                       the page, and thumbnail 1 as the current one.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            open(app, fixtures, "report", REPORT)?;
            // The bar on top
            check(app.text_of("file-chip")?.contains("View only"), "no \"View only\"")?;
            check_eq(&app.text_of("pager-total")?.contains("/ 8"), &true, "eight pages")?;
            check_eq(&page_box(app)?, &1, "page box")?;
            // The bar at the bottom
            check_eq(&app.text_of("status-left")?, &"Page 1 of 8".to_owned(), "status bar")?;
            check(app.text_of("status-bar")?.contains("Continuous"), "no layout in the status bar")?;
            // The engine draws the text: the page is not only white
            let dark = pixels_of(app, "page-canvas")?.iter().filter(|p| p[..3].iter().all(|v| *v < 100)).count();
            check(dark > 500, format!("{dark} dark pixels"))?;
            check(app.text_of("zoom-level")?.contains("Fit width"), "not fitted to the width")?;
            // The thumbnail of the page being read
            app.wait_for("thumbnail")?;
            check(app.by_id("thumbnail")?.is("selected"), "thumbnail 1 is not the current one")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-21] scrolling moves the page box and the current thumbnail, and the visible page is mounted",
            input: "`Quarterly report.docx`, open.",
            flow: "1) Turn the wheel to the middle of the document. 2) Look at the page box, the thumbnails and the page. \
                   3) Scroll back.",
            purpose: "The page box and the thumbnails follow the reader.",
            expected: "The page box shows 4 or more, the thumbnail of the same number is the current one, and that page \
                       has its picture. At the top it is page 1 again.",
        },
        |app, _| {
            let height = frames(app)?.first_key_value().ok_or("no page")?.1[3];
            // Half of the eight pages
            app.wheel(VIEWPORT, (height + GAP) * 4.0, None)?;
            app.wait_until("page 4", LIMIT, |app| Ok(page_box(app)? >= 4))?;
            app.settle()?;
            let current = page_box(app)?;
            let active = app.all_by_id("thumbnail")?.iter().find(|node| node.is("selected")).map(number_in);
            check_eq(&active, &Some(current), "current thumbnail")?;
            // The page under the page box has a picture of its own
            let page = frames(app)?.get(&current).copied().ok_or("the page is not drawn")?;
            let canvases = app.all_by_id("page-canvas")?;
            let tops: Vec<f64> = canvases.iter().map(bounds).map(|place| Ok(place?[1])).collect::<Result<_>>()?;
            check(tops.iter().any(|top| (top - page[1]).abs() < 1.0), "the page has no picture")?;
            // More than the document is high
            app.wheel(VIEWPORT, -height * 9.0, None)?;
            app.expect_page(1)
        },
    );
    session.test(
        Case {
            name: "[F-DESK-22] only the pages near the viewport exist as elements, however long the document is",
            input: "`Long report.docx` (more than 60 pages).",
            flow: "1) Open it. 2) Look at the start, the middle and the end. 3) Go home.",
            purpose: "A long document must not cost more than a short one.",
            expected: "1 to 9 pages and at most 24 thumbnails are drawn, wherever the reader is.",
        },
        |app, fixtures| {
            open(app, fixtures, "long", "Long report.docx")?;
            let total = shown(app, "count")?;
            check(total > 60.0, format!("{total} pages"))?;
            let height = frames(app)?.first_key_value().ok_or("no page")?.1[3] + GAP;
            // The start, then twice about half of the document
            for part in [0.0, 0.5, 0.49] {
                app.wheel(VIEWPORT, height * total * part, None)?;
                app.settle()?;
                let (pages, thumbnails) = (app.count("page-frame")?, app.count("thumbnail")?);
                check((1..=9).contains(&pages), format!("{pages} pages after {part}"))?;
                check((1..=24).contains(&thumbnails), format!("{thumbnails} thumbnails after {part}"))?;
            }
            // The wheel has really gone there
            check(page_box(app)? as f64 > total * 0.9, "not near the end")?;
            app.go_home()
        },
    );
}

fn moving(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-23] thumbnails jump to their page and the page box, buttons and keys navigate",
            input: "`Quarterly report.docx` (8 pages).",
            flow: "1) Click thumbnail 3. 2) Type 6, go on and back. 3) Type 999 and abc. 4) Click the page, then press \
                   Home, End, Page Up, Page Down twice.",
            purpose: "Every way to another page.",
            expected: "Pages 3, 6, 7, 6; a wrong number changes nothing; the keys show 1, 8, 7, 8, 8.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            // With the mouse: the sidebar, the page box and its buttons
            app.click_nth("thumbnail", 2)?;
            app.expect_page(3)?;
            type_page(app, "6")?;
            app.expect_page(6)?;
            app.click("pager-next")?;
            app.expect_page(7)?;
            app.click("pager-previous")?;
            app.expect_page(6)?;
            // What is no page of this document puts the old number back
            for wrong in ["999", "abc"] {
                type_page(app, wrong)?;
                app.settle()?;
                app.expect_page(6)?;
            }
            // Keys of the page, not of the box
            app.click_at(VIEWPORT, 20.0, 300.0, None)?;
            for (key, page) in [("Home", 1), ("End", 8), ("PageUp", 7), ("PageDown", 8), ("PageDown", 8)] {
                app.press(key)?;
                app.settle()?;
                app.expect_page(page).map_err(|error| format!("{key}: {error}"))?;
            }
            Ok(())
        },
    );
    session.test(
        Case {
            name: "[F-DESK-24] Go to (Ctrl+G) opens a popover, jumps to a page, and shakes on a wrong number",
            input: "`Quarterly report.docx`, open; the numbers 999 and 5.",
            flow: "1) Ctrl+G. 2) Type 999 and Enter. 3) Type 5 and Enter. 4) Ctrl+G and Escape.",
            purpose: "Going to a page without the mouse.",
            expected: "After 999 the popover stays and its field is empty. 5 closes it and shows page 5. Escape closes it \
                       and the page stays.",
        },
        |app, _| {
            app.press("ControlOrMeta+g")?;
            app.wait_for("goto-popover")?;
            // It opens with the present page chosen, so typing replaces it
            app.press("ControlOrMeta+a")?;
            // More than there are pages
            app.type_text("999")?;
            // Not a page of this document
            app.press("Enter")?;
            check_eq(&app.count("goto-popover")?, &1, "goto-popover")?;
            check_eq(&app.by_id("goto-input")?.value(), &"", "goto-input")?;
            // The empty field takes the next number
            app.type_text("5")?;
            app.press("Enter")?;
            app.wait_gone("goto-popover")?;
            app.expect_page(5)?;
            // Without going anywhere
            app.press("ControlOrMeta+g")?;
            app.wait_for("goto-popover")?;
            app.press("Escape")?;
            app.wait_gone("goto-popover")?;
            app.expect_page(5)
        },
    );
}

/// Types into the find bar, which it opens, and waits until the count says what is expected.
fn search(app: &mut App, query: &str, count: &str) -> Result {
    app.press("ControlOrMeta+f")?;
    app.wait_for("search-bar")?;
    // The field may still have the last query
    app.click("search-input")?;
    app.press("ControlOrMeta+a")?;
    app.type_text(query)?;
    wait_count(app, count)
}

fn wait_count(app: &mut App, count: &str) -> Result {
    app.wait_until(&format!("the count \"{count}\""), LIMIT, |app| Ok(app.text_of("search-count")? == count))
}

/// How many marks are drawn: the one the reader is at, and the others.
fn marks(app: &mut App) -> Result<(usize, usize)> {
    Ok((app.count("search-hit-current")?, app.count("search-hit")?))
}

fn searching(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-25] search marks every match, the current one in orange, steps with Enter and Shift+Enter and wraps",
            input: "The report; the word \"lorem\", which is in each of its 120 paragraphs.",
            flow: "1) Search for it. 2) Enter, Shift+Enter twice. 3) The buttons.",
            purpose: "Going through the places of a word without leaving the keyboard.",
            expected: "\"1 of 120\", one current mark in another colour and other marks; before the first comes the last.",
        },
        |app, _| {
            app.press("Home")?;
            search(app, "lorem", "1 of 120")?;
            app.wait_for("search-hit-current")?;
            // One is where the reader is, the others are plain
            let (current, others) = marks(app)?;
            check_eq(&current, &1, "current marks")?;
            check(others >= 1, "no other marks on the page")?;
            // Read from the picture: the two colours differ
            let colour = |app: &mut App, id: &str| app.pixel_at(id, 1.0, 6.0);
            let (orange, yellow) = (colour(app, "search-hit-current")?, colour(app, "search-hit")?);
            check(orange != yellow && orange[1] < yellow[1], format!("{orange:?} beside {yellow:?}"))?;
            // The keys of the field; the first goes back to the last
            for (key, count) in [("Enter", "2"), ("Shift+Enter", "1"), ("Shift+Enter", "120")] {
                app.press(key)?;
                wait_count(app, &format!("{count} of 120"))?;
            }
            // The buttons do the same, and past the last comes the first
            for (button, count) in [("search-next", "1"), ("search-next", "2"), ("search-previous", "1")] {
                app.click(button)?;
                wait_count(app, &format!("{count} of 120"))?;
            }
            Ok(())
        },
    );
    session.test(
        Case {
            name: "[F-DESK-26] search scrolls to the page of the current match and marks it there",
            input: "The report; \"Paragraph 119 \", which is on its last page only.",
            flow: "Search for it from page 1.",
            purpose: "A match is of use only where it can be seen.",
            expected: "\"1 of 1\", the page box says 8 and the mark lies on page 8.",
        },
        |app, _| {
            search(app, "Paragraph 119 ", "1 of 1")?;
            // Its page was not drawn before
            app.wait_for("search-hit-current")?;
            app.expect_page(8)?;
            // Inside the frame of the eighth page
            let [_, y, _, height] = bounds(&app.by_id("search-hit-current")?)?;
            let frames = frames(app)?;
            let [_, top, _, page] = *frames.get(&8).ok_or("page 8 is not drawn")?;
            check(top <= y && y + height <= top + page, format!("a mark at {y}, page 8 at {top} to {}", top + page))
        },
    );
    session.test(
        Case {
            name: "[F-DESK-27] Match case narrows the results, no results is said in words, and closing clears the marks",
            input: "The report, which has \"lorem\" only in small letters.",
            flow: "1) Search for \"LOREM\". 2) Match case on and off. 3) Escape. 4) Open the bar again.",
            purpose: "Nothing found must be said, not shown by a colour alone, and a closed search leaves nothing behind.",
            expected: "120 matches, then \"No results\" and no mark, then 120 again; after Escape no mark and no query.",
        },
        |app, _| {
            search(app, "LOREM", "1 of 120")?;
            app.click("search-match-case")?;
            wait_count(app, "No results")?;
            check_eq(&marks(app)?, &(0, 0), "marks without results")?;
            // All of them are back
            app.click("search-match-case")?;
            wait_count(app, "1 of 120")?;
            app.wait_for("search-hit-current")?;
            // Escape in the field
            app.click("search-input")?;
            app.press("Escape")?;
            app.wait_gone("search-bar")?;
            app.wait_gone("search-hit-current")?;
            check_eq(&marks(app)?, &(0, 0), "marks after closing")?;
            // Afresh
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-bar")?;
            let query = app.by_id("search-input")?.value().to_owned();
            check_eq(&query, &String::new(), "query when opened again")?;
            app.press("Escape")?;
            app.wait_gone("search-bar")
        },
    );
}

fn zooming(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-28] zoom: buttons, presets, fit modes, shortcuts and Ctrl+wheel; the limits hold",
            input: "`Quarterly report.docx`, open and fitted to the width.",
            flow: "1) Zoom in and out with the buttons. 2) Choose 150 %. 3) Ctrl+0, Ctrl+1, Ctrl+2. 4) Actual size from \
                   the Fit menu. 5) Ctrl+wheel. 6) Ctrl+= 20 times, Ctrl+- 30 times.",
            purpose: "Every way to change the zoom.",
            expected: "Each step changes the zoom as it says; the fit of a whole page is smaller than that of the width; \
                       the zoom stays between 10 % and 800 %.",
        },
        |app, _| {
            app.press("Home")?;
            let fit_width = zoom(app)?;
            check(fit_width > 0.5 && fit_width < 3.0, format!("fit width {fit_width}"))?;
            app.click("zoom-in")?;
            wait_zoom(app, "more zoom", |zoom| zoom > fit_width)?;
            let stepped = zoom(app)?;
            // A fixed zoom has a number for a name
            let label = app.text_of("zoom-level")?;
            check(label.split(' ').next_back().and_then(|last| last.strip_suffix('%')).is_some_and(|n| n.parse::<u32>().is_ok()), format!("it says {label}"))?;
            // And back
            app.click("zoom-out")?;
            wait_zoom(app, "less zoom", |zoom| zoom < stepped)?;
            // From the list of presets
            app.click("zoom-level")?;
            app.click("choice-zoom-1.5")?;
            wait_zoom(app, "150 %", |zoom| zoom == 1.5)?;
            app.wait_text("status-bar", "150%")?;
            // The same by keys
            app.press("ControlOrMeta+0")?;
            wait_zoom(app, "100 %", |zoom| zoom == 1.0)?;
            app.press("ControlOrMeta+1")?;
            app.wait_text("zoom-level", "Fit width")?;
            app.press("ControlOrMeta+2")?;
            app.wait_text("zoom-level", "Fit page")?;
            let fit_page = zoom(app)?;
            check(fit_page < fit_width, format!("fit page {fit_page}, fit width {fit_width}"))?;
            app.click("fit-dropdown")?;
            app.click("choice-actual")?;
            wait_zoom(app, "100 %", |zoom| zoom == 1.0)?;
            // As a pinch on a trackpad
            app.wheel(VIEWPORT, -240.0, Some("ControlOrMeta"))?;
            wait_zoom(app, "more zoom by the wheel", |zoom| zoom > 1.0)?;
            // More steps than there are up to either end
            for _ in 0..20 {
                app.press("ControlOrMeta+=")?;
            }
            check_eq(&zoom(app)?, &8.0, "upper limit")?;
            for _ in 0..30 {
                app.press("ControlOrMeta+-")?;
            }
            check_eq(&zoom(app)?, &0.1, "lower limit")?;
            app.press("ControlOrMeta+1")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-29] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap",
            input: "`Quarterly report.docx`, open.",
            flow: "1) Ctrl+= 12 times. 2) Count the tiles. 3) Scroll 3000 points down inside the page.",
            purpose: "Sharp text at any zoom without a picture of a size that no memory holds.",
            expected: "At a zoom of 6 or more there are 1 to 40 tiles, others after scrolling, and no picture of a whole \
                       page has a side of 5000 pixels.",
        },
        |app, _| {
            app.press("Home")?;
            for _ in 0..12 {
                app.press("ControlOrMeta+=")?;
            }
            // Below it a page has one picture
            wait_zoom(app, "a zoom of 6", |zoom| zoom >= 6.0)?;
            // Tiles come once the zoom has stood still
            app.wait_until("a tile", Duration::from_secs(15), |app| Ok(app.count("page-tile")? > 0))?;
            app.settle()?;
            // Their places on the page, not on the screen
            let places = |app: &mut App| -> Result<Vec<i64>> {
                let page = frames(app)?.first_key_value().ok_or("no page")?.1[1];
                let tiles = app.all_by_id("page-tile")?;
                tiles.iter().map(|tile| Ok((bounds(tile)?[1] - page).round() as i64)).collect()
            };
            let before = places(app)?;
            check((1..=40).contains(&before.len()), format!("{} tiles", before.len()))?;
            // Further down the same page
            app.wheel(VIEWPORT, 3000.0, None)?;
            app.wait_until("other tiles", LIMIT, |app| Ok(places(app)?.iter().any(|top| !before.contains(top))))?;
            let side = shown(app, "largestPicture")?;
            check(side > 0.0 && side < 5000.0, format!("a picture with a side of {side} pixels"))?;
            app.press("ControlOrMeta+1")
        },
    );
}

/// The headings of `Style guide.docx` in their order.
const HEADINGS: [&str; 9] =
    ["Introduction", "Purpose", "Scope", "Limits", "Method", "Results", "Summary", "Discussion", "Appendix"];

/// The texts of the pages in view, one after the other.
fn text_layer(app: &mut App) -> Result<String> {
    Ok(app.all_by_id("text-run")?.iter().map(Node::value).collect())
}

/// Clicks the heading or link that is called `name`.
fn click_named(app: &mut App, id: &str, name: &str) -> Result {
    let nodes = app.all_by_id(id)?;
    let nth = nodes.iter().position(|node| node.label() == name).ok_or_else(|| format!("no {id} {name}"))?;
    app.click_nth(id, nth)
}

fn wait_heading(app: &mut App, name: &str) -> Result {
    app.wait_until(&format!("the heading {name}"), LIMIT, |app| {
        // The heading of the page being read
        Ok(app.all_by_id("outline-row")?.iter().any(|row| row.is("selected") && row.label() == name))
    })
}

/// Waits for a number of rows in the outline.
fn wait_rows(app: &mut App, count: usize) -> Result {
    app.wait_until(&format!("{count} headings"), LIMIT, |app| Ok(app.count("outline-row")? == count))
}

/// Outline, links and text: what stands in the document.
fn contents(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-30] the outline shows three levels, collapses and expands, follows the page, and jumps to a \
                   heading",
            input: "`Style guide.docx` with nine headings on three levels.",
            flow: "1) Open the outline tab. 2) Close and open \"Introduction\". 3) Click \"Method\", then \"Appendix\". \
                   4) Back to the thumbnails.",
            purpose: "A long document is read by its headings.",
            expected: "Nine rows, indented by level; six while the first is closed; the heading of the page is marked; the \
                       appendix is on the last page.",
        },
        |app, fixtures| {
            open(app, fixtures, "guide", "Style guide.docx")?;
            app.click("sidebar-tab-outline")?;
            wait_rows(app, HEADINGS.len())?;
            let rows = app.all_by_id("outline-row")?;
            check_eq(&rows.iter().map(Node::label).collect::<Vec<_>>(), &HEADINGS.to_vec(), "headings")?;
            // Indented by level
            let levels: Vec<_> = rows.iter().take(4).map(Node::level).collect();
            check_eq(&levels, &vec![Some(1), Some(2), Some(2), Some(3)], "levels")?;
            check(rows[0].is("expanded"), "open at first")?;
            // The chevron does not go to the heading
            app.click_nth("outline-toggle", 0)?;
            wait_rows(app, 6)?;
            check(!app.all_by_id("outline-row")?[0].is("expanded"), "closed")?;
            // Open again: nothing was lost
            app.click_nth("outline-toggle", 0)?;
            wait_rows(app, HEADINGS.len())?;
            // The page goes to the heading, and the mark follows the page
            click_named(app, "outline-row", "Method")?;
            wait_heading(app, "Method")?;
            check(page_box(app)? > 1, "Method is not on the first page")?;
            click_named(app, "outline-row", "Appendix")?;
            wait_heading(app, "Appendix")?;
            let count = shown(app, "count")? as usize;
            app.expect_page(count)?;
            // The tabs change places
            app.click("sidebar-tab-thumbs")?;
            app.wait_for("thumbnail")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-32] links: web and mail ask first, scripts and files are blocked with a message, internal links \
                   navigate",
            input: "The links on page 1 of `Style guide.docx`.",
            flow: "1) Click the web link: cancel, then open. 2) Click the mail link and cancel. 3) Click the script link and \
                   the file link. 4) Click the link to the appendix.",
            purpose: "A document cannot start anything by itself, and the user sees where a link leads.",
            expected: "Only the confirmed address reaches the system; blocked links show a message and no question; the \
                       last link changes the page.",
        },
        |app, _| {
            const WEB: &str = "https://example.com/guide";
            app.press("Home")?;
            app.wait_for("page-link")?;
            // Declined: nothing leaves the app
            let before = app.opened_links()?.len();
            click_named(app, "page-link", WEB)?;
            app.wait_text("link-url", WEB)?;
            app.click("link-cancel")?;
            app.wait_gone("link-modal")?;
            check_eq(&app.opened_links()?.len(), &before, "addresses after Cancel")?;
            // Confirmed: the system gets exactly this address
            click_named(app, "page-link", WEB)?;
            app.click("link-open")?;
            app.wait_gone("link-modal")?;
            app.wait_until("the address", LIMIT, |app| Ok(app.opened_links()?.len() > before))?;
            check_eq(&app.opened_links()?.split_off(before), &vec![WEB.to_owned()], "opened")?;
            // Mail asks as well
            click_named(app, "page-link", "mailto:team@example.com")?;
            app.wait_text("link-url", "mailto:team@example.com")?;
            // Declined too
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
            // The last link leads to the appendix
            let last = app.count("page-link")?.checked_sub(1).ok_or("no link")?;
            app.click_nth("page-link", last)?;
            app.wait_until("another page", LIMIT, |app| Ok(page_box(app)? > 1))?;
            check_eq(&app.count("link-modal")?, &0, "questions about an internal link")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-33] selecting text and copying it puts the document's text on the clipboard",
            input: "`Quarterly report.docx`.",
            flow: "1) Drag the mouse over the line with \"Paragraph 0\". 2) Press Ctrl+C.",
            purpose: "Text can be taken out of a document that is drawn as a picture.",
            expected: "The clipboard has the words of the line, and more than five runs are there for a screen reader.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            app.wait_for("text-run")?;
            // Nothing is selected yet, so nothing is copied
            let before = app.clipboard_text()?;
            app.press("ControlOrMeta+c")?;
            app.settle()?;
            check_eq(&app.clipboard_text()?, &before, "clipboard without a selection")?;
            let runs = app.all_by_id("text-run")?;
            let line = runs.iter().find(|run| run.value().contains("Paragraph 0")).ok_or("no Paragraph 0")?;
            let ([x, y, width, height], [left, top, ..]) =
                (bounds(line)?, bounds(app.all_by_id("text-layer")?.first().ok_or("no text")?)?);
            // From the left end of the line to its right end
            app.drag("text-layer", (x - left, y - top + height / 2.0), (width, 0.0))?;
            app.settle()?;
            app.press("ControlOrMeta+c")?;
            app.wait_until("the text", LIMIT, |app| Ok(app.clipboard_text()?.contains("Paragraph 0")))?;
            check(runs.len() > 5, format!("{} runs", runs.len()))
        },
    );
    session.test(
        Case {
            name: "[F-DESK-34] the review markup and field code switches change what the page shows",
            input: "`Review draft.docx` with an insertion, a deletion and a date field.",
            flow: "1) Switch the markup off and on. 2) Switch the field codes on and off.",
            purpose: "A draft can be read as it will be, and a field as it is written.",
            expected: "The deleted words go and come back, the inserted ones stay; `DATE` shows only with field codes.",
        },
        |app, fixtures| {
            open(app, fixtures, "features", "Review draft.docx")?;
            app.wait_until("the deleted words", LIMIT, |app| Ok(text_layer(app)?.contains("removed")))?;
            cycle_more(app, "markup", "Off")?;
            // The page is laid out anew without them
            let is_clean = |text: &str| !text.is_empty() && !text.contains("removed");
            app.wait_until("no deleted words", LIMIT, |app| Ok(is_clean(&text_layer(app)?)))?;
            check(text_layer(app)?.contains("inserted"), "the inserted words stay")?;
            cycle_more(app, "markup", "On")?;
            app.wait_until("the deleted words again", LIMIT, |app| Ok(text_layer(app)?.contains("removed")))?;
            // A field shows its result until its code is asked for
            check(!text_layer(app)?.contains("DATE"), "a result at first")?;
            cycle_more(app, "field-codes", "On")?;
            app.wait_until("the code", LIMIT, |app| Ok(text_layer(app)?.contains("DATE")))?;
            cycle_more(app, "field-codes", "Off")?;
            let is_result = |text: &str| !text.is_empty() && !text.contains("DATE");
            app.wait_until("the result again", LIMIT, |app| Ok(is_result(&text_layer(app)?)))
        },
    );
}

fn looks(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-31] pages in a document can differ in size: the landscape section has a wide page and a wide \
                   thumbnail",
            input: "`Style guide.docx`, whose last section is landscape.",
            flow: "1) Open it and press End. 2) Measure the last page and its thumbnail. 3) Press Home and measure page 1.",
            purpose: "Each page keeps its own shape.",
            expected: "The last page and its thumbnail are wider than high; page 1 is higher than wide.",
        },
        |app, fixtures| {
            open(app, fixtures, "guide", "Style guide.docx")?;
            // The landscape section is the last one
            app.press("End")?;
            let count = shown(app, "count")? as usize;
            app.wait_until("the last page", LIMIT, |app| Ok(frames(app)?.contains_key(&count)))?;
            let [_, _, width, height] = frames(app)?.get(&count).copied().ok_or("no last page")?;
            check(width > height, format!("the last page is {width} x {height}"))?;
            // Its picture in the sidebar has the same shape
            let thumbnail = app.all_by_id("thumbnail")?.pop().ok_or("no thumbnail")?;
            check_eq(&number_in(&thumbnail), &count, "last thumbnail")?;
            let height = bounds(&thumbnail)?[3] - THUMBNAIL_FRAME;
            check(height < THUMBNAIL_WIDTH, format!("the last thumbnail is {THUMBNAIL_WIDTH} x {height}"))?;
            // The section before it is upright
            app.press("Home")?;
            app.expect_page(1)?;
            let [_, _, width, height] = frames(app)?.get(&1).copied().ok_or("no first page")?;
            check(height > width, format!("the first page is {width} x {height}"))
        },
    );
    session.test(
        Case {
            name: "[F-DESK-35] paper colours: white by default, dark and sepia on request; pages stay white when the app \
                   theme is dark",
            input: "`Style guide.docx`, open.",
            flow: "1) Choose Paper three times: Dark, Sepia, White. 2) Choose the dark theme and the light one again.",
            purpose: "The paper is a choice of its own; a dark app does not darken a document.",
            expected: "White, dark, yellowish and white paper; with the dark theme the page is still white.",
        },
        |app, _| {
            app.settle()?;
            let first = paper(app)?;
            check(is_white(first), format!("the paper is {first:?}"))?;
            // Each choice moves on to the next paper
            cycle_more(app, "paper", "Dark")?;
            app.wait_until("dark paper", LIMIT, |app| Ok(paper(app)?[0] < 80))?;
            cycle_more(app, "paper", "Sepia")?;
            let is_sepia = |[r, _, b]: [u8; 3]| r > 200 && b < 235 && r - b > 10;
            app.wait_until("sepia paper", LIMIT, |app| Ok(is_sepia(paper(app)?)))?;
            cycle_more(app, "paper", "White")?;
            app.wait_until("white paper", LIMIT, |app| Ok(is_white(paper(app)?)))?;
            // The theme is for what is around the page
            cycle_more(app, "theme", "Dark")?;
            check_eq(&app.state("settings")?["appTheme"].as_str(), &Some("dark"), "theme")?;
            app.settle()?;
            let themed = paper(app)?;
            check(is_white(themed), format!("the paper is {themed:?} in the dark theme"))?;
            // As it was, for the cases that follow
            cycle_more(app, "theme", "Light")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-36] page layout: single page shows one page at a time, two pages shows spreads, continuous \
                   scrolls",
            input: "`Quarterly report.docx`, on page 3.",
            flow: "1) Choose Layout: Single page, and go to the next page. 2) Two pages. 3) Continuous.",
            purpose: "Three ways to read, and the reader stays where they are.",
            expected: "One page, 3 and then 4. Then two pages in one row, both whole in the window. Then one page in each \
                       row. The status bar names the layout.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            // Not the first page, to see that the place is kept
            type_page(app, "3")?;
            app.expect_page(3)?;
            cycle_more(app, "layout", "Single page")?;
            let only = |app: &mut App| -> Result<Vec<usize>> { Ok(frames(app)?.into_keys().collect()) };
            app.wait_until("one page", LIMIT, |app| Ok(only(app)?.len() == 1))?;
            check_eq(&(page_box(app)?, only(app)?), &(3, vec![3]), "page kept")?;
            // The one page is replaced by the next
            app.click("pager-next")?;
            app.expect_page(4)?;
            check_eq(&only(app)?, &vec![4], "next page")?;
            check(app.text_of("status-bar")?.contains("Single page"), "status bar")?;
            // Page 1 stands alone, then 2 and 3, 4 and 5
            cycle_more(app, "layout", "Two pages")?;
            app.wait_until("two pages", LIMIT, |app| Ok(frames(app)?.len() >= 2))?;
            let pages: Vec<[f64; 4]> = frames(app)?.into_values().collect();
            let is_pair = |a: &[f64; 4], b: &[f64; 4]| a[1] == b[1] && a[0] != b[0];
            check(pages.iter().any(|a| pages.iter().any(|b| is_pair(a, b))), format!("no two in a row: {pages:?}"))?;
            check(app.text_of("status-bar")?.contains("Two pages"), "status bar")?;
            // The fit is that of both pages: nothing is cut off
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
            })
        },
    );
}

fn around(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-37] the properties dialog shows the document's facts and closes with Escape or Done",
            input: "`Quarterly report.docx`, open.",
            flow: "1) Click the file name. 2) Escape. 3) Click it again and choose Done.",
            purpose: "What the file is, without another program.",
            expected: "Name, DOCX, a size in KB and 8 pages; no word of a password. Both ways close it.",
        },
        |app, _| {
            app.click("file-chip")?;
            app.wait_for("info-modal")?;
            // A row has a name and a value
            let rows = app.all_by_id("info-row")?;
            let text: String = rows.iter().map(|row| format!("{} {}; ", row.label(), row.value())).collect();
            for expected in ["Quarterly report.docx", "DOCX", "KB", "Pages 8"] {
                check(text.contains(expected), format!("no {expected} in {text}"))?;
            }
            check(!text.contains("Password protected"), "it says it is protected")?;
            // First with the key
            app.press("Escape")?;
            app.wait_gone("info-modal")?;
            // The button as well
            app.click("file-chip")?;
            app.click("info-done")?;
            app.wait_gone("info-modal")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-38] the sidebar toggles with F4 and the button, and the status bar can be hidden",
            input: "`Quarterly report.docx`, open and fitted to the width.",
            flow: "1) F4. 2) The button. 3) F4 twice. 4) Status bar off and on in the More menu.",
            purpose: "More room for the page.",
            expected: "The sidebar goes and comes back, the button shows its state, and the page is larger without it. The \
                       status bar goes and comes back.",
        },
        |app, _| {
            check_eq(&app.count("sidebar")?, &1, "sidebar")?;
            // With the key, then with the button
            app.press("F4")?;
            app.wait_gone("sidebar")?;
            check(!app.by_id("sidebar-toggle")?.is("toggled"), "the button is still pressed")?;
            app.click("sidebar-toggle")?;
            app.wait_for("sidebar")?;
            // The page gets the room
            let open = zoom(app)?;
            app.press("F4")?;
            app.wait_gone("sidebar")?;
            wait_zoom(app, "a larger page", |zoom| zoom > open)?;
            app.press("F4")?;
            app.wait_for("sidebar")?;
            // The bar at the bottom has only the menu
            cycle_more(app, "status", "Off")?;
            // It takes no room when it is off
            check_eq(&app.count("status-bar")?, &0, "status-bar")?;
            cycle_more(app, "status", "On")?;
            app.wait_for("status-bar")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-39] arrow keys scroll the focused page list natively",
            input: "`Quarterly report.docx`, open.",
            flow: "1) Press Home and click the list. 2) Press the down arrow five times. 3) Go home.",
            purpose: "Reading on by a few lines.",
            expected: "The list has scrolled down.",
        },
        |app, _| {
            app.press("Home")?;
            app.expect_page(1)?;
            // A click gives it the focus
            app.click_at(VIEWPORT, 20.0, 300.0, None)?;
            let before = scroll_top(app)?;
            // One press is a few lines
            for _ in 0..5 {
                app.press("ArrowDown")?;
            }
            let after = scroll_top(app)?;
            check(after > before, format!("from {before} to {after}"))?;
            app.go_home()
        },
    );
}
