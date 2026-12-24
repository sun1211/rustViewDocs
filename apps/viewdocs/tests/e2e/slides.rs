//! Presentations: thumbnails, the slide fitted to the window, notes, the grid, search, zoom, links, and the slide show with
//! its controls, keys, hidden slides, click steps and stored advance times.
// Ported: $SRC apps/desktop/e2e/specs/04-slides.spec.mjs

use std::thread;
use std::time::Duration;

use vd_e2e_client::{App, Case, Launch, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, VIEWPORT, bounds, near, open, page_box, search, wait_zoom, zoom};

pub fn suites() -> Vec<Suite> {
    // One app: each case goes on where the one before ended, as in v1.0
    vec![Suite { spec: "04-slides", name: "PowerPoint", launch: |_| Ok(Launch::default()), body: slides }]
}

const NOTES_1: &str = "Open with the customer problem, then show the demo. Keep this slide under two minutes.";
const NOTES_3: &str = "The chart shows the quarterly trend; mention the table first.";
const BLACK: [u8; 3] = [0, 0, 0];
/// Along the lower edge of every slide of the deck.
const STRIPE: [u8; 3] = [68, 114, 196];

fn slides(session: &mut Session<'_>) -> Result {
    // In the order of v1.0
    reading(session);
    notes_and_grid(session);
    finding(session);
    link(session);
    // The show; the deck is closed at the end
    show(session);
    show_keys(session);
    show_time(session);
    properties(session);
    Ok(())
}

/// Clicks beside the slide, so that no field has the keys.
fn leave_fields(app: &mut App) -> Result {
    app.click_at(VIEWPORT, 5.0, 5.0, None)
}

/// Starts the show and waits for its number.
fn present(app: &mut App, count: &str) -> Result {
    app.click("present-button")?;
    app.wait_for("slideshow")?;
    wait_show(app, count)
}

/// "1 / 3" in the controls of the show.
fn wait_show(app: &mut App, count: &str) -> Result {
    app.wait_until(&format!("the show at {count}"), LIMIT, |app| {
        Ok(app.count("show-count")? == 1 && app.text_of("show-count")? == count)
    })
}

/// Waits until so many clicks of the slide were played.
fn wait_click(app: &mut App, slide: u64, click: u64) -> Result {
    app.wait_until(&format!("click {click} of slide {slide}"), LIMIT, |app| {
        // Counted from 0
        let show = app.state("show")?;
        Ok((show["slide"].as_u64(), show["click"].as_u64()) == (Some(slide - 1), Some(click)))
    })
}

fn leave_show(app: &mut App) -> Result {
    app.press("Escape")?;
    app.wait_gone("slideshow")
}

fn wait_notes(app: &mut App, text: &str) -> Result {
    app.wait_until("the notes", LIMIT, |app| Ok(app.count("notes-body")? == 1 && app.text_of("notes-body")? == text))
}

fn reading(session: &mut Session<'_>) {
    session.setup(
        Case {
            name: "[F-DESK-65] opens a presentation: slide thumbnails (hidden one marked), a slide fitted to the window, Present, collapsed notes",
            input: "`Pitch deck.pptx`: three slides, the second is hidden.",
            flow: "1) Open it. 2) Look at the thumbnails, the bars and the notes.",
            purpose: "A presentation is read slide by slide, with what the show leaves out marked.",
            expected: "Three thumbnails, only the second marked; \"Slide 1 of 3\", \"/ 3\", Fit page; one slide; Present and no Full screen; no tabs; notes closed.",
        },
        |app, fixtures| {
            // Before that an open is refused
            app.wait_until("the engine", LIMIT * 2, |app| Ok(app.state("engine")? == "Ready"))?;
            open(app, fixtures, "deck", "Pitch deck.pptx")?;
            // 1. The mark comes once the slides were read
            app.wait_until("the mark", LIMIT, |app| {
                let marks: Vec<_> = app.all_by_id("thumbnail")?.iter().map(|node| !node.description().is_empty()).collect();
                Ok(marks == [false, true, false])
            })?;
            // 2. The bars
            check_eq(&app.text_of("status-left")?, &"Slide 1 of 3".to_owned(), "status")?;
            // The pager counts slides
            check_eq(&page_box(app)?, &1, "the box")?;
            check(app.text_of("top-bar")?.contains("/ 3"), "no \"/ 3\"")?;
            check(app.text_of("zoom-level")?.contains("Fit page"), "not fitted")?;
            check_eq(&app.count("page-frame")?, &1, "slides on screen")?;
            check_eq(&(app.count("present-button")?, app.count("fullscreen-button")?), &(1, 0), "Present and Full screen")?;
            // 3. Around the slide
            check_eq(&(app.count("sidebar")?, app.count("sidebar-tab-outline")?), &(1, 0), "sidebar and tabs")?;
            check(app.count("notes-body")? == 0 && !app.by_id("notes-toggle")?.is("expanded"), "the notes are open")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-66] slides can be navigated with the pager, thumbnails and keys, including the hidden one",
            input: "The deck of three slides.",
            flow: "1) Next, the third thumbnail, previous. 2) Home, arrows, Page keys and End. 3) Type 1 in the box. 4) Go to 3.",
            purpose: "Every way through a document works for slides, also to the hidden one.",
            expected: "Slides 2, 3, 2; then as each key says, and no further than the ends; 1; 3. The placeholder is \"Slide number\".",
        },
        |app, _| {
            // 1. The buttons and a thumbnail
            app.click("pager-next")?;
            app.expect_page(2)?;
            app.wait_text("status-left", "Slide 2 of 3")?;
            app.click_nth("thumbnail", 2)?;
            app.expect_page(3)?;
            app.click("pager-previous")?;
            app.expect_page(2)?;
            leave_fields(app)?;
            // Each key goes on from the one before
            for (key, slide) in [
                ("Home", 1),
                ("ArrowRight", 2),
                ("PageDown", 3),
                ("ArrowRight", 3),
                ("ArrowLeft", 2),
                ("End", 3),
                ("PageUp", 2),
            ] {
                app.press(key)?;
                app.expect_page(slide)?;
            }
            check(app.all_by_id("thumbnail")?[1].is("selected"), "the thumbnail does not follow")?;
            // A number in the box, and in Go to
            crate::pages::type_page(app, "1")?;
            app.expect_page(1)?;
            app.press("ControlOrMeta+g")?;
            app.wait_for("goto-input")?;
            check_eq(&app.by_id("goto-input")?.placeholder(), &"Slide number", "placeholder")?;
            app.press("ControlOrMeta+a")?;
            app.type_text("3")?;
            app.press("Enter")?;
            app.expect_page(3)?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
}

fn notes_and_grid(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-67] speaker notes: collapsed by default, toggled with N and the More menu, per slide, read-only",
            input: "The deck: slides 1 and 3 have notes, slide 2 has none.",
            flow: "1) Press N. 2) Go to slides 2 and 3. 3) Close with the heading, open with More, close with N.",
            purpose: "The words of the speaker belong to their slide, and nobody can change them.",
            expected: "The notes of each slide, \"No notes for this slide.\" on the second; no field to type in; all three ways work.",
        },
        |app, _| {
            leave_fields(app)?;
            // 1. The key
            app.press("n")?;
            wait_notes(app, NOTES_1)?;
            app.press("ArrowRight")?;
            wait_notes(app, "No notes for this slide.")?;
            app.press("ArrowRight")?;
            // Each slide has its own, and they are text, not a field
            wait_notes(app, NOTES_3)?;
            check_eq(&app.by_id("notes-body")?.role(), &"Label", "what the notes are")?;
            app.click("notes-toggle")?;
            app.wait_gone("notes-body")?;
            // The menu says how it is, and changes it
            app.click("more-button")?;
            app.wait_text("more-notes", "Off")?;
            app.click("more-notes")?;
            app.wait_for("notes-body")?;
            // The key closes what the menu has opened
            app.press("n")?;
            app.wait_gone("notes-body")?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
    session.test(
        Case {
            name: "[F-DESK-68] the slide grid (G) shows every slide, marks the current one, and picking a slide returns to it; Esc and More work too",
            input: "The deck, at slide 1.",
            flow: "1) Press G and choose the third slide. 2) G, then Escape. 3) The same switch in More, and choose the first.",
            purpose: "All slides at a glance, and one click to any of them.",
            expected: "Three slides, the first selected; slide 3; still slide 3; slide 1.",
        },
        |app, _| {
            // 1. The key; the slide on screen is marked
            app.press("g")?;
            app.wait_for("slide-grid")?;
            let selected: Vec<_> = app.all_by_id("slide-grid-item")?.iter().map(|node| node.is("selected")).collect();
            check_eq(&selected, &vec![true, false, false], "selected")?;
            app.click_nth("slide-grid-item", 2)?;
            app.wait_gone("slide-grid")?;
            app.expect_page(3)?;
            // Escape changes nothing else
            app.press("g")?;
            app.wait_for("slide-grid")?;
            app.press("Escape")?;
            app.wait_gone("slide-grid")?;
            app.expect_page(3)?;
            // 3. The menu has the same switch
            app.click("more-button")?;
            app.click("more-slide-grid")?;
            app.wait_for("slide-grid")?;
            app.click_nth("slide-grid-item", 0)?;
            app.expect_page(1)
        },
    );
}

fn finding(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-69] search finds text on slides (including the hidden one), marks it, and moves to its slide",
            input: "Words of slide 1, of the hidden slide 2 and of a table on slide 3.",
            flow: "Search \"Welcome\", \"Hidden\", \"r1c1\" and \"zzzz\", then press Escape.",
            purpose: "A word is found wherever it stands in the deck.",
            expected: "\"1 of 1\" three times, with a mark, at slides 1, 2 and 3; \"No results\"; no marks after Escape.",
        },
        |app, _| {
            // 1. On the slide in view
            search(app, "Welcome", "1 of 1")?;
            app.wait_for("search-hit-current")?;
            // 2. On the others: the deck goes there
            search(app, "Hidden", "1 of 1")?;
            app.expect_page(2)?;
            search(app, "r1c1", "1 of 1")?;
            app.expect_page(3)?;
            search(app, "zzzz", "No results")?;
            // The field has the keys
            app.press("Escape")?;
            app.wait_gone("search-bar")?;
            app.wait_gone("search-hit-current")?;
            app.press("Home")?;
            app.expect_page(1)
        },
    );
    session.test(
        Case {
            name: "[F-DESK-70] zoom and fit: the slide starts fitted to the page, zooming in lets it scroll, fit page restores it",
            input: "Slide 1.",
            flow: "1) Zoom in three times and turn the wheel. 2) Ctrl+2. 3) Fit width from the list, and Ctrl+2.",
            purpose: "Small print can be read, and the whole slide is one key away.",
            expected: "A larger zoom and a slide that moves; the zoom of the start; \"Fit width\", then \"Fit page\".",
        },
        |app, _| {
            let fit = zoom(app)?;
            app.click("zoom-in")?;
            wait_zoom(app, "a larger zoom", |now| now > fit)?;
            app.click("zoom-in")?;
            app.click("zoom-in")?;
            app.settle()?;
            // It is higher than the window now, so the wheel moves it
            let top = bounds(&app.by_id("page-frame")?)?[1];
            app.wheel(VIEWPORT, 60.0, None)?;
            app.wait_until("the slide moves", LIMIT, |app| Ok((bounds(&app.by_id("page-frame")?)?[1] - top).abs() > 5.0))?;
            // 2. The key, and the zoom of the start
            app.press("ControlOrMeta+2")?;
            app.wait_text("zoom-level", "Fit page")?;
            wait_zoom(app, "the zoom of the start", |now| (now - fit).abs() < 0.01)?;
            // 3. The list offers the width as well
            app.click("fit-dropdown")?;
            app.click("choice-fit-width")?;
            app.wait_text("zoom-level", "Fit width")?;
            app.press("ControlOrMeta+2")?;
            app.wait_text("zoom-level", "Fit page")
        },
    );
}

fn link(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-71] a hyperlink on a slide asks before opening, like any external link",
            input: "A link with a web address on slide 1.",
            flow: "Click it, read the question, and cancel.",
            purpose: "A deck cannot send anybody to an address unseen.",
            expected: "The question shows the address of the link; nothing is opened after Cancel.",
        },
        |app, _| {
            // 1. It is called by its address
            app.wait_for("page-link")?;
            let link = app.all_by_id("page-link")?.first().map(|node| node.label().to_owned()).unwrap_or_default();
            check(link.starts_with("http"), format!("the link is {link}"))?;
            let before = app.opened_links()?.len();
            // 2. The question shows the same one
            app.click_nth("page-link", 0)?;
            app.wait_for("link-modal")?;
            check_eq(&app.text_of("link-url")?, &link, "the address in the question")?;
            // 3. Cancel opens nothing
            app.click("link-cancel")?;
            app.wait_gone("link-modal")?;
            check_eq(&app.opened_links()?.len(), &before, "addresses after Cancel")
        },
    );
}

fn show(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-72] Present starts a full-window show with the slide drawn by the engine and asks the window for full screen",
            input: "The deck at slide 1; the window only writes down what it is asked.",
            flow: "1) Click Present. 2) Look at the window. 3) Click Exit.",
            purpose: "The audience sees the slide and nothing else.",
            expected: "\"1 / 3\"; the show covers the window, black around a drawn slide; full screen, and back after Exit.",
        },
        |app, _| {
            let before = app.full_screen_wishes()?.len();
            present(app, "1 / 3")?;
            // 1. Over the whole window
            let window = app.window()?;
            let [left, top, width, height] = bounds(&app.by_id("show-root")?)?;
            let is = |side: usize, size: f64| window["size"][side].as_f64().is_some_and(|all| (all - size).abs() < 2.0);
            check(left.abs() + top.abs() < 2.0 && is(0, width) && is(1, height), "the show does not fill the window")?;
            // 2. The slide keeps its shape, so there is stage above it
            app.wait_for("show-canvas")?;
            check_eq(&app.pixel_at("show-root", 4.0, 4.0)?, &BLACK, "the stage")?;
            let slide = bounds(&app.by_id("show-canvas")?)?;
            let colour = app.pixel_at("show-canvas", slide[2] / 2.0, slide[3] / 3.0)?;
            check(!near(colour, BLACK, 6), format!("the slide is {colour:?}"))?;
            // Asked once
            check_eq(&app.full_screen_wishes()?.split_off(before), &vec![true], "wishes")?;
            // 3. The end gives it back
            app.click("show-exit")?;
            app.wait_gone("slideshow")?;
            check_eq(&app.full_screen_wishes()?.split_off(before), &vec![true, false], "wishes after the end")
        },
    );
    session.test(
        Case {
            name: "[F-DESK-73] in the show, click steps stay on the slide, hidden slides are skipped, and the show ends after the last slide",
            input: "Slide 1 has two animations that wait for a click; slide 2 is hidden.",
            flow: "1) Present, and Right three times. 2) Left, End, Home. 3) End, then Right.",
            purpose: "The show runs as its author has made it.",
            expected: "Two clicks on slide 1, then slide 3; 1, 3, 1; after slide 3 the deck is back.",
        },
        |app, _| {
            present(app, "1 / 3")?;
            // The first two play animations
            for click in [1, 2] {
                app.press("ArrowRight")?;
                wait_click(app, 1, click)?;
                check_eq(&app.text_of("show-count")?, &"1 / 3".to_owned(), "the number")?;
            }
            // The third leaves the slide and skips the hidden one
            app.press("ArrowRight")?;
            wait_show(app, "3 / 3")?;
            for (key, count) in [("ArrowLeft", "1 / 3"), ("End", "3 / 3"), ("Home", "1 / 3"), ("End", "3 / 3")] {
                app.press(key)?;
                wait_show(app, count)?;
            }
            // Past the last one it ends by itself
            app.press("ArrowRight")?;
            app.wait_gone("slideshow")?;
            app.wait_for("page-canvas")
        },
    );
}

fn show_keys(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-74] every advance and retreat key works in the show, a click on the stage advances, and Escape leaves",
            input: "The show, from slide 3.",
            flow: "1) Each key that goes back. 2) The buttons. 3) Space, Enter, Page Down. 4) Three clicks on the stage. 5) Escape.",
            purpose: "Any remote control and any habit works.",
            expected: "Every key back leaves slide 3; the buttons, the keys and the clicks go from 1 to 3; Escape ends the show.",
        },
        |app, _| {
            leave_fields(app)?;
            app.press("End")?;
            app.expect_page(3)?;
            present(app, "3 / 3")?;
            // 1. Every key that goes back
            for key in ["PageUp", "ArrowUp", "Backspace", "ArrowLeft"] {
                app.press("End")?;
                wait_show(app, "3 / 3")?;
                app.press(key)?;
                app.wait_until(&format!("{key} goes back"), LIMIT, |app| Ok(app.text_of("show-count")? != "3 / 3"))?;
            }
            // Three steps from the start of slide 1 to slide 3, in each way
            app.press("Home")?;
            wait_click(app, 1, 0)?;
            (0..3).try_for_each(|_| app.click("show-next"))?;
            wait_show(app, "3 / 3")?;
            app.click("show-previous")?;
            wait_show(app, "1 / 3")?;
            // 3. The keys that go on
            app.press("Home")?;
            wait_click(app, 1, 0)?;
            ["Space", "Enter", "PageDown"].iter().try_for_each(|key| app.press(key))?;
            wait_show(app, "3 / 3")?;
            // 4. A click beside the slide is a step as well
            app.press("Home")?;
            wait_click(app, 1, 0)?;
            (0..3).try_for_each(|_| app.click_at("show-root", 300.0, 300.0, None))?;
            wait_show(app, "3 / 3")?;
            // 5. Back in the deck
            leave_show(app)?;
            app.wait_for("page-canvas")
        },
    );
}

fn show_time(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-75] the show starts from the current slide, F5 starts it too, and the controls fade after a pause and return on movement",
            input: "Slide 3, which has no advance time.",
            flow: "1) Type 3, press F5. 2) Move the pointer, then rest it. 3) Move it again, and wait 3.5 s.",
            purpose: "The show begins where the speaker is, and nothing lies over the slide while they speak.",
            expected: "\"3 / 3\"; the bar is there, gone after about 2.5 s, and there again; the show does not move on by itself.",
        },
        |app, _| {
            crate::pages::type_page(app, "3")?;
            app.expect_page(3)?;
            leave_fields(app)?;
            // 1. From the slide on screen
            app.press("F5")?;
            wait_show(app, "3 / 3")?;
            // The lower edge of the bar lies on the blue stripe of the slide
            let [_, _, width, height] = bounds(&app.by_id("show-bar")?)?;
            let bar = |app: &mut App| app.pixel_at("show-bar", width / 2.0, height - 4.0);
            // 2. Awake, and then left alone
            app.move_mouse(400.0, 300.0)?;
            app.move_mouse(402.0, 302.0)?;
            app.wait_until("the controls", LIMIT, |app| Ok(!near(bar(app)?, STRIPE, 6)))?;
            app.wait_until("no controls", LIMIT, |app| Ok(near(bar(app)?, STRIPE, 6)))?;
            app.move_mouse(500.0, 400.0)?;
            app.wait_until("the controls again", LIMIT, |app| Ok(!near(bar(app)?, STRIPE, 6)))?;
            // The wait is what is tested: longer than the time of any slide of this deck
            thread::sleep(Duration::from_millis(3500));
            check_eq(&app.text_of("show-count")?, &"3 / 3".to_owned(), "the number after a rest")?;
            leave_show(app)
        },
    );
    session.test(
        Case {
            name: "[F-DESK-76] a slide with a stored advance time moves on by itself after its animations",
            input: "Slide 1: two animations, then \"after 3 seconds\".",
            flow: "1) F5 at slide 1. 2) Two clicks with the right arrow, and wait.",
            purpose: "A show that its author has timed needs no hand.",
            expected: "The show goes to slide 3 without another key.",
        },
        |app, _| {
            app.press("Home")?;
            app.expect_page(1)?;
            leave_fields(app)?;
            // 1. The time counts after the last animation
            app.press("F5")?;
            wait_show(app, "1 / 3")?;
            for click in [1, 2] {
                app.press("ArrowRight")?;
                wait_click(app, 1, click)?;
            }
            // 2. Nobody presses anything
            wait_show(app, "3 / 3")?;
            leave_show(app)
        },
    );
}

fn properties(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-77] the properties dialog counts slides and the sidebar toggles with F4",
            input: "The deck.",
            flow: "1) Click the name of the file, then Escape. 2) F4 twice.",
            purpose: "The facts of a deck are those of slides.",
            expected: "\"Slides\", \"3\" and \"PPTX\"; the thumbnails go and come back.",
        },
        |app, _| {
            // 1. The facts
            app.click("file-chip")?;
            app.wait_for("info-modal")?;
            let text = app.text_of("info-modal")?;
            check(["Slides", "PPTX", "3"].iter().all(|part| text.contains(part)), format!("properties: {text}"))?;
            app.press("Escape")?;
            app.wait_gone("info-modal")?;
            // 2. The thumbnails
            app.press("F4")?;
            app.wait_gone("sidebar")?;
            app.press("F4")?;
            app.wait_for("sidebar")?;
            // The next spec begins at home
            app.dismiss_warnings()?;
            app.go_home()
        },
    );
}
