//! The time of each engine phase beside that of v1.0 on the same machine (`$SRC` `bench-engine.mjs`).

use serde_json::Value;

/// The documents, written by the generators of v1.0.
pub const DOCUMENTS: &str = "fixtures/perf/engine";
/// What v1.0 needed for them on this kind of system.
pub const BASELINE: &str = if cfg!(windows) { "fixtures/perf/win-ref.json" } else { "fixtures/perf/mac-primary.json" };
/// The group of `BASELINE` with the engine phases.
const GROUP: &str = "engine (median of 5)";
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

/// The lines of `vd-dev bench`, each beside the same phase in `baseline`.
///
/// # Errors
///
/// A line that is not a name and a number, or no line at all.
pub fn compare(printed: &str, baseline: &Value) -> Result<Vec<Phase>, String> {
    let phase = |line: &str| {
        let (name, time) = line.split_once('\t').ok_or_else(|| format!("not a phase: {line}"))?;
        let ours = time.trim().parse().map_err(|_| format!("not a time: {line}"))?;
        // Written in milliseconds there as well
        let theirs = baseline[GROUP][name]["value"].as_f64();
        Ok(Phase { name: name.to_owned(), ours, theirs })
    };
    let phases = printed.lines().filter(|line| !line.is_empty()).map(phase).collect::<Result<Vec<_>, String>>()?;
    // Nothing measured is not a good result
    if phases.is_empty() { Err("no phase was measured".to_owned()) } else { Ok(phases) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    fn baseline() -> Value {
        json!({ GROUP: { "a: open": { "value": 3.9, "unit": "ms" }, "a: sizes": { "value": 0.0, "unit": "ms" } } })
    }

    #[test]
    fn a_phase_is_slower_only_beside_a_time_that_can_be_measured() {
        let phases = compare("a: open\t3.900\na: sizes\t0.040\na: new\t99.0\n", &baseline()).unwrap();
        // As quick, quicker than a clock can tell, and not known to v1.0
        assert_eq!(phases.iter().map(Phase::is_slower).collect::<Vec<_>>(), [false, false, false]);
        let phases = compare("a: open\t3.901\na: sizes\t0.060", &baseline()).unwrap();
        assert!(phases.iter().all(Phase::is_slower));
        assert!(phases[0].line().contains("SLOWER"), "{}", phases[0].line());
    }

    #[test]
    fn a_run_without_a_result_is_an_error() {
        // A crash of the tool must not look like a quick engine
        assert!(compare("", &baseline()).is_err());
        assert!(compare("a: open", &baseline()).is_err());
        assert!(compare("a: open\tquick", &baseline()).is_err());
    }
}
