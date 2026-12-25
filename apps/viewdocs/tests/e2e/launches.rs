//! A second launch hands its files to the running app (P9-01; v1.0 `second-instance`, which no v1.0 test covers).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use vd_e2e_client::{App, Case, Launch, Session, Suite, check, check_eq};

/// The hook that turns the instance lock on in a test run.
const HOOK: &str = "VIEWDOCS_E2E_SINGLE_INSTANCE";

pub fn suites() -> Vec<Suite> {
    // macOS has no such lock yet (P4-07)
    if !cfg!(any(windows, target_os = "linux")) {
        return Vec::new();
    }
    let launch = |_: &_| Ok(Launch { env: vec![(HOOK, "1".to_owned())], ..Launch::default() });
    vec![Suite { spec: "single_instance", name: "Later launches", launch, body: later_launches }]
}

/// Starts the program again as a file manager does it, and waits until that launch has ended.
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
            flow: "1) Start the app. 2) Start the program again with the file, and once more with `Quarterly report.docx`, \
                   each time waiting for it to end. 3) Start it without a file.",
            purpose: "Opening a file in the file manager while the app runs must not start a second app.",
            expected: "Each later launch ends without an error, so one app is left. The first window shows the file, then the \
                       other one in a second tab; the launch without a file changes nothing.",
        },
        |app, fixtures| {
            // Started, with nothing open
            app.wait_for("empty-state")?;
            // Perhaps before the engine is ready: the file then waits for it
            launch_again(app, &[&fixtures.path("text")?])?;
            app.expect_document("Notes.txt")?;
            app.dismiss_warnings()?;
            // Another file is another tab of the same window; each launch before has ended, so one app is left
            launch_again(app, &[&fixtures.path("report")?])?;
            app.expect_document("Quarterly report.docx")?;
            app.dismiss_warnings()?;
            check_eq(&app.count("doc-tab-select")?, &2, "tabs")?;
            // One without a file only shows the window
            launch_again(app, &[])?;
            app.settle()?;
            check(app.text_of("file-chip")?.contains("Quarterly report.docx"), "another document")?;
            check_eq(&app.count("doc-tab-select")?, &2, "tabs")
        },
    );
    Ok(())
}
