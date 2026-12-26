<p align="center">
  <img src="docs/images/hero.png" alt="ViewDocs: Open it. Read it. Never change it. The dark window shows a presentation with its slides on the left and its notes below." width="900">
</p>

<h1 align="center">ViewDocs (Rust)</h1>

<p align="center"><b>Read Word, Excel, PowerPoint, PDF, vector and design files in one app that never changes them</b></p>

<p align="center">
  <img alt="Version: 2.0.0, in development" src="https://img.shields.io/badge/version-2.0.0%20in%20development-orange">
  <img alt="Rust 1.100" src="https://img.shields.io/badge/rust-1.100-b7410e">
  <img alt="Windows: tested" src="https://img.shields.io/badge/Windows-tested-2ea44f">
  <img alt="Linux: tested in a container" src="https://img.shields.io/badge/Linux-tested%20in%20a%20container-yellowgreen">
  <img alt="macOS: partly working" src="https://img.shields.io/badge/macOS-partly%20working-yellow">
</p>

<p align="center">
  <a href="#features">Features</a> · <a href="#resource-use">Resource use</a> · <a href="#clone-and-build">Build it</a> · <a href="#first-start">First start</a> · <a href="#status">Status</a>
</p>

ViewDocs is a desktop app that opens documents to **read** them. It draws the pages itself, so it needs no Office and no internet connection. This
branch rebuilds the earlier Electron version (v1.0) as one native Rust program of 35 MB with its fonts, without a built-in browser.

> [!IMPORTANT]
> **There is no release yet.** You build it yourself. It is tested on Windows, and on Linux in a container with a virtual screen, not yet on a
> real Linux desktop. On macOS it runs, but the **Open file** button, copying, opening
> links and the menu bar do not work yet: open files [from the command line](#clone-and-build) there.

<p align="center">
  <img src="docs/images/flow.png" alt="1. Open a file. 2. Read the pages. 3. Find a word. 4. Show the slides." width="900">
</p>

## Features

### Six kinds of documents

<p align="center">
  <img src="docs/images/kinds.png" alt="Six ViewDocs windows: a Word report, an Excel budget with charts, a PowerPoint chart, a PDF field guide, a VectorCraft poster and a FigCraft app design" width="900">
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
  <img src="docs/images/search.png" alt="The search over all open documents: the word volunteers is found in slides, notes, a report and a workbook" width="900">
</p>

| | View | What it does |
|---|---|---|
| <img src="docs/images/icons/search.svg" width="20" height="20" alt=""> | **Search** | In one document, or in the text of all open ones; commands and recent files are in the same place |
| <img src="docs/images/icons/list.svg" width="20" height="20" alt=""> | **Outline and thumbnails** | Jump to a heading or a page |
| <img src="docs/images/icons/layout.svg" width="20" height="20" alt=""> | **Page layout** | Continuous, one page or two pages; white, dark or sepia paper |
| <img src="docs/images/icons/sheet.svg" width="20" height="20" alt=""> | **Sheets** | The value and the formula of a cell; sum, average and count of a selection |
| <img src="docs/images/icons/play.svg" width="20" height="20" alt=""> | **Slide show** | With transitions, notes and an overview of all slides; sound and video open in the player of the system (Windows) |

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

**Your files are protected:** the app has no way to save or change a document. A separate process reads the files; if a broken one stops it, the app starts it
again. File names, contents and passwords stay out of the log.

### Make it yours

<p align="center">
  <img src="docs/images/themes.png" alt="A Word document with its outline, half in the light look and half in the dark look" width="900">
</p>

Light and dark look, white, dark or sepia paper, and several documents open at once, each in its own tab.

<details>
<summary><b>More screenshots</b></summary>
<br>

The real app with made-up sample documents. Click a picture to enlarge it.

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
    <td width="50%" valign="top"><b>PDF</b><br><a href="docs/images/pdf.png"><img src="docs/images/pdf.png" alt="A PDF with two pages side by side"></a></td>
    <td width="50%" valign="top"><b>Design</b><br><a href="docs/images/design.png"><img src="docs/images/design.png" alt="A FigCraft design with three phone screens"></a></td>
  </tr>
</table>

</details>

<sub>The four steps are drawings; the windows are the real Rust app, run on Linux for these pictures, with made-up sample documents.</sub>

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

The results are in `target/bench/report.md`. Before you compare numbers, read [how to measure well](docs/measuring.md).

## Requirements

| Needed for | What | How to get it |
|---|---|---|
| Running | Windows 10 or newer, 64 bit; or macOS with the limits above (tried on macOS 27.3, Apple silicon); or 64-bit Linux with X11 or Wayland (tried on Ubuntu 24.04). **Open file** and the dark theme of the system need the desktop portal, links need `xdg-open`; most desktops have both | |
| Building | Rust through rustup; the right version (1.100) is installed by itself | [rustup.rs](https://rustup.rs) |
| Building on Windows | "Desktop development with C++" of the Visual Studio Build Tools | [visualstudio.microsoft.com](https://visualstudio.microsoft.com/downloads/) |
| Building on macOS | Xcode command line tools | `xcode-select --install` |
| Building on Linux | A C compiler and the headers of the window system | `sudo apt-get install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev` |

The first build downloads its libraries, so it needs an internet connection and several gigabytes of free disk space.

## Clone and build

```sh
git clone https://github.com/sun1211/rustViewDocs.git
cd rustViewDocs
cargo build --release -p viewdocs
./target/release/viewdocs
```

There is no installer yet; the program runs from the build folder. The first build takes several minutes. On Windows the program is
`.\target\release\viewdocs.exe`.

| Other ways to start | Command |
|---|---|
| Open a file | `./target/release/viewdocs /path/to/report.docx` |
| Try it without touching your ViewDocs settings | `cargo run -p viewdocs` |

The second one is a debug build: slower, and with its own settings folder, `ViewDocs-dev`.

## Test and check

The two you need most:

```sh
cargo xtask ci                         # format, lint, rules and all code tests; must pass before every commit
cargo xtask e2e --spec 07-keyboard     # one group of window tests, drives the real app
```

`ci` needs [`cargo-nextest`](https://nexte.st): `cargo install cargo-nextest --locked`. **Leave mouse, keyboard and screen lock alone while window tests run.** On Linux both need a screen with a window manager;
without one, use a virtual one: `xvfb-run -s "-screen 0 1920x1200x24" sh -c 'openbox & exec cargo xtask ci'`.

<details>
<summary><b>All test, benchmark and check commands</b></summary>
<br>

| What | Command |
|---|---|
| All window tests | `cargo xtask e2e` |
| One window test, several times | `cargo xtask e2e --grep "F-DESK-112" --repeat 3` |
| Window tests at another screen scale | `cargo xtask e2e --scale 1.5` |
| Pictures of the app beside those of v1.0, in `target/visual/sheet.html` | `cargo xtask visual` |
| Pictures of the controls beside the design file | `cargo xtask design` |
| The engine's output for the example documents beside v1.0 | `cargo xtask oracle` |
| Which v1.0 features have a test | `cargo xtask trace` |
| Single rules of `ci` | `cargo xtask layers`, `comments`, `ui-rule`, `i18n` or `assets` |
| Random damaged files (needs `cargo-fuzz`) | `cargo xtask fuzz --time <seconds>` |
| Speed and resource use in one report | `cargo xtask bench` |
| The engine steps beside v1.0 | `cargo xtask perf --engine` |
| Start time, memory, CPU and size | `cargo xtask resource` |
| Hours of use: does memory keep growing? | `cargo xtask soak --minutes 120` |
| The folder that would be installed, in `target/dist` (Windows) ¹ | `cargo xtask dist --dir` |
| The installer ² | `cargo xtask dist` |
| Delete **all of** `target/`, with its reports | `cargo xtask clean` |

¹ Do not start that `viewdocs.exe` to try things: it uses your real settings.<br>
² Needs `cargo install cargo-packager --version 0.11.8 --locked`. A company's virus protection may block the tool behind it (NSIS).

The results of the window tests are in [`E2E-REPORT.md`](apps/viewdocs/tests/e2e/E2E-REPORT.md). After a partial run, restore that file instead of committing it.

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

## First start

1. The home screen opens. Choose **Open file**, or drop files on the window. On a Mac, give the file on the command line; dropping has not been tried there.
2. Each file opens in its own tab. Press <kbd>Ctrl</kbd> <kbd>K</kbd> to search commands, documents and text.
3. Change the look, the page layout and the paper in the **⋯** menu.

A release build keeps its settings in `%APPDATA%\ViewDocs` on Windows, `~/Library/Application Support/ViewDocs` on macOS and `~/.config/ViewDocs` on Linux, the same folder the Electron
version uses. A debug build uses `ViewDocs-dev` beside it; set `VIEWDOCS_DATA_DIR` to give a debug build another one.

## Where things are

| Folder | What it holds |
|---|---|
| `apps/viewdocs` | The Rust app and its window tests |
| `engine/` | Reads and draws documents: `office`, `pdf`, `vector`, `design` |
| `features/` | One folder for each thing the user can do: find, outline, sheet, slide show … |
| `crates/` | `kernel` (commands, state), `shell` and `ui-kit` (window, controls), `platform` (files, clipboard, system) |
| `libs/` | Rules without a window or a system: formats, page layout, search |
| `tools/vd-dev` | Reads a document on the command line: `info`, `text`, `png`, `sheet`, `find`, `bench`, `digest` |
| `xtask/` | The project's own check and measuring commands |
| `fixtures/` | Example documents, results of v1.0, limits |
| `docs/plan/rust-migration` | [The plan](docs/plan/rust-migration/README.md), [the design](docs/plan/rust-migration/ARCHITECTURE.md) and the record of each step |

The TypeScript apps (Electron, mobile and the VS Code extension) are not in the tree any more, only in the history: `git show 7ee47e8:<path>`.
Tests compare with them, so clone the whole history, not `--depth 1`. Contributing: [`CLAUDE.md`](CLAUDE.md) has the rules,
[`WORKFLOW.md`](docs/plan/rust-migration/WORKFLOW.md) the steps.

## Status

**The app works on Windows and Linux, but is not released.** It has been tested on one Windows 11 PC, and on Linux in a container with a
virtual screen, not yet on a real Linux desktop.

- **Tested:** 2,097 automatic tests pass on Linux and 2,086 on Windows, also [on GitHub](https://github.com/sun1211/rustViewDocs/actions).
  All 211 cases that drive the real app pass on both; on Windows they were last run before the Linux work. 1,458 example files are read and
  drawn like in v1.0, within the agreed tolerance. Some states of the window look different from v1.0 by more than the limit: 38 on Windows
  and 32 of the same ones on Linux; the owner has approved them.
- **Not tested yet:** a real Linux desktop, this version on macOS (a test of file watching failed there on GitHub before), and screen readers
  with a person.
- **Known problems:** the app uses more CPU while idle than our limit, and keeps 23.5 MB more memory after two hours of use.
- **Limits on Linux:** on Wayland the app frees memory only at sleep or when the screen is locked, not when it is minimised or idle; on X11 copied text is gone when the app closes, unless a
  clipboard manager runs.
- **Languages:** English only.
- **Not there yet:** an installer and a signed download. On macOS also the file dialog, copying, opening links, sound and video, the menu bar, the look of
  the system, one window for all files, and opening files from Finder.

Details: [status of every step](docs/plan/rust-migration/STATUS.md).

## License

No license has been chosen for this repository yet. Licenses of the included fonts: [`ATTRIBUTION.md`](assets/ATTRIBUTION.md).
