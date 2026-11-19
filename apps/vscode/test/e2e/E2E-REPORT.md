# ViewDocs VS Code E2E Test Report

Folder: `apps/vscode/test/e2e/`

## What these tests are

- **E2E (end-to-end)** tests start the real VS Code window with the Doc Viewer extension, open real documents, and drive the UI with Playwright.
- **Fixture** means a test document in `test/fixtures/workspace/`.
- **Visual** tests compare screenshots with stored baselines in `test/e2e/visual/<platform>/`.
- **Hostile corpus** means deliberately broken or malicious documents that must not crash the viewer.
- **Expectation** is what the test checks at the end. If it fails, the test fails.
- Every case below is written the same way: **Input** (the fixture or state it starts from), **Flow** (the steps it performs, numbered), **Purpose** (what breaking it would mean) and **Expected output** (what the test asserts), then the **Latest result** with its date.

## How they run

Run from the repo root (or `apps/vscode`):

| Command | What it does |
|---|---|
| `pnpm vscode:e2e` | Builds the extension, then runs every E2E spec in `test/e2e/specs/` |
| `pnpm vscode:e2e -- --spec=<name>` | Runs one spec file |
| `pnpm vscode:e2e -- --grep=<text>` | Runs tests whose name contains the text |
| `pnpm vscode:e2e -- --no-build` | Runs on the existing build without rebuilding |
| `pnpm vscode:e2e -- --update-baselines` | Rewrites visual baselines (review the images before committing) |

VS Code is found through `DOCVIEWER_VSCODE_PATH`, then an installed copy, then a download. Shared helpers live in `test/e2e/lib/` (`harness.mjs`, `visual.mjs`).

## Summary

<!-- SUMMARY -->

## Test cases

### Visual baselines for design revision 2 (`specs/11-visual.spec.mjs`)

Baselines are in `visual/darwin/*.png`; a picture fails when more than 0.4% of its pixels differ. The suite first runs a setup step that gives the editor the whole window (1400 × 900). The ids `[F-VSC-09]` and `[F-VSC-14]` are shared with behaviour cases in `08-workbench` and `06-dialogs`; the entries below are the visual ones only.

#### `[F-VSC-09]` visual: every kind in the dark, light and high-contrast themes

- **Input:** Six fixtures from `test/fixtures/workspace/`: `sample.docx`, `budget.xlsx`, `deck.pptx`, `manual.pdf`, `wallet.fig` and `poster.vectorcraft` (opened with `docViewer.preview`). The case runs three times: VS Code "Default Dark Modern", "Default Light Modern" and "Default High Contrast".
- **Flow:** 1) Set the VS Code colour theme in the user settings and wait 1.5 s for it to apply. 2) For each kind, open the file, wait until the viewer is ready and shows that kind, and wait until the viewer's own theme is the expected one (`dark`, `light`, and `dark` for high contrast). 3) Compare the viewer's frame with the baseline `<kind>-<theme>`, then close all editors.
- **Purpose:** Guards the look of every document kind in each VS Code theme, and that the viewer follows the theme live.
- **Expected output:** All 18 pictures (`word`, `sheet`, `slides`, `pdf`, `design`, `vector` × `dark`, `light`, `hc`) match their baselines.
- **Latest result:** **pass, 2026-11-19, after the baselines were refreshed.** The first full run on the revision-2 stylesheet (floating panels, gradient, action button) passed 106 of 110 tests and failed these three on `word-dark` 10.98%, `word-light` 3.95% and `word-hc` 12.02%, as expected from the redesign. All 20 baselines were regenerated, the light and high-contrast Word shots were reviewed on screen (the high-contrast outlines still show on the new pill controls), and `11-visual` then passed 6/6 twice without `--update-baselines`.

#### `[F-VSC-14]` visual: the password dialog and a failed open, dark

- **Input:** `secret.docx` (password protected) and `corrupt.docx` (not a document), in "Default Dark Modern".
- **Flow:** 1) Set the dark theme and wait 1.5 s. 2) Open `secret.docx`, wait for the password dialog, compare it, close all editors. 3) Open `corrupt.docx`, wait for the error state with its "Reopen with Text Editor" action, compare it, close all editors. 4) Read the extension's state.
- **Purpose:** Guards the two screens a person meets before a document shows.
- **Expected output:** `password-dialog-dark` and `failed-open-dark` match their baselines.
- **Latest result:** **pass, 2026-11-19, after the refresh** (failed in the first full run for the same reason: the 28 px dialog radius, the rounded-square badge, the near-white `action` Open button and the gradient loading bar, all seen in the new screenshot).

The other 106 tests of the first full run (every spec from `00-smoke` to `10-trust-remote-hostile`) passed on 2026-11-19 against the same build.

<!-- APPEND-HERE -->
