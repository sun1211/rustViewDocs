//! VectorCraft documents: one page per artboard, what the engine draws on them, navigation, search, copy, the outline,
//! paper, facts, and the files that need care: compressed, of the old name, damaged, too new, and under another name.
// Ported: $SRC apps/desktop/e2e/specs/11-vector.spec.mjs (cases 1–13)

use vd_e2e_client::{App, Case, Launch, Node, Result, Session, Suite, check, check_eq};

use crate::pages::{
    LIMIT, PagePicture, check_copy, check_home, check_match_case, check_menu_and_facts, check_papers, check_refused,
    check_start, check_steps, check_total, click_named, click_thumbnail, go_to, is_letter_white, near, open, open_bad,
    search, shape, show_page, thumbnail_shapes, wait_heading, wait_rows,
};

pub fn suites() -> Vec<Suite> {
    // One app: each case goes on where the one before ended, as in v1.0
    vec![Suite { spec: "11-vector", name: "Vector", launch: |_| Ok(Launch::default()), body: vector }]
}

const POSTER: &str = "Field poster.vectorcraft";
/// Of the artboards "Front", "Back" and "Notes", in points.
const WIDTHS: [f64; 3] = [600.0, 800.0, 400.0];

fn vector(session: &mut Session<'_>) -> Result {
    // In the order of v1.0
    drawing(session);
    moving(session);
    looks(session);
    // Each of these opens files of its own
    care(session);
    Ok(())
}

/// The picture of an artboard of the poster.
fn board(app: &mut App, number: usize) -> Result<PagePicture> {
    PagePicture::take(app, number, WIDTHS[number - 1])
}

fn drawing(session: &mut Session<'_>) {
    session.setup(
        Case {
            name: "[F-VEC-01] [F-VEC-03] [F-VEC-04] [F-VEC-05] [F-VEC-07] opens a VectorCraft document with one page per \
                   artboard, real pixels, the pager and the thumbnails",
            input: "`Field poster.vectorcraft` with three artboards; the first has a sky from navy to yellow and a red disc.",
            flow: "1) Open it. 2) Look at the bars, the thumbnails and the pixels of page 1.",
            purpose: "A poster is read like any other document.",
            expected: "Page 1 of 3, \"Fit page\", three thumbnails; navy above, yellow below, red in the middle.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            open(app, fixtures, "poster", POSTER)?;
            // Bars and sidebar, then what is drawn
            check_start(app, 3, "Fit page")?;
            let page = board(app, 1)?;
            page.check("the sky above", (580.0, 4.0), [0, 0, 96], 30)?;
            page.check("the sky below", (580.0, 796.0), [255, 204, 0], 30)?;
            page.check("the disc", (300.0, 400.0), [255, 0, 0], 20)
        },
    );
    session.test(
        Case {
            name: "[F-VEC-08] [F-VEC-09] [F-VEC-10] [F-VEC-16] clip groups, blend modes, outer glow and text are drawn on the \
                   first artboard",
            input: "Artboard \"Front\".",
            flow: "Read pixels inside and outside the clip, on the overlap, beside the glowing square and on the text.",
            purpose: "What the engine draws reaches the window.",
            expected: "Green only inside the circle; yellow over cyan is green; a magenta glow; white letters.",
        },
        |app, _| {
            let page = board(app, 1)?;
            page.check("the panel in its circle", (100.0, 650.0), [0, 200, 0], 20)?;
            let outside = page.at(30.0, 620.0);
            check(!(outside[1] > 150 && outside[0] < 80), format!("green outside the circle: {outside:?}"))?;
            // Multiplied: yellow and cyan
            page.check("the overlap", (200.0, 110.0), [0, 255, 0], 25)?;
            page.check("yellow alone", (60.0, 60.0), [255, 255, 0], 20)?;
            // The glow, against the sky at the same height
            page.check("the square", (490.0, 140.0), [255, 255, 255], 20)?;
            let (glow, sky) = (page.at(536.0, 140.0), page.at(590.0, 140.0));
            let is_magenta = glow[0] > sky[0] + 20 && glow[2] > sky[2] + 15 && glow[1] < sky[1];
            check(is_magenta, format!("glow {glow:?}, sky {sky:?}"))?;
            // White is not in this part of the sky
            // The heading
            let letters = page.count([40.0, 250.0, 330.0, 290.0], is_letter_white);
            check(letters > 150, format!("{letters} white pixels"))
        },
    );
    session.test(
        Case {
            name: "[F-VEC-03] artboards can differ in size: the second is wide and so is its thumbnail",
            input: "The poster: an upright, a wide and a square artboard.",
            flow: "Go to page 2 and measure it and the thumbnails.",
            purpose: "Each artboard keeps its own shape.",
            expected: "Page 2 is wider than high; the thumbnails are upright, wide and square.",
        },
        |app, _| {
            // The wide one
            show_page(app, 2)?;
            check_eq(&app.text_of("status-left")?, &"Page 2 of 3".to_owned(), "status bar")?;
            check(shape(app, 2)? < 1.0, "artboard 2 is not wide")?;
            let shapes = thumbnail_shapes(app)?;
            let is_right = shapes[0] > 1.0 && shapes[1] < 1.0 && (shapes[2] - 1.0).abs() < 0.1;
            check(is_right, format!("thumbnails {shapes:?}"))
        },
    );
    session.test(
        Case {
            name: "[F-VEC-11] [F-VEC-12] [F-VEC-13] [F-VEC-14] live blend, radial repeat, envelope warp and an embedded image \
                   are drawn on the second artboard",
            input: "Artboard \"Back\".",
            flow: "Read pixels of the repeat, the bent bar, the blend and the image.",
            purpose: "What the engine draws reaches the window.",
            expected: "Copies around an empty centre; the bar up at the left and down at the right; purple between red and \
                       blue; the four pixels of the image.",
        },
        |app, _| {
            // It is still shown
            let page = board(app, 2)?;
            const GROUND: [u8; 3] = [30, 30, 60];
            page.check("the ground", (5.0, 5.0), GROUND, 12)?;
            for y in [180.0, 420.0] {
                page.check("a copy", (200.0, y), [255, 128, 0], 25)?;
            }
            page.check("the centre of the copies", (200.0, 300.0), GROUND, 12)?;
            // The bar is bent by a quarter of its height
            page.check("the bar at the left", (520.0, 70.0), [0, 255, 0], 30)?;
            page.check("the bar at the right", (680.0, 170.0), [0, 255, 0], 30)?;
            page.check("below the bar at the left", (520.0, 170.0), GROUND, 15)?;
            // The third of six steps
            page.check("the blend", (564.0, 320.0), [153, 0, 102], 20)?;
            // One pixel of the image is 50 points wide
            let [red, green, blue, white] =
                [(485.0, 445.0), (535.0, 445.0), (485.0, 495.0), (535.0, 495.0)].map(|(x, y)| page.at(x, y));
            let is_right = red[0] > 200 && green[1] > 200 && blue[2] > 200 && white.iter().all(|value| *value > 200);
            check(is_right, format!("the image: {red:?}, {green:?}, {blue:?}, {white:?}"))
        },
    );
}

fn moving(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-VEC-19] thumbnails jump to their artboard; the pager, Go to and the keys navigate",
            input: "The poster, on page 2.",
            flow: "1) Thumbnail 3, previous. 2) Go to 1, then 99.",
            purpose: "Every way to another artboard.",
            expected: "Each leads to its page; there is no page 99, so nothing moves.",
        },
        |app, _| {
            // By its picture, then by the button
            click_thumbnail(app, 3)?;
            check_eq(&app.text_of("status-left")?, &"Page 3 of 3".to_owned(), "status bar")?;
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
            name: "[F-VEC-17] search marks every match across artboards, steps, wraps, and finds a word on a later artboard",
            input: "\"torque\", three times on artboard 1; \"Reference\", only on artboard 3.",
            flow: "1) Search and step. 2) The other word. 3) In capitals with Match case. 4) Escape.",
            purpose: "Words on a poster are found as well.",
            expected: "Three matches with one current, over both ends; page 3; \"No results\"; no mark after closing.",
        },
        |app, _| {
            // The search starts from the page being read
            show_page(app, 1)?;
            // Forwards, back, and over both ends
            check_steps(app, "torque", 3)?;
            search(app, "Reference", "1 of 1")?;
            app.expect_page(3)?;
            // Written in capitals nowhere
            check_match_case(app, "REFERENCE", 1)?;
            show_page(app, 1)
        },
    );
    session.test(
        Case {
            name: "[F-VEC-17] selecting text and copying it puts the artboard's text on the clipboard",
            input: "The heading of artboard 1.",
            flow: "1) Drag the mouse over it. 2) Press Ctrl+C.",
            purpose: "Text can be taken out of a poster.",
            expected: "The clipboard has the heading.",
        },
        |app, _| check_copy(app, "Torque specification"),
    );
    session.test(
        Case {
            name: "[F-VEC-18] the outline lists the artboards by name, follows the page and jumps to one",
            input: "The poster, on page 1.",
            flow: "1) Open the outline tab. 2) Click \"Notes\", then \"Front\".",
            purpose: "Artboards have names.",
            expected: "\"Front\", \"Back\", \"Notes\"; pages 3 and 1.",
        },
        |app, _| {
            // One entry for each artboard
            app.click("sidebar-tab-outline")?;
            wait_rows(app, 3)?;
            let rows = app.all_by_id("outline-row")?;
            check_eq(&rows.iter().map(Node::label).collect::<Vec<_>>(), &vec!["Front", "Back", "Notes"], "outline")?;
            // There and back
            for (name, page) in [("Notes", 3), ("Front", 1)] {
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
            name: "[F-VEC-19] paper colours: dark and sepia on request, white again after",
            input: "Artboard \"Notes\", which is mostly paper.",
            flow: "Choose Paper three times: Dark, Sepia, White.",
            purpose: "Reading at night.",
            expected: "Its corner is white, dark, yellowish and white.",
        },
        |app, _| {
            // Its corner is plain paper
            show_page(app, 3)?;
            // A picture of the page is taken for each look
            check_papers(app, |app| Ok(board(app, 3)?.at(4.0, 4.0)), 245, 80)?;
            // As it was
            show_page(app, 1)
        },
    );
    session.test(
        Case {
            name: "[F-VEC-21] the More menu of a VectorCraft document has layout and paper but no review markup or field codes; \
                   properties lists the facts",
            input: "The poster, open.",
            flow: "1) Open the More menu. 2) Click the file name. 3) Escape.",
            purpose: "Only what a poster has.",
            expected: "Six items. Name, VECTORCRAFT, a size in KB, three pages and the title.",
        },
        // The title comes from the file
        |app, _| check_menu_and_facts(app, &[POSTER, "VECTORCRAFT", "KB", "Pages 3", "Title Field poster"]),
    );
}

fn care(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-VEC-01] a compressed document and one under the old .drawcraft name open",
            input: "`Packed art.vectorcraft` and `Old art.drawcraft`, each with one artboard.",
            flow: "Open one after the other.",
            purpose: "Older files stay readable.",
            expected: "A red square with white letters; a blue square.",
        },
        |app, fixtures| {
            // Its JSON is compressed
            open(app, fixtures, "vecPacked", "Packed art.vectorcraft")?;
            check_total(app, 1)?;
            let page = PagePicture::take(app, 1, 200.0)?;
            page.check("the square", (40.0, 40.0), [255, 0, 0], 20)?;
            let letters = page.count([30.0, 90.0, 170.0, 130.0], is_letter_white);
            check(letters > 60, format!("{letters} white pixels"))?;
            // The name the program had before
            open(app, fixtures, "vecOld", "Old art.drawcraft")?;
            PagePicture::take(app, 1, 200.0)?.check("the square", (100.0, 100.0), [0, 0, 255], 20)?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-VEC-20] damaged and too-new documents show one clear message, and a VectorCraft file under a .docx name \
                   opens by its content",
            input: "`Broken.vectorcraft`, `Newer.vectorcraft`, `Actually vector.docx`.",
            flow: "Open one after the other.",
            purpose: "What is in a file counts, and the reader is told why one does not open.",
            expected: "\"This file can't be opened.\" twice; then a red page and no message.",
        },
        |app, fixtures| {
            // It ends in the middle
            open_bad(app, fixtures, "vecBroken", "This file can't be opened.")?;
            // Said with the format and its version
            open_bad(app, fixtures, "vecNewer", "(vectorcraft v")?;
            open(app, fixtures, "vecAsDocx", "Actually vector.docx")?;
            // The good file takes the message away
            check_eq(&app.count("error-state")?, &0, "error-state")?;
            check_total(app, 1)?;
            // Drawn as a poster, not read as Word
            let page = PagePicture::take(app, 1, 200.0)?;
            check(near(page.at(100.0, 100.0), [255, 0, 0], 20), "not drawn as a vector document")?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-VEC-21] the home screen lists VectorCraft among the formats, and a recent document reopens from it",
            input: "The home screen, after the poster was read.",
            flow: "Click the poster in the list of recent files.",
            purpose: "Going on with what was read before.",
            expected: "\"VectorCraft\" among the formats; the poster opens with its three artboards.",
        },
        |app, _| check_home(app, "VectorCraft", POSTER, 3),
    );
}
