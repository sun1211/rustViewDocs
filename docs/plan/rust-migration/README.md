# Rust migration · ViewDocs v2

Rebuild the ViewDocs desktop app (Electron + React + TypeScript, with the TypeScript document engine) as one native
Rust app with an `egui` UI. v2 does everything the v1.0 desktop app does: the same 6 document kinds, the same engine
output, the same screens, dialogs, shortcuts and settings. Unit tests, the engine oracle, integration tests and E2E
tests (the running app) prove each part. **Mobile and VS Code are not in this plan** (§6).

## 1. How to use this folder

One working session does one step at a time, by itself: **Implement → Test → Evaluate → Close**, with one fix round,
then stop and ask the owner (D12, [`WORKFLOW.md`](WORKFLOW.md)). Sub-agents only as D12 says.

| File | What it holds | When |
|---|---|---|
| [`WORKFLOW.md`](WORKFLOW.md) | the loop and the numbered Implement / Test / Evaluate / Close / Fix / Stop sub-steps | read once per session |
| [`STATUS.md`](STATUS.md) | the only status board: steps, dependencies, machine, risk | `plan.py next`, `plan.py start`, `plan.py set` |
| [`stages/`](stages/) | `P0`…`P10`: per step, the numbered Implement, Test and Evaluate items; shared recipes | `plan.py brief <step>` |
| [`RULES.md`](RULES.md) | owner rules, project rules, engine rules, VERIFY, TESTING | read once per session |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | the design | the sections in a step's "Reads" (printed by `brief`) |
| `tools/test-map.json`, `tools/unit-cases.json` | the owner step of every `$SRC` test case, and every runtime case name | `plan.py cases <step>` |
| `results/<step>.md` | the record of a step: each round's Implement, Test, Evaluate, then Handoff or Gap | `plan.py start` writes it |

**Start:** open a Claude Code session in `viewDocs/` on `rust_migrate` (branched from `main` @ `7ee47e8`) and say: *"Do the next step of the Rust migration: follow
`docs/plan/rust-migration/WORKFLOW.md`."*

## 2. Names

| Name | What | Where |
|---|---|---|
| `$SRC` | the Electron app being ported, v1.0.0; defines the behaviour. Its tests and its engine output (the **oracle**) hold the expected values | `main` @ `7ee47e8`, read-only |
| `$REF` | the Rust engines `$SRC` `engine-ts` was ported from (WordCraft, DeckCraft, GridCraft, PdfCraft, VectorCraft, FigCraft), MIT OR Apache-2.0 | `docs/research/<engine>/` in the **main checkout** only: the folders are git-ignored, so a step worktree does not have them (`plan.py brief` prints the path). Revisions: `docs/research/UPSTREAM.md` |
| `$SX` | the ShareX Rust rebuild: same architecture, working code | `../shareX_Rust` @ `c554a1b9`, read-only, **GPL-3.0** (copying waits for Q1, §4) |
| Target | this branch | `rust_migrate`; releases as v2.0.0 with the same app id |

**Where working code already exists.** For `$SX`, until Q1 is answered: read it for the design, write your own code.

| Source | Use for | Step |
|---|---|---|
| `$REF`, at the item each `$SRC` file names in its `// Engine: …` line (80 files) | a Rust version of the same algorithm. Copy where `$SRC` follows it one to one, with the licence notice; where they differ, `$SRC` wins | P1–P3 |
| `$SX` `xtask` (`layers`, `comments`, `ui_rule`, `i18n`, `clean`, `e2e`, `trace`) | the same checks here | P0-01, P5-06 |
| `$SX` `crates/kernel` | dispatcher, store, jobs, inbox, scheduler, effects, test kernel; leave out `undo` and `blobs` | P4-05 |
| `$SX` `crates/platform` | key-value store, dialogs, clipboard, single instance | P4-06, P4-07 |
| `$SX` `crates/ui-kit` (`a11y`, text fields), `crates/shell` | test ids in AccessKit, frame loop | P5-02…P5-08 |
| `$SX` `crates/control`, `crates/e2e-client` (`client`, `harness`, `session`, `visual`, `png`) | control channel and E2E driver | P0-05, P5-06 |

## 3. Phases and order

```
P0 setup, spikes, oracle ─► P1 engine base ─► P2-01 Word layout + .txt ──┬─► P2 other Office ─┐
                              │                                          │    P3 PDF, vector, ├─► P3-08 whole engine + contract
                              │                                          │       design ──────┘    + full oracle ─► P3-09 speed
                              └─► P4-01..07 libs, kernel, platform ─► P4-08 engine process ─► P4-09..11 ─► P5-05..07
                                                                                                          walking skeleton
     the app runs and is E2E-tested before the rest of the engine is done ◄───────────────────────────────┘
P4-12..14 ─► P5-08 full shell ─► P6 viewer screens ─► P7 shell and behaviour ─► P8 same look + macOS ─► P9 Windows + Linux ─► P10 v2.0.0
```

| Phase | File | What the user can do when it is done |
|---|---|---|
| P0 | [setup and spikes](stages/P0-setup-and-spikes.md) | nothing yet; the risky parts are proven, the oracle exists |
| P1 | [engine foundation](stages/P1-engine-foundation.md) | nothing visible: XML, ZIP, OLE, crypto, images, fonts, rasteriser |
| P2 | [engine: Office](stages/P2-engine-office.md) | nothing visible: Word, Slides and Sheet files draw like `$SRC` |
| P3 | [engine: PDF, vector, design](stages/P3-engine-pdf-vector-design.md) | `vd-dev` reads every kind like `$SRC` |
| P4 | [core, headless](stages/P4-core-headless.md) | nothing visible: every `$SRC` core service runs, the engine in its own process |
| P5 | [UI foundation](stages/P5-ui-foundation.md) | open a text file, see its page pixel-exact, restart, see it in Recent |
| P6 | [viewer screens](stages/P6-viewer-screens.md) | read all 6 kinds; find; slide show; tabs; search palette |
| P7 | [shell and behaviour](stages/P7-app-shell-and-behaviour.md) | everything else v1.0 does on macOS |
| P8 | [look and macOS](stages/P8-look-and-macos.md) | looks like v1.0 in light and dark; opens from Finder |
| P9 | [Windows, Linux](stages/P9-windows-linux.md) | the same on Windows and Linux |
| P10 | [hardening, release](stages/P10-hardening-release.md) | install v2.0.0 over v1.0 and keep the settings |

## 4. Decisions

### Taken (when the owner changes one, the session updates the affected cards before the next step)

| Id | Decision | Why |
|---|---|---|
| D1 | Parallel rewrite on `rust_migrate`. `main` gets bug fixes only until v2.0.0, and each fix gets a row in §5 | one architecture at a time; v1.0 stays shippable |
| D2 | Same method as ShareX and GitExt Rust: pure Rust core (contracts, engine, libs, kernel, features), platform traits + fakes, `egui`/`eframe` UI, control-channel E2E | your requirement; proven on ShareX |
| D3 | The engine is a **port of `$SRC` `engine-ts`** (its own decoders, font code and rasteriser). `$REF` code may be read, and copied where the TS port follows it one to one (licence notice kept); `$REF` crates are never dependencies | the oracle can only match if the algorithms are the same |
| D4 | The engine runs in a child process `viewdocs --engine-host`, supervised with the `$SRC` restart policy (0 / 500 / 2000 ms, give up at the 4th exit within 60 s). Tests and `vd-dev` use it in process | `[F-DESK-12]`, `[F-DESK-194]`; a thread cannot be killed on a hang or OOM |
| D5 | Oracle bar: strings, counts, indices and kinds equal; numbers within 1e-6; per image ≤ 0.1 % of pixels differ by more than 2 levels in a channel | V8 and Rust `std` already disagree in the last bit on up to 9 % of `sin`/`cos`/`exp` calls (measured, ARCHITECTURE §17.3) |
| D6 | v2 reads and writes v1's `settings.json` in `dirs::config_dir()/ViewDocs`. Same app id `app.viewdocs.desktop`, product name `ViewDocs`, same file associations | no import step; downgrade possible |
| D7 | macOS first (arm64, x64), then Windows 10+ x64 and Linux x64 (X11; Wayland best-effort) | macOS is the dev machine; `$SRC` baselines are darwin |
| D8 | Look = the design file (ARCHITECTURE §21). Visual bar: same window sizes. The **document area** is ≤ 0.4 % changed pixels vs `$SRC` (the `$SRC` baseline threshold). The **chrome** is ≤ 3 % at threshold 16. The owner looks at a side-by-side sheet | engine pixels must match; UI text rendering differs from Chromium |
| D9 | Slide audio and video: the first version shows the poster frame and a play button that opens the media in the system player (from a temp copy that is deleted on close) | egui has no media player; `$SRC` has no desktop E2E for media, only `[F-UI-20]` |
| D10 | Mobile and VS Code stay TypeScript on `main` and are later work (§6). `packages/*` and `apps/desktop` stay in the repo, because those apps import them | your scope |
| D11 | Machines: `mac-primary` = this Mac (arm64). The owner names `win-ref` and `linux-ref` before P9 | E2E needs real displays |
| D12 | No agents. One session does each step directly in the main thread: Implement → Test → Evaluate → Close. A failed evaluation goes back to Implement once (round 2); if round 2 cannot close either, the session stops and asks the owner what the gap is (WORKFLOW §1). Decided 2026-12-14 | independent, step-by-step work that any session can resume from the record |
| D13 | Owner, 2026-12-22, amends D12: up to 3 sub-agents, one independent ready step each, own branch and worktree, Implement and Test only; the main session runs Evaluate and Close itself, one step at a time | speed, with every step still checked by the session that did not write it |

### Questions for the owner

Work can start without the answers; the last column is what happens until then. Answer all before the P0 phase gate.

| Id | Question | Until answered |
|---|---|---|
| Q1 | May code be copied from `$SX`? It is GPL-3.0-only, and this repo has no licence yet (`$SRC` ADR 0001 is still open). Either ViewDocs v2 becomes GPL-3.0, or you, as author, allow the parts you wrote yourself (kernel, control channel, `xtask`) to be reused here under another licence | `$SX` is read for its design only. That costs most in P0-01, P4-05, P5-02 and P5-06 |
| Q2 | May the session push `rust_migrate` (never forced) after each closed step? | CI runs on this Mac only; each gate's "CI on 3 OSes" item stays a gap |
| Q3 | UI font: as v1.0 (Inter if installed, else system; recommended) or always bundled Inter? | as v1.0 (SD9) |
| Q4 | Confirm the resource gates of ARCHITECTURE §16.3 | they apply as written |

### Approved differences from `$SRC`

| Id | Difference | Approved by / date |
|---|---|---|
| L1 | A rotating log file (`viewdocs.log`, `.1`, `.2`, 1 MiB each) in the data folder. `$SRC` writes log lines to stderr only | owner, 2026-12-22 (P4-06) |
| L2 | `/W2` of a vertical PDF font is read as `w1 vx vy` (ISO 32000-2 §9.7.4.3). `$SRC` swaps `vx` and `vy`, which moves glyphs with their own metrics to the wrong place | owner, 2026-12-23 (P3-02) |

Candidates waiting for the owner. Each blocks the step named: that step cannot close until the owner decides
(WORKFLOW §1, "stop early").

| Candidate | Blocks |
|---|---|
| Slide media plays in the system player, not inside the slide (D9) | P6-06 |
| A hung engine is killed and restarted 5 s after its deadline. `$SRC` only reports the timeout and leaves the engine stuck (ARCHITECTURE §10) | P4-08 |
| One page cache of 192 MiB in place of `$SRC`'s two (192 MiB in the UI, 64 MiB in the host) | P4-11 |
| File types shown by the OS get real names for PDF, vector and design files. `$SRC` registers them as `undefined (pdf)` (`KIND_NAMES` in `scripts/package.mjs` has only 3 kinds) | P8-03 |
| The suite check "no console errors or page errors" becomes "no error-level log entry and no panic" | P5-06 |
| `[F-DESK-101]` "every colour token as a CSS variable" becomes "every token is in the theme" | P7-04 |
| `render-counts.test.tsx` (React render counts) becomes frame and repaint counts | P7-07 |
| Not ported: the V8 code cache, asar, Electron fuses, the DevTools menu item, `embedded.test.tsx` (VS Code), and 2 cases of `photo-fixtures.test.ts` that test the TypeScript fixture builder itself | P3 phase gate, P10-07 |

## 5. `$SRC` fixes on `main` after `7ee47e8` that must be ported

A fix that changes engine output also re-exports the affected oracle files (P0-07 script) in the same commit series.

| `main` commit | What changed | Port in step | Oracle re-exported? | Ported? |
|---|---|---|---|---|
| — | — | — | — | — |

## 6. Later (not in this plan)

Planned after v2.0.0, each in its own plan. Nothing here may block them: core crates stay headless and free of
desktop-only dependencies; engine crates stay pure, so they build for iOS, Android and `wasm32`.

| Later work | What stays TypeScript until then | What a later plan must decide | `$SRC` tests it will port |
|---|---|---|---|
| **Mobile** (iOS, Android) | `apps/mobile`, `packages/ui-native` | egui on mobile, or keep React Native and call the Rust engine and core through a native module (for example UniFFI); engine runtime and memory limits on devices | `packages/ui-native/test`, `apps/mobile/{test,e2e}`, `[F-MOB-…]`, `[F-NATIVE-…]` ids |
| **VS Code** (Doc View) | `apps/vscode`, ui-dom embedded shell | engine as `wasm32` in the extension worker, or `viewdocs --engine-host` as a sidecar; webview UI stays DOM or not | `apps/vscode/test`, `packages/ui-dom/test/embedded.test.tsx` (10) |
