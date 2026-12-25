<p align="center">
  <img src="docs/images/hero.png" alt="ViewDocs: Open it. Read it. Never change it. The dark window shows a presentation with its slides on the left and its notes below." width="900">
</p>

<h1 align="center">ViewDocs (Rust)</h1>

<p align="center"><b>Read Word, Excel, PowerPoint, PDF, vector and design files in one app that never changes them</b></p>

<p align="center">
  <img alt="Version: 2.0.0, in development" src="https://img.shields.io/badge/version-2.0.0%20in%20development-orange">
  <img alt="Rust 1.100" src="https://img.shields.io/badge/rust-1.100-b7410e">
  <img alt="Windows: tested" src="https://img.shields.io/badge/Windows-tested-2ea44f">
  <img alt="macOS: partly working" src="https://img.shields.io/badge/macOS-partly%20working-yellow">
</p>

<p align="center">
  <a href="#features">Features</a> · <a href="#resource-use">Resource use</a> · <a href="#clone-and-build">Build it</a> · <a href="#test-and-check">Test it</a> · <a href="#status">Status</a>
</p>

ViewDocs opens documents to **read** them. It draws the pages itself: no Office, no browser and no internet connection is
needed. This branch (`rust_migrate`) rebuilds the Electron desktop app v1.0 as one native Rust program of 35 MB with its fonts.

> [!IMPORTANT]
> **There is no release yet; you build it yourself.** It is tested on Windows. On macOS it runs, but the **Open file** button,
> copying, opening links and the menu bar do not work yet: open files [from the command line](#clone-and-build) there.
> Linux is not tested.

## Features

### Six kinds of documents

<p align="center">
  <img src="docs/images/kinds.png" alt="The same window with a Word document, an Excel workbook, a PowerPoint presentation, a PDF, a VectorCraft drawing and a FigCraft design" width="900">
</p>

| | Kind | File endings |
|---|---|---|
| <img src="docs/images/icons/file.svg" width="20" height="20" alt=""> | **Word and text** | `docx` `docm` `dotx` `dotm` `doc` `dot` `rtf` `odt` `html` `htm` `md` `txt` |
| <img src="docs/images/icons/sheet.svg" width="20" height="20" alt=""> | **Excel** | `xlsx` `xlsm` `xltx` `xlsb` `xls` `ods` `csv` `tsv` |
| <img src="docs/images/icons/slides.svg" width="20" height="20" alt=""> | **PowerPoint** | `pptx` `ppsx` `potx` (not `ppt` and `odp`: the app says so) |
| <img src="docs/images/icons/pdf.svg" width="20" height="20" alt=""> | **PDF** | `pdf` |
| <img src="docs/images/icons/vector.svg" width="20" height="20" alt=""> | **Vector** | `vectorcraft` `drawcraft` |
| <img src="docs/images/icons/design.svg" width="20" height="20" alt=""> | **Design** | `figcraft`, and `fig` from Figma |

Files over 512 MB are refused; over 100 MB the app asks first.

### Find and read

<p align="center">
  <img src="docs/images/search.png" alt="The search over all open documents: the word customer is found in the notes of a slide" width="900">
</p>

| | What | How |
|---|---|---|
| <img src="docs/images/icons/search.svg" width="20" height="20" alt=""> | **Search** | in one document, or in the text of all open ones, with commands and recent files in the same place |
| <img src="docs/images/icons/list.svg" width="20" height="20" alt=""> | **Outline and thumbnails** | jump to a heading or a page |
| <img src="docs/images/icons/layout.svg" width="20" height="20" alt=""> | **Page layout** | continuous, one page or two pages; white, dark or sepia paper |
| <img src="docs/images/icons/sheet.svg" width="20" height="20" alt=""> | **Sheets** | the value and the formula of a cell; sum, average and count of a selection |
| <img src="docs/images/icons/play.svg" width="20" height="20" alt=""> | **Slide show** | with transitions, notes and an overview of all slides; sound and video open in the player of the system (Windows) |
| <img src="docs/images/icons/theme.svg" width="20" height="20" alt=""> | **Light and dark** | one click in the **⋯** menu |

<details>
<summary><b>Keyboard shortcuts</b></summary>
<br>

On a Mac, <kbd>⌘</kbd> works like <kbd>Ctrl</kbd>.

| Keys | What they do |
|---|---|
| <kbd>Ctrl</kbd> <kbd>O</kbd> · <kbd>Ctrl</kbd> <kbd>W</kbd> · <kbd>Ctrl</kbd> <kbd>Tab</kbd> | open a file · close the tab · next tab |
| <kbd>Ctrl</kbd> <kbd>F</kbd> · <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>F</kbd> | search this document · all open documents |
| <kbd>Ctrl</kbd> <kbd>K</kbd> | search commands, documents and text |
| <kbd>Ctrl</kbd> <kbd>G</kbd> | go to a page, slide or cell |
| <kbd>Ctrl</kbd> <kbd>+</kbd> · <kbd>Ctrl</kbd> <kbd>−</kbd> · <kbd>Ctrl</kbd> <kbd>0</kbd> | zoom in · zoom out · actual size |
| <kbd>Ctrl</kbd> <kbd>1</kbd> · <kbd>Ctrl</kbd> <kbd>2</kbd> | fit the width · fit the page |
| <kbd>F4</kbd> · <kbd>F5</kbd> · <kbd>F11</kbd> | sidebar · start the slide show · full screen |

</details>

### Safe with files from strangers

<p align="center">
  <img src="docs/images/safety.png" alt="View only, two processes, nothing in a document runs, and links ask first" width="900">
</p>

The window and the engine that reads documents are separate processes. A broken document can only stop the engine, and the app
starts it again. The engine gets the bytes of a file, never its path. File names, contents and passwords stay out of the log.

### Light and dark

<p align="center">
  <img src="docs/images/themes.png" alt="A Word document with its outline, half in the light look and half in the dark look" width="900">
</p>

<details>
<summary><b>More screenshots</b></summary>
<br>

Click a picture to enlarge it.

<table>
  <tr>
    <td width="50%" valign="top"><b>Home with recent files</b><br><a href="docs/images/home.png"><img src="docs/images/home.png" alt="Home with recent files"></a></td>
    <td width="50%" valign="top"><b>Search in a document</b><br><a href="docs/images/find.png"><img src="docs/images/find.png" alt="Search in a document"></a></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>Excel</b><br><a href="docs/images/sheet.png"><img src="docs/images/sheet.png" alt="An Excel workbook"></a></td>
    <td width="50%" valign="top"><b>All slides</b><br><a href="docs/images/slide-grid.png"><img src="docs/images/slide-grid.png" alt="The overview of all slides"></a></td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>PDF</b><br><a href="docs/images/pdf.png"><img src="docs/images/pdf.png" alt="A PDF with thumbnails"></a></td>
    <td width="50%"></td>
  </tr>
</table>

</details>

<sub>The windows are the real Rust app on macOS with the test documents of this repository.</sub>

## Resource use

<p align="center">
  <img src="docs/images/stats.png" alt="0.27 s to start and close again, 80 MB of memory with one document open, 35 MB on disk, 0 of 29 engine steps slower than v1.0" width="900">
</p>

<details>
<summary><b>All measurements</b></summary>
<br>

Release build, measured on December 25, 2026. **Mac:** M1, macOS 27.3. **Windows:** Core i7-12700H, Windows 11. The app and its
engine process are counted together.

| What | Mac | v1.0, Mac | Windows | v1.0, Windows |
|---|---:|---:|---:|---:|
| Start to the home screen, and closed again | **0.27 s** | 0.42 s ¹ | **0.32 s** | 0.53 s ¹ |
| Memory: home screen | **71 MB** | 131 MB | **69 MB** | 164 MB |
| Memory: one document | **80 MB** | 234 MB | **127 MB** | 391 MB |
| Memory: reading, two documents | 201 MB ² | 346 MB | 157 MB | – |
| Memory: four documents | 391 MB ² | 964 MB | 403 MB | – |
| CPU while idle, home screen | 0.33 % (0 to 1.13) | 0.07 % | 0.20 % (0.10 to 1.63) | 0.15 % |
| Size on disk | **35 MB** | 263 MB | **36 MB** | – |

¹ Start only. ² From two runs; a third one timed out.

| Engine, on the Mac | This version | v1.0 |
|---|---:|---:|
| Open a Word file of 177 pages | **55 ms** | 123 ms |
| Draw its first page | **8.9 ms** | 18.4 ms |
| Draw a slide | **4.4 ms** | 17.2 ms |
| Open a small workbook | **0.3 ms** | 2.9 ms |

No engine step is slower than in v1.0: all 29 compared on Windows, 27 on the Mac, where v1.0 has no numbers for reading the fonts.

**Not reached yet:** the idle CPU is over our limit of 0.07 % on both systems, though it varies a lot between runs. On Windows, a jump
to row 199,990 of a sheet takes 18.8 ms, v1.0 needs 16. After two hours of use on Windows, the app and engine keep 23.5 MB more than
at the start. Details: [speed](docs/plan/rust-migration/results/P10-01.md), [long use](docs/plan/rust-migration/results/P10-02.md).

</details>

**Measure it yourself:**

```sh
cargo xtask bench --quick   # a first look, about 1.5 minutes after the build
cargo xtask bench           # the full measurement, 10 to 20 minutes
```

It prints each number at once and writes all of them to `target/bench/report.md`, with the system and the commit.

<details>
<summary><b>How to measure well, and what the numbers mean</b></summary>
<br>

`--quick` makes one short run of each measurement, without the long memory test: not for a decision. `--strict` makes the command
fail when a number is over its limit.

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
| R2 reading, two documents: memory | two documents are open and read | 346 MB |
| R3 load, four documents: memory | four documents are open at once | 964 MB |
| R4 all closed, minus R0: memory | what is left after 18 documents were read and closed; high means a leak | 60 MB |
| size on disk | the program and its fonts | 262.9 MB |

- `OVER` means over the limit, which is what v1.0 needed on a Mac.
- **CPU** is the share of one core while nobody touches the app: 30 s long, 10 s with `--quick`. It is a small number, so
  it varies a lot; look at the lowest and the highest run too.
- **Memory** on Windows is the private part, which the Task Manager shows as "Memory". The "working set" of other tools
  also counts what Windows shares between programs, and is about 100 MB more.
- Near a limit the full measurement adds 7 runs by itself, which is why its time varies.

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

</details>

## Requirements

| Needed for | What | How to get it |
|---|---|---|
| Running | Windows 10 or newer, 64 bit; or macOS with the limits above (tried on macOS 27.3, Apple silicon) | |
| Building | Rust through rustup; the right version (1.100) is installed by itself | [rustup.rs](https://rustup.rs) |
| Building on Windows | "Desktop development with C++" of the Visual Studio Build Tools | [visualstudio.microsoft.com](https://visualstudio.microsoft.com/downloads/) |
| Building on macOS | Xcode command line tools | `xcode-select --install` |

The first build downloads its libraries, so it needs an internet connection and several gigabytes of free disk space.

## Clone and build

```sh
git clone -b rust_migrate https://github.com/sun1211/viewdocs.git
cd viewdocs
cargo run --release -p viewdocs                           # the home screen
cargo run --release -p viewdocs -- "/path/to/report.docx" # opens a file
```

The first build takes several minutes, later ones seconds. The program is then `target/release/viewdocs`.

**Your settings:** a release build uses your real `ViewDocs` data folder, the same one as v1.0. To try things out without touching
it, leave out `--release` and choose another folder; only such a build looks at this variable.

```sh
VIEWDOCS_DATA_DIR=/tmp/viewdocs-try cargo run -p viewdocs                        # macOS
```

```powershell
$env:VIEWDOCS_DATA_DIR = "$env:TEMP\viewdocs-try"; cargo run -p viewdocs         # Windows
```

## Test and check

```sh
cargo xtask ci       # format, lint, rules, all code tests, release check. Must pass before every commit
cargo xtask e2e      # the real app in a real window
cargo xtask visual   # pictures of the app beside those of v1.0: target/visual/sheet.html
```

`ci` needs [`cargo-nextest`](https://nexte.st): `cargo install cargo-nextest --locked`.

**Leave mouse, keyboard and screen lock alone while window tests run.** They write
[`E2E-REPORT.md`](apps/viewdocs/tests/e2e/E2E-REPORT.md); after a partial run, restore that file instead of committing it.

<details>
<summary><b>Run only some window tests</b></summary>
<br>

The same option may come more than once:

```sh
cargo xtask e2e --spec 07-keyboard              # one group
cargo xtask e2e --grep "F-DESK-112" --repeat 3  # one test, three times
cargo xtask e2e --scale 1.5                     # at another screen scale
```

</details>

<details>
<summary><b>All commands</b></summary>
<br>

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

</details>

<details>
<summary><b>When something goes wrong</b></summary>
<br>

| What you see | Why, and what to do |
|---|---|
| `timeout: a frame` | the PC was locked or the window could not draw. Unlock it and run again |
| `no such command: nextest` | `cargo install cargo-nextest --locked` |
| `SLOWER` or `OVER` only once | run it again on a quiet PC, then compare old and new one after the other |
| The disk is full | look into `target/` first and delete what you do not need, or `cargo clean --release` |
| Strange errors after switching between two checkouts | give each its own build folder with `CARGO_TARGET_DIR` |
| "Access denied" while building | the app is still running from the build folder; close it |
| **Open file** does nothing on a Mac | not made yet; give the file on the command line |

</details>

## Where things are

| Folder | What it holds |
|---|---|
| `apps/viewdocs` | the Rust app and its window tests |
| `engine/` | reads and draws documents: `office`, `pdf`, `vector`, `design` |
| `features/` | one folder for each thing the user can do: find, outline, sheet, slide show … |
| `crates/` | `kernel` (commands, state), `shell` and `ui-kit` (window, controls), `platform` (files, clipboard, system) |
| `libs/` | rules without a window or a system: formats, page layout, search |
| `tools/vd-dev` | reads a document on the command line: `info`, `text`, `png`, `sheet`, `find`, `bench`, `digest` |
| `xtask/` | the project's own check and measuring commands |
| `fixtures/` | example documents, results of v1.0, limits |
| `apps/desktop`, `packages` | the Electron version that this one replaces |
| `apps/mobile`, `apps/vscode` | [the mobile app](apps/mobile/README.md) and [the VS Code extension](apps/vscode/README.md), both in TypeScript |
| `docs/plan/rust-migration` | [the plan](docs/plan/rust-migration/README.md), [the design](docs/plan/rust-migration/ARCHITECTURE.md) and the record of each step |

The guide to the TypeScript apps is [`docs/README.md`](docs/README.md). Contributing: [`CLAUDE.md`](CLAUDE.md) has the rules,
[`WORKFLOW.md`](docs/plan/rust-migration/WORKFLOW.md) the steps.

## Status

**The Windows app works, but is not released.** It has been tested on one Windows 11 PC.

- **Tested on Windows:** 2,077 automatic tests pass. So do the 211 cases that drive the real app; the comparison of the look with v1.0
  is separate: 38 states differ by more than its limit, and the owner has approved them.
- **Same output as v1.0:** 1,458 example files are read and drawn within the agreed tolerance.
- **On macOS:** it builds, starts, and opens and draws all six kinds. Missing: the file dialog, copying, opening links, sound and
  video, the menu bar, the look of the system, and one window for all files. The full tests have not been run there.
- **Not tested yet:** Linux, and screen readers with a person.
- **Not there yet:** an installer, a signed download and opening files from Finder.
- **Languages:** English only.

Every step: [`STATUS.md`](docs/plan/rust-migration/STATUS.md).

## License

No license has been chosen for this repository yet. Licenses of the included fonts: [`ATTRIBUTION.md`](assets/ATTRIBUTION.md).
