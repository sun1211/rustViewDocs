# P8 · Same look and macOS integration

**Goal:** the app looks like v1.0 in every state, light and dark, and behaves like a proper macOS app. The owner signs
off on a side-by-side sheet.

**Paths:** `$SRC` visual specs and their 85 macOS baselines are in
`apps/desktop/e2e/{specs/08-visual.spec.mjs,visual/baselines/darwin/}`.

**Visual check (README D8):** `cargo xtask visual` captures every state of `fixtures/visual/states.toml` with the window
size, fixture, theme and parked mouse of the `$SRC` capture, and compares two masks: the document area (≤ 0.4 % changed
pixels) and the chrome (≤ 3 % of pixels differ by more than 16). It writes `target/visual/sheet.html`: `$SRC` | Rust |
diff.

## Steps

### P8-01 · `$SRC` screenshots of every state (light, dark)

Port from: `specs/08-visual.spec.mjs`, `specs/15-search.spec.mjs`, `lib/visual.mjs` · Target: `fixtures/visual/`

**Implement**
1. Check the baselines of P5-09 are all 85 of `$SRC` in `fixtures/visual/src/darwin/`.
2. In the `$SRC` worktree, capture the states that have none (every dialog, the More menu per kind, the palette, tabs,
   error and loading states, show controls, engine stopped), light and dark.
3. Write `states.toml`: id, control-channel steps on `$SRC` test ids, window size, document mask.

**Test** · `bash fixtures/visual/check.sh`
1. Write `check.sh`: every row of `states.toml` has a light and a dark image of its window size.

**Evaluate**
1. `check.sh` → exit 0.
2. `fixtures/visual/README.md` has the capture command.

### P8-02 · Visual parity: `08-visual` + every state

Port from: `specs/08-visual.spec.mjs` · Target: `xtask/src/visual.rs`, `crates/ui-kit` (tokens, padding, fonts, icon
sizes)

**Implement**
1. `cargo xtask visual` (P5-09) over every state.
2. Run every state; fix tokens, padding, fonts and icon sizes. Never change behaviour here.

**Test** · `cargo xtask e2e --spec 08-visual`
1. Port E2E `08-visual` **12**.

**Evaluate**
1. Test command with `--repeat 3` → 12/12.
2. `cargo xtask visual` → every state within both masks. A state over the bar after the fix round is a gap (owner: fix
   or approve in README §4 with its %).

### P8-03 · macOS integration: app menu, Finder open, document types, signing-ready bundle

Port from: `apps/desktop/src/main/{menu,main}.ts`, `apps/desktop/scripts/package.mjs` · Target: `apps/viewdocs`,
`crates/platform/src/native/macos/`, bundle config

**Implement**
1. App menu (About, Hide, Quit); Edit menu in text fields and the formula field; Window menu.
2. Finder "Open With" and double-click (cold and running).
3. Document types and UTIs in `Info.plist` from the format table; a bundle ready for signing (hardened runtime). `$SRC`
   has no entitlements file.

**Test** · `cargo xtask e2e --spec macos_integration`
1. Write spec `macos_integration`: About shows; Quit from the menu; a double-clicked `.docx` opens cold and in a running
   app; `Info.plist` lists every kind's UTI.

**Evaluate**
1. Test command with `--repeat 3` → pass 3×.

### P8-04 · VoiceOver and keyboard-only pass

Port from: — · Target: `apps/viewdocs/tests/e2e/`, fixes in `crates/ui-kit` and feature UIs

**Implement**
1. Fix every unnamed interactive node and keyboard dead end found by the tests.

**Test** · `cargo xtask e2e --spec a11y_tree --spec keyboard_paths`
1. Write `a11y_tree`: walk the AccessKit tree of every state; fail on an unnamed interactive node.
2. Write `keyboard_paths`: home → open → Word → find → sheet → show → dialogs, keyboard only.

**Evaluate**
1. Test command → pass.
2. VoiceOver reads the page text, the selected cell and the dialog titles on 3 screens: recorded by a person (recording
   path in the record). Without a person this row is NOT VERIFIED, so the step stops as a gap for the owner.

### P8-05 · Owner visual sign-off

Port from: — · Target: README §4

**Implement**
1. Send `target/visual/sheet.html` and the list of exceptions to the owner.

**Test** · —
1. None.

**Evaluate**
1. "Approved" with the date in README §4. Each screen the owner lists becomes a new step `P8-02b` on the board.

## Phase gate

- [ ] 185 of 185 `$SRC` E2E cases green on `mac-primary`; `cargo xtask trace` → 0 missing desktop-scope ids.
- [ ] Every state within the bar or approved. Owner sign-off recorded.
- [ ] CI on 3 OSes (README Q2).
