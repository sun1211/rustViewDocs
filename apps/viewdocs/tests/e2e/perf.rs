//! How long the app takes for what v1.0 was timed at, with the same documents and steps, for `cargo xtask perf --app`.
//! A smaller number is always the better one.
// Ported: $SRC apps/desktop/e2e/{startup,calls,perf,interact,show-fps}.mjs

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check};

use crate::pages::{LIMIT, frames, page_box};

/// Where each run adds its numbers. Set by `cargo xtask perf`.
const FILE: &str = "VIEWDOCS_PERF_OUT";
/// The long documents: 3,000 paragraphs, 200,000 rows, 300 pages with a scan before them, 12 slides over a photo.
const DOCUMENTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/perf/app");
/// v1.0 waits this long after the start, so that the engine has settled.
const SETTLE: Duration = Duration::from_millis(1500);

pub fn suites() -> Vec<Suite> {
    // Only when asked for: a busy computer would make it say nothing
    vec![Suite { spec: "app_times", name: "Times beside v1.0", launch: |_| Ok(Launch::default()), body: perf }]
}

/// Adds one number in milliseconds, or a count.
fn note(name: &str, value: f64) -> Result {
    // Without the command that reads them they are only printed
    println!("       {name}: {value:.1}");
    let Some(path) = std::env::var_os(FILE) else { return Ok(()) };
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
    file.and_then(|mut file| writeln!(file, "{name}\t{value:.3}")).map_err(|error| error.to_string())
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// Looks again without a pause, because a pause would be part of the number.
fn time_until(app: &mut App, start: Instant, is_so: impl Fn(&mut App) -> Result<bool>) -> Result<f64> {
    while !is_so(app)? {
        // Longer than the slowest of them ever needs
        check(start.elapsed() < LIMIT * 4, "timeout: a measured step")?;
    }
    Ok(ms(start.elapsed()))
}

fn has_page(app: &mut App) -> Result<bool> {
    Ok(app.count("page-canvas")? > 0 && !app.pictures_in("page-canvas", 0)?.is_empty())
}

/// Opens a file from the home screen; the time is that from the key to the first pixels. v1.0 was timed from a click made
/// inside its page; a click from here first moves the pointer, which takes two pictures of its own.
fn time_open(app: &mut App, path: &Path) -> Result<f64> {
    app.pick(&[path])?;
    let is_sheet = path.extension().is_some_and(|extension| extension == "xlsx");
    let start = Instant::now();
    app.press("ControlOrMeta+o")?;
    // A sheet has no page: it is there when the status bar knows its size
    let is_there = move |app: &mut App| match is_sheet {
        true => Ok(app.count("status-left")? > 0 && app.text_of("status-left")?.contains("rows")),
        false => has_page(app),
    };
    // The notice about fonts comes later and is not part of the time
    let time = time_until(app, start, is_there)?;
    app.settle()?;
    app.dismiss_warnings()?;
    Ok(time)
}

fn document(name: &str) -> PathBuf {
    Path::new(DOCUMENTS).join(name)
}

fn perf(session: &mut Session<'_>) -> Result {
    // One case per script of v1.0
    let mut case = |name, purpose, body: fn(&mut App, &Fixtures) -> Result| {
        let input = "The documents of the scripts of v1.0.";
        let flow = "The steps of the script, each timed from outside the app.";
        session.test(Case { name, input, flow, purpose, expected: "Numbers for `cargo xtask perf`." }, body);
    };
    // In the order of the plan
    case("startup: the home screen and the first pixels", "The first impression.", startup);
    case("calls: the first pixels at both scales", "A sharper screen has four times the pixels.", calls);
    case("perf: 177 pages and 200,000 rows", "A long document is no reason to wait.", long_documents);
    case("interact: a fast scroll, and a zoom during indexing", "The page being read comes first.", interact);
    case("show: a fade over a photo", "A fade is smooth.", show);
    Ok(())
}

fn startup(app: &mut App, fixtures: &Fixtures) -> Result {
    app.quit()?;
    // Nothing remembered: the folder is a new one
    let start = Instant::now();
    app.launch(&Launch::default())?;
    note("start: home screen", time_until(app, start, |app| Ok(app.count("empty-state")? > 0))?)?;
    for (name, key) in [("word 4 pages", "report"), ("slides", "deck"), ("sheet", "budget"), ("word 90 pages", "long")]
    {
        note(&format!("open: {name}"), time_open(app, &fixtures.path(key)?)?)?;
        // Each from the home screen
        app.go_home()?;
    }
    Ok(())
}

fn calls(app: &mut App, fixtures: &Fixtures) -> Result {
    for scale in [1.0, 2.0] {
        // An app that has opened nothing yet
        app.launch(&Launch::default())?;
        app.set_scale(scale)?;
        std::thread::sleep(SETTLE);
        for (name, key) in [("word 4 pages", "report"), ("pitch deck", "deck"), ("budget sheet", "budget")] {
            // As many as v1.0 had in one start
            note(&format!("calls {scale}x: {name}"), time_open(app, &fixtures.path(key)?)?)?;
            app.go_home()?;
        }
    }
    Ok(())
}

fn long_documents(app: &mut App, _: &Fixtures) -> Result {
    app.launch(&Launch::default())?;
    note("long: 3,000 paragraphs, first page", time_open(app, &document("long.docx"))?)?;
    // From the first page to the last in 40 steps, as v1.0
    let shown = frames(app)?;
    let step = (shown.get(&2).ok_or("no page 2")?[1] - shown.get(&1).ok_or("no page 1")?[1]) * 177.0 / 40.0;
    let mut slowest = Duration::ZERO;
    for _ in 0..40 {
        let start = Instant::now();
        app.wheel("paged-viewport", step, None)?;
        slowest = slowest.max(start.elapsed());
    }
    note("long: scroll, slowest step", ms(slowest))?;
    // It did go through the document
    app.settle()?;
    check(page_box(app)? > 150, "the scroll did not come to the end")?;
    // The sheet is opened from the home screen as well
    app.go_home()?;
    note("long: 200,000 rows, grid", time_open(app, &document("tall.xlsx"))?)?;
    // To a row near the end, from Enter until its value is there: typing goes through the test tool, not the app
    app.press("ControlOrMeta+g")?;
    app.wait_for("goto-input")?;
    app.type_text("A199990")?;
    let start = Instant::now();
    app.press("Enter")?;
    note(
        "long: jump to row 199,990",
        time_until(app, start, |app| {
            Ok(app.count("cell-formula")? > 0 && app.text_of("cell-formula")?.contains("Item 199990"))
        })?,
    )
}

fn count_of(app: &mut App, name: &str) -> Result<u64> {
    app.metrics()?[name].as_u64().ok_or_else(|| format!("no number of {name}"))
}

/// Zooms in, and answers how long it takes until every picture of the new size is there.
fn time_zoom(app: &mut App) -> Result<f64> {
    let before = count_of(app, "renders")?;
    let start = Instant::now();
    app.press("ControlOrMeta+=")?;
    // Asked for after the zoom has come to rest, and answered
    time_until(app, start, move |app| Ok(count_of(app, "renders")? > before && count_of(app, "waiting")? == 0))
}

fn interact(app: &mut App, _: &Fixtures) -> Result {
    app.launch(&Launch::default())?;
    app.set_scale(2.0)?;
    time_open(app, &document("long.docx"))?;
    std::thread::sleep(SETTLE);
    // Sixty pages, one every 12 ms: most are gone before they could be drawn
    let shown = frames(app)?;
    let page = shown.get(&2).ok_or("no page 2")?[1] - shown.get(&1).ok_or("no page 1")?[1];
    let before = count_of(app, "renders")?;
    for _ in 0..60 {
        app.wheel("paged-viewport", page, None)?;
        std::thread::sleep(Duration::from_millis(12));
    }
    app.settle()?;
    // A page that nobody sees any more should not have been drawn
    note("interact: pictures asked for in a fast scroll", (count_of(app, "renders")? - before) as f64)?;
    // Indexing 300 pages starts with a search in all documents
    app.launch(&Launch::default())?;
    app.set_scale(2.0)?;
    time_open(app, &document("book-300.pdf"))?;
    std::thread::sleep(SETTLE);
    app.press("ControlOrMeta+Shift+f")?;
    app.wait_for("palette-input")?;
    app.type_text("apples")?;
    std::thread::sleep(Duration::from_millis(150));
    app.press("Escape")?;
    note("interact: zoom while indexing", time_zoom(app)?)?;
    // Until nothing is read any more
    app.press("ControlOrMeta+Shift+f")?;
    app.wait_for("palette-input")?;
    app.type_text("apples")?;
    app.wait_until("the end of indexing", LIMIT * 4, |app| {
        Ok(app.count("palette-status")? == 0 || !app.text_of("palette-status")?.starts_with("Reading"))
    })?;
    app.press("Escape")?;
    app.settle()?;
    note("interact: zoom after indexing", time_zoom(app)?)
}

/// Goes to the next slide and answers the middle one of the pauses between two pictures of the fade.
fn time_fade(app: &mut App) -> Result<f64> {
    let mut count = count_of(app, "renders")?;
    let (start, mut last) = (Instant::now(), None);
    let mut pauses = Vec::new();
    app.press("ArrowRight")?;
    // The fade takes a second; v1.0 counts for a tenth longer
    while start.elapsed() < Duration::from_millis(1100) {
        let now = count_of(app, "renders")?;
        if now > count {
            // Two pictures between two looks are two short pauses
            let pause = last.replace(Instant::now()).map(|last: Instant| ms(last.elapsed()) / (now - count) as f64);
            pauses.extend(pause);
            count = now;
        }
    }
    pauses.sort_by(f64::total_cmp);
    pauses.get(pauses.len() / 2).copied().ok_or_else(|| "no fade".to_owned())
}

fn show(app: &mut App, _: &Fixtures) -> Result {
    app.launch(&Launch::default())?;
    app.set_scale(2.0)?;
    // The window that v1.0 had in this script on Windows: the time of a picture grows with its pixels
    app.resize(1269.0, 710.0)?;
    time_open(app, &document("show.pptx"))?;
    std::thread::sleep(Duration::from_secs(1));
    app.click("present-button")?;
    app.wait_for("slideshow")?;
    std::thread::sleep(SETTLE);
    // The first time the photo is decoded on the way
    note("show: between two pictures, first entry", time_fade(app)?)?;
    app.press("ArrowLeft")?;
    std::thread::sleep(Duration::from_secs(3));
    note("show: between two pictures, entered again", time_fade(app)?)?;
    // The show ends before the window closes
    app.press("Escape")?;
    app.wait_gone("slideshow")
}
