//! Document tabs: one tab per open file above the top bar, "+" for the file picker, switching by click, arrows and
//! Ctrl+Tab, closing by cross, middle click and Ctrl+W, the tab of a file that is opening or has changed, and a narrow window.
// Ported: $SRC apps/desktop/e2e/specs/13-tabs.spec.mjs

use std::thread;
use std::time::Duration;

use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, bounds};

pub fn suites() -> Vec<Suite> {
    vec![Suite { spec: "13-tabs", name: "Document tabs", launch: |_| Ok(Launch::default()), body: tabs }]
}

const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
/// The cells of a workbook.
const GRID: &str = "sheet-scroll";
const DECK: &str = "Pitch deck.pptx";

fn tabs(session: &mut Session<'_>) -> Result {
    // Each case begins and ends at home
    strip(session);
    switching(session);
    adding(session);
    closing(session);
    // The last one leaves the window as large as it was
    waiting(session);
    narrow(session);
    Ok(())
}

/// At home, whatever a case before has left open.
fn fresh(app: &mut App) -> Result {
    app.dismiss_warnings()?;
    app.go_home()
}

/// The names on the tabs, in order.
fn names(app: &mut App) -> Result<Vec<String>> {
    Ok(app.all_by_id("doc-tab-select")?.iter().map(|tab| tab.label().to_owned()).collect())
}

/// The names of the active tabs: exactly one.
fn active(app: &mut App) -> Result<Vec<String>> {
    let tabs = app.all_by_id("doc-tab-select")?;
    Ok(tabs.iter().filter(|tab| tab.is("selected")).map(|tab| tab.label().to_owned()).collect())
}

/// Waits until this document is on screen and its tab is the active one.
fn expect(app: &mut App, name: &str) -> Result {
    app.expect_document(name)?;
    app.wait_until(&format!("the tab {name}"), LIMIT, |app| Ok(active(app)? == [name]))
}

fn open(app: &mut App, fixtures: &Fixtures, key: &str, name: &str) -> Result {
    let element = if name.ends_with(".xlsx") { GRID } else { "page-canvas" };
    app.open_and_wait(&fixtures.path(key)?, name, element)
}

/// A Word file, a workbook and a deck, in this order.
fn open_three(app: &mut App, fixtures: &Fixtures) -> Result {
    open(app, fixtures, "report", REPORT)?;
    open(app, fixtures, "budget", BUDGET)?;
    open(app, fixtures, "deck", DECK)
}

/// The colours at the left and the right end of a tab, half way down.
fn ends(app: &mut App, nth: usize) -> Result<[[u8; 3]; 2]> {
    let [left, top, width, height] = bounds(&app.all_by_id("doc-tab-select")?[nth])?;
    let [strip_left, strip_top, ..] = bounds(&app.by_id("tab-strip")?)?;
    // Before the icon, and between the name and the cross
    let mut at = |x: f64| app.pixel_at("tab-strip", left - strip_left + x, top - strip_top + height / 2.0);
    Ok([at(6.0)?, at(width - 2.0)?])
}

fn strip(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-170] each open file is a tab in a 48 px strip above the top bar: format icon, name, the active one marked, the full name as tooltip",
            input: "The report, the budget and the deck.",
            flow: "1) Look at the home screen. 2) Open three files. 3) Measure the strip. 4) Look at the tabs. 5) Close all.",
            purpose: "What is open is seen at a glance.",
            expected: "No strip at home; three tabs in their order, the last one active and with the gradient; 48 px high, right above the bar.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            check_eq(&app.count("tab-strip")?, &0, "strips at home")?;
            // 2. The newest one is active
            open_three(app, fixtures)?;
            check_eq(&names(app)?, &[REPORT, BUDGET, DECK].map(str::to_owned).to_vec(), "tabs")?;
            check_eq(&active(app)?, &vec![DECK.to_owned()], "the active tab")?;
            // 3. The bar has a margin of 8 px
            let [_, top, _, height] = bounds(&app.by_id("tab-strip")?)?;
            let [_, bar, ..] = bounds(&app.by_id("top-bar")?)?;
            check((height - 48.0).abs() < 0.5, format!("the strip is {height} high"))?;
            check((top + height + 8.0 - bar).abs() <= 1.0, format!("the bar is at {bar}"))?;
            // 4. The tooltip is the description; only the active one has two colours
            check_eq(&app.all_by_id("doc-tab-select")?[0].description(), &REPORT, "the full name")?;
            let [left, right] = ends(app, 2)?;
            check(left != right, format!("no gradient: {left:?}"))?;
            let [left, right] = ends(app, 0)?;
            check_eq(&left, &right, "a tab that is not active")?;
            // 5. The strip goes with the last document
            app.go_home()?;
            check_eq(&app.count("tab-strip")?, &0, "strips at home again")
        },
    );
}

fn switching(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-171] a click, the arrow keys in the strip and Ctrl/⌘ Tab switch documents; stepping wraps around both ends",
            input: "The report, the budget and the deck.",
            flow: "1) Click the first tab. 2) Ctrl+Tab three times. 3) Ctrl+Shift+Tab. 4) In the strip: Left, Home, End.",
            purpose: "Changing between files needs no menu.",
            expected: "Report; budget, deck, report; deck; budget, report, deck.",
        },
        |app, fixtures| {
            fresh(app)?;
            // 1. The last one opened is in front
            open_three(app, fixtures)?;
            app.click_nth("doc-tab-select", 0)?;
            expect(app, REPORT)?;
            check_eq(&app.count("pager-input")?, &1, "back in the pages")?;
            // 2. Forward, round at the end, and back
            for (key, name) in [
                ("ControlOrMeta+Tab", BUDGET),
                ("ControlOrMeta+Tab", DECK),
                ("ControlOrMeta+Tab", REPORT),
                ("ControlOrMeta+Shift+Tab", DECK),
            ] {
                app.press(key)?;
                expect(app, name)?;
            }
            // 4. The click gives the strip the focus, and it follows the tab
            app.click_nth("doc-tab-select", 2)?;
            for (key, name) in [("ArrowLeft", BUDGET), ("Home", REPORT), ("End", DECK)] {
                app.press(key)?;
                // The document as well as its tab
                expect(app, name)?;
            }
            app.go_home()
        },
    );
}

fn adding(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-172] the + after the last tab and Ctrl/⌘ T show the file picker, and each chosen file becomes a new tab",
            input: "The report; the picker answers with the budget, the deck, and nothing.",
            flow: "1) Look at the +. 2) Click it. 3) Ctrl+T. 4) Click it and cancel.",
            purpose: "A new tab is always a new file.",
            expected: "The + follows the tab within 24 px and has a name; two tabs, three tabs, still three and no message.",
        },
        |app, fixtures| {
            fresh(app)?;
            open(app, fixtures, "report", REPORT)?;
            // 1. The cross ends 8 px before the pill does
            let [left, _, width, _] = bounds(&app.by_id("doc-tab-close")?)?;
            let [plus, ..] = bounds(&app.by_id("tab-add")?)?;
            let gap = plus - (left + width);
            check((0.0..=32.0).contains(&gap), format!("the + is {gap} after the cross"))?;
            check_eq(&app.by_id("tab-add")?.label(), &"Open a file in a new tab", "the name of the +")?;
            // 2. Its file is the active one
            app.pick(&[&fixtures.path("budget")?])?;
            app.click("tab-add")?;
            expect(app, BUDGET)?;
            check_eq(&names(app)?.len(), &2, "tabs")?;
            // 3. The key does the same
            app.pick(&[&fixtures.path("deck")?])?;
            app.press("ControlOrMeta+t")?;
            expect(app, DECK)?;
            check_eq(&names(app)?.len(), &3, "tabs")?;
            // 4. Nothing was chosen
            app.pick(&[])?;
            app.click("tab-add")?;
            app.settle()?;
            check_eq(&(names(app)?.len(), app.count("toast")?), &(3, 0), "tabs and messages")?;
            check_eq(&active(app)?, &vec![DECK.to_owned()], "the active tab")?;
            app.go_home()
        },
    );
}

fn closing(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-173] closing: the tab that slides into its place takes over, the last tab falls back to its left neighbour; ×, middle click and Ctrl/⌘ W close; the last close shows the home screen",
            input: "The report, the budget and the deck.",
            flow: "1) Ctrl+W on the first. 2) Ctrl+W on the last. 3) Open the report, middle click on the budget. 4) The cross. 5) The keys at home.",
            purpose: "Closing one file never loses the place among the others.",
            expected: "Budget; budget; the report stays active; home; still home.",
        },
        |app, fixtures| {
            fresh(app)?;
            open_three(app, fixtures)?;
            // 1. Its right neighbour takes over
            app.click_nth("doc-tab-select", 0)?;
            expect(app, REPORT)?;
            app.press("ControlOrMeta+w")?;
            expect(app, BUDGET)?;
            check_eq(&names(app)?, &vec![BUDGET.to_owned(), DECK.to_owned()], "after the first")?;
            // 2. The last one has only a left one
            app.click_nth("doc-tab-select", 1)?;
            expect(app, DECK)?;
            app.press("ControlOrMeta+w")?;
            expect(app, BUDGET)?;
            check_eq(&names(app)?, &vec![BUDGET.to_owned()], "after the last")?;
            // 3. The active document stays
            open(app, fixtures, "report", REPORT)?;
            app.click_middle("doc-tab-select", 0)?;
            app.wait_until("one tab", LIMIT, |app| Ok(names(app)?.len() == 1))?;
            check_eq(&active(app)?, &vec![REPORT.to_owned()], "the active tab")?;
            // 4. The last document
            app.click("doc-tab-close")?;
            app.wait_for("empty-state")?;
            check_eq(&(app.count("tab-strip")?, app.count("file-chip")?), &(0, 0), "strip and bar")?;
            // 5. There is nothing to close or to go to
            app.press("ControlOrMeta+w")?;
            app.press("ControlOrMeta+Tab")?;
            app.settle()?;
            check_eq(&app.count("empty-state")?, &1, "the home screen")
        },
    );
}

fn waiting(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-174] a spinner tab while a file is still opening, and a dot on a tab whose file changed on disk (with a tooltip that says so)",
            input: "The report and a sheet of 200,000 rows; then a copy of the report that is written over.",
            flow: "1) Open the large sheet with the +. 2) Open the copy and the budget, write over the copy. 3) Go to it and choose Reload.",
            purpose: "The strip says what is still coming and what is out of date.",
            expected: "A busy tab with the name that is no control, gone once the sheet is there; one dot; the banner; no dot.",
        },
        |app, fixtures| {
            fresh(app)?;
            // 1. Large enough to be seen opening
            open(app, fixtures, "report", REPORT)?;
            app.pick(&[&fixtures.path("tall")?])?;
            app.click("tab-add")?;
            app.wait_for("doc-tab-pending")?;
            // It says what comes, and there is one tab to choose
            let pending = app.by_id("doc-tab-pending")?;
            check(pending.is("busy") && app.text_of("doc-tab-pending")?.contains("Tall sheet.xlsx"), "the tab that waits")?;
            check_eq(&(pending.role(), names(app)?.len()), &("Label", 1), "what it is")?;
            expect(app, "Tall sheet.xlsx")?;
            app.wait_for(GRID)?;
            check_eq(&app.count("doc-tab-pending")?, &0, "tabs that wait")?;
            app.go_home()?;
            // 2. In the background
            let live = fixtures.path("report")?.with_file_name("Live.docx");
            let copy = |from| std::fs::copy(from, &live).map(drop).map_err(|error| error.to_string());
            copy(fixtures.path("report")?)?;
            app.open_and_wait(&live, "Live.docx", "page-canvas")?;
            open(app, fixtures, "budget", BUDGET)?;
            copy(fixtures.path("features")?)?;
            app.wait_until("the dot", LIMIT * 2, |app| Ok(app.count("doc-tab-changed")? == 1))?;
            let said = app.all_by_id("doc-tab-select")?[0].description().to_owned();
            check(said.contains("changed on disk"), format!("the tooltip is {said}"))?;
            // 3. The banner belongs to its document
            check_eq(&app.count("banner")?, &0, "banners above the budget")?;
            app.click_nth("doc-tab-select", 0)?;
            app.wait_for("banner")?;
            app.click("banner-action")?;
            // The new version has no mark
            app.wait_until("no dot", LIMIT * 2, |app| Ok(app.count("doc-tab-changed")? == 0))?;
            app.dismiss_warnings()?;
            app.go_home()
        },
    );
}

fn narrow(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-175] at phone width the strip scrolls inside itself: the page never scrolls sideways, the + stays reachable and its tooltip stays inside the window",
            input: "Five documents, 480 by 800 points.",
            flow: "1) Open them. 2) Make the window narrow. 3) Look at the strip. 4) Rest on the +.",
            purpose: "Many files stay usable in a small window.",
            expected: "Bar, strip, + and tooltip are inside the window; the active tab is seen whole.",
        },
        |app, fixtures| {
            fresh(app)?;
            // 1. More than 480 points of tabs, even at their smallest
            for (key, name) in [("report", REPORT), ("features", "Review draft.docx"), ("guide", "Style guide.docx")] {
                open(app, fixtures, key, name)?;
            }
            open(app, fixtures, "budget", BUDGET)?;
            open(app, fixtures, "deck", DECK)?;
            app.resize(480.0, 800.0)?;
            app.settle()?;
            // 2. Nothing is wider than the window
            for id in ["tab-strip", "top-bar", "tab-add"] {
                let [left, _, width, _] = bounds(&app.by_id(id)?)?;
                check(left >= 0.0 && left + width <= 480.0, format!("{id} is at {left}, {width} wide"))?;
            }
            // 3. With its cross
            let [left, _, width, _] = bounds(&app.by_id("tab-strip-list")?)?;
            let [tab, ..] = bounds(&app.all_by_id("doc-tab-select")?[4])?;
            let [cross, _, size, _] = bounds(&app.all_by_id("doc-tab-close")?[4])?;
            check(tab >= left - 1.0 && cross + size <= left + width + 1.0, format!("the tab is at {tab} to {}", cross + size))?;
            // 4. The delay of a tooltip is what is waited for
            app.hover("tab-add")?;
            thread::sleep(Duration::from_millis(900));
            let [left, _, width, _] = bounds(&app.by_id("tooltip")?)?;
            check(left >= 0.0 && left + width <= 480.0, format!("the tooltip is at {left}, {width} wide"))?;
            app.resize(1280.0, 828.0)?;
            app.go_home()
        },
    );
}
