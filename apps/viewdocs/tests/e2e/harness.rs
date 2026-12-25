//! The harness itself: every way a spec can drive and read the app, on the home screen and one small document.

use std::time::Duration;

use serde_json::{Value, json};
use vd_e2e_client::{App, Case, Launch, Session, Suite, check, check_eq, near};

const ENGINE_LIMIT: Duration = Duration::from_secs(20);

pub fn suites() -> Vec<Suite> {
    // Each starts the app with a new data folder
    vec![
        Suite { spec: "harness", name: "Harness", launch: |_| Ok(Launch::default()), body: harness },
        Suite { spec: "harness", name: "Harness: test hooks", launch: hooks, body: hooked },
        Suite { spec: "harness", name: "Harness: an engine that cannot start", launch: broken_engine, body: broken },
    ]
}

/// The limits and the picker's answer come from the environment.
fn hooks(fixtures: &vd_e2e_client::Fixtures) -> vd_e2e_client::Result<Launch> {
    let report = fixtures.path("report")?;
    // Smaller than any real document
    let env = vec![
        ("VIEWDOCS_E2E_LIMITS", r#"{"maxFileBytes": 100}"#.to_owned()),
        ("VIEWDOCS_E2E_PICK", report.display().to_string()),
    ];
    Ok(Launch { env, is_dark: true, ..Launch::default() })
}

fn broken_engine(_: &vd_e2e_client::Fixtures) -> vd_e2e_client::Result<Launch> {
    Ok(Launch { env: vec![("VIEWDOCS_E2E_ENGINE_CRASH", "boot".to_owned())], ..Launch::default() })
}

fn wait_engine(app: &mut App, state: &str) -> vd_e2e_client::Result {
    app.wait_until(&format!("engine {state}"), ENGINE_LIMIT, |app| {
        Ok(app.state("engine")?.as_str().is_some_and(|now| now.starts_with(state)))
    })
}

/// The input that has reached the app, newest last.
fn received(app: &mut App) -> vd_e2e_client::Result<Vec<String>> {
    serde_json::from_value(app.window()?["received"].clone()).map_err(|error| error.to_string())
}

/// Fails unless the app has got input that contains every part.
fn check_received(app: &mut App, parts: &[&str]) -> vd_e2e_client::Result {
    let all = received(app)?;
    let is_there = all.iter().any(|event| parts.iter().all(|part| event.contains(part)));
    check(is_there, format!("{parts:?} not in {all:?}"))
}

fn harness(session: &mut Session<'_>) -> vd_e2e_client::Result {
    session.setup(
        Case {
            name: "finds the home screen by its test ids",
            input: "No document.",
            flow: "1) Start the app. 2) Read the window and the elements of the home screen.",
            purpose: "Every other test finds what it needs by the test ids of v1.0.",
            expected: "The content is 1280 by 828 points. There is one `empty-state` and one enabled `open-file-button` \
                       with a place in the window; an id that does not exist is found 0 times.",
        },
        |app, _| {
            // The first screen needs no engine
            app.wait_for("empty-state")?;
            app.expect_size(1280.0, 828.0)?;
            // Known by role and state, not only by its id
            let button = app.by_id("open-file-button")?;
            check(!button.is("disabled") && button.bounds().is_some(), format!("{button:?}"))?;
            // Counting is how a spec says that something is gone
            check_eq(&app.count("empty-state")?, &1, "empty-state")?;
            check_eq(&app.count("no-such-id")?, &0, "no-such-id")
        },
    );
    session.test(
        Case {
            name: "comes to rest and then draws nothing",
            input: "The home screen.",
            flow: "1) Wait until the engine is ready and the app has settled. 2) Read the number of frames twice.",
            purpose: "Tests wait for rest instead of waiting for time; looking must not wake the app.",
            expected: "The second number is the first one, and the app says that it is settled.",
        },
        |app, _| {
            wait_engine(app, "Ready")?;
            // Starting the engine is over, and what it caused
            app.settle()?;
            let before = app.window()?;
            check_eq(&before["settled"], &json!(true), "settled")?;
            // Reading goes over the same channel and must not cause a frame
            let after = app.window()?;
            check_eq(&after["frame"], &before["frame"], "frames")
        },
    );
    session.test(
        Case {
            name: "presses a key, a key with modifiers, and types",
            input: "The home screen.",
            flow: "1) Press Tab. 2) Press Ctrl/Cmd+Shift+F. 3) Press A. 4) Type `Hallo ß`.",
            purpose: "Keys and text take the way of a real keyboard through the app.",
            expected: "An element has the focus after Tab. The app got the F key with the command and shift keys, \
                       the letter of the A key, and each letter of the text; `H` with Shift, and `ß` without a \
                       key.",
        },
        |app, _| {
            // The focus shows that a widget has used the key
            app.press("Tab")?;
            let focused = app.nodes()?.iter().filter(|node| node.is("focused") && node.role() == "Button").count();
            check_eq(&focused, &1, "buttons with the focus")?;
            // It opens the palette, whose field takes the text; what arrived is looked at
            app.press("ControlOrMeta+Shift+f")?;
            check_received(app, &["Key { key: F", "pressed: true", "shift: true", "command: true"])?;
            // On Windows and Linux the command key is the control key, and widgets may ask for either
            let ctrl = format!("ctrl: {}", cfg!(not(target_os = "macos")));
            check_received(app, &["Key { key: F", "pressed: true", &ctrl])?;
            // The field takes the keys once it has the focus, a frame or two later
            app.wait_until("the field", ENGINE_LIMIT, |app| {
                Ok(app.count("palette-input")? > 0 && app.by_id("palette-input")?.is("focused"))
            })?;
            // A key with a letter writes it as well
            app.press("a")?;
            check_received(app, &["Text(\"a\")"])?;
            // A typed letter is a key press that writes; a letter no key has is only written
            app.type_text("Hallo ß")?;
            check_received(app, &["Key { key: H", "pressed: true", "shift: true"])?;
            check_received(app, &["Key { key: Space", "pressed: true"])?;
            check_received(app, &["Text(\"H\")"])?;
            check_received(app, &["Text(\"ß\")"])?;
            // All of it is in the field, in order
            check_eq(&app.by_id("palette-input")?.value(), &"aHallo ß", "the field")?;
            // The next case starts at the home screen
            app.press("Escape")?;
            app.wait_gone("palette")
        },
    );
    session.test(
        Case {
            name: "moves the mouse, turns the wheel and drags",
            input: "The home screen.",
            flow: "1) Hover the Open button. 2) Turn the wheel by 120 over it. 3) Drag by 40, 30 points.",
            purpose: "Scrolling, zooming with the wheel and selecting text are tested with these.",
            expected: "The app got the wheel movement, a press, the pointer on its way, and a release 40 and 30 points \
                       away from the press.",
        },
        |app, _| {
            // The wheel goes to what is under the pointer
            app.hover("open-file-button")?;
            app.wheel("open-file-button", 120.0, None)?;
            check_received(app, &["MouseWheel", "delta: [0.0 -120.0]"])?;
            // Press, five steps and release are frames of their own
            app.drag("empty-state", (10.0, 10.0), (40.0, 30.0))?;
            let [left, top, ..] = app.by_id("empty-state")?.bounds().ok_or("no place")?;
            // Points, one digit after the comma as they are printed
            let at = |x: f64, y: f64| format!("pos: [{:.1} {:.1}]", left + x, top + y);
            check_received(app, &["PointerButton", &at(10.0, 10.0), "pressed: true"])?;
            // One of the places between
            let way = format!("PointerMoved([{:.1} {:.1}])", left + 26.0, top + 22.0);
            check_received(app, &[&way])?;
            check_received(app, &["PointerButton", &at(50.0, 40.0), "pressed: false"])
        },
    );
    session.test(
        Case {
            name: "drops two files",
            input: "`Notes.txt` and `Quarterly report.docx`.",
            flow: "1) Hold both files over the window. 2) Take them away. 3) Drop both.",
            purpose: "Opening by drag and drop is tested with this.",
            expected: "The app sees 2 files over the window, then none. It got both, by their whole paths, and only from \
                       the drop.",
        },
        |app, fixtures| {
            let files = [fixtures.path("text")?, fixtures.path("report")?];
            let files: Vec<&std::path::Path> = files.iter().map(AsRef::as_ref).collect();
            // Held over the window, and taken away
            app.drag_over(&files)?;
            check_eq(&app.window()?["hovering"], &json!(2), "files over the window")?;
            app.drag_leave()?;
            check_eq(&app.window()?["hovering"], &json!(0), "files over the window")?;
            let dropped =
                |all: Vec<String>| all.iter().filter(|event| event.starts_with("Dropped ")).cloned().collect();
            // Holding is not dropping
            let none: Vec<String> = dropped(received(app)?);
            check(none.is_empty(), format!("{none:?}"))?;
            app.drop_files(&files)?;
            // Both in one drop, in their order
            let both: Vec<String> = dropped(received(app)?);
            let expected: Vec<String> = files.iter().map(|path| format!("Dropped {}", path.display())).collect();
            check_eq(&both, &expected, "dropped")?;
            // They open; the next case starts at the home screen
            app.dismiss_warnings()?;
            app.go_home()
        },
    );
    session.test(
        Case {
            name: "answers the file picker and opens the file with a click",
            input: "`Notes.txt`.",
            flow: "1) Script a cancelled picker and click Open. 2) Script the file and click Open. 3) Wait for rest.",
            purpose: "A real picker would wait for a person.",
            expected: "Nothing opens after the cancelled picker. Then the page shows, the engine has drawn it, and the \
                       state names the document without its folder.",
        },
        |app, fixtures| {
            // An open before that would be refused
            wait_engine(app, "Ready")?;
            app.call("platform.fake.pick", &Value::Null)?;
            app.click("open-file-button")?;
            app.settle()?;
            check_eq(&app.count("empty-state")?, &1, "empty-state")?;
            // The button of the home screen, as a user does it
            app.open_file(&fixtures.path("text")?)?;
            // At rest the document is open and drawn; reading, opening and drawing are three jobs. The notice about a
            // replaced font lies over it
            app.dismiss_warnings()?;
            check_eq(&app.count("page-canvas")?, &1, "page-canvas")?;
            let documents = app.state("documents")?;
            check_eq(&documents["list"][0]["name"], &json!("Notes.txt"), "name")?;
            // Counted by the engine's side of the app
            let metrics = app.metrics()?;
            check(metrics["renders"].as_u64() > Some(0) && metrics["pages"].as_u64() > Some(0), metrics.to_string())?;
            check(!documents.to_string().contains("documents"), format!("a folder in {documents}"))
        },
    );
    session.test(
        Case {
            name: "reads a pixel and takes a picture of the window",
            input: "`Notes.txt`, open.",
            flow: "1) Wait for rest. 2) Read a pixel in the margin of the page. 3) Take a picture of the window.",
            purpose: "Colours and whole pictures are compared with those of v1.0.",
            expected: "The margin is white. The picture is a PNG file of 1280 by 828 pixels times the scale.",
        },
        |app, _| {
            // The pixels are there when nothing happens any more
            app.settle()?;
            let colour = app.pixel_at("page-canvas", 20.0, 20.0)?;
            check(near(colour, [255, 255, 255], 2), format!("{colour:?}"))?;
            // The whole window, as a PNG file
            let picture = app.screenshot()?;
            check(picture.starts_with(b"\x89PNG\r\n\x1a\n"), "no PNG file")?;
            // The size is at a fixed place in the file
            let side = |at: usize| picture.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
            let scale = app.window()?["scale"].as_f64().unwrap_or_default();
            let expected = [1280.0, 828.0].map(|points: f64| Some((points * scale).round() as u32));
            check_eq(&[side(16), side(20)], &expected, "size")
        },
    );
    session.test(
        Case {
            name: "changes the size and the scale of the window",
            input: "`Notes.txt`, open.",
            flow: "1) Resize to 900 by 700. 2) Set the scale to 1.5. 3) Set both back.",
            purpose: "Layouts for small windows and sharp pages on every screen are tested with this.",
            expected: "The app has the size in points both times, the scale it was given, and the page in the middle.",
        },
        |app, _| {
            let scale = app.window()?["scale"].as_f64().unwrap_or(1.0);
            // The size in points stays when the scale changes
            app.resize(900.0, 700.0)?;
            app.expect_size(900.0, 700.0)?;
            app.set_scale(1.5)?;
            app.expect_size(900.0, 700.0)?;
            check_eq(&app.window()?["scale"], &json!(1.5), "scale")?;
            // Places are in points too: the page is still in the middle
            let [left, _, width, _] = app.by_id("page-canvas")?.bounds().ok_or("no page")?;
            let middle = left + width / 2.0;
            check((middle - 450.0).abs() < 10.0, format!("the middle of the page is at {middle}"))?;
            // The next tests expect the usual window
            app.set_scale(scale)?;
            app.resize(1280.0, 828.0)
        },
    );
    session.test(
        Case {
            name: "runs a command and lists all of them",
            input: "`Notes.txt`, open.",
            flow: "1) List the commands. 2) Close the document with `documents.close`. 3) Run a command that is not there.",
            purpose: "Menu items are driven this way.",
            expected: "The list has `documents.close`; the home screen shows again; the unknown command is refused.",
        },
        |app, _| {
            // The registry of the kernel
            let commands = app.call("engine.commands", &Value::Null)?;
            check(commands.as_array().is_some_and(|all| all.contains(&json!("documents.close"))), "no documents.close")?;
            let id = app.state("documents")?["active"].clone();
            // The way a menu item takes
            app.execute("documents.close", id)?;
            app.wait_for("empty-state")?;
            // Refused, not ignored
            check(app.execute("no.such.command", Value::Null).is_err(), "an unknown command ran")
        },
    );
    session.test(
        Case {
            name: "kills the engine and sees it start again",
            input: "The home screen.",
            flow: "1) Read the metrics. 2) Kill the engine process. 3) Wait until the engine is ready again.",
            purpose: "What the app does after a crash is tested with this.",
            expected: "One more engine has started, and it uses memory.",
        },
        |app, _| {
            wait_engine(app, "Ready")?;
            let starts = app.metrics()?["engineStarts"].as_u64().unwrap_or_default();
            // The process is gone at once, the app stays
            app.kill_engine()?;
            app.wait_until("another engine", ENGINE_LIMIT, |app| {
                Ok(app.metrics()?["engineStarts"].as_u64() > Some(starts))
            })?;
            wait_engine(app, "Ready")?;
            // The number is that of the new process
            let memory = app.metrics()?["engineRss"].as_u64().unwrap_or_default();
            check(memory > 1_000_000, format!("engine memory {memory}"))
        },
    );
    session.test(
        Case {
            name: "quits and starts again with the same data folder",
            input: "`Notes.txt` was open before.",
            flow: "1) Quit. 2) Start with the same data folder. 3) Start with a new one.",
            purpose: "What the app remembers is tested with this.",
            expected: "The program ends with exit code 0. The recent file is there in the same folder, and not in a new one.",
        },
        |app, _| {
            app.settle()?;
            // The same folder
            app.relaunch(&Launch::default())?;
            app.wait_text("empty-state", "Notes.txt")?;
            // Another folder is another installation
            app.launch(&Launch::default())?;
            app.wait_for("empty-state")?;
            wait_engine(app, "Ready")?;
            app.settle()?;
            check(!app.text_of("empty-state")?.contains("Notes.txt"), "a new folder knows the file")
        },
    );
    Ok(())
}

fn hooked(session: &mut Session<'_>) -> vd_e2e_client::Result {
    session.test(
        Case {
            name: "takes limits, the picker's answer and the theme of the system from its start",
            input: "`Quarterly report.docx` (4,818 bytes), with a limit of 100 bytes and a dark system.",
            flow: "1) Read the settings. 2) Click Open without scripting an answer. 3) Read the state.",
            purpose: "Limits are tested with small files, and a first start with both themes.",
            expected: "The saved theme is dark. The file is refused, and the home screen says so.",
        },
        |app, _| {
            wait_engine(app, "Ready")?;
            app.settle()?;
            // A new install takes the theme of the system
            let window = app.pixel_at("app", 4.0, 4.0).or_else(|_| app.pixel_at("empty-state", 4.0, 4.0))?;
            check(window.iter().all(|channel| *channel < 80), format!("not dark: {window:?}"))?;
            // The answer was scripted by the environment
            app.click("open-file-button")?;
            // The report is far larger than the limit of this run
            app.wait_until("the refusal", ENGINE_LIMIT, |app| Ok(app.state("documents")?["hasFailed"] == json!(true)))
        },
    );
    Ok(())
}

fn broken(session: &mut Session<'_>) -> vd_e2e_client::Result {
    session.test(
        Case {
            name: "starts engines that die at once",
            input: "The hook `VIEWDOCS_E2E_ENGINE_CRASH=boot`.",
            flow: "1) Start the app. 2) Wait until it gives up on the engine.",
            purpose: "The screen for an engine that cannot start is tested with this.",
            expected: "The engine is started 4 times (3 restarts in a minute), then it is stopped.",
        },
        |app, _| {
            // With the waiting times of the policy: at once, after 500 and after 2,000 ms
            wait_engine(app, "Stopped")?;
            // The first start and three more
            check_eq(&app.metrics()?["engineStarts"], &json!(4), "starts")
        },
    );
    Ok(())
}
