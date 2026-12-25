//! What a user of v1.0 finds after changing to this version, and after changing back: the real v1.0 and the app in turn on
//! one data folder. Needs a built v1.0, so it runs only when named, with `VIEWDOCS_V1` as its folder `apps/desktop`.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check, check_eq};

use crate::states::open;

/// The choices in the menu of a text document, and in that of a workbook.
const OF_WORD: [&str; 6] = ["layout", "markup", "field-codes", "paper", "theme", "status"];
const OF_SHEET: [&str; 1] = ["gridlines"];
/// One of each further kind of document, for the list of recent files.
const OTHERS: [&str; 4] = ["deck", "manual", "poster", "design"];

/// So many recent files are on a home screen, of the 20 that are kept.
const SHOWN: usize = 5;

pub fn suites() -> Vec<Suite> {
    vec![Suite { spec: "data_continuity", name: "Data of v1.0", launch: |_| Ok(Launch::default()), body: continuity }]
}

/// Runs v1.0 on the data folder, and answers what it shows its user.
fn v1(data: &Path, mode: &str, fixtures: &Fixtures, others: &[&str]) -> Result<Value> {
    let root = std::env::var("VIEWDOCS_V1").map_err(|_| "VIEWDOCS_V1 is not the folder of a built v1.0")?;
    // The same documents as this version opens
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data/continuity.mjs");
    let mut command = Command::new("node");
    command.arg(script).arg(root).arg(data).args([mode]);
    for key in ["report", "budget"].iter().chain(others) {
        command.arg(fixtures.path(key)?);
    }
    let output = command.output().map_err(|error| error.to_string())?;
    // The last line is the answer
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let answer = text.lines().last().and_then(|line| serde_json::from_str(line).ok());
    answer.ok_or_else(|| format!("no answer of v1.0: {}", String::from_utf8_lossy(&output.stderr)))
}

/// What the menu says about each choice, after choosing each once if `is_change`.
fn entries(app: &mut App, names: &[&str], is_change: bool, shown: &mut Value) -> Result {
    for name in names {
        let id = format!("more-{name}");
        // Some choices leave the menu open, some close it
        if is_change {
            app.click("more-button")?;
            app.click(&id)?;
            app.press("Escape")?;
        }
        app.click("more-button")?;
        // The choice stands behind the name of the entry
        shown["menu"][*name] = json!(app.text_of(&id)?);
        app.press("Escape")?;
        app.wait_gone("more-menu")?;
    }
    Ok(())
}

/// The same questions to this version, in the same order.
fn v2(app: &mut App, data: &Path, fixtures: &Fixtures, is_change: bool) -> Result<Value> {
    let folder = data.to_string_lossy().into_owned();
    app.launch(&Launch { env: vec![("VIEWDOCS_DATA_DIR", folder)], ..Launch::default() })?;
    app.settle()?;
    // Before anything is opened, which would change the list
    let recents: Vec<String> = app.all_by_id("recent-item")?.iter().map(|node| node.label().to_owned()).collect();
    let mut shown = json!({ "recents": recents, "menu": {} });
    open(app, &fixtures.path("report")?)?;
    app.dismiss_warnings()?;
    entries(app, &OF_WORD, is_change, &mut shown)?;
    // Drawn or not is what the user sees of it
    if is_change {
        app.click("sidebar-toggle")?;
    }
    app.settle()?;
    shown["sidebar"] = json!((app.count("sidebar")? > 0).to_string());
    // The grid has a choice of its own
    open(app, &fixtures.path("budget")?)?;
    entries(app, &OF_SHEET, is_change, &mut shown)?;
    app.quit()?;
    Ok(shown)
}

/// The files that a home screen shows of the list that is kept.
fn names(saved: &Value) -> Value {
    let all = saved["recents"].as_array().into_iter().flatten();
    all.take(SHOWN).map(|recent| recent["name"].clone()).collect()
}

fn saved(data: &Path) -> Result<Value> {
    // A file of JSON with one text in it, which is JSON again
    let text = std::fs::read_to_string(data.join("settings.json")).map_err(|error| error.to_string())?;
    let outer: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    serde_json::from_str(outer["settings.json"].as_str().unwrap_or_default()).map_err(|error| error.to_string())
}

/// Every choice that v1.0 shows is the one that this version shows.
fn check_same(old: &Value, new: &Value) -> Result {
    for name in OF_WORD.iter().chain(&OF_SHEET) {
        let word = old["menu"][*name].as_str().unwrap_or("?");
        let entry = new["menu"][*name].as_str().unwrap_or_default();
        check(entry.ends_with(word), format!("{name}: v1.0 shows {word:?}, this version {entry:?}"))?;
    }
    // The list of pages beside the document
    check_eq(&new["sidebar"], &old["sidebar"], "sidebar")
}

fn continuity(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "settings and recent files of v1.0 are there in this version, and those of this version in v1.0",
            input: "An empty data folder; six documents, one of each kind.",
            flow: "1) v1.0: turn each choice of the menu and the list of pages, open the files. 2) This version: look, then turn \
                   each choice back. 3) v1.0 again: look.",
            purpose: "Nobody loses anything by changing to this version, or by going back.",
            expected: "Each version shows the choices that the other one left, and the newest five files; all six are kept. What this version does not know \
                       in the file stays in it.",
        },
        |app, fixtures| {
            let data = app.data_dir().join("shared");
            std::fs::create_dir_all(&data).map_err(|error| error.to_string())?;
            app.quit()?;
            let old = v1(&data, "change", fixtures, &OTHERS)?;
            // Something of a later version of v1.0
            let before = saved(&data)?;
            let mut stranger = before.clone();
            stranger["later"] = json!({ "kept": true });
            let text = json!({ "settings.json": stranger.to_string() }).to_string();
            std::fs::write(data.join("settings.json"), text).map_err(|error| error.to_string())?;
            // All six are kept, though a home screen shows fewer
            check_eq(&before["recents"].as_array().map(Vec::len), &Some(6), "recent files that v1.0 keeps")?;
            // All of it is here
            let seen = v2(app, &data, fixtures, false)?;
            check_same(&old, &seen).map_err(|error| format!("after v1.0: {error}"))?;
            // One of each is changed
            let changed = v2(app, &data, fixtures, true)?;
            check(changed["menu"] != seen["menu"], "nothing has changed")?;
            let after = saved(&data)?;
            // For the record; the rest of the file names folders of this computer
            println!("       v1.0 left        {}\n       this version left {}", before["view"], after["view"]);
            check_eq(&after["later"], &json!({ "kept": true }), "what this version does not know")?;
            // And v1.0 goes on with it
            let again = v1(&data, "look", fixtures, &[])?;
            check_same(&again, &changed).map_err(|error| format!("back in v1.0: {error}"))?;
            // Its home screen was looked at before it opened anything: what this version left there, newest first
            check_eq(&again["recents"], &names(&after), "recent files in v1.0")?;
            // Both show the same part of the list
            check_eq(&seen["recents"].as_array().map(Vec::len), &again["recents"].as_array().map(Vec::len), "how many")?;
            check_eq(&seen["recents"], &names(&before), "recent files in this version")
        },
    );
    Ok(())
}
