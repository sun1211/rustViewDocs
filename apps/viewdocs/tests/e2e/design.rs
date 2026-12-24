//! FigCraft and Figma documents: one page per screen, what the engine draws on them, navigation, search, copy, the outline,
//! paper, facts, and the files that need care: bare, damaged, too new, and under another name.
// Ported: $SRC apps/desktop/e2e/specs/12-design.spec.mjs (cases 1–14)

use vd_e2e_client::{App, Case, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{
    LIMIT, PagePicture, check_copy, check_home, check_match_case, check_menu_and_facts, check_papers, check_refused,
    check_start, check_steps, check_total, click_named, click_thumbnail, go_to, is_letter_white, near, open, open_bad,
    search, shape, show_page, thumbnail_shapes, wait_heading, wait_rows, wait_zoom,
};

pub fn suites() -> Vec<Suite> {
    // One app: each case goes on where the one before ended, as in v1.0
    vec![Suite { spec: "12-design", name: "Design", launch: |_| Ok(Launch::default()), body: design }]
}

const APP: &str = "Trail app.figcraft";
/// Of the screens "Wide", "Home" and "Detail", in points.
const WIDTHS: [f64; 3] = [800.0, 390.0, 390.0];

fn design(session: &mut Session<'_>) -> Result {
    // In the order of v1.0
    drawing(session);
    moving(session);
    looks(session);
    // Each of these opens files of its own
    care(session);
    figma(session);
    Ok(())
}

/// The picture of a screen of the app.
fn screen(app: &mut App, number: usize) -> Result<PagePicture> {
    PagePicture::take(app, number, WIDTHS[number - 1])
}

fn drawing(session: &mut Session<'_>) {
    session.setup(
        Case {
            name: "[F-FIG-01] [F-FIG-03] opens a FigCraft document with one page per screen, the pager, the status bar and the \
                   thumbnails",
            input: "`Trail app.figcraft` with three screens on two document pages.",
            flow: "1) Open it. 2) Look at the bars, the thumbnails and the pixels of page 1.",
            purpose: "A design is read like any other document.",
            expected: "Page 1 of 3, \"Fit page\", three thumbnails; a dark ground with white letters.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            open(app, fixtures, "design", APP)?;
            // Bars and sidebar, then what is drawn
            check_start(app, 3, "Fit page")?;
            let page = screen(app, 1)?;
            page.check("the ground", (700.0, 250.0), [30, 30, 60], 8)?;
            // The heading is white on the dark ground
            let letters = page.count([40.0, 40.0, 300.0, 80.0], is_letter_white);
            check(letters > 100, format!("{letters} white pixels"))
        },
    );
    session.test(
        Case {
            name: "[F-FIG-04] [F-FIG-05] [F-FIG-06] [F-FIG-07] [F-FIG-09] [F-FIG-10] [F-FIG-11] gradient, rounded card with its \
                   shadow, donut, inside stroke, boolean, background blur and text are drawn on Home",
            input: "Screen \"Home\".",
            flow: "Go to page 2 and read pixels of each shape.",
            purpose: "What the engine draws reaches the window.",
            expected: "Navy above and yellow below; a white card without its corner and with a shadow; a ring with a hole; a \
                       black edge; the overlap cut away; stripes blurred under the panel; white letters.",
        },
        |app, _| {
            show_page(app, 2)?;
            let page = screen(app, 2)?;
            page.check("above", (380.0, 4.0), [0, 0, 96], 30)?;
            page.check("below", (380.0, 838.0), [255, 204, 0], 30)?;
            // Shapes, from above to below
            page.check("the disc", (80.0, 360.0), [255, 0, 0], 20)?;
            page.check("the card", (195.0, 200.0), [255, 255, 255], 6)?;
            let corner = page.at(22.0, 122.0);
            check(!corner.iter().all(|value| *value > 240), format!("the corner of the card is {corner:?}"))?;
            // Against the ground at the same height
            let (shadow, plain) = (page.at(195.0, 288.0), page.at(4.0, 288.0));
            check(shadow[0] + 20 < plain[0], format!("shadow {shadow:?}, beside it {plain:?}"))?;
            // The ring and its hole, the edge and the middle of the frame
            let ring = page.at(200.0, 360.0);
            check(!near(ring, [0, 160, 0], 20), format!("the hole is {ring:?}"))?;
            page.check("the ring", (200.0, 318.0), [0, 160, 0], 20)?;
            page.check("the edge", (275.0, 360.0), [0, 0, 0], 20)?;
            check(!near(page.at(320.0, 360.0), [0, 0, 0], 40), "the frame is filled")?;
            // One square minus another
            page.check("the first square", (40.0, 450.0), [255, 0, 255], 20)?;
            check(!near(page.at(80.0, 490.0), [255, 0, 255], 60), "the overlap is still there")?;
            // The border of the stripes is blurred under the panel, and sharp beside it
            let under = page.at(190.0, 620.0);
            check(under[0] < 235 && under[2] > 40, format!("under the panel {under:?}"))?;
            page.check("the red stripe", (20.0, 620.0), [255, 0, 0], 12)?;
            // The heading again
            let letters = page.count([20.0, 30.0, 250.0, 66.0], is_letter_white);
            check(letters > 150, format!("{letters} white pixels"))?;
            show_page(app, 1)
        },
    );
    session.test(
        Case {
            name: "[F-FIG-03] screens can differ in size: the first is wide and so is its thumbnail",
            input: "The app: a wide screen and two upright ones.",
            flow: "Measure page 1 and the thumbnails.",
            purpose: "Each screen keeps its own shape.",
            expected: "Page 1 is wider than high; the thumbnails are wide, upright and upright.",
        },
        |app, _| {
            check(shape(app, 1)? < 1.0, "screen 1 is not wide")?;
            let shapes = thumbnail_shapes(app)?;
            check(shapes[0] < 1.0 && shapes[1] > 1.0 && shapes[2] > 1.0, format!("thumbnails {shapes:?}"))
        },
    );
    session.test(
        Case {
            name: "[F-FIG-12] instances draw their stored children and the second screen shows its own colours",
            input: "Screen \"Detail\" with an instance of a component.",
            flow: "Go to page 3 and read pixels of the ground, the instance and its child.",
            purpose: "What the engine draws reaches the window.",
            expected: "Light grey, blue and yellow.",
        },
        |app, _| {
            // The third screen has a component
            show_page(app, 3)?;
            let page = screen(app, 3)?;
            page.check("the ground", (300.0, 300.0), [240, 240, 240], 8)?;
            page.check("the instance", (100.0, 200.0), [0, 120, 200], 15)?;
            page.check("its child", (50.0, 140.0), [255, 255, 0], 15)?;
            show_page(app, 1)
        },
    );
}

fn moving(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-FIG-15] thumbnails jump to their screen; the pager, Go to and the keys navigate",
            input: "The app, on page 1.",
            flow: "1) Thumbnail 3, previous. 2) Go to 1, then 99.",
            purpose: "Every way to another screen.",
            expected: "Each leads to its page; there is no page 99, so nothing moves.",
        },
        |app, _| {
            // By its picture, then by the button
            click_thumbnail(app, 3)?;
            app.click("pager-previous")?;
            app.expect_page(2)?;
            check(app.all_by_id("thumbnail")?[1].is("selected"), "the thumbnail did not follow")?;
            // By number
            go_to(app, 1)?;
            app.expect_page(1)?;
            check_refused(app, 1)
        },
    );
    session.test(
        Case {
            name: "[F-FIG-13] search marks every match across screens, steps, wraps, and finds a word on a later screen",
            input: "\"trail\", twice on Home and once on Detail; \"Reference\", only on the first screen.",
            flow: "1) Search and step. 2) The other word, from page 3. 3) In capitals with Match case. 4) Escape.",
            purpose: "Words in a design are found as well.",
            expected: "Three matches with one current, over both ends; page 1; \"No results\"; no mark after closing.",
        },
        |app, _| {
            // Forwards, back, and over both ends
            check_steps(app, "trail", 3)?;
            show_page(app, 3)?;
            // From page 3 back to page 1
            search(app, "Reference", "1 of 1")?;
            app.expect_page(1)?;
            // Written in capitals nowhere
            check_match_case(app, "REFERENCE", 1)?;
            show_page(app, 2)
        },
    );
    session.test(
        Case {
            name: "[F-FIG-13] selecting text and copying it puts the screen's text on the clipboard",
            input: "The heading of Home.",
            flow: "1) Drag the mouse over it. 2) Press Ctrl+C.",
            purpose: "Text can be taken out of a design.",
            expected: "The clipboard has the heading.",
        },
        |app, _| {
            // The next case copies from Home
            show_page(app, 2)?;
            check_copy(app, "Trail guide")
        },
    );
    session.test(
        Case {
            name: "[F-FIG-14] the outline lists the document pages with their screens, follows the page and jumps to one",
            input: "The app, on page 2.",
            flow: "1) Open the outline tab. 2) Click \"Detail\", then \"Home\".",
            purpose: "Screens have names, and belong to a page of the design.",
            expected: "\"Specs\" with \"Wide\", \"App\" with \"Home\" and \"Detail\"; pages 3 and 2.",
        },
        |app, _| {
            // Two pages of the design, with their screens below them
            app.click("sidebar-tab-outline")?;
            wait_rows(app, 5)?;
            let rows = app.all_by_id("outline-row")?;
            let names: Vec<_> = rows.iter().map(Node::label).collect();
            check_eq(&names, &vec!["Specs", "Wide", "App", "Home", "Detail"], "outline")?;
            // There and back
            for (name, page) in [("Detail", 3), ("Home", 2)] {
                click_named(app, "outline-row", name)?;
                app.expect_page(page)?;
                wait_heading(app, name)?;
            }
            // As it was, for the cases that follow
            app.click("sidebar-tab-thumbs")
        },
    );
}

fn looks(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-FIG-15] paper colours: dark and sepia on request, white again after",
            input: "Screen \"Detail\", whose own ground is light grey.",
            flow: "Choose Paper three times: Dark, Sepia, White.",
            purpose: "Reading at night.",
            expected: "Its corner is light, dark, yellowish and light.",
        },
        |app, _| {
            // Its corner is plain ground
            show_page(app, 3)?;
            // A little less light than white, so the limits are wider
            check_papers(app, |app| Ok(screen(app, 3)?.at(4.0, 4.0)), 200, 120)?;
            // As it was
            show_page(app, 1)
        },
    );
    session.test(
        Case {
            name: "[F-FIG-17] the More menu of a FigCraft document has layout and paper but no review markup or field codes; \
                   properties lists the facts",
            input: "The app, open.",
            flow: "1) Open the More menu. 2) Click the file name. 3) Escape.",
            purpose: "Only what a design has.",
            expected: "Six items. Name, FIGCRAFT, a size in KB, three pages and the title.",
        },
        // The title comes from the file
        |app, _| check_menu_and_facts(app, &[APP, "FIGCRAFT", "KB", "Pages 3", "Title Trail app"]),
    );
}

fn care(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-FIG-01] a bare document.json opens like the archive",
            input: "`Bare design.figcraft`, one red screen without an archive around it.",
            flow: "Open it.",
            purpose: "Both ways a design is saved.",
            expected: "One red page.",
        },
        |app, fixtures| {
            // Its only screen is red
            open(app, fixtures, "designBare", "Bare design.figcraft")?;
            check_total(app, 1)?;
            PagePicture::take(app, 1, 200.0)?.check("the screen", (100.0, 100.0), [255, 0, 0], 20)?;
            // Nothing of it is needed below
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-FIG-16] damaged and too-new documents show one clear message, and a FigCraft file under a .docx name opens \
                   by its content",
            input: "`Broken.figcraft`, `Newer.figcraft`, `Actually a design.docx`.",
            flow: "Open one after the other.",
            purpose: "What is in a file counts, and the reader is told why one does not open.",
            expected: "\"This file can't be opened.\" twice; then a red page and no message.",
        },
        |app, fixtures| {
            // An archive with nothing readable in it
            open_bad(app, fixtures, "designBroken", "This file can't be opened.")?;
            // Said with the format and its version
            open_bad(app, fixtures, "designNewer", "(figcraft v2)")?;
            open(app, fixtures, "designAsDocx", "Actually a design.docx")?;
            // The good file takes the message away
            check_eq(&app.count("error-state")?, &0, "error-state")?;
            check_total(app, 1)?;
            // Drawn as a design, not read as Word
            PagePicture::take(app, 1, 200.0)?.check("the design", (100.0, 100.0), [255, 0, 0], 20)?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-FIG-17] the home screen lists Figma among the formats, and a recent document reopens from it",
            input: "The home screen, after the app was read.",
            flow: "Click the app in the list of recent files.",
            purpose: "Going on with what was read before.",
            expected: "\"Figma\" among the formats; the app opens with its three screens.",
        },
        |app, _| check_home(app, "Figma", APP, 3),
    );
}

fn figma(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-FIG-18] [F-FIG-19] [F-FIG-20] [F-FIG-21] opens a Figma .fig: screens, stored outlines, a component \
                   override and property, stored text and search",
            input: "`Wallet screens.fig` with a screen and a component.",
            flow: "1) Open it and read pixels of both pages. 2) Search for \"hello\".",
            purpose: "Files of Figma itself are read as well.",
            expected: "Two pages: red, blue instead of green, a hidden square, black letters; the component is green. One \
                       match.",
        },
        |app, fixtures| {
            open(app, fixtures, "figma", "Wallet screens.fig")?;
            check(app.text_of("file-chip")?.contains("View only"), "no \"View only\"")?;
            check_total(app, 2)?;
            // Three squares and a word
            let page = PagePicture::take(app, 1, 300.0)?;
            page.check("the square", (40.0, 40.0), [255, 0, 0], 20)?;
            page.check("the instance with a fill of its own", (120.0, 40.0), [0, 0, 255], 20)?;
            page.check("the instance without its square", (180.0, 40.0), [255, 255, 255], 20)?;
            let letters = page.count([20.0, 100.0, 140.0, 130.0], |colour| colour.iter().all(|value| *value < 60));
            check(letters > 300, format!("{letters} black pixels"))?;
            // The component with what it shows by itself
            show_page(app, 2)?;
            // Fitted to so small a page, the list is wider than the window and the page lies outside it
            app.press("ControlOrMeta+0")?;
            wait_zoom(app, "100 %", |zoom| zoom == 1.0)?;
            PagePicture::take(app, 2, 40.0)?.check("the component", (20.0, 20.0), [0, 255, 0], 20)?;
            // The text is in the file beside its outlines
            search(app, "hello", "1 of 1")?;
            app.go_home()
        },
    );
}
