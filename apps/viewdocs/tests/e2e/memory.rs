//! A window that stays minimised gives back what can be made again and keeps what is on screen. And the engine process
//! dies: the app goes on with a new one, and gives up on one that cannot start.
// Ported: $SRC apps/desktop/e2e/specs/16-memory.spec.mjs

use std::time::Duration;

use serde_json::json;
use vd_e2e_client::{App, Case, Launch, Result, Session, Suite, check, check_eq};

use crate::pages::{LIMIT, frames, open, pixels_of};
use crate::states::wait_drawn;

/// Three attempts with their waiting times, on a busy computer.
const GIVE_UP: Duration = Duration::from_secs(20);

pub fn suites() -> Vec<Suite> {
    let broken =
        // The second one needs an engine that never comes up
        |_: &_| Ok(Launch { env: vec![("VIEWDOCS_E2E_ENGINE_CRASH", "boot".to_owned())], ..Launch::default() });
    // The app waits 30 s, the test one
    let soon = |_: &_| Ok(Launch { env: vec![("VIEWDOCS_E2E_RELEASE_MS", "1000".to_owned())], ..Launch::default() });
    vec![
        Suite { spec: "16-memory", name: "Memory", launch: soon, body: hidden },
        Suite { spec: "16-memory", name: "Engine recovery", launch: |_| Ok(Launch::default()), body: recovery },
        Suite { spec: "16-memory", name: "Engine that cannot start", launch: broken, body: gives_up },
    ]
}

/// One of the numbers of the app.
fn metric(app: &mut App, name: &str) -> Result<u64> {
    app.metrics()?[name].as_u64().ok_or_else(|| format!("no {name}"))
}

/// Minimised until the engine has let go of the pictures of the document.
fn hide(app: &mut App) -> Result {
    app.minimize(true)?;
    app.wait_until("the engine gives its pictures back", LIMIT, |app| Ok(metric(app, "pictureBytes")? == 0))
}

fn hidden(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "[F-DESK-192] hidden for a while, the app releases its caches and keeps the pages on screen; shown again, \
                   the page is intact and is not rendered again",
            input: "`Photo report.docx`, in an app that gives memory back after 1 s instead of 30.",
            flow: "1) Read the numbers of the app and the pixels of the page. 2) Minimise the window and wait. 3) Bring it \
                   back.",
            purpose: "An app in the background is no burden, and coming back costs nothing.",
            expected: "The engine holds no pictures any more, the app only those on screen, and no more bytes than before. \
                       Afterwards the same pixels, and nothing was drawn again.",
        },
        |app, fixtures| {
            open(app, fixtures, "photoReport", "Photo report.docx")?;
            wait_drawn(app)?;
            // There is something to give back
            check(metric(app, "pictureBytes")? > 0, "the engine has no pictures")?;
            // Pages with a picture, and the bytes of all textures
            let numbers = |app: &mut App| -> Result<(u64, u64)> { Ok((metric(app, "pages")?, metric(app, "textureBytes")?)) };
            let before = numbers(app)?;
            // What the reader sees
            let (pixels, shown) = (pixels_of(app, "page-canvas")?, frames(app)?);
            let renders = metric(app, "renders")?;
            // Away, and everything that nobody sees is given back
            hide(app)?;
            let after = numbers(app)?;
            check(after.0 > 0 && after.0 <= before.0 && after.1 <= before.1, format!("{before:?}, then {after:?}"))?;
            // Back again: a picture that is asked for late would come within this wait
            app.minimize(false)?;
            wait_drawn(app)?;
            check_eq(&metric(app, "renders")?, &renders, "pictures asked for")?;
            check_eq(&frames(app)?, &shown, "pages on screen")?;
            check(pixels_of(app, "page-canvas")? == pixels, "the page has other pixels")?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "[F-DESK-192] a page scrolled to after the release is rendered again, and the engine decodes its picture \
                   again",
            input: "`Photo long.docx`, which has more pages than are drawn at once.",
            flow: "1) Minimise the window until the memory is given back, and bring it back. 2) Go to the end.",
            purpose: "What was given back comes again when it is needed.",
            expected: "The engine has pictures again, and the last page is drawn.",
        },
        |app, fixtures| {
            open(app, fixtures, "photoLong", "Photo long.docx")?;
            wait_drawn(app)?;
            hide(app)?;
            app.minimize(false)?;
            wait_drawn(app)?;
            let renders = metric(app, "renders")?;
            // Coming back alone decodes nothing
            check_eq(&metric(app, "pictureBytes")?, &0, "pictures before going to the end")?;
            // Pages that were never drawn in this state
            app.press("End")?;
            wait_drawn(app)?;
            check(metric(app, "renders")? > renders, "no page was asked for")?;
            check(metric(app, "pictureBytes")? > 0, "no picture was decoded again")?;
            app.go_home()
        },
    );
    Ok(())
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
            // The window can be there before its engine is started
            app.wait_until("a start in the new run", GIVE_UP, |app| Ok(starts(app)? > 0))?;
            let again = starts(app)?;
            app.end_restarted()?;
            check(again <= 4, format!("{again} starts in the new run"))
        },
    );
    Ok(())
}
