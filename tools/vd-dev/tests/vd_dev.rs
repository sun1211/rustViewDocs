//! `vd-dev` against what `$SRC`'s `viewdocs-dev` printed and drew for the same files (`data/record.mjs`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use vd_test_support::fixtures;
use vd_test_support::images::{D5_LEVELS, compare_images, read_png};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// Runs the tool. The password goes through the environment, as nobody should type one into a command line.
fn run(args: &[String], password: Option<&str>) -> Output {
    // One left over from another run must not help
    let mut command = Command::new(env!("CARGO_BIN_EXE_vd-dev"));
    command.args(args).env_remove("VIEWDOCS_PASSWORD");
    if let Some(password) = password {
        command.env("VIEWDOCS_PASSWORD", password);
    }
    command.output().unwrap()
}

/// The recorded cases as `(arguments, password, exit code, output)`.
fn recorded() -> Vec<(Vec<String>, Option<String>, i64, String)> {
    let cases: Value = serde_json::from_slice(&std::fs::read(data().join("cases.json")).unwrap()).unwrap();
    // Written by `record.mjs`
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    // The password is there only where one was given
    let case = |case: &Value| {
        let args = case["args"].as_array().unwrap().iter().map(text).collect();
        (args, case["password"].as_str().map(str::to_owned), case["code"].as_i64().unwrap(), text(&case["out"]))
    };
    cases.as_array().unwrap().iter().map(case).collect()
}

#[test]
fn every_command_prints_what_v1_printed() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (mut differ, mut pictures) = (Vec::new(), 0);
    let cases = recorded();
    // The five files of the card, more commands, and what goes wrong
    assert_eq!(cases.len(), 31);
    for (recorded, password, code, printed) in cases {
        let mut args = recorded.clone();
        // Files are named below the corpus, pictures below the folder of this run
        if let Some(file) = args.get_mut(1) {
            *file = fixtures().join("corpus").join(&*file).to_string_lossy().into_owned();
        }
        let picture = args.get(3).filter(|_| recorded[0] == "png").map(|name| folder.join(name));
        if let Some(picture) = &picture {
            args[3] = picture.to_string_lossy().into_owned();
        }
        let output = run(&args, password.as_deref());
        // The tool has another name now
        let printed = printed.replace("viewdocs-dev", "vd-dev");
        let got = String::from_utf8(output.stdout).unwrap();
        if (output.status.code().map(i64::from), got.as_str()) != (Some(code), printed.as_str()) {
            differ.push(format!("{recorded:?}: {:?}\n{got}\nnot {code}\n{printed}", output.status.code()));
        }
        // The page as v1.0 drew it, within the bar of the oracle
        if let Some(picture) = picture.filter(|_| code == 0) {
            let want = read_png(&data().join(picture.file_name().unwrap())).unwrap();
            let diff = compare_images(&want, &read_png(&picture).unwrap(), D5_LEVELS);
            pictures += 1;
            if !diff.within_d5() {
                differ.push(format!("{recorded:?}: {diff}"));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n\n"));
    assert_eq!(pictures, 5);
}

#[test]
fn a_failure_never_names_the_file() {
    // Neither the path nor a word of the document
    for name in ["a secret name.docx", "word/x-9722d87e.docx"] {
        let output = run(&["info".into(), fixtures().join("corpus").join(name).to_string_lossy().into_owned()], None);
        let all = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert!(!all.contains("secret") && !all.contains("corpus") && !all.contains("plain text"), "{all}");
        assert_eq!(output.status.code(), Some(1));
    }
}

// Ported: $SRC apps/desktop/e2e/bench-engine.mjs (the phases and their names)
#[test]
fn bench_times_each_phase_of_each_document() {
    let folder = fixtures().join("perf/engine").to_string_lossy().into_owned();
    let output = run(&["bench".to_owned(), folder, "1".to_owned()], None);
    assert_eq!(output.status.code(), Some(0));
    let printed = String::from_utf8(output.stdout).unwrap();
    // One number for each line
    let lines: Vec<(&str, f64)> = printed
        .lines()
        .map(|line| line.split_once('\t').map(|(name, time)| (name, time.parse().unwrap())).unwrap())
        .collect();
    // The fonts, four documents with pages and one sheet
    assert_eq!(lines.len(), 2 + 4 * 6 + 3);
    let names: Vec<&str> = lines.iter().map(|(name, _)| *name).filter(|name| name.starts_with("xlsx")).collect();
    assert_eq!(names, ["xlsx small: open", "xlsx small: geometry", "xlsx small: window"]);
    // Reading a file and drawing a page always takes some time
    let slow = |name: &str| name.ends_with(": open") || name.ends_with(": render");
    assert!(lines.iter().filter(|(name, _)| slow(name)).all(|(_, time)| *time > 0.0), "{printed}");
}

#[test]
fn digest_stays_the_same_until_the_document_changes() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("digest");
    // As new, whatever a run before has left
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.txt"), "one line").unwrap();
    std::fs::write(folder.join("b.docx"), "no document").unwrap();
    let digest = || {
        let output = run(&["digest".to_owned(), folder.to_string_lossy().into_owned()], None);
        String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect::<Vec<_>>()
    };
    let first = digest();
    // A damaged file has a line too, and nothing but the change counts
    assert_eq!((first.len(), digest()), (2, first.clone()));
    std::fs::write(folder.join("a.txt"), "one line.").unwrap();
    let second = digest();
    assert_ne!(first[0], second[0]);
    assert_eq!(first[1], second[1]);
}
