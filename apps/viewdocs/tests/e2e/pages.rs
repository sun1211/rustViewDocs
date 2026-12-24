//! What the specs of all documents with pages do and look at.

use std::collections::BTreeMap;
use std::time::Duration;

use vd_contracts::Bitmap;
use vd_e2e_client::{App, Fixtures, Node, Result, check, check_eq};
use vd_test_support::images::read_png;

use crate::states::wait_drawn;

pub const LIMIT: Duration = Duration::from_secs(10);
/// `.vd-thumb`: the width of the picture, and what the space and the number add to its height.
pub const THUMBNAIL_WIDTH: f64 = 120.0;
pub const THUMBNAIL_FRAME: f64 = 6.0 + 4.0 + 16.0 + 6.0;
pub const VIEWPORT: &str = "paged-viewport";

/// One value of the active document.
pub fn shown(app: &mut App, key: &str) -> Result<f64> {
    let documents = app.state("documents")?;
    let list = documents["list"].as_array().cloned().unwrap_or_default();
    // The state lists all open documents
    let active = list.iter().find(|document| document["id"] == documents["active"]);
    active.and_then(|document| document[key].as_f64()).ok_or_else(|| format!("no {key}"))
}

pub fn zoom(app: &mut App) -> Result<f64> {
    // A fit follows the size of the window a frame or two later
    app.settle()?;
    shown(app, "zoom")
}

pub fn wait_zoom(app: &mut App, what: &str, is_so: impl Fn(f64) -> bool) -> Result {
    app.wait_until(what, LIMIT, |app| Ok(is_so(shown(app, "zoom")?)))
}

pub fn bounds(node: &Node) -> Result<[f64; 4]> {
    node.bounds().ok_or_else(|| "an element without a place".to_owned())
}

/// The page number in a name such as "Page 3".
pub fn number_in(node: &Node) -> usize {
    let digits: String = node.label().chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

/// The drawn pages by their number, with left, top, width and height.
pub fn frames(app: &mut App) -> Result<BTreeMap<usize, [f64; 4]>> {
    app.settle()?;
    let nodes = app.all_by_id("page-frame")?;
    nodes.iter().map(|node| Ok((number_in(node), bounds(node)?))).collect()
}

pub fn page_box(app: &mut App) -> Result<usize> {
    let value = app.by_id("pager-input")?.value().to_owned();
    value.parse().map_err(|_| format!("the page box says {value}"))
}

/// The pixels of the window inside an element, red, green, blue and alpha.
pub fn pixels_of(app: &mut App, id: &str) -> Result<Vec<[u8; 4]>> {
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
pub fn paper(app: &mut App) -> Result<[u8; 3]> {
    app.pixel_at("page-canvas", 8.0, 8.0)
}

pub fn is_white(colour: [u8; 3]) -> bool {
    colour.iter().all(|value| *value > 245)
}

/// Types over what stands in the page box.
pub fn type_page(app: &mut App, text: &str) -> Result {
    app.click("pager-input")?;
    // The old number is replaced, not added to
    app.press("ControlOrMeta+a")?;
    app.type_text(text)?;
    app.press("Enter")
}

/// Chooses an item of the More menu, which changes its value, and waits until the menu shows the new one.
pub fn cycle_more(app: &mut App, item: &str, value: &str) -> Result {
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

pub fn open(app: &mut App, fixtures: &Fixtures, key: &str, name: &str) -> Result {
    app.open_and_wait(&fixtures.path(key)?, name, "page-canvas")
}

/// Types into the find bar, which it opens, and waits until the count says what is expected.
pub fn search(app: &mut App, query: &str, count: &str) -> Result {
    app.press("ControlOrMeta+f")?;
    app.wait_for("search-bar")?;
    // The field may still have the last query
    app.click("search-input")?;
    app.press("ControlOrMeta+a")?;
    app.type_text(query)?;
    wait_count(app, count)
}

pub fn wait_count(app: &mut App, count: &str) -> Result {
    app.wait_until(&format!("the count \"{count}\""), LIMIT, |app| Ok(app.text_of("search-count")? == count))
}

/// How many marks are drawn: the one the reader is at, and the others.
pub fn marks(app: &mut App) -> Result<(usize, usize)> {
    Ok((app.count("search-hit-current")?, app.count("search-hit")?))
}

/// The texts of the pages in view, one after the other.
pub fn text_layer(app: &mut App) -> Result<String> {
    Ok(app.all_by_id("text-run")?.iter().map(Node::value).collect())
}

/// Clicks the heading or link that is called `name`.
pub fn click_named(app: &mut App, id: &str, name: &str) -> Result {
    let nodes = app.all_by_id(id)?;
    let nth = nodes.iter().position(|node| node.label() == name).ok_or_else(|| format!("no {id} {name}"))?;
    app.click_nth(id, nth)
}

pub fn wait_heading(app: &mut App, name: &str) -> Result {
    app.wait_until(&format!("the heading {name}"), LIMIT, |app| {
        // The heading of the page being read
        Ok(app.all_by_id("outline-row")?.iter().any(|row| row.is("selected") && row.label() == name))
    })
}

/// Waits for a number of rows in the outline.
pub fn wait_rows(app: &mut App, count: usize) -> Result {
    app.wait_until(&format!("{count} headings"), LIMIT, |app| Ok(app.count("outline-row")? == count))
}

/// The window as it is drawn.
fn window_picture(app: &mut App) -> Result<Bitmap> {
    let path = std::env::temp_dir().join(format!("viewdocs-page-{}.png", std::process::id()));
    app.shot(&path)?;
    // Read back at once, so nothing stays in the folder
    let window = read_png(&path).map_err(|error| error.to_string())?;
    std::fs::remove_file(&path).ok();
    Ok(window)
}

/// One page in a picture of the window, read by places on the page in points.
pub struct PagePicture {
    window: Bitmap,
    /// The corner of the page, in pixels.
    corner: [f64; 2],
    /// Pixels of the window for each point of the page.
    scale: f64,
}

impl PagePicture {
    /// The page with this number, which is `width` points wide. Sharp, and drawn to the end.
    pub fn take(app: &mut App, number: usize, width: f64) -> Result<Self> {
        wait_drawn(app)?;
        let frame = *frames(app)?.get(&number).ok_or_else(|| format!("page {number} is not drawn"))?;
        // Elements are placed in points of the window
        let scale = app.window()?["scale"].as_f64().ok_or("no scale")?;
        let corner = [frame[0] * scale, frame[1] * scale];
        Ok(Self { window: window_picture(app)?, corner, scale: frame[2] * scale / width })
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let at = (y as usize * self.window.width as usize + x as usize) * 4;
        // Beyond the window there is nothing, which no test expects
        self.window.rgba.get(at..at + 3).and_then(|rgb| rgb.try_into().ok()).unwrap_or([1, 2, 3])
    }

    /// The pixel at a place on the page.
    pub fn at(&self, x: f64, y: f64) -> [u8; 3] {
        let [left, top] = self.corner;
        self.pixel((left + x * self.scale) as u32, (top + y * self.scale) as u32)
    }

    /// Fails unless the pixel at a place has this colour, give or take `most` in each channel.
    pub fn check(&self, what: &str, (x, y): (f64, f64), colour: [u8; 3], most: u8) -> Result {
        let is = self.at(x, y);
        check(near(is, colour, most), format!("{what}: {is:?} at {x}, {y}, not {colour:?}"))
    }

    /// How many pixels between two corners are as wanted.
    pub fn count(&self, [left, top, right, bottom]: [f64; 4], is_wanted: impl Fn([u8; 3]) -> bool) -> usize {
        let place = |at: f64, corner: f64| (corner + at * self.scale).round() as u32;
        let (columns, rows) = (
            place(left, self.corner[0])..place(right, self.corner[0]),
            place(top, self.corner[1])..place(bottom, self.corner[1]),
        );
        // Each pixel once
        rows.flat_map(|y| columns.clone().map(move |x| (x, y))).filter(|(x, y)| is_wanted(self.pixel(*x, *y))).count()
    }
}

pub fn near(is: [u8; 3], wanted: [u8; 3], most: u8) -> bool {
    is.iter().zip(wanted).all(|(is, wanted)| is.abs_diff(wanted) <= most)
}

pub fn is_letter_white(colour: [u8; 3]) -> bool {
    colour.iter().all(|value| *value > 235)
}

/// Goes to a page with the page box and waits until it is drawn.
pub fn show_page(app: &mut App, number: usize) -> Result {
    type_page(app, &number.to_string())?;
    app.expect_page(number)?;
    app.wait_until(&format!("page {number}"), LIMIT, |app| Ok(frames(app)?.contains_key(&number)))
}

/// What stands around the first page of a document that was just opened.
pub fn check_start(app: &mut App, pages: usize, fit: &str) -> Result {
    check(app.text_of("file-chip")?.contains("View only"), "no \"View only\"")?;
    check_total(app, pages)?;
    check_eq(&page_box(app)?, &1, "page box")?;
    // The two bars
    check_eq(&app.text_of("status-left")?, &format!("Page 1 of {pages}"), "status bar")?;
    app.wait_text("zoom-level", fit)?;
    // The sidebar
    app.wait_for("thumbnail")?;
    let thumbnails = app.all_by_id("thumbnail")?;
    check_eq(&thumbnails.len(), &pages, "thumbnails")?;
    check(thumbnails[0].is("selected"), "thumbnail 1 is not the current one")
}

pub fn check_total(app: &mut App, pages: usize) -> Result {
    let total = app.text_of("pager-total")?;
    check(total.contains(&format!("/ {pages}")), format!("{total}, not {pages} pages"))
}

/// Height by width of a page, and of every thumbnail.
pub fn shape(app: &mut App, number: usize) -> Result<f64> {
    let [_, _, width, height] = *frames(app)?.get(&number).ok_or_else(|| format!("page {number} is not drawn"))?;
    Ok(height / width)
}

pub fn thumbnail_shapes(app: &mut App) -> Result<Vec<f64>> {
    let thumbnails = app.all_by_id("thumbnail")?;
    // All pictures are of one width
    thumbnails.iter().map(|node| Ok((bounds(node)?[3] - THUMBNAIL_FRAME) / THUMBNAIL_WIDTH)).collect()
}

/// Scrolls the list until the middle of a thumbnail is in view; the tabs above cover what has scrolled away.
fn show_thumbnail(app: &mut App, number: usize) -> Result {
    let [_, top, _, height] = bounds(&app.all_by_id("thumbnail")?[number - 1])?;
    let [_, tabs, _, tabs_height] = bounds(&app.by_id("sidebar-tab-thumbs")?)?;
    let [_, sidebar, _, sidebar_height] = bounds(&app.by_id("sidebar")?)?;
    // A click goes to the middle
    let middle = top + height / 2.0;
    if (tabs + tabs_height..sidebar + sidebar_height).contains(&middle) {
        return Ok(());
    }
    // To the middle of the sidebar, or as far as the list goes
    app.wheel("sidebar", middle - (sidebar + sidebar_height / 2.0), None)?;
    app.settle()
}

/// Clicks the thumbnail of a page, which then is the current one.
pub fn click_thumbnail(app: &mut App, number: usize) -> Result {
    // Out of view, the click would reach what lies over the list
    show_thumbnail(app, number)?;
    app.click_nth("thumbnail", number - 1)?;
    app.expect_page(number)?;
    app.wait_until("the current thumbnail", LIMIT, |app| Ok(app.all_by_id("thumbnail")?[number - 1].is("selected")))
}

/// Ctrl+G, a number and Enter.
pub fn go_to(app: &mut App, number: usize) -> Result {
    app.press("ControlOrMeta+g")?;
    app.wait_for("goto-input")?;
    // The page being read stands in the field, selected
    app.type_text(&number.to_string())?;
    app.press("Enter")
}

/// A number past the end leaves the reader where they are, and the field stays open to change it.
pub fn check_refused(app: &mut App, stays: usize) -> Result {
    // No document of these specs has so many
    go_to(app, 99)?;
    app.settle()?;
    check_eq(&(page_box(app)?, app.count("goto-input")?), &(stays, 1), "page, and fields after page 99")?;
    app.press("Escape")?;
    app.wait_gone("goto-input")
}

/// Searches for a word that is there `total` times and steps through its matches with the keys, over both ends.
pub fn check_steps(app: &mut App, word: &str, total: usize) -> Result {
    // The first match is the current one
    search(app, word, &format!("1 of {total}"))?;
    app.wait_for("search-hit-current")?;
    check_eq(&marks(app)?.0, &1, "current marks")?;
    // Before the first comes the last
    for (key, at) in [("Enter", 2), ("Shift+Enter", 1), ("Shift+Enter", total)] {
        app.press(key)?;
        wait_count(app, &format!("{at} of {total}"))?;
    }
    Ok(())
}

/// Match case with a query in capitals finds nothing, which is said in words; then the bar is closed.
pub fn check_match_case(app: &mut App, capitals: &str, total: usize) -> Result {
    // Found without the switch
    search(app, capitals, &format!("1 of {total}"))?;
    app.click("search-match-case")?;
    wait_count(app, "No results")?;
    check_eq(&marks(app)?, &(0, 0), "marks without results")?;
    // Without it they are back
    app.click("search-match-case")?;
    wait_count(app, &format!("1 of {total}"))?;
    close_search(app)
}

pub fn close_search(app: &mut App) -> Result {
    // Escape closes it from its field
    app.click("search-input")?;
    app.press("Escape")?;
    app.wait_gone("search-bar")?;
    app.wait_gone("search-hit-current")
}

/// Drags the mouse over the line with these words, copies it, and looks at the clipboard.
pub fn check_copy(app: &mut App, words: &str) -> Result {
    app.wait_until("the line", LIMIT, |app| Ok(text_layer(app)?.contains(words)))?;
    let runs = app.all_by_id("text-run")?;
    let line = bounds(runs.iter().find(|run| run.value().contains(words)).ok_or("no line")?)?;
    // From its left end to its right end; the place is told from the first page that is drawn
    let [left, top, ..] = bounds(app.all_by_id("text-layer")?.first().ok_or("no text")?)?;
    app.drag("text-layer", (line[0] - left, line[1] - top + line[3] / 2.0), (line[2], 0.0))?;
    app.settle()?;
    // The clipboard of the test, not that of the user
    app.press("ControlOrMeta+c")?;
    app.wait_until("the text", LIMIT, |app| Ok(app.clipboard_text()?.contains(words)))
}

/// White, dark, yellowish and white again. `corner` reads the colour that is looked at.
pub fn check_papers(app: &mut App, corner: impl Fn(&mut App) -> Result<[u8; 3]>, light: u8, dark: u8) -> Result {
    // A jump may still be on its way
    app.settle()?;
    let is_light = |colour: [u8; 3]| colour.iter().all(|value| *value > light);
    app.wait_until("light paper", LIMIT, |app| Ok(is_light(corner(app)?)))?;
    let first = corner(app)?;
    // Each choice moves on to the next paper
    cycle_more(app, "paper", "Dark")?;
    app.wait_until("dark paper", LIMIT, |app| Ok(corner(app)?[0] < dark))?;
    cycle_more(app, "paper", "Sepia")?;
    app.wait_until("sepia paper", LIMIT, |app| corner(app).map(|[r, _, b]| r > 180 && r.saturating_sub(b) > 10))?;
    cycle_more(app, "paper", "White")?;
    app.wait_until("the first paper again", LIMIT, |app| Ok(near(corner(app)?, first, 2)))
}

/// The More menu of pages that were laid out by somebody else, and the facts about the file.
pub fn check_menu_and_facts(app: &mut App, facts: &[&str]) -> Result {
    app.click("more-button")?;
    app.wait_for("more-layout")?;
    for id in ["layout", "paper", "status", "theme", "properties", "shortcuts"] {
        check_eq(&app.count(&format!("more-{id}"))?, &1, id)?;
    }
    // Of other kinds of documents
    for id in ["markup", "field-codes", "gridlines", "notes"] {
        check_eq(&app.count(&format!("more-{id}"))?, &0, id)?;
    }
    // The same key closes the menu and, below, the dialog
    app.press("Escape")?;
    app.wait_gone("more-layout")?;
    // The name in the bar opens the facts
    app.click("file-chip")?;
    app.wait_for("info-modal")?;
    let rows = app.all_by_id("info-row")?;
    let text: String = rows.iter().map(|row| format!("{} {}; ", row.label(), row.value())).collect();
    for fact in facts {
        check(text.contains(fact), format!("no {fact} in {text}"))?;
    }
    check(!text.contains("Password protected"), "it says it is protected")?;
    app.press("Escape")?;
    app.wait_gone("info-modal")
}

/// Opens a file that cannot be read, and answers what the app says about it.
pub fn open_bad(app: &mut App, fixtures: &Fixtures, key: &str, says: &str) -> Result<String> {
    app.open_file(&fixtures.path(key)?)?;
    app.wait_text("error-state", says)?;
    app.text_of("error-state")
}

/// The home screen names the format, and a file that was read before opens again from its list.
pub fn check_home(app: &mut App, format: &str, name: &str, pages: usize) -> Result {
    // Reached by the case before
    app.wait_for("empty-state")?;
    let home = app.text_of("empty-state")?;
    check(home.contains(format), format!("no {format} in {home}"))?;
    // Only its own entry
    let recent = app.all_by_id("recent-item")?;
    let nth =
        recent.iter().position(|item| item.label().contains(name)).ok_or_else(|| format!("no {name} in the list"))?;
    app.click_nth("recent-item", nth)?;
    app.expect_document(name)?;
    app.wait_for("page-canvas")?;
    app.dismiss_warnings()?;
    check_total(app, pages)?;
    app.go_home()
}
