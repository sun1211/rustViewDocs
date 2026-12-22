//! The rotating log file (ARCHITECTURE §7.4): three files of at most 1 MiB in the data folder.

use std::path::Path;

use vd_platform::native::FileLogSink;
use vd_platform::{LogLevel, LogSink};

use crate::TempDir;

const MIB: usize = 1024 * 1024;

fn text(dir: &TempDir, name: &str) -> String {
    std::fs::read_to_string(dir.path().join(name)).unwrap()
}

/// The names in the folder, sorted.
fn names(dir: &Path) -> Vec<String> {
    // The order of a folder listing is not fixed
    let mut names: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// A line that fills a whole file together with its line end, recognisable by its letter.
fn full(letter: &str) -> String {
    letter.repeat(MIB - 1)
}

#[test]
fn log_lines_of_info_and_above_are_appended_in_order_across_runs() {
    let dir = TempDir::new();
    let logs = dir.path().join("new/folder");
    let sink = FileLogSink::new(logs.clone());
    assert!(!logs.exists(), "nothing is created before the first line");
    // Debug lines are left out, as on the console
    sink.write(LogLevel::Debug, "d");
    assert!(!logs.exists());
    sink.write(LogLevel::Info, "i {\"braces\": 1}");
    sink.write(LogLevel::Warn, "w");
    drop(sink);
    // A second run adds to the same file
    FileLogSink::new(logs.clone()).write(LogLevel::Error, "é 文");
    assert_eq!(std::fs::read_to_string(logs.join("viewdocs.log")).unwrap(), "i {\"braces\": 1}\nw\né 文\n");
    assert_eq!(names(&logs), ["viewdocs.log"]);
}

#[test]
fn a_log_file_of_exactly_one_mib_stays_and_one_byte_more_starts_the_next() {
    // The first line leaves 3 bytes: "ab" and its line end fit exactly, "abc" does not
    let first = "x".repeat(MIB - 4);
    for (line, rotated) in [("ab", false), ("abc", true)] {
        let dir = TempDir::new();
        let sink = FileLogSink::new(dir.path().to_owned());
        sink.write(LogLevel::Info, &first);
        sink.write(LogLevel::Info, line);
        // Lengths first: a failure must not print a MiB
        let expected = if rotated { format!("{line}\n") } else { format!("{first}\n{line}\n") };
        assert_eq!(text(&dir, "viewdocs.log").len(), expected.len(), "{line}");
        assert!(text(&dir, "viewdocs.log") == expected, "{line}");
        assert_eq!(names(dir.path()).len(), if rotated { 2 } else { 1 }, "{line}");
    }
}

#[test]
fn the_size_of_an_earlier_run_counts_towards_the_log_limit() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("viewdocs.log"), format!("{}\n", full("o"))).unwrap();
    // The file is full already, so the first line of this run starts a new one
    FileLogSink::new(dir.path().to_owned()).write(LogLevel::Info, "new");
    assert_eq!(text(&dir, "viewdocs.log"), "new\n");
    assert_eq!(text(&dir, "viewdocs.log.1").len(), MIB);
}

#[test]
fn three_log_files_are_kept_and_the_oldest_is_lost() {
    let dir = TempDir::new();
    let sink = FileLogSink::new(dir.path().to_owned());
    // Each line fills one file; "a" and "b" are pushed out
    for letter in ["a", "b", "c", "d", "e"] {
        sink.write(LogLevel::Info, &full(letter));
    }
    assert_eq!(names(dir.path()), ["viewdocs.log", "viewdocs.log.1", "viewdocs.log.2"]);
    // The newest is in the file without a number
    for (name, letter) in [("viewdocs.log", "e"), ("viewdocs.log.1", "d"), ("viewdocs.log.2", "c")] {
        assert!(text(&dir, name) == format!("{}\n", full(letter)), "{name}");
    }
}

#[test]
fn a_log_line_longer_than_a_file_is_cut_between_characters() {
    let dir = TempDir::new();
    let sink = FileLogSink::new(dir.path().to_owned());
    // Three-byte characters: 349,525 of them are 1,048,575 bytes, which leaves room for the line end alone
    sink.write(LogLevel::Info, &"文".repeat(400_000));
    assert!(text(&dir, "viewdocs.log") == format!("{}\n", "文".repeat(349_525)));
    // One byte in front, and the last character no longer fits
    sink.write(LogLevel::Info, &format!("a{}", "文".repeat(400_000)));
    assert!(text(&dir, "viewdocs.log") == format!("a{}\n", "文".repeat(349_524)));
}

#[test]
fn a_log_that_cannot_be_written_disturbs_nobody_and_recovers() {
    let dir = TempDir::new();
    // A file stands where the folder should be
    let blocked = dir.path().join("logs");
    std::fs::write(&blocked, "in the way").unwrap();
    let sink = FileLogSink::new(blocked.clone());
    sink.write(LogLevel::Error, "lost");
    assert_eq!(std::fs::read_to_string(&blocked).unwrap(), "in the way");
    // Once the way is free, later lines are written
    std::fs::remove_file(&blocked).unwrap();
    sink.write(LogLevel::Error, "kept");
    assert_eq!(std::fs::read_to_string(blocked.join("viewdocs.log")).unwrap(), "kept\n");
}
