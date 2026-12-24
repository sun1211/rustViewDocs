//! The walking skeleton (P5-07): the shortest way through every layer: the window, the picker, the engine process, the
//! pixels, and what is remembered.

use serde_json::{Value, json};
use vd_e2e_client::{Case, Launch, Session, Suite, check, check_eq};
use vd_test_support::corpus::manifest;
use vd_test_support::fixtures;
use vd_test_support::images::{D5_LEVELS, compare_images, read_png};

use crate::states::wait_drawn;

pub fn suites() -> Vec<Suite> {
    // One app for all three: the third needs what the first has done
    vec![Suite {
        spec: "walking_skeleton",
        name: "Walking skeleton",
        launch: |_| Ok(Launch::default()),
        body: skeleton,
    }]
}

/// Pixels per point of the page in the pictures `N@2.png` of v1.0, on a screen of 1.5 pixels per point at 100 %.
const SCALE: f64 = 1.5;

/// The first page of `Notes.txt` as v1.0 draws it.
fn expected_page() -> vd_e2e_client::Result<vd_contracts::Bitmap> {
    let files = manifest().map_err(|error| error.to_string())?;
    let notes = files.iter().find(|file| file.original_name == "Notes.txt").ok_or("no Notes.txt")?;
    // Pages count from 0 in the oracle
    read_png(&fixtures().join("oracle").join(&notes.path).join("pixels/0@2.png")).map_err(|error| error.to_string())
}

/// The part of a picture from `left`, `top` on.
fn cut(picture: &vd_contracts::Bitmap, [left, top]: [u32; 2], [width, height]: [u32; 2]) -> vd_contracts::Bitmap {
    let at = |x: u32, y: u32| (y as usize * picture.width as usize + x as usize) * 4;
    let rows = (top..top + height).flat_map(|y| picture.rgba[at(left, y)..at(left + width, y)].to_vec());
    // Row by row, four bytes for each pixel
    vd_contracts::Bitmap { width, height, rgba: rows.collect::<Vec<u8>>().into() }
}

/// Fails unless the settings hold one recent file with the four fields of v1.0, and the path only in one of them (I15).
fn check_recents(settings: &str, path: &std::path::Path) -> vd_e2e_client::Result {
    // JSON text in JSON, as v1.0 keeps it (§13)
    let outer: Value = serde_json::from_str(settings).map_err(|error| error.to_string())?;
    let inner: Value =
        serde_json::from_str(outer["settings.json"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
    let entry = &inner["recents"][0];
    let expected = json!([{ "name": "Notes.txt", "sourceId": path, "kind": "word", "openedAt": entry["openedAt"] }]);
    check_eq(&inner["recents"], &expected, "recents")?;
    check(entry["openedAt"].is_u64(), "no time")?;
    // The folder of this run is named nowhere else
    let folder = path.ancestors().nth(2).and_then(|dir| dir.file_name()).and_then(|name| name.to_str());
    check_eq(&settings.matches(folder.ok_or("no folder")?).count(), &1, "places with the path")?;
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    // No line of the document
    let leaked = text.lines().map(str::trim).filter(|line| line.len() > 5).find(|line| settings.contains(line));
    check_eq(&leaked, &None, "text of the file")
}

fn skeleton(session: &mut Session<'_>) -> vd_e2e_client::Result {
    let pictures = std::env::temp_dir().join(format!("viewdocs-skeleton-{}.png", std::process::id()));
    session.setup(
        Case {
            name: "opens a file from the empty home screen",
            input: "`Notes.txt`, chosen in the scripted file picker; a new data folder.",
            flow: "1) Start the app. 2) Look for recent files. 3) Click Open file. 4) Wait for the page.",
            purpose: "The way through every layer: window, command, platform, engine process, picture, window.",
            expected: "There are no recent files. The page of `Notes.txt` shows and the home screen is gone.",
        },
        |app, fixtures| {
            // A first start: nothing to come back to
            app.wait_for("empty-state")?;
            check_eq(&app.count("recent-list")?, &0, "recent-list")?;
            check(app.text_of("open-file-button")?.contains("Open file"), "no \"Open file\"")?;
            // An open before the engine is there would be refused
            app.wait_until("the engine", std::time::Duration::from_secs(20), |app| {
                Ok(app.state("engine")?.as_str() == Some("Ready"))
            })?;
            // The button and the scripted picker, as a user does it
            app.open_file(&fixtures.path("text")?)?;
            app.wait_for("page-canvas")?;
            // The notice about a replaced font lies over the page
            app.dismiss_warnings()?;
            check_eq(&app.count("empty-state")?, &0, "empty-state")
        },
    );
    session.test(
        Case {
            name: "shows the page with the pixels of v1.0",
            input: "`Notes.txt`, open; the oracle picture `0@2.png` of v1.0.",
            flow: "1) Set 1.5 pixels per point and a zoom of 100 %, which is the scale of the oracle picture. 2) Wait for \
                   rest. 3) Take a picture of the window and cut the page out.",
            purpose: "What the engine draws reaches the screen unchanged: not stretched, not shifted, in the right colours.",
            expected: "All of the page that is in the list has the pixels of the oracle, within the bar of the engine tests.",
        },
        |app, _| {
            // Both together make one pixel of the window one pixel of the picture
            app.set_scale(SCALE)?;
            let document = app.state("documents")?["active"].clone();
            app.execute("view.zoom", json!({ "doc": document, "change": { "to": 1.0 } }))?;
            // For a moment the page is the old picture, stretched
            wait_drawn(app)?;
            // The place of the page in pixels; it lies on whole ones
            let [left, top, ..] = app.by_id("page-canvas")?.bounds().ok_or("no page")?;
            let [left, top] = [left * SCALE, top * SCALE];
            check((left.round() - left).abs() + (top.round() - top).abs() < 0.02, format!("page at {left}, {top}"))?;
            // The status bar lies below the list, over the rest of the page
            let [_, list_top, _, list_height] = app.by_id("paged-viewport")?.bounds().ok_or("no list")?;
            let list_bottom = ((list_top + list_height) * SCALE).floor() as u32;
            // From the graphics card, so all of the way is in it
            app.shot(&pictures)?;
            let window = read_png(&pictures).map_err(|error| error.to_string())?;
            let page = expected_page()?;
            // The page is longer than the list
            let from = [left.round() as u32, top.round() as u32];
            let size = [page.width.min(window.width - from[0]), page.height.min(list_bottom.min(window.height) - from[1])];
            check(size[0] == page.width && size[1] > 800, format!("only {size:?} of the page is in the list"))?;
            let difference = compare_images(&cut(&page, [0, 0], size), &cut(&window, from, size), D5_LEVELS);
            check(difference.within_d5(), format!("{:.3} % of the pixels differ from {from:?} on, {size:?}", difference.percent()))
        },
    );
    session.test(
        Case {
            name: "remembers the file and opens it again from the list",
            input: "The data folder of the run before.",
            flow: "1) Read `settings.json`. 2) Quit and start again. 3) Click the file in the list of recent files.",
            purpose: "What is kept between two runs, and that it holds nothing private.",
            expected: "The one entry has a name, a source id, a kind and a time; the path is nowhere but in the source id, \
                       and no text of the file is there. The list has one entry, and a click shows the page again.",
        },
        |app, fixtures| {
            // What was saved is read when the app has gone
            app.settle()?;
            app.quit()?;
            let settings = std::fs::read_to_string(app.data_dir().join("settings.json")).map_err(|e| e.to_string())?;
            check_recents(&settings, &fixtures.path("text")?)?;
            // The same data folder, a new app
            app.relaunch(&Launch::default())?;
            app.wait_text("recent-item", "Notes.txt")?;
            check_eq(&app.count("recent-item")?, &1, "recent-item")?;
            app.click("recent-item")?;
            app.wait_for("page-canvas")
        },
    );
    std::fs::remove_file(&pictures).ok();
    Ok(())
}
