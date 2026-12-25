//! `cargo xtask bench`: how fast the engine is and what the app uses, in one run and one report.

use std::fmt::Write as _;

use crate::perf::Phase;
use crate::resource::{Measured, Options as Resources};

/// What `--quick` measures: all but `closed`, which reads eighteen documents.
const QUICK: [&str; 4] = ["start", "idle-home", "idle-doc", "size"];
const QUICK_IDLE: &str = "10";

/// `[--quick] [--strict]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Runs of the engine phases.
    pub engine_runs: usize,
    pub resources: Resources,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let is_known = |arg: &&String| ["--quick", "--strict"].contains(&arg.as_str());
        // A slip must not start minutes of work
        if let Some(arg) = args.iter().find(|arg| !is_known(arg)) {
            return Err(format!("bench: unknown {arg}; there are --quick, --strict"));
        }
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        let mut words: Vec<&str> = Vec::new();
        if has("--quick") {
            words.extend(QUICK);
            words.extend(["--runs", "1", "--idle", QUICK_IDLE]);
        }
        let mut resources = Resources::parse(&words.into_iter().map(str::to_owned).collect::<Vec<_>>())?;
        // One run and no more: it is a first look, not a proof
        resources.may_repeat = !has("--quick");
        // Judged only when asked, on every system: the numbers depend on the machine
        resources.strict = has("--strict");
        Ok(Self { engine_runs: if has("--quick") { 3 } else { 5 }, resources })
    }
}

/// The numbers over a limit: phases slower than v1.0, and budgets that do not hold.
#[must_use]
pub fn over(phases: &[Phase], measured: &[Measured]) -> Vec<String> {
    let slower = phases.iter().filter(|phase| phase.is_slower()).map(|phase| phase.name.clone());
    slower.chain(crate::resource::over(measured)).collect()
}

/// The report as Markdown: `machine` says where and when it was measured.
#[must_use]
pub fn report(machine: &str, phases: &[Phase], measured: &[Measured]) -> String {
    let mut text = format!("# Benchmark of ViewDocs\n\n{machine}\n\n## Engine: time of each phase\n\n");
    text.push_str("| Phase | v2 (ms) | v1.0 (ms) | |\n|---|---:|---:|---|\n");
    for phase in phases {
        // Without a number of v1.0 there is nothing to be slower than
        let theirs = phase.theirs.map_or_else(|| "–".to_owned(), |theirs| format!("{theirs:.1}"));
        let verdict = if phase.is_slower() { "SLOWER" } else { "" };
        // Writing into a string cannot fail
        writeln!(text, "| {} | {:.3} | {theirs} | {verdict} |", phase.name, phase.ours).ok();
    }
    text.push_str(
        "\n## App: time, memory, CPU and size\n\n| Measured | Median | Lowest | Highest | Runs | Limit | |\n",
    );
    text.push_str("|---|---:|---:|---:|---:|---:|---|\n");
    for one in measured {
        let (unit, (min, max)) = (one.budget.unit, one.range());
        let verdict = if one.is_over() { "OVER" } else { "ok" };
        // The range shows how far the median can be trusted
        let (median, runs, hard) = (one.median(), one.values.len(), one.budget.hard);
        writeln!(
            text,
            "| {} | {median:.3} {unit} | {min:.3} | {max:.3} | {runs} | {hard} {unit} | {verdict} |",
            one.budget.name
        )
        .ok();
    }
    text
}
