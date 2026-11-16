# ViewDocs Desktop E2E Test Report

Folder: `apps/desktop/e2e/`

## What these tests are

- **E2E (end-to-end)** tests start the real built desktop app (Electron), open real documents, and check what the user sees.
- **Electron** runs the app as a desktop window. **Playwright** drives that window the way a user would.
- **Fixture** means a test document or generated file prepared before the test (for example a sample Word, Excel, PDF or slide file).
- **Visual** tests also compare screenshots with stored baseline images.
- **Expectation** is what the test checks at the end. If it fails, the test fails.

## How they run

Run from `apps/desktop`:

| Command | What it does |
|---|---|
| `pnpm e2e` | Builds the app, then runs the E2E specs in `e2e/specs/` through `e2e/run.mjs` |

Shared helpers live in `e2e/lib/`: `harness.mjs` (launches the app and opens documents) and `visual.mjs` (screenshot comparison). `fixtures.mjs` and the `make-*.mjs` scripts generate the test documents. `perf.mjs`, `soak.mjs`, `startup.mjs` and the `bench-*.mjs` scripts are benchmarks, not tests, and are not documented here.

## Summary

<!-- SUMMARY -->

## Test cases

### Excel formula bar (`specs/03-sheet.spec.mjs`, fixture `Long text.xlsx`)

| Case | What it checks | Latest result |
|---|---|---|
| `[F-DESK-45]` opens a workbook (changed) | The cell bar's formula is a text area announced read-only (`aria-readonly`), no longer a `SPAN` | pass, 2026-11-16 |
| `[F-DESK-195]` the formula bar keeps long text whole (new) | A 630-character cell is whole in the field and scrolls sideways; the caret goes to the end (`Cmd+Right` on macOS, `End` elsewhere) and the tail scrolls into view; arrows move the caret; `Shift` selects; `Ctrl/Cmd+A` selects all; typing, Delete, Enter and cut change nothing; `Ctrl/Cmd+C` copies the selected text (not the cell range) with no "Copied" toast; the chevron opens the bar (wrapped, taller, no sideways scroll) and closes it; a long formula keeps its `=` and its tail; a three-line cell keeps its line breaks and shows all three open | pass, 2026-11-16 (three full runs of `--spec=03-sheet`, 18/18 each) |

An earlier first run of `03-sheet`, while the field was still a plain read-only text area, failed `[F-DESK-59]` (`A1` check after opening the chart workbook) and `[F-DESK-195]` (Chromium does not move the caret in a read-only field, so the field was changed to a real text area whose edits are refused). `[F-DESK-59]` has passed in all later runs.

### Visual baselines (`specs/08-visual.spec.mjs`)

| Case | What it checks | Latest result |
|---|---|---|
| `08-visual` (whole spec, not updated) | Screens against `visual/baselines/darwin/*.png`, limit 0.4% of pixels | **fail, 2026-11-16: 11/18 pass.** Seven scenarios fail: `[F-DESK-143]` (`word-continuous.dark` 0.52%), `[F-DESK-144]` (`word-single.light` 4.83%), `[F-DESK-145]` (`word-zoom-menu.light` 4.99%), `[F-DESK-146]` (`sheet-budget.dark` 0.45%), `[F-DESK-147]` (`slides-deck.dark` 0.80%), `[F-DESK-150]` (`tablet-word.dark` 0.67%), `[F-DESK-151]` (`phone-home.light` 6.12%). Only two were analysed: in `sheet-budget.dark` 4,675 of the 4,689 differing pixels are in the document tab strip (x 8 to 185, y 4 to 35) and `word-continuous.dark` differs in the same place (x 8 to 208, y 4 to 35), so that drift is not from the formula bar; the new chevron adds 14 pixels (0.0014%). The 4.8% to 6.1% light-theme differences were not investigated (a visual mismatch stops its scenario before it closes the document, so later scenarios can start on the wrong screen). Baselines were not refreshed. |

<!-- APPEND-HERE -->
