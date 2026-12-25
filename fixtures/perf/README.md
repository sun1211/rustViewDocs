# v1.0 performance baseline

`mac-primary.json` holds the numbers of v1.0.0 (`7ee47e8`), measured in its own worktree with
`pnpm bench:startup 5`, `bench:calls`, `bench:calls:retina`, `bench:perf`, `bench:engine 5`, `bench:interact`,
`bench:show 5` (logs in `target/vd/P0-06/`), then collected with `python3 fixtures/perf/collect.py`.
R1 comes from the run of `fixtures/data/settings.mjs`.

Limits: both displays used before 2026-12-22 were 1×, and during the settings and E2E runs only the 1080×1920 display
was connected. Retina numbers are a forced scale factor, not a retina screen.

`win-ref.json` is the same for Windows. Linux has no numbers yet: they belong in `linux-ref.json`, from a computer with a
real graphics card. Until then `cargo xtask perf` says so and fails there, instead of comparing with another computer.

Installed size: the app is not installed on this machine, so it is the size of the `pnpm dist` build (arm64).
