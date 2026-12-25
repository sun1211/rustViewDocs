//! Draws the states of `fixtures/visual/states.toml` for `cargo xtask visual`, which compares the pictures with v1.0.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check};
use xtask::visual::{STATES, State, read_png, states, write_png};

pub fn suites() -> Vec<Suite> {
    // Each state starts an app of its own
    vec![Suite { spec: "states", name: "Pictures of states", launch: |_| Ok(Launch::default()), body: draw }]
}

/// Longer than each pause that the app makes before it draws.
const STILL: Duration = Duration::from_millis(500);

/// Where the pictures go, and the one state to draw (empty: all). Set by `cargo xtask visual`.
pub const FOLDER: &str = "VIEWDOCS_VISUAL_OUT";
pub const ONLY: &str = "VIEWDOCS_VISUAL_STATE";

fn draw(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "draws every state",
            input: "`fixtures/visual/states.toml`.",
            flow: "For each state and theme: 1) Start the app. 2) Do the steps. 3) Take a picture.",
            purpose: "The look is compared with v1.0.",
            expected: "A picture of each state in the size of the one of v1.0.",
        },
        |app, fixtures| {
            // Set by `cargo xtask visual`, which reads the pictures afterwards
            let folder = std::path::PathBuf::from(std::env::var_os(FOLDER).ok_or("run `cargo xtask visual`")?);
            let only = std::env::var(ONLY).unwrap_or_default();
            let root = vd_test_support::fixtures().join("..");
            let chosen: Vec<State> =
                all_states()?.into_iter().filter(|state| only.is_empty() || state.id == only).collect();
            // A misspelt name must not pass
            check(!chosen.is_empty(), format!("no state {only}"))?;
            for state in &chosen {
                // Light first, as v1.0
                for theme in state.themes(&root) {
                    draw_state(app, fixtures, state, theme, &folder)?;
                }
            }
            Ok(())
        },
    );
    Ok(())
}

/// The states of the fixture, which lies in the workspace like the corpus.
pub fn all_states() -> Result<Vec<State>> {
    let file = vd_test_support::fixtures().join("..").join(STATES);
    states(&std::fs::read_to_string(file).map_err(|error| error.to_string())?)
}

/// Starts the app in one theme and does the steps.
pub fn start_state(app: &mut App, fixtures: &Fixtures, state: &State, theme: &str) -> Result {
    // v1.0 took the question about a large file with a small limit, not with a large file
    let limit = state.ask_above.map(|bytes| ("VIEWDOCS_E2E_LIMITS", json!({ "softFileBytes": bytes }).to_string()));
    // A new install takes the theme of the system
    app.launch(&Launch { is_dark: theme == "dark", env: limit.into_iter().collect(), ..Launch::default() })?;
    reach(app, fixtures, state).map_err(|error| format!("{}.{theme}: {error}", state.id))
}

/// Takes the picture of a state, under the name that v1.0 gave it.
pub fn draw_state(app: &mut App, fixtures: &Fixtures, state: &State, theme: &str, folder: &std::path::Path) -> Result {
    start_state(app, fixtures, state, theme)?;
    take(app, state, &folder.join(format!("{}.{theme}.png", state.id)))
}

/// A picture of the window, or of the one element that v1.0 took.
fn take(app: &mut App, state: &State, path: &std::path::Path) -> Result {
    app.shot(path)?;
    let Some(id) = &state.element else { return Ok(()) };
    let place = app.by_id(id)?.bounds().ok_or_else(|| format!("{id} has no place"))?;
    // The window has one pixel for each point here
    write_png(path, &read_png(path)?.part(place.map(|side| side.round() as u32)))
}

fn reach(app: &mut App, fixtures: &Fixtures, state: &State) -> Result {
    app.resize(f64::from(state.size[0]), f64::from(state.size[1]))?;
    app.wait_until("the engine", Duration::from_secs(20), |app| Ok(app.state("engine")? == json!("Ready")))?;
    // Then what a user would have done
    for step in &state.steps {
        match step.split_once(' ') {
            // The notice about fonts would lie over everything
            Some(("open", key)) => open(app, &fixtures.path(key)?).and_then(|()| app.dismiss_warnings())?,
            // That notice itself
            Some(("notice", key)) => {
                open(app, &fixtures.path(key)?).and_then(|()| app.wait_for("warnings-modal").map(drop))?
            }
            // Files held over the window, always the last step: `egui` draws without a pause until they are gone
            Some(("drag", key)) => {
                let file = fixtures.path(key)?;
                park(app)?;
                app.drag_over(&[&file])?;
                return app.wait_for("drop-veil").map(drop);
            }
            // "page-link 0" is the first of several, "sheet-scroll 220 90" a place in it
            Some(("click", what)) => {
                let (id, rest) = what.split_once(' ').unwrap_or((what, ""));
                let numbers: std::result::Result<Vec<f64>, _> = rest.split_whitespace().map(str::parse).collect();
                match *numbers.map_err(|_| format!("no number in {step}"))? {
                    [] => app.click(id)?,
                    [nth] => app.click_nth(id, nth as usize)?,
                    [x, y] => app.click_at(id, x, y, None)?,
                    _ => return Err(format!("too many numbers in {step}")),
                }
            }
            Some(("press", key)) => app.press(key)?,
            // What the step before opened gets the focus a frame later. The search begins a moment after the text, but long
            // before the picture counts as still
            Some(("type", text)) => app.settle().and_then(|()| app.type_text(text))?,
            None if step == "home" => close_all(app)?,
            _ => return Err(format!("no step {step}")),
        }
    }
    park(app)
}

/// Puts the mouse where v1.0 parked it, so nothing is hovered, and waits for the last picture.
fn park(app: &mut App) -> Result {
    app.move_mouse(1.0, 1.0)?;
    wait_drawn(app)
}

/// Waits until the last picture is there: sharp pages and thumbnails begin a moment after a change, when nothing runs.
pub fn wait_drawn(app: &mut App) -> Result {
    let mut last = (Value::Null, Instant::now());
    // Asking for numbers draws nothing, so looking does not disturb it
    app.wait_until("the last picture", Duration::from_secs(20), |app| {
        app.settle()?;
        let renders = app.metrics()?["renders"].clone();
        // Another one was asked for since the last look
        if renders != last.0 {
            last = (renders, Instant::now());
        }
        Ok(last.1.elapsed() > STILL)
    })
}

/// Opens a file without the button, which is only on the home screen, and waits until it shows or has failed.
pub fn open(app: &mut App, path: &std::path::Path) -> Result {
    app.execute("documents.open", json!({ "paths": [path] }))?;
    app.settle()
}

/// The documents that are open, oldest first.
pub fn documents(app: &mut App) -> Result<Vec<Value>> {
    let list = app.state("documents")?["list"].clone();
    Ok(list.as_array().into_iter().flatten().map(|document| document["id"].clone()).collect())
}

pub fn close_all(app: &mut App) -> Result {
    for document in documents(app)? {
        app.execute("documents.close", document)?;
    }
    // The home screen, and nothing on its way any more
    app.settle()?;
    let state = app.state("documents")?;
    app.wait_for("empty-state").map_err(|error| format!("{error}; {state}"))
}
