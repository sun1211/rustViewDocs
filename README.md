# ViewDocs

ViewDocs opens documents to **read** them: Word, Excel, PowerPoint, PDF, and vector and design files. It never changes
or saves a file.

This branch (`rust_migrate`) rebuilds the desktop app as one native Rust program, version 2.0.0. The work is not
finished: [`STATUS.md`](docs/plan/rust-migration/STATUS.md) shows every step. The TypeScript apps (desktop v1.0, mobile,
VS Code) are in the same repository; their guide is [`docs/README.md`](docs/README.md).

- [Start the app](#start-the-app)
- [Benchmark: speed, memory, CPU](#benchmark-speed-memory-cpu)
- [Tests and checks](#tests-and-checks)
- [All commands](#all-commands)
- [Where things are](#where-things-are)
- [When something goes wrong](#when-something-goes-wrong)

## Start the app

You need [Rust](https://rustup.rs) (the right version installs itself from `rust-toolchain.toml`) and, on Windows, the
"Desktop development with C++" part of the Visual Studio Build Tools. Run everything from the root of the repository.

```sh
cargo run --release -p viewdocs                      # the home screen
cargo run --release -p viewdocs -- "C:/docs/a.docx"  # opens a file
```

The first build takes several minutes, later ones seconds.

**Settings:** a release build uses your real `ViewDocs` data folder. To try things out without touching it, leave out
`--release` and choose a folder. Only such a build looks at this variable:

```powershell
$env:VIEWDOCS_DATA_DIR = "$env:TEMP\viewdocs-try"; cargo run -p viewdocs
```

**File types**

| Kind | Endings |
|---|---|
| Word and text | `docx` `docm` `dotx` `dotm` `doc` `dot` `rtf` `odt` `html` `htm` `md` `txt` |
| Excel | `xlsx` `xlsm` `xltx` `xlsb` `xls` `ods` `csv` `tsv` |
| PowerPoint | `pptx` `ppsx` `potx` (not `ppt` and `odp`: the app says so) |
| PDF | `pdf` |
| Vector, design | `vectorcraft` `drawcraft` · `figcraft` `fig` |

Files over 512 MB are refused; over 100 MB the app asks first.

## Benchmark: speed, memory, CPU

One command measures how fast documents open and what the app uses:

```sh
cargo xtask bench --quick   # a first look, about 1.5 minutes after the build
cargo xtask bench           # the full measurement, 10 to 20 minutes
```

It prints each number at once and writes all of them to `target/bench/report.md`, with the system and the commit.

| Option | What it does |
|---|---|
| `--quick` | one short run of each measurement, without the long memory test. For a first look, not for a decision |
| `--strict` | the command fails when a number is over its limit. Without it, numbers are only reported |

### Before you measure

What goes wrong most often is the PC, not the app:

1. **Keep the screen unlocked.** A locked PC draws no windows, and the long memory test fails with `timeout: a frame`.
2. **Plug the laptop in** and close heavy programs. A processor that slows down makes every number worse.
3. **Do not build or test** at the same time.
4. **Do not compare numbers of different days.** Measure the old and the new version one after the other. On the PC this
   was written on, the CPU use of the same program at rest was measured between 0.15 % and 0.8 %.

### What is measured

**Engine:** the time in milliseconds of each step from the file to the first page, for five documents in
[`fixtures/perf/engine`](fixtures/perf/engine). Each number is the median of 5 runs (3 with `--quick`).

| Step | Meaning |
|---|---|
| `boot` | read the fonts, and make them known to the engine |
| `open` | read the file, find out what it is, lay out all pages |
| `sizes` | the size of every page |
| `render`, `render2` | draw the first and the second page for a sharp screen at 150 % zoom |
| `content` | the text and links of the first page, for selecting and clicking |
| `thumb` | the small picture in the sidebar |
| `geometry`, `window` | Excel only: rows and columns, then the cells of one screen |

`SLOWER` means slower than v1.0. The numbers of v1.0 are in `fixtures/perf/win-ref.json` (Windows) and
`mac-primary.json` (macOS). They belong to **one certain PC**: on another one, compare two versions of the app instead.

**App:** the real program and its engine process together.

| Line | Meaning | Limit |
|---|---|---:|
| start to the home screen, and closed again | a whole start and end, median of at least 10 | 0.42 s |
| R0 home, idle: memory / CPU | the home screen, 15 s after the start | 131 MB / 0.07 % |
| R1 one document, idle: memory / CPU | a Word file of 4 pages is open | 234 MB / 0.07 % |
| R4 all closed, minus R0: memory | what is left after 18 documents were read and closed; high means a leak | 60 MB |
| size on disk | the program and its fonts | 262.9 MB |

- `OVER` means over the limit, which is what v1.0 needed on a Mac.
- **CPU** is the share of one core while nobody touches the app: 30 s long, 10 s with `--quick`. It is a small number, so
  it varies a lot; look at the lowest and the highest run too.
- **Memory** on Windows is the private part, which the Task Manager shows as "Memory". The "working set" of other tools
  also counts what Windows shares between programs, and is about 100 MB more.
- Near a limit the full measurement adds 7 runs by itself, which is why its time varies.
- `R2` and `R3` of the plan (reading for a long time, many documents) are not measured yet.

### Only a part of it

```sh
cargo xtask perf --engine --repeat 9           # only the engine; fails when a step is slower than v1.0
cargo xtask resource start size                # only these: start, idle-home, idle-doc, closed, size
cargo xtask resource idle-doc --runs 5 --idle 60
cargo xtask perf --app                         # only the app: opening, scrolling, zooming in a real window
cargo xtask soak --minutes 120                 # two hours of use: does memory keep growing? Leave the computer alone
cargo run --release -p vd-dev -- bench <folder>   # your own documents
cargo run --release -p vd-dev -- digest <folder>  # one hash per document: the same before and after a change = same output
```

## Tests and checks

```sh
cargo xtask ci       # format, lint, rules, all code tests, release check. Must pass before every commit
cargo xtask e2e      # the real app in a real window
cargo xtask visual   # pictures of the app beside those of v1.0: target/visual/sheet.html
```

`ci` needs [`cargo-nextest`](https://nexte.st): `cargo install cargo-nextest --locked`.

Window tests can be narrowed down, and the same option may come more than once:

```sh
cargo xtask e2e --spec 07-keyboard              # one group
cargo xtask e2e --grep "F-DESK-112" --repeat 3  # one test, three times
cargo xtask e2e --scale 1.5                     # at another screen scale
```

**Leave mouse, keyboard and screen lock alone while window tests run.** They write
`apps/viewdocs/tests/e2e/E2E-REPORT.md`; after a partial run, restore that file instead of committing it.

## All commands

`cargo xtask <command>`:

| Command | What it does |
|---|---|
| `bench` | speed and resource use in one report |
| `perf --engine` | the engine steps beside v1.0 |
| `resource` | start time, memory, CPU, size |
| `ci` | everything a commit must pass |
| `e2e` | window tests |
| `visual` | pictures beside v1.0 |
| `soak --minutes <n>` | hours of use, with the memory of every minute in `target/soak/samples.tsv` |
| `dist --dir` | the folder that would be installed: `target/dist` (Windows). **Do not start that `viewdocs.exe` to try things: it uses your real settings** |
| `dist` | the installer; needs `cargo install cargo-packager --version 0.11.8 --locked`. A virus protection of a company may block the tool behind it (NSIS) |
| `oracle` | the engine's output for the example documents beside v1.0 |
| `fuzz` | random damaged files, `--time <seconds>`; needs `cargo-fuzz` |
| `layers`, `comments`, `ui-rule`, `i18n`, `assets` | single rules of `ci` |
| `trace` | which v1.0 features have a test |
| `design` | pictures of the controls beside the design file |
| `clean` | deletes **all of** `target/`, including reports and checkouts in it |

## Where things are

| Folder | What is in it |
|---|---|
| `apps/viewdocs` | the program and its window tests |
| `engine/` | reads and draws documents: `office`, `pdf`, `vector`, `design` |
| `features/` | one folder for each thing the user can do: find, outline, sheet, slide show … |
| `crates/` | `kernel` (commands, state), `shell` and `ui-kit` (window, controls), `platform` (files, clipboard, system) |
| `libs/` | rules without a window or a system: formats, page layout, search |
| `tools/vd-dev` | reads a document on the command line: `info`, `text`, `png`, `sheet`, `find`, `bench`, `digest` |
| `xtask/` | the commands above |
| `fixtures/` | example documents, results of v1.0, limits |
| `docs/plan/rust-migration` | plan, [design](docs/plan/rust-migration/ARCHITECTURE.md) and the record of each step |

**Two processes:** the window and the engine run apart. A broken document can only stop the engine, and the app starts it
again. The engine gets the bytes of a file, never its path.

## When something goes wrong

| What you see | Why, and what to do |
|---|---|
| `timeout: a frame` | the PC was locked or the window could not draw. Unlock it and run again |
| `no such command: nextest` | `cargo install cargo-nextest --locked` |
| `SLOWER` or `OVER` only once | run it again on a quiet PC, then compare old and new one after the other |
| The disk is full | look into `target/` first and delete what you do not need, or `cargo clean --release` |
| Strange errors after switching between two checkouts | give each its own build folder with `CARGO_TARGET_DIR` |
| "Access denied" while building | the app is still running from the build folder; close it |

Contributing: [`CLAUDE.md`](CLAUDE.md) has the rules, [`WORKFLOW.md`](docs/plan/rust-migration/WORKFLOW.md) the steps.
