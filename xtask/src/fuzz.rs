//! `cargo xtask fuzz`: builds the fuzz targets, gives each its first files from the corpus and runs them for a time.
//! A target that panics, hangs, asks for too much memory or does not run at all is a problem; the input is kept.

use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// Seconds one input may take. The app gives an open 60 s; the inputs here are small.
const INPUT_SECONDS: u32 = 20;
/// Megabytes a target may hold. The limits the targets open files with leave room below this.
const MEMORY_MB: u32 = 2048;

/// What to run.
#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    /// Seconds for each target.
    pub time: u32,
    /// Targets at the same time.
    pub jobs: usize,
    /// All of them when empty.
    pub targets: Vec<String>,
}

impl Options {
    /// Reads the arguments after `fuzz`.
    ///
    /// # Errors
    /// An option that is not known or has no whole number above 0.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        // A short look at every target, unless told otherwise
        let mut options = Self { time: 60, jobs: 4, targets: Vec::new() };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            // An option takes the next argument as its number
            let mut number = || {
                let value = args.next().and_then(|n| n.parse::<u32>().ok()).filter(|n| *n > 0);
                value.ok_or_else(|| format!("{arg} needs a number above 0"))
            };
            match arg.as_str() {
                "--time" => options.time = number()?,
                "--jobs" => options.jobs = number()? as usize,
                other if other.starts_with('-') => return Err(format!("unknown option {other}")),
                target => options.targets.push(target.to_owned()),
            }
        }
        Ok(options)
    }
}

/// How one target ended.
#[derive(Debug)]
pub struct Run {
    pub target: String,
    /// The fuzzer ended by itself, with nothing found.
    pub clean: bool,
    /// Inputs tried, slowest input in seconds, most memory in MB.
    pub tried: u64,
    pub slowest: u64,
    pub memory: u64,
    pub log: PathBuf,
}

impl Run {
    /// Reads the numbers the fuzzer prints at its end.
    #[must_use]
    // Missing numbers are 0, which `finding` does not take for a pass
    pub fn read(target: &str, clean: bool, output: &str, log: PathBuf) -> Self {
        // "stat::<name>:   <number>"; a target that was stopped prints none
        let stat = |name: &str| {
            // The last lines of the output, one number each
            let line =
                output.lines().find_map(|line| line.strip_prefix("stat::")?.strip_prefix(name)?.strip_prefix(':'));
            line.and_then(|number| number.trim().parse().ok()).unwrap_or(0)
        };
        Self {
            target: target.to_owned(),
            clean,
            tried: stat("number_of_executed_units"),
            slowest: stat("slowest_unit_time_sec"),
            memory: stat("peak_rss_mb"),
            log,
        }
    }

    /// Why this target is a problem, or `None`.
    #[must_use]
    pub fn finding(&self) -> Option<String> {
        // A target that tried nothing proves nothing
        let why = match (self.clean, self.tried) {
            (false, _) => "stopped with a finding",
            (true, 0) => "tried no input",
            (true, _) => return None,
        };
        Some(format!("{}: {why}, see {}", self.target, self.log.display()))
    }
}

impl fmt::Display for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { target, tried, slowest, memory, .. } = self;
        write!(f, "fuzz: {target}: {tried} inputs, slowest {slowest} s, {memory} MB")
    }
}

/// The targets of `engine/fuzz/fuzz_targets`, one file each.
fn all_targets(crate_dir: &Path) -> Result<Vec<String>, String> {
    let entries = std::fs::read_dir(crate_dir.join("fuzz_targets")).map_err(|e| e.to_string())?;
    let paths = entries.filter_map(Result::ok).map(|entry| entry.path());
    let mut names: Vec<String> =
        paths.filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned())).collect();
    // The same order on every machine
    names.sort();
    Ok(names)
}

/// Runs cargo for the fuzz crate, with its own build folder, because the compiler flags differ.
fn cargo(root: &Path, args: &[&str]) -> Result<(), String> {
    // Shown as it goes: the first build takes minutes
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .env("CARGO_TARGET_DIR", build_dir(root))
        .args(args)
        .status()
        .map_err(|e| e.to_string())?;
    // What went wrong is on the terminal
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("cargo {} failed (is `cargo-fuzz` installed?)", args.join(" ")))
}

fn build_dir(root: &Path) -> PathBuf {
    root.join("target/fuzz/build")
}

/// The program of a target; the folder is named after the platform it was built for.
fn program(root: &Path, target: &str) -> Result<PathBuf, String> {
    let name = format!("{target}{}", std::env::consts::EXE_SUFFIX);
    // One folder for each platform
    let folders = std::fs::read_dir(build_dir(root)).map_err(|e| e.to_string())?;
    // `cargo fuzz` always names the platform, so the plain `release` folder is not it
    let found = folders.filter_map(Result::ok).map(|entry| entry.path().join("release").join(&name));
    found
        .filter(|path| path.is_file())
        .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
        .ok_or_else(|| format!("{name} was not built"))
}

/// One target from start to end; what it prints goes to its log.
fn run_target(root: &Path, target: &str, time: u32) -> Result<Run, String> {
    let folder = root.join("target/fuzz").join(target);
    let [seeds, corpus, findings] = ["seeds", "corpus", "findings"].map(|name| folder.join(name));
    for dir in [&seeds, &corpus, &findings] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // What the fuzzer prints is kept whole
    let output = Command::new(program(root, target)?)
        .arg(format!("-max_total_time={time}"))
        .arg(format!("-timeout={INPUT_SECONDS}"))
        .arg(format!("-rss_limit_mb={MEMORY_MB}"))
        .arg(format!("-artifact_prefix={}{}", findings.display(), std::path::MAIN_SEPARATOR))
        .arg("-print_final_stats=1")
        // New inputs go to the first folder; the second is only read
        .args([&corpus, &seeds])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    // Written also after a finding
    let log = folder.join("log.txt");
    std::fs::write(&log, &output.stderr).map_err(|e| e.to_string())?;
    Ok(Run::read(target, output.status.success(), &String::from_utf8_lossy(&output.stderr), log))
}

/// Builds everything and runs the chosen targets, a few at a time.
///
/// # Errors
/// A target that does not exist, a failed build, or a program that does not start.
pub fn run(root: &Path, options: &Options) -> Result<Vec<Run>, String> {
    let all = all_targets(&root.join("engine/fuzz"))?;
    // A slip in a name must not end as "nothing found"
    if let Some(unknown) = options.targets.iter().find(|name| !all.contains(name)) {
        return Err(format!("no fuzz target {unknown}; there are: {}", all.join(" ")));
    }
    let targets = if options.targets.is_empty() { all } else { options.targets.clone() };
    // The first files of each target, taken from the corpus
    let (manifest, out) = ("engine/fuzz/Cargo.toml", root.join("target/fuzz"));
    let out = out.to_string_lossy();
    let seeds = ["run", "--quiet", "--release", "--manifest-path", manifest, "--example", "seeds", "--"];
    cargo(root, &[seeds.as_slice(), &["fixtures/corpus", &out]].concat())?;
    // The engine has no `unsafe`, so the address sanitizer (and the toolchain it needs) is left out
    cargo(root, &["fuzz", "build", "--fuzz-dir", "engine/fuzz", "--sanitizer", "none"])?;
    // Each worker takes the next target until none is left
    let (queue, runs) = (Mutex::new(VecDeque::from(targets)), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..options.jobs {
            scope.spawn(|| {
                while let Some(target) = next(&queue) {
                    let run = run_target(root, &target, options.time);
                    runs.lock().unwrap_or_else(PoisonError::into_inner).push(run);
                }
            });
        }
    });
    let mut runs: Vec<Run> =
        runs.into_inner().unwrap_or_else(PoisonError::into_inner).into_iter().collect::<Result<_, _>>()?;
    runs.sort_by(|a, b| a.target.cmp(&b.target));
    Ok(runs)
}

/// The next target; the lock is held only for this.
fn next(queue: &Mutex<VecDeque<String>>) -> Option<String> {
    queue.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
}
