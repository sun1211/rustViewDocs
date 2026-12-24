//! The engine process dies: the app goes on with a new one, and gives up on one that cannot start.
// Ported: $SRC apps/desktop/e2e/specs/16-memory.spec.mjs (cases 3 and 4)

use std::time::Duration;

use serde_json::json;
use vd_e2e_client::{App, Case, Launch, Result, Session, Suite, check, check_eq};

use crate::pages::LIMIT;

/// Three attempts with their waiting times, on a busy computer.
const GIVE_UP: Duration = Duration::from_secs(20);

pub fn suites() -> Vec<Suite> {
    let broken =
        // The second one needs an engine that never comes up
        |_: &_| Ok(Launch { env: vec![("VIEWDOCS_E2E_ENGINE_CRASH", "boot".to_owned())], ..Launch::default() });
    vec![
        Suite { spec: "16-memory", name: "Engine recovery", launch: |_| Ok(Launch::default()), body: recovery },
        Suite { spec: "16-memory", name: "Engine that cannot start", launch: broken, body: gives_up },
    ]
}

fn starts(app: &mut App) -> Result<u64> {
    app.metrics()?["engineStarts"].as_u64().ok_or_else(|| "no number of starts".to_owned())
}

fn recovery(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "[F-DESK-194] when the engine process dies the window goes home and says the viewer restarted, and documents \
                   open again",
            input: "`Quarterly report.docx`, open.",
            flow: "1) Kill the engine. 2) Look at every state of the window until the home screen shows. 3) Open the report.",
            purpose: "The reader knows why the document is gone. A page without an engine must not look alive.",
            expected: "The home screen and the notice \"The viewer restarted.\", one new engine. The page never stands there \
                       once the new engine is ready.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("report")?, "Quarterly report.docx", "page-canvas")?;
            let before = starts(app)?;
            // It dies with a page on screen
            app.kill_engine()?;
            app.wait_until("the home screen", GIVE_UP, |app| {
                // Read before the elements: they are of the same moment or later
                let is_ready = app.state("engine")? == json!("Ready") && starts(app)? > before;
                let pages = app.count("page-canvas")?;
                check(!is_ready || pages == 0, "a page of the old engine beside the new one")?;
                Ok(is_ready && app.count("empty-state")? == 1)
            })?;
            // Said once
            app.wait_until("the notice", LIMIT, |app| Ok(app.text_of("toast")?.contains("The viewer restarted.")))?;
            check_eq(&(starts(app)?, app.count("toast")?), &(before + 1, 1), "starts and notices")?;
            // The new engine works
            app.open_and_wait(&fixtures.path("report")?, "Quarterly report.docx", "page-canvas")?;
            app.go_home()
        },
    );
    Ok(())
}

fn gives_up(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "[F-DESK-194] an engine that dies at every start is tried three times and then given up on: the window says so \
                   and does not spin",
            input: "An engine that ends at once.",
            flow: "1) Start the app and wait. 2) Wait 3.5 seconds more. 3) Click Restart.",
            purpose: "No endless loop, and a way on.",
            expected: "\"The viewer stopped. Restart ViewDocs to continue.\" and a button after 4 starts; none follows. The \
                       button ends the app, and a new run of it takes its place.",
        },
        |app, _| {
            // After its last attempt
            app.wait_until("the stopped screen", GIVE_UP, |app| Ok(app.count("engine-stopped")? == 1))?;
            let text = app.text_of("engine-stopped")?;
            check(text.contains("The viewer stopped. Restart ViewDocs to continue."), text)?;
            // The first start and three more
            check_eq(&(starts(app)?, app.count("engine-restart")?), &(4, 1), "starts and buttons")?;
            // Longer than the longest waiting time of the policy: the delay is what is tested
            std::thread::sleep(Duration::from_millis(3500));
            check_eq(&(starts(app)?, app.count("engine-stopped")?), &(4, 1), "starts and screens later")?;
            // A run of its own, which counts from the beginning
            app.click("engine-restart")?;
            app.follow_restart()?;
            let again = starts(app)?;
            app.end_restarted()?;
            check((1..=4).contains(&again), format!("{again} starts in the new run"))
        },
    );
    Ok(())
}
