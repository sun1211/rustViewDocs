# P9 · Windows and Linux

**Goal:** the same app with the same tests runs on Windows 10+ x64 and Linux x64 (X11; Wayland best-effort).

**Paths:** `$SRC` paths are from the repo root. P9-02 runs early, before P5-08 (README D7). **Before the other steps:** the
owner names `win-ref` and `linux-ref` (OS version, display scale), README D11. A session on another machine follows the
same workflow; the record names the machine.

A backend replaces an `Unsupported` result in `crates/platform/src/native/{windows,linux}/`, and the trait's contract
suite passes there unchanged (recipe `R:platform`).

## Steps

### P9-01 · Windows platform backends

Port from: the non-macOS branches of `apps/desktop/src/main/{main,menu}.ts`, `packages/node/src/*.ts` · Target:
`crates/platform/src/native/windows/`

**Implement**
1. Engine child in a Job Object (dies with the app), no console window.
2. Files opened with share read + write + delete (a document open in Excel still opens; a save by rename is seen);
   watcher.
3. System and per-user fonts; clipboard; default browser; single instance and the second launch.
4. Suspend, lock and idle; dark mode; menu bar in the window with Quit in File; long and non-ASCII paths.

**Test** · `cargo nextest run --workspace` on `win-ref`
1. Every platform contract suite unchanged.
2. `cargo xtask oracle` on `win-ref`.

**Evaluate**
1. Both → pass (the maths functions must not depend on the OS).
2. Kill the app → `tasklist | findstr viewdocs` shows no engine child.

### P9-02 · Linux platform backends

Port from: the same files · Target: `crates/platform/src/native/linux/`

**Implement**
1. Engine child with `PR_SET_PDEATHSIG`.
2. inotify, with polling when the watch limit is reached; font folders.
3. Clipboard on X11 and Wayland; `xdg-open`; single instance.
4. logind power events (else the capability is `partial`); dark mode from the portal; menu bar in the window.

**Test** · `cargo nextest run --workspace` on `linux-ref`
1. Every platform contract suite unchanged; `cargo xtask oracle`.
2. Write: the watch-limit case, in a container with a lowered `max_user_watches`.

**Evaluate**
1. Both → pass.
2. The watch-limit case red-checked.

### P9-03 · Every E2E spec on Windows

Port from: `isMac` branches · Target: fixes in `crates/platform` only

**Implement**
1. Run all 17 specs; fix OS issues in the platform crate, never with `cfg` in features or UI.
2. Display scales 100, 125, 150 and 200 % for `14-sharpness` and `17-fractional-scale`.

**Test** · `cargo xtask e2e --repeat 3` on `win-ref`
1. The full run.

**Evaluate**
1. Every spec except `08-visual` green 3 times; the E2E report has a Windows column.

### P9-04 · Every E2E spec on Linux

Port from: `isMac` branches · Target: as P9-03

**Implement**
1. As P9-03 on X11; one Wayland run whose failures are listed.

**Test** · `cargo xtask e2e --repeat 3` on `linux-ref`
1. The full run.

**Evaluate**
1. Every spec except `08-visual` green 3 times; the E2E report has a Linux column; Wayland result recorded.

### P9-05 · Visual check on Windows and Linux

Port from: P8-01 script · Target: `fixtures/visual/src/{windows,linux}/`

**Implement**
1. Capture the `states.toml` states with `$SRC` on each OS (its baselines are macOS only).

**Test** · `cargo xtask visual` on each OS
1. The visual run.

**Evaluate**
1. Every state within the bar on both OSes, or approved by the owner in README §4.

## Phase gate

- [ ] Full E2E green 3 times on `win-ref` and `linux-ref`. No feature or UI crate has a `cfg(target_os)`.
- [ ] CI on 3 OSes (README Q2).
