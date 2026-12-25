//! `cargo xtask <command>`: see `USAGE`.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use xtask::{
    assets, bench, comments, design, dist, e2e, files, fuzz, i18n, layers, oracle, perf, resource, trace, ui_rule,
    visual,
};

const USAGE: &str = "usage: cargo xtask ci | layers | comments | ui-rule | i18n | assets | trace | e2e | oracle | \
                     fuzz | design | bench | perf | resource | soak | visual | dist | clean";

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

/// The end-to-end tests (`[--spec name] [--grep pattern] [--repeat n] [--scale factor]...`), then their report.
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

/// Runs one suite of the end-to-end client that measures, with what it needs in the environment.
fn measure(spec: &str, out: &Path, env: &[(&str, &str)], repeat: usize) -> Result<(), String> {
    // The same program as `cargo xtask e2e` runs, but its report is left alone
    let status = Command::new(env!("CARGO"))
        .current_dir(root())
        .args(["test", "--release", "--quiet", "-p", "viewdocs", "--features", "e2e", "--test", "e2e", "--"])
        .args(["--spec", spec, "--repeat", &repeat.to_string(), "--out"])
        .arg(out)
        .envs(env.iter().copied())
        .status();
    // Its output has said why
    let is_good = status.map_err(|e| e.to_string())?.success();
    is_good.then_some(()).ok_or_else(|| format!("the suite {spec} failed"))
}

/// An empty folder below `target/`.
fn new_folder(name: &str) -> Result<PathBuf, String> {
    let folder = root().join("target").join(name);
    // What an older run left would be taken for this one's
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}

/// Where cargo puts a release build of the app.
fn built(features: &[&str]) -> Result<PathBuf, String> {
    cargo(&[&["build", "--release", "--quiet", "-p", "viewdocs"], features].concat())?;
    // The folder may be another one than `target`
    let json = cargo_output(&["metadata", "--no-deps", "--format-version", "1"])?;
    let json: serde_json::Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let folder = PathBuf::from(json["target_directory"].as_str().unwrap_or("target")).join("release");
    Ok(folder.join(format!("viewdocs{}", std::env::consts::EXE_SUFFIX)))
}

/// Start, memory, CPU and size next to their budgets: `[scenario…] [--runs n] [--idle seconds] [--strict]`.
fn run_resource() -> Result<(), String> {
    let options = resource::Options::parse(&std::env::args().skip(2).collect::<Vec<_>>())?;
    // Each number is printed as soon as it is there
    let (all, failed) = measure_resources(&options)?;
    // Textures that stay are a fault on every system
    if let Some(error) = failed {
        return Err(error);
    }
    let over = resource::over(&all);
    if options.strict && !over.is_empty() {
        return Err(format!("over the hard limit: {}", over.join("; ")));
    }
    Ok(())
}

/// Runs the scenarios and prints each number. The second part is what went wrong in `closed`, after its numbers.
fn measure_resources(options: &resource::Options) -> Result<(Vec<resource::Measured>, Option<String>), String> {
    let folder = new_folder("resource")?;
    let mut all = Vec::new();
    let mut failed = None;
    for scenario in &options.scenarios {
        let measured = match scenario.as_str() {
            // The app as it is shipped
            "size" => vec![resource::size(&built(&[])?, &root().join("assets/fonts"))?],
            // Documents are opened and closed over the control channel, so only the difference counts
            "closed" => {
                let file = folder.join("closed.txt");
                // The number is of interest above all when the suite has failed
                let env = [("VIEWDOCS_RESOURCE_OUT", &*file.to_string_lossy())];
                failed = measure("closed", &folder, &env, options.runs).err();
                resource::closed(&std::fs::read_to_string(&file).map_err(|e| e.to_string())?)
            }
            // The test build with the channel off: a build to ship would write into the settings of the user
            name => {
                let program = built(&["--features", "e2e"])?;
                let document = root().join(resource::DOCUMENT);
                let bench = resource::Bench { program: &program, work: &folder, document: &document, options };
                bench.measure(name)?
            }
        };
        // At once, because the whole takes minutes
        measured.iter().for_each(|measured| println!("{}", measured.line()));
        all.extend(measured);
    }
    Ok((all, failed))
}

/// The time of each engine phase, printed beside v1.0.
fn engine_phases(runs: usize) -> Result<Vec<perf::Phase>, String> {
    // Optimised, as the app is shipped
    let output = Command::new(env!("CARGO"))
        .current_dir(root())
        .args(["run", "--release", "--quiet", "-p", "vd-dev", "--", "bench", perf::DOCUMENTS, &runs.to_string()])
        .output()
        .map_err(|error| error.to_string())?;
    // Half a list would look like a quick engine
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    beside(&String::from_utf8_lossy(&output.stdout), perf::ENGINE)
}

/// Each number printed beside what v1.0 needed for the same documents.
fn beside(printed: &str, group: &str) -> Result<Vec<perf::Phase>, String> {
    let baseline = perf::baseline(&root())?;
    // Said out loud: without numbers of v1.0 no phase can be slower
    if baseline.is_none() {
        println!("perf: v1.0 was never measured on this system ({} is missing)", perf::BASELINE);
    }
    // The group says which of its measurements
    let phases = perf::compare(printed, &baseline.unwrap_or_default(), group)?;
    // All of them, then how many are the news
    phases.iter().for_each(|phase| println!("{}", phase.line()));
    let slower = phases.iter().filter(|phase| phase.is_slower()).count();
    println!("perf: {} phases, {slower} slower than v1.0", phases.len());
    Ok(phases)
}

/// The times of the whole app, taken in its window.
fn app_times(runs: usize) -> Result<Vec<perf::Phase>, String> {
    let file = new_folder("perf")?.join("app.txt");
    let env = [("VIEWDOCS_PERF_OUT", &*file.to_string_lossy())];
    // Each run starts the app anew
    measure("app_times", &file.with_file_name("work"), &env, runs)?;
    let printed = std::fs::read_to_string(&file).map_err(|error| error.to_string())?;
    beside(&perf::medians(&printed)?, perf::APP)
}

/// Hours of use, at the end of which nothing may have grown: `[--minutes n]`.
fn run_soak() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let minutes = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // What the plan asks for
        [] => Some(120),
        ["--minutes", minutes] => minutes.parse::<u32>().ok().filter(|minutes| *minutes > 0),
        _ => None,
    };
    let minutes = minutes.ok_or("usage: cargo xtask soak [--minutes n]")?.to_string();
    let folder = new_folder("soak")?;
    let file = folder.join("samples.tsv");
    // Of the app and of its engine: megabytes, threads, handles
    let names = "minute\tphase\tapp MB\tthreads\thandles\tengine MB\tthreads\thandles\ttextures KB\tdocuments\n";
    std::fs::write(&file, names).map_err(|error| error.to_string())?;
    let env = [("VIEWDOCS_SOAK_MINUTES", &*minutes), ("VIEWDOCS_SOAK_OUT", &*file.to_string_lossy())];
    println!("soak: {minutes} minutes, samples in {}", file.display());
    measure("soak", &folder.join("work"), &env, 1)
}

/// The times beside v1.0: `[--engine | --app] [--repeat n]`; without a choice both.
fn run_perf() -> Result<(), String> {
    const USAGE: &str = "usage: cargo xtask perf [--engine | --app] [--repeat n]";
    let args: Vec<String> = std::env::args().skip(2).collect();
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let only = args.first().copied().filter(|first| ["--engine", "--app"].contains(first));
    args.drain(..usize::from(only.is_some()));
    // As often as v1.0 did it
    let runs = match args[..] {
        [] => Some(5),
        ["--repeat", runs] => runs.parse().ok().filter(|runs| *runs > 0),
        _ => None,
    };
    let runs = runs.ok_or(USAGE)?;
    // A gate that compares with nothing would pass always
    if perf::baseline(&root())?.is_none() {
        return Err(format!(
            "no numbers of v1.0 for this system: {} is missing, see fixtures/perf/README.md",
            perf::BASELINE
        ));
    }
    let mut phases = Vec::new();
    // One after the other: they would slow each other down
    if only != Some("--app") {
        phases.extend(engine_phases(runs)?);
    }
    if only != Some("--engine") {
        phases.extend(app_times(runs)?);
    }
    // This command is a gate: one slower phase is a failure
    let over = bench::over(&phases, &[]);
    if over.is_empty() { Ok(()) } else { Err(format!("slower than v1.0: {}", over.join("; "))) }
}

/// Engine speed and what the app uses, in one report: `[--quick] [--strict]`.
fn run_bench() -> Result<(), String> {
    let options = bench::Options::parse(&std::env::args().skip(2).collect::<Vec<_>>())?;
    // One after the other: they would slow each other down
    let phases = engine_phases(options.engine_runs)?;
    let (measured, failed) = measure_resources(&options.resources)?;
    // What the numbers belong to
    let machine = format!(
        "{} {}, {} threads, commit `{}`.",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, usize::from),
        commit()
    );
    let file = root().join("target").join("bench").join("report.md");
    std::fs::create_dir_all(root().join("target/bench")).map_err(|error| error.to_string())?;
    std::fs::write(&file, bench::report(&machine, &phases, &measured)).map_err(|error| error.to_string())?;
    // The report is there even when a run has failed
    let over = bench::over(&phases, &measured);
    println!("bench: {} numbers, {} over a limit: {}", phases.len() + measured.len(), over.len(), file.display());
    if let Some(error) = failed {
        return Err(error);
    }
    let is_failure = options.resources.strict && !over.is_empty();
    if is_failure { Err(format!("over a limit: {}", over.join("; "))) } else { Ok(()) }
}

/// The commit that is checked out; a copy without git has none.
fn commit() -> String {
    let output = Command::new("git").current_dir(root()).args(["rev-parse", "--short", "HEAD"]).output();
    output.map_or_else(|_| "unknown".to_owned(), |output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The states of `fixtures/visual` next to v1.0: `[--state id] [--strict]`.
fn run_visual() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let options = visual::Options::parse(&args)?;
    let folder = new_folder("visual")?;
    let text = std::fs::read_to_string(root().join(visual::STATES)).map_err(|e| e.to_string())?;
    let only = options.state.as_deref().unwrap_or_default();
    // The app draws, then the pictures are compared
    let env = [("VIEWDOCS_VISUAL_OUT", &*folder.to_string_lossy()), ("VIEWDOCS_VISUAL_STATE", only)];
    measure("states", &folder, &env, 1)?;
    let (mut lines, mut over) = (Vec::new(), Vec::new());
    for state in visual::states(&text)?.iter().filter(|state| only.is_empty() || state.id == only) {
        for theme in state.themes(&root()) {
            let (line, masks) = visual::check(&root(), &folder, state, theme)?;
            // Said at once, and kept for the sheet
            println!("{line}");
            lines.push(line);
            over.extend(masks.iter().map(|mask| format!("{}.{theme} {mask}", state.id)));
        }
    }
    std::fs::write(folder.join("sheet.html"), visual::sheet(&lines)).map_err(|e| e.to_string())?;
    println!("visual: {} pictures, {} over a limit: {}", lines.len(), over.len(), folder.join("sheet.html").display());
    // The limits apply from P8 on; until then the numbers are recorded
    if options.strict && !over.is_empty() { Err(format!("over the limit: {}", over.join(", "))) } else { Ok(()) }
}

/// The installer for this system, in `target/dist/`. It is not signed: the owner has the keys. With `--dir`, as in v1.0,
/// only the folder that it would install.
fn run_dist() -> Result<(), String> {
    if !cfg!(windows) {
        return Err("only the Windows installer is made so far".to_owned());
    }
    let is_folder = match std::env::args().skip(2).collect::<Vec<_>>().join(" ").as_str() {
        "" => false,
        "--dir" => true,
        _ => return Err("usage: cargo xtask dist [--dir]".to_owned()),
    };
    // The app to ship has none of the test features
    let home = std::env::var("USERPROFILE").map_err(|_| "no home folder")?;
    let mut folders = vec![home, root().to_string_lossy().into_owned()];
    // The build folder may lie elsewhere
    folders.extend(std::env::var("CARGO_TARGET_DIR"));
    let flags = dist::build_flags(&folders);
    // The second setting tells the app that it has no source folder
    let program = built(&["--config", &flags, "--config", "env.VIEWDOCS_DIST='1'"])?;
    let bytes = std::fs::read(&program).map_err(|error| error.to_string())?;
    if folders.iter().any(|folder| dist::names_folder(&bytes, folder)) {
        return Err("the program names a folder of this computer".to_owned());
    }
    let out = new_folder("dist")?;
    // The licences of all that is in it
    let platform = ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"];
    let metadata = serde_json::from_str(&cargo_output(&platform)?).map_err(|error| error.to_string())?;
    let licences = out.join("THIRD-PARTY-LICENSES.txt");
    write(&licences, &dist::licences(&metadata, licence_files)?)?;
    // What the installer would put on the disk
    if is_folder {
        copy(&program, &out.join("viewdocs.exe"))?;
        for (from, to) in dist::files(&root()) {
            copy(&from, &out.join(to))?;
        }
        println!("dist: {}", out.display());
        return Ok(());
    }
    // The settings, then the packer
    let folder = program.parent().unwrap_or(&program);
    let config = dist::config(&root(), folder, &out, &licences, env!("CARGO_PKG_VERSION"));
    let file = out.join("packager.json");
    write(&file, &config.to_string())?;
    cargo(&["packager", "--config", &file.to_string_lossy()])
        .map_err(|error| format!("{error}. Is it there? cargo install cargo-packager --locked"))
}

/// A file, or a folder with the files in it, to a place that need not be there yet.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if from.is_dir() {
        let entries = std::fs::read_dir(from).map_err(|error| error.to_string())?;
        return entries.flatten().try_for_each(|entry| copy(&entry.path(), &to.join(entry.file_name())));
    }
    // The first file of a folder makes it
    std::fs::create_dir_all(to.parent().unwrap_or(to)).map_err(|error| error.to_string())?;
    std::fs::copy(from, to).map(drop).map_err(|error| format!("{}: {error}", from.display()))
}

fn write(file: &Path, text: &str) -> Result<(), String> {
    std::fs::write(file, text).map_err(|error| format!("{}: {error}", file.display()))
}

/// The texts of the licence files in the folder of a package.
fn licence_files(folder: &Path) -> Vec<String> {
    let is_licence = |file: &PathBuf| {
        let name = file.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        ["license", "licence", "copying", "notice"].iter().any(|start| name.starts_with(start))
    };
    let list = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    // Fonts have their licences beside them, under the names of the fonts
    let fonts = list(&folder.join("fonts")).filter(|file| file.extension().is_some_and(|end| end == "txt"));
    let mut files: Vec<PathBuf> = list(folder).filter(is_licence).chain(fonts).collect();
    // The order of a folder is that of the system
    files.sort();
    files.iter().filter_map(|file| std::fs::read_to_string(file).ok()).collect()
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
    // Every command stands for one stage or tool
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
        "bench" => run_bench(),
        "perf" => run_perf(),
        "fuzz" => run_fuzz(),
        "resource" => run_resource(),
        "soak" => run_soak(),
        "visual" => run_visual(),
        "dist" => run_dist(),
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
