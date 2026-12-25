//! `cargo xtask e2e`: builds the app with the control channel, runs the suites of `apps/viewdocs/tests/e2e`, and writes
//! `E2E-REPORT.md`: every case of this app with its latest result, and every v1.0 case with the step that owns it.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::trace::SRC;

const SPECS: &str = "apps/desktop/e2e/specs/";
const REPORT: &str = "apps/viewdocs/tests/e2e/E2E-REPORT.md";
const OWNERS: &str = "docs/plan/rust-migration/tools/test-map.json";
/// What stands before a result; every system has a line of its own.
const RESULT: &str = "- **Latest result:** ";
/// A case of this app starts with this in the report.
const CASE: &str = "#### ";

/// One v1.0 case and the step that carries it over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ported {
    pub spec: String,
    /// The test's name; `${dpr}` is written as the ratios it runs at.
    pub name: String,
    pub owner: String,
}

/// The text of `git show` at the pin.
fn at_pin(root: &Path, args: &[&str]) -> Result<String, String> {
    let output =
        Command::new("git").current_dir(root).args(args).output().map_err(|e| format!("cannot run git: {e}"))?;
    // An empty answer would make a report without cases
    if !output.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The names of the tests in a spec: the first string of every `await test(`.
#[must_use]
pub fn names_in(spec: &str) -> Vec<String> {
    // `for (const dpr of [1, 2])` runs the tests inside once per ratio
    let ratios = spec.split_once("for (const dpr of ").and_then(|(_, rest)| rest.split_once(')')).map(|(list, _)| list);
    // A test call starts its line, as `plan.py` reads it too
    let mut names = Vec::new();
    for line in spec.lines() {
        let Some(call) = line.trim_start().strip_prefix("await test(") else { continue };
        let Some(quote) = call.chars().next().filter(|c| matches!(c, '"' | '`')) else { continue };
        let Some(name) = call.split(quote).nth(1) else { continue };
        names.push(name.replace("${dpr}", ratios.unwrap_or("${dpr}")));
    }
    names
}

/// The owner step of case `number`, counted from 1: one step for a whole spec, or steps by ranges.
#[must_use]
pub fn owner(map: &Value, number: usize) -> Option<&str> {
    if let Some(step) = map.as_str() {
        return Some(step);
    }
    // `3` or `1-10`
    let is_in = |range: &str| {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        Some((first.parse::<usize>().ok()?..=last.parse().ok()?).contains(&number))
    };
    // The plan's own check makes sure that ranges do not overlap
    map.as_object()?.iter().find(|(range, _)| is_in(range) == Some(true)).and_then(|(_, step)| step.as_str())
}

/// Every v1.0 case at the pin, spec by spec.
pub fn source_cases(root: &Path) -> Result<Vec<Ported>, String> {
    let owners = std::fs::read_to_string(root.join(OWNERS)).map_err(|e| format!("{OWNERS}: {e}"))?;
    let owners: Value = serde_json::from_str(&owners).map_err(|e| format!("{OWNERS}: {e}"))?;
    let mut cases = Vec::new();
    // The specs in the order of their names
    for path in at_pin(root, &["ls-tree", "--name-only", SRC, SPECS])?.lines() {
        let Some(spec) = path.strip_prefix(SPECS).and_then(|name| name.strip_suffix(".spec.mjs")) else { continue };
        let text = at_pin(root, &["show", &format!("{SRC}:{path}")])?;
        for (index, name) in names_in(&text).into_iter().enumerate() {
            // A case nobody owns would be forgotten
            let owner =
                owner(&owners["e2e"][spec], index + 1).ok_or_else(|| format!("{spec} {}: no owner", index + 1))?;
            cases.push(Ported { spec: spec.to_owned(), name, owner: owner.to_owned() });
        }
    }
    Ok(cases)
}

/// The cases of a report that is there already: heading → the lines below it.
#[must_use]
pub fn entries(report: &str) -> BTreeMap<String, String> {
    // The report is its own memory: a run renews only its own cases
    let mut entries = BTreeMap::new();
    for part in report.split(&format!("\n{CASE}")).skip(1) {
        let (name, text) = part.split_once('\n').unwrap_or((part, ""));
        // Up to the next heading
        let text = text.split("\n#").next().unwrap_or(text);
        entries.insert(name.trim().to_owned(), text.trim().to_owned());
    }
    entries
}

/// The system and the result in a line; the system stands in the brackets at the end, and an error may have brackets too.
fn result_of(line: &str) -> Option<(&str, &str)> {
    let result = line.strip_prefix(RESULT)?.trim_end_matches('.');
    Some((result.strip_suffix(')')?.rsplit_once('(')?.1, result))
}

/// The results in an entry: system → `pass, 2026-12-24 (linux)`.
fn results_of(entry: &str) -> BTreeMap<&str, &str> {
    entry.lines().filter_map(result_of).collect()
}

/// The entry of one case after a run on `machine`, in the form of v1.0. What `old` says about other systems stays.
fn entry(case: &Value, old: &str, date: &str, machine: &str) -> String {
    let text = |name: &str| case[name].as_str().unwrap_or_default().to_owned();
    // One line, or the list would break
    let result =
        case["error"].as_str().map_or("pass".to_owned(), |error| format!("FAIL: {}", error.replace('\n', " ")));
    let result = format!("{result}, {date} ({machine})");
    // Only this system has a new one
    let mut results = results_of(old);
    results.insert(machine, &result);
    let results: Vec<String> = results.values().map(|result| format!("{RESULT}{result}.")).collect();
    // The order of v1.0
    [
        format!("- **Spec:** `{}`", text("spec")),
        format!("- **Input:** {}", text("input")),
        format!("- **Flow:** {}", text("flow")),
        format!("- **Purpose:** {}", text("purpose")),
        format!("- **Expected output:** {}", text("expected")),
        results.join("\n"),
    ]
    .join("\n")
}

/// The spec an entry says it belongs to.
fn spec_of(entry: &str) -> &str {
    entry.split('`').nth(1).unwrap_or_default()
}

/// The names a v1.0 case can have here: one per ratio when it runs at several.
fn runs_of(name: &str) -> Vec<String> {
    let list = name.split_once('[').and_then(|(before, _)| {
        // The id `[F-DESK-1]` is in brackets too; ratios are numbers
        let start = name
            .char_indices()
            .find(|(at, c)| *c == '[' && name[at + 1..].starts_with(|c: char| c.is_ascii_digit()))?;
        let end = name[start.0..].find(']')? + start.0;
        let _ = before;
        Some((start.0, end))
    });
    // Most run once
    let Some((start, end)) = list else { return vec![name.to_owned()] };
    name[start + 1..end]
        .split(',')
        .map(|ratio| format!("{}{}{}", &name[..start], ratio.trim(), &name[end + 1..]))
        .collect()
}

/// The v1.0 cases whose name says something that is different here, each with its name in this app. The records of P7-01,
/// P7-02 and P7-04 give the reasons.
const RENAMED: [(&str, &str); 3] = [
    (
        "[F-DESK-01] the home screen has the drop zone, the three formats, an Open button and nothing else",
        "[F-DESK-01] the home screen has the drop zone, the formats, an Open button and nothing else",
    ),
    (
        "[F-DESK-101] both themes set every colour token of the design system as a CSS variable, and the spacing, radius and size tokens too",
        "[F-DESK-101] both themes set every colour token of the design system, and the app shows the theme that was chosen",
    ),
    (
        "[F-DESK-194] when the engine process dies the window reloads and says the viewer restarted, and documents open again",
        "[F-DESK-194] when the engine process dies the window goes home and says the viewer restarted, and documents open again",
    ),
];

/// How a v1.0 case stands on `machine`.
fn state(case: &Ported, entries: &BTreeMap<String, String>, machine: &str) -> String {
    let name = RENAMED.iter().find(|(old, _)| *old == case.name).map_or(&*case.name, |(_, new)| new);
    // Every run has to be there
    let runs = runs_of(name);
    let found: Vec<&String> = runs.iter().filter_map(|name| entries.get(name)).collect();
    if found.len() < runs.len() {
        return format!("not ported ({})", case.owner);
    }
    // Written, but perhaps never run on this system, or not at every scale
    let Some(results) = found.iter().map(|entry| results_of(entry).get(machine).copied()).collect::<Option<Vec<_>>>()
    else {
        return "not run".to_owned();
    };
    // One failure is the state of the case
    let worst = results.into_iter().max_by_key(|result| result.starts_with("FAIL")).unwrap_or_default();
    if worst.starts_with("FAIL") { "FAIL".to_owned() } else { worst.to_owned() }
}

/// The whole report: the entries that were there, renewed by this run.
#[must_use]
pub fn report(cases: &[Ported], old: &str, results: &[Value], date: &str, machine: &str) -> String {
    let mut entries = entries(old);
    // The check at the end of a suite is no case of its own
    for case in results.iter().filter(|case| case["suiteCheck"].is_null()) {
        let name = case["name"].as_str().unwrap_or_default();
        let old = entries.get(name).cloned().unwrap_or_default();
        entries.insert(name.to_owned(), entry(case, &old, date, machine));
    }
    // Counted from the entries, so old results count too
    let is_failed = |entry: &&String| results_of(entry).values().any(|result| result.starts_with("FAIL"));
    let failed = entries.values().filter(is_failed).count();
    // The systems that have ever run it; before the first run one column says that nothing is ported
    let mut machines: Vec<&str> = entries.values().flat_map(|entry| results_of(entry).into_keys()).collect();
    machines.sort_unstable();
    machines.dedup();
    let columns = if machines.is_empty() { vec!["State"] } else { machines.clone() };
    let states: Vec<Vec<String>> =
        cases.iter().map(|case| columns.iter().map(|machine| state(case, &entries, machine)).collect()).collect();
    let open = states.iter().filter(|states| states.iter().any(|state| state.starts_with("not ported"))).count();
    // The head
    let mut lines = vec![
        "# ViewDocs E2E Test Report (Rust app)".to_owned(),
        String::new(),
        "Written by `cargo xtask e2e`; do not edit by hand. The tests start the real app with its engine process and drive".to_owned(),
        "its window through the control channel (ARCHITECTURE §17.4). Every suite also checks that the log has no error.".to_owned(),
        String::new(),
        "## Summary".to_owned(),
        String::new(),
        format!("- Cases in this app: {} ({} pass, {failed} fail)", entries.len(), entries.len() - failed),
        format!("- v1.0 cases: {} ({} ported, {open} not ported)", cases.len(), cases.len() - open),
    ];
    // Then each system by itself: a pass on one says nothing about another
    for machine in &machines {
        let results: Vec<&str> = entries.values().filter_map(|entry| results_of(entry).get(machine).copied()).collect();
        let failed = results.iter().filter(|result| result.starts_with("FAIL")).count();
        lines.push(format!("- On {machine}: {} run, {} pass, {failed} fail", results.len(), results.len() - failed));
    }
    lines.extend([String::new(), "## Test cases".to_owned()]);
    // By spec, then by name
    let mut by_spec: BTreeMap<&str, Vec<(&String, &String)>> = BTreeMap::new();
    for (name, entry) in &entries {
        by_spec.entry(spec_of(entry)).or_default().push((name, entry));
    }
    for (spec, entries) in by_spec {
        lines.push(format!("\n### `{spec}`"));
        for (name, entry) in entries {
            lines.push(format!("\n{CASE}{name}\n\n{entry}"));
        }
    }
    // One row per v1.0 case, so that none is forgotten
    let rule = "|---".repeat(columns.len());
    lines.push(format!("\n## The cases of v1.0\n\n| # | Spec | Case | {} |\n|---|---|---{rule}|", columns.join(" | ")));
    for (index, (case, states)) in cases.iter().zip(states).enumerate() {
        let (name, states) = (case.name.replace('|', "\\|"), states.join(" | "));
        lines.push(format!("| {} | {} | {name} | {states} |", index + 1, case.spec));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Writes the report after a run that left `results.json`.
pub fn write(root: &Path, results: &Path, date: &str) -> Result<String, String> {
    let results = std::fs::read_to_string(results).map_err(|e| format!("{}: {e}", results.display()))?;
    let results: Vec<Value> = serde_json::from_str(&results).map_err(|e| e.to_string())?;
    let path = root.join(REPORT);
    // The first run has none
    let old = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    let cases = source_cases(root)?;
    // What was not run stays as it was
    let text = report(&cases, &old, &results, date, std::env::consts::OS);
    std::fs::write(&path, text).map_err(|e| format!("{REPORT}: {e}"))?;
    Ok(format!("e2e: {} v1.0 cases in {REPORT}", cases.len()))
}

/// The date in the time of the world, as `2026-12-24`.
#[must_use]
pub fn today() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    date_of(since.as_secs() / 86_400)
}

/// The date of a day counted from 1970-01-01.
#[must_use]
pub fn date_of(mut day: u64) -> String {
    let is_leap = |year: u64| (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    // Counted, because std knows no calendar
    let mut year = 1970;
    // Whole years, then whole months
    while day >= 365 + u64::from(is_leap(year)) {
        day -= 365 + u64::from(is_leap(year));
        year += 1;
    }
    let mut month = 1;
    for days in [31, 28 + u64::from(is_leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if day < days {
            break;
        }
        day -= days;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", day + 1)
}
