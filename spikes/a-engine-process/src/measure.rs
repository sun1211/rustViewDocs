//! `--measure`: the numbers of card P0-02. Every transfer is checked byte for byte against the pattern sent.

use std::process::Command;
use std::time::{Duration, Instant};

use crate::frame;
use crate::host::pattern;
use crate::parent::{Engine, Failure, RESTART_DELAYS, next_restart, read_mapped};

/// Long enough for any answer on a healthy child.
const SOON: Duration = Duration::from_secs(10);
/// The bitmap sizes of a retina page as `bench:calls:retina` reports them (13.1 and 19.2 MiB), rounded to whole pixels.
const SIZES: [(&str, usize); 2] = [("13.1 MiB", 13_736_344), ("19.2 MiB", 20_132_660)];

/// Value at a percentile of sorted samples.
fn percentile(samples: &mut [f64], p: f64) -> f64 {
    samples.sort_by(f64::total_cmp);
    // Nearest rank
    let rank = ((samples.len() as f64 * p).ceil() as usize).clamp(1, samples.len());
    samples[rank - 1]
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// The engine children alive now, by their command line.
fn children() -> usize {
    let output = Command::new("pgrep").args(["-f", "spike-a --engine-host"]).output();
    output.map_or(usize::MAX, |o| String::from_utf8_lossy(&o.stdout).lines().count())
}

fn check(name: &str, ok: bool, failed: &mut bool) {
    println!("{} {name}", if ok { "PASS" } else { "FAIL" });
    *failed |= !ok;
}

pub fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let mut failed = false;
    let lost = |f: Failure| std::io::Error::other(format!("{f:?}"));

    // 1. Small request round trip
    let mut engine = Engine::spawn()?;
    let mut samples = Vec::new();
    for _ in 0..1000 {
        let start = Instant::now();
        engine.send(frame::ECHO, &[7; 64]).map_err(lost)?;
        let answer = engine.receive(SOON).map_err(lost)?;
        samples.push(ms(start));
        assert!(answer.body == [7; 64], "echo returned other bytes");
    }
    let small_p95 = percentile(&mut samples, 0.95);
    println!("small round trip: p50 {:.3} ms, p95 {small_p95:.3} ms (1000 runs)", percentile(&mut samples, 0.5));
    check("small request p95 < 1 ms", small_p95 < 1.0, &mut failed);

    // 2. Bitmap transfer, both variants, to an owned buffer in the parent
    for (label, size) in SIZES {
        let expected = pattern(size);
        for (variant, kind) in [("pipe", frame::RENDER_PIPE), ("mapped file", frame::RENDER_MAP)] {
            let mut samples = Vec::new();
            // The first run builds the bitmap in the child and is not counted
            for run in 0..31 {
                let start = Instant::now();
                engine.send(kind, &(size as u32).to_le_bytes()).map_err(lost)?;
                let answer = engine.receive(SOON).map_err(lost)?;
                let pixels = if kind == frame::RENDER_MAP { read_mapped(&answer.body)? } else { answer.body };
                if run > 0 {
                    samples.push(ms(start));
                }
                assert!(pixels == expected, "{variant} {label}: bytes differ");
            }
            println!(
                "{label} by {variant}: p50 {:.2} ms, p95 {:.2} ms (30 runs, bytes equal)",
                percentile(&mut samples, 0.5),
                percentile(&mut samples, 0.95)
            );
        }
    }

    // 3. Cancel is applied while the request runs
    let id = engine.send(frame::WAIT_CANCEL, &[]).map_err(lost)?;
    let still_running = engine.receive(Duration::from_millis(100)).err() == Some(Failure::Deadline);
    let start = Instant::now();
    engine.cancel(id).map_err(lost)?;
    let answer = engine.receive(SOON).map_err(lost)?;
    println!("cancel: answered in {:.2} ms", ms(start));
    check("cancel ends a running request", still_running && answer.kind == frame::CANCELLED && answer.id == id, &mut failed);
    drop(engine);

    // 4. A stuck child: from the decision (deadline passed) to the process reaped
    let mut kills = Vec::new();
    for _ in 0..20 {
        let mut engine = Engine::spawn()?;
        engine.send(frame::SPIN, &[]).map_err(lost)?;
        assert!(engine.receive(Duration::from_millis(200)).err() == Some(Failure::Deadline), "spin answered");
        let decided = Instant::now();
        engine.kill()?;
        kills.push(ms(decided));
    }
    let worst = percentile(&mut kills, 1.0);
    println!("kill of a stuck child: p50 {:.2} ms, max {worst:.2} ms (20 runs)", percentile(&mut kills, 0.5));
    check("stuck child killed within 100 ms of the decision", worst < 100.0, &mut failed);

    // 5. A panic and an abort both reach the parent as "child exited"
    for (name, kind) in [("panic", frame::PANIC), ("abort", frame::ABORT)] {
        let mut engine = Engine::spawn()?;
        engine.send(kind, &[]).map_err(lost)?;
        let outcome = engine.receive(SOON).err();
        // Wait only for a child that is gone; one that answered is killed, so the check fails instead of hanging
        let status = if outcome == Some(Failure::Exited) { engine.wait()? } else { engine.kill()? };
        println!("{name}: parent saw {outcome:?}, {status}");
        check(&format!("{name} ends as child exited"), outcome == Some(Failure::Exited) && !status.success(), &mut failed);
    }

    // 6. A crash loop: restart after 0, 500 and 2000 ms, give up at the 4th exit
    let mut history = Vec::new();
    let mut delays = Vec::new();
    loop {
        let mut engine = Engine::spawn()?;
        engine.send(frame::ABORT, &[]).map_err(lost)?;
        assert!(engine.receive(SOON).err() == Some(Failure::Exited), "abort did not end the child");
        let exit = Instant::now();
        let Some(delay) = next_restart(&history, exit) else { break };
        history.push(exit);
        std::thread::sleep(delay);
        delays.push(delay);
    }
    println!("restart delays: {delays:?}, then stopped after {} exits", history.len() + 1);
    check("delays 0/500/2000 ms, stop at the 4th exit", delays == RESTART_DELAYS && history.len() == 3, &mut failed);
    // Exits older than the window no longer count
    let now = Instant::now() + Duration::from_secs(120);
    check("an exit after the window restarts at once", next_restart(&history, now) == Some(Duration::ZERO), &mut failed);

    // 7. Twenty runs, counting the children left after each
    let mut left = Vec::new();
    for run in 0..20 {
        let mut engine = Engine::spawn()?;
        engine.send(frame::RENDER_PIPE, &(SIZES[1].1 as u32).to_le_bytes()).map_err(lost)?;
        engine.receive(SOON).map_err(lost)?;
        // Every third run leaves the child stuck, the worst case for a clean end
        if run % 3 == 0 {
            engine.send(frame::SPIN, &[]).map_err(lost)?;
        }
        let while_running = children();
        drop(engine);
        left.push((while_running, children()));
    }
    println!("children (while running, after drop) over 20 runs: {left:?}");
    check("no engine child left after any run", left.iter().all(|&(alive, after)| alive == 1 && after == 0), &mut failed);
    Ok(!failed)
}
