//! Sharpness: every bitmap has as many pixels as the pixels of the screen that it covers, and stands on a whole one, on
//! plain, fine and fractional screens and after zooming. A bitmap shown at any other size would be mixed from its
//! neighbours, which smears text already for one percent. And a page that fits the width never moves sideways.
// Ported: $SRC apps/desktop/e2e/specs/14-sharpness.spec.mjs, 17-fractional-scale.spec.mjs

use vd_e2e_client::{App, Case, Launch, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, THUMBNAIL_WIDTH, bounds, open, pixels_of};
use crate::states::wait_drawn;

pub fn suites() -> Vec<Suite> {
    // The two specs of v1.0
    let sharp = |name, launch, body| Suite { spec: "14-sharpness", name, launch, body };
    let fractional = |name, launch, body| Suite { spec: "17-fractional-scale", name, launch, body };
    // An app of its own for each scale. v1.0 has the first two of each; the others are scales that Windows offers
    vec![
        sharp("Sharpness at 1x", |_| at(1.0), |session| sharpness(session, &SHARP[0])),
        sharp("Sharpness at 2x", |_| at(2.0), |session| sharpness(session, &SHARP[1])),
        sharp("Sharpness at 1.25x", |_| at(1.25), |session| sharpness(session, &SHARP[2])),
        sharp("Sharpness at 1.5x", |_| at(1.5), |session| sharpness(session, &SHARP[3])),
        fractional("Fractional scaling at 1.25x", |_| at(1.25), |session| fits(session, 1.25, &FITS[0])),
        fractional("Fractional scaling at 1.5x", |_| at(1.5), |session| fits(session, 1.5, &FITS[1])),
        fractional("Width of a page at 1x", |_| at(1.0), |session| fits(session, 1.0, &FITS[2])),
        fractional("Width of a page at 2x", |_| at(2.0), |session| fits(session, 2.0, &FITS[3])),
    ]
}

fn at(scale: f64) -> Result<Launch> {
    Ok(Launch { scale: Some(scale), ..Launch::default() })
}

/// The names of the four cases at each scale.
const SHARP: [[&str; 4]; 4] = [
    [
        "[F-DESK-180] pages are shown pixel for pixel at 1x, at every zoom and for every kind of document",
        "[F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 1x",
        "[F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 1x",
        "[F-DESK-183] text on a page is crisp at 1x: most of its ink is dark pixels, not soft grey ones",
    ],
    [
        "[F-DESK-180] pages are shown pixel for pixel at 2x, at every zoom and for every kind of document",
        "[F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 2x",
        "[F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 2x",
        "[F-DESK-183] text on a page is crisp at 2x: most of its ink is dark pixels, not soft grey ones",
    ],
    [
        "[F-DESK-180] pages are shown pixel for pixel at 1.25x, at every zoom and for every kind of document",
        "[F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 1.25x",
        "[F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 1.25x",
        "[F-DESK-183] text on a page is crisp at 1.25x: most of its ink is dark pixels, not soft grey ones",
    ],
    [
        "[F-DESK-180] pages are shown pixel for pixel at 1.5x, at every zoom and for every kind of document",
        "[F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 1.5x",
        "[F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 1.5x",
        "[F-DESK-183] text on a page is crisp at 1.5x: most of its ink is dark pixels, not soft grey ones",
    ],
];

/// The names of the two cases at each scale.
const FITS: [[&str; 2]; 4] = [
    [
        "[F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 1.25x, at any window width",
        "[F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 1.25x (the fix does not hide real overflow)",
    ],
    [
        "[F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 1.5x, at any window width",
        "[F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 1.5x (the fix does not hide real overflow)",
    ],
    [
        "[F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 1x, at any window width",
        "[F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 1x (the fix does not hide real overflow)",
    ],
    [
        "[F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 2x, at any window width",
        "[F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 2x (the fix does not hide real overflow)",
    ],
];

const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
const DECK: &str = "Pitch deck.pptx";

fn sharpness(session: &mut Session<'_>, names: &[&'static str; 4]) -> Result {
    // Each case leaves the home screen behind
    pages(session, names[0]);
    small(session, names[1]);
    large(session, names[2]);
    crisp(session, names[3]);
    Ok(())
}

/// Every bitmap in an element, at least one, covers exactly its own pixels.
fn check_exact(app: &mut App, id: &str, nth: usize, what: &str) -> Result {
    wait_drawn(app)?;
    let pictures = app.pictures_in(id, nth)?;
    check(!pictures.is_empty(), format!("{what}: no bitmap"))?;
    // All of them: a page can have tiles over it
    for (size, [left, top, width, height]) in pictures {
        let wrong = (size[0] - width).abs().max((size[1] - height).abs());
        // From the nearest whole pixel
        let off = [left, top].map(|side| (side - side.round()).abs());
        let off = off[0].max(off[1]);
        let said = format!("{what}: {size:?} covers {width:.3} by {height:.3}, {off:.3} off a pixel");
        check(wrong < 0.02 && off < 0.02, said)?;
    }
    Ok(())
}

fn pages(session: &mut Session<'_>, name: &'static str) {
    session.test(
        Case {
            name,
            input: "`Quarterly report.docx`, `Field manual.pdf`, `Field poster.vectorcraft` and `Trail app.figcraft`.",
            flow: "1) Measure the first page of the report as opened, and after Ctrl+= twice, Ctrl+- and Ctrl+0. 2) Measure \
                   up to three pages. 3) Measure the first page of the others.",
            purpose: "Text is as sharp as the screen allows.",
            expected: "Each bitmap covers as many pixels as it has, from a whole pixel on.",
        },
        |app, fixtures| {
            // At fit width
            open(app, fixtures, "report", REPORT)?;
            check_exact(app, "page-canvas", 0, "the report as opened")?;
            // In steps of the zoom, each with a new bitmap
            for key in ["ControlOrMeta+=", "ControlOrMeta+=", "ControlOrMeta+-", "ControlOrMeta+0"] {
                app.press(key)?;
                check_exact(app, "page-canvas", 0, &format!("the report after {key}"))?;
            }
            // Not only the first
            for page in 0..app.count("page-canvas")?.min(3) {
                check_exact(app, "page-canvas", page, &format!("canvas {page} of the report"))?;
            }
            app.go_home()?;
            // The other kinds with pages
            let others =
                [("manual", "Field manual.pdf"), ("poster", "Field poster.vectorcraft"), ("design", "Trail app.figcraft")];
            for (key, name) in others {
                open(app, fixtures, key, name)?;
                check_exact(app, "page-canvas", 0, name)?;
                app.go_home()?;
            }
            Ok(())
        },
    );
}

fn small(session: &mut Session<'_>, name: &'static str) {
    session.test(
        Case {
            name,
            input: "`Quarterly report.docx` and `Pitch deck.pptx`.",
            flow: "1) Measure the first thumbnail of each. 2) Press G and measure the first slide of the grid.",
            purpose: "Small pictures are as sharp as large ones.",
            expected: "Each bitmap covers its own pixels; a thumbnail of a page is 120 points wide.",
        },
        |app, fixtures| {
            // In the sidebar: pages first, then slides
            open(app, fixtures, "report", REPORT)?;
            check_exact(app, "thumbnail", 0, "thumbnail of a page")?;
            // As wide as the sidebar gives it, in pixels of this screen
            let scale = app.window()?["scale"].as_f64().ok_or("no scale")?;
            let (size, _) = app.pictures_in("thumbnail", 0)?[0];
            check_eq(&size[0], &(THUMBNAIL_WIDTH * scale), "width of a thumbnail")?;
            app.go_home()?;
            open(app, fixtures, "deck", DECK)?;
            check_exact(app, "thumbnail", 0, "thumbnail of a slide")?;
            app.press("g")?;
            app.wait_for("slide-grid-item")?;
            // The grid gives its slides the width that it has
            app.wait_until("a slide in the grid", LIMIT, |app| Ok(!app.pictures_in("slide-grid-item", 0)?.is_empty()))?;
            check_exact(app, "slide-grid-item", 0, "slide of the grid")?;
            // Out of the grid before the document is closed
            app.press("Escape")?;
            app.go_home()
        },
    );
}

fn large(session: &mut Session<'_>, name: &'static str) {
    session.test(
        Case {
            name,
            input: "`Budget 2026.xlsx` and `Pitch deck.pptx`.",
            flow: "1) Read the pixels of empty cells. 2) Start the show and measure the slide.",
            purpose: "Thin lines are thin, and a slide on the wall is sharp.",
            expected: "The grid is drawn by the app itself, not as a bitmap: it stands on a whole pixel, and its lines are \
                       in one colour with no half tone beside them. The bitmap of the show covers its own pixels.",
        },
        |app, fixtures| {
            // Drawn by the app itself
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, "sheet-scroll")?;
            check_grid(app)?;
            app.go_home()?;
            open(app, fixtures, "deck", DECK)?;
            // The slide as large as the window
            app.click("present-button")?;
            app.wait_for("show-canvas")?;
            // The first picture takes a moment
            app.wait_until("the slide", LIMIT, |app| Ok(!app.pictures_in("show-canvas", 0)?.is_empty()))?;
            check_exact(app, "show-canvas", 0, "slide of the show")?;
            app.press("Escape")?;
            app.wait_gone("slideshow")?;
            app.go_home()
        },
    );
}

/// The empty cells at the right below: paper and lines, and nothing between the two.
fn check_grid(app: &mut App) -> Result {
    app.settle()?;
    let scale = app.window()?["scale"].as_f64().ok_or("no scale")?;
    let [left, top, width, height] = bounds(&app.by_id("sheet-scroll")?)?;
    let off = [left, top].map(|side| (side * scale - (side * scale).round()).abs());
    check(off[0].max(off[1]) < 0.02, format!("the grid is {off:?} off a pixel"))?;
    // 200 by 100 points, away from the scroll bars
    let line = (width * scale).round() as usize;
    let columns = ((width - 230.0) * scale) as usize..((width - 30.0) * scale) as usize;
    let (from, rows) = (((height - 130.0) * scale) as usize, (100.0 * scale) as usize);
    // As the screen shows them, row by row
    let pixels = pixels_of(app, "sheet-scroll")?;
    let mut colours: Vec<[u8; 4]> =
        pixels.chunks(line).skip(from).take(rows).flat_map(|row| row[columns.clone()].to_vec()).collect();
    colours.sort_unstable();
    colours.dedup();
    check_eq(&colours.len(), &2, &format!("colours of empty cells ({colours:?})"))
}

/// The share of dark pixels among the dark and the grey ones of the text in the middle of the first page.
fn dark_share(app: &mut App) -> Result<f64> {
    let [_, _, width, _] = bounds(&app.by_id("page-canvas")?)?;
    let scale = app.window()?["scale"].as_f64().ok_or("no scale")?;
    let pixels = pixels_of(app, "page-canvas")?;
    // The part of the page that is in the window
    let line = (width * scale).round() as usize;
    let rows = pixels.len() / line;
    let part = |from: f64, to: f64, of: usize| (of as f64 * from) as usize..(of as f64 * to) as usize;
    // Between the title and the foot of the page, without its margins
    let (mut dark, mut soft) = (0.0, 0.0);
    let page_rows = part(0.42, 0.62, (width * scale * 297.0 / 210.0) as usize);
    for y in page_rows.filter(|y| *y < rows) {
        for pixel in &pixels[y * line..(y + 1) * line][part(0.1, 0.7, line)] {
            // Paper is light, and so is the palest edge of a letter
            match pixel[..3].iter().map(|part| u32::from(*part)).sum::<u32>() / 3 {
                0..90 => dark += 1.0,
                90..200 => soft += 1.0,
                _ => {}
            }
        }
    }
    check(dark + soft > 500.0, format!("only {} pixels of text", dark + soft))?;
    Ok(dark / (dark + soft))
}

fn crisp(session: &mut Session<'_>, name: &'static str) {
    session.test(
        Case {
            name,
            input: "`Quarterly report.docx` at fit width.",
            flow: "1) Count the dark and the grey pixels of a part of the text.",
            purpose: "What the reader sees is sharp, whatever the measures say.",
            expected: "At least 40 % are dark. Blurred text has about 29 %.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            // The last bitmap, not one of the zoom before
            wait_drawn(app)?;
            // Pixels of the window, not of the bitmap
            let share = dark_share(app)?;
            // The limit of v1.0
            check(share >= 0.4, format!("{share:.2} of the text is dark"))?;
            app.go_home()
        },
    );
}

/// Window widths: the full layout every two points, which takes both kinds of a fraction, then narrow ones.
fn widths() -> impl Iterator<Item = f64> {
    let full = (0..31).map(|step| f64::from(1200 + step * 2));
    full.chain([1111.0, 1001.0, 900.0, 861.0, 768.0, 700.0, 601.0, 480.0])
}

/// How far the pages can be moved sideways.
fn sideways(app: &mut App) -> Result<f64> {
    app.settle()?;
    app.by_id("paged-viewport")?.sideways().ok_or_else(|| "the viewport does not say how far it goes".to_owned())
}

fn fits(session: &mut Session<'_>, scale: f64, names: &[&'static str; 2]) -> Result {
    session.test(
        Case {
            name: names[0],
            input: "`Quarterly report.docx` at fit width, in windows of 39 widths from 1260 to 480 points.",
            flow: "1) At each width ask the viewport how far it goes sideways.",
            purpose: "Pages are rounded up to whole pixels, and must not get a scroll bar by that.",
            expected: "Nowhere.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            // At another scale it would say nothing
            let shown = app.window()?["scale"].as_f64().ok_or("no scale")?;
            check((shown - scale).abs() < 0.001, format!("the window runs at {shown}"))?;
            // All widths first, so that a failure names each of them
            let mut bad = Vec::new();
            for width in widths() {
                app.resize(width, 800.0)?;
                let room = sideways(app)?;
                if room > 0.0 {
                    bad.push(format!("{room:.2} at {width}"));
                }
            }
            check(bad.is_empty(), format!("the page moves sideways: {}", bad.join(", ")))?;
            // As the next case expects it
            app.resize(1280.0, 828.0)
        },
    );
    session.test(
        Case {
            name: names[1],
            input: "The same report.",
            flow: "1) Ctrl+= three times.",
            purpose: "What does not fit can still be reached.",
            expected: "More than 50 points sideways.",
        },
        |app, _| {
            // Well beyond the width of the window
            for _ in 0..3 {
                app.press("ControlOrMeta+=")?;
            }
            // What could not be seen can be reached
            let room = sideways(app)?;
            check(room > 50.0, format!("{room} sideways"))?;
            app.go_home()
        },
    );
    Ok(())
}
