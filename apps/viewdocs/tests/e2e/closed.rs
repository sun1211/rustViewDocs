//! Memory while documents are read (R2), under load (R3) and after all were closed (R4 of ARCHITECTURE §16.3), for `cargo xtask resource closed`.
// Ported: $SRC apps/desktop/e2e/long-soak.mjs (the phases `running`, `load` and `recover`, shortened)

use std::io::Write;
use std::time::Duration;

use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check, check_eq};
use xtask::resource::usage;

use crate::states::{close_all, documents, open};

/// Where each run adds its number. Set by `cargo xtask resource`.
pub const FILE: &str = "VIEWDOCS_RESOURCE_OUT";

/// The documents of the v1.0 soak: photos, a scan, slides, pictures, 177 pages, 200,000 rows.
pub const ORDER: [&str; 6] = ["photoReport", "scanPdf", "photoDeck", "photoPng", "long", "tall"];
/// Every document is read this often, so that something kept per open adds up.
const ROUNDS: usize = 3;
/// So many stay open: for a reader, and under load.
const READING: usize = 2;
const LOAD: usize = 4;
/// As after the start: what the app and the system give back late has been given back.
const REST: Duration = Duration::from_secs(15);

/// The most the texture of the letters can grow by.
const ATLAS: u64 = 4 * 1024 * 1024;

pub fn suites() -> Vec<Suite> {
    // Only when asked for: it takes minutes
    vec![Suite { spec: "closed", name: "Memory after closing", launch: |_| Ok(Launch::default()), body: closed }]
}

/// Megabytes of the app and its engine after a rest, and the bytes of all textures.
fn rested(app: &mut App) -> Result<(f64, u64)> {
    app.settle()?;
    std::thread::sleep(REST);
    // Counted by `egui`, measured by the system
    let textures = app.metrics()?["textureBytes"].as_u64().ok_or("no textures")?;
    Ok((usage(app.pid().ok_or("no app")?)?.memory_mb, textures))
}

/// Goes through a document in steps of so many points, and through its thumbnails.
pub fn read(app: &mut App, steps: usize) -> Result {
    // A sheet has other names, and no thumbnails
    for id in ["page-canvas", "sheet-scroll", "thumbnail"] {
        for _ in 0..steps {
            // What is not there is left out
            if app.count(id)? > 0 {
                app.wheel(id, 600.0, None)?;
            }
        }
    }
    app.settle()
}

/// Reads the documents one after the other with at most `most` open, and answers the memory in the middle of it.
fn read_all(app: &mut App, fixtures: &Fixtures, keys: &[&str], most: usize, steps: usize) -> Result<f64> {
    let mut seen = Vec::new();
    for key in keys {
        open(app, &fixtures.path(key)?)?;
        check(app.state("documents")?["hasFailed"] == false, format!("{key} does not open"))?;
        read(app, steps)?;
        // The oldest goes, as a reader who tidies up
        let open = documents(app)?;
        if open.len() > most {
            app.execute("documents.close", open[0].clone())?;
        }
        // Only with as many open as belong to this state
        if open.len() >= most {
            seen.push(usage(app.pid().ok_or("no app")?)?.memory_mb);
        }
    }
    // Half of the time it was less
    seen.sort_by(f64::total_cmp);
    seen.get(seen.len() / 2).copied().ok_or_else(|| "nothing was measured".to_owned())
}

fn closed(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "gives memory back when all documents are closed",
            input: "The six documents of the v1.0 soak, each three times.",
            flow: "1) Measure the home screen. 2) Open each document three times, scroll it, keep two open. 3) Once more with four \
                   open. 4) Close all. 5) Measure.",
            purpose: "An app that stays open for days must not grow.",
            expected: "All textures of pages are gone. The growth of memory goes to `cargo xtask resource`.",
        },
        |app, fixtures| {
            app.wait_until("the engine", Duration::from_secs(20), |app| {
                Ok(app.state("engine")?.as_str() == Some("Ready"))
            })?;
            let (before, textures) = rested(app)?;
            // The next one is read while the ones before are still open
            let reading = read_all(app, fixtures, &ORDER.repeat(ROUNDS), READING, 12)?;
            let load = read_all(app, fixtures, &ORDER, LOAD, 30)?;
            // Everything goes, and nothing may stay behind
            close_all(app)?;
            let (after, left) = rested(app)?;
            // For whoever watches, also when the check below fails
            println!("       {before:.1} MB before, {reading:.1} reading, {load:.1} under load, {after:.1} after");
            println!("       textures {textures} and {left} bytes");
            let file = std::env::var_os(FILE).ok_or("run `cargo xtask resource closed`")?;
            let file = std::fs::OpenOptions::new().append(true).create(true).open(file);
            file.and_then(|mut file| writeln!(file, "R2 {reading}\nR3 {load}\nR4 {}", after - before)).map_err(|error| error.to_string())?;
            check_eq(&app.metrics()?["pages"], &serde_json::json!(0), "pictures of pages")?;
            // The letters of the names may have made the one texture of the fonts larger, but not by a page for each open
            check(left <= textures + ATLAS, format!("{left} bytes of textures, {textures} before"))
        },
    );
    Ok(())
}
