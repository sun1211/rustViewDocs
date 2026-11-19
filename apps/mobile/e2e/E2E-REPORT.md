# ViewDocs Mobile E2E Test Report

Folder: `apps/mobile/e2e/`

## What these tests are

- **E2E (end-to-end)** tests install the real mobile app on an iOS simulator or Android emulator, tap through the real screens, and check what the user sees.
- **Detox** is the framework that drives the app on the device.
- **Fixture** means a test document generated before the run (`e2e:fixtures`).
- **Real** tests (`e2e/real/`) run the shipping build with no test hooks. The other specs run an E2E build that has test hooks.
- **Expectation** is what the test checks at the end. If it fails, the test fails.
- Every case below is written the same way: **Input** (the fixture or state it starts from), **Flow** (the steps it performs, numbered), **Purpose** (what breaking it would mean) and **Expected output** (what the test asserts), then the **Latest result** with its date.

## How they run

Run from `apps/mobile`:

| Command | What it does |
|---|---|
| `pnpm e2e:ios` | Builds the iOS release E2E app, then runs the specs on the simulator |
| `pnpm e2e:ios:debug` | Same, with a debug build (needs `pnpm start:e2e` running in another terminal) |
| `pnpm e2e:ios:tablet` | Runs on an iPad simulator |
| `pnpm e2e:android` | Runs on an Android emulator (release build) |
| `pnpm e2e:android:debug` | Same, with a debug build (needs `pnpm start:e2e` running and a booted emulator; see `docs/convention.md` §21) |
| `pnpm e2e:real:ios` | Runs `e2e/real/` against the shipping build |

Fixtures are regenerated with `pnpm e2e:fixtures`. Shared driver code lives in `e2e/support/driver.ts`.

## Summary

<!-- SUMMARY -->

Latest full runs, 2026-11-17, Debug E2E build served by Metro (`pnpm start:e2e`):

| Platform | Device | Result |
|---|---|---|
| iOS | iPhone 17, iOS 26.5 simulator | pass: 9 of 9 spec files, 49 of 49 cases (24 min). Run twice that day: before and after the Android changes, same result |
| Android | Pixel 5, Android 15 (API 35) emulator, arm64, 3 GB RAM | pass with one gap: 48 of 49 cases pass, 1 is skipped on purpose (`[F-MOB-29]`, pinch). Not one uninterrupted run: the full run had 1 failure (`[F-MOB-38]`, an idle time limit), fixed, and `03-sheet.e2e.ts` was re-run alone (9 of 9) |

Android was run for the first time on this date. The Android project had no Detox set-up and could not start the engine; the changes are listed
in the Android section below.

## Test cases

Every spec in `specs/` starts each case from a wiped app (`launchFresh`: relaunch the process, reset settings, recents and imported files, wait for the home screen); `real/00-boot` starts from a fresh install of the shipping build instead. **Opening a fixture** (`openFixture`) means the way a picked file opens: the fixture is copied into the app's sandbox and opened through the host, then the document's warnings dialog (a replaced font, a skipped picture) is dismissed if it shows. **A drawn page** means the page canvas is mounted and at least one engine bitmap reached the UI's cache (`ui-bitmap-entries` above 0): Detox cannot read the pixels of a Skia view, so that probe is the evidence that pixels arrived.

Builds named in the results: **Debug** is the Debug E2E build served by Metro; **e2eRelease** is the Android release code with the debug key and the debug manifest's `INTERNET` (minified by R8 since 2026-11-17). Devices: iPhone 17 (iOS 26.5 simulator) and Pixel 5 (Android 15, API 35 emulator).

### Home screen (`specs/01-home.e2e.ts`)

#### `[F-MOB-20]` a fresh install shows the home screen

- **Input:** A wiped app.
- **Flow:** 1) Launch the wiped app. 2) Look for the Open file button and the texts "Open a document", "Word" and "PowerPoint". 3) Look for the recent list. 4) Read the engine `status`.
- **Purpose:** Guards the first screen a new user sees.
- **Expected output:** The Open file button and the three texts are visible, the recent list does not exist, and `status` is `ready`.
- **Latest result:** iOS Debug pass, Android Debug pass (4/4 of `01-home` re-run after `INTERNET` and the localhost cleartext rule moved to `src/debug`), Android e2eRelease (minified) pass; 2026-11-17.

#### `[F-MOB-21]` the Open file button asks the picker and opens what it answers

- **Input:** The `report` fixture (`Quarterly report.docx`, eight pages), queued as the picker's answer.
- **Flow:** 1) Queue the picker answer, tap Open file. 2) Dismiss the "Shown with some changes" dialog. 3) Wait for the Word screen and a drawn page. 4) Read `active`, `kind` and `count`.
- **Purpose:** Guards the open path from the button through the picker to the first page.
- **Expected output:** The Word screen exists and its first page is drawn; `active` is `Quarterly report.docx`, `kind` is `word`, and the page count is above 1.
- **Latest result:** iOS Debug pass, Android Debug pass, Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-22]` a cancelled picker leaves the home screen as it was

- **Input:** No picker answer queued, so the test double cancels.
- **Flow:** 1) Tap Open file. 2) Look for the button again and read `docs`.
- **Purpose:** Guards that cancelling the system picker is not an error and opens nothing.
- **Expected output:** The Open file button is still visible and `docs` is `0`.
- **Latest result:** iOS Debug pass, Android Debug pass, Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-23]` an opened file is remembered

- **Input:** The `report` and `budget` fixtures.
- **Flow:** 1) Open `report` and wait for the Word screen. 2) Open `budget`; `docs` is `2`. 3) Relaunch the app keeping its data (a user quitting and coming back). 4) Wait for the recent list and read `recents`. 5) Terminate the app.
- **Purpose:** Guards that recents are saved to the settings file and read back on start, newest first.
- **Expected output:** The recent list shows, and `recents` is `Budget 2026.xlsx|Quarterly report.docx`.
- **Latest result:** iOS Debug pass, Android Debug pass (4/4 of `01-home` re-run, see `[F-MOB-20]`); Android e2eRelease **fail, open** (see "Android with R8 on"); 2026-11-17.

### Word (`specs/02-word.e2e.ts`)

Unless a case says otherwise, each starts by opening the `report` fixture (eight pages) and waiting for the Word screen. The pages are about 1000 layout px tall at the phone's fit-width zoom.

#### `[F-MOB-24]` the first page is drawn and the chip says which page of how many

- **Input:** `report`.
- **Flow:** 1) Wait for a drawn page. 2) Read the labels of the page indicator and the position chip.
- **Purpose:** Guards the first view of a Word document and its position display.
- **Expected output:** The page indicator's label is "Page 1 of 8" and the chip's label is "1 / 8".
- **Latest result:** iOS Debug pass; Android Debug pass (it failed first until `existsId` took the first matching view, since the page canvases match several views; also re-run after the package id change to `com.docsview.app`); Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-25]` scrolling moves the page chip on

- **Input:** `report`.
- **Flow:** 1) Scroll the page list down by 2600 px (about page 3). 2) Read the chip text every 250 ms, for up to 15 s, while it still says "1 / 8".
- **Purpose:** Guards that the position chip follows the scroll.
- **Expected output:** The chip no longer says "1 / 8" and the page indicator is still visible.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-26]` the page box goes to a page, and an unknown page keeps the box open

- **Input:** `report`.
- **Flow:** 1) Tap the position chip; the page box opens. 2) Type 99 and tap Go. 3) Type 4 and tap Go.
- **Purpose:** Guards the "go to page" box and its refusal of a page that does not exist.
- **Expected output:** After 99 the box is still on screen; after 4 the chip's label is "4 / 8".
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-27]` the drawer shows page thumbnails; choosing one goes to that page

- **Input:** `report`.
- **Flow:** 1) Tap the sidebar toggle. 2) Wait for the drawer and its thumbnails. 3) Tap the third thumbnail.
- **Purpose:** Guards the thumbnail drawer.
- **Expected output:** The chip's label is "3 / 8" and the drawer is gone.
- **Latest result:** iOS Debug pass; Android Debug pass (it failed first until `existsId` took the first matching view, since the thumbnails match several views); Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-28]` the outline lists the headings; choosing one goes to its page

- **Input:** The `guide` fixture (headings and links).
- **Flow:** 1) Relaunch wiped and open `guide`. 2) Open the drawer and its Outline tab. 3) Look for the outline tree and the heading "Method". 4) Tap "Method". 5) Read the chip text.
- **Purpose:** Guards the outline and its jump to a heading's page.
- **Expected output:** The tree and "Method" are visible; afterwards the chip text does not start with "1 /" ("Method" starts on a new page).
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-29]` pinching out zooms in (iOS only)

- **Input:** `report`.
- **Flow:** 1) Read the zoom from the label of the paged viewport (`zoom N`). 2) Pinch outward, fast, at 0°. 3) Read the zoom every 250 ms, for up to 15 s, until it grows. 4) Wait for a drawn page.
- **Purpose:** Guards pinch-to-zoom and that the page is drawn again at the new scale.
- **Expected output:** The zoom after the pinch is greater than before and a page is drawn. The case runs only on iOS (`itOnIos`): Detox has no pinch gesture on Android (no `pinch`, no `pinchWithAngle`), so Jest reports it as **skipped**, not passed, and the pinch gesture is not tested on Android.
- **Latest result:** iOS Debug pass, 2026-11-17. Android: skipped.

#### `[F-MOB-30]` the More sheet changes the paper

- **Input:** `report`.
- **Flow:** 1) Tap More; the sheet exists and the paper row's label is "Paper, White". 2) Tap the paper row (it applies and closes the sheet). 3) Tap More again.
- **Purpose:** Guards the paper setting and that the sheet shows the new value.
- **Expected output:** The paper row's label is now "Paper, Dark".
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-31]` the properties dialog names the file; closing the file returns home

- **Input:** `report`.
- **Flow:** 1) Tap the file chip. 2) Look for the properties dialog and the text "Quarterly report.docx". 3) Tap Close file. 4) Look for the Open file button and read `docs`.
- **Purpose:** Guards the properties dialog and closing a document.
- **Expected output:** The dialog shows the file name; after Close file the home screen shows and `docs` is `0`. (The page count in the title is not asserted.)
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-32]` a link asks before opening and opens only after Open link

- **Input:** `guide`, whose first link is "web page" (`https://example.com/guide`).
- **Flow:** 1) Relaunch wiped, open `guide`, dismiss the warnings. 2) Tap the first link; the link dialog shows. 3) Tap Cancel and read `url-count`. 4) Tap the link again and tap Open link; read `opened-url`.
- **Purpose:** Guards that a document link never opens without a question, and shows its address.
- **Expected output:** The dialog shows `https://example.com/guide`; after Cancel `url-count` is `0`; after Open link `opened-url` is `https://example.com/guide`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

### Excel (`specs/03-sheet.e2e.ts`)

Fixtures: `budget` (frozen header row, 80 rows of numbers with SUM formulas, a Notes sheet and a hidden Archive sheet), `tall` (200,000 rows), `csv`. Not covered by Detox: the long-press text selection menu (it is native UI that Detox cannot drive), so "select and copy" on a phone is checked only as far as the text being `selectable` (`ui-native` test `[F-NATIVE-12]`), not by hand on a device.

#### `[F-MOB-33]` a workbook opens on its first sheet

- **Input:** `budget`.
- **Flow:** 1) Open the fixture. 2) Wait for the sheet screen and the grid canvas. 3) Read the cell address, look for the "Notes" tab label and read `kind`.
- **Purpose:** Guards that a workbook opens with the grid mounted, A1 selected and the sheet tabs listed.
- **Expected output:** The canvas is mounted, the address is `A1`, the "Notes" tab is visible and `kind` is `sheet`. The case does not check that hidden sheets are marked, and it does not check that the grid drew text: it only checks that the canvas exists.
- **Latest result:** iOS Debug pass (9/9 of `03-sheet`, 2026-11-16 and again after the font fix); Android Debug pass (9/9 re-run after the font fix); Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-34]` tapping the grid selects the cell under the finger

- **Input:** `budget`.
- **Flow:** 1) Open the fixture and wait for the canvas. 2) Tap the grid at x 150, y 70 (about 1.5 columns and 2.5 rows into the data). 3) Read the address every 250 ms, for up to 15 s, while it is `A1`.
- **Purpose:** Guards cell selection by touch.
- **Expected output:** The address is no longer `A1`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-35]` go to a cell names it, and the formula bar shows its formula

- **Input:** `budget`; G5 holds `=SUM(C5:F5)`.
- **Flow:** 1) Open the fixture. 2) Tap the address box, type `G5`, tap Go. 3) Read the address box's label and text. 4) Wait for the formula bar text.
- **Purpose:** Guards "go to cell" and the formula bar.
- **Expected output:** The address box's label is "Cell address" and its text is `G5`; the formula bar contains `SUM(C5:F5)`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-82]` the formula bar's chevron opens the formula text to every line and closes it again (new)

- **Input:** `budget`, at G5.
- **Flow:** 1) Open the fixture, go to G5, wait for the formula text. 2) Read the chevron's label. 3) Tap the chevron and read the label and the text. 4) Tap it again and read the label.
- **Purpose:** Guards the formula bar's open and close toggle on a phone.
- **Expected output:** The chevron's label is "Show the whole text"; after one tap it is "Show one line" and the formula text (`SUM(C5:F5)`) is still there; after a second tap the first label is back.
- **Latest result:** iOS Debug pass, 2026-11-16 (9/9 in `03-sheet`); iOS Debug and Android Debug pass again 2026-11-17 (9/9, after the font fix); Android e2eRelease pass.

#### `[F-MOB-36]` a reference that names no cell keeps the box open

- **Input:** `budget`.
- **Flow:** 1) Open the fixture, tap the address box, type `not a cell`, tap Go. 2) Look for the box. 3) Tap Cancel and read the address.
- **Purpose:** Guards the refusal of an invalid reference.
- **Expected output:** The go-to box is still on screen after Go; after Cancel the address is still `A1`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-37]` the sheet tabs switch sheets, and a new sheet starts at A1

- **Input:** `budget`.
- **Flow:** 1) Open the fixture, go to `C9`. 2) Tap the "Notes" tab. 3) Read the address; look for the canvas.
- **Purpose:** Guards sheet switching.
- **Expected output:** The address is `C9` before the switch and `A1` after it, and the canvas still exists.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-38]` far rows load on demand

- **Input:** `tall` (200,000 rows).
- **Flow:** 1) Open the fixture. 2) Go to `A150000`. 3) Read the address, then `render-bytes`, then wait up to 20 s for the formula bar text.
- **Purpose:** Guards that a huge sheet is reached at once and only the cells near the target are held.
- **Expected output:** The address is `A150000`, `render-bytes` is under 16 MiB (the host's cell bands stay small) and the formula bar contains `Item 150000`.
- **Latest result:** iOS Debug pass; Android Debug **failed in the full run, then pass** (see "Cases and test code changed for Android": the test is unchanged; opening the file keeps the JavaScript thread busy for about 90 s on the emulator and the idle limit was 60 s, now 240 s in debug builds; re-run 89 s for the case); Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-39]` a text-only workbook (CSV) opens as a sheet

- **Input:** The `csv` fixture.
- **Flow:** 1) Open the fixture. 2) Wait for the sheet screen and canvas. 3) Go to `A2` and wait for the formula bar text.
- **Purpose:** Guards that a CSV file is routed to the sheet screen.
- **Expected output:** The sheet screen and canvas exist and the formula bar contains `Alpha`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-40]` the More sheet offers gridlines for a workbook

- **Input:** `budget`.
- **Flow:** 1) Open the fixture. 2) Tap More and read the gridlines row's label. 3) Tap the row, then tap More again and read the label.
- **Purpose:** Guards the gridlines switch.
- **Expected output:** The label is "Gridlines, On" and then "Gridlines, Off". Recalculation, which the title also names, is not exercised.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

### PowerPoint (`specs/04-slides.e2e.ts`)

Each case opens the `deck` fixture: three slides (one hidden, a transition, click animations), notes on slides 1 and 3. The warnings dialog is dismissed first.

#### `[F-MOB-41]` the first slide is drawn and the bottom bar says 1 / 3

- **Input:** `deck`.
- **Flow:** 1) Wait for a drawn page. 2) Read `kind` and the slide position text.
- **Purpose:** Guards the first view of a deck.
- **Expected output:** A page is drawn, `kind` is `slides` and the bar says "1 / 3".
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-42]` Next and Previous step through the slides

- **Input:** `deck`.
- **Flow:** 1) Wait for a drawn page. 2) Tap Next twice. 3) Read Next's label. 4) Tap Previous.
- **Purpose:** Guards stepping with the bottom bar.
- **Expected output:** The bar says "2 / 3", then "3 / 3"; Next's label is still "Next slide"; after Previous it says "2 / 3". The case does not press Next again on the last slide, so "stop at the ends" is not asserted.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease (minified) **failed in the full run** (`no answer for e2e command read ui-bitmap-entries`), **pass when run alone**, treated as timing in a 29 minute run, not as R8; 2026-11-17.

#### `[F-MOB-43]` the slide grid lists every slide; choosing one goes to it

- **Input:** `deck`.
- **Flow:** 1) Wait for a drawn page. 2) Tap the grid button; the grid and its thumbnails exist. 3) Tap the third thumbnail.
- **Purpose:** Guards the slide grid.
- **Expected output:** The bar says "3 / 3". (That the grid closes is not asserted.)
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-44]` speaker notes are shown from the More sheet, read-only

- **Input:** `deck`, notes on slides 1 and 3.
- **Flow:** 1) Wait for a drawn page. 2) Tap More, tap Notes. 3) Read the notes text. 4) Tap Next and read it again.
- **Purpose:** Guards the notes panel and that it follows the slide.
- **Expected output:** The panel shows and contains "Open with the customer problem"; on slide 2 it says "No notes for this slide."
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-45]` Present starts a full-screen show

- **Input:** `deck`, whose slide 2 is hidden and whose slide 1 has click animations.
- **Flow:** 1) Wait for a drawn page and tap Present. 2) Wait for the show and its canvas; read `show`. 3) Tap Next up to six times, 600 ms apart, until `show` leaves `0`. 4) Read the show's count. 5) Tap Exit and read `show`.
- **Purpose:** Guards the slide show: animations first, hidden slides skipped, a way back.
- **Expected output:** `show` starts at `0`, becomes `2` (the hidden slide is skipped), the count says "3 / 3"; after Exit `show` is `none` and the slides screen exists.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease (minified) **failed in the full run** (`Expected "2"`), **pass when run alone**, treated as timing, not R8; 2026-11-17.

### Other kinds (`specs/05-other-kinds.e2e.ts`)

#### `[F-MOB-46]` a PDF opens and its first page is drawn

- **Input:** The `manual` fixture (PDF).
- **Flow:** 1) Open it. 2) Wait for the PDF screen and a drawn page. 3) Read `kind`.
- **Purpose:** Guards the PDF route.
- **Expected output:** The PDF screen exists, a page is drawn and `kind` is `pdf`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-47]` a vector art file opens and its artboard is drawn

- **Input:** The `poster` fixture (vector art).
- **Flow:** 1) Open it. 2) Wait for the vector screen and a drawn page. 3) Read `kind`.
- **Purpose:** Guards the vector route.
- **Expected output:** The vector screen exists, the artboard is drawn and `kind` is `vector`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-48]` an interface design opens and its first screen is drawn

- **Input:** The `design` fixture.
- **Flow:** 1) Open it. 2) Wait for the design screen, dismiss the warnings, wait for a drawn page. 3) Read `kind`.
- **Purpose:** Guards the design route.
- **Expected output:** The design screen exists, the first screen is drawn and `kind` is `design`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-49]` a plain text file opens as a document and a Markdown file draws its heading

- **Input:** The `text` and `markdown` (`Readme.md`) fixtures.
- **Flow:** 1) Open `text`; wait for the Word screen and a drawn page; read `kind`. 2) Open `markdown`; read `active`; wait for a drawn page.
- **Purpose:** Guards that text formats use the paged Word screen.
- **Expected output:** `kind` is `word` for the text file; `active` is `Readme.md` and its page is drawn.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-50]` a file whose extension lies is routed by its content

- **Input:** The `renamed` fixture: a workbook saved with a `.docx` name.
- **Flow:** 1) Open it. 2) Wait for the sheet screen. 3) Read `kind`.
- **Purpose:** Guards routing by content, not by extension.
- **Expected output:** The sheet screen exists and `kind` is `sheet`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

### Dialogs (`specs/06-dialogs.e2e.ts`)

Files are opened through the picker double, so the case can answer a dialog while it is up.

#### `[F-MOB-51]` a password-protected file asks for the password

- **Input:** The `secret` fixture (password protected).
- **Flow:** 1) Queue it as the picker's answer, tap Open file. 2) Wait for the password dialog, type a wrong password, tap Open. 3) Wait for the "wrong" message. 4) Type the fixture's password, tap Open. 5) Dismiss the warnings, wait for the Word screen, read `active`.
- **Purpose:** Guards the password question, its refusal of a wrong answer and the open with the right one.
- **Expected output:** The dialog appears; the wrong password shows the "wrong" message; the right one opens the document: the Word screen exists and `active` is `Secret.docx`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-52]` cancelling the password dialog opens nothing

- **Input:** `secret`.
- **Flow:** 1) Queue it, tap Open file, wait for the dialog. 2) Tap Cancel. 3) Look for the Open file button, read `docs`.
- **Purpose:** Guards the way out of the password dialog.
- **Expected output:** The home screen shows and `docs` is `0`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-53]` a file above the soft size limit asks before it is read

- **Input:** `report`, with the soft limit set to 1000 bytes.
- **Flow:** 1) Set the limit, queue `report`, tap Open file; the large-file dialog shows with the file name and its size (`Quarterly report.docx · 4.0 KB`, or the name field). 2) Tap Cancel; read `docs`. 3) Queue it again, tap Open file, tap the dialog's Open button. 4) Dismiss the warnings and wait for the Word screen.
- **Purpose:** Guards the "this file is large" question.
- **Expected output:** Cancelling leaves the home screen and `docs` at `0`; confirming opens the document.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-54]` a file above the hard limit is refused with a message naming the limit

- **Input:** `report`, with the hard limit set to 1000 bytes.
- **Flow:** 1) Set the limit, queue `report`, tap Open file. 2) Wait for the error screen, read its detail and `failure`.
- **Purpose:** Guards the hard size limit (documents are hostile input).
- **Expected output:** The detail contains "larger than this device can open" and `failure` is `error.limit`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-55]` a broken file and an old binary file each say what is wrong

- **Input:** The `broken` and `legacy` fixtures.
- **Flow:** 1) Queue `broken`, tap Open file; wait for the error screen and read its detail. 2) Tap Choose another file; wait for the Open file button. 3) Queue `legacy`, tap Open file; wait for the error screen and read its detail.
- **Purpose:** Guards the error screen's two messages and its way back.
- **Expected output:** The first detail contains "can't be opened"; the home screen comes back; the second contains "old binary".
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-56]` a document the reader approximated says so once

- **Input:** `report`.
- **Flow:** 1) Queue it, tap Open file. 2) Wait for the warnings dialog and the text "Shown with some changes". 3) Tap OK. 4) Wait for the Word screen.
- **Purpose:** Guards the "shown with some changes" notice.
- **Expected output:** The dialog lists the notice and OK closes it, leaving the Word screen.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

### Search (`specs/07-search.e2e.ts`)

#### `[F-MOB-57]` the find bar counts the matches of a query and steps through them

- **Input:** `report`.
- **Flow:** 1) Open it, tap the search button; the bar shows. 2) Type "Paragraph 1" and wait up to 20 s for a count containing " of ". 3) Tap Next and wait for the count to change. 4) Tap Close.
- **Purpose:** Guards in-document search on a phone.
- **Expected output:** The count reads "n of m", changes after Next, and the bar is gone after Close.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-58]` a query that matches nothing says so

- **Input:** `report`.
- **Flow:** 1) Open it, tap search, type "zzzzqqqq". 2) Wait up to 20 s for the count. 3) Read the Next arrow's label.
- **Purpose:** Guards the no-result state.
- **Expected output:** The count says "No results" and the Next arrow's label is "Next match". (That the arrows are disabled is not asserted.)
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-59]` a search hit in a workbook selects its cell

- **Input:** `budget`.
- **Flow:** 1) Open it and wait for the canvas; tap search, type "Product C". 2) Wait for a count containing " of ". 3) Wait for the address to leave `A1`. 4) Read `kind`.
- **Purpose:** Guards that a cell hit moves the selection and names the cell.
- **Expected output:** The count reads "n of m", the address is no longer `A1`, and `kind` is `sheet`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

### Layout and appearance (`specs/08-layout.e2e.ts`)

Each case starts upright (portrait), opens `report` and waits for a drawn page.

#### `[F-MOB-60]` rotating to landscape keeps the page being read

- **Input:** `report`.
- **Flow:** 1) Go to page 4. 2) Rotate to landscape and read the chip; wait for a drawn page. 3) Rotate back to portrait and read the chip.
- **Purpose:** Guards the reader's place across rotation.
- **Expected output:** The chip's label is "4 / 8" before the rotation, in landscape and back in portrait, and a page is drawn in landscape.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-61]` the dark theme changes the app, not the paper (changed)

- **Input:** `report`, a fresh install. The first launch saves the device's own theme (Light or Dark), so the case reads it first and does not depend on how the simulator or emulator is set.
- **Flow:** 1) Read `theme`; it must be `light` or `dark` (the first launch saved it), never `none`. 2) Tap More; the theme row says "Theme, Light" or "Theme, Dark" to match. 3) On a device in dark mode, tap the row once (to Light) and reopen More. 4) Tap the row so the theme is `dark`; read `theme`. 5) Reopen More and read the row's label. 6) Tap it (Dark goes back to Light; there is no Auto), wait for a drawn page, read the position text.
- **Purpose:** Guards the two-theme cycle, that the first launch saved a theme, and that pages stay drawn.
- **Expected output:** `theme` is `dark` after the presses, the row says "Theme, Dark", then `theme` is `light`, a page is drawn and the position text contains "/ 8".
- **Latest result:** **changed 2026-11-19 and not re-run.** It needs a device build (this machine has no CocoaPods install for iOS; Android needs an emulator), so the new flow is unverified. The last run of the old flow (Auto, Light, Dark) was iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17. The unit tests of the same rule pass: `[F-NATIVE-02]`, `[F-CORE-11]` and `[F-MOB-03]`.

#### `[F-MOB-62]` the status bar and the top bar do not overlap

- **Input:** `report`.
- **Flow:** 1) Tap the file chip. 2) Wait for the properties dialog and tap Done. 3) Dismiss the warnings.
- **Purpose:** Guards the safe-area inset: the chip can only be tapped if the top bar sits below the system clock and the notch.
- **Expected output:** The tap on the chip opens the properties dialog.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

### Settings (`specs/10-settings.e2e.ts`, new, not run)

The settings sheet of the phone home screen (plan MOB-27): the gear in the home top bar opens a tall bottom sheet; every row is a stored setting that is saved at once. Each case starts from a wiped app (`launchFresh`). The `read` hook gained the keys `view-paper`, `view-layout`, `view-markup`, `view-gridlines` and `view-status-bar`.

**Latest result for the five cases: not run (written 2026-11-19).** One attempt on the Android emulator (`android.emu.debug`) built the app (`BUILD SUCCESSFUL`) but ran against a Metro server that was already on port 8081 without the E2E hooks, so the first case failed at launch for that reason alone and the run was stopped; it says nothing about the cases. Detox fixes the debug port at 8081, so a run needs that port free and `pnpm start:e2e` running. The same behaviour is covered by the Jest cases `[F-NATIVE-13]` to `[F-NATIVE-16]` and the Vitest cases `[F-MOB-13]`, `[F-MOB-14]`, which pass.

#### `[F-MOB-83]` the home top bar opens the settings sheet with its four groups, and Done closes it

- **Input:** A fresh install on the home screen.
- **Flow:** 1) Tap the gear in the top bar; the sheet opens with Appearance and the theme and paper rows in view. 2) Scroll the body to the gridlines, Clear recent files and version rows; read "Version" plus the app version. 3) Tap Done.
- **Purpose:** Guards the way into the sheet and that all four groups exist.
- **Expected output:** The sheet exists, shows "Appearance", `setting-theme` and `setting-paper`, then the lower rows and the version text; after Done the sheet is gone and the Open file button shows.
- **Latest result:** not run, 2026-11-19.

#### `[F-MOB-84]` the theme chips save the choice at once, and it survives a restart

- **Input:** A fresh install (the first launch saved the device's own theme).
- **Flow:** 1) Read `theme` (`light` or `dark`). 2) Open the sheet, tap Dark, then Light, then Dark, reading `theme` each time. 3) Tap Done and relaunch the app; read `theme`.
- **Purpose:** Guards that the chips write the stored theme immediately and that it is kept.
- **Expected output:** `theme` follows each chip (`dark`, `light`, `dark`) and is `dark` after the relaunch.
- **Latest result:** not run, 2026-11-19.

#### `[F-MOB-85]` paper, layout and the three switches are saved as the settings they stand for

- **Input:** A fresh install on a phone.
- **Flow:** 1) Tap the Sepia paper chip and the Single page layout chip; read `view-paper` and `view-layout`; check that no Two pages chip exists. 2) Scroll to the switches; turn markup, gridlines and the status bar off, reading each stored value. 3) Turn the status bar back on. 4) Tap Done, relaunch, read paper, layout and markup.
- **Purpose:** Guards the mapping of every row to one stored setting, that a phone offers no spread, and persistence.
- **Expected output:** `view-paper` is `sepia`, `view-layout` is `single`, the switches read `false` and the status bar `true` again after a second press; after the relaunch paper is `sepia`, layout `single` and markup `false`.
- **Latest result:** not run, 2026-11-19.

#### `[F-MOB-86]` clearing the recent files asks first

- **Input:** `report`, opened once and then the app relaunched, so the home screen lists it.
- **Flow:** 1) Open the sheet and scroll to Clear recent files; read "1 file". 2) Tap the row; the question appears; tap Cancel; read `recents`. 3) Tap the row again and tap Clear; read `recents`. 4) Tap Done.
- **Purpose:** Guards that the names are only removed after an explicit yes, and that Cancel changes nothing.
- **Expected output:** After Cancel `recents` is still `Quarterly report.docx`; after Clear it is empty and the home screen has no recent list.
- **Latest result:** not run, 2026-11-19. Note: the Android release configuration has an open problem opening Word fixtures (see the notes on 2026-11-17); this case opens one, so run it on the debug configuration.

#### `[F-MOB-87]` About shows the version and opens the bundled fonts

- **Input:** A fresh install.
- **Flow:** 1) Open the sheet, scroll to the fonts row and read the version text. 2) Tap the fonts row; the page opens at its top. 3) Read the title, the Carlito row, scroll to the Noto Sans Math row. 4) Tap Back, then Done.
- **Purpose:** Guards the About group, the fonts page and that a page opens at its top.
- **Expected output:** "Version" plus the app version is visible; the fonts page shows "Bundled fonts", `font-carlito` and `font-noto-sans-math`; Back shows the theme row again; Done closes the sheet.
- **Latest result:** not run, 2026-11-19.

### Lifecycle (`specs/09-lifecycle.e2e.ts`)

#### `[F-MOB-64]` going to the background and coming back keeps the reader's place

- **Input:** `report`.
- **Flow:** 1) Open it and go to page 3. 2) Send the app to the device's home screen. 3) Launch it again without a new instance. 4) Read the chip, `active` and `status`.
- **Purpose:** Guards that the document survives a trip to the background.
- **Expected output:** The chip's label is "3 / 8", `active` is `Quarterly report.docx` and `status` is `ready`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-65]` a memory warning empties the host's bitmap cache

- **Input:** `report`.
- **Flow:** 1) Open it, wait for a drawn page and for `render-bytes` above 0. 2) Send a memory warning and read `render-bytes`. 3) Look for the page canvas. 4) Go to page 5 and wait for a drawn page.
- **Purpose:** Guards the low-memory path: the cache empties and pages are drawn again on demand.
- **Expected output:** `render-bytes` is `0` after the warning; the page canvas still exists; the chip says "5 / 8" and a page is drawn.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-66]` when the engine dies the app recovers

- **Input:** `report`, then `budget`.
- **Flow:** 1) Open `report`, dismiss the warnings, read `epoch`. 2) Send a crash command. 3) Look for the text "The viewer restarted." 4) Wait for `epoch` to grow; read `status`, `restarted` and `docs`. 5) Look for the Open file button, open `budget`.
- **Purpose:** Guards the engine supervisor's restart and its notice.
- **Expected output:** The notice shows; `epoch` grows; `status` is `ready`, `restarted` is `true`, `docs` is `0`; the home screen shows; the workbook opens on the sheet screen.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease **fail, open**; 2026-11-17.

#### `[F-MOB-67]` an engine that keeps dying is given up on after three restarts

- **Input:** A wiped app on the home screen.
- **Flow:** 1) Send three crash commands in a row (the engine restarts after 0, 500 and 2000 ms); read `status`. 2) Send a fourth crash. 3) Read `status`, look for the stopped screen and its text. 4) Tap Restart; read `status`.
- **Purpose:** Guards the supervisor's limit (three deaths in a minute) and the way out of the stopped screen.
- **Expected output:** `status` is `ready` after three, `stopped` after the fourth; the stopped screen says "The viewer stopped. Restart ViewDocs to continue."; after Restart `status` is `ready` and the home screen shows.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

#### `[F-MOB-68]` a liveness probe on a healthy engine answers true

- **Input:** `deck`.
- **Flow:** 1) Open it, wait for the slides screen, dismiss the warnings; read `epoch`. 2) Send the probe command. 3) Read `status` and `epoch`.
- **Purpose:** Guards that the probe is a bounded call that restarts nothing.
- **Expected output:** `epoch` is `2` before and after, the probe answers `true`, and `status` is `ready`.
- **Latest result:** iOS Debug pass; Android Debug pass; Android e2eRelease pass; 2026-11-17.

### Shipping build (`real/00-boot.e2e.ts`)

These two cases run against the shipping code path, with no test seam, overlay or recents. Only what a user can do is used: the system picker cannot be driven, so opening a document is covered by the E2E-build specs above. The suite starts with `launchApp({ delete: true, newInstance: true })`.

#### `[F-MOB-80]` cold starts show the home screen every time

- **Input:** A fresh install of the shipping build.
- **Flow:** 1) Cold start the app three times in a row, waiting up to 60 s for the Open file button each time. 2) Look for the recent list and for the E2E overlay's `e2e-toggle` and `e2e-result`.
- **Purpose:** Guards that the shipping build boots its engine from nothing every time and carries none of the test hooks.
- **Expected output:** The home screen shows after each start; the recent list, `e2e-toggle` and `e2e-result` do not exist.
- **Latest result:** iOS Release build for the simulator (`ios.sim.real`) pass; Android `e2eRelease` (`android.emu.real`) pass, and with R8 on **fail, then fixed, then pass (2/2)** (see "Android with R8 on"); 2026-11-17.

#### `[F-MOB-81]` going to the background and coming back leaves the home screen as it was

- **Input:** The shipping build on its home screen.
- **Flow:** 1) Send the app to the device's home screen. 2) Launch it again without a new instance. 3) Wait up to 60 s for the Open file button and for the text "Open a document".
- **Purpose:** Guards the background and return path of the shipping build.
- **Expected output:** The home screen and its text are visible again.
- **Latest result:** same builds as `[F-MOB-80]`, pass; 2026-11-17.

### All specs, per platform (2026-11-17)

Each row is one spec file in `specs/`. Times are the Jest time for the file. The cases are defined above.

| Spec | Cases | iOS (iPhone 17, iOS 26.5) | Android (Pixel 5, API 35) |
|---|---|---|---|
| `01-home` `[F-MOB-20]`..`[F-MOB-23]` | 4 | pass, 98 s | pass, 152 s |
| `02-word` `[F-MOB-24]`..`[F-MOB-32]` | 9 | pass, 274 s (9/9) | pass, 406 s (8 pass, 1 skipped: `[F-MOB-29]`) |
| `03-sheet` `[F-MOB-33]`..`[F-MOB-40]`, `[F-MOB-82]` | 9 | pass, 228 s (9/9) | full run: 8/9, `[F-MOB-38]` failed (361 s); after the fix, re-run alone: pass, 363 s (9/9) |
| `04-slides` `[F-MOB-41]`..`[F-MOB-45]` | 5 | pass, 178 s | pass, 221 s |
| `05-other-kinds` `[F-MOB-46]`..`[F-MOB-50]` | 5 | pass, 159 s | pass, 245 s |
| `06-dialogs` `[F-MOB-51]`..`[F-MOB-56]` | 6 | pass, 158 s | pass, 219 s |
| `07-search` `[F-MOB-57]`..`[F-MOB-59]` | 3 | pass, 83 s | pass, 203 s |
| `08-layout` `[F-MOB-60]`..`[F-MOB-62]` | 3 | pass, 98 s | pass, 274 s |
| `09-lifecycle` `[F-MOB-64]`..`[F-MOB-68]` | 5 | pass, 193 s | pass, 239 s |

### Cases and test code changed for Android (2026-11-17)

| Case or helper | What changed and why | Latest result |
|---|---|---|
| `[F-MOB-29]` pinching out zooms in (`02-word`) | Runs on iOS only (`itOnIos`). Detox has no pinch gesture on Android (no `pinch`, no `pinchWithAngle`), so on Android Jest reports it as **skipped**, not passed. The pinch gesture is therefore not tested on Android | iOS: pass, 2026-11-17. Android: skipped |
| `[F-MOB-38]` far rows of a 200,000-row sheet (`03-sheet`) | The test is unchanged. It failed on Android with "Wait for [LooperIdlingResource-…-mqt_v_js] to become idle timed out": opening the file keeps the app's JavaScript thread busy for about 90 s on the emulator in a debug build, and the limit was 60 s. Debug builds now allow 240 s (`DetoxTest.java`) | Android: pass after the change, 89 s for the case, 2026-11-17 (re-run of `03-sheet`) |
| `existsId` in `e2e/support/driver.ts` | Takes the first matching view. Detox on Android fails `toExist` when an id matches several views (the page canvases, the thumbnails: "matches 4 views"); it failed `[F-MOB-24]` and `[F-MOB-27]` until this changed | pass on both platforms, 2026-11-17 |
| Command answers while a dialog is up (`driver.ts`, `src/e2e/overlay.tsx`) | On Android a dialog is a separate window and Detox searches only the top window, so the result label could not be read while a "Shown with some changes" dialog was up (every Word test failed). The overlay now also writes each answer to `cache/e2e-result.txt` and the driver reads it with `adb run-as` when the label is out of reach | pass on Android, 2026-11-17 (all specs that open a document with warnings) |

### Android: what had to be added before any case could run

These are not test cases; they are the reasons the first Android attempts failed. They are listed so a failure of the same kind is recognised.

- Detox was not set up in `android/` (no test runner, no `DetoxTest.java`); `settings.gradle` and the `react {}` block looked for `apps/mobile/node_modules`, but the workspace hoists packages to the repo root.
- The engine could not start: the font pack and the fixtures were read from `MainBundlePath`, which does not exist on Android, and nothing copied them into the APK. The app showed "The viewer stopped. Restart ViewDocs to continue." They are now packed as APK assets (`copyViewdocsResources` in `android/app/build.gradle`) and read through `src/adapters/bundle-assets.ts`.
- The red "Open debugger to view warnings" toast (a Reanimated reduced-motion notice) covered the bottom of the screen in the debug build; the E2E hooks now hide that one message.

### Not covered on Android, or not run

- The pinch gesture (`[F-MOB-29]`): no Detox support on Android.
- The full suite on a release build (both platforms) and the iPad configuration (`e2e:ios:tablet`) were not run. The shipping-build smoke tests (`e2e/real/`) were: see the next section.
- Physical phones: Detox cannot drive them on iOS, and no Android phone was attached.
- The Android emulator was started with 3 GB of RAM (`-memory 3072`); the AVD's own 1.5 GB was not tried with the large fixtures.

### Release readiness runs (2026-11-17)

Run while preparing the stores (`apps/mobile/store/README.md`). `e2e/real/` runs the shipping code path: no test seam, no overlay, nothing recent. The cases are defined above; this table records which build each ran on.

| Case | Build and device | Latest result |
|---|---|---|
| `[F-MOB-80]` cold starts show the home screen every time, with nothing recent and none of the test seam | iOS Release build for the simulator (`ios.sim.real`), iPhone 17, iOS 26.5, with the new app icon and launch screen | pass, 2026-11-17 |
| `[F-MOB-81]` going to the background and coming back leaves the home screen as it was | same | pass, 2026-11-17 |
| `[F-MOB-80]` | Android `e2eRelease` build (`android.emu.real`: the release code and Hermes bytecode, the debug key, `INTERNET` added for Detox), Pixel 5, Android 15 | pass, 2026-11-17 |
| `[F-MOB-81]` | same | pass, 2026-11-17 |
| `[F-MOB-20]`..`[F-MOB-23]` (`01-home`, re-run) | Android Debug build after `INTERNET` and the localhost cleartext rule moved to `src/debug` | pass, 2026-11-17 (4/4) |

What changed in the set-up behind these runs:

- The shipping Android manifest has no `INTERNET` permission, so Detox cannot reach an app built from it. The Android "release" and "real" configurations in `.detoxrc.js` now build the `e2eRelease` build type (release code, debug key, the debug manifest's `INTERNET` and localhost rule). The shipping `release` build itself was checked without Detox: its APK declares no permission, its 64-bit libraries are 16 KB aligned, its JavaScript is Hermes bytecode, none of the seam's strings are in it, and it launches to the home screen.
- The Release build of the iOS app can stop on `ENOTEMPTY` when Finder has `ios/Pods` open; see `store/ios/README.md`.

### Android with R8 on (minified release build, 2026-11-17)

R8 was turned on for the release build (`enableProguardInReleaseBuilds`, Play's "DEX obfuscation 1%" warning). `e2eRelease` is `initWith release`, so the Android
"release" and "real" Detox configurations now run minified code. Pixel 5, Android 15 (API 35) emulator, arm64.

| Case | Build | Latest result |
|---|---|---|
| `[F-MOB-80]`, `[F-MOB-81]` (`e2e/real`) | Android `e2eRelease`, minified | **fail, then fixed, then pass (2/2)**. The instrumentation never reported ready: first `NoClassDefFoundError: androidx.tracing.Trace` (R8 had removed a class only the test APK needs), then `NoSuchMethodError: ReactHost.getCurrentReactContext` (renamed). Fixed with `android/app/proguard-e2e-rules.pro`, read by `e2eRelease` only |
| all specs (`pnpm e2e:android`) | Android `e2eRelease`, minified, full run | **28 pass, 1 skipped (`[F-MOB-29]`), 20 fail** of 49 (1734 s). The 20 are the next two rows |
| `[F-MOB-42]`, `[F-MOB-45]` (`04-slides`) | same | failed in the full run (`no answer for e2e command read ui-bitmap-entries`; `Expected "2"`), **pass when run alone, minified, 2026-11-17**. Treated as timing in a 29 minute run, not as R8: they also pass unminified |
| 18 Word-document cases: `[F-MOB-23]`..`[F-MOB-28]`, `[F-MOB-30]`..`[F-MOB-32]`, `[F-MOB-49]`, `[F-MOB-57]`, `[F-MOB-58]`, `[F-MOB-60]`..`[F-MOB-62]`, `[F-MOB-64]`..`[F-MOB-66]` | same, and the same `e2eRelease` with R8 switched off | **fail in both**: `no answer for e2e command {"cmd":"open","names":["report"]}; label says ""` (about 35 s each, no crash and no error in the log). So R8 did not cause them. **Open, cause not found.** The Android full runs of 2026-11-17 above were Debug builds; this is the first full run of the Android release configuration, and a Word file is opened there through the same seam that works in Debug |

The E2E build keeps React Native's class names (`-keepnames class com.facebook.react.**`, needed because Detox calls into React Native by name), so these runs do not
show that React Native survives renaming. That is covered by the shipping variant below.

### By hand: the shipping release variant (`assembleRelease`, 2026-11-17)

R8 with the shipping rules only, no seam, no `INTERNET`, so Detox cannot drive it. Each document is opened through the system picker on the Pixel 5 emulator. These are manual checks, not Detox cases.

#### Cold start, home screen

- **Input:** The shipping release APK.
- **Flow:** 1) Install and start it. 2) Read the log.
- **Purpose:** Guards that the minified shipping build starts.
- **Expected output:** The home screen shows with no crash or JNI error in the log.
- **Latest result:** pass, 2026-11-17.

#### Word: "Quarterly report.docx"

- **Input:** `Quarterly report.docx`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the Word route in the minified build.
- **Expected output:** 8 pages, text in the bundled fonts, the "Shown with some changes" notice.
- **Latest result:** pass, 2026-11-17.

#### Excel: "Budget 2026.xlsx"

- **Input:** `Budget 2026.xlsx`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the Excel route in the minified build, including Skia text, which the Detox suite cannot see.
- **Expected output:** Cell text, column letters, row numbers and sheet tabs are all drawn.
- **Latest result:** pass, 2026-11-17.

#### PowerPoint: "Pitch deck.pptx"

- **Input:** `Pitch deck.pptx`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the slides route in the minified build.
- **Expected output:** Slide 1 of 3 with title, bullets, link, shapes and the Present button.
- **Latest result:** pass, 2026-11-17.

#### PDF: "Field manual.pdf"

- **Input:** `Field manual.pdf`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the PDF route in the minified build.
- **Expected output:** Page 1 of 5 with headings, text, a red image and links.
- **Latest result:** pass, 2026-11-17.

The signed bundle (`app-release.aab`, versionCode 2, versionName 2.0, upload key) passes `check-16kb` (38 64-bit libraries aligned); 79% of its classes are renamed
(3078 of 3870 in the mapping file).

### By hand: the Android App Bundle (2026-11-17)

The upload artifact (`build:android:aab`, signed with the upload key, all four ABIs, 104.6 MB) was turned into the APKs Play sends to the Pixel 5 emulator
(`bundletool build-apks`: a 27 MB base, 33 MB of arm64 libraries, a language and a density split) and installed. This is not a Detox run: the suite cannot use
a bundle or the system file picker. Procedure: `apps/mobile/store/README.md`, "Test the bundle before uploading".

#### Bundle validity and permissions

- **Input:** The upload bundle.
- **Flow:** 1) Run `bundletool validate`. 2) Read the manifest permissions.
- **Purpose:** Guards that the bundle is valid and asks for no more than it needs.
- **Expected output:** The bundle is valid; the only permission is the app's own internal one (no `INTERNET`, no storage).
- **Latest result:** pass, 2026-11-17.

#### 16 KB alignment, ABIs, JavaScript

- **Input:** The upload bundle.
- **Flow:** 1) Inspect the native libraries, the ABIs and the JavaScript bundle.
- **Purpose:** Guards the Play requirements (16 KB page size) and that no test code ships.
- **Expected output:** 38 64-bit libraries aligned; 19 libraries in each of 4 ABIs; Hermes bytecode; no test-seam strings; fonts present.
- **Latest result:** pass, 2026-11-17.

#### Install from splits, cold start

- **Input:** The APK set built from the bundle.
- **Flow:** 1) Install the splits. 2) Start the app and read the log.
- **Purpose:** Guards that what Play delivers starts.
- **Expected output:** `splits=[base, config.arm64_v8a, config.en, config.xxhdpi]`; starts in 0.7 to 1.5 s; no crash or JavaScript error in the log.
- **Latest result:** pass, 2026-11-17.

#### Open a Word file from the system picker (Downloads)

- **Input:** `Quarterly report.docx`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the Word route on the bundle install.
- **Expected output:** 8 pages, text in the bundled fonts, the "Shown with some changes" notice.
- **Latest result:** pass, 2026-11-17.

#### Open a PowerPoint file

- **Input:** `Pitch deck.pptx`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the slides route on the bundle install.
- **Expected output:** Slide 1 of 3, text and shapes, the Present button.
- **Latest result:** pass, 2026-11-17.

#### Open a PDF

- **Input:** `Field manual.pdf`.
- **Flow:** 1) Open it through the system picker.
- **Purpose:** Guards the PDF route on the bundle install.
- **Expected output:** 5 pages, headings, text, image, links.
- **Latest result:** pass, 2026-11-17.

#### Open an Excel file

- **Input:** An Excel workbook (`Budget 2026.xlsx`).
- **Flow:** 1) Open it through the system picker. 2) Tap B5.
- **Purpose:** Guards the Excel route on the bundle install, including that the grid shows text.
- **Expected output:** The grid shows all text (cells, column letters, row numbers) and tapping B5 selects it.
- **Latest result:** **fail, then fixed, then pass, 2026-11-17.** The grid showed lines and a selection but **no text**, though the formula bar read the cell (see "The sheet defect").

#### Recent files after closing and reopening the app

- **Input:** A file opened in the previous checks.
- **Flow:** 1) Close the app. 2) Open it again.
- **Purpose:** Guards the recents on the bundle install.
- **Expected output:** The opened file is listed.
- **Latest result:** pass, 2026-11-17.

**The sheet defect.** Android's Skia font manager answers an unknown font family ("System", or a document's "Calibri") with an empty typeface: it exists, but has no glyphs, so every
string measures 0 wide and nothing is drawn. iOS falls back by itself. `packages/ui-native/src/viewers/skia-context.ts` now replaces a font that measures 0 wide with the
generic `sans-serif` family. It affected every Android build, debug and release; it was **not** found by the Detox suite: `[F-MOB-33]` to `[F-MOB-40]` passed on Android with a blank grid
because they check that the sheet canvas is mounted and read the cell address and the formula bar (ordinary views), not that the grid has drawn any text. The cases were not changed; a check that text is drawn (for example a probe of
the Skia text width) is still missing and would have caught this.

| Case | Build and device | Latest result |
|---|---|---|
| `[F-MOB-33]` to `[F-MOB-40]`, `[F-MOB-82]` (`03-sheet`, re-run after the font fix) | Android Debug build, Pixel 5, Android 15 | pass, 2026-11-17 (9/9) |
| same | iOS Debug build, iPhone 17, iOS 26.5 | pass, 2026-11-17 (9/9): the fix changes nothing where the font matches |

### Android package name changed to `com.docsview.app` (2026-11-17)

The Android application id (the package name Google Play reads) is now `com.docsview.app`, the name registered in the Play Console; it was `app.viewdocs.mobile`.
The source package (`namespace`) is unchanged, and the iOS bundle id is unchanged. The Detox driver's `adb run-as` fallback (`APP_ID` in `support/driver.ts`) follows the new id.

#### The upload bundle carries the new id

- **Input:** `build:android:aab`.
- **Flow:** 1) Build the bundle. 2) Read its manifest, validate it, check its signature and its alignment.
- **Purpose:** Guards that Play receives the registered package name.
- **Expected output:** The manifest says `package="com.docsview.app"`; valid; signed with the upload certificate; 16 KB aligned.
- **Latest result:** pass, 2026-11-17.

#### Install, start, open a spreadsheet through the picker

- **Input:** The bundle above on the Pixel 5 emulator; a spreadsheet.
- **Flow:** 1) Install from splits and start. 2) Open the spreadsheet through the system picker.
- **Purpose:** Guards that the renamed app installs and works.
- **Expected output:** It installs and starts, and all cell text is shown.
- **Latest result:** pass, 2026-11-17.

| Case | Build and device | Latest result |
|---|---|---|
| `[F-MOB-24]`..`[F-MOB-32]` (`02-word`, which reads command answers through `run-as` while a dialog is up) | Android Debug build | pass, 2026-11-17 (8 passed, `[F-MOB-29]` skipped on Android as before) |
| `[F-MOB-80]`, `[F-MOB-81]` (`e2e/real`) | Android `e2eRelease` build | pass, 2026-11-17 |

<!-- APPEND-HERE -->
