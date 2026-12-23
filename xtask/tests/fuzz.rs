//! `cargo xtask fuzz`: what the arguments mean, and when a run counts as clean.

use std::path::PathBuf;

use xtask::fuzz::{Options, Run};

fn parse(args: &[&str]) -> Result<Options, String> {
    Options::parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
}

fn run(clean: bool, output: &str) -> Run {
    Run::read("docx", clean, output, PathBuf::from("log.txt"))
}

const END: &str = "Done 5924 runs in 31 second(s)\n\
    stat::number_of_executed_units: 5924\n\
    stat::average_exec_per_sec:     191\n\
    stat::slowest_unit_time_sec:    3\n\
    stat::peak_rss_mb:              124\n";

#[test]
fn time_jobs_and_targets_are_read_in_any_order() {
    let options = parse(&["docx", "--time", "1800", "pdf_syntax", "--jobs", "8"]).unwrap();
    assert_eq!((options.time, options.jobs), (1800, 8));
    assert_eq!(options.targets, ["docx", "pdf_syntax"]);
    // Without targets it means all of them
    assert!(parse(&["--time", "5"]).unwrap().targets.is_empty());
}

#[test]
fn a_number_that_is_missing_or_zero_is_refused() {
    // Nothing after it, zero, a word, a negative
    for args in [&["--time"][..], &["--time", "0"], &["--jobs", "many"], &["--jobs", "-1"]] {
        assert_eq!(parse(args).unwrap_err(), format!("{} needs a number above 0", args[0]));
    }
    assert_eq!(parse(&["--tme", "5"]).unwrap_err(), "unknown option --tme");
}

#[test]
fn a_clean_run_tells_what_was_tried() {
    let run = run(true, END);
    assert_eq!(run.to_string(), "fuzz: docx: 5924 inputs, slowest 3 s, 124 MB");
    assert_eq!(run.finding(), None);
}

#[test]
fn a_run_that_stopped_or_tried_nothing_is_a_finding() {
    // Numbers do not make up for a stop
    assert_eq!(run(false, END).finding().unwrap(), "docx: stopped with a finding, see log.txt");
    assert_eq!(run(true, "").finding().unwrap(), "docx: tried no input, see log.txt");
}
