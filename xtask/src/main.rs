//! `cargo xtask <command>`: see `USAGE`.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use xtask::{assets, comments, design, e2e, files, fuzz, i18n, layers, oracle, trace, ui_rule};

const USAGE: &str = "usage: cargo xtask ci | layers | comments | ui-rule | i18n | assets | trace | e2e | oracle | fuzz | design | clean";

/// The workspace root: the parent of this crate's folder.
fn root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest).to_path_buf()
}

/// Runs cargo in the workspace root and returns its standard output; a failure carries the command line.
fn cargo_output(args: &[&str]) -> Result<String, String> {
    let output = Command::new(env!("CARGO")).current_dir(root()).args(args).output().map_err(|e| e.to_string())?;
    // Show what cargo said: its message is the useful one
    if !output.status.success() {
        return Err(format!("cargo {}:\n{}", args.join(" "), String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs cargo with its output on the terminal.
fn cargo(args: &[&str]) -> Result<(), String> {
    let status = Command::new(env!("CARGO")).current_dir(root()).args(args).status().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| format!("cargo {} failed", args.join(" ")))
}

/// Prints the findings and turns any into a failure.
fn report(check: &str, checked: usize, unit: &str, findings: &[String]) -> Result<(), String> {
    findings.iter().for_each(|finding| println!("{finding}"));
    println!("{check}: {checked} {unit} checked, {} problem(s)", findings.len());
    findings.is_empty().then_some(()).ok_or_else(|| format!("{check} failed"))
}

/// Runs a per-file source check over every Rust file; `run` gets the path from the root (`/` separated) and the text.
fn sources(check: &str, run: fn(&str, &str) -> Result<Vec<String>, String>) -> Result<(), String> {
    let root = root();
    let paths = files::rust_files(&root).map_err(|e| e.to_string())?;
    let mut findings = Vec::new();
    // Every file is read and judged; the first unreadable one stops the check
    for path in &paths {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.strip_prefix(&root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        // Prefix each finding with its file, so it can be opened from the terminal
        findings.extend(run(&name, &text).map_err(|e| format!("{name}: {e}"))?.iter().map(|f| format!("{name}:{f}")));
    }
    report(check, paths.len(), "files", &findings)
}

fn run_layers() -> Result<(), String> {
    let json = cargo_output(&["metadata", "--no-deps", "--format-version", "1"])?;
    let packages = layers::packages_from_metadata(&json)?;
    report("layers", packages.len(), "packages", &layers::check(&packages))
}

fn run_i18n() -> Result<(), String> {
    // The count is printed, so a check of nothing is visible
    match i18n::check(&root())? {
        Some((count, missing)) => report("i18n", count, "keys", &missing),
        // Said out loud, so an empty check is never mistaken for a pass
        None => {
            println!("i18n: no Rust catalog in {} yet (step P5-01); 0 keys checked", i18n::RUST_DIR);
            Ok(())
        }
    }
}

fn run_assets() -> Result<(), String> {
    let (checked, problems) = assets::check(&root().join("assets")).map_err(|e| e.to_string())?;
    report("assets", checked, "files", &problems)
}

fn run_comments() -> Result<(), String> {
    // The comment rule does not depend on where the file is
    sources("comments", |_, text| comments::check(text))
}

/// Reports only, until P8 makes every id covered (card P0-01).
fn run_trace() -> Result<(), String> {
    // A list, not a failure: most ids are ported in later phases
    let (total, missing) = trace::missing(&root())?;
    missing.iter().for_each(|id| println!("no Rust test: {id}"));
    println!("trace: {total} ids, {} missing", missing.len());
    Ok(())
}

/// The shipped app must not contain the test-only control channel (ARCHITECTURE §18, I14).
fn run_release_check() -> Result<(), String> {
    // With the features: the fakes are one of `vd-platform`
    let tree = cargo_output(&["tree", "-p", "viewdocs", "-e", "normal,features", "--prefix", "none"])?;
    let is_test_only = |line: &str| line.starts_with("vd-control ") || line.starts_with("vd-platform feature \"fake\"");
    let found: Vec<String> = tree.lines().filter(|line| is_test_only(line)).map(str::to_owned).collect();
    report("release", tree.lines().count(), "dependency lines", &found)
}

/// The design sheet: the gallery draws the pictures, then they are put next to the design.
fn run_design() -> Result<(), String> {
    let folder = root().join("target").join("design");
    // Pictures of components that are gone would stay in the sheet
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.to_string_lossy();
    cargo(&["run", "--quiet", "-p", "vd-ui-kit", "--example", "kit-gallery", "--", "--sheet", &path])?;
    // The pictures decide which rows there are
    let count = design::write(&root(), &folder).map_err(|e| e.to_string())?;
    println!("design: {count} components, light and dark: {}", folder.join("sheet.html").display());
    Ok(())
}

/// The engine against v1.0 on the whole corpus: every file compared, every picture within the bar (ARCHITECTURE §17.3).
fn run_oracle() -> Result<(), String> {
    // The tests fail on a picture over the bar; their output says what they compared
    let args = ["nextest", "run", "-p", "vd-engine", "-p", "vd-engine-base", "-E", "test(oracle)", "--no-fail-fast"];
    let output = Command::new(env!("CARGO"))
        .current_dir(root())
        .args(args)
        .args(["--success-output", "final", "--status-level", "none"])
        .output()
        .map_err(|e| e.to_string())?;
    let text = [output.stdout, output.stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).concat();
    if !output.status.success() {
        // Everything but the lines this command is for
        text.lines().filter(|line| !line.contains("oracle picture:") && !line.contains("oracle file:")).for_each(
            |line| {
                println!("{line}");
            },
        );
        return Err("the oracle tests failed".to_owned());
    }
    let report = oracle::read(&text);
    // What should have been compared
    let manifest = std::fs::read_to_string(root().join("fixtures/corpus/MANIFEST.md")).map_err(|e| e.to_string())?;
    let (worst, name) = &report.worst;
    println!("oracle: {} files, {} pictures, worst {worst:.4} % {name}", report.files.len(), report.pictures);
    self::report("oracle", report.files.len(), "files", &oracle::missing(&manifest, &report))
}

/// The fuzz targets of `engine/fuzz`, for a time each: `[--time seconds] [--jobs n] [target…]`.
fn run_fuzz() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let options = fuzz::Options::parse(&args)?;
    // The seeds and the found files stay in the build folder, target by target
    let runs = fuzz::run(&root(), &options)?;
    runs.iter().for_each(|run| println!("{run}"));
    let findings: Vec<String> = runs.iter().filter_map(fuzz::Run::finding).collect();
    report("fuzz", runs.len(), "targets", &findings)
}

/// The end-to-end tests (`[--spec name] [--grep text] [--repeat n] [--scale factor]`), then their report.
fn run_e2e() -> Result<(), String> {
    let out = root().join("target/e2e");
    let folder = out.to_string_lossy().into_owned();
    // Results and pictures of an older run would be taken for this one's
    if out.exists() {
        std::fs::remove_dir_all(&out).map_err(|e| e.to_string())?;
    }
    let chosen: Vec<String> = std::env::args().skip(2).collect();
    let mut args = vec!["test", "--release", "--quiet", "-p", "viewdocs", "--features", "e2e", "--test", "e2e", "--"];
    args.extend(["--out", &folder]);
    args.extend(chosen.iter().map(String::as_str));
    let run = cargo(&args);
    let results = out.join("results.json");
    // Also after failures: the report says which
    if results.exists() {
        println!("{}", e2e::write(&root(), &results, &e2e::today())?);
    }
    run
}

/// Removes build output (`target/`), which fills the small project disk.
fn run_clean() -> Result<(), String> {
    cargo(&["clean"])
}

fn run_ci() -> Result<(), String> {
    // Cheap static checks first, so a slip fails in seconds
    cargo(&["fmt", "--all", "--check"])?;
    cargo(&["clippy", "--workspace", "--all-targets", "--quiet", "--", "-D", "warnings"])?;
    // The test build is another program, which nothing above has compiled
    cargo(&["clippy", "-p", "viewdocs", "--features", "e2e", "--all-targets", "--quiet", "--", "-D", "warnings"])?;
    run_layers()?;
    run_comments()?;
    sources("ui-rule", ui_rule::check_file)?;
    run_i18n()?;
    run_assets()?;
    // Then the tests, then the proof that the release build has no test hooks
    cargo(&["nextest", "run", "--workspace", "--status-level", "fail", "--no-tests", "pass"])?;
    run_release_check()
}

fn main() -> ExitCode {
    // The first argument names the command; `cargo xtask` passes it through
    let command = std::env::args().nth(1).unwrap_or_default();
    // Each arm returns a message on failure
    let result = match command.as_str() {
        "ci" => run_ci(),
        "layers" => run_layers(),
        "comments" => run_comments(),
        "ui-rule" => sources("ui-rule", ui_rule::check_file),
        "i18n" => run_i18n(),
        "assets" => run_assets(),
        "trace" => run_trace(),
        "design" => run_design(),
        "e2e" => run_e2e(),
        "oracle" => run_oracle(),
        "fuzz" => run_fuzz(),
        "clean" => run_clean(),
        _ => Err(USAGE.to_owned()),
    };
    // CI reads the exit code, a person reads the message
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}
