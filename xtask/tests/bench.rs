//! The options and the report of `cargo xtask bench`.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use xtask::bench::{Options, over, report};
use xtask::perf::Phase;
use xtask::resource::{Measured, R0, SCENARIOS, SIZE};

fn parse(line: &str) -> Result<Options, String> {
    Options::parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
}

#[test]
fn bench_measures_everything_unless_it_should_be_quick() {
    let all = parse("").unwrap();
    assert_eq!((all.engine_runs, all.resources.scenarios.len()), (5, SCENARIOS.len()));
    assert!(all.resources.may_repeat && !all.resources.strict);
    // One short run of each, and never the long one
    let quick = parse("--quick --strict").unwrap();
    assert_eq!((quick.resources.runs, quick.resources.idle), (1, Duration::from_secs(10)));
    assert!(!quick.resources.scenarios.contains(&"closed".to_owned()));
    assert!(!quick.resources.may_repeat && quick.resources.strict);
    // A slip is told, not ignored
    assert!(parse("--quik").is_err());
}

#[test]
fn bench_reports_each_number_beside_its_limit() {
    let phase = |name: &str, ours, theirs| Phase { name: name.to_owned(), ours, theirs };
    let phases = [phase("a: open", 2.0, Some(4.0)), phase("a: render", 9.0, Some(4.0)), phase("a: new", 1.0, None)];
    let measured =
        [Measured { budget: R0, values: vec![140.0, 150.0, 160.0] }, Measured { budget: SIZE, values: vec![35.0] }];
    let text = report("a machine", &phases, &measured);
    // Quicker, slower, and without a number to compare with
    assert!(text.contains("| a: open | 2.000 | 4.0 |  |"), "{text}");
    assert!(text.contains("| a: render | 9.000 | 4.0 | SLOWER |"), "{text}");
    assert!(text.contains("| a: new | 1.000 | – |  |"), "{text}");
    // The median, the range and the budget
    assert!(text.contains("| 150.000 MB | 140.000 | 160.000 | 3 | 131 MB | OVER |"), "{text}");
    assert!(text.contains("| size on disk | 35.000 MB | 35.000 | 35.000 | 1 | 262.9 MB | ok |"), "{text}");
    // What `--strict` fails on
    assert_eq!(over(&phases, &measured), ["a: render", "R0 home, idle: memory"]);
}

#[test]
fn a_system_that_v1_was_never_measured_on_has_no_baseline_and_a_broken_one_is_an_error() {
    let root = std::env::temp_dir().join(format!("vd-baseline-{}", std::process::id()));
    let file = root.join(xtask::perf::BASELINE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // Not measured
    assert_eq!(xtask::perf::baseline(&root), Ok(None));
    // Measured
    std::fs::write(&file, r#"{"a": 1}"#).unwrap();
    assert_eq!(xtask::perf::baseline(&root).unwrap().unwrap()["a"], 1);
    // Broken: it must not count as "not measured"
    std::fs::write(&file, "{").unwrap();
    assert!(xtask::perf::baseline(&root).is_err());
    std::fs::remove_dir_all(root).ok();
}
