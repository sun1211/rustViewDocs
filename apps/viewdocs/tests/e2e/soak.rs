//! Hours of use in a short time, for `cargo xtask soak`: at rest, reading, under load, hidden, and at rest again. What
//! the app and the engine hold is written down once a minute, and at the end neither may hold more than at the start.
// Ported: $SRC apps/desktop/e2e/{soak,long-soak}.mjs (its simulated sleep and lock are tests of P4-12)

use std::io::Write;
use std::time::{Duration, Instant};

use serde_json::Value;
use vd_e2e_client::{App, Case, Fixtures, Launch, Result, Session, Suite, check, check_eq};
use xtask::resource::{Process, processes};

use crate::closed::{ORDER, read};
use crate::states::{close_all, documents, open};

/// How long all phases take together, and where the samples go. Set by `cargo xtask soak`.
const MINUTES: &str = "VIEWDOCS_SOAK_MINUTES";
const FILE: &str = "VIEWDOCS_SOAK_OUT";
/// A reader opens the next document after this long.
const ROUND: Duration = Duration::from_secs(30);
/// How often the system is asked.
const SAMPLE: Duration = Duration::from_secs(60);
/// No picture may be drawn for this long while nobody does anything.
const STILL: Duration = Duration::from_secs(10);
/// So often a rest is taken again when someone uses the computer.
const RESTS: usize = 30;

pub fn suites() -> Vec<Suite> {
    // Only when asked for: it takes hours
    vec![Suite { spec: "soak", name: "Hours of use", launch: |_| Ok(Launch::default()), body: soak }]
}

/// What the app and its engine hold at one moment.
struct Sample {
    processes: Vec<Process>,
    textures: u64,
    documents: u64,
}

/// The samples, written down as they are taken: a run that breaks off has said something.
struct Watch {
    start: Instant,
    last: Option<Instant>,
}

impl Watch {
    fn sample(&mut self, app: &mut App, phase: &str) -> Result<Sample> {
        let metrics = app.metrics()?;
        let number = |name: &str| metrics[name].as_u64().ok_or_else(|| format!("no number of {name}"));
        // The system first: the app does not move while it answers
        let sample = Sample {
            processes: processes(app.pid().ok_or("no app")?)?,
            textures: number("textureBytes")?,
            documents: number("documents")?,
        };
        // The next one is a minute later
        self.last = Some(Instant::now());
        let mut line = format!("{:.1}\t{phase}", self.start.elapsed().as_secs_f64() / 60.0);
        // The app, then its engine
        for process in &sample.processes {
            line += &format!("\t{:.1}\t{}\t{}", megabytes(process), process.threads, process.handles);
        }
        line += &format!("\t{}\t{}", sample.textures / 1024, sample.documents);
        let file = std::env::var_os(FILE).ok_or("run `cargo xtask soak`")?;
        let file = std::fs::OpenOptions::new().create(true).append(true).open(file);
        file.and_then(|mut file| writeln!(file, "{line}")).map_err(|error| error.to_string())?;
        Ok(sample)
    }

    /// Does `body` again and again for so many minutes, at least once.
    fn during(
        &mut self,
        app: &mut App,
        (phase, minutes): (&str, f64),
        mut body: impl FnMut(&mut App) -> Result,
    ) -> Result {
        // A phase has a length, not a number of rounds
        let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
        loop {
            if let Err(error) = body(app) {
                // Whoever uses the computer has put the window away: it comes back, and the round is done again
                if app.window()?["minimized"] != true {
                    return Err(error);
                }
                app.minimize(false)?;
                app.settle()?;
                continue;
            }
            // The question costs time of its own, so it is not asked in each round
            if self.last.is_none_or(|last| last.elapsed() >= SAMPLE) {
                self.sample(app, phase)?;
            }
            if Instant::now() >= end {
                return Ok(());
            }
        }
    }
}

fn megabytes(process: &Process) -> f64 {
    process.memory.unwrap_or_default() as f64 / (1024.0 * 1024.0)
}

/// Rests for a part of the phase, and checks that nothing is drawn meanwhile. Someone who moves the mouse over the
/// window or clicks on another one causes pictures, and rightly so. So does the look at the idle time each minute, the one
/// timer that may run (RS4). Such a rest does not count and is taken again; a timer that comes often leaves no rest.
fn rest(app: &mut App) -> Result {
    for _ in 0..RESTS {
        app.settle()?;
        // Not from the metrics: that question wakes the app, which draws two pictures for it
        let before = app.call("ui.inspect", &Value::Null)?;
        std::thread::sleep(STILL);
        let after = app.call("ui.inspect", &Value::Null)?;
        check(before["frame"].is_u64(), "no number of pictures")?;
        if after["frame"] == before["frame"] {
            return Ok(());
        }
        // Said by the app before the rest
        if before["dueInMs"].as_u64().is_some_and(|due| u128::from(due) < STILL.as_millis()) {
            continue;
        }
        // Without input nobody asked for them
        check(
            after["realInput"] != before["realInput"],
            format!("{} after {}: drawn at rest", after["frame"], before["frame"]),
        )?;
    }
    Err("the window never rested".to_owned())
}

/// Opens the next document, reads it, and closes the oldest one when more than `most` are open.
fn round(app: &mut App, fixtures: &Fixtures, key: &str, most: usize, steps: usize) -> Result {
    open(app, &fixtures.path(key)?)?;
    check(app.state("documents")?["hasFailed"] == false, format!("{key} does not open"))?;
    // Down to the end, with its thumbnails
    read(app, steps)?;
    let open = documents(app)?;
    if open.len() > most {
        // As a reader who tidies up
        app.execute("documents.close", open[0].clone())?;
    }
    Ok(())
}

fn soak(session: &mut Session<'_>) -> Result {
    session.test(
        Case {
            name: "after hours of use the app and its engine hold no more than at the start",
            input: "The six documents of the v1.0 soak, in turn.",
            flow: "1) Rest on the home screen, a tenth of the time. 2) Every 30 seconds open and read the next document, two \
                   stay open: half of it. 3) Without a pause, four stay open: 15 %. 4) In the task bar: 5 %. 5) Close all and \
                   rest: a fifth.",
            purpose: "An app that stays open for days must not grow.",
            expected: "At the end the memory of each process is at most a tenth above that of the first rest; the engine has no \
                       document; at rest nothing is drawn.",
        },
        |app, fixtures| {
            let minutes = std::env::var(MINUTES).ok().and_then(|text| text.parse::<f64>().ok());
            let minutes = minutes.ok_or("run `cargo xtask soak`")?;
            app.wait_until("the engine", Duration::from_secs(20), |app| {
                Ok(app.state("engine")?.as_str() == Some("Ready"))
            })?;
            let mut watch = Watch { start: Instant::now(), last: None };
            watch.during(app, ("idle", minutes * 0.1), rest)?;
            let first = watch.sample(app, "idle")?;
            // They go on in the next phase where this one stopped
            let mut keys = ORDER.iter().cycle();
            // As a reader does it
            watch.during(app, ("reading", minutes * 0.5), |app| {
                let start = Instant::now();
                round(app, fixtures, keys.next().ok_or("no document")?, 2, 12)?;
                std::thread::sleep(ROUND.saturating_sub(start.elapsed()));
                Ok(())
            })?;
            // As fast as it goes
            watch.during(app, ("load", minutes * 0.15), |app| {
                round(app, fixtures, keys.next().ok_or("no document")?, 4, 30)
            })?;
            app.minimize(true)?;
            watch.during(app, ("hidden", minutes * 0.05), |_| {
                std::thread::sleep(STILL);
                Ok(())
            })?;
            app.minimize(false)?;
            // Nothing is open any more
            close_all(app)?;
            watch.during(app, ("recovery", minutes * 0.2), rest)?;
            let last = watch.sample(app, "recovery")?;
            check_eq(&last.documents, &0, "documents in the engine")?;
            check_eq(&last.processes.len(), &first.processes.len(), "processes")?;
            // The app first, then the engine
            // A tenth is what the system and the fonts may add
            for (name, (first, last)) in ["app", "engine"].iter().zip(first.processes.iter().zip(&last.processes)) {
                let (before, after) = (megabytes(first), megabytes(last));
                println!("       {name}: {before:.1} MB at first, {after:.1} MB at last");
                check(after <= before * 1.1, format!("the {name} went from {before:.1} to {after:.1} MB"))?;
            }
            Ok(())
        },
    );
    Ok(())
}
