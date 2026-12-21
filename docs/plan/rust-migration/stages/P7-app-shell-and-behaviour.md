# P7 · App shell and behaviour (macOS)

**Goal:** after this phase the Rust app does everything v1.0 does on macOS. Every `$SRC` E2E spec except `08-visual` is
green.

**Paths:** `$SRC` UI paths are under `packages/ui-dom/src/` unless they start with `packages/` or `apps/`; E2E specs are
`apps/desktop/e2e/specs/<spec>.spec.mjs`. Every step follows recipe `R:ui`.

## Steps

### P7-01 · Home, open, drops, routing, title, recents, menu, launch arguments, single instance

Port from: `screens/viewer-app.tsx`, `components/states.tsx`, `apps/desktop/src/main/{main,menu,file-gateway}.ts` ·
Target: `features/domain/documents/src/ui/`, `features/core/recents/src/ui/`, `crates/shell`

**Implement**
1. Home (quiet drop zone); drag highlight; drop and the veil over an open document.
2. Every format opens in the right viewer; routing by content; window title; several documents; opening an open file
   again.
3. Recent list (newest first, five shown, reopen, clear, deleted file); the menu's Open; settings and recents across a
   restart.
4. A path on the command line; a second launch and Finder forward to the running app.

**Test** · `cargo xtask e2e --spec 01-shell --grep "F-DESK-(0|1[0567])"`, then `cargo xtask e2e --spec single_instance`
1. Port E2E `01-shell` cases 1–10, 15–17 (**13**); unit `app` cases 1–14 (**14**).
2. Write spec `single_instance`: a second `viewdocs <file>` adds a tab and exits (`$SRC` skips the instance lock in E2E
   runs, so this spec turns it on).

**Evaluate**
1. `01-shell` part with `--repeat 3` → 13/13.
2. `single_instance` with `--repeat 3` → pass; `pgrep -c viewdocs` (app processes) = 1 after the second launch.

### P7-02 · Errors, limits, file changed, full screen, engine crash recovery

Port from: `apps/desktop/src/main/{main,engine-process,restart-policy}.ts`, `components/{states,notifications}.tsx` ·
Target: `features/domain/{documents,engine}/src/ui/`, `crates/shell`

**Implement**
1. One clear message per kind of problem; the soft limit asks; the hard limit refuses with the limit in the message.
2. Changed-on-disk banner and Reload; full screen from F11 and the top bar.
3. Engine crash, as `$SRC`: back to home, the open documents are gone, a notice says "The viewer restarted."; files
   open again. After the 4th death within a minute, `engine-stopped` offers `engine-restart`, which relaunches the app.

**Test** · `cargo xtask e2e --spec 01-shell`, then `cargo xtask e2e --spec 16-memory --grep "F-DESK-194"`
1. Port E2E `01-shell` cases 11–14, 18, 19 (**6**), `16-memory` cases 3, 4 (**2**); unit `app` case 17 (**1**).
2. Write: an open document whose engine is killed never shows a stale page as if it were live.

**Evaluate**
1. `cargo xtask e2e --spec 01-shell --repeat 3` → 19/19.
2. `--spec 16-memory --grep "F-DESK-194" --repeat 3` → 2/2.
3. Red check every new test (risk L).

### P7-03 · Dialogs and notifications

Port from: `components/{dialogs,notifications,states}.tsx` · Target: `features/core/{interaction,notifications}/src/ui/`

**Implement**
1. Password dialog: labelled, focus, wrong password in words, 5 attempts, cancel shows no error.
2. Font notice; the viewer ignores keys behind a dialog; shortcuts and properties dialogs.
3. Notifications (position, countdown, repeat, pause); banner rules; a failed open next to an open document; loading
   bar and skeleton; large-file and link questions.

**Test** · `cargo xtask e2e --spec 05-dialogs`
1. Port E2E `05-dialogs` **11**; unit `app` cases 15, 16 (**2**).

**Evaluate**
1. Test command with `--repeat 3` → 11/11.
2. No password appears in the run's log (`grep` the log for the test password → empty).

### P7-04 · Responsive layouts, design tokens, themes, reduced motion

Port from: `screens/viewer-app.tsx`, `theme.ts`, `styles/viewdocs.css`, `packages/tokens` · Target: `crates/{shell,ui-kit}`

**Implement**
1. Layouts at every width (full ≥ 1200, tablet ≥ 768, phone below); home at every width; minimum window 480×360;
   resizing keeps the reader's place.
2. Tokens in both themes; dark chrome with white pages; first launch takes the system theme once.
3. Focus ring; reduced motion.

**Test** · `cargo xtask e2e --spec 06-layout`
1. Port E2E `06-layout` **13**.

**Evaluate**
1. Test command with `--repeat 3` → 13/13.

### P7-05 · Keyboard and accessibility

Port from: `logic/keys.ts`, `components/{icon-button,popover}.tsx` · Target: `crates/{shell,ui-kit}`, feature UIs

**Implement**
1. Every shortcut in Word, Excel and PowerPoint; a field never triggers a viewer shortcut; tooltips.
2. Names, roles and states of every control in the AccessKit tree; Tab order; Enter and Space; popover closing rules.

**Test** · `cargo xtask e2e --spec 07-keyboard`
1. Port E2E `07-keyboard` **8**.

**Evaluate**
1. Test command with `--repeat 3` → 8/8.

### P7-06 · Pixel-exact display at 1×, 2× and fractional scales

Port from: `packages/core/src/features/paged-view/` · Target: `crates/ui-kit/src/painter.rs`, `features/domain/view`

**Implement**
1. Pages of every kind, thumbnails, the slide grid, the sheet grid and the slide show shown pixel for pixel.
2. A page at fit width never scrolls sideways at any window width; a page zoomed past the width does.

**Test** · `cargo xtask e2e --spec 14-sharpness --spec 17-fractional-scale`
1. Port E2E `14-sharpness` 4, `17-fractional-scale` 2 (**6**; each runs at 2 scales: 12 runs).

**Evaluate**
1. `--spec 14-sharpness --scale 1 --scale 2 --repeat 3` → 8/8 runs.
2. `--spec 17-fractional-scale --scale 1.25 --scale 1.5 --repeat 3` → 4/4 runs.

### P7-07 · Memory release and time budgets in the app

Port from: `apps/desktop/src/main/main.ts` (`watchPower`), `packages/react/src/use-memory-release.ts` · Target:
`features/domain/{render,engine}`

**Implement**
1. Caches released when the window is hidden for a while, after 5 idle minutes, on suspend and lock, with the pages on
   screen kept; a page scrolled to later is drawn again.
2. Long Word document: first page 2 s, jump 2 s, find 3 s, no long frames, bounded memory; a normal first page 1.5 s and
   before any thumbnail.
3. `render-counts` as frame counts (README §4 candidate: must be approved before this step closes).

**Test** · `cargo xtask e2e --spec 16-memory --spec 09-performance`
1. Port E2E `09-performance` 5, `16-memory` cases 1, 2 (**7**); unit `render-counts` **2** (as frame counts).

**Evaluate**
1. Test command with `--repeat 3` in the release-mode e2e build → 7/7.
2. `cargo xtask resource` with R2 and R3 added (the `long-soak.mjs` steps) → every hard gate of ARCHITECTURE §16.3.

## Phase gate

- [ ] `plan.py cases` of P7-01…P7-07 all ported; with P6, 173 of the 185 `$SRC` E2E cases are green (12 visual ones
  left).
- [ ] `cargo xtask trace` misses no desktop-scope id except `F-DESK-140…151`.
- [ ] CI on 3 OSes (README Q2).
