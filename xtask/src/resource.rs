//! `cargo xtask resource`: start time, memory and CPU of the app next to the budgets of ARCHITECTURE §16.3.
// Ported: $SRC apps/desktop/e2e/{long-soak,startup}.mjs (the measurements of the states below)

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const MB: f64 = 1024.0 * 1024.0;
/// Memory is read this long after the start, as v1.0 did it.
const REST: Duration = Duration::from_secs(15);
/// More runs when a median is this near to its limit.
const NEAR: f64 = 0.1;
const MORE_RUNS: usize = 7;

/// The Word file with 4 pages that v1.0 measured R1 with.
pub const DOCUMENT: &str = "fixtures/corpus/word/Quarterly report-e3bed78d.docx";

/// What can be measured, in the order of the output.
pub const SCENARIOS: [&str; 5] = ["start", "idle-home", "idle-doc", "closed", "size"];

/// One row of the table of budgets. The limit never moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    pub name: &'static str,
    pub unit: &'static str,
    /// Never worse than v1.0.
    pub hard: f64,
}

pub const START: Budget = Budget { name: "start to the home screen, and closed again", unit: "s", hard: 0.42 };
pub const R0: Budget = Budget { name: "R0 home, idle: memory", unit: "MB", hard: 131.0 };
pub const R0_CPU: Budget = Budget { name: "R0 home, idle: CPU", unit: "%", hard: 0.07 };
pub const R1: Budget = Budget { name: "R1 one document, idle: memory", unit: "MB", hard: 234.0 };
pub const R1_CPU: Budget = Budget { name: "R1 one document, idle: CPU", unit: "%", hard: 0.07 };
/// Both in the steps of `long-soak.mjs`: at most two documents open, then up to four.
pub const R2: Budget = Budget { name: "R2 reading, two documents: memory", unit: "MB", hard: 346.0 };
pub const R3: Budget = Budget { name: "R3 load, four documents: memory", unit: "MB", hard: 964.0 };
pub const R4: Budget = Budget { name: "R4 all closed, minus R0: memory", unit: "MB", hard: 60.0 };
/// 269,184 KiB, `fixtures/perf/mac-primary.json`.
pub const SIZE: Budget = Budget { name: "size on disk", unit: "MB", hard: 262.9 };

// ── what the system says ─────────────────────────────────────────────────────────────────────────

/// A process, as the system lists it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// Bytes that are its own. macOS and Linux need a question of their own for them.
    pub memory: Option<u64>,
    /// CPU time since its start.
    pub cpu_seconds: f64,
    pub threads: u64,
    /// Open files, and on Windows every other thing of the system it holds. 0 where the system does not say.
    pub handles: u64,
}

/// `pid parent private-bytes cpu-time threads handles` per line, the time in steps of 100 ns (Windows, `WINDOWS_QUERY`).
#[must_use]
pub fn parse_windows(text: &str) -> Vec<Process> {
    // One process per line
    let line = |line: &str| {
        let numbers: Vec<u64> = line.split_whitespace().map(|word| word.parse().ok()).collect::<Option<_>>()?;
        // Anything else is no process
        let [pid, parent, memory, time, threads, handles] = numbers[..] else { return None };
        let (pid, parent) = (u32::try_from(pid).ok()?, u32::try_from(parent).ok()?);
        Some(Process { pid, parent, memory: Some(memory), cpu_seconds: time as f64 / 1e7, threads, handles })
    };
    text.lines().filter_map(line).collect()
}

/// `pid parent time` per line, the time as `[days-][hours:]minutes:seconds` (`ps` of macOS and Linux).
#[must_use]
pub fn parse_ps(text: &str) -> Vec<Process> {
    let line = |line: &str| {
        let mut words = line.split_whitespace();
        let (pid, parent) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        let time = words.next()?;
        // Days are only there for a process that is old enough
        let (days, time) = time.split_once('-').map_or((Some(0.0), time), |(days, time)| (days.parse().ok(), time));
        // Each part is worth sixty of the next one
        let seconds = time.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))?;
        // Threads and files would take another question
        Some(Process { pid, parent, memory: None, cpu_seconds: days? * 86_400.0 + seconds, threads: 0, handles: 0 })
    };
    text.lines().filter_map(line).collect()
}

/// The bytes of `Footprint: 163 MB` (macOS `footprint`).
#[must_use]
pub fn parse_footprint(text: &str) -> Option<u64> {
    let (_, rest) = text.split_once("Footprint:")?;
    // The number stands right behind the name
    let mut words = rest.split_whitespace();
    let number: f64 = words.next()?.parse().ok()?;
    // The unit follows the size
    let unit = match words.next()?.trim_end_matches(['(', ',']) {
        "KB" => 1024.0,
        "MB" => MB,
        "GB" => MB * 1024.0,
        _ => return None,
    };
    Some((number * unit) as u64)
}

/// The bytes of `Pss: 1234 kB`, the fair share of a process (Linux `smaps_rollup`).
#[must_use]
pub fn parse_pss(text: &str) -> Option<u64> {
    let line = text.lines().find_map(|line| line.strip_prefix("Pss:"))?;
    line.split_whitespace().next()?.parse::<u64>().ok().map(|kib| kib * 1024)
}

/// The process and everything it has started.
#[must_use]
pub fn family(all: &[Process], root: u32) -> Vec<Process> {
    let mut pids = vec![root];
    // Until nobody new joins
    loop {
        let is_new = |process: &&Process| !pids.contains(&process.pid) && pids.contains(&process.parent);
        let Some(child) = all.iter().find(is_new) else { break };
        pids.push(child.pid);
    }
    // In the order of the list
    all.iter().filter(|process| pids.contains(&process.pid)).copied().collect()
}

/// What the app and its engine use together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub processes: usize,
    pub memory_mb: f64,
    pub cpu_seconds: f64,
}

/// "Private working set" is what the task manager shows. Only our processes: asking for all takes seconds.
const WINDOWS_QUERY: &str = "Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter \"Name LIKE 'viewdocs%'\" | \
     ForEach-Object { '{0} {1} {2} {3} {4} {5}' -f $_.IDProcess, $_.CreatingProcessID, $_.WorkingSetPrivate, \
     $_.PercentProcessorTime, $_.ThreadCount, $_.HandleCount }";

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program).args(args).output().map_err(|error| format!("{program}: {error}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Memory of one process where the list does not have it.
fn memory_of(pid: u32) -> Option<u64> {
    // A process that has ended has none
    if cfg!(target_os = "macos") {
        return parse_footprint(&output("footprint", &[&pid.to_string()]).ok()?);
    }
    parse_pss(&std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?)
}

/// The app `pid` and its engine process, in this order.
pub fn processes(pid: u32) -> Result<Vec<Process>, String> {
    // What is running now
    let all = if cfg!(windows) {
        parse_windows(&output("powershell", &["-NoProfile", "-Command", WINDOWS_QUERY])?)
    } else {
        parse_ps(&output("ps", &["-axo", "pid=,ppid=,time="])?)
    };
    let mut processes = family(&all, pid);
    for process in &mut processes {
        process.memory = process.memory.or_else(|| memory_of(process.pid));
    }
    // The app is older than what it has started
    processes.sort_by_key(|process| process.pid != pid);
    Ok(processes)
}

/// Memory and CPU time of the app `pid` and its engine process.
pub fn usage(pid: u32) -> Result<Usage, String> {
    // The app and its engine are one number here
    let processes = processes(pid)?;
    let mut usage = Usage { processes: processes.len(), memory_mb: 0.0, cpu_seconds: 0.0 };
    // A process that ends in between has no memory; without any there is nothing to say
    for process in &processes {
        usage.memory_mb += process.memory.unwrap_or_default() as f64 / MB;
        usage.cpu_seconds += process.cpu_seconds;
    }
    if usage.memory_mb > 0.0 { Ok(usage) } else { Err(format!("process {pid} is not there")) }
}

// ── judging ──────────────────────────────────────────────────────────────────────────────────────

/// All runs of one measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub budget: Budget,
    pub values: Vec<f64>,
}

impl Measured {
    #[must_use]
    pub fn median(&self) -> f64 {
        let mut sorted = self.values.clone();
        sorted.sort_by(f64::total_cmp);
        // The upper one of two in the middle, as v1.0
        sorted.get(sorted.len() / 2).copied().unwrap_or(f64::NAN)
    }

    /// Without any run nothing is proven, so that is over as well.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.values.is_empty() || self.median() > self.budget.hard
    }

    /// So near to the limit that a few more runs are needed to tell.
    #[must_use]
    pub fn is_near(&self) -> bool {
        (self.median() - self.budget.hard).abs() <= self.budget.hard * NEAR
    }

    /// The lowest and the highest of all runs.
    #[must_use]
    pub fn range(&self) -> (f64, f64) {
        let start = (f64::INFINITY, f64::NEG_INFINITY);
        self.values.iter().fold(start, |(min, max), value| (min.min(*value), max.max(*value)))
    }

    /// One line of the output.
    #[must_use]
    pub fn line(&self) -> String {
        let Budget { name, unit, hard } = self.budget;
        let (min, max) = self.range();
        // The word at the end is what the eye looks for
        let (median, runs, state) = (self.median(), self.values.len(), if self.is_over() { "OVER" } else { "ok" });
        format!("{name}: {median:.3} {unit} (min {min:.3}, max {max:.3}, {runs} runs); hard {hard} {unit}: {state}")
    }
}

/// The names of the measurements over their hard limit.
#[must_use]
pub fn over(all: &[Measured]) -> Vec<String> {
    all.iter().filter(|measured| measured.is_over()).map(|measured| measured.budget.name.to_owned()).collect()
}

// ── running ──────────────────────────────────────────────────────────────────────────────────────

/// `[scenario…] [--runs n] [--idle seconds] [--strict]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub scenarios: Vec<String>,
    /// Of each measurement; the start is measured in ten.
    pub runs: usize,
    /// How long CPU time is counted.
    pub idle: Duration,
    /// Over a hard limit is a failure. Without it, only on macOS: elsewhere the numbers are recorded.
    pub strict: bool,
    /// More runs near a limit. Without them it is quicker and proves less.
    pub may_repeat: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        // The defaults of ARCHITECTURE §16.3
        let mut options = Self {
            scenarios: Vec::new(),
            runs: 3,
            idle: Duration::from_secs(30),
            strict: cfg!(target_os = "macos"),
            may_repeat: true,
        };
        let mut args = args.iter();
        // Names and flags in any order
        while let Some(arg) = args.next() {
            let mut number = || args.next().and_then(|value| value.parse::<usize>().ok()).filter(|value| *value > 0);
            match arg.as_str() {
                "--runs" => options.runs = number().ok_or("--runs needs a number")?,
                "--idle" => options.idle = Duration::from_secs(number().ok_or("--idle needs seconds")? as u64),
                "--strict" => options.strict = true,
                name if SCENARIOS.contains(&name) => options.scenarios.push(name.to_owned()),
                _ => return Err(format!("resource: unknown {arg}; there are {}", SCENARIOS.join(", "))),
            }
        }
        // Everything, when nothing was chosen
        if options.scenarios.is_empty() {
            options.scenarios = SCENARIOS.map(str::to_owned).to_vec();
        }
        Ok(options)
    }
}

/// The program, started without a control channel and with a data folder of its own.
pub struct Bench<'a> {
    pub program: &'a Path,
    /// For data folders and the copy of the document.
    pub work: &'a Path,
    pub document: &'a Path,
    pub options: &'a Options,
}

/// Ends the app whatever happens to the measurement.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // The engine ends when its pipe does
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

impl Bench<'_> {
    fn spawn(&self, run: usize, args: &[&Path]) -> Result<Running, String> {
        let data = self.work.join(format!("data-{run}"));
        // As new as after an install
        if data.exists() {
            std::fs::remove_dir_all(&data).map_err(|error| error.to_string())?;
        }
        std::fs::create_dir_all(&data).map_err(|error| error.to_string())?;
        // Without a token the control channel stays off
        let mut command = Command::new(self.program);
        command.args(args).env("VIEWDOCS_DATA_DIR", &data).env_remove("VIEWDOCS_CONTROL_TOKEN");
        command.spawn().map(Running).map_err(|error| format!("{}: {error}", self.program.display()))
    }

    /// From the start until the first frame was shown and the app has ended: a little more than the start alone.
    fn start(&self, run: usize) -> Result<f64, String> {
        let start = Instant::now();
        let mut running = self.spawn(run, &[Path::new("--smoke-exit")])?;
        let status = running.0.wait().map_err(|error| error.to_string())?;
        // A window that failed is quick as well
        if status.success() { Ok(start.elapsed().as_secs_f64()) } else { Err(format!("the app ended with {status}")) }
    }

    /// Memory after a rest, then the share of one CPU core that is used while nothing happens.
    fn idle(&self, run: usize, args: &[&Path]) -> Result<[f64; 2], String> {
        // Both are read from the same start
        let running = self.spawn(run, args)?;
        std::thread::sleep(REST);
        let (before, start) = (usage(running.0.id())?, Instant::now());
        // The engine is part of the sum
        if before.processes < 2 {
            return Err("the engine process is not there".to_owned());
        }
        std::thread::sleep(self.options.idle);
        let after = usage(running.0.id())?;
        let share = (after.cpu_seconds - before.cpu_seconds) / start.elapsed().as_secs_f64();
        Ok([before.memory_mb, share * 100.0])
    }

    /// Runs one scenario as often as it needs. Each budget gets the value at its place in the answer of `once`.
    fn repeat<const N: usize>(
        &self,
        budgets: [Budget; N],
        runs: usize,
        once: impl Fn(usize) -> Result<[f64; N], String>,
    ) -> Result<Vec<Measured>, String> {
        let mut all = budgets.map(|budget| Measured { budget, values: Vec::new() });
        let mut wanted = runs;
        let mut run = 0;
        while run < wanted {
            // One value for each budget
            for (measured, value) in all.iter_mut().zip(once(run)?) {
                measured.values.push(value);
            }
            run += 1;
            // Once: too near to tell with so few
            if run == runs && self.options.may_repeat && all.iter().any(Measured::is_near) {
                wanted += MORE_RUNS;
            }
        }
        Ok(all.to_vec())
    }

    /// One of the scenarios this program can be measured in from outside.
    pub fn measure(&self, scenario: &str) -> Result<Vec<Measured>, String> {
        // What is shipped is measured by `size`, what needs clicks by `closed`
        let runs = self.options.runs;
        match scenario {
            // A short time varies more
            "start" => self.repeat([START], runs.max(10), |run| self.start(run).map(|seconds| [seconds])),
            "idle-home" => self.repeat([R0, R0_CPU], runs, |run| self.idle(run, &[])),
            "idle-doc" => self.repeat([R1, R1_CPU], runs, |run| self.idle(run, &[self.document])),
            _ => Err(format!("resource: {scenario} is not measured here")),
        }
    }
}

/// The numbers that the end-to-end client wrote for `closed`: `R2 210.5` per line, one of each for each run.
#[must_use]
pub fn closed(text: &str) -> Vec<Measured> {
    let numbers = |state: &str| {
        let words = text.lines().filter_map(|line| line.split_once(' '));
        words.filter(|(name, _)| *name == state).filter_map(|(_, number)| number.trim().parse().ok()).collect()
    };
    // A state without a number is over its limit: nothing was proven
    [("R2", R2), ("R3", R3), ("R4", R4)].map(|(name, budget)| Measured { budget, values: numbers(name) }).to_vec()
}

/// The bytes of a file or of everything in a folder.
pub fn bytes(path: &Path) -> std::io::Result<u64> {
    let data = std::fs::metadata(path)?;
    if !data.is_dir() {
        return Ok(data.len());
    }
    // Folders themselves count as nothing
    std::fs::read_dir(path)?.map(|entry| bytes(&entry?.path())).sum()
}

/// The program and the fonts beside it.
pub fn size(program: &Path, fonts: &Path) -> Result<Measured, String> {
    let sum = bytes(program).and_then(|program| Ok(program + bytes(fonts)?)).map_err(|error| error.to_string())?;
    Ok(Measured { budget: SIZE, values: vec![sum as f64 / MB] })
}
