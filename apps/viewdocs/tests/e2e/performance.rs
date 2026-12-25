//! How long a reader waits: a long Word document opens at once, each part of it is there at once, scrolling never blocks
//! for long, only the pages near the window are elements, and the page is drawn before any thumbnail. The limits are
//! those of v1.0, generous for a busy computer.
// Ported: $SRC apps/desktop/e2e/specs/09-performance.spec.mjs

use std::time::{Duration, Instant};

use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check};

use crate::pages::{LIMIT, frames, number_in, pixels_of};

pub fn suites() -> Vec<Suite> {
    let launch = |_: &_| Ok(Launch::default());
    vec![Suite { spec: "09-performance", name: "Performance", launch, body: performance }]
}

const REPORT: &str = "Quarterly report.docx";

fn performance(session: &mut Session<'_>) -> Result {
    // The first four are one visit to the long document
    long_opens(session);
    jumps(session);
    scrolls(session);
    finds(session);
    normal_opens(session);
    Ok(())
}

/// Whether a page or a thumbnail has its picture.
fn is_drawn(app: &mut App, id: &str) -> Result<bool> {
    Ok(app.count(id)? > 0 && !app.pictures_in(id, 0)?.is_empty())
}

/// Opens a file and answers how long it took until its first page was drawn.
fn time_to_page(app: &mut App, fixtures: &Fixtures, key: &str) -> Result<Duration> {
    let path = fixtures.path(key)?;
    // From the click on
    let start = Instant::now();
    app.open_file(&path)?;
    app.wait_until("the first page", LIMIT, |app| is_drawn(app, "page-canvas"))?;
    Ok(start.elapsed())
}

fn check_time(took: Duration, limit_ms: u64, what: &str) -> Result {
    check(took < Duration::from_millis(limit_ms), format!("{what} took {took:?}"))
}

/// The number of pages in the top bar.
fn total(app: &mut App) -> Result<usize> {
    let text = app.text_of("pager-total")?;
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().map_err(|_| format!("the number of pages is \"{text}\""))
}

fn long_opens(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-160] a long Word document (1,500 paragraphs) shows its first page within 2 seconds and says how \
                   many pages it has",
            input: "`Long report.docx`.",
            flow: "1) Open it. 2) Read the number of pages in the top bar and in the status bar.",
            purpose: "A long document is no reason to wait.",
            expected: "The first page is drawn within 2 s; more than 60 pages, the same number in both bars.",
        },
        |app, fixtures| {
            // Laid out as far as the first page needs it
            check_time(time_to_page(app, fixtures, "long")?, 2000, "the first page")?;
            app.dismiss_warnings()?;
            // The notice about fonts lies over the bars
            let pages = total(app)?;
            // The number is that of the whole document, not of what is laid out
            check(pages > 60, format!("{pages} pages"))?;
            app.wait_text("status-bar", &format!("of {pages}"))
        },
    );
}

/// The place in the list of the canvases of a page that is drawn, once it has its picture.
fn wait_page(app: &mut App, number: usize) -> Result {
    app.wait_until(&format!("page {number}"), LIMIT, |app| {
        let nodes = app.all_by_id("page-frame")?;
        // Which of the frames it is
        let Some(nth) = nodes.iter().position(|node| number_in(node) == number) else { return Ok(false) };
        Ok(!app.pictures_in("page-frame", nth)?.is_empty())
    })
}

fn jumps(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-161] jumping to the end and back shows the target page within 2 seconds",
            input: "`Long report.docx`, open.",
            flow: "1) Press End. 2) Press Home.",
            purpose: "Every part of a document is as near as the first page.",
            expected: "The last page is drawn, with dark letters on it, within 2 s; the first one as well.",
        },
        |app, _| {
            // The keys go to the pages
            app.click_at("paged-viewport", 5.0, 5.0, None)?;
            let last = total(app)?;
            // To the end and back, each timed alone
            for (key, page) in [("End", last), ("Home", 1)] {
                let start = Instant::now();
                app.press(key)?;
                app.expect_page(page)?;
                wait_page(app, page)?;
                check_time(start.elapsed(), 2000, &format!("the jump to page {page}"))?;
                // A picture without letters is no page
                let pixels = pixels_of(app, "paged-viewport")?;
                check(pixels.iter().any(|pixel| pixel[..3].iter().all(|part| *part < 100)), "no letter on it")?;
            }
            Ok(())
        },
    );
}

fn scrolls(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-162] scrolling through the whole document never blocks a frame for long, and memory stays bounded",
            input: "`Long report.docx`, open.",
            flow: "1) Turn the wheel 60 times, from the first page to the last.",
            purpose: "Scrolling is smooth however long the document is.",
            expected: "No step takes 200 ms, which includes the way of the test to the app and back. At most 12 pages and 24 \
                       thumbnails are elements at any time.",
        },
        |app, _| {
            // One page and the space below it, times their number
            let shown = frames(app)?;
            let (first, second) = (shown.get(&1).ok_or("no page 1")?, shown.get(&2).ok_or("no page 2")?);
            let last = total(app)?;
            let step = (second[1] - first[1]) * last as f64 / 60.0;
            // The worst of all steps counts
            let (mut slowest, mut most, mut thumbnails) = (Duration::ZERO, 0, 0);
            for _ in 0..60 {
                let start = Instant::now();
                app.wheel("paged-viewport", step, None)?;
                slowest = slowest.max(start.elapsed());
                // Looked at in each frame, not only at the end
                most = most.max(app.count("page-frame")?);
                thumbnails = thumbnails.max(app.count("thumbnail")?);
            }
            // It did go through all of it
            app.expect_page(last)?;
            check_time(slowest, 200, "the slowest step")?;
            check(most <= 12 && thumbnails <= 24, format!("{most} pages and {thumbnails} thumbnails at once"))
        },
    );
}

fn finds(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-163] search over the whole long document answers within 3 seconds",
            input: "`Long report.docx`, open; the word \"lorem\", which is in each of its 1,500 paragraphs.",
            flow: "1) Press Home and Ctrl+F. 2) Type the word.",
            purpose: "The worst case of a search is still quick.",
            expected: "The bar says \"1 of\" the number of matches within 3 s.",
        },
        |app, _| {
            // From the first page, so the first match is near
            app.press("Home")?;
            let start = Instant::now();
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-input")?;
            // As fast as it can be typed
            app.type_text("lorem")?;
            // Two numbers: the search has come to its end
            app.wait_until("the count", LIMIT, |app| {
                let text = app.text_of("search-count")?;
                Ok(text
                    .split_once(" of ")
                    .is_some_and(|(at, all)| [at, all].iter().all(|part| part.parse::<u32>().is_ok())))
            })?;
            // The time of typing is part of it
            check_time(start.elapsed(), 3000, "the search")?;
            app.press("Escape")?;
            app.go_home()
        },
    );
}

fn normal_opens(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-164] a normal Word document shows its first page within 1.5 seconds of the request, and before any \
                   thumbnail",
            input: "`Quarterly report.docx`, 8 pages.",
            flow: "1) Open it and look at the page and the thumbnails until both are drawn.",
            purpose: "What the reader wants to see comes first.",
            expected: "The page is there within 1.5 s. No thumbnail is seen before it.",
        },
        |app, fixtures| {
            let path = fixtures.path("report")?;
            let start = Instant::now();
            app.open_file(&path)?;
            // When the page was first seen
            let mut shown = None;
            app.wait_until("a page and a thumbnail", LIMIT, |app| {
                // The thumbnail is looked at first: one that is there must find the page there too
                let is_small = is_drawn(app, "thumbnail")?;
                if shown.is_none() && is_drawn(app, "page-canvas")? {
                    shown = Some(start.elapsed());
                }
                check(!is_small || shown.is_some(), "a thumbnail before the page")?;
                Ok(is_small)
            })?;
            // Counted from the request, not from the click before it
            check_time(shown.ok_or("no page")?, 1500, "the first page")?;
            // Closed as any other document
            app.expect_document(REPORT)?;
            app.dismiss_warnings()?;
            app.go_home()
        },
    );
}
