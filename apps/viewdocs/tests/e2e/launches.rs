//! A second launch hands its files to the running app (P9-01; v1.0 `second-instance`, which no v1.0 test covers).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use vd_e2e_client::{App, Case, Launch, Session, Suite, check, check_eq};

/// The hook that turns the instance lock on in a test run.
const HOOK: &str = "VIEWDOCS_E2E_SINGLE_INSTANCE";

pub fn suites() -> Vec<Suite> {
    // The lock is a named pipe of Windows; the other systems have none yet
    if !cfg!(windows) {
        return Vec::new();
    }
    let launch = |_: &_| Ok(Launch { env: vec![(HOOK, "1".to_owned())], ..Launch::default() });
    vec![Suite { spec: "launches", name: "Later launches", launch, body: later_launches }]
}

/// Starts the program again as Explorer does it, and waits until that launch has ended.
fn launch_again(app: &App, files: &[&Path]) -> vd_e2e_client::Result {
    let mut command = Command::new(env!("CARGO_BIN_EXE_viewdocs"));
    command.args(files).env("VIEWDOCS_DATA_DIR", app.data_dir()).env(HOOK, "1");
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    // A launch that stayed would be a second app
    for _ in 0..200 {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            return check(status.success(), format!("the second launch ended with {status}"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Ten seconds are over; it must not outlive the test
    child.kill().ok();
    child.wait().ok();
    Err("the second launch did not end".to_owned())
}

fn later_launches(session: &mut Session<'_>) -> vd_e2e_client::Result {
    session.test(
        Case {
            name: "[P9-01] a second launch opens its file in the running app and ends",
            input: "`Notes.txt` as the argument of a second launch with the same data folder.",
            flow: "1) Start the app. 2) Start the program again with the file. 3) Wait for it to end.",
            purpose: "Opening a file in Explorer while the app runs must not start a second app.",
            expected: "The second launch ends without an error, and the first window shows the page of the file.",
        },
        |app, fixtures| {
            app.wait_for("empty-state")?;
            // Perhaps before the engine is ready: the file then waits for it
            launch_again(app, &[&fixtures.path("text")?])?;
            app.wait_for("page-canvas")?;
            // It is the file of the second launch
            let documents = app.state("documents")?;
            check(documents.to_string().contains("Notes.txt"), format!("open: {documents}"))?;
            // One without a file only shows the window
            launch_again(app, &[])?;
            check_eq(&app.count("page-canvas")?, &1, "page-canvas")
        },
    );
    Ok(())
}
