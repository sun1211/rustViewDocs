//! Runs suites: a group of tests that share one app with fresh settings, as in v1.0.
// Ported: $SRC apps/desktop/e2e/run.mjs, the `suite`, `test` and `report` of lib/harness.mjs

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};

use crate::{App, Fixtures, Launch, Result, check, texts_of};

/// What a test is about, for `E2E-REPORT.md`. The name carries the id `[F-DESK-nn]`.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub name: &'static str,
    pub input: &'static str,
    pub flow: &'static str,
    /// What breaking it would mean.
    pub purpose: &'static str,
    pub expected: &'static str,
}

/// A group of tests on one app.
pub struct Suite {
    /// The spec it belongs to: `01-shell`.
    pub spec: &'static str,
    pub name: &'static str,
    pub launch: fn(&Fixtures) -> Result<Launch>,
    pub body: fn(&mut Session<'_>) -> Result,
}

/// The arguments of a run.
struct Options {
    /// A suite runs when its spec has one of these in it; all run without any.
    specs: Vec<String>,
    /// A test runs when its name has one of these in it; all run without any.
    grep: Vec<String>,
    repeat: usize,
    /// The usual scale without any.
    scales: Vec<f64>,
    /// Where results and pictures of failures go.
    out: PathBuf,
}

/// Runs what the arguments choose.
pub struct Runner {
    program: PathBuf,
    options: Options,
    results: Vec<Value>,
    /// Whether `--grep` has named a test that ran.
    has_match: bool,
}

/// One suite while it runs.
pub struct Session<'a> {
    pub app: App,
    pub fixtures: &'a Fixtures,
    runner: &'a mut Runner,
    spec: &'static str,
}

impl Runner {
    /// `args` are `--spec`, `--grep`, `--repeat`, `--scale` and `--out`, each followed by its value. `--spec` and
    /// `--scale` may come more than once.
    pub fn new(program: &Path, args: &[String]) -> Result<Self> {
        // One round of everything at the usual scale
        let mut options =
            Options { specs: Vec::new(), grep: Vec::new(), repeat: 1, scales: Vec::new(), out: std::env::temp_dir() };
        for pair in args.chunks(2) {
            let [name, value] = pair else { return Err(format!("{} needs a value", pair.join(" "))) };
            match name.as_str() {
                "--spec" => options.specs.push(value.clone()),
                "--grep" => options.grep = texts_of(value),
                "--repeat" => options.repeat = value.parse().map_err(|_| format!("--repeat {value}"))?,
                "--scale" => options.scales.push(value.parse().map_err(|_| format!("--scale {value}"))?),
                "--out" => options.out = PathBuf::from(value),
                _ => return Err(format!("unknown argument {name}")),
            }
        }
        // The folder may be new
        std::fs::create_dir_all(&options.out).map_err(|error| error.to_string())?;
        Ok(Self { program: program.to_path_buf(), options, results: Vec::new(), has_match: false })
    }

    /// Runs the chosen suites, writes `results.json`, and answers whether every test passed.
    pub fn run(mut self, suites: &[Suite]) -> Result<bool> {
        let work = std::env::temp_dir().join(format!("viewdocs-e2e-{}", std::process::id()));
        let fixtures = Fixtures::prepare(&work.join("documents"))?;
        // By a part of the name, as in v1.0
        let specs = &self.options.specs;
        for spec in specs {
            // A misspelt one must not pass as run
            check(suites.iter().any(|suite| suite.spec.contains(spec)), format!("no spec {spec}"))?;
        }
        let is_chosen = |suite: &&Suite| specs.is_empty() || specs.iter().any(|spec| suite.spec.contains(spec));
        let chosen: Vec<&Suite> = suites.iter().filter(is_chosen).collect();
        // Rounds that passed as a whole
        let mut good = 0;
        for round in 1..=self.options.repeat {
            let before = self.failed();
            for suite in &chosen {
                self.run_scales(suite, &work.join(format!("round-{round}")), &fixtures);
            }
            good += usize::from(self.failed() == before);
        }
        // What the tests left is of no use any more
        std::fs::remove_dir_all(&work).ok();
        let results = serde_json::to_string_pretty(&self.results).map_err(|error| error.to_string())?;
        std::fs::write(self.options.out.join("results.json"), results).map_err(|error| error.to_string())?;
        self.summarize(good)
    }

    fn failed(&self) -> usize {
        self.results.iter().filter(|result| !result["error"].is_null()).count()
    }

    fn summarize(&self, good: usize) -> Result<bool> {
        // A run without tests proves nothing
        let (all, failed) = (self.results.len(), self.failed());
        check(all > 0 && self.has_match, "no test has this name")?;
        println!("\n{}/{all} passed", all - failed);
        for result in self.results.iter().filter(|result| !result["error"].is_null()) {
            println!("  - {}", result["name"].as_str().unwrap_or_default());
        }
        // The number a flaky test is found by
        println!("{good}/{} rounds without a failure", self.options.repeat);
        Ok(failed == 0)
    }

    /// A suite about one scale runs at that one, unless the run is about others; the rest runs at each scale of the run.
    fn run_scales(&mut self, suite: &Suite, work: &Path, fixtures: &Fixtures) {
        let own = (suite.launch)(fixtures).ok().and_then(|launch| launch.scale);
        let asked = &self.options.scales;
        // No scale asked for is a plain screen
        let scales = match own {
            Some(own) if asked.is_empty() || asked.contains(&own) => vec![own],
            Some(_) => Vec::new(),
            None if asked.is_empty() => vec![1.0],
            None => asked.clone(),
        };
        // Each with a folder of its own
        for scale in scales {
            self.run_suite(suite, &work.join(format!("scale-{scale}")), fixtures, scale);
        }
    }

    /// One app for the whole suite. It is closed at the end whatever happened, and must not have logged an error.
    fn run_suite(&mut self, suite: &Suite, work: &Path, fixtures: &Fixtures, scale: f64) {
        println!("\n{}", suite.name);
        let work = work.join(suite.name.replace([' ', ':', '/'], "-"));
        let app = App::new(&self.program, &work, scale);
        let mut session = Session { app, fixtures, runner: self, spec: suite.spec };
        let run = (suite.launch)(fixtures).and_then(|launch| session.app.launch(&launch));
        let run = run.and_then(|()| (suite.body)(&mut session));
        // The app may have been closed by the last test
        let problems = if session.app.is_running() { session.app.problems() } else { Ok(Vec::new()) };
        let end = problems.and_then(|problems| check(problems.is_empty(), problems.join("\n")));
        let closed = session.app.quit();
        // Everything outside a test counts as the check of v1.0 at the end of a suite
        let outcome = run.and(end).and(closed).and_then(|()| check_private(&work));
        let name = format!("{}: no errors in the log and no panic", suite.name);
        self.record(json!({ "spec": suite.spec, "name": name, "suiteCheck": true }), Instant::now(), outcome);
    }

    fn record(&mut self, mut result: Value, start: Instant, outcome: Result) {
        let name = result["name"].as_str().unwrap_or_default().to_owned();
        let ms = start.elapsed().as_millis();
        // Said at once, for whoever watches
        match &outcome {
            Ok(()) => println!("  ok   {name} ({ms} ms)"),
            Err(error) => println!("  FAIL {name}\n       {}", error.replace('\n', "\n       ")),
        }
        // For the report
        result["error"] = outcome.err().map_or(Value::Null, Value::from);
        self.results.push(result);
    }
}

/// Words that are in the documents or typed by a test: a password and what is searched for.
const PRIVATE: [&str; 3] = ["ViewDocs1", "lorem", "Lorem"];

/// No log that the apps of this suite wrote says anything about a person (convention §13): no name of a file, no folder,
/// no word of a document and no password.
fn check_private(work: &Path) -> Result {
    let folder = work.parent().unwrap_or(work).to_string_lossy().into_owned();
    let is_private =
        |line: &str| line.contains(&folder) || Fixtures::names().chain(PRIVATE).any(|word| line.contains(word));
    // Also of the runs before a restart
    for file in logs(work) {
        let text = std::fs::read(&file).map_err(|error| error.to_string())?;
        // Lossy: a broken letter must not hide the line
        if let Some(line) = String::from_utf8_lossy(&text).lines().find(|line| is_private(line)) {
            return Err(format!("private in the log: {line}"));
        }
    }
    Ok(())
}

/// Every log file below a folder: each start of the app has a data folder of its own.
fn logs(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    // A folder that is not there has none
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        // The older parts of a log have a number behind the ending
        if path.is_dir() {
            found.extend(logs(&path));
        } else if entry.file_name().to_string_lossy().starts_with("viewdocs.log") {
            found.push(path);
        }
    }
    found
}

impl Session<'_> {
    /// Runs one test. A failure is recorded and the next test runs.
    pub fn test(&mut self, case: Case, body: impl FnOnce(&mut App, &Fixtures) -> Result) {
        // Left out tests are not in the results at all
        if self.is_chosen(&case) {
            self.run(case, body);
        }
    }

    fn is_chosen(&mut self, case: &Case) -> bool {
        let (name, grep) = (case.name.to_lowercase(), &self.runner.options.grep);
        let is_chosen = grep.is_empty() || grep.iter().any(|text| name.contains(text));
        // A pattern that names nothing must not pass
        self.runner.has_match |= is_chosen;
        is_chosen
    }

    /// A test that the following ones build on (it opens their document), so `--grep` never leaves it out.
    pub fn setup(&mut self, case: Case, body: impl FnOnce(&mut App, &Fixtures) -> Result) {
        self.is_chosen(&case);
        self.run(case, body);
    }

    fn run(&mut self, case: Case, body: impl FnOnce(&mut App, &Fixtures) -> Result) {
        let start = Instant::now();
        let outcome = body(&mut self.app, self.fixtures);
        if outcome.is_err() {
            // What a person would have seen
            let picture = format!("FAIL-{}.png", self.runner.results.len());
            self.app.shot(&self.runner.options.out.join(picture)).ok();
        }
        // The texts go into the report
        let result = json!({
            "spec": self.spec,
            "name": case.name,
            "input": case.input,
            "flow": case.flow,
            "purpose": case.purpose,
            "expected": case.expected,
        });
        self.runner.record(result, start, outcome);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_log_with_something_private_fails_the_suite() {
        let work = std::env::temp_dir().join(format!("viewdocs-private-{}", std::process::id())).join("suite");
        let data = work.join("data-1");
        std::fs::create_dir_all(&data).unwrap();
        let says = |line: &str| {
            std::fs::write(data.join("viewdocs.log.1"), line).unwrap();
            check_private(&work)
        };
        // As the app writes it
        assert_eq!(says("document opened: Word <file>.docx 4818 bytes"), Ok(()));
        // A name, a folder, a password and a word of the text
        for line in ["open failed: Notes.txt", &format!("no {}", data.display()), "key ViewDocs1", "found lorem"] {
            assert!(says(line).is_err(), "{line}");
        }
        std::fs::remove_dir_all(work.parent().unwrap()).unwrap();
    }
}
