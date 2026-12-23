//! What stays in memory after documents were read and closed (R4 of ARCHITECTURE §16.3), for `cargo xtask resource closed`.
// Ported: $SRC apps/desktop/e2e/long-soak.mjs (the phases `running` and `recover`, shortened)

use std::io::Write;
use std::time::Duration;

use vd_e2e_client::{App, Case, Launch, Result, Session, Suite, check, check_eq};
use xtask::resource::usage;

use crate::states::{close_all, documents, open};

/// Where each run adds its number. Set by `cargo xtask resource`.
pub const FILE: &str = "VIEWDOCS_RESOURCE_OUT";

/// The documents of the v1.0 soak: photos, a scan, slides, pictures, 177 pages, 200,000 rows.
const ORDER: [&str; 6] = ["photoReport", "scanPdf", "photoDeck", "photoPng", "long", "tall"];
/// Every document is read this often, so that something kept per open adds up.
const ROUNDS: usize = 3;
/// Two stay open while the next one is read.
const OPEN: usize = 2;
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

/// Goes through a document as a reader does.
fn read(app: &mut App) -> Result {
    // A sheet has no pages yet, only an empty canvas
    for _ in 0..12 {
        if app.count("page-canvas")? > 0 {
            app.wheel("page-canvas", 600.0, None)?;
        }
    }
    app.settle()
}

fn closed(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "gives memory back when all documents are closed",
            input: "The six documents of the v1.0 soak, each three times.",
            flow: "1) Measure the home screen. 2) Open each document, scroll it, keep two open. 3) Close all. 4) Measure.",
            purpose: "An app that stays open for days must not grow.",
            expected: "All textures of pages are gone. The growth of memory goes to `cargo xtask resource`.",
        },
        |app, fixtures| {
            app.wait_until("the engine", Duration::from_secs(20), |app| {
                Ok(app.state("engine")?.as_str() == Some("Ready"))
            })?;
            let (before, textures) = rested(app)?;
            // The next one is read while the one before is still open
            for key in ORDER.repeat(ROUNDS) {
                open(app, &fixtures.path(key)?)?;
                check(app.state("documents")?["hasFailed"] == false, format!("{key} does not open"))?;
                read(app)?;
                // The oldest goes, as a reader who tidies up
                let open = documents(app)?;
                if open.len() > OPEN {
                    app.execute("documents.close", open[0].clone())?;
                }
            }
            close_all(app)?;
            let (after, left) = rested(app)?;
            // For whoever watches, also when the check below fails
            println!("       {before:.1} MB before, {after:.1} MB after; textures {textures} and {left} bytes");
            let file = std::env::var_os(FILE).ok_or("run `cargo xtask resource closed`")?;
            let file = std::fs::OpenOptions::new().append(true).create(true).open(file);
            file.and_then(|mut file| writeln!(file, "{}", after - before)).map_err(|error| error.to_string())?;
            check_eq(&app.metrics()?["pages"], &serde_json::json!(0), "pictures of pages")?;
            // The letters of the names may have made the one texture of the fonts larger, but not by a page for each open
            check(left <= textures + ATLAS, format!("{left} bytes of textures, {textures} before"))
        },
    );
    Ok(())
}
