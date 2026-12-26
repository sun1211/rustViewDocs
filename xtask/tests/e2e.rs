//! The report of `cargo xtask e2e`: the v1.0 cases with their owners, and what is kept from run to run.

use std::path::Path;

use serde_json::{Value, json};
use xtask::e2e::{Ported, date_of, entries, names_in, owner, report, source_cases};

fn case(name: &str, owner: &str) -> Ported {
    Ported { spec: "01-shell".to_owned(), name: name.to_owned(), owner: owner.to_owned() }
}

fn result(name: &str, error: Option<&str>) -> Value {
    json!({ "spec": "01-shell", "name": name, "error": error, "input": "in", "flow": "do", "purpose": "why", "expected": "out" })
}

#[test]
fn every_case_of_v1_has_an_owner_and_there_are_185() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let cases = source_cases(root).unwrap();
    assert_eq!(cases.len(), 185);
    // The first and the last spec, as `plan.py cases` lists them
    assert_eq!((cases[0].spec.as_str(), cases[0].owner.as_str()), ("01-shell", "P7-01"));
    assert_eq!(cases[184].spec, "17-fractional-scale");
    assert!(cases.iter().all(|case| case.owner.starts_with('P')), "{cases:?}");
}

#[test]
fn names_come_from_the_test_calls_and_say_the_scales() {
    let spec = "for (const dpr of [1, 2]) {\n  await test(`[F-1] sharp at ${dpr}x`, async () => {\n}\nawait test(\"b, c\", x);\nawait tests(\"no\");\n";
    assert_eq!(names_in(spec), ["[F-1] sharp at [1, 2]x", "b, c"]);
}

#[test]
fn an_owner_is_one_step_or_a_range() {
    assert_eq!(owner(&json!("P6-05"), 7), Some("P6-05"));
    // The fourth case belongs to nobody
    let ranges = json!({ "1-2": "P1", "3": "P2" });
    let owners: Vec<_> = (1..=4).map(|number| owner(&ranges, number)).collect();
    assert_eq!(owners, [Some("P1"), Some("P1"), Some("P2"), None]);
}

#[test]
fn the_report_lists_every_v1_case_and_keeps_the_results_of_other_runs() {
    let cases = [case("[F-DESK-1] opens", "P7-01"), case("[F-DESK-2] sharp at [1, 2]x", "P7-06")];
    // Nothing is ported at first
    let first = report(&cases, "", &[result("harness", None)], "2026-12-24", "windows");
    assert!(first.contains("| 1 | 01-shell | [F-DESK-1] opens | not ported (P7-01) |"), "{first}");
    assert!(first.contains("| 2 | 01-shell | [F-DESK-2] sharp at [1, 2]x | not ported (P7-06) |"), "{first}");
    // A later run of other tests leaves the first result as it is
    let second = report(&cases, &first, &[result("[F-DESK-1] opens", None)], "2026-12-25", "windows");
    assert!(second.contains("| [F-DESK-1] opens | pass, 2026-12-25 (windows) |"), "{second}");
    let kept = entries(&second);
    assert_eq!(kept.len(), 2);
    assert!(kept["harness"].ends_with("- **Latest result:** pass, 2026-12-24 (windows)."), "{}", kept["harness"]);
    // Written twice, it is the same
    assert_eq!(report(&cases, &second, &[], "", ""), second);
}

#[test]
fn every_system_keeps_its_own_result() {
    let cases = [case("[F-DESK-1] opens", "P7-01"), case("[F-DESK-3] closes", "P7-01"), case("[F-DESK-4] no", "P7-02")];
    let both = [result("[F-DESK-1] opens", None), result("[F-DESK-3] closes", None)];
    let first = report(&cases, "", &both, "2026-12-24", "windows");
    // A run on another system, of one test, which fails there
    let second = report(&cases, &first, &[result("[F-DESK-1] opens", Some("dark (blue)"))], "2026-12-25", "linux");
    let results = "- **Latest result:** FAIL: dark (blue), 2026-12-25 (linux).\n\
                   - **Latest result:** pass, 2026-12-24 (windows).";
    assert!(entries(&second)["[F-DESK-1] opens"].ends_with(results), "{second}");
    // A column for each of them, and nothing taken for proven that did not run there
    assert!(second.contains("| # | Spec | Case | linux | windows |\n|---|---|---|---|---|"), "{second}");
    assert!(second.contains("| [F-DESK-1] opens | FAIL | pass, 2026-12-24 (windows) |"), "{second}");
    assert!(second.contains("| [F-DESK-3] closes | not run | pass, 2026-12-24 (windows) |"), "{second}");
    assert!(second.contains("| [F-DESK-4] no | not ported (P7-02) | not ported (P7-02) |"), "{second}");
    assert!(second.contains("- On linux: 1 run, 0 pass, 1 fail\n- On windows: 2 run, 2 pass, 0 fail\n"), "{second}");
    // The next run there renews only its own line
    let third = report(&cases, &second, &[result("[F-DESK-1] opens", None)], "2026-12-26", "linux");
    assert!(third.contains("| pass, 2026-12-26 (linux) | pass, 2026-12-24 (windows) |"), "{third}");
    assert_eq!(report(&cases, &third, &[], "", ""), third);
}

#[test]
fn a_case_at_two_scales_is_ported_when_both_ran_and_failed_when_one_failed() {
    let cases = [case("[F-DESK-2] sharp at [1, 2]x", "P7-06")];
    // The row of the case after a run
    let row = |results: &[Value]| {
        let text = report(&cases, "", results, "2026-12-24", "windows");
        text.lines().find(|line| line.starts_with("| 1 |")).unwrap().to_owned()
    };
    let (one, two) = ("[F-DESK-2] sharp at 1x", "[F-DESK-2] sharp at 2x");
    // One scale is not enough
    assert!(row(&[result(one, None)]).contains("not ported (P7-06)"));
    assert!(row(&[result(one, None), result(two, None)]).contains("pass, 2026-12-24"));
    assert!(row(&[result(one, Some("blurred")), result(two, None)]).ends_with("| FAIL |"));
}

#[test]
fn the_check_at_the_end_of_a_suite_is_no_case() {
    let check = json!({ "spec": "01-shell", "name": "end", "error": null, "suiteCheck": true });
    assert!(entries(&report(&[], "", &[check], "2026-12-24", "windows")).is_empty());
}

#[test]
fn a_day_has_its_date() {
    // Leap years, the end of a month and of a year
    assert_eq!(date_of(0), "1970-01-01");
    assert_eq!(date_of(19_782), "2024-02-29");
    assert_eq!(date_of(20_088), "2024-12-31");
    assert_eq!(date_of(20_811), "2026-12-24");
}

#[test]
fn only_the_pictures_of_v1_are_no_window_test() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let old = std::fs::read_to_string(root.join("apps/viewdocs/tests/e2e/E2E-REPORT.md")).unwrap();
    // The report as it is, written again: a case under a new name counts as the one of v1.0
    let written = report(&source_cases(root).unwrap(), &old, &[], "2026-12-25", "windows");
    let open: Vec<&str> = written.lines().filter(|line| line.contains("| not ported (")).collect();
    // `cargo xtask visual` compares those
    assert_eq!(open.len(), 12, "{open:#?}");
    assert!(open.iter().all(|line| line.contains("| 08-visual |")), "{open:#?}");
}
