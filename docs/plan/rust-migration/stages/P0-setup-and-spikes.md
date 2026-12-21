# P0 · Setup, spikes and the oracle export

**Goal:** the workspace builds with its own checks. The five risky parts are proven before any feature code: the engine
process, pixel-exact textures, matching engine pixels, the control channel, the look and footprint of the shell. `$SRC` is exported once into fixtures, so
every later test has real expected values.

**Paths:** `$SRC` paths are from the repo root. Run `$SRC` only in its own worktree (WORKFLOW §2).

Spike code lives in `spikes/<name>/`, outside the workspace members, and P10-07 deletes it. A spike's "tests" are its
measurement harness; its Evaluate list is the bar. A spike that misses its bar after the fix round is a gap (WORKFLOW §8):
the owner chooses between the 2 options in the gap report, and the steps that depend on it wait.

## Steps

### P0-01 · Branch, plan committed, workspace, crate skeletons, `xtask`, CI

Port from: `tools/{check-trace,check-assets}.mjs`; `$SX` `xtask/` for the design (README Q1) · Target: workspace root,
`xtask/`, `.github/workflows/rust.yml`

**Implement**
1. Branch and plan: already done (`rust_migrate` from `main` @ `7ee47e8`, plan committed in `3911888`). Check
   `git merge-base --is-ancestor 7ee47e8 HEAD`.
2. Root `.gitignore`: add `/target`.
3. Root `Cargo.toml` workspace with the crates of ARCHITECTURE Appendix A as empty crates (`publish = false`,
   `[lints] workspace = true`, no debug info for dependencies: the disk is small); `rust-toolchain.toml` (stable,
   pinned); `clippy.toml`; `rustfmt.toml`; `deny.toml`.
4. `xtask`: `ci` (fmt, clippy `-D warnings`, `layers`, `comments`, `ui-rule`, `i18n`, `assets`, nextest, release build
   has no `vd-control`), `layers` (from `cargo metadata`, ARCHITECTURE §5), `trace` (port of `tools/check-trace.mjs` for
   the desktop-scope ids; reports only until P8), `clean` (old `target/` folders).
5. `.github/workflows/rust.yml`: `cargo xtask ci` on macOS, Windows and Ubuntu (the repo has no workflow today).
6. `apps/viewdocs` opens an empty eframe window and exits 0 on `--smoke-exit`.
7. `CLAUDE.md`: the line "Read `docs/convention.md` … and `docs/architect.md` …" becomes "Rust code: follow
   `docs/plan/rust-migration/README.md` and `WORKFLOW.md` only. TypeScript code: read `docs/convention.md` and
   `docs/architect.md` first"; "Before finishing" names `cargo xtask ci` for Rust. Then `cp CLAUDE.md AGENTS.md`.

**Test** · `cargo nextest run -p xtask`
1. Write: `layers` fails on a fixture edge `vd-engine-base → egui` and on `vd-feature-view → vd-engine`; passes on an
   allowed edge.
2. Write: a binary test that `viewdocs --smoke-exit` exits 0.

**Evaluate**
1. `cargo xtask ci` → exit 0 on this Mac.
2. Red check: add the edge `vd-engine-base → egui` in a scratch commit → `cargo xtask layers` names it → revert → green.
3. `cargo xtask trace` → lists 402 missing ids.
4. `cargo run -p viewdocs -- --smoke-exit; echo $?` → `0`.
5. `pnpm check` gives the same result as on `main`.
6. `cmp CLAUDE.md AGENTS.md` → no output.

### P0-02 · Spike A: engine process, bitmap channel, kill, restart

Port from: `apps/desktop/src/main/{engine-process,restart-policy}.ts`, `apps/desktop/src/engine/{boot,host}.ts`; ADR
0020, 0026, 0027; `apps/desktop/e2e/calls.mjs` · Target: `spikes/a-engine-process/` + `REPORT.md`

**Implement**
1. A child `viewdocs --engine-host` over stdin/stdout with length-prefixed frames (request, response, cancel).
2. A fake engine that returns RGBA bitmaps of 13 and 19 MiB (a retina page).
3. Variant B: pixels through a mapped temp file.
4. Kill of a child stuck in a loop; restart delays 0 / 500 / 2000 ms; give up at the 4th exit within 60 s.
5. A panic in the child and `std::process::abort` both end as "child exited" in the parent.

**Test** · `cargo run --release --manifest-path spikes/a-engine-process/Cargo.toml -- --measure`
1. Write the `--measure` harness: small round trip p95, 19 MiB transfer time for both variants, kill latency, 20 runs
   with a child count after each.
2. Run `pnpm bench:calls:retina` in the `$SRC` worktree for the same page; record its wait.

**Evaluate**
1. Small request p95 `< 1 ms`.
2. 19 MiB transfer ≤ the `$SRC` `bench:calls:retina` wait.
3. A stuck child is killed within 100 ms of the decision.
4. `pgrep -f engine-host` after 20 runs → nothing.
5. `REPORT.md` recommends pipe or shared memory with the numbers; ARCHITECTURE §10 updated.

### P0-03 · Spike B: pixel-exact textures at 1×, 2×, 1.5×; smooth scrolling; tiles

Port from: `docs/architect.md` §7.2, `packages/core/src/features/paged-view/`,
`packages/ui-dom/src/viewers/{bitmap-canvas,page-frame}.tsx`, `apps/desktop/e2e/specs/{14-sharpness,17-fractional-scale}.spec.mjs`
· Target: `spikes/b-pixels/` + `REPORT.md`

**Implement**
1. An egui window showing a 1-pixel checkerboard and a page of 1-pixel lines as textures (`NEAREST`, no mipmaps), drawn
   at size px ÷ `pixels_per_point` at device-pixel-snapped positions.
2. A continuous list of 200 cached page textures, scrolled.
3. A 4× zoom tile mosaic over a stretched base.

**Test** · `cargo run --release --manifest-path spikes/b-pixels/Cargo.toml -- --measure --scale <1|2|1.5>`
1. Write the harness: framebuffer read-back vs the source bitmap; scripted scroll frame times; seam check; idle frame
   count.

**Evaluate**
1. At 1×, 2× and 1.5×: `0` differing pixels.
2. Scroll p95 frame time `< 16.7 ms`.
3. No seams between tiles.
4. Untouched window draws 0 frames in 10 s.

### P0-04 · Spike C: fonts + raster + scene draw like `$SRC`; the maths source

Port from: `packages/engine-ts/src/{fonts,raster,scene}/`, `color.ts` · Target: `spikes/c-engine-slice/` + `REPORT.md`

**Implement**
1. Port the minimum of `fonts`, `raster`, `scene`, `color` to draw the 3 scenes of P0-07 `--scenes`.
2. Run `sin cos tan atan2 exp ln pow` over 100,000 arguments taken from real scenes against V8, for `std` and for `libm`;
   compare the pixels both give.

**Test** · `cargo test --manifest-path spikes/c-engine-slice/Cargo.toml --release`
1. Write: the 3 scenes against `fixtures/oracle/scenes/*` with the D5 compare, at scales 1 and 2.
2. Write the timing run (median of 10) against `$SRC` in Node on the same machine.

**Evaluate**
1. The 3 scenes meet the D5 bar at scales 1 and 2.
2. Rust time per scene ≤ `$SRC`.
3. `REPORT.md` names one maths source with its mismatch counts; ARCHITECTURE §17.3 updated.

### P0-05 · Spike D: control channel drives egui by `$SRC` test ids, reads pixels, drops files

Port from: `apps/desktop/e2e/lib/{harness,visual}.mjs`; `$SX` `crates/{control,e2e-client}` for the design · Target:
`spikes/d-control/` + `REPORT.md`

**Implement**
1. Control server (ARCHITECTURE §17.4) in a small egui app: AccessKit `author_id` = test id; find, click, key, text,
   drop files, read a pixel, screenshot, run a command, settled signal. Behind feature `e2e`.
2. A Rust client with `wait_for` on settled or a condition.
3. A fake UI with the test ids of `[F-DESK-01]`, `[F-DESK-02]`, `[F-DESK-24]`.

**Test** · `cargo test --manifest-path spikes/d-control/Cargo.toml --features e2e`
1. Port the 3 `$SRC` cases with their test ids and expected values.
2. Write: a drop of 2 real files reaches the app with their paths; `ui.pixelAt` equals the framebuffer.

**Evaluate**
1. 20 runs in a loop → `20/20`; `grep -rn sleep spikes/d-control` → none.
2. The drop and pixel tests pass.
3. Release build without `e2e`: `nm` shows no control symbols.

### P0-06 · `$SRC` baselines: perf, real v1.0 settings, data folder, E2E run

Port from: `apps/desktop/package.json` scripts, `apps/desktop/src/main/main.ts`, `packages/node/src/key-value-store.ts` ·
Target: `fixtures/{perf,data}/`, `fixtures/src-e2e-baseline.md`, each with a `README.md`

**Implement**
1. Perf in the `$SRC` worktree: `pnpm bench:startup 5`, `bench:calls`, `bench:calls:retina`, `bench:perf`,
   `bench:engine 5`, `bench:interact`, `bench:show 5` → medians in `fixtures/perf/mac-primary.json`.
2. Settings: run `$SRC` with `--e2e` and `VIEWDOCS_DATA_DIR` set to an empty folder (without `--e2e` the variable is
   ignored and the owner's real folder opens); change every view preference; open 6 corpus files; quit; copy
   `settings.json` to `fixtures/data/v1.0/dev/`. From the installed v1.0 app too if it is on this machine, into
   `fixtures/data/v1.0/packaged/`; never copy the owner's own recents.
3. Record the data folder path of a packaged app (`ViewDocs`) and of a dev run (`@viewdocs/desktop`).
4. `pnpm e2e` twice; record each case's result in `fixtures/src-e2e-baseline.md`.
5. Resources: R1 of ARCHITECTURE §16.3 with the sampler of `long-soak.mjs` (3 runs), and the size on disk of the
   installed v1.0 app (or `pnpm dist`), into `fixtures/perf/mac-primary.json`.

**Test** · `bash fixtures/check.sh`
1. Write `check.sh`: each file exists; the settings file is a JSON object whose key `settings.json` holds a JSON
   **string** (ARCHITECTURE §13); the baseline lists 185 cases.

**Evaluate**
1. `bash fixtures/check.sh` → exit 0.
2. `grep -r "$HOME" fixtures` → empty.
3. Each `README.md` names the command that produced its files.

### P0-07 · Corpus and oracle export

Port from: `packages/engine-ts/test/fixtures/*.ts` and the inline builders in the tests;
`apps/desktop/e2e/{make-fixtures,make-perf-fixtures,make-show-fixture,make-indexing-fixture}.mjs`,
`apps/desktop/e2e/lib/fixtures.mjs` · Target: `fixtures/{corpus,oracle}/` + `README.md`

**Implement**
1. Corpus: write the bytes of every document the `$SRC` engine tests and E2E runs build into
   `fixtures/corpus/<kind>/<name>` with `MANIFEST.md` (builder, what it covers). Exported once, then frozen (random
   salts for encrypted files).
2. Oracle: `fixtures/oracle/export.ts` (ARCHITECTURE §17.3) reads only the frozen corpus, with a fixed clock
   (`2026-01-15T12:00:00Z`).
3. `--scenes`: 13 fixed scenes (3 for P0-04, one per scene item kind).
4. `--units`: expected values of the JS number helpers (`Math.round`, `toFixed`, `String(n)`, `|0` over negative halves,
   2^31, 1e21, NaN).

**Test** · `bash fixtures/oracle/check.sh`
1. Write `check.sh`: every corpus file has an oracle folder or a typed error; a second export into a temp folder is
   byte-identical (`diff -r`).

**Evaluate**
1. `check.sh` → exit 0.
2. `grep -rn "/Users/" fixtures/corpus fixtures/oracle` → empty.
3. `du -sh fixtures/corpus fixtures/oracle` reported. Over 300 MB: a gap — the owner chooses Git LFS or fewer pixel files.

### P0-08 · Spike E: look and footprint of an `egui` shell

Port from: `docs/design/viewdocs-design-system.html`, `apps/desktop/e2e/long-soak.mjs` (sampler) · Target:
`spikes/e-shell/` + `REPORT.md`

**Implement**
1. A window 1280×828 with the Word screen chrome (top bar, sidebar, document tabs, status bar, one menu, one dialog) and
   one page texture, light and dark, covering every row of ARCHITECTURE §21.3.
2. Variants: wgpu with defaults; wgpu with RS7 settings; glow. UI font: system (mapped) and bundled Inter.
3. A scripted cycle: idle, upload 20 page textures of 13 MiB, drop them, idle.

**Test** · `cargo run --release --manifest-path spikes/e-shell/Cargo.toml -- --measure`
1. Write the harness: footprint at idle, with textures and 30 s after the drop; frames in 10 s idle; start → first
   frame; stripped binary size; screenshots. Its control: a run that keeps the textures must show the higher footprint.

**Evaluate**
1. One variant: idle footprint + 39 MB (the `$SRC` engine) ≤ 131 MB; after the drop ≤ idle + 20 MB; 0 idle frames.
2. `REPORT.md`: the table per variant, side-by-side with `word-single.{light,dark}.png`, the chosen backend, RS7 values
   and font, and every §21.3 row as met or not. ARCHITECTURE §16.3 goals updated.

## Phase gate

- [ ] README Q2 answered; if yes, `rust.yml` green on 3 OSes (run URL in `results/P0-gate.md`).
- [ ] 5 spike reports with numbers, each passed or decided by the owner. Pipe or shared memory, and the maths source,
  are written in ARCHITECTURE §10 and §17.3.
- [ ] `fixtures/{corpus,oracle,perf,data}` and the `$SRC` E2E baseline are committed.
