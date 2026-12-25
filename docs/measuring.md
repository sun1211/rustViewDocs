# How to measure ViewDocs, and what the numbers mean

```sh
cargo xtask bench --quick   # a first look, about 1.5 minutes after the build
cargo xtask bench           # the full measurement, 10 to 20 minutes
```

It prints each number at once and writes all of them to `target/bench/report.md`, with the system and the commit.

`--quick` makes one short run of each measurement, without the long memory test: not for a decision. `--strict` makes the command
fail when a number is over its limit.

## Before you measure

What goes wrong most often is the PC, not the app:

1. **Keep the screen unlocked.** A locked PC draws no windows, and the long memory test fails with `timeout: a frame`.
2. **Plug the laptop in** and close heavy programs. A processor that slows down makes every number worse.
3. **Do not build or test** at the same time.
4. **Do not compare numbers of different days.** Measure the old and the new version one after the other. On the PC this
   was written on, the CPU use of the same program at rest was measured between 0.15 % and 0.8 %.

## What is measured

**Engine:** the time in milliseconds of each step from the file to the first page, for five documents in
[`fixtures/perf/engine`](../fixtures/perf/engine). Each number is the median of 5 runs (3 with `--quick`).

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

## Only a part of it

```sh
cargo xtask perf --engine --repeat 9           # only the engine; fails when a step is slower than v1.0
cargo xtask resource start size                # only these: start, idle-home, idle-doc, closed, size
cargo xtask resource idle-doc --runs 5 --idle 60
cargo xtask perf --app                         # only the app: opening, scrolling, zooming in a real window
cargo xtask soak --minutes 120                 # two hours of use: does memory keep growing? Leave the computer alone
cargo run --release -p vd-dev -- bench <folder>   # your own documents
cargo run --release -p vd-dev -- digest <folder>  # one hash per document: the same before and after a change = same output
```
