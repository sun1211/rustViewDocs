//! The time of each engine phase beside that of v1.0 on the same machine (`$SRC` `bench-engine.mjs`).

use std::path::Path;

use serde_json::Value;

/// The documents, written by the generators of v1.0.
pub const DOCUMENTS: &str = "fixtures/perf/engine";
/// What v1.0 needed for them on this kind of system. Linux has no numbers yet (P10-01), and those of another computer
/// would prove nothing.
pub const BASELINE: &str = if cfg!(windows) {
    "fixtures/perf/win-ref.json"
} else if cfg!(target_os = "linux") {
    "fixtures/perf/linux-ref.json"
} else {
    "fixtures/perf/mac-primary.json"
};
/// The group of `BASELINE` with the engine phases.
pub const ENGINE: &str = "engine (median of 5)";
/// The group with the times of the whole app.
pub const APP: &str = "app (median of 5)";
/// Below this a clock says nothing: v1.0 writes such a phase as `0.0`.
const SMALLEST_MS: f64 = 0.05;

/// One phase: our median and that of v1.0, in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    pub name: String,
    pub ours: f64,
    pub theirs: Option<f64>,
}

impl Phase {
    /// Slower than v1.0. A phase it never measured has no limit.
    #[must_use]
    pub fn is_slower(&self) -> bool {
        self.theirs.is_some_and(|theirs| self.ours > theirs.max(SMALLEST_MS))
    }

    #[must_use]
    pub fn line(&self) -> String {
        let theirs = self.theirs.map_or_else(|| "–".to_owned(), |theirs| format!("{theirs:.1}"));
        // The word is what the eye looks for in a long list
        let verdict = if self.is_slower() { "  SLOWER" } else { "" };
        format!("{:<32} {:>9.3} ms   v1.0 {theirs:>7} ms{verdict}", self.name, self.ours)
    }
}

/// The numbers of v1.0 for this system; `None` when it was never measured here.
///
/// # Errors
///
/// A file that is there and cannot be read.
pub fn baseline(root: &Path) -> Result<Option<Value>, String> {
    let file = root.join(BASELINE);
    // Not measured is not the same as broken
    if !file.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&file).map_err(|error| format!("{BASELINE}: {error}"))?;
    serde_json::from_str(&text).map(Some).map_err(|error| format!("{BASELINE}: {error}"))
}

/// The lines of `vd-dev bench` or of the end-to-end client, each beside the same phase in that group of `baseline`.
///
/// # Errors
///
/// A line that is not a name and a number, or no line at all.
pub fn compare(printed: &str, baseline: &Value, group: &str) -> Result<Vec<Phase>, String> {
    let phase = |line: &str| {
        let (name, time) = line.split_once('\t').ok_or_else(|| format!("not a phase: {line}"))?;
        let ours = time.trim().parse().map_err(|_| format!("not a time: {line}"))?;
        // Written in milliseconds there as well
        let theirs = baseline[group][name]["value"].as_f64();
        Ok(Phase { name: name.to_owned(), ours, theirs })
    };
    let phases = printed.lines().filter(|line| !line.is_empty()).map(phase).collect::<Result<Vec<_>, String>>()?;
    // Nothing measured is not a good result
    if phases.is_empty() { Err("no phase was measured".to_owned()) } else { Ok(phases) }
}

/// The numbers of several runs, one line for each name with its median, in the order they first came.
///
/// # Errors
///
/// A line that is not a name and a number.
pub fn medians(printed: &str) -> Result<String, String> {
    let mut all: Vec<(&str, Vec<f64>)> = Vec::new();
    for line in printed.lines().filter(|line| !line.is_empty()) {
        let (name, value) = line.split_once('\t').ok_or_else(|| format!("not a number: {line}"))?;
        let value = value.trim().parse().map_err(|_| format!("not a number: {line}"))?;
        // A name of an earlier run gets one more value
        match all.iter_mut().find(|(known, _)| *known == name) {
            Some((_, values)) => values.push(value),
            None => all.push((name, vec![value])),
        }
    }
    let line = |(name, mut values): (&str, Vec<f64>)| {
        values.sort_by(f64::total_cmp);
        // The upper one of the two in the middle, as v1.0 takes it
        format!("{name}\t{}\n", values[values.len() / 2])
    };
    Ok(all.into_iter().map(line).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn baseline() -> Value {
        json!({ ENGINE: { "a: open": { "value": 3.9, "unit": "ms" }, "a: sizes": { "value": 0.0, "unit": "ms" } } })
    }

    #[test]
    fn a_phase_is_slower_only_beside_a_time_that_can_be_measured() {
        let phases = compare("a: open\t3.900\na: sizes\t0.040\na: new\t99.0\n", &baseline(), ENGINE).unwrap();
        // As quick, quicker than a clock can tell, and not known to v1.0
        assert_eq!(phases.iter().map(Phase::is_slower).collect::<Vec<_>>(), [false, false, false]);
        let phases = compare("a: open\t3.901\na: sizes\t0.060", &baseline(), ENGINE).unwrap();
        assert!(phases.iter().all(Phase::is_slower));
        assert!(phases[0].line().contains("SLOWER"), "{}", phases[0].line());
    }

    #[test]
    fn a_run_without_a_result_is_an_error() {
        // A crash of the tool must not look like a quick engine
        assert!(compare("", &baseline(), ENGINE).is_err());
        assert!(compare("a: open", &baseline(), ENGINE).is_err());
        assert!(compare("a: open\tquick", &baseline(), ENGINE).is_err());
    }

    #[test]
    fn several_runs_become_one_median_each() {
        let runs = "a\t3\nb\t10\na\t1\nb\t30\na\t2\n";
        // Three values of one, two of the other
        assert_eq!(medians(runs).unwrap(), "a\t2\nb\t30\n");
        assert!(medians("a 3").is_err());
    }
}
