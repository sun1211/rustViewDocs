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
| `08-visual` (whole spec, baselines refreshed) | Screens against `visual/baselines/darwin/*.png`, limit 0.4% of pixels | **pass, 2026-11-19: 18/18.** The baselines were regenerated for design revision 2 (floating panels, gradient tab, action button, 28 px dialogs): 84 PNGs changed across `08-visual` and the palette scenarios of `15-search`, all reviewed on screen (Word light and dark, tablet drawer, phone, home, dialog). Rerun without `--update-baselines` right after: 18/18 and `15-search` 9/9, so they are stable. The seven failures of 2026-11-16 (the old tab strip, which these baselines no longer contain) are gone with the refresh. |

### Design revision 2: floating panels, gradient tab, action button (specs `05-dialogs`, `06-layout`, `13-tabs`)

| Case | What it checks | Latest result |
|---|---|---|
| `[F-DESK-95]` to `[F-DESK-97]` Word, Excel and PowerPoint at every width (unchanged) | The drawer is still one element: `sidebar` has `is-drawer`, sits at x 0 and is 240 px wide, with the scrim closing it | pass, 2026-11-19 |
| `[F-DESK-102]` the chrome is dark in the dark theme (changed) | The status bar is on the panel surface (`topbar`), no longer the sidebar well; canvas and sidebar keep their own | pass, 2026-11-19 |
| `[F-DESK-104]` bars, controls and panels have the design sizes (changed) | Top bar 52, icon button 40 x 40, tab strip 48 with a 40 x 40 "+" and 40 px pills, file chip 40, search bar 48, page box 48 x 32 (status bar 28, cell bar and sheet tabs 32, sidebar 240 as before) | pass, 2026-11-19 (first run failed on the old numbers 48, 36, 44, 28; the spec was updated to the design) |
| `[F-DESK-105]` type follows the design system (unchanged) | Sizes, weights and the mono face | pass, 2026-11-19 (failed once as a cascade of `[F-DESK-104]`, no document was open) |
| `[F-DESK-170]` tab strip (changed) | The strip is 48 px and sits above the top bar's 8 px margin; the active tab is drawn with the brand gradient and an inactive one has none | pass, 2026-11-19 |
| `[F-DESK-175]` the strip at phone width (code fix) | With five tabs at 480 px the strip overflows by 6 px (the design's 6 px gaps); the active pill, close button included, is scrolled into view, also after the window is resized. First run failed: the strip revealed only the label button and only on activation | pass, 2026-11-19 |
| `[F-DESK-88]` large file progress (changed) | The loading bar is 4 px high and drawn with the brand gradient | pass, 2026-11-19 (failed once on the old 2 px) |

Specs that were not changed and were run on the same build on 2026-11-19, all passing: `01-shell` 22/22, `02-word` 21/21, `03-sheet` 18/18, `04-slides` 14/14, `07-keyboard` 9/9, `10-pdf` 17/17, `11-vector` 14/14, `12-design` 15/15, `14-sharpness` 10/10. Not run: `09-performance` and `16-memory`.

### Fractional display scaling (`specs/17-fractional-scale.spec.mjs`, new)

| Case | What it checks | Latest result |
|---|---|---|
| `[F-DESK-196]` a Word page at fit width never scrolls sideways at 1.25x and 1.5x | The window runs at the fractional pixel ratio; at 39 window widths (desktop layout every 2 px, then tablet and phone widths) the paged viewport has no horizontal scrollbar and no sideways room. Windows at 125% and 150% scaling showed a stray 14 px scrollbar before: pages rounded up to device pixels made the content up to a device pixel wider than the viewport, and the integer `clientWidth` overstated the real width | **pass, 2026-11-19: 2/2 (1.25x and 1.5x).** Against the original code the same scenarios failed: 21 of 39 widths at 1.25x and 4 of 39 at 1.5x |
| `[F-DESK-196]` a page zoomed in beyond the width still scrolls sideways | After three zoom-in steps the content can move sideways and the scrollbar is there, so the fix does not hide real overflow | pass, 2026-11-19 (both ratios) |

After the fix the spec was run together with `06-layout` 14/14, `02-word` 21/21, `14-sharpness` 10/10, `08-visual` 18/18 and `15-search` 9/9 on the same build, so no baseline needed a refresh; the VS Code `11-visual` spec also passed 6/6.

<!-- APPEND-HERE -->
