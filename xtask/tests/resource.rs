//! `cargo xtask resource`: what the systems say, and what is over a budget.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use xtask::resource::{
    Budget, Measured, Options, Process, R0, R4, SCENARIOS, bytes, closed, family, over, parse_footprint, parse_ps,
    parse_pss, parse_windows, usage,
};

/// Recorded on Windows 11: the app, its engine, another program with the same name, and a line that is none.
const WINDOWS: &str = "24676 2888 156672000 5468750 31 690\r\n30344 24676 24440832 156250 8 120\r\n1200 4 1048576 0 1 2\r\n\r\nGet-Cim : x\r\n";

fn measured(hard: f64, values: &[f64]) -> Measured {
    Measured { budget: Budget { hard, ..R0 }, values: values.to_vec() }
}

#[test]
fn resource_windows_lists_private_memory_and_cpu_time() {
    let all = parse_windows(WINDOWS);
    assert_eq!(all.len(), 3);
    // Megabytes, a time in steps of 100 ns, and two counts
    let app = Process {
        pid: 24676,
        parent: 2888,
        memory: Some(156_672_000),
        cpu_seconds: 0.546_875,
        threads: 31,
        handles: 690,
    };
    assert_eq!(all[0], app);
    // The engine belongs to the app, the third program does not
    let pids: Vec<u32> = family(&all, 24676).iter().map(|process| process.pid).collect();
    assert_eq!(pids, [24676, 30344]);
}

#[test]
fn resource_ps_times_have_minutes_hours_or_days() {
    // macOS writes hundredths, Linux hours, and both days
    let all = parse_ps("  501     1   0:03.25\n  502   501 01:02:03\n  503   502 2-01:00:00\nPID PPID TIME\n");
    let times: Vec<f64> = all.iter().map(|process| process.cpu_seconds).collect();
    assert_eq!(times, [3.25, 3723.0, 176_400.0]);
    // A child of a child belongs to the app as well
    assert_eq!(family(&all, 501).len(), 3);
    assert_eq!(family(&all, 503).len(), 1);
}

#[test]
fn resource_memory_of_one_process_has_a_unit() {
    let line = "viewdocs [501]: 64-bit    Footprint: 163 MB (16384 bytes per page)\n";
    assert_eq!(parse_footprint(line), Some(163 * 1024 * 1024));
    assert_eq!(parse_footprint("x Footprint: 512 KB (y)"), Some(512 * 1024));
    assert_eq!(parse_footprint("x Footprint: 2 GB (y)"), Some(2 << 30));
    // A size that cannot be read is no size
    assert_eq!((parse_footprint("no such process"), parse_footprint("Footprint: 5 XB")), (None, None));
    assert_eq!(parse_pss("Rss:  900 kB\nPss:             700 kB\nPss_Dirty: 1 kB\n"), Some(700 * 1024));
}

#[test]
fn resource_a_process_that_is_not_there_is_an_error() {
    // Else a crashed app would use no memory and pass
    assert!(usage(u32::MAX).unwrap_err().contains("not there"));
}

#[test]
fn resource_a_median_over_its_limit_is_named() {
    let good = measured(100.0, &[300.0, 90.0, 80.0]);
    let bad = Measured { budget: R4, values: vec![61.0, 60.5, 0.0] };
    // One bad run does not count, a bad median does
    assert_eq!((good.median(), good.is_over()), (90.0, false));
    assert_eq!(over(&[good.clone(), bad.clone()]), ["R4 all closed, minus R0: memory"]);
    assert_eq!(good.line(), "R0 home, idle: memory: 90.000 MB (min 80.000, max 300.000, 3 runs); hard 100 MB: ok");
    assert!(bad.line().ends_with("OVER"));
    // Nothing measured is nothing proven, and the limit itself is still allowed
    assert!(measured(1.0, &[]).is_over() && !measured(1.0, &[1.0]).is_over());
}

#[test]
fn resource_a_median_near_its_limit_needs_more_runs() {
    // Within a tenth, on both sides
    let near = |value: f64| measured(100.0, &[value]).is_near();
    assert_eq!([89.0, 91.0, 109.0, 111.0].map(near), [false, true, true, false]);
}

#[test]
fn resource_takes_names_and_flags() {
    let parse = |line: &str| Options::parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
    // Everything by default; only macOS judges
    let all = parse("").unwrap();
    assert_eq!((all.scenarios.as_slice(), all.runs), (SCENARIOS.map(str::to_owned).as_slice(), 3));
    assert_eq!(all.strict, cfg!(target_os = "macos"));
    let some = parse("closed --runs 5 size --idle 300 --strict").unwrap();
    assert_eq!((some.scenarios, some.runs), (vec!["closed".to_owned(), "size".to_owned()], 5));
    assert_eq!((some.idle, some.strict), (Duration::from_secs(300), true));
    // A slip must not measure something else
    assert!(parse("idle").is_err() && parse("--runs").is_err() && parse("--runs 0").is_err());
}

#[test]
fn resource_reads_the_numbers_of_the_closed_runs() {
    let states = closed("R2 210.5\nR3 400\nR4 12.5\nR2 211\nR4 -3\nR9 1\n");
    let values: Vec<_> = states.iter().map(|state| state.values.clone()).collect();
    assert_eq!(values, [vec![210.5, 211.0], vec![400.0], vec![12.5, -3.0]]);
    // A run that wrote nothing leaves nothing to pass with
    assert!(closed("").iter().all(Measured::is_over));
}

#[test]
fn resource_a_folder_is_as_large_as_its_files() {
    // Two files, one of them deeper
    let folder = std::env::temp_dir().join(format!("viewdocs-size-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("inner")).unwrap();
    std::fs::write(folder.join("a"), [0; 10]).unwrap();
    std::fs::write(folder.join("inner/b"), [0; 5]).unwrap();
    // Files at every depth, and a file alone
    let sizes = (bytes(&folder).unwrap(), bytes(&folder.join("a")).unwrap());
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(sizes, (15, 10));
}
