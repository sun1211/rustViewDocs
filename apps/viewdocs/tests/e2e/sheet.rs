//! Workbooks: the grid with its headings and frozen rows, the selection and its sums, the keys, Go to, tabs and the sheet
//! list, zoom, gridlines, search, links, notes, copy, recalculation, charts and pictures, very large sheets, long texts.
// Ported: $SRC apps/desktop/e2e/specs/03-sheet.spec.mjs

use std::time::{Duration, Instant};

use vd_e2e_client::{App, Case, Fixtures, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, bounds, close_search, cycle_more, is_white, near, pixels_of, search, shown, wait_count};
use crate::states::wait_drawn;

pub fn suites() -> Vec<Suite> {
    // One app: each case goes on where the one before ended, as in v1.0
    vec![Suite { spec: "03-sheet", name: "Excel", launch: |_| Ok(Launch::default()), body: sheet }]
}

const GRID: &str = "sheet-scroll";
/// The left edges of the columns of the budget sheet at 100 %: row numbers, two columns of 97 px, then 84 px.
const COL_X: [f64; 8] = [46.0, 143.0, 241.0, 325.0, 409.0, 493.0, 577.0, 661.0];
/// Rows are 20 px high, below letters of 20 px.
const ROW: f64 = 20.0;
const BLUE: [u8; 3] = [26, 115, 232];
const GRIDLINE: [u8; 3] = [224, 224, 224];

fn sheet(session: &mut Session<'_>) -> Result {
    // In the order of v1.0
    reading(session);
    moving(session);
    sheets(session);
    looks(session);
    finding(session);
    cells(session);
    // Each of these opens files of its own
    files(session);
    long_text(session);
    Ok(())
}

/// The middle of a cell of the budget sheet, counted from 0.
fn middle(row: usize, col: usize) -> (f64, f64) {
    ((COL_X[col] + COL_X[col + 1]) / 2.0, ROW + (row as f64 + 0.5) * ROW)
}

fn click_cell(app: &mut App, row: usize, col: usize, held: Option<&str>) -> Result {
    let (x, y) = middle(row, col);
    app.click_at(GRID, x, y, held)
}

fn point_at(app: &mut App, row: usize, col: usize) -> Result {
    // In the window, not in the grid
    let [left, top, ..] = bounds(&app.by_id(GRID)?)?;
    let (x, y) = middle(row, col);
    app.move_mouse(left + x, top + y)
}

fn address(app: &mut App) -> Result<String> {
    Ok(app.by_id("cell-address")?.value().to_owned())
}

fn wait_address(app: &mut App, address: &str) -> Result {
    app.wait_until(&format!("the cell {address}"), LIMIT, |app| Ok(self::address(app)? == address))
}

fn formula(app: &mut App) -> Result<String> {
    Ok(app.by_id("cell-formula")?.value().to_owned())
}

fn wait_formula(app: &mut App, start: &str) -> Result {
    // It is read after the cell was selected
    app.wait_until(&format!("the formula {start}"), LIMIT, |app| Ok(formula(app)?.starts_with(start)))
}

/// "Sum: 16,134", "Average: 1,344.5" and "Count: 12"; empty without a range.
fn stats(app: &mut App) -> Result<[String; 3]> {
    Ok([app.text_of("sheet-stats-sum")?, app.text_of("sheet-stats-average")?, app.text_of("sheet-stats-count")?])
}

fn wait_stats(app: &mut App, wanted: [&str; 3]) -> Result {
    app.wait_until(&format!("the sums {wanted:?}"), LIMIT, |app| Ok(stats(app)? == wanted))
}

fn wait_status(app: &mut App, part: &str) -> Result {
    app.wait_text("status-left", part)
}

fn go_to(app: &mut App, cell: &str) -> Result {
    app.press("ControlOrMeta+g")?;
    app.wait_for("goto-input")?;
    // It opens with the active cell, which is selected and so replaced
    app.press("ControlOrMeta+a")?;
    app.type_text(cell)?;
    app.press("Enter")
}

fn open_book(app: &mut App, fixtures: &Fixtures, key: &str, name: &str) -> Result {
    app.open_and_wait(&fixtures.path(key)?, name, GRID)?;
    wait_drawn(app)
}

fn click_tab(app: &mut App, name: &str) -> Result {
    // By its name, as a reader finds it
    let tabs = app.all_by_id("sheet-tab")?;
    let nth = tabs.iter().position(|tab| tab.label() == name).ok_or_else(|| format!("no tab {name}"))?;
    app.click_nth("sheet-tab", nth)?;
    wait_status(app, name)
}

fn scroll_of(app: &mut App) -> Result<(f64, f64)> {
    app.by_id(GRID)?.scroll().ok_or_else(|| "the grid does not say where it is".to_owned())
}

fn check_pixel(app: &mut App, what: &str, (x, y): (f64, f64), wanted: [u8; 3], most: u8) -> Result {
    let is = app.pixel_at(GRID, x, y)?;
    check(near(is, wanted, most), format!("{what}: {is:?} at {x}, {y}, not {wanted:?}"))
}

fn reading(session: &mut Session<'_>) {
    session.setup(
        Case {
            name: "[F-DESK-45] opens a workbook: the grid is painted with a frozen header, headings, formats, cell bar, tabs and no pager",
            input: "`Budget 2026.xlsx`: 81 rows of 7 columns with a blue header row, and three sheets.",
            flow: "1) Open it. 2) Look at the bars. 3) Look at a pixel of the header row.",
            purpose: "A workbook is read as cells, not as pages, and nothing can be changed.",
            expected: "A1 = Region, three tabs, \"Sales, 81 rows × 7 columns\", 100 %, no pager and no fit; the text field is read-only.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            open_book(app, fixtures, "budget", "Budget 2026.xlsx")?;
            // 1. The bars
            check(app.text_of("file-chip")?.contains("View only"), "no \"View only\"")?;
            wait_formula(app, "Region")?;
            check_eq(&address(app)?, &"A1".to_owned(), "address")?;
            check_eq(&(app.count("pager-input")? + app.count("fit-dropdown")?), &0, "pager and fit")?;
            check_eq(&app.count("sheet-tab")?, &3, "tabs")?;
            wait_status(app, "Sales, 81 rows × 7 columns")?;
            check(app.text_of("status-bar")?.contains("100%"), "no zoom in the status bar")?;
            // 2. The header row has the fill of the file
            check_pixel(app, "the header", (130.0, 24.0), BLUE, 12)?;
            // 3. Nothing to type into but the field of the formula, which says that it is read-only
            check_eq(&app.all_by_role("TextInput")?.len(), &0, "fields for one line")?;
            check(app.text_of("cell-bar")?.contains("read-only"), "no \"read-only\"")
        },
    );
}

fn moving(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-46] selecting cells: click, shift+click and drag update the address, the formula and the quick stats",
            input: "The budget sheet.",
            flow: "1) Click C4. 2) Shift+click E7. 3) Drag from C2 to D3. 4) Click A2, then Shift+click B4.",
            purpose: "The selected cells are added up without a formula.",
            expected: "1148 in the field; 16,134 / 1,344.5 / 12 for C4:E7; a count of 4; \"–\" as the average of words.",
        },
        |app, _| {
            click_cell(app, 3, 2, None)?;
            wait_address(app, "C4")?;
            wait_formula(app, "1148")?;
            check_eq(&stats(app)?, &Default::default(), "sums of one cell")?;
            // Twelve numbers
            click_cell(app, 6, 4, Some("Shift"))?;
            wait_stats(app, ["Sum: 16,134", "Average: 1,344.5", "Count: 12"])?;
            // The letter of a selected column has another ground
            app.settle()?;
            let (tinted, plain) = (app.pixel_at(GRID, 260.0, 4.0)?, app.pixel_at(GRID, 110.0, 4.0)?);
            check(!near(tinted, plain, 6), format!("the letters look the same: {tinted:?} and {plain:?}"))?;
            // Two by two, with the button down
            let ((x, y), (to_x, to_y)) = (middle(1, 2), middle(2, 3));
            app.drag(GRID, (x, y), (to_x - x, to_y - y))?;
            app.wait_until("four cells", LIMIT, |app| Ok(stats(app)?[2] == "Count: 4"))?;
            // Words count and add nothing up
            click_cell(app, 4, 0, None)?;
            app.wait_until("no sums", LIMIT, |app| Ok(stats(app)?[2].is_empty()))?;
            click_cell(app, 5, 1, Some("Shift"))?;
            wait_stats(app, ["Sum: 0", "Average: –", "Count: 4"])
        },
    );
    session.test(
        Case {
            name: "[F-DESK-47] arrow keys, Page keys, Home and End move the selection inside the used area; Shift extends",
            input: "The budget sheet.",
            flow: "1) Click A1, press Up and Left. 2) Down, Right, End, Right, Home. 3) Page Down and Page Up. 4) Shift+Right, Shift+Down. 5) Go to A81 and press Down.",
            purpose: "A sheet is read with the keys alone, and nobody gets lost in the empty rest.",
            expected: "A1; B2, G2, G2, A2; a row past 20 and back; A2 with four cells; A81 twice.",
        },
        |app, _| {
            click_cell(app, 0, 0, None)?;
            // Each key goes on from the one before; the last value of a row is what it must end at
            for (key, cell) in [
                ("ArrowUp", "A1"),
                ("ArrowLeft", "A1"),
                ("ArrowDown", "A2"),
                ("ArrowRight", "B2"),
                ("End", "G2"),
                ("ArrowRight", "G2"),
                ("Home", "A2"),
            ] {
                app.press(key)?;
                app.settle()?;
                check_eq(&address(app)?, &cell.to_owned(), key)?;
            }
            // About a screen, and the same way back
            app.press("PageDown")?;
            app.wait_until("another page", LIMIT, |app| {
                Ok(address(app)?.strip_prefix('A').and_then(|row| row.parse().ok()).is_some_and(|row: u32| row > 20))
            })?;
            app.press("PageUp")?;
            wait_address(app, "A2")?;
            // The active cell stays, the other end moves
            app.press("Shift+ArrowRight")?;
            app.press("Shift+ArrowDown")?;
            app.wait_until("four cells", LIMIT, |app| Ok(stats(app)?[2] == "Count: 4"))?;
            check_eq(&address(app)?, &"A2".to_owned(), "the active cell")?;
            // The last row is the end
            go_to(app, "A81")?;
            wait_address(app, "A81")?;
            // It lies at the lower edge now; a click gives the grid the keys
            let [_, _, _, height] = bounds(&app.by_id(GRID)?)?;
            app.click_at(GRID, 100.0, height - 10.0, None)?;
            wait_address(app, "A81")?;
            app.press("ArrowDown")?;
            app.settle()?;
            check_eq(&address(app)?, &"A81".to_owned(), "past the last row")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-48] Go to: from Ctrl+G and from the address box, with sheet names, and a wrong reference shakes",
            input: "The budget workbook.",
            flow: "1) Ctrl+G, D25. 2) Click the address, Notes!A2. 3) ZZZ, Nope!A1, A0 and 12, each followed by Escape.",
            purpose: "Any cell of any sheet is reached by its name.",
            expected: "D25 and Notes!A2 with their values; each wrong text is refused and the field is empty again.",
        },
        |app, _| {
            // From the keys
            go_to(app, "D25")?;
            wait_address(app, "D25")?;
            app.wait_until("the value", LIMIT, |app| Ok(!formula(app)?.is_empty()))?;
            // The same box from the address
            app.click("cell-address")?;
            app.wait_for("goto-popover")?;
            app.press("ControlOrMeta+a")?;
            app.type_text("Notes!A2")?;
            app.press("Enter")?;
            wait_status(app, "Notes")?;
            wait_address(app, "A2")?;
            wait_formula(app, "Figures are in US dollars.")?;
            // No such column, sheet, row or cell
            for wrong in ["ZZZ", "Nope!A1", "A0", "12"] {
                go_to(app, wrong)?;
                app.settle()?;
                check_eq(&app.count("goto-popover")?, &1, wrong)?;
                // The empty field says what can be typed
                let field = app.by_id("goto-input")?;
                check_eq(&(field.value(), field.placeholder()), &("", "B7 or Sheet2!A1"), "the field")?;
                app.press("Escape")?;
                app.wait_gone("goto-popover")?;
            }
            click_tab(app, "Sales")
        },
    );
}

fn sheets(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-49] sheet tabs switch sheets and reset the selection; hidden sheets are shown in italics",
            input: "The budget workbook: Sales, Notes and the hidden Archive.",
            flow: "1) Look at the tabs. 2) Click Notes, then Archive. 3) Click both scroll buttons, then Sales.",
            purpose: "Every sheet can be read, also one that the file hides.",
            expected: "Sales is active, Archive is marked as hidden; each sheet starts at A1 without sums.",
        },
        |app, _| {
            let tabs = app.all_by_id("sheet-tab")?;
            check(tabs[0].is("selected") && !tabs[1].is("selected"), "Sales is not the active tab")?;
            // Said in words as well as by slanted letters
            let hidden: Vec<bool> = tabs.iter().map(|tab| tab.description() == "hidden").collect();
            check_eq(&hidden, &vec![false, false, true], "hidden tabs")?;
            // Away from A1, which another sheet starts at
            click_cell(app, 2, 2, None)?;
            click_tab(app, "Notes")?;
            wait_formula(app, "Notes")?;
            check_eq(&(address(app)?, stats(app)?), &("A1".to_owned(), Default::default()), "a new sheet")?;
            click_tab(app, "Archive")?;
            wait_formula(app, "Archived figures")?;
            // Three tabs have room: the buttons move nothing
            app.click("sheet-tabs-right")?;
            app.click("sheet-tabs-left")?;
            app.settle()?;
            check_eq(&app.count("sheet-tab")?, &3, "tabs")?;
            click_tab(app, "Sales")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-50] the sheet list is hidden by default, opens with F4, marks hidden sheets and switches sheets",
            input: "The budget workbook.",
            flow: "1) Press F4. 2) Click Notes, then Sales in the list. 3) Press F4 again.",
            purpose: "A workbook with many sheets has a list beside the tabs.",
            expected: "No sidebar at first; three rows, the third says \"hidden\"; the marked row follows the sheet.",
        },
        |app, _| {
            check_eq(&app.count("sidebar")?, &0, "sidebars at first")?;
            // One row for each sheet, in their order
            app.press("F4")?;
            app.wait_for("sheet-list")?;
            let rows = app.all_by_id("sheet-row")?;
            let named: Vec<&str> = rows.iter().map(Node::label).collect();
            check_eq(&named, &vec!["Sales", "Notes", "Archive"], "rows")?;
            let hidden: Vec<bool> = rows.iter().map(|row| row.description() == "hidden").collect();
            check_eq(&hidden, &vec![false, false, true], "hidden rows")?;
            // The active row is the one that is selected
            let active = |app: &mut App| -> Result<Vec<String>> {
                let rows = app.all_by_id("sheet-row")?;
                Ok(rows.iter().filter(|row| row.is("selected")).map(|row| row.label().to_owned()).collect())
            };
            check_eq(&active(app)?, &vec!["Sales".to_owned()], "active row")?;
            // A click shows the sheet
            for (nth, name) in [(1, "Notes"), (0, "Sales")] {
                app.click_nth("sheet-row", nth)?;
                wait_status(app, name)?;
                check_eq(&active(app)?, &vec![name.to_owned()], "active row")?;
            }
            // The same key closes it
            app.press("F4")?;
            app.wait_gone("sidebar")
        },
    );
}

fn wait_label(app: &mut App, label: &str) -> Result {
    app.wait_until(&format!("the zoom {label}"), LIMIT, |app| Ok(app.text_of("zoom-level")?.contains(label)))
}

fn looks(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-51] zoom steps with Ctrl +/-, Ctrl+0 and the dropdown, and stays within 10% to 800%",
            input: "The budget sheet.",
            flow: "1) Ctrl+=, Ctrl+0. 2) 50 % from the menu, then the plus button. 3) Twenty times minus, 25 times Ctrl+=.",
            purpose: "Cells are read in the size that suits the reader.",
            expected: "125 % with more to scroll; 50 %, 75 %; 10 % and 800 % are the ends.",
        },
        |app, _| {
            // 1. The keys
            wait_label(app, "100%")?;
            let before = scroll_of(app)?.1;
            app.press("ControlOrMeta+=")?;
            wait_label(app, "125%")?;
            app.settle()?;
            check(app.text_of("status-bar")?.contains("125%"), "the status bar does not follow")?;
            let larger = scroll_of(app)?.1;
            check(larger > before + 100.0, format!("{larger} to scroll, {before} before"))?;
            app.press("ControlOrMeta+0")?;
            wait_label(app, "100%")?;
            // 2. The menu, and a step from there
            app.click("zoom-level")?;
            app.click("choice-zoom-0.5")?;
            wait_label(app, "50%")?;
            app.click("zoom-in")?;
            wait_label(app, "75%")?;
            // 3. Both ends
            for _ in 0..20 {
                app.click("zoom-out")?;
            }
            app.settle()?;
            check_eq(&shown(app, "zoom")?, &0.1, "the smallest zoom")?;
            // More steps than there are
            for _ in 0..25 {
                app.press("ControlOrMeta+=")?;
            }
            app.settle()?;
            check_eq(&shown(app, "zoom")?, &8.0, "the largest zoom")?;
            app.press("ControlOrMeta+0")?;
            wait_label(app, "100%")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-52] gridlines can be turned off from the More menu and come back",
            input: "The budget sheet; the right edge of the empty column H.",
            flow: "1) More > Gridlines off. 2) On again. The pixel is read each time.",
            purpose: "A printed look for whoever wants it.",
            expected: "Grey, white, grey.",
        },
        |app, _| {
            // 1. The start of the sheet, whatever the zoom before has left
            click_cell(app, 0, 0, None)?;
            app.press("Home")?;
            app.wheel(GRID, -5000.0, None)?;
            wait_drawn(app)?;
            // 2. The last pixel of column H
            let edge = (725.0, 300.0);
            check_pixel(app, "with lines", edge, GRIDLINE, 14)?;
            // The menu names the value of now
            cycle_more(app, "gridlines", "Off")?;
            wait_drawn(app)?;
            check_pixel(app, "without lines", edge, [255, 255, 255], 6)?;
            // 3. And back
            cycle_more(app, "gridlines", "On")?;
            wait_drawn(app)?;
            check_pixel(app, "with lines again", edge, GRIDLINE, 14)
        },
    );
}

/// The two numbers of "3 of 14".
fn count_of(app: &mut App) -> Result<(usize, usize)> {
    let count = app.text_of("search-count")?;
    let mut numbers = count.split_whitespace().filter_map(|word| word.parse().ok());
    // Without results there are none
    Ok((numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)))
}

fn type_query(app: &mut App, query: &str) -> Result {
    app.click("search-input")?;
    // The old one is replaced
    app.press("ControlOrMeta+a")?;
    app.type_text(query)
}

fn finding(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-53] search finds cells, steps through them with the selection following, names other sheets, and clears",
            input: "The budget workbook: \"Product C\" in many rows, \"Figures\" on the other two sheets.",
            flow: "1) Search \"Product C\", press Enter. 2) \"product c\" with Match case on and off. 3) \"Figures\". 4) Escape.",
            purpose: "A word is found on every sheet, and the reader is taken there.",
            expected: "Ten cells or more, the selection follows; no results in the other case; \"1 of 2 in Notes\".",
        },
        |app, _| {
            // From a cell that is no hit
            click_cell(app, 0, 0, None)?;
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-bar")?;
            type_query(app, "Product C")?;
            app.wait_until("the hits", LIMIT, |app| Ok(count_of(app)?.0 == 1))?;
            let total = count_of(app)?.1;
            check(total >= 10, format!("{total} cells"))?;
            // The first one is selected, the next one after Enter
            app.wait_until("a product", LIMIT, |app| Ok(address(app)?.starts_with('B')))?;
            let first = address(app)?;
            app.press("Enter")?;
            app.wait_until("the second hit", LIMIT, |app| Ok(count_of(app)?.0 == 2))?;
            app.wait_until("another cell", LIMIT, |app| Ok(address(app)? != first))?;
            // The cells have capitals
            type_query(app, "product c")?;
            app.click("search-match-case")?;
            wait_count(app, "No results")?;
            app.click("search-match-case")?;
            app.wait_until("the hits again", LIMIT, |app| Ok(count_of(app)?.1 == total))?;
            // On another sheet, which is named and shown
            type_query(app, "Figures")?;
            wait_count(app, "1 of 2 in Notes")?;
            wait_status(app, "Notes")?;
            close_search(app)?;
            click_tab(app, "Sales")
        },
    );
}

fn cells(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-54] a link in a cell goes to its target sheet, and a web link asks before opening",
            input: "The budget sheet: B2 leads to Notes!A2, A3 to `https://example.com/budget`.",
            flow: "1) Click B2. 2) Back on Sales click A3. 3) Open the link in the dialog.",
            purpose: "A link of a file never opens a page without a question.",
            expected: "Notes, A2; the address in the dialog, and one link opened after the click.",
        },
        |app, _| {
            // 1. Inside the workbook, without a question
            click_cell(app, 1, 1, None)?;
            wait_status(app, "Notes")?;
            wait_address(app, "A2")?;
            // 2. Out of the app, with one
            click_tab(app, "Sales")?;
            click_cell(app, 2, 0, None)?;
            app.wait_for("link-modal")?;
            check(app.text_of("link-url")?.contains("https://example.com/budget"), "another address")?;
            check(app.opened_links()?.is_empty(), "opened without an answer")?;
            app.click("link-open")?;
            app.wait_gone("link-modal")?;
            // The launcher of the test
            app.wait_until("the link", LIMIT, |app| Ok(app.opened_links()? == ["https://example.com/budget"]))
        },
    );
    session.test(
        Case {
            name: "[F-DESK-55] hovering a cell with a comment shows its note next to the pointer",
            input: "The budget sheet with a comment on C2.",
            flow: "1) Point at C2. 2) Point at F6.",
            purpose: "Comments can be read without a click.",
            expected: "\"Finance: Includes the January correction\", then no note.",
        },
        |app, _| {
            // With its author
            point_at(app, 1, 2)?;
            app.wait_for("sheet-note")?;
            let note = app.text_of("sheet-note")?;
            check_eq(&note, &"Finance: Includes the January correction".to_owned(), "note")?;
            // Next to the pointer: right of it and below
            let ([x, y, ..], [left, top, ..]) = (bounds(&app.by_id("sheet-note")?)?, bounds(&app.by_id(GRID)?)?);
            let (at_x, at_y) = middle(1, 2);
            let (dx, dy) = (x - left - at_x, y - top - at_y);
            check((0.0..30.0).contains(&dx) && (0.0..30.0).contains(&dy), format!("{dx}, {dy} from the pointer"))?;
            // A cell without a comment
            point_at(app, 5, 5)?;
            app.wait_gone("sheet-note")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-56] copying a selected range puts it on the clipboard as tab-separated text and says so",
            input: "The budget sheet.",
            flow: "1) Click C2, Shift+click D3. 2) Ctrl+C.",
            purpose: "Cells go into another program as cells.",
            expected: "Two lines of two numbers with a tab between them, and \"Copied to clipboard\".",
        },
        |app, _| {
            // Two rows and two columns of numbers
            click_cell(app, 1, 2, None)?;
            click_cell(app, 2, 3, Some("Shift"))?;
            app.wait_until("four cells", LIMIT, |app| Ok(stats(app)?[2] == "Count: 4"))?;
            app.press("ControlOrMeta+c")?;
            app.wait_text("toast", "Copied to clipboard")?;
            // The clipboard of the test, not that of the user
            let text = app.clipboard_text()?.replace('\r', "");
            check_eq(&text, &"1,074\t1,215\n1,111\t1,252".to_owned(), "clipboard")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-57] the frozen header row stays while the body scrolls, and far rows load on demand",
            input: "The budget sheet with its first row frozen.",
            flow: "1) Turn the wheel down. 2) Go to G81. 3) Back to the top.",
            purpose: "The names of the columns stay in view.",
            expected: "The blue row is at the top all the time; G81 has a value.",
        },
        |app, _| {
            // 1. Some screens down
            app.wheel(GRID, 1200.0, None)?;
            app.settle()?;
            check(scroll_of(app)?.0 > 100.0, "the grid did not scroll")?;
            check_pixel(app, "the header while scrolled", (130.0, 24.0), BLUE, 12)?;
            // 2. The last row, whose cells are read now
            go_to(app, "G81")?;
            wait_address(app, "G81")?;
            app.wait_until("the value", LIMIT, |app| Ok(!formula(app)?.is_empty()))?;
            wait_drawn(app)?;
            check_pixel(app, "the header at the end", (130.0, 24.0), BLUE, 12)?;
            app.wheel(GRID, -5000.0, None)
        },
    );
}

/// Pixels that are neither grey nor white in a part of the grid, as in a chart.
fn coloured(app: &mut App, [left, top, width, height]: [f64; 4]) -> Result<usize> {
    let scale = app.window()?["scale"].as_f64().unwrap_or(1.0);
    let [_, _, grid_width, _] = bounds(&app.by_id(GRID)?)?;
    // One picture for all of them, line by line
    let (pixels, line) = (pixels_of(app, GRID)?, (grid_width * scale).round() as usize);
    let (columns, rows) = ((left * scale) as usize..((left + width) * scale) as usize, (top * scale) as usize);
    let lines = pixels.chunks(line).skip(rows).take((height * scale) as usize);
    let is_coloured = |pixel: &&[u8; 4]| {
        let (least, most) = (pixel[..3].iter().min(), pixel[..3].iter().max());
        most.zip(least).is_some_and(|(most, least)| most - least > 60)
    };
    // A window of another size has no such part
    Ok(lines.filter_map(|line| line.get(columns.clone())).flatten().filter(is_coloured).count())
}

fn files(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-58] recalculation is off by default, runs on request and updates stored results; hits in hidden rows are not offered",
            input: "`Stale values.xlsx`: =A1*2 with A1 = 5 and a stored 999. `Calculator.xlsx` with hidden rows.",
            flow: "1) Search 999. 2) More > Recalculate. 3) Search 999 and 10. 4) In the other file search 100.",
            purpose: "The file is shown as it was saved, until the reader asks for more.",
            expected: "999 is found once, then never; 10 is found once; the hidden 100 is not offered.",
        },
        |app, fixtures| {
            // What the file says
            open_book(app, fixtures, "stale", "Stale values.xlsx")?;
            search(app, "999", "1 of 1 in Stale")?;
            close_search(app)?;
            // Only on request
            app.click("more-button")?;
            app.click("more-recalc")?;
            app.wait_text("toast", "Recalculated")?;
            search(app, "999", "No results")?;
            type_query(app, "10")?;
            wait_count(app, "1 of 1 in Stale")?;
            close_search(app)?;
            // It could not be shown
            open_book(app, fixtures, "calc", "Calculator.xlsx")?;
            search(app, "100", "No results")?;
            close_search(app)?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-DESK-59] charts, pictures, merged cells and conditional formats are drawn; a sheet can switch its own gridlines off",
            input: "`Chart and links.xlsx`: a chart over E to I, and no gridlines in the file.",
            flow: "1) Open it. 2) Count the coloured pixels where the chart is. 3) Read a pixel of an empty part.",
            purpose: "What is drawn on a sheet belongs to it.",
            expected: "Many coloured pixels in the chart, white where nothing is.",
        },
        |app, fixtures| {
            open_book(app, fixtures, "sheetFeatures", "Chart and links.xlsx")?;
            // The engine draws it after the cells are there
            app.wait_until("the chart", LIMIT, |app| {
                app.settle()?;
                Ok(coloured(app, [300.0, 40.0, 300.0, 160.0])? > 400)
            })?;
            // Beside it there is nothing, not even a line
            check(is_white(app.pixel_at(GRID, 700.0, 380.0)?), "a line where the file wants none")?;
            check_eq(&address(app)?, &"A1".to_owned(), "address")?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-DESK-60] a sheet of 200,000 rows opens quickly, jumps anywhere, and scrolls without long frames",
            input: "`Tall sheet.xlsx`: 200,000 rows of three columns.",
            flow: "1) Open it. 2) Go to A199990. 3) Scroll up thirty times by 40,000 px, frame by frame.",
            purpose: "Only the cells in view cost anything.",
            expected: "Open in 12 s, the jump in 3 s, no step over 120 ms, and no picture asked of the engine meanwhile.",
        },
        |app, fixtures| {
            // From the click to the cells
            let started = Instant::now();
            open_book(app, fixtures, "tall", "Tall sheet.xlsx")?;
            check(started.elapsed() < Duration::from_secs(12), format!("open took {:?}", started.elapsed()))?;
            wait_status(app, "200000 rows")?;
            // Rows that nobody has read yet
            let started = Instant::now();
            go_to(app, "A199990")?;
            wait_formula(app, "Item 199990")?;
            check(started.elapsed() < Duration::from_secs(3), format!("the jump took {:?}", started.elapsed()))?;
            app.settle()?;
            // The frames draw what is there and never wait for the engine
            let (from, renders) = (scroll_of(app)?.0, app.metrics()?["renders"].clone());
            let mut slowest = Duration::ZERO;
            for _ in 0..30 {
                let step = Instant::now();
                app.wheel(GRID, -40_000.0, None)?;
                app.call("ui.waitFrame", &serde_json::Value::Null)?;
                slowest = slowest.max(step.elapsed());
            }
            check(slowest < Duration::from_millis(120), format!("a step took {slowest:?}"))?;
            // Still in the same sheet, far above
            app.settle()?;
            check(scroll_of(app)?.0 < from - 1_000_000.0, "the grid did not scroll")?;
            check_eq(&app.metrics()?["renders"], &renders, "pictures asked for")?;
            app.go_home()
        },
    );
}

/// The tops of the lines that are seen in the formula field, and the right end of the longest one from its left edge.
fn formula_lines(app: &mut App) -> Result<(Vec<f64>, f64)> {
    let [left, top, width, height] = bounds(&app.by_id("cell-formula")?)?;
    let runs: Vec<[f64; 4]> = app.all_by_role("TextRun")?.iter().filter_map(Node::bounds).collect();
    // Whole lines only; a run of the cells or of the tabs lies elsewhere
    let is_seen = |run: &&[f64; 4]| run[1] > top - 2.0 && run[1] + run[3] < top + height + 2.0 && run[0] < left + width;
    let seen: Vec<&[f64; 4]> = runs.iter().filter(is_seen).collect();
    // The parts of one line have one top
    let mut tops: Vec<f64> = seen.iter().map(|run| run[1].round()).collect();
    tops.dedup();
    Ok((tops, seen.iter().map(|run| run[0] + run[2] - left).fold(0.0, f64::max)))
}

fn selection(app: &mut App) -> Result<(u64, u64)> {
    app.settle()?;
    app.by_id("cell-formula")?.text_selection().ok_or_else(|| "no caret".to_owned())
}

fn bar_height(app: &mut App) -> Result<f64> {
    app.settle()?;
    Ok(bounds(&app.by_id("cell-bar")?)?[3].round())
}

fn long_text(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-195] the formula bar keeps long text whole: it scrolls and selects from the keyboard, copies the selection, and opens to show every line",
            input: "`Long text.xlsx`: a sentence of 630 letters, a long formula, and a cell of three lines.",
            flow: "1) Click into the field, End, Left twice, Shift+Home, Home, Ctrl+A. 2) Type, delete, cut. 3) Ctrl+C. 4) Open and close the bar. 5) Go to A2 and A3.",
            purpose: "Nothing of a long cell is lost, and nothing can be changed.",
            expected: "The caret follows the keys, the text stays, the clipboard has all of it without a message; the open bar is higher.",
        },
        |app, fixtures| {
            // A1 is selected with the file
            open_book(app, fixtures, "longText", "Long text.xlsx")?;
            wait_formula(app, "The quick")?;
            let text = formula(app)?;
            let length = text.chars().count() as u64;
            check(length > 600 && text.ends_with("END-OF-TEXT"), format!("{length} letters"))?;
            // 1. The caret, from end to end
            app.click("cell-formula")?;
            app.press("End")?;
            check_eq(&selection(app)?, &(length, length), "End")?;
            // The tail has scrolled into view
            let width = bounds(&app.by_id("cell-formula")?)?[2];
            let end = formula_lines(app)?.1;
            check(end <= width + 2.0, format!("the text ends at {end} in a field of {width}"))?;
            // Letter by letter
            app.press("ArrowLeft")?;
            app.press("ArrowLeft")?;
            check_eq(&selection(app)?, &(length - 2, length - 2), "Left twice")?;
            app.press("Shift+Home")?;
            check_eq(&selection(app)?, &(length - 2, 0), "Shift+Home")?;
            app.press("Home")?;
            check_eq(&selection(app)?, &(0, 0), "Home")?;
            app.press("ControlOrMeta+a")?;
            let (from, to) = selection(app)?;
            check_eq(&from.abs_diff(to), &length, "all")?;
            // 2. Nothing changes it
            app.type_text("zzz")?;
            for key in ["Backspace", "Delete", "Enter", "ControlOrMeta+x"] {
                app.press(key)?;
            }
            app.settle()?;
            check_eq(&formula(app)?, &text, "the text after typing")?;
            // 3. The selected text is copied, not the cell
            app.press("ControlOrMeta+a")?;
            app.press("ControlOrMeta+c")?;
            app.wait_until("the copy", LIMIT, |app| Ok(app.clipboard_text()? == text))?;
            check_eq(&app.count("toast")?, &0, "messages")?;
            // 4. Open it is higher, and its lines have room
            let closed = bar_height(app)?;
            app.click("cell-formula-toggle")?;
            let open = bar_height(app)?;
            check(open > closed + 40.0, format!("{closed} px, open {open} px"))?;
            let (lines, end) = formula_lines(app)?;
            check(lines.len() > 1 && end <= width + 2.0, format!("{} lines, up to {end} of {width}", lines.len()))?;
            app.click("cell-formula-toggle")?;
            check_eq(&bar_height(app)?, &closed, "the closed bar")?;
            // 5. A formula to its last letter, and the lines of a cell
            go_to(app, "A2")?;
            wait_formula(app, "=IF(TRUE,")?;
            check(formula(app)?.ends_with("END-OF-FORMULA\",\"\")"), "the formula is cut")?;
            go_to(app, "A3")?;
            wait_formula(app, "first line")?;
            check_eq(&formula(app)?, &"first line\nsecond line\nthird line".to_owned(), "three lines")?;
            // Closed it shows the first of them, open all
            check_eq(&formula_lines(app)?.0.len(), &1, "lines in the closed bar")?;
            app.click("cell-formula-toggle")?;
            app.settle()?;
            check_eq(&formula_lines(app)?.0.len(), &3, "lines in the open bar")?;
            app.go_home()
        },
    );
}
