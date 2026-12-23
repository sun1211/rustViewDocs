# P5 · UI foundation and walking skeleton

**Goal:** the thinnest real app works on macOS before the rest is built on it: start → home → open a text file → its
page with the oracle's pixels → quit → restart → the file is in Recent, 20 runs out of 20. Then the full widget kit and
shell.

**Paths:** `$SRC` UI paths are under `packages/ui-dom/src/` unless they start with `packages/` or `apps/`. The design
source is `docs/design/` (ARCHITECTURE §21). Widget steps follow recipe `R:widget`.

## Steps

### P5-01 · Tokens, i18n catalogs, fonts, icons, light/dark

Port from: `packages/tokens/src/*`, `packages/i18n/catalogs/en/*.json` (not `mobile.json`), `{theme,i18n}.ts`,
`icons/icon.tsx`, `styles/viewdocs.css` · Target: `crates/ui-kit/src/{theme,icons,fonts}/`, `crates/kernel/src/i18n.rs`,
`assets/`

**Implement**
1. Tokens (light, dark, paper colours, spacing, radius, sizes, type, focus ring, motion) generated into
   `ui-kit::theme`.
2. i18n catalogs `errors`, `search`, `ui`, `viewer`, `warnings` with the same keys, ICU plurals; `cargo xtask i18n`
   missing-key check in `ci`.
3. Inter (OFL) and the icons, with `ATTRIBUTION.md` rows; the UI font order of SD9.
4. `ui-kit::style` and the design parser of ARCHITECTURE §21.2; `cargo xtask ui-rule` rejects colour and size literals.

**Test** · `cargo nextest run -p vd-ui-kit -p vd-kernel -E 'test(theme) | test(i18n)'`
1. Port `design-styles` 3 (as ARCHITECTURE §21.2), `logic` cases 1–4 (**7**).
2. Write: every key of the 5 `$SRC` catalogs exists in Rust.

**Evaluate**
1. Test command → pass.
2. Red check: remove one key → `cargo xtask i18n` fails → restore → green.
3. `cargo xtask assets` → green.
4. Red check: change one padding in a copy of the design file → the `[F-UI-17]` test names the rule.

### P5-02 · ui-kit part 1: controls, popovers, fields, menus, notifications, confirmations

Port from: `components/{button,icon-button,popover,more-menu,page-input,zoom-controls,notifications,view-only-badge}.tsx`,
the confirmation in `dialogs.tsx` · Target: `crates/ui-kit/src/widgets/`

**Implement**
1. Button; icon button (tooltip with name and shortcut after 0.5 s); popover (one open at a time); menu.
2. Page input and search field (shake on a wrong value); zoom controls.
3. Notification card (countdown pauses under the pointer); confirmation dialog; progress.
4. A `kit-gallery` example that draws each widget in each state, light and dark (not in the release binary).

**Test** · `cargo nextest run -p vd-ui-kit`
1. Port `components` cases 14, 15, 16, 18, 19, 22, 23 (**7**) as kittests.
2. Write: each widget disabled, focused, and in the dark theme; each writes its `TestId` into AccessKit.

**Evaluate**
1. Test command → pass.

### P5-03 · ui-kit part 2: bars, sidebar, tab strip, cell bar, dialogs, states, palette panel

Port from: `components/{top-bar,bars,sidebar,document-tabs,dialogs,states,command-palette,slideshow-parts,viewer-shell}.tsx`
· Target: `crates/ui-kit/src/widgets/`

**Implement**
1. Top bar, status bar, find bar, cell bar with the read-only multi-line formula field, sheet tabs.
2. Sidebar with outline tree; document tab strip.
3. Dialog bodies (password, link, large file, warnings, properties, shortcuts).
4. Home, loading, error and engine-stopped states; palette panel; slide-show parts.
5. Add these to `kit-gallery`; `cargo xtask design` puts each next to the same component of the design file.

**Test** · `cargo nextest run -p vd-ui-kit`
1. Port `components` cases 1–13, 17, 20, 21 (**16**).
2. Write: a tab strip with 30 tabs at 480 px; a formula of 8,000 characters.

**Evaluate**
1. Test command → pass.
2. `target/design/sheet.html` has every row of ARCHITECTURE §21.4, light and dark; differences are listed in the record.

### P5-04 · Texture painter, virtual page list, thumbnail list

Port from: `viewers/{bitmap-canvas,page-frame,paged-viewer}.tsx`, `components/thumbnail-list.tsx`, `dom-hooks.ts`; spike B
· Target: `crates/ui-kit/src/{painter,paged_list,thumbnails}.rs`

**Implement**
1. Texture painter from spike B.
2. Virtual page list: scroll anchoring, only pages near the viewport.
3. Thumbnail list: requested at its on-screen pixel width, cancelled when it scrolls away.
4. Overlay layer for selection, hits and links.

**Test** · `cargo nextest run -p vd-ui-kit -E 'test(painter) | test(paged)'`
1. Write: a checkerboard texture reads back 1:1 at 1×, 2×, 1.5×.
2. Write: a 10,000-page list mounts ≤ 6 pages.

**Evaluate**
1. Test command → pass.
2. Red check: shift the texture by one pixel → the read-back test fails.

### P5-05 · Minimal shell + composition root

Port from: `apps/desktop/src/main/main.ts`, `apps/desktop/src/renderer/main.tsx`, `screens/viewer-app.tsx` · Target:
`crates/shell`, `apps/viewdocs/src/main.rs`, minimal `ui` of `documents`, `recents`, `view`, `render`

**Implement**
1. `crates/shell`: one window (1280×860, min 480×360), the frame loop of §9.6.
2. Composition root of `apps/viewdocs` (§9.1): engine-host mode, home with Open and Recent, one page view,
   `--smoke-exit`. No menu bar, modals or drops yet.
3. GPU options of P0-08 (RS7); `cargo xtask ui-rule` rejects a bare `request_repaint()` (RS3).

**Test** · `cargo nextest run -p vd-shell -p viewdocs`
1. Write: the app draws 0 frames in 10 s when nothing happens.
2. Write: a debug build uses `ViewDocs-dev`.

**Evaluate**
1. Test command → pass.
2. `cargo run -p viewdocs -- --smoke-exit; echo $?` → `0`.
3. Red check every new test (risk L).

### P5-06 · Control channel, `e2e-client`, `xtask e2e`, fixtures, E2E report

Port from: `apps/desktop/e2e/{run.mjs,lib/harness.mjs,lib/fixtures.mjs,lib/visual.mjs}`; spike D · Target:
`crates/{control,e2e-client}`, `xtask/src/e2e.rs`, `apps/viewdocs/tests/e2e/`

**Implement**
1. `crates/control` (§17.4), only with feature `e2e`; the test hooks of §17.4.
2. `crates/e2e-client` with the `$SRC` harness names.
3. `xtask e2e`: `--spec`, `--grep`, `--repeat`, `--scale`; a fresh data folder per spec; engine limits per spec.
4. `E2E-REPORT.md` with all 185 `$SRC` cases listed as "not ported" + owner step, written by `xtask e2e`.

**Test** · `cargo xtask e2e --spec harness`
1. Write suite `harness`: launch and quit, find by test id, click, type, key chord, drop 2 files, read a pixel,
   screenshot, scripted picker, settled wait, engine kill.

**Evaluate**
1. `cargo xtask e2e --spec harness --repeat 20` → 20/20.
2. Release build has no `vd-control` (`cargo xtask ci` stage).
3. `E2E-REPORT.md` has 185 case rows.

### P5-07 · Walking skeleton

Port from: `apps/desktop/e2e/specs/01-shell.spec.mjs` for the expected texts · Target: gaps found on the way, in the
features' minimal `ui`

**Implement**
1. Empty home → open `Notes.txt` with the scripted picker → the page through the real engine process.
2. Quit → relaunch → Recent lists it → open it from there.

**Test** · `cargo xtask e2e --spec walking_skeleton`
1. Write suite `walking_skeleton`: the page's pixels equal the oracle `pixels/1@2.png`; `settings.json` holds the recent
   entry and no content or full path; the Recent row reopens the file.

**Evaluate**
1. `cargo xtask e2e --spec walking_skeleton --repeat 20` → **20/20**.
2. Run record (machine, OS, display scale) in the record.

### P5-08 · Full shell

Port from: `apps/desktop/src/main/{menu,file-gateway}.ts`, `screens/{viewer-app,screen-context,host,more-actions,use-notifications}.ts*`
· Target: `crates/shell`

**Implement**
1. Menu bar from the menu model (File › Open…, Close Window or Quit; Edit; View › Full Screen; Window).
2. Shortcut dispatch from the keymap with scopes; modal stack; notification area.
3. File drops (absolute paths, supported extensions, at most 64); full screen; breakpoints (1200 and 768 px); theme
   switch.

**Test** · `cargo nextest run -p vd-shell`
1. Port `logic` cases 8, 10 (**2**).
2. Write: a shortcut in a text field never reaches the viewer; Escape with 2 modals closes 1; a drop of 65 files keeps 64.

**Evaluate**
1. Test command → pass.
2. `cargo xtask e2e --spec walking_skeleton --repeat 3` → still green.
3. Red check every new test (risk L).

### P5-09 · Resource harness and early visual check

Port from: `apps/desktop/e2e/{long-soak,startup}.mjs`, `lib/visual.mjs` · Target: `xtask/src/{resource,visual}.rs`,
`fixtures/visual/`

**Implement**
1. `cargo xtask resource` (ARCHITECTURE §16.3): `start`, `idle-home` (R0), `idle-doc` (R1), `closed` (R4), `size`;
   `app.metrics` gains textures, texture bytes, frames.
2. `cargo xtask visual` (README D8) with `states.toml` rows and the copied `$SRC` baselines for the states that exist
   now; `--state <id>` runs one.

**Test** · `cargo nextest run -p xtask -E 'test(resource) | test(visual)'`
1. Write: the parsers on recorded OS output; a result over a hard gate exits 1 and names it; one changed pixel block
   over 0.4 % fails the document mask.

**Evaluate**
1. `cargo xtask resource` → R0, R4, start and size, pasted with min and max. On Windows they are only recorded; the hard
   gates are checked on `mac-primary` in P7-07.
2. Red check: a build that leaks one page texture per open fails R4.
3. `cargo xtask visual --state home-empty` prints both mask numbers (recorded; the bar applies in P8).

## Phase gate

- [ ] `plan.py cases` of P5-01…P5-09 all ported and passing (32).
- [ ] R0, R4, start and size within the hard gates of ARCHITECTURE §16.3.
- [ ] `walking_skeleton` 20/20 on `mac-primary` (run record in `results/P5-07.md`).
- [ ] CI on 3 OSes (README Q2).
