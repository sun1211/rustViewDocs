# ViewDocs Desktop E2E Test Report

Folder: `apps/desktop/e2e/`

## What these tests are

- **E2E (end-to-end)** tests start the real built desktop app (Electron), open real documents, and check what the user sees.
- **Electron** runs the app as a desktop window. **Playwright** drives that window the way a user would.
- **Fixture** means a test document or generated file prepared before the test (for example a sample Word, Excel, PDF or slide file).
- **Visual** tests also compare screenshots with stored baseline images.
- **Expectation** is what the test checks at the end. If it fails, the test fails.
- Every case below is written the same way: **Input** (the fixture or state it starts from), **Flow** (the steps it performs, numbered), **Purpose** (what breaking it would mean) and **Expected output** (what the test asserts), then the **Latest result** with its date.

## How they run

Run from `apps/desktop`:

| Command | What it does |
|---|---|
| `pnpm e2e` | Builds the app, then runs the E2E specs in `e2e/specs/` through `e2e/run.mjs` |

Shared helpers live in `e2e/lib/`: `harness.mjs` (launches the app and opens documents) and `visual.mjs` (screenshot comparison). `fixtures.mjs` and the `make-*.mjs` scripts generate the test documents. `perf.mjs`, `soak.mjs`, `long-soak.mjs`, `startup.mjs` and the `bench-*.mjs` scripts are benchmarks, not tests, and are not documented here.

## Summary

<!-- SUMMARY -->

## Test cases

Each suite also ends with one extra check, `<suite>: no console errors or page errors`, which fails the suite if the page logged a CSP violation, a React error or a failed request. It is counted in the pass totals below (`18/18` for `08-visual` is 12 cases plus 6 suite checks) but is not a case of its own.

### Excel formula bar (`specs/03-sheet.spec.mjs`)

#### `[F-DESK-45]` opens a workbook (changed)

- **Input:** `Budget 2026.xlsx` (fixture `budget`): a Sales sheet of 81 rows × 7 columns, three sheet tabs of which one is hidden.
- **Flow:** 1) Open the workbook and wait for the grid canvas. 2) Read the file chip, the cell address and formula, the pager and Fit controls, one pixel of the header row, the sheet tabs, the status bar, and every editable element inside the sheet viewer. 3) Read the tag and `aria-readonly` of the formula text, and the cell bar's text.
- **Purpose:** Guards the basic workbook screen (painted grid, frozen blue header, cell bar, tabs, no pager) and that the formula bar is a read-only text area, no longer a `SPAN`.
- **Expected output:** The file chip says "View only". The address is `A1` and the formula text is `Region`. There is no pager input and no Fit dropdown. The header pixel is the accent blue. There are three sheet tabs. The status bar says "Sales, 81 rows × 7 columns" and "100%". The sheet viewer holds no `input`, `textarea` or `contenteditable`. The formula text is a `TEXTAREA` with `aria-readonly="true"`, and the cell bar says "read-only".
- **Latest result:** pass, 2026-11-16.

#### `[F-DESK-195]` the formula bar keeps long text whole (new)

- **Input:** `Long text.xlsx` (fixture `longText`): A1 is a 630-character sentence ending `END-OF-TEXT`, A2 is a long formula `=IF(TRUE,…END-OF-FORMULA","")`, A3 is three lines (`first line`, `second line`, `third line`). A1 is selected on open.
- **Flow:** 1) Open the workbook. 2) Read the formula field: tag, `aria-readonly`, whole value, and whether it overflows sideways. 3) Click into the field and press the line-end key (`Cmd+Right` on macOS, `End` elsewhere). 4) Press `ArrowLeft` twice, then the select-to-start key (`Cmd+Shift+Left` or `Shift+Home`), the start key, and `Ctrl/Cmd+A`. 5) With everything selected, type `zzz` and press Backspace, Delete, Enter and `Ctrl/Cmd+X`. 6) Clear the clipboard and press `Ctrl/Cmd+C`. 7) Click the chevron to open the bar, measure it, click it again. 8) Go to A2, then A3 (`Ctrl/Cmd+G`), read the field, and open the chevron on A3.
- **Purpose:** Guards that long cell text is shown whole and can be selected and copied from the formula bar, while the bar stays a viewer that refuses every edit.
- **Expected output:** The field is a read-only `TEXTAREA` that holds all 600+ characters and scrolls sideways. After the line-end key the caret is at the end and the tail is scrolled into view. The arrows move the caret one character; `Shift` selects back to the start; the start key leaves a caret at 0; `Ctrl/Cmd+A` selects all. Typing, Delete, Enter and cut change nothing and the selection stays whole. `Ctrl/Cmd+C` puts the selected text (not the cell range) on the clipboard and shows no "Copied" toast. The open bar is more than 40 px taller, wraps with no sideways scroll, and closes back to its first height. A2 shows its leading `=` and its tail. A3 keeps its line breaks, shows one line closed and all three open.
- **Latest result:** pass, 2026-11-16 (three full runs of `--spec=03-sheet`, 18/18 each). An earlier first run of `03-sheet`, while the field was still a plain read-only text area, failed this case (Chromium does not move the caret in a read-only field, so the field was changed to a real text area whose edits are refused) and `[F-DESK-59]` (the `A1` check after opening the chart workbook); `[F-DESK-59]` has passed in all later runs.

### Visual baselines (`specs/08-visual.spec.mjs`)

Every case compares screenshots with the baselines in `visual/baselines/darwin/*.png`; a picture fails when more than 0.4% of its pixels differ. Unless a case says "light only", each picture is taken in the light and then the dark theme (`<name>.light`, `<name>.dark`). The theme is switched by saving it through the E2E-only renderer hook (`setTheme`), not by emulating the system, because the app has no Auto theme any more (see "Two themes only" below). All twelve cases share one result.

**Latest result for all twelve cases: pass, 2026-11-19, 18/18 (12 cases and 6 suite checks), after the baselines were refreshed.** They were regenerated for design revision 2 (floating panels, gradient tab, action button, 28 px dialogs): 84 PNGs changed across `08-visual` and the palette scenarios of `15-search`, all reviewed on screen (Word light and dark, tablet drawer, phone, home, dialog). Rerun without `--update-baselines` right after: 18/18 and `15-search` 9/9, so they are stable. The seven failures of 2026-11-16 (the old tab strip, which these baselines no longer contain) are gone with the refresh.

#### `[F-DESK-140]` home screen, empty and with recent files

- **Input:** No document, then `Quarterly report.docx`, `Notes.txt`, `Budget 2026.xlsx` and `Pitch deck.pptx`.
- **Flow:** 1) Resize to 1280 × 800 and compare the empty home screen. 2) Open the four documents in that order, go home, wait for the recent list, compare again.
- **Purpose:** Guards the look of the home screen without and with recents.
- **Expected output:** `home-empty` and `home-recents` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-141]` the drop veil over an open document

- **Input:** `Notes.txt` open; `Quarterly report.docx` dragged over the window.
- **Flow:** 1) Open `Notes.txt` and send a drag-enter with the report file through the DevTools protocol. 2) Wait for the veil and compare. 3) Cancel the drag.
- **Purpose:** Guards the "Release to open" veil.
- **Expected output:** `drop-veil` matches its baseline and the veil goes away after the drag is cancelled.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-142]` the error screen for a file that cannot be read

- **Input:** The `broken` fixture (not a document).
- **Flow:** 1) Open it and wait for the full-screen error. 2) Compare. 3) Click "Choose another file" with the picker scripted to cancel.
- **Purpose:** Guards the error screen and its way back.
- **Expected output:** `error-corrupt` matches its baseline and the home screen shows again.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-143]` Word: continuous view, the outline, search highlights

- **Input:** `Quarterly report.docx`, then `Style guide.docx`.
- **Flow:** 1) Open the report and compare the continuous view with the thumbnail sidebar. 2) Open the guide, show its outline tab and compare. 3) Back on the thumbnails, search "Purpose" and compare.
- **Purpose:** Guards the Word reading screen, the outline and the search marks.
- **Expected output:** `word-continuous`, `word-outline` and `word-search` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-144]` Word: single page, two pages, dark and sepia paper, the status bar

- **Input:** The Word document left open by the previous case.
- **Flow:** 1) Cycle the layout to "Single page" and "Two pages" and compare each, then back to "Continuous". 2) Cycle the paper to "Dark" and "Sepia", comparing each in the light theme only, then back to "White". 3) Turn the status bar on if it is off and compare.
- **Purpose:** Guards the page layouts, the paper colours and the status bar.
- **Expected output:** `word-single`, `word-facing`, `word-status-bar` (both themes) and `word-paper-dark`, `word-paper-sepia` (light only) match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-145]` Word: the zoom menu, the More menu, the Go to popover

- **Input:** The Word document left open by the previous case.
- **Flow:** 1) Open the zoom menu, compare, close it. 2) Open the More menu, compare, close it. 3) Press `Ctrl/Cmd+G`, compare the popover, press Escape.
- **Purpose:** Guards the three menus of the Word screen.
- **Expected output:** `word-zoom-menu`, `word-more-menu` and `word-goto` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-146]` Excel: a workbook, a selection, a chart workbook, search, the More menu

- **Input:** `Budget 2026.xlsx`, then `Chart and links.xlsx` (fixture `sheetFeatures`).
- **Flow:** 1) Open the budget and compare. 2) Click a cell and compare. 3) Search "Product C" and compare, close the find bar. 4) Open the More menu, compare, close it. 5) Go home, open the chart workbook, compare.
- **Purpose:** Guards the workbook screen, its selection and search marks, its menu, and a sheet with a chart, links and number formats.
- **Expected output:** `sheet-budget`, `sheet-selection`, `sheet-search`, `sheet-more-menu` and `sheet-features` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-147]` PowerPoint: the slide, notes, the slide grid, the slide show

- **Input:** `Pitch deck.pptx`, with the full-screen request stubbed so the show does not grow to the screen's size.
- **Flow:** 1) Open the deck and compare the slide. 2) Press `n`, compare the notes strip, press `n`. 3) Press `g`, compare the slide grid, press `g`. 4) Press `F5`, compare the show (light only), press Escape.
- **Purpose:** Guards the slide view, notes, grid and show.
- **Expected output:** `slides-deck`, `slides-notes`, `slides-grid` (both themes) and `slides-show` (light only, the stage is black in both themes) match their baselines, and the show closes.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-148]` dialogs: password (also wrong), link, font notice, properties, shortcuts

- **Input:** The `secret` fixture (password protected), `Quarterly report.docx`, `Style guide.docx`; the browser is stubbed so no link opens.
- **Flow:** 1) Open the secret file and compare the password dialog over its scrim, then as a clip. 2) Type a wrong password and compare the "wrong" state; cancel. 3) Open the report, compare the font notice, OK it. 4) Open the properties and the shortcut list, compare each. 5) Open the guide, click its first web link, compare the link question, cancel.
- **Purpose:** Guards every dialog the app shows (design revision 2 gave them a 28 px radius).
- **Expected output:** `dialog-password-scrim`, `dialog-password`, `dialog-password-wrong`, `dialog-warnings`, `dialog-info`, `dialog-shortcuts` and `dialog-link` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-149]` the large-file question

- **Input:** `Quarterly report.docx` with the soft size limit set to 1 KB and the hard limit to 60 KB.
- **Flow:** 1) Open the report and wait for the question. 2) Compare it. 3) Click Cancel.
- **Purpose:** Guards the "this file is large" question; cancelling is not an error.
- **Expected output:** `dialog-large` matches its baseline and the question closes.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-150]` tablet: Word with the sidebar drawer, a workbook, a deck

- **Input:** Window of 800 × 1000; `Quarterly report.docx`, `Budget 2026.xlsx`, `Pitch deck.pptx`.
- **Flow:** 1) Open the report and compare. 2) Open the sidebar drawer, compare, close it by clicking the scrim. 3) Go home and compare the home screen. 4) Open the workbook, compare; open the deck, compare.
- **Purpose:** Guards the tablet layouts.
- **Expected output:** `tablet-word`, `tablet-word-drawer`, `tablet-home`, `tablet-sheet` and `tablet-slides` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

#### `[F-DESK-151]` phone: home, Word, a workbook, a deck, the More menu

- **Input:** Window of 480 × 800; the same three documents.
- **Flow:** 1) Compare the home screen. 2) Open the report, compare, open the More menu (a sheet of actions on a phone), compare, close it. 3) Open the workbook, compare; open the deck, compare.
- **Purpose:** Guards the phone layouts.
- **Expected output:** `phone-home`, `phone-word`, `phone-more-menu`, `phone-sheet` and `phone-slides` match their baselines.
- **Latest result:** pass, 2026-11-19 (whole `08-visual` run, 18/18, baselines refreshed; see above).

### Design revision 2: floating panels, gradient tab, action button (specs `05-dialogs`, `06-layout`, `13-tabs`)

`[F-DESK-95]` to `[F-DESK-97]` walk through the same eight window sizes: `1280 × 860` and `1200 × 800` (desktop), `1199 × 800`, `900 × 700` and `768 × 700` (tablet), `767 × 700`, `600 × 800` and `480 × 800` (phone). Each of them puts the window back to 1280 × 860 at the end.

#### `[F-DESK-95]` Word at every width (unchanged)

- **Input:** `Quarterly report.docx`.
- **Flow:** 1) Open the report. 2) At each of the eight window sizes, check overflow and the layout of that size class. 3) On a tablet size, open the zoom menu, press Escape, open the sidebar with its toggle, measure it, then click at the right edge to close it.
- **Purpose:** Guards that the full layout starts at 1200 px, the sidebar becomes a drawer and the fit options merge into the zoom menu from 768 px, and the phone layout is compact. With design revision 2 it also guards that the drawer is still one element.
- **Expected output:** At every width the page, body and top bar do not overflow sideways, and the status bar and paged viewport exist. Desktop: the sidebar sits beside the canvas (not `is-drawer`), the Fit dropdown, zoom level, full-screen button and view-only badge exist, there is no floating page chip. Tablet: the sidebar is closed, there is no Fit dropdown but a zoom level and the badge, the zoom menu holds Fit width, Fit page and Actual size, the opened sidebar has `is-drawer`, sits at x 0 and is 240 px wide (±1), a scrim exists, and clicking the right edge removes the drawer. Phone: no zoom, Fit, full-screen or badge; the page input, search, More and sidebar toggle exist; the page chip reads `n / m`.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-96]` Excel at every width (unchanged)

- **Input:** `Budget 2026.xlsx`.
- **Flow:** 1) Open the workbook. 2) At each of the eight sizes, check overflow, the bars, the read-only label and the zoom control. 3) Below desktop width press `F4`, check that the sheet list is a drawer, then click at the right edge.
- **Purpose:** Guards that a workbook keeps its cell bar, sheet tabs and quick stats at every width, and that its sheet list becomes a drawer on narrow windows.
- **Expected output:** At every width there is no sideways overflow; the cell bar, sheet tabs and grid exist; there is no pager and no Fit dropdown. Phone: the read-only label is hidden (`display: none`), there is no zoom and no full-screen button. Otherwise the label is shown and the zoom exists. Tablet and phone: `F4` shows the sheet list in a sidebar with `is-drawer`, and a click at the right edge removes it.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-97]` PowerPoint at every width (unchanged)

- **Input:** `Pitch deck.pptx`.
- **Flow:** 1) Open the deck. 2) At each of the eight sizes, check overflow, the notes strip and slide, the Present button, the Fit dropdown, the zoom label height and the thumbnail sidebar. 3) Return to 1280 × 860 and go home.
- **Purpose:** Guards that Present stays on tablet and desktop and goes on the phone, and that notes and thumbnails adapt.
- **Expected output:** At every width there is no sideways overflow and the notes panel and one page frame exist. Phone: no Present and no zoom. Otherwise Present exists, the Fit dropdown exists only on desktop, and the zoom label is at most 32 px high (one line). The thumbnail sidebar is open on desktop and closed below.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-102]` the chrome is dark in the dark theme (changed)

- **Input:** The state left by the previous case `[F-DESK-101]`: the dark theme on, `Notes.txt` open.
- **Flow:** 1) Read the computed background of the top bar, canvas, sidebar and status bar. 2) Read the page canvas colour and the page box background. 3) Read the search colour variables.
- **Purpose:** Guards that the chrome follows the dark theme while pages stay white. With design revision 2 the status bar is a floating pill on the panel surface, no longer the sidebar well.
- **Expected output:** The top bar and the status bar use the dark `topbar` colour, the canvas and sidebar use their own dark colours, the page paper is white (every channel above 245), the page box is `rgb(255, 255, 255)`, and `--hit` is `#FFF475` and `--hit-current` is `#FF9632`.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-104]` bars, controls and panels have the design sizes (changed)

- **Input:** `Budget 2026.xlsx`, then `Quarterly report.docx`.
- **Flow:** 1) Open the workbook and measure the bars and buttons. 2) Press `Ctrl/Cmd+F` and measure the search bar, press Escape; press `F4` and measure the sidebar, press `F4`. 3) Go home, open the report, and measure its sidebar, page box, thumbnails and the gap between two pages.
- **Purpose:** Guards the pixel sizes of the design system.
- **Expected output:** Top bar 52 px, status bar 28, cell bar 32, sheet tabs 32, top bar icon button 40 × 40, tab strip 48 with a 40 × 40 "+" and 40 px tabs, file chip 40, search bar 48, sidebar 240 wide (in the workbook and in Word), page box 48 × 32, page thumbnails 120 wide, pages 16 px apart.
- **Latest result:** pass, 2026-11-19 (the first run failed on the old numbers 48, 36, 44, 28; the spec was updated to the design).

#### `[F-DESK-105]` type follows the design system (unchanged)

- **Input:** `Quarterly report.docx` (left open by the previous case), then `Budget 2026.xlsx`.
- **Flow:** 1) Read the computed font of the file chip and status bar. 2) Open the outline tab, read a tab, go back to the thumbnails. 3) Open the properties dialog, read its title, press Escape; read the body font size. 4) Go home, open the workbook, read the cell address font.
- **Purpose:** Guards the font family, sizes and weights of the design system.
- **Expected output:** File chip 13 px at weight 500 in Inter or the system sans stack; status bar 12 px on a 16 px line; sidebar tab 13 px at 500; dialog title 16 px at 500; body 14 px; the cell address uses a monospace face.
- **Latest result:** pass, 2026-11-19 (failed once as a cascade of `[F-DESK-104]`, no document was open).

#### `[F-DESK-170]` tab strip (changed)

- **Input:** The home screen, then `Quarterly report.docx`, `Budget 2026.xlsx` and `Pitch deck.pptx` opened in that order.
- **Flow:** 1) Start on the home screen and look for the strip. 2) Open the three files and read the tab names and the active one. 3) Measure the strip and the top bar. 4) Read the icons, `aria-selected` and the first tab's tooltip. 5) Read the background of the active and an inactive tab. 6) Go home.
- **Purpose:** Guards the tab strip of design revision 2: one tab per file, the active one drawn with the brand gradient.
- **Expected output:** No strip on the home screen. Three tabs in opening order, `Pitch deck.pptx` active. The strip is 48 px high and sits 8 px above the top bar. Every tab has an icon, `aria-selected` is `false, false, true`, the first tab's tooltip is `Quarterly report.docx`. The active tab has a `linear-gradient` background and an inactive one has none. The strip goes away when the last document closes.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-175]` the strip at phone width (code fix)

- **Input:** Five documents: `Quarterly report.docx`, `Review draft.docx`, `Style guide.docx`, `Budget 2026.xlsx`, `Pitch deck.pptx`; window of 480 × 800.
- **Flow:** 1) Open the five files and resize to 480 × 800. 2) Compare the page's scroll width with the window width. 3) Measure the "+" and check that the active tab is inside the strip's list. 4) Hover the "+", wait 900 ms, and measure its tooltip. 5) Resize to 1280 × 860 and go home.
- **Purpose:** Guards that with more tabs than fit, the strip scrolls inside itself instead of widening the page, and the "+" stays reachable.
- **Expected output:** The page never scrolls sideways, the "+" lies inside the window, the active tab is visible in the strip, and the tooltip stays inside the window.
- **Latest result:** pass, 2026-11-19 (the first run failed: the strip revealed only the label button and only on activation). Seen when fixing but **not asserted by the spec**: with five tabs at 480 px the strip overflows by 6 px (the design's 6 px gaps); the active pill, close button included, is scrolled into view, also after the window is resized.

#### `[F-DESK-88]` large file progress (changed)

- **Input:** `Tall sheet.xlsx` (fixture `tall`, 200,000 rows).
- **Flow:** 1) Start opening the file and wait for the loading bar. 2) Measure the bar, read its background, its role and look for the skeleton. 3) Wait for the document and the grid canvas, then look for the bar again. 4) Go home.
- **Purpose:** Guards that a large file shows progress while it opens.
- **Expected output:** While opening, the loading bar is 4 px high, drawn with the brand gradient, has `role="progressbar"`, and one page-shaped skeleton shows. Once the sheet is open the bar is gone.
- **Latest result:** pass, 2026-11-19 (failed once on the old 2 px).

Specs that were not changed and were run on the same build on 2026-11-19, all passing: `01-shell` 22/22, `02-word` 21/21, `03-sheet` 18/18, `04-slides` 14/14, `07-keyboard` 9/9, `10-pdf` 17/17, `11-vector` 14/14, `12-design` 15/15, `14-sharpness` 10/10. Not run: `09-performance` and `16-memory`.

### Two themes only: Light and Dark, no Auto (specs `01-shell`, `02-word`, `06-layout`, `08-visual`, `15-search`, 2026-11-19)

The app has two themes. A new install takes the system's theme once and saves it; after that only an explicit Light or Dark counts. Three things changed in the suite: `launch({ scheme })` pins the system scheme from the first page load (default `light`, Playwright's `colorScheme`), so a run no longer depends on how the machine is set; `setTheme(mode)` saves a theme through `window.__viewdocsSetTheme` (set by the renderer only in `--e2e` runs); and the picture specs use `setTheme` because emulating the system no longer changes the theme after the first launch.

**Latest result for the five specs: pass, 2026-11-19: `01-shell` 22/22, `02-word` 21/21, `06-layout` 14/14, `08-visual` 18/18 (against the existing baselines, no `--update-baselines`, no PNG changed), `15-search` 9/9.** Mobile `[F-MOB-61]` was changed too and has not been run (see the mobile report).

#### `[F-DESK-103]` a new install takes the system's theme once and saves it (changed)

- **Input:** A new install (empty data folder) on a dark system, then the same folder on a light system, `Notes.txt`.
- **Flow:** 1) Launch with the system scheme `dark`; the document wears the dark theme. 2) Open `Notes.txt` and read the theme row of the More menu. 3) Emulate a light system. 4) Quit and launch again with the same folder on a light system. 5) Cycle the theme row to Light, then emulate a dark system. 6) Quit and launch a new light install for the cases that follow.
- **Purpose:** Guards the rule that replaced Auto: the system decides once, the choice is saved, and neither a later system change nor a different system at the next launch moves it; an explicit Light wins over a dark system.
- **Expected output:** The first launch is dark and the row says "Dark". After the light emulation it is still dark. After the second launch (light system) it is dark. After choosing Light with a dark system it is light.
- **Latest result:** pass, 2026-11-19 (replaces the old case "Auto follows the system theme live").

#### `[F-DESK-101]` both themes set every colour token as a CSS variable (changed)

- **Input:** `Notes.txt`, a new install on a light system.
- **Flow:** 1) Check every light token. 2) Press the theme row once (Light to Dark; it took two presses when Auto existed) and check every dark token.
- **Purpose:** Guards the token values of both themes.
- **Expected output:** Each `--token` equals the design system value in the active theme.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-16]` settings and recent files survive quitting and reopening (changed)

- **Input:** `Quarterly report.docx`, `Budget 2026.xlsx`, a new install on a light system.
- **Flow:** 1) Press the theme row once (Dark) and hide the sidebar. 2) Open the workbook and quit. 3) Launch again with the same folder on a light system.
- **Purpose:** Guards that the saved theme, not the system's, comes back, with the sidebar state and both recents.
- **Expected output:** The theme is dark although the system is light; the recents are Budget then Quarterly; the sidebar stays closed.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-35]` paper colours; pages stay white when the app theme is dark (changed)

- **Input:** `Quarterly report.docx`, a new install on a light system.
- **Flow:** 1) Read the white paper, cycle to Dark and Sepia paper, back to White. 2) Press the theme row once (Dark), read the canvas; press it again (back to Light).
- **Purpose:** Guards the paper colours and that a dark app theme leaves the page white. Sepia paper stays; only the Auto app theme was removed.
- **Expected output:** Paper white, then dark, then sepia, then white; with the dark theme on, the page canvas is still white; the second press returns to Light.
- **Latest result:** pass, 2026-11-19.

#### `[F-DESK-190]` the palette in the light and the dark theme (changed)

- **Input:** Three open documents (a report, a workbook, a deck).
- **Flow:** As before for each theme; the theme is now saved with `setTheme` instead of emulating the system.
- **Purpose:** Guards the palette pictures in both themes.
- **Expected output:** `palette-default` and `palette-hits`, light and dark, match their baselines.
- **Latest result:** pass, 2026-11-19 (9/9 of `15-search`, baselines unchanged).

### Fractional display scaling (`specs/17-fractional-scale.spec.mjs`, new)

Both cases run twice, once with the window forced to a device pixel ratio of 1.25 and once of 1.5 (`--force-device-scale-factor`), which is what Windows at 125% and 150% scaling gives.

#### `[F-DESK-196]` a Word page at fit width never scrolls sideways at 1.25x and 1.5x

- **Input:** `Quarterly report.docx` at "fit width" (the default), in a window at pixel ratio 1.25, then 1.5.
- **Flow:** 1) Open the report and confirm the window's pixel ratio. 2) For each of 39 content widths (every 2 px from 1200 to 1260, then 1111, 1001, 900, 861, 768, 700, 601 and 480; height 800) set the window size, wait 600 ms, and read the paged viewport's horizontal scrollbar height and how far its content can move sideways. 3) Put the window back to 1280 × 860.
- **Purpose:** Guards the fix for a stray horizontal scrollbar on Windows at 125% and 150% scaling: pages rounded up to device pixels made the content up to a device pixel wider than the viewport, and the integer `clientWidth` overstated the real width.
- **Expected output:** The window reports the ratio asked for, and at all 39 widths the scrollbar height is 0 and the sideways room is 0.
- **Latest result:** **pass, 2026-11-19: 2/2 (1.25x and 1.5x).** Against the original code the same scenarios failed: 21 of 39 widths at 1.25x and 4 of 39 at 1.5x. The windows showed a stray 14 px scrollbar before the fix.

#### `[F-DESK-196]` a page zoomed in beyond the width still scrolls sideways

- **Input:** The report left open by the previous case, at the same pixel ratio.
- **Flow:** 1) Press `Ctrl/Cmd+=` three times and wait 800 ms. 2) Read the scrollbar height and the sideways room. 3) Go home.
- **Purpose:** Guards that the fix does not hide real overflow.
- **Expected output:** The content can move more than 50 px sideways and the scrollbar is there.
- **Latest result:** pass, 2026-11-19 (both ratios).

After the fix the spec was run together with `06-layout` 14/14, `02-word` 21/21, `14-sharpness` 10/10, `08-visual` 18/18 and `15-search` 9/9 on the same build, so no baseline needed a refresh; the VS Code `11-visual` spec also passed 6/6.

<!-- APPEND-HERE -->
