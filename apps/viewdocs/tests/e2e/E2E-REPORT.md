# ViewDocs E2E Test Report (Rust app)

Written by `cargo xtask e2e`; do not edit by hand. The tests start the real app with its engine process and drive
its window through the control channel (ARCHITECTURE §17.4). Every suite also checks that the log has no error.

## Summary

- Cases in this app: 211 (211 pass, 0 fail)
- v1.0 cases: 185 (173 ported, 12 not ported)
- On linux: 211 run, 211 pass, 0 fail
- On windows: 211 run, 211 pass, 0 fail

## Test cases

### `01-shell`

#### [F-DESK-01] the home screen has the drop zone, the formats, an Open button and nothing else

- **Spec:** `01-shell`
- **Input:** None; the first start with a new data folder.
- **Flow:** 1) Start. 2) Read every element of the window and its title.
- **Purpose:** The home screen is quiet: no advertising, and no tools that need a document.
- **Expected output:** Drop zone, "Open file", Word, Excel and PowerPoint among the formats. No recent list, page field, More or search button; none of the words upgrade, cloud, sign in, premium, assistant, share. The title is "ViewDocs".
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-02] dragging files over the window highlights the drop zone and leaving removes it

- **Spec:** `01-shell`
- **Input:** `Notes.txt`, held over the window.
- **Flow:** 1) Hold the file over the window. 2) Take it away.
- **Purpose:** The window says that it takes the file before it is let go.
- **Expected output:** The drop zone says "Release to open" and has another colour; both are gone afterwards. Dragged text never reaches the app as a file: the window system sends it as something else.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-03] dropping a file opens it, and a drop over an open document shows the veil first

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx`, `Notes.txt` and a path that ends in `.exe`.
- **Flow:** 1) Drop the report. 2) Hold the notes over it. 3) Drop them. 4) Drop the `.exe`.
- **Purpose:** Opening files by drag and drop, at home and beside a document.
- **Expected output:** The report shows a page. The veil shows while the notes are held and goes with the drop; the notes are in front. The `.exe` changes nothing.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-04] every supported text and data format opens in the right viewer

- **Spec:** `01-shell`
- **Input:** `Notes.txt`, `Readme.md`, `Page.html`, `Memo.rtf`, `Data.csv`, `Data.tsv`.
- **Flow:** Open each one and close it.
- **Purpose:** Texts are read as pages, tables as sheets.
- **Expected output:** The first four have a page field and no cell bar; the two tables the other way round.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-05] a file is routed by its content, not its extension

- **Spec:** `01-shell`
- **Input:** `Actually a workbook.docx`: a workbook with the name of a text.
- **Flow:** Open it.
- **Purpose:** A wrong ending must not keep a good file from being read.
- **Expected output:** It is shown as a sheet, with the cell bar.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-06] the window title follows the open document

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx` and `Budget 2026.xlsx`.
- **Flow:** 1) Open the report. 2) Open the budget. 3) Close both.
- **Purpose:** The task bar shows which document a window has.
- **Expected output:** "<name> – ViewDocs" for the one in front, "ViewDocs" at home.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-07] several documents can be open: switch from the properties dialog, and closing one selects the tab that slides into its place

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx`, `Budget 2026.xlsx`, `Pitch deck.pptx`.
- **Flow:** 1) Open all three. 2) Open the properties and choose the report. 3) Close it there.
- **Purpose:** The dialog is a second way between documents.
- **Expected output:** The dialog lists the other two. The report comes to the front with its page field; after closing it, its right neighbour, the budget, is in front.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-08] opening a file that was already open again does not break the view

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx`, twice.
- **Flow:** 1) Open it and go to page 3. 2) Open it again. 3) Go back to the first tab.
- **Purpose:** Each open is a document with a place of its own.
- **Expected output:** The second one starts at page 1; the first one is still at page 3.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-09] the home screen lists recent files newest first (five at most), reopens one, and clears the list

- **Spec:** `01-shell`
- **Input:** The report, the budget, the deck, `Notes.txt`, `Data.csv` and `Readme.md`.
- **Flow:** 1) Open all six in turn. 2) Go home. 3) Click `Data.csv`. 4) Go home and clear the list.
- **Purpose:** The way back to what was read before.
- **Expected output:** Five entries: `Readme.md` first with "Today", `Data.csv` second, no report. The click opens the file. After clearing there is no list.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-10] a recent file whose file was deleted reports that it cannot be found

- **Spec:** `01-shell`
- **Input:** `Temporary.txt`, made and deleted by the test.
- **Flow:** 1) Open it and go home. 2) Delete it. 3) Click it in the list. 4) "Choose another file", cancelled.
- **Purpose:** The list may name files that are gone.
- **Expected output:** The error says that the file can't be found. The cancelled picker leaves a clean home screen.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-11] a file the viewer cannot read shows one clear message per kind of problem

- **Spec:** `01-shell`
- **Input:** `Broken.docx`, `Empty.docx`, `Old deck.ppt` and `Notes.txt`.
- **Flow:** 1) Open the first three in turn. 2) Try the last one again. 3) Open the notes.
- **Purpose:** The reader learns what is wrong and what helps.
- **Expected output:** The same headline each time; for the first two that this is no file of its type, for the third the old format and what to do, also when tried again. The notes take the message away.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-12] the engine process can crash and the app recovers

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx`, open.
- **Flow:** 1) Kill the engine. 2) Wait for the home screen. 3) Open the report again.
- **Purpose:** A document can crash the engine, never the app.
- **Expected output:** No page is left on screen; the report opens and is drawn again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-13] a file that changes on disk shows a banner; Reload shows the new content

- **Spec:** `01-shell`
- **Input:** `Live.docx`: the report (8 pages), later `Review draft.docx`.
- **Flow:** 1) Open it. 2) Write the draft over it. 3) Click Reload.
- **Purpose:** Nothing on screen is replaced without asking.
- **Expected output:** The banner says that the file changed, and the document still has 8 pages. After Reload it has another number, and the banner is gone.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-14] full screen toggles from F11 and from the top-bar button

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx`; what the app asks of the window is recorded, not carried out.
- **Flow:** 1) Press F11 twice. 2) Click the button in the bar twice.
- **Purpose:** Reading without anything around the page.
- **Expected output:** On, off, on, off.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-15] the application menu offers Open, and choosing it opens the scripted file

- **Spec:** `01-shell`
- **Input:** `Notes.txt`, the answer of the picker.
- **Flow:** 1) Read the menu that the app gave the system. 2) Choose File > Open….
- **Purpose:** The menu does what the keys do.
- **Expected output:** Menus File, Edit, View and Window. "Open…" has a shortcut with O, and opens the file.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-16] settings and recent files survive quitting and reopening the app

- **Spec:** `01-shell`
- **Input:** `Quarterly report.docx`, `Budget 2026.xlsx`; a light system.
- **Flow:** 1) Open the report, choose the dark theme, close the sidebar with F4. 2) Open the budget. 3) Quit and start with the same data folder. 4) Click the report in the list.
- **Purpose:** Choices are made once.
- **Expected output:** The app is dark on a light system, lists the budget and then the report, opens the report from the list, and its sidebar is closed.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-17] a document passed on the command line opens at startup

- **Spec:** `01-shell`
- **Input:** `Budget 2026.xlsx`; then the report, `Notes.txt`, a relative path and an `.exe`.
- **Flow:** 1) Start with the budget. 2) Start with the four others.
- **Purpose:** "Open with" and a double click start the app like this.
- **Expected output:** The budget shows its cells. Then the notes are in front, the last good argument, and the report is the only other document.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-18] a file above the soft limit asks first: Cancel opens nothing, Open anyway opens it

- **Spec:** `01-shell`
- **Input:** The report (4,818 bytes) with a soft limit of 1,000 bytes.
- **Flow:** 1) Open it and cancel. 2) Open it and click "Open anyway".
- **Purpose:** A large file is slow; the reader decides.
- **Expected output:** The question names the size. Cancelling is no error and opens nothing; the button opens the report.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-19] a file above the hard limit is refused with the limit in the message

- **Spec:** `01-shell`
- **Input:** The budget (7.5 KB) with a hard limit of 6,000 bytes.
- **Flow:** Open it.
- **Purpose:** What cannot be opened is said at once.
- **Expected output:** The error names the limit, 5.9 KB. Nobody is asked.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `02-word`

#### [F-DESK-20] opens a Word document with real page pixels, the pager, the status bar and the thumbnails

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx` (8 pages).
- **Flow:** 1) Open the file. 2) Look at the bars, the pixels of the page and the thumbnails.
- **Purpose:** What a reader sees first: a page with text and where they are in the document.
- **Expected output:** The name with "View only", page 1 of 8, "Continuous", "Fit width", more than 500 dark pixels on the page, and thumbnail 1 as the current one.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-21] scrolling moves the page box and the current thumbnail, and the visible page is mounted

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open.
- **Flow:** 1) Turn the wheel to the middle of the document. 2) Look at the page box, the thumbnails and the page. 3) Scroll back.
- **Purpose:** The page box and the thumbnails follow the reader.
- **Expected output:** The page box shows 4 or more, the thumbnail of the same number is the current one, and that page has its picture. At the top it is page 1 again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-22] only the pages near the viewport exist as elements, however long the document is

- **Spec:** `02-word`
- **Input:** `Long report.docx` (more than 60 pages).
- **Flow:** 1) Open it. 2) Look at the start, the middle and the end. 3) Go home.
- **Purpose:** A long document must not cost more than a short one.
- **Expected output:** 1 to 9 pages and at most 24 thumbnails are drawn, wherever the reader is.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-23] thumbnails jump to their page and the page box, buttons and keys navigate

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx` (8 pages).
- **Flow:** 1) Click thumbnail 3. 2) Type 6, go on and back. 3) Type 999 and abc. 4) Click the page, then press Home, End, Page Up, Page Down twice.
- **Purpose:** Every way to another page.
- **Expected output:** Pages 3, 6, 7, 6; a wrong number changes nothing; the keys show 1, 8, 7, 8, 8.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-24] Go to (Ctrl+G) opens a popover, jumps to a page, and shakes on a wrong number

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open; the numbers 999 and 5.
- **Flow:** 1) Ctrl+G. 2) Type 999 and Enter. 3) Type 5 and Enter. 4) Ctrl+G and Escape.
- **Purpose:** Going to a page without the mouse.
- **Expected output:** After 999 the popover stays and its field is empty. 5 closes it and shows page 5. Escape closes it and the page stays.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-25] search marks every match, the current one in orange, steps with Enter and Shift+Enter and wraps

- **Spec:** `02-word`
- **Input:** The report; the word "lorem", which is in each of its 120 paragraphs.
- **Flow:** 1) Search for it. 2) Enter, Shift+Enter twice. 3) The buttons.
- **Purpose:** Going through the places of a word without leaving the keyboard.
- **Expected output:** "1 of 120", one current mark in another colour and other marks; before the first comes the last.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-26] search scrolls to the page of the current match and marks it there

- **Spec:** `02-word`
- **Input:** The report; "Paragraph 119 ", which is on its last page only.
- **Flow:** Search for it from page 1.
- **Purpose:** A match is of use only where it can be seen.
- **Expected output:** "1 of 1", the page box says 8 and the mark lies on page 8.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-27] Match case narrows the results, no results is said in words, and closing clears the marks

- **Spec:** `02-word`
- **Input:** The report, which has "lorem" only in small letters.
- **Flow:** 1) Search for "LOREM". 2) Match case on and off. 3) Escape. 4) Open the bar again.
- **Purpose:** Nothing found must be said, not shown by a colour alone, and a closed search leaves nothing behind.
- **Expected output:** 120 matches, then "No results" and no mark, then 120 again; after Escape no mark and no query.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-28] zoom: buttons, presets, fit modes, shortcuts and Ctrl+wheel; the limits hold

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open and fitted to the width.
- **Flow:** 1) Zoom in and out with the buttons. 2) Choose 150 %. 3) Ctrl+0, Ctrl+1, Ctrl+2. 4) Actual size from the Fit menu. 5) Ctrl+wheel. 6) Ctrl+= 20 times, Ctrl+- 30 times.
- **Purpose:** Every way to change the zoom.
- **Expected output:** Each step changes the zoom as it says; the fit of a whole page is smaller than that of the width; the zoom stays between 10 % and 800 %.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-29] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open.
- **Flow:** 1) Ctrl+= 12 times. 2) Count the tiles. 3) Scroll 3000 points down inside the page.
- **Purpose:** Sharp text at any zoom without a picture of a size that no memory holds.
- **Expected output:** At a zoom of 6 or more there are 1 to 40 tiles, others after scrolling, and no picture of a whole page has a side of 5000 pixels.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-30] the outline shows three levels, collapses and expands, follows the page, and jumps to a heading

- **Spec:** `02-word`
- **Input:** `Style guide.docx` with nine headings on three levels.
- **Flow:** 1) Open the outline tab. 2) Close and open "Introduction". 3) Click "Method", then "Appendix". 4) Back to the thumbnails.
- **Purpose:** A long document is read by its headings.
- **Expected output:** Nine rows, indented by level; six while the first is closed; the heading of the page is marked; the appendix is on the last page.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-31] pages in a document can differ in size: the landscape section has a wide page and a wide thumbnail

- **Spec:** `02-word`
- **Input:** `Style guide.docx`, whose last section is landscape.
- **Flow:** 1) Open it and press End. 2) Measure the last page and its thumbnail. 3) Press Home and measure page 1.
- **Purpose:** Each page keeps its own shape.
- **Expected output:** The last page and its thumbnail are wider than high; page 1 is higher than wide.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-32] links: web and mail ask first, scripts and files are blocked with a message, internal links navigate

- **Spec:** `02-word`
- **Input:** The links on page 1 of `Style guide.docx`.
- **Flow:** 1) Click the web link: cancel, then open. 2) Click the mail link and cancel. 3) Click the script link and the file link. 4) Click the link to the appendix.
- **Purpose:** A document cannot start anything by itself, and the user sees where a link leads.
- **Expected output:** Only the confirmed address reaches the system; blocked links show a message and no question; the last link changes the page.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-33] selecting text and copying it puts the document's text on the clipboard

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`.
- **Flow:** 1) Drag the mouse over the line with "Paragraph 0". 2) Press Ctrl+C.
- **Purpose:** Text can be taken out of a document that is drawn as a picture.
- **Expected output:** The clipboard has the words of the line, and more than five runs are there for a screen reader.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-34] the review markup and field code switches change what the page shows

- **Spec:** `02-word`
- **Input:** `Review draft.docx` with an insertion, a deletion and a date field.
- **Flow:** 1) Switch the markup off and on. 2) Switch the field codes on and off.
- **Purpose:** A draft can be read as it will be, and a field as it is written.
- **Expected output:** The deleted words go and come back, the inserted ones stay; `DATE` shows only with field codes.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-35] paper colours: white by default, dark and sepia on request; pages stay white when the app theme is dark

- **Spec:** `02-word`
- **Input:** `Style guide.docx`, open.
- **Flow:** 1) Choose Paper three times: Dark, Sepia, White. 2) Choose the dark theme and the light one again.
- **Purpose:** The paper is a choice of its own; a dark app does not darken a document.
- **Expected output:** White, dark, yellowish and white paper; with the dark theme the page is still white.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-36] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, on page 3.
- **Flow:** 1) Choose Layout: Single page, and go to the next page. 2) Two pages. 3) Continuous.
- **Purpose:** Three ways to read, and the reader stays where they are.
- **Expected output:** One page, 3 and then 4. Then two pages in one row, both whole in the window. Then one page in each row. The status bar names the layout.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-37] the properties dialog shows the document's facts and closes with Escape or Done

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open.
- **Flow:** 1) Click the file name. 2) Escape. 3) Click it again and choose Done.
- **Purpose:** What the file is, without another program.
- **Expected output:** Name, DOCX, a size in KB and 8 pages; no word of a password. Both ways close it.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-38] the sidebar toggles with F4 and the button, and the status bar can be hidden

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open and fitted to the width.
- **Flow:** 1) F4. 2) The button. 3) F4 twice. 4) Status bar off and on in the More menu.
- **Purpose:** More room for the page.
- **Expected output:** The sidebar goes and comes back, the button shows its state, and the page is larger without it. The status bar goes and comes back.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-39] arrow keys scroll the focused page list natively

- **Spec:** `02-word`
- **Input:** `Quarterly report.docx`, open.
- **Flow:** 1) Press Home and click the list. 2) Press the down arrow five times. 3) Go home.
- **Purpose:** Reading on by a few lines.
- **Expected output:** The list has scrolled down.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `03-sheet`

#### [F-DESK-195] the formula bar keeps long text whole: it scrolls and selects from the keyboard, copies the selection, and opens to show every line

- **Spec:** `03-sheet`
- **Input:** `Long text.xlsx`: a sentence of 630 letters, a long formula, and a cell of three lines.
- **Flow:** 1) Click into the field, End, Left twice, Shift+Home, Home, Ctrl+A. 2) Type, delete, cut. 3) Ctrl+C. 4) Open and close the bar. 5) Go to A2 and A3.
- **Purpose:** Nothing of a long cell is lost, and nothing can be changed.
- **Expected output:** The caret follows the keys, the text stays, the clipboard has all of it without a message; the open bar is higher.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-45] opens a workbook: the grid is painted with a frozen header, headings, formats, cell bar, tabs and no pager

- **Spec:** `03-sheet`
- **Input:** `Budget 2026.xlsx`: 81 rows of 7 columns with a blue header row, and three sheets.
- **Flow:** 1) Open it. 2) Look at the bars. 3) Look at a pixel of the header row.
- **Purpose:** A workbook is read as cells, not as pages, and nothing can be changed.
- **Expected output:** A1 = Region, three tabs, "Sales, 81 rows × 7 columns", 100 %, no pager and no fit; the text field is read-only.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-46] selecting cells: click, shift+click and drag update the address, the formula and the quick stats

- **Spec:** `03-sheet`
- **Input:** The budget sheet.
- **Flow:** 1) Click C4. 2) Shift+click E7. 3) Drag from C2 to D3. 4) Click A2, then Shift+click B4.
- **Purpose:** The selected cells are added up without a formula.
- **Expected output:** 1148 in the field; 16,134 / 1,344.5 / 12 for C4:E7; a count of 4; "–" as the average of words.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-47] arrow keys, Page keys, Home and End move the selection inside the used area; Shift extends

- **Spec:** `03-sheet`
- **Input:** The budget sheet.
- **Flow:** 1) Click A1, press Up and Left. 2) Down, Right, End, Right, Home. 3) Page Down and Page Up. 4) Shift+Right, Shift+Down. 5) Go to A81 and press Down.
- **Purpose:** A sheet is read with the keys alone, and nobody gets lost in the empty rest.
- **Expected output:** A1; B2, G2, G2, A2; a row past 20 and back; A2 with four cells; A81 twice.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-48] Go to: from Ctrl+G and from the address box, with sheet names, and a wrong reference shakes

- **Spec:** `03-sheet`
- **Input:** The budget workbook.
- **Flow:** 1) Ctrl+G, D25. 2) Click the address, Notes!A2. 3) ZZZ, Nope!A1, A0 and 12, each followed by Escape.
- **Purpose:** Any cell of any sheet is reached by its name.
- **Expected output:** D25 and Notes!A2 with their values; each wrong text is refused and the field is empty again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-49] sheet tabs switch sheets and reset the selection; hidden sheets are shown in italics

- **Spec:** `03-sheet`
- **Input:** The budget workbook: Sales, Notes and the hidden Archive.
- **Flow:** 1) Look at the tabs. 2) Click Notes, then Archive. 3) Click both scroll buttons, then Sales.
- **Purpose:** Every sheet can be read, also one that the file hides.
- **Expected output:** Sales is active, Archive is marked as hidden; each sheet starts at A1 without sums.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-50] the sheet list is hidden by default, opens with F4, marks hidden sheets and switches sheets

- **Spec:** `03-sheet`
- **Input:** The budget workbook.
- **Flow:** 1) Press F4. 2) Click Notes, then Sales in the list. 3) Press F4 again.
- **Purpose:** A workbook with many sheets has a list beside the tabs.
- **Expected output:** No sidebar at first; three rows, the third says "hidden"; the marked row follows the sheet.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-51] zoom steps with Ctrl +/-, Ctrl+0 and the dropdown, and stays within 10% to 800%

- **Spec:** `03-sheet`
- **Input:** The budget sheet.
- **Flow:** 1) Ctrl+=, Ctrl+0. 2) 50 % from the menu, then the plus button. 3) Twenty times minus, 25 times Ctrl+=.
- **Purpose:** Cells are read in the size that suits the reader.
- **Expected output:** 125 % with more to scroll; 50 %, 75 %; 10 % and 800 % are the ends.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-52] gridlines can be turned off from the More menu and come back

- **Spec:** `03-sheet`
- **Input:** The budget sheet; the right edge of the empty column H.
- **Flow:** 1) More > Gridlines off. 2) On again. The pixel is read each time.
- **Purpose:** A printed look for whoever wants it.
- **Expected output:** Grey, white, grey.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-53] search finds cells, steps through them with the selection following, names other sheets, and clears

- **Spec:** `03-sheet`
- **Input:** The budget workbook: "Product C" in many rows, "Figures" on the other two sheets.
- **Flow:** 1) Search "Product C", press Enter. 2) "product c" with Match case on and off. 3) "Figures". 4) Escape.
- **Purpose:** A word is found on every sheet, and the reader is taken there.
- **Expected output:** Ten cells or more, the selection follows; no results in the other case; "1 of 2 in Notes".
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-54] a link in a cell goes to its target sheet, and a web link asks before opening

- **Spec:** `03-sheet`
- **Input:** The budget sheet: B2 leads to Notes!A2, A3 to `https://example.com/budget`.
- **Flow:** 1) Click B2. 2) Back on Sales click A3. 3) Open the link in the dialog.
- **Purpose:** A link of a file never opens a page without a question.
- **Expected output:** Notes, A2; the address in the dialog, and one link opened after the click.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-55] hovering a cell with a comment shows its note next to the pointer

- **Spec:** `03-sheet`
- **Input:** The budget sheet with a comment on C2.
- **Flow:** 1) Point at C2. 2) Point at F6.
- **Purpose:** Comments can be read without a click.
- **Expected output:** "Finance: Includes the January correction", then no note.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-56] copying a selected range puts it on the clipboard as tab-separated text and says so

- **Spec:** `03-sheet`
- **Input:** The budget sheet.
- **Flow:** 1) Click C2, Shift+click D3. 2) Ctrl+C.
- **Purpose:** Cells go into another program as cells.
- **Expected output:** Two lines of two numbers with a tab between them, and "Copied to clipboard".
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-57] the frozen header row stays while the body scrolls, and far rows load on demand

- **Spec:** `03-sheet`
- **Input:** The budget sheet with its first row frozen.
- **Flow:** 1) Turn the wheel down. 2) Go to G81. 3) Back to the top.
- **Purpose:** The names of the columns stay in view.
- **Expected output:** The blue row is at the top all the time; G81 has a value.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-58] recalculation is off by default, runs on request and updates stored results; hits in hidden rows are not offered

- **Spec:** `03-sheet`
- **Input:** `Stale values.xlsx`: =A1*2 with A1 = 5 and a stored 999. `Calculator.xlsx` with hidden rows.
- **Flow:** 1) Search 999. 2) More > Recalculate. 3) Search 999 and 10. 4) In the other file search 100.
- **Purpose:** The file is shown as it was saved, until the reader asks for more.
- **Expected output:** 999 is found once, then never; 10 is found once; the hidden 100 is not offered.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-59] charts, pictures, merged cells and conditional formats are drawn; a sheet can switch its own gridlines off

- **Spec:** `03-sheet`
- **Input:** `Chart and links.xlsx`: a chart over E to I, and no gridlines in the file.
- **Flow:** 1) Open it. 2) Count the coloured pixels where the chart is. 3) Read a pixel of an empty part.
- **Purpose:** What is drawn on a sheet belongs to it.
- **Expected output:** Many coloured pixels in the chart, white where nothing is.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-60] a sheet of 200,000 rows opens quickly, jumps anywhere, and scrolls without long frames

- **Spec:** `03-sheet`
- **Input:** `Tall sheet.xlsx`: 200,000 rows of three columns.
- **Flow:** 1) Open it. 2) Go to A199990. 3) Scroll up thirty times by 40,000 px, frame by frame.
- **Purpose:** Only the cells in view cost anything.
- **Expected output:** Open in 12 s, the jump in 3 s, no step over 120 ms, and no picture asked of the engine meanwhile.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `04-slides`

#### [F-DESK-65] opens a presentation: slide thumbnails (hidden one marked), a slide fitted to the window, Present, collapsed notes

- **Spec:** `04-slides`
- **Input:** `Pitch deck.pptx`: three slides, the second is hidden.
- **Flow:** 1) Open it. 2) Look at the thumbnails, the bars and the notes.
- **Purpose:** A presentation is read slide by slide, with what the show leaves out marked.
- **Expected output:** Three thumbnails, only the second marked; "Slide 1 of 3", "/ 3", Fit page; one slide; Present and no Full screen; no tabs; notes closed.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-66] slides can be navigated with the pager, thumbnails and keys, including the hidden one

- **Spec:** `04-slides`
- **Input:** The deck of three slides.
- **Flow:** 1) Next, the third thumbnail, previous. 2) Home, arrows, Page keys and End. 3) Type 1 in the box. 4) Go to 3.
- **Purpose:** Every way through a document works for slides, also to the hidden one.
- **Expected output:** Slides 2, 3, 2; then as each key says, and no further than the ends; 1; 3. The placeholder is "Slide number".
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-67] speaker notes: collapsed by default, toggled with N and the More menu, per slide, read-only

- **Spec:** `04-slides`
- **Input:** The deck: slides 1 and 3 have notes, slide 2 has none.
- **Flow:** 1) Press N. 2) Go to slides 2 and 3. 3) Close with the heading, open with More, close with N.
- **Purpose:** The words of the speaker belong to their slide, and nobody can change them.
- **Expected output:** The notes of each slide, "No notes for this slide." on the second; no field to type in; all three ways work.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-68] the slide grid (G) shows every slide, marks the current one, and picking a slide returns to it; Esc and More work too

- **Spec:** `04-slides`
- **Input:** The deck, at slide 1.
- **Flow:** 1) Press G and choose the third slide. 2) G, then Escape. 3) The same switch in More, and choose the first.
- **Purpose:** All slides at a glance, and one click to any of them.
- **Expected output:** Three slides, the first selected; slide 3; still slide 3; slide 1.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-69] search finds text on slides (including the hidden one), marks it, and moves to its slide

- **Spec:** `04-slides`
- **Input:** Words of slide 1, of the hidden slide 2 and of a table on slide 3.
- **Flow:** Search "Welcome", "Hidden", "r1c1" and "zzzz", then press Escape.
- **Purpose:** A word is found wherever it stands in the deck.
- **Expected output:** "1 of 1" three times, with a mark, at slides 1, 2 and 3; "No results"; no marks after Escape.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-70] zoom and fit: the slide starts fitted to the page, zooming in lets it scroll, fit page restores it

- **Spec:** `04-slides`
- **Input:** Slide 1.
- **Flow:** 1) Zoom in three times and turn the wheel. 2) Ctrl+2. 3) Fit width from the list, and Ctrl+2.
- **Purpose:** Small print can be read, and the whole slide is one key away.
- **Expected output:** A larger zoom and a slide that moves; the zoom of the start; "Fit width", then "Fit page".
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-71] a hyperlink on a slide asks before opening, like any external link

- **Spec:** `04-slides`
- **Input:** A link with a web address on slide 1.
- **Flow:** Click it, read the question, and cancel.
- **Purpose:** A deck cannot send anybody to an address unseen.
- **Expected output:** The question shows the address of the link; nothing is opened after Cancel.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-72] Present starts a full-window show with the slide drawn by the engine and asks the window for full screen

- **Spec:** `04-slides`
- **Input:** The deck at slide 1; the window only writes down what it is asked.
- **Flow:** 1) Click Present. 2) Look at the window. 3) Click Exit.
- **Purpose:** The audience sees the slide and nothing else.
- **Expected output:** "1 / 3"; the show covers the window, black around a drawn slide; full screen, and back after Exit.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-73] in the show, click steps stay on the slide, hidden slides are skipped, and the show ends after the last slide

- **Spec:** `04-slides`
- **Input:** Slide 1 has two animations that wait for a click; slide 2 is hidden.
- **Flow:** 1) Present, and Right three times. 2) Left, End, Home. 3) End, then Right.
- **Purpose:** The show runs as its author has made it.
- **Expected output:** Two clicks on slide 1, then slide 3; 1, 3, 1; after slide 3 the deck is back.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-74] every advance and retreat key works in the show, a click on the stage advances, and Escape leaves

- **Spec:** `04-slides`
- **Input:** The show, from slide 3.
- **Flow:** 1) Each key that goes back. 2) The buttons. 3) Space, Enter, Page Down. 4) Three clicks on the stage. 5) Escape.
- **Purpose:** Any remote control and any habit works.
- **Expected output:** Every key back leaves slide 3; the buttons, the keys and the clicks go from 1 to 3; Escape ends the show.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-75] the show starts from the current slide, F5 starts it too, and the controls fade after a pause and return on movement

- **Spec:** `04-slides`
- **Input:** Slide 3, which has no advance time.
- **Flow:** 1) Type 3, press F5. 2) Move the pointer, then rest it. 3) Move it again, and wait 3.5 s.
- **Purpose:** The show begins where the speaker is, and nothing lies over the slide while they speak.
- **Expected output:** "3 / 3"; the bar is there, gone after about 2.5 s, and there again; the show does not move on by itself.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-76] a slide with a stored advance time moves on by itself after its animations

- **Spec:** `04-slides`
- **Input:** Slide 1: two animations, then "after 3 seconds".
- **Flow:** 1) F5 at slide 1. 2) Two clicks with the right arrow, and wait.
- **Purpose:** A show that its author has timed needs no hand.
- **Expected output:** The show goes to slide 3 without another key.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-77] the properties dialog counts slides and the sidebar toggles with F4

- **Spec:** `04-slides`
- **Input:** The deck.
- **Flow:** 1) Click the name of the file, then Escape. 2) F4 twice.
- **Purpose:** The facts of a deck are those of slides.
- **Expected output:** "Slides", "3" and "PPTX"; the thumbnails go and come back.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `05-dialogs`

#### [F-DESK-176] the large-file and link questions follow the design: tone badge, one sentence, the subject in a box, a hint, the safe button focused

- **Spec:** `05-dialogs`
- **Input:** `Style guide.docx` with a soft limit of 1,000 bytes, and its web link.
- **Flow:** 1) Open the guide, Enter. 2) Click the link, Enter.
- **Purpose:** Enter never does something risky.
- **Expected output:** The first question has a warning badge, name and size, and the focus on "Open anyway": it opens. The second has an info badge, the address, and the focus on Cancel: nothing opens.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-177] a notification card has its parts (tone badge, message, close, countdown), pauses under the pointer, closes on request, and Try again folds into the same card

- **Spec:** `05-dialogs`
- **Input:** The script link of `Style guide.docx`; `Broken.docx`.
- **Flow:** 1) Click the link, rest the pointer on the card for 7 seconds, and take it away. 2) Click the link and close the card. 3) Open the broken file and click "Try again".
- **Purpose:** A message never goes while it is being read.
- **Expected output:** The card stays under the pointer although its time is 6 seconds, and goes afterwards. The close button takes it away at once. The error card has a title and "Try again"; the same error again is "×2" on the same card.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-80] the password dialog is a labelled modal that takes focus, validates input, reports wrong passwords in words and opens with the right one

- **Spec:** `05-dialogs`
- **Input:** `Secret.docx`.
- **Flow:** 1) Open it. 2) A wrong password and Enter. 3) The right one and Open. 4) Look for the password in every element, in the settings and in the log.
- **Purpose:** The one secret the app ever sees.
- **Expected output:** A dialog "Password required" with the focus in a password field; Open is off while it is empty. "Incorrect password. Try again." is an alert, and the field is empty and focused again. The document opens, and no trace of the password is left.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-81] cancelling the password dialog opens nothing and shows no error; five wrong passwords stop the attempts

- **Spec:** `05-dialogs`
- **Input:** `Secret.docx`.
- **Flow:** 1) Open it, Cancel. 2) Open it, Escape. 3) Open it and answer wrongly until nobody asks any more. 4) "Choose another file", cancelled.
- **Purpose:** The user may change their mind, and guessing ends.
- **Expected output:** No document and no error after the first two. After four wrong answers (the first of the five attempts had no password) the error says that the password is incorrect. Then the home screen.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-82] the font notice lists what was replaced, appears once per open, and closes with OK, Enter or Escape

- **Spec:** `05-dialogs`
- **Input:** `Quarterly report.docx` with a font that is not installed; `Budget 2026.xlsx`.
- **Flow:** 1) Open the report, Enter. 2) Open it again, Escape. 3) Open the budget.
- **Purpose:** The reader knows that the lines may break elsewhere than in Word.
- **Expected output:** "1 font was replaced with similar fonts." with the focus on OK, for each open of the report; none for the budget.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-83] while a dialog is open the viewer behind it ignores the keyboard, and Escape closes the dialog

- **Spec:** `05-dialogs`
- **Input:** The question about the web link of `Style guide.docx`.
- **Flow:** 1) Click the link. 2) Press Ctrl+F, Ctrl+G, F4, Page Down, End, Ctrl+=, F11. 3) Escape.
- **Purpose:** A key for the dialog never changes the document.
- **Expected output:** No search bar, no go-to field, the same page, the sidebar still there, no full screen. The dialog is in the middle, and Escape opens nothing.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-84] the shortcut list and the properties dialog open from the menu and the file chip and close with Escape or their button

- **Spec:** `05-dialogs`
- **Input:** `Style guide.docx`, open.
- **Flow:** 1) More, Keyboard shortcuts, its button. 2) More, Properties, its button. 3) The file chip, Escape.
- **Purpose:** Every key can be looked up.
- **Expected output:** The list names the 16 actions and their keys; each dialog closes.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-85] a notification says what happened, sits above the status bar, disappears by itself, and a repeat folds into the same card

- **Spec:** `05-dialogs`
- **Input:** The script link and the file link of `Style guide.docx`.
- **Flow:** 1) Click the one, then the other. 2) Wait.
- **Purpose:** Messages neither pile up nor stay.
- **Expected output:** An alert above the status bar; the second one makes it "×2"; it goes after some seconds.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-86] the changed-on-disk banner offers Reload, can be dismissed, and comes back when the file changes again

- **Spec:** `05-dialogs`
- **Input:** `Banner.docx`: the report, then the review draft, then the report, then the draft.
- **Flow:** 1) Open it and change it. 2) Dismiss. 3) Change it twice. 4) Reload.
- **Purpose:** The reader decides which version is on screen.
- **Expected output:** The banner has text and "Reload"; the pages stay until Reload, which shows the newest version.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-87] a file that fails to open next to an open document is a message, and the open document stays

- **Spec:** `05-dialogs`
- **Input:** `Quarterly report.docx` and `Broken.docx`.
- **Flow:** 1) Open the report. 2) Open the broken file.
- **Purpose:** One bad file does not take the reader away from a good one.
- **Expected output:** A card with the headline and the reason; the report is still in front and there is no error screen.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-88] a large file shows progress while it opens: the loading bar and the page-shaped skeleton

- **Spec:** `05-dialogs`
- **Input:** `Tall sheet.xlsx` with 200,000 rows.
- **Flow:** 1) Open it and look at the window meanwhile. 2) Wait for the cells.
- **Purpose:** The app is seen to work.
- **Expected output:** A progress bar 4 px high, drawn with the colours of the brand, and an empty page. Both are gone when the cells are there.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `06-layout`

#### [F-DESK-100] resizing keeps the reader's place and recomputes the fit

- **Spec:** `06-layout`
- **Input:** `Quarterly report.docx`, page 4, at fit width.
- **Flow:** 1) Make the window 900 by 700. 2) Make it 1280 by 860 again.
- **Purpose:** Moving the window beside another one does not lose the page.
- **Expected output:** A smaller zoom and page 4, then the zoom from before and page 4.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-101] both themes set every colour token of the design system, and the app shows the theme that was chosen

- **Spec:** `06-layout`
- **Input:** The 34 colours of the design in light and dark; `Notes.txt`.
- **Flow:** 1) Compare the light colours. 2) Choose "Dark" in the More menu and compare the dark ones.
- **Purpose:** The app and the design have one set of colours.
- **Expected output:** Every colour has the value of the design file, and the top bar is drawn in it. (v1.0 read CSS variables; there are none here: README L8.)
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-102] the chrome is dark in the dark theme while pages stay white, and the topbar, canvas and sidebar use their own surfaces

- **Spec:** `06-layout`
- **Input:** `Notes.txt` in the dark theme.
- **Flow:** 1) Read the colour of the top bar, the canvas, the sidebar, the status bar and the page.
- **Purpose:** Dark around the page, and the page as it is printed.
- **Expected output:** The colours of the design for dark; white paper; the yellow and the orange of the search in both themes.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-103] a new install takes the system's theme once and saves it; after that only an explicit Light or Dark counts

- **Spec:** `06-layout`
- **Input:** A new data folder on a dark system; `Notes.txt`.
- **Flow:** 1) Start. 2) The system becomes light. 3) Start again on a light system. 4) Choose Light, and the system becomes dark.
- **Purpose:** The app does not change its looks behind the reader's back.
- **Expected output:** Dark, and the menu says so; still dark; still dark; light, whatever the system says.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-104] bars, controls and panels have the sizes of the design system

- **Spec:** `06-layout`
- **Input:** `Budget 2026.xlsx` and `Quarterly report.docx`.
- **Flow:** 1) Measure the bars and buttons of the workbook, the search bar and the sidebar. 2) Measure the page box, the thumbnails and the space between two pages of the report.
- **Purpose:** The app looks as it was designed.
- **Expected output:** Top bar 52, status bar 28, cell bar and sheet tabs 32, buttons 40 by 40, tab strip 48 with tabs of 40, file 40, search bar 48, sidebar 240, page box 48 by 32, thumbnails 120, pages 16 apart.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-105] type follows the design system: Inter or the system font, 14/13/12 px sizes, weights and the mono face for cells

- **Spec:** `06-layout`
- **Input:** The styles that the file chip, status bar, sidebar tab, dialog title and cell address are drawn with.
- **Flow:** 1) Read size, line height, weight and face of each. 2) Open the elements.
- **Purpose:** One scale of type everywhere.
- **Expected output:** 13 px of weight 500, 12 px on 16, 13 px of weight 500, 16 px of weight 500, and the mono face. Every one of the elements is there.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-106] keyboard focus shows a 2 px accent outline on every control

- **Spec:** `06-layout`
- **Input:** `Budget 2026.xlsx`, open.
- **Flow:** 1) Press Tab until each control of the top bar has had the focus. 2) Click one.
- **Purpose:** A reader without a mouse sees where they are.
- **Expected output:** Left of the focused control the row of pixels crosses two pixels in the accent colour; none is there before it has the focus, and none after a click.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-107] with reduced motion requested, transitions and the shake animation are off

- **Spec:** `06-layout`
- **Input:** The search button.
- **Flow:** 1) Move the pointer on it. 2) Switch animations off in the system and do it again. 3) Switch them on.
- **Purpose:** Movement makes some people ill.
- **Expected output:** The colour fades over several frames; without animations it is there at once; then it fades again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-95] Word at every width: full layout from 1200 px, drawer sidebar and merged fit menu from 768 px, phone layout below

- **Spec:** `06-layout`
- **Input:** `Quarterly report.docx` at 1280, 1200, 1199, 900, 768, 767, 600 and 480 px.
- **Flow:** 1) At each width look for the controls. 2) Below 1200 px open the zoom menu and the sidebar, and click beside it.
- **Purpose:** Everything that fits is there, and nothing is cut off.
- **Expected output:** From 1200 px: sidebar beside the page, fit menu, zoom, full screen and badge. From 768 px: the sidebar is a drawer 240 px wide and the zoom menu has the fits. Below: a floating "1 / 8" and no zoom.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-96] Excel at every width: the same layouts, with the cell bar, tabs and quick stats kept

- **Spec:** `06-layout`
- **Input:** `Budget 2026.xlsx` at the eight widths.
- **Flow:** 1) At each width look for the controls. 2) Below 1200 px press F4 and click beside the drawer.
- **Purpose:** A table can be read on a narrow window as well.
- **Expected output:** Cell bar, sheet tabs and grid at every width; no page box and no fit menu. Below 768 px neither the "Read-only" of the cell bar nor zoom nor full screen. The list of sheets is a drawer below 1200 px.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-97] PowerPoint at every width: Present stays on tablet and desktop, goes on the phone; notes and thumbnails adapt

- **Spec:** `06-layout`
- **Input:** `Pitch deck.pptx` at the eight widths.
- **Flow:** 1) At each width look for the controls.
- **Purpose:** The show can be started wherever there is room for it.
- **Expected output:** The notes and one slide at every width. Present from 768 px, the fit menu and the thumbnails from 1200 px, and the zoom on one line.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-98] the home screen fits every width: the drop zone is at most 520 px and 90% wide, nothing overflows

- **Spec:** `06-layout`
- **Input:** The home screen at the eight widths.
- **Flow:** 1) At each width measure the drop zone.
- **Purpose:** The first thing a new user sees is whole.
- **Expected output:** At most 520 px and 90 % of the window, and inside it.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-99] the window cannot be made smaller than 480 x 360

- **Spec:** `06-layout`
- **Input:** The window.
- **Flow:** 1) Ask the window what it tells the system about its smallest size.
- **Purpose:** The controls never lie on top of each other.
- **Expected output:** 480 by 360, and its frame around it. The system stops the hand of the user there.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `07-keyboard`

#### [F-DESK-110] every shortcut of the design system works in a Word document

- **Spec:** `07-keyboard`
- **Input:** `Quarterly report.docx`; `Notes.txt` is what the file picker answers.
- **Flow:** 1) Ctrl+F, Ctrl+G, each with Escape. 2) Page Down, End, Home. 3) Ctrl+= and Ctrl+-, 0, 2, 1, Ctrl+0, Ctrl+1. 4) F4 twice, F11 twice, Ctrl+O. 5) F5, N and G.
- **Purpose:** The app can be used without a mouse.
- **Expected output:** Each key does what the list of shortcuts says; the keys of slides do nothing in a text.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-111] shortcuts in Excel and PowerPoint: Find, Go to, zoom, sidebar; Present, notes, grid and arrows

- **Spec:** `07-keyboard`
- **Input:** `Budget 2026.xlsx` and `Pitch deck.pptx`.
- **Flow:** 1) Workbook: Ctrl+F, Ctrl+G, Ctrl+=, 0, F4. 2) Slides: right arrow, N, G twice, F5 and F11 with Escape.
- **Purpose:** The same keys everywhere, and the keys of a show.
- **Expected output:** Bars and fields open; 125 % and 100 %; the list of sheets; slide 2, the notes, the grid; F5 and F11 both start the show.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-112] typing in a field never triggers a viewer shortcut

- **Spec:** `07-keyboard`
- **Input:** `Pitch deck.pptx`.
- **Flow:** 1) Type "ng012 " and the left arrow in the search. 2) Type "n0" in the go-to field. 3) Type "12" in the page box.
- **Purpose:** A letter in a field is a letter.
- **Expected output:** No notes, no grid, and the same zoom and slide each time; the text stands in the field.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-113] hovering an icon button shows its name and shortcut after about half a second

- **Spec:** `07-keyboard`
- **Input:** The buttons of the top bar over `Quarterly report.docx`.
- **Flow:** 1) Rest the pointer on the search button and look after 0.15 s and after 1 s. 2) Move it away. 3) Do the same with the other buttons.
- **Purpose:** Every icon can be explained, and its key learned.
- **Expected output:** Nothing at first, then "Search Ctrl+F"; gone with the pointer; the names and keys of the design on the others.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-114] every control on every screen has an accessible name

- **Spec:** `07-keyboard`
- **Input:** `Quarterly report.docx`, `Budget 2026.xlsx`, `Pitch deck.pptx` and the home screen.
- **Flow:** 1) On each screen look at every control; in the last two documents with the search and the More menu open.
- **Purpose:** A screen reader can say what a control is.
- **Expected output:** None without a name.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-115] roles and states: tabs, menus, toggles, search, progress and status are exposed

- **Spec:** `07-keyboard`
- **Input:** `Style guide.docx`.
- **Flow:** 1) Look at the tabs of the sidebar and of the documents. 2) Open the outline, the More menu, the zoom menu and the search. 3) Read the text of the first page.
- **Purpose:** A screen reader knows what a control does and how it stands.
- **Expected output:** Two lists of tabs, each with one selected tab; a tree with rows; a menu button that says whether it is open; toggles that say on or off; the count as a status; the words of the page.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-116] the top bar is reachable with Tab in a sensible order, and Enter or Space activates the focused control

- **Spec:** `07-keyboard`
- **Input:** `Style guide.docx`, open.
- **Flow:** 1) From the sidebar button press Tab eleven times. 2) Press Enter on "Zoom in" and Space on "Zoom out".
- **Purpose:** Every control can be reached and used without a mouse.
- **Expected output:** Sidebar, file, previous page, page box, next page, zoom out, zoom level, zoom in, fit, search, full screen, More, in this order. The zoom grows, then shrinks.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-117] popovers close on Escape, on an outside click and after a choice, and only one is open at a time

- **Spec:** `07-keyboard`
- **Input:** `Style guide.docx`, open.
- **Flow:** 1) Open More and click the page. 2) Open the zoom menu, then More. 3) Choose "Status bar", twice.
- **Purpose:** A menu is never in the way.
- **Expected output:** Each time the menu goes; only one is open; the status bar goes and comes back.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `09-performance`

#### [F-DESK-160] a long Word document (1,500 paragraphs) shows its first page within 2 seconds and says how many pages it has

- **Spec:** `09-performance`
- **Input:** `Long report.docx`.
- **Flow:** 1) Open it. 2) Read the number of pages in the top bar and in the status bar.
- **Purpose:** A long document is no reason to wait.
- **Expected output:** The first page is drawn within 2 s; more than 60 pages, the same number in both bars.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-161] jumping to the end and back shows the target page within 2 seconds

- **Spec:** `09-performance`
- **Input:** `Long report.docx`, open.
- **Flow:** 1) Press End. 2) Press Home.
- **Purpose:** Every part of a document is as near as the first page.
- **Expected output:** The last page is drawn, with dark letters on it, within 2 s; the first one as well.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-162] scrolling through the whole document never blocks a frame for long, and memory stays bounded

- **Spec:** `09-performance`
- **Input:** `Long report.docx`, open.
- **Flow:** 1) Turn the wheel 60 times, from the first page to the last.
- **Purpose:** Scrolling is smooth however long the document is.
- **Expected output:** No step takes 200 ms, which includes the way of the test to the app and back. At most 12 pages and 24 thumbnails are elements at any time.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-163] search over the whole long document answers within 3 seconds

- **Spec:** `09-performance`
- **Input:** `Long report.docx`, open; the word "lorem", which is in each of its 1,500 paragraphs.
- **Flow:** 1) Press Home and Ctrl+F. 2) Type the word.
- **Purpose:** The worst case of a search is still quick.
- **Expected output:** The bar says "1 of" the number of matches within 3 s.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-164] a normal Word document shows its first page within 1.5 seconds of the request, and before any thumbnail

- **Spec:** `09-performance`
- **Input:** `Quarterly report.docx`, 8 pages.
- **Flow:** 1) Open it and look at the page and the thumbnails until both are drawn.
- **Purpose:** What the reader wants to see comes first.
- **Expected output:** The page is there within 1.5 s. No thumbnail is seen before it.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `10-pdf`

#### [F-PDF-01] [F-PDF-07] opens a PDF with real page pixels, the pager, the status bar and the thumbnails

- **Spec:** `10-pdf`
- **Input:** `Field manual.pdf` with five pages; a red square on page 1.
- **Flow:** 1) Open it. 2) Look at the bars, the thumbnails and the pixels of page 1.
- **Purpose:** A PDF is read like any other document.
- **Expected output:** Page 1 of 5, "Continuous", "Fit width", five thumbnails; letters, a red square and white paper.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-03] a PDF with a wrong cross-reference table is repaired: it opens, with a notice

- **Spec:** `10-pdf`
- **Input:** `Repaired.pdf`, whose table of places points nowhere.
- **Flow:** Open it, read the notice and close it.
- **Purpose:** A file with a small fault can still be read, and the reader knows about it.
- **Expected output:** "repaired for viewing", and a page with letters.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-05] a protected PDF asks for the password, reports a wrong one in words, and opens with the right one without keeping it

- **Spec:** `10-pdf`
- **Input:** `Secret.pdf`, whose password is "ViewDocs1".
- **Flow:** 1) Open it. 2) A wrong password, then the right one. 3) Open it again and cancel.
- **Purpose:** Protected files open, and the password stays with the user.
- **Expected output:** "Incorrect password. Try again.", then the page. The password is neither in the window nor in the settings. Cancel opens nothing and is no error.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-06] pages can differ in size: the landscape page is wide and so is its thumbnail

- **Spec:** `10-pdf`
- **Input:** The manual, whose fourth page is landscape.
- **Flow:** 1) Go to page 4 and measure it, its neighbour and the thumbnails. 2) Click thumbnail 1.
- **Purpose:** Each page keeps its own shape.
- **Expected output:** Page 4 and its thumbnail are wider than high, the others higher than wide.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-17] Match case narrows the results and no results is said in words

- **Spec:** `10-pdf`
- **Input:** The manual, which has "torque" only in small letters.
- **Flow:** Search for "TORQUE"; Match case on and off; Escape.
- **Purpose:** Nothing found must be said.
- **Expected output:** 20 matches, "No results" without a mark, and 20 again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-17] search marks every match, steps with Enter and Shift+Enter, wraps, and finds a word on a later page

- **Spec:** `10-pdf`
- **Input:** "torque", four times on each of the five pages; "Reference", only on page 4.
- **Flow:** 1) Search and step with the keys. 2) The button for the next. 3) The other word. 4) Escape.
- **Purpose:** A manual is read by its words.
- **Expected output:** 20 matches with one current; before the first comes the last. The other word leads to page 4. Closing takes the marks away.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-17] selecting text and copying it puts the page's text on the clipboard

- **Spec:** `10-pdf`
- **Input:** The first line of the body on page 1.
- **Flow:** 1) Drag the mouse over the line. 2) Press Ctrl+C.
- **Purpose:** Text can be taken out of a PDF.
- **Expected output:** The clipboard has the line; page 1 has ten runs of text or more.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-18] links: web and mail ask first, scripts and files are blocked, a named destination navigates, a script action is no link

- **Spec:** `10-pdf`
- **Input:** The six link annotations of page 1, one of them with a script action.
- **Flow:** 1) The web link: cancel, then open. 2) The mail link: cancel. 3) The script and the file link. 4) The link to the appendix.
- **Purpose:** A PDF cannot start anything by itself.
- **Expected output:** Five links. Only the confirmed address reaches the system; blocked ones show a message; the last one leads to page 5 without a question.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-18] the bookmark outline shows two levels, collapses, follows the page, and jumps through explicit and named destinations

- **Spec:** `10-pdf`
- **Input:** The four bookmarks of the manual.
- **Flow:** 1) Open the outline tab. 2) Close and open "Introduction". 3) Click "Procedures", then "Appendix".
- **Purpose:** Bookmarks are the headings of a PDF.
- **Expected output:** Four rows, "Scope" below "Introduction"; pages 3 and 5, and the mark follows.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-19] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap

- **Spec:** `10-pdf`
- **Input:** The manual, on page 1.
- **Flow:** 1) Ctrl+= 12 times. 2) Count the tiles. 3) Ctrl+1.
- **Purpose:** Sharp text at any zoom without a picture of a size that no memory holds.
- **Expected output:** At a zoom of 6 or more there are 1 to 40 tiles, and no picture of a page has a side of 5000 pixels.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-19] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls

- **Spec:** `10-pdf`
- **Input:** The manual, on page 3.
- **Flow:** 1) Layout: Single page, and the next page. 2) Two pages. 3) Continuous.
- **Purpose:** Three ways to read, also when pages differ in size.
- **Expected output:** Page 3, then the landscape page 4 alone. Then two pages in one row, both whole in the window. Then one page in each row.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-19] paper colours: white by default, dark and sepia on request

- **Spec:** `10-pdf`
- **Input:** The manual, on page 1.
- **Flow:** Choose Paper three times: Dark, Sepia, White.
- **Purpose:** Reading at night.
- **Expected output:** White, dark, yellowish and white paper.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-19] thumbnails jump to their page; the pager, Go to and the keys navigate

- **Spec:** `10-pdf`
- **Input:** The manual, on page 1.
- **Flow:** 1) Thumbnail 3, next, previous. 2) Type 5. 3) Go to 2, then 99. 4) End and Home.
- **Purpose:** Every way to another page.
- **Expected output:** Each leads to its page and the status bar follows; there is no page 99, so nothing moves.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-20] a damaged PDF shows one clear message and a good file clears it; a PDF under a .docx name opens by its content

- **Spec:** `10-pdf`
- **Input:** `Broken.pdf`, a header with nothing behind it; `Actually a PDF.docx`.
- **Flow:** 1) Open the first. 2) Open the second.
- **Purpose:** What is in a file counts, not its name.
- **Expected output:** "This file can't be opened." with a detail; then one page with letters and no message.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-21] the More menu of a PDF has layout and paper but no review markup or field codes; properties lists the facts

- **Spec:** `10-pdf`
- **Input:** The manual, open.
- **Flow:** 1) Open the More menu. 2) Click the file name. 3) Escape.
- **Purpose:** Only what a PDF has.
- **Expected output:** Six items. Name, PDF, a size in KB, five pages, the title and the author.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-PDF-21] the home screen lists PDF among the formats, and a recent PDF reopens from it

- **Spec:** `10-pdf`
- **Input:** The home screen, after the manual was read.
- **Flow:** Click the manual in the list of recent files.
- **Purpose:** Going on with what was read before.
- **Expected output:** "PDF" among the formats; the manual opens with its five pages.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `11-vector`

#### [F-VEC-01] [F-VEC-03] [F-VEC-04] [F-VEC-05] [F-VEC-07] opens a VectorCraft document with one page per artboard, real pixels, the pager and the thumbnails

- **Spec:** `11-vector`
- **Input:** `Field poster.vectorcraft` with three artboards; the first has a sky from navy to yellow and a red disc.
- **Flow:** 1) Open it. 2) Look at the bars, the thumbnails and the pixels of page 1.
- **Purpose:** A poster is read like any other document.
- **Expected output:** Page 1 of 3, "Fit page", three thumbnails; navy above, yellow below, red in the middle.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-01] a compressed document and one under the old .drawcraft name open

- **Spec:** `11-vector`
- **Input:** `Packed art.vectorcraft` and `Old art.drawcraft`, each with one artboard.
- **Flow:** Open one after the other.
- **Purpose:** Older files stay readable.
- **Expected output:** A red square with white letters; a blue square.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-03] artboards can differ in size: the second is wide and so is its thumbnail

- **Spec:** `11-vector`
- **Input:** The poster: an upright, a wide and a square artboard.
- **Flow:** Go to page 2 and measure it and the thumbnails.
- **Purpose:** Each artboard keeps its own shape.
- **Expected output:** Page 2 is wider than high; the thumbnails are upright, wide and square.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-08] [F-VEC-09] [F-VEC-10] [F-VEC-16] clip groups, blend modes, outer glow and text are drawn on the first artboard

- **Spec:** `11-vector`
- **Input:** Artboard "Front".
- **Flow:** Read pixels inside and outside the clip, on the overlap, beside the glowing square and on the text.
- **Purpose:** What the engine draws reaches the window.
- **Expected output:** Green only inside the circle; yellow over cyan is green; a magenta glow; white letters.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-11] [F-VEC-12] [F-VEC-13] [F-VEC-14] live blend, radial repeat, envelope warp and an embedded image are drawn on the second artboard

- **Spec:** `11-vector`
- **Input:** Artboard "Back".
- **Flow:** Read pixels of the repeat, the bent bar, the blend and the image.
- **Purpose:** What the engine draws reaches the window.
- **Expected output:** Copies around an empty centre; the bar up at the left and down at the right; purple between red and blue; the four pixels of the image.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-17] search marks every match across artboards, steps, wraps, and finds a word on a later artboard

- **Spec:** `11-vector`
- **Input:** "torque", three times on artboard 1; "Reference", only on artboard 3.
- **Flow:** 1) Search and step. 2) The other word. 3) In capitals with Match case. 4) Escape.
- **Purpose:** Words on a poster are found as well.
- **Expected output:** Three matches with one current, over both ends; page 3; "No results"; no mark after closing.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-17] selecting text and copying it puts the artboard's text on the clipboard

- **Spec:** `11-vector`
- **Input:** The heading of artboard 1.
- **Flow:** 1) Drag the mouse over it. 2) Press Ctrl+C.
- **Purpose:** Text can be taken out of a poster.
- **Expected output:** The clipboard has the heading.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-18] the outline lists the artboards by name, follows the page and jumps to one

- **Spec:** `11-vector`
- **Input:** The poster, on page 1.
- **Flow:** 1) Open the outline tab. 2) Click "Notes", then "Front".
- **Purpose:** Artboards have names.
- **Expected output:** "Front", "Back", "Notes"; pages 3 and 1.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-19] paper colours: dark and sepia on request, white again after

- **Spec:** `11-vector`
- **Input:** Artboard "Notes", which is mostly paper.
- **Flow:** Choose Paper three times: Dark, Sepia, White.
- **Purpose:** Reading at night.
- **Expected output:** Its corner is white, dark, yellowish and white.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-19] thumbnails jump to their artboard; the pager, Go to and the keys navigate

- **Spec:** `11-vector`
- **Input:** The poster, on page 2.
- **Flow:** 1) Thumbnail 3, previous. 2) Go to 1, then 99.
- **Purpose:** Every way to another artboard.
- **Expected output:** Each leads to its page; there is no page 99, so nothing moves.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-20] damaged and too-new documents show one clear message, and a VectorCraft file under a .docx name opens by its content

- **Spec:** `11-vector`
- **Input:** `Broken.vectorcraft`, `Newer.vectorcraft`, `Actually vector.docx`.
- **Flow:** Open one after the other.
- **Purpose:** What is in a file counts, and the reader is told why one does not open.
- **Expected output:** "This file can't be opened." twice; then a red page and no message.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-21] the More menu of a VectorCraft document has layout and paper but no review markup or field codes; properties lists the facts

- **Spec:** `11-vector`
- **Input:** The poster, open.
- **Flow:** 1) Open the More menu. 2) Click the file name. 3) Escape.
- **Purpose:** Only what a poster has.
- **Expected output:** Six items. Name, VECTORCRAFT, a size in KB, three pages and the title.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-VEC-21] the home screen lists VectorCraft among the formats, and a recent document reopens from it

- **Spec:** `11-vector`
- **Input:** The home screen, after the poster was read.
- **Flow:** Click the poster in the list of recent files.
- **Purpose:** Going on with what was read before.
- **Expected output:** "VectorCraft" among the formats; the poster opens with its three artboards.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `12-design`

#### [F-FIG-01] [F-FIG-03] opens a FigCraft document with one page per screen, the pager, the status bar and the thumbnails

- **Spec:** `12-design`
- **Input:** `Trail app.figcraft` with three screens on two document pages.
- **Flow:** 1) Open it. 2) Look at the bars, the thumbnails and the pixels of page 1.
- **Purpose:** A design is read like any other document.
- **Expected output:** Page 1 of 3, "Fit page", three thumbnails; a dark ground with white letters.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-01] a bare document.json opens like the archive

- **Spec:** `12-design`
- **Input:** `Bare design.figcraft`, one red screen without an archive around it.
- **Flow:** Open it.
- **Purpose:** Both ways a design is saved.
- **Expected output:** One red page.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-03] screens can differ in size: the first is wide and so is its thumbnail

- **Spec:** `12-design`
- **Input:** The app: a wide screen and two upright ones.
- **Flow:** Measure page 1 and the thumbnails.
- **Purpose:** Each screen keeps its own shape.
- **Expected output:** Page 1 is wider than high; the thumbnails are wide, upright and upright.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-04] [F-FIG-05] [F-FIG-06] [F-FIG-07] [F-FIG-09] [F-FIG-10] [F-FIG-11] gradient, rounded card with its shadow, donut, inside stroke, boolean, background blur and text are drawn on Home

- **Spec:** `12-design`
- **Input:** Screen "Home".
- **Flow:** Go to page 2 and read pixels of each shape.
- **Purpose:** What the engine draws reaches the window.
- **Expected output:** Navy above and yellow below; a white card without its corner and with a shadow; a ring with a hole; a black edge; the overlap cut away; stripes blurred under the panel; white letters.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-12] instances draw their stored children and the second screen shows its own colours

- **Spec:** `12-design`
- **Input:** Screen "Detail" with an instance of a component.
- **Flow:** Go to page 3 and read pixels of the ground, the instance and its child.
- **Purpose:** What the engine draws reaches the window.
- **Expected output:** Light grey, blue and yellow.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-13] search marks every match across screens, steps, wraps, and finds a word on a later screen

- **Spec:** `12-design`
- **Input:** "trail", twice on Home and once on Detail; "Reference", only on the first screen.
- **Flow:** 1) Search and step. 2) The other word, from page 3. 3) In capitals with Match case. 4) Escape.
- **Purpose:** Words in a design are found as well.
- **Expected output:** Three matches with one current, over both ends; page 1; "No results"; no mark after closing.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-13] selecting text and copying it puts the screen's text on the clipboard

- **Spec:** `12-design`
- **Input:** The heading of Home.
- **Flow:** 1) Drag the mouse over it. 2) Press Ctrl+C.
- **Purpose:** Text can be taken out of a design.
- **Expected output:** The clipboard has the heading.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-14] the outline lists the document pages with their screens, follows the page and jumps to one

- **Spec:** `12-design`
- **Input:** The app, on page 2.
- **Flow:** 1) Open the outline tab. 2) Click "Detail", then "Home".
- **Purpose:** Screens have names, and belong to a page of the design.
- **Expected output:** "Specs" with "Wide", "App" with "Home" and "Detail"; pages 3 and 2.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-15] paper colours: dark and sepia on request, white again after

- **Spec:** `12-design`
- **Input:** Screen "Detail", whose own ground is light grey.
- **Flow:** Choose Paper three times: Dark, Sepia, White.
- **Purpose:** Reading at night.
- **Expected output:** Its corner is light, dark, yellowish and light.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-15] thumbnails jump to their screen; the pager, Go to and the keys navigate

- **Spec:** `12-design`
- **Input:** The app, on page 1.
- **Flow:** 1) Thumbnail 3, previous. 2) Go to 1, then 99.
- **Purpose:** Every way to another screen.
- **Expected output:** Each leads to its page; there is no page 99, so nothing moves.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-16] damaged and too-new documents show one clear message, and a FigCraft file under a .docx name opens by its content

- **Spec:** `12-design`
- **Input:** `Broken.figcraft`, `Newer.figcraft`, `Actually a design.docx`.
- **Flow:** Open one after the other.
- **Purpose:** What is in a file counts, and the reader is told why one does not open.
- **Expected output:** "This file can't be opened." twice; then a red page and no message.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-17] the More menu of a FigCraft document has layout and paper but no review markup or field codes; properties lists the facts

- **Spec:** `12-design`
- **Input:** The app, open.
- **Flow:** 1) Open the More menu. 2) Click the file name. 3) Escape.
- **Purpose:** Only what a design has.
- **Expected output:** Six items. Name, FIGCRAFT, a size in KB, three pages and the title.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-17] the home screen lists Figma among the formats, and a recent document reopens from it

- **Spec:** `12-design`
- **Input:** The home screen, after the app was read.
- **Flow:** Click the app in the list of recent files.
- **Purpose:** Going on with what was read before.
- **Expected output:** "Figma" among the formats; the app opens with its three screens.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-FIG-18] [F-FIG-19] [F-FIG-20] [F-FIG-21] opens a Figma .fig: screens, stored outlines, a component override and property, stored text and search

- **Spec:** `12-design`
- **Input:** `Wallet screens.fig` with a screen and a component.
- **Flow:** 1) Open it and read pixels of both pages. 2) Search for "hello".
- **Purpose:** Files of Figma itself are read as well.
- **Expected output:** Two pages: red, blue instead of green, a hidden square, black letters; the component is green. One match.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `13-tabs`

#### [F-DESK-170] each open file is a tab in a 48 px strip above the top bar: format icon, name, the active one marked, the full name as tooltip

- **Spec:** `13-tabs`
- **Input:** The report, the budget and the deck.
- **Flow:** 1) Look at the home screen. 2) Open three files. 3) Measure the strip. 4) Look at the tabs. 5) Close all.
- **Purpose:** What is open is seen at a glance.
- **Expected output:** No strip at home; three tabs in their order, the last one active and with the gradient; 48 px high, right above the bar.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-171] a click, the arrow keys in the strip and Ctrl/⌘ Tab switch documents; stepping wraps around both ends

- **Spec:** `13-tabs`
- **Input:** The report, the budget and the deck.
- **Flow:** 1) Click the first tab. 2) Ctrl+Tab three times. 3) Ctrl+Shift+Tab. 4) In the strip: Left, Home, End.
- **Purpose:** Changing between files needs no menu.
- **Expected output:** Report; budget, deck, report; deck; budget, report, deck.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-172] the + after the last tab and Ctrl/⌘ T show the file picker, and each chosen file becomes a new tab

- **Spec:** `13-tabs`
- **Input:** The report; the picker answers with the budget, the deck, and nothing.
- **Flow:** 1) Look at the +. 2) Click it. 3) Ctrl+T. 4) Click it and cancel.
- **Purpose:** A new tab is always a new file.
- **Expected output:** The + follows the tab within 24 px and has a name; two tabs, three tabs, still three and no message.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-173] closing: the tab that slides into its place takes over, the last tab falls back to its left neighbour; ×, middle click and Ctrl/⌘ W close; the last close shows the home screen

- **Spec:** `13-tabs`
- **Input:** The report, the budget and the deck.
- **Flow:** 1) Ctrl+W on the first. 2) Ctrl+W on the last. 3) Open the report, middle click on the budget. 4) The cross. 5) The keys at home.
- **Purpose:** Closing one file never loses the place among the others.
- **Expected output:** Budget; budget; the report stays active; home; still home.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-174] a spinner tab while a file is still opening, and a dot on a tab whose file changed on disk (with a tooltip that says so)

- **Spec:** `13-tabs`
- **Input:** The report and a sheet of 200,000 rows; then a copy of the report that is written over.
- **Flow:** 1) Open the large sheet with the +. 2) Open the copy and the budget, write over the copy. 3) Go to it and choose Reload.
- **Purpose:** The strip says what is still coming and what is out of date.
- **Expected output:** A busy tab with the name that is no control, gone once the sheet is there; one dot; the banner; no dot.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-175] at phone width the strip scrolls inside itself: the page never scrolls sideways, the + stays reachable and its tooltip stays inside the window

- **Spec:** `13-tabs`
- **Input:** Five documents, 480 by 800 points.
- **Flow:** 1) Open them. 2) Make the window narrow. 3) Look at the strip. 4) Rest on the +.
- **Purpose:** Many files stay usable in a small window.
- **Expected output:** Bar, strip, + and tooltip are inside the window; the active tab is seen whole.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `14-sharpness`

#### [F-DESK-180] pages are shown pixel for pixel at 1.25x, at every zoom and for every kind of document

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx`, `Field manual.pdf`, `Field poster.vectorcraft` and `Trail app.figcraft`.
- **Flow:** 1) Measure the first page of the report as opened, and after Ctrl+= twice, Ctrl+- and Ctrl+0. 2) Measure up to three pages. 3) Measure the first page of the others.
- **Purpose:** Text is as sharp as the screen allows.
- **Expected output:** Each bitmap covers as many pixels as it has, from a whole pixel on.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-180] pages are shown pixel for pixel at 1.5x, at every zoom and for every kind of document

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx`, `Field manual.pdf`, `Field poster.vectorcraft` and `Trail app.figcraft`.
- **Flow:** 1) Measure the first page of the report as opened, and after Ctrl+= twice, Ctrl+- and Ctrl+0. 2) Measure up to three pages. 3) Measure the first page of the others.
- **Purpose:** Text is as sharp as the screen allows.
- **Expected output:** Each bitmap covers as many pixels as it has, from a whole pixel on.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-180] pages are shown pixel for pixel at 1x, at every zoom and for every kind of document

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx`, `Field manual.pdf`, `Field poster.vectorcraft` and `Trail app.figcraft`.
- **Flow:** 1) Measure the first page of the report as opened, and after Ctrl+= twice, Ctrl+- and Ctrl+0. 2) Measure up to three pages. 3) Measure the first page of the others.
- **Purpose:** Text is as sharp as the screen allows.
- **Expected output:** Each bitmap covers as many pixels as it has, from a whole pixel on.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-180] pages are shown pixel for pixel at 2x, at every zoom and for every kind of document

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx`, `Field manual.pdf`, `Field poster.vectorcraft` and `Trail app.figcraft`.
- **Flow:** 1) Measure the first page of the report as opened, and after Ctrl+= twice, Ctrl+- and Ctrl+0. 2) Measure up to three pages. 3) Measure the first page of the others.
- **Purpose:** Text is as sharp as the screen allows.
- **Expected output:** Each bitmap covers as many pixels as it has, from a whole pixel on.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 1.25x

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` and `Pitch deck.pptx`.
- **Flow:** 1) Measure the first thumbnail of each. 2) Press G and measure the first slide of the grid.
- **Purpose:** Small pictures are as sharp as large ones.
- **Expected output:** Each bitmap covers its own pixels; a thumbnail of a page is 120 points wide.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 1.5x

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` and `Pitch deck.pptx`.
- **Flow:** 1) Measure the first thumbnail of each. 2) Press G and measure the first slide of the grid.
- **Purpose:** Small pictures are as sharp as large ones.
- **Expected output:** Each bitmap covers its own pixels; a thumbnail of a page is 120 points wide.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 1x

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` and `Pitch deck.pptx`.
- **Flow:** 1) Measure the first thumbnail of each. 2) Press G and measure the first slide of the grid.
- **Purpose:** Small pictures are as sharp as large ones.
- **Expected output:** Each bitmap covers its own pixels; a thumbnail of a page is 120 points wide.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at 2x

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` and `Pitch deck.pptx`.
- **Flow:** 1) Measure the first thumbnail of each. 2) Press G and measure the first slide of the grid.
- **Purpose:** Small pictures are as sharp as large ones.
- **Expected output:** Each bitmap covers its own pixels; a thumbnail of a page is 120 points wide.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 1.25x

- **Spec:** `14-sharpness`
- **Input:** `Budget 2026.xlsx` and `Pitch deck.pptx`.
- **Flow:** 1) Read the pixels of empty cells. 2) Start the show and measure the slide.
- **Purpose:** Thin lines are thin, and a slide on the wall is sharp.
- **Expected output:** The grid is drawn by the app itself, not as a bitmap: it stands on a whole pixel, and its lines are in one colour with no half tone beside them. The bitmap of the show covers its own pixels.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 1.5x

- **Spec:** `14-sharpness`
- **Input:** `Budget 2026.xlsx` and `Pitch deck.pptx`.
- **Flow:** 1) Read the pixels of empty cells. 2) Start the show and measure the slide.
- **Purpose:** Thin lines are thin, and a slide on the wall is sharp.
- **Expected output:** The grid is drawn by the app itself, not as a bitmap: it stands on a whole pixel, and its lines are in one colour with no half tone beside them. The bitmap of the show covers its own pixels.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 1x

- **Spec:** `14-sharpness`
- **Input:** `Budget 2026.xlsx` and `Pitch deck.pptx`.
- **Flow:** 1) Read the pixels of empty cells. 2) Start the show and measure the slide.
- **Purpose:** Thin lines are thin, and a slide on the wall is sharp.
- **Expected output:** The grid is drawn by the app itself, not as a bitmap: it stands on a whole pixel, and its lines are in one colour with no half tone beside them. The bitmap of the show covers its own pixels.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at 2x

- **Spec:** `14-sharpness`
- **Input:** `Budget 2026.xlsx` and `Pitch deck.pptx`.
- **Flow:** 1) Read the pixels of empty cells. 2) Start the show and measure the slide.
- **Purpose:** Thin lines are thin, and a slide on the wall is sharp.
- **Expected output:** The grid is drawn by the app itself, not as a bitmap: it stands on a whole pixel, and its lines are in one colour with no half tone beside them. The bitmap of the show covers its own pixels.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-183] text on a page is crisp at 1.25x: most of its ink is dark pixels, not soft grey ones

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` at fit width.
- **Flow:** 1) Count the dark and the grey pixels of a part of the text.
- **Purpose:** What the reader sees is sharp, whatever the measures say.
- **Expected output:** At least 40 % are dark. Blurred text has about 29 %.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-183] text on a page is crisp at 1.5x: most of its ink is dark pixels, not soft grey ones

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` at fit width.
- **Flow:** 1) Count the dark and the grey pixels of a part of the text.
- **Purpose:** What the reader sees is sharp, whatever the measures say.
- **Expected output:** At least 40 % are dark. Blurred text has about 29 %.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-183] text on a page is crisp at 1x: most of its ink is dark pixels, not soft grey ones

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` at fit width.
- **Flow:** 1) Count the dark and the grey pixels of a part of the text.
- **Purpose:** What the reader sees is sharp, whatever the measures say.
- **Expected output:** At least 40 % are dark. Blurred text has about 29 %.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-183] text on a page is crisp at 2x: most of its ink is dark pixels, not soft grey ones

- **Spec:** `14-sharpness`
- **Input:** `Quarterly report.docx` at fit width.
- **Flow:** 1) Count the dark and the grey pixels of a part of the text.
- **Purpose:** What the reader sees is sharp, whatever the measures say.
- **Expected output:** At least 40 % are dark. Blurred text has about 29 %.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `15-search`

#### [F-DESK-184] Ctrl/⌘ K opens the palette with a short list of commands, narrows it as you type, runs one with Enter and closes with Escape

- **Spec:** `15-search`
- **Input:** The report, fitted to the width.
- **Flow:** 1) Ctrl+K. 2) Type "zoom in", Enter. 3) Ctrl+K twice, then once and Escape. 4) Ctrl+K and Down.
- **Purpose:** Every command is found by its name.
- **Expected output:** The field has the focus; the document is enlarged and the palette is gone; each way closes it and the document stays on page 1; Down moves the highlight.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-185] Ctrl/⌘ Shift+F finds text in every open document: pages, slide notes and sheet cells, with excerpts, places and badges, typos included

- **Spec:** `15-search`
- **Input:** The report, the budget and the deck.
- **Flow:** 1) Ctrl+Shift+F, "incididunt". 2) "customer", "dollars". 3) "incididnt". 4) The first word with kind:xlsx, then kind:nonsense. 5) Escape.
- **Purpose:** A text is found without knowing in which file it stands.
- **Expected output:** Pages of the report with the word marked in the excerpt; slide 1, notes; Notes, A2; the typo is found as a similar word; nothing in workbooks, and the unknown filter is named; three tabs as before.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-186] choosing a hit opens its document at the place with the find bar on the matched word: a note's slide, a sheet's cell, a Word page

- **Spec:** `15-search`
- **Input:** The report, the budget and the deck.
- **Flow:** 1) Search "dollars", Enter. 2) "customer", Enter. 3) "labore", click a hit on page 4 or later.
- **Purpose:** From the hit straight to its place.
- **Expected output:** The Notes sheet with A2 and "1 of 1 in Notes"; the deck on slide 1; the report on the page of the hit with the find bar on the word; three tabs.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-187] the find bar offers the document's own words when nothing was found, and clicking one runs the corrected search

- **Spec:** `15-search`
- **Input:** The report.
- **Flow:** 1) Ctrl+F, "incididnt". 2) Click the word that is offered.
- **Purpose:** A typing error is no dead end.
- **Expected output:** "No results" and "Did you mean" with incididunt; after the click its matches are counted and the offer is gone.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-188] the outline filter keeps the matching headings and their parents, forgives typos, and says when none match

- **Spec:** `15-search`
- **Input:** The style guide.
- **Flow:** 1) Outline, filter "summary". 2) "discusion", click the heading. 3) "zzzzzz". 4) Clear it.
- **Purpose:** A heading of a long document is found by its name.
- **Expected output:** Results and below it Summary; Discussion, and its page; a note; all headings again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-189] the home screen filters the remembered files by name, typos included, once more are remembered than listed

- **Spec:** `15-search`
- **Input:** Seven files, opened one after the other.
- **Flow:** 1) Go home. 2) Filter "quartrly". 3) "zzzz". 4) "manual", click it.
- **Purpose:** Older files are reached without the file picker.
- **Expected output:** Five are listed; the oldest one is found; a note; the manual opens.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-190] the palette is a panel near the top with a field and grouped rows, in the light and the dark theme

- **Spec:** `15-search`
- **Input:** The report, the budget and the deck in a window of 1280 by 800.
- **Flow:** In each theme: 1) Ctrl+K, measure the panel. 2) Type "customer". 3) Escape.
- **Purpose:** It looks the same whatever is behind it.
- **Expected output:** In the middle and in the upper part, with commands, documents and recent files, then hits; the panel is light or dark. The pictures are those of `cargo xtask visual`.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-191] at phone width the palette fits the window and its rows stay readable

- **Spec:** `15-search`
- **Input:** The report in a window of 480 by 800.
- **Flow:** 1) Ctrl+K. 2) Measure the panel and the rows. 3) Escape, and the window as before.
- **Purpose:** A narrow window has the palette as well.
- **Expected output:** Nothing of the panel is outside; rows are listed inside it.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `16-memory`

#### [F-DESK-192] a page scrolled to after the release is rendered again, and the engine decodes its picture again

- **Spec:** `16-memory`
- **Input:** `Photo long.docx`, which has more pages than are drawn at once.
- **Flow:** 1) Minimise the window until the memory is given back, and bring it back. 2) Go to the end.
- **Purpose:** What was given back comes again when it is needed.
- **Expected output:** The engine has pictures again, and the last page is drawn.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-192] hidden for a while, the app releases its caches and keeps the pages on screen; shown again, the page is intact and is not rendered again

- **Spec:** `16-memory`
- **Input:** `Photo report.docx`, in an app that gives memory back after 1 s instead of 30.
- **Flow:** 1) Read the numbers of the app and the pixels of the page. 2) Minimise the window and wait. 3) Bring it back.
- **Purpose:** An app in the background is no burden, and coming back costs nothing.
- **Expected output:** The engine holds no pictures any more, the app only those on screen, and no more bytes than before. Afterwards the same pixels, and nothing was drawn again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-194] an engine that dies at every start is tried three times and then given up on: the window says so and does not spin

- **Spec:** `16-memory`
- **Input:** An engine that ends at once.
- **Flow:** 1) Start the app and wait. 2) Wait 3.5 seconds more. 3) Click Restart.
- **Purpose:** No endless loop, and a way on.
- **Expected output:** "The viewer stopped. Restart ViewDocs to continue." and a button after 4 starts; none follows. The button ends the app, and a new run of it takes its place.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-194] when the engine process dies the window goes home and says the viewer restarted, and documents open again

- **Spec:** `16-memory`
- **Input:** `Quarterly report.docx`, open.
- **Flow:** 1) Kill the engine. 2) Look at every state of the window until the home screen shows. 3) Open the report.
- **Purpose:** The reader knows why the document is gone. A page without an engine must not look alive.
- **Expected output:** The home screen and the notice "The viewer restarted.", one new engine. The page never stands there once the new engine is ready.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `17-fractional-scale`

#### [F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 1.25x, at any window width

- **Spec:** `17-fractional-scale`
- **Input:** `Quarterly report.docx` at fit width, in windows of 39 widths from 1260 to 480 points.
- **Flow:** 1) At each width ask the viewport how far it goes sideways.
- **Purpose:** Pages are rounded up to whole pixels, and must not get a scroll bar by that.
- **Expected output:** Nowhere.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 1.5x, at any window width

- **Spec:** `17-fractional-scale`
- **Input:** `Quarterly report.docx` at fit width, in windows of 39 widths from 1260 to 480 points.
- **Flow:** 1) At each width ask the viewport how far it goes sideways.
- **Purpose:** Pages are rounded up to whole pixels, and must not get a scroll bar by that.
- **Expected output:** Nowhere.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 1x, at any window width

- **Spec:** `17-fractional-scale`
- **Input:** `Quarterly report.docx` at fit width, in windows of 39 widths from 1260 to 480 points.
- **Flow:** 1) At each width ask the viewport how far it goes sideways.
- **Purpose:** Pages are rounded up to whole pixels, and must not get a scroll bar by that.
- **Expected output:** Nowhere.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at 2x, at any window width

- **Spec:** `17-fractional-scale`
- **Input:** `Quarterly report.docx` at fit width, in windows of 39 widths from 1260 to 480 points.
- **Flow:** 1) At each width ask the viewport how far it goes sideways.
- **Purpose:** Pages are rounded up to whole pixels, and must not get a scroll bar by that.
- **Expected output:** Nowhere.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 1.25x (the fix does not hide real overflow)

- **Spec:** `17-fractional-scale`
- **Input:** The same report.
- **Flow:** 1) Ctrl+= three times.
- **Purpose:** What does not fit can still be reached.
- **Expected output:** More than 50 points sideways.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 1.5x (the fix does not hide real overflow)

- **Spec:** `17-fractional-scale`
- **Input:** The same report.
- **Flow:** 1) Ctrl+= three times.
- **Purpose:** What does not fit can still be reached.
- **Expected output:** More than 50 points sideways.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 1x (the fix does not hide real overflow)

- **Spec:** `17-fractional-scale`
- **Input:** The same report.
- **Flow:** 1) Ctrl+= three times.
- **Purpose:** What does not fit can still be reached.
- **Expected output:** More than 50 points sideways.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### [F-DESK-196] a page zoomed in beyond the width still scrolls sideways at 2x (the fix does not hide real overflow)

- **Spec:** `17-fractional-scale`
- **Input:** The same report.
- **Flow:** 1) Ctrl+= three times.
- **Purpose:** What does not fit can still be reached.
- **Expected output:** More than 50 points sideways.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `a11y_tree`

#### every control has a name in every state that v1.0 has a picture of

- **Spec:** `a11y_tree`
- **Input:** The states of `fixtures/visual/states.toml`, in the light theme.
- **Flow:** For each state: 1) Start the app. 2) Do the steps. 3) Look at every control.
- **Purpose:** A screen reader can say what a control is, on every screen.
- **Expected output:** None without a name.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `harness`

#### answers the file picker and opens the file with a click

- **Spec:** `harness`
- **Input:** `Notes.txt`.
- **Flow:** 1) Script a cancelled picker and click Open. 2) Script the file and click Open. 3) Wait for rest.
- **Purpose:** A real picker would wait for a person.
- **Expected output:** Nothing opens after the cancelled picker. Then the page shows, the engine has drawn it, and the state names the document without its folder.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### changes the size and the scale of the window

- **Spec:** `harness`
- **Input:** `Notes.txt`, open.
- **Flow:** 1) Resize to 900 by 700. 2) Set the scale to 1.5. 3) Set both back.
- **Purpose:** Layouts for small windows and sharp pages on every screen are tested with this.
- **Expected output:** The app has the size in points both times, the scale it was given, and the page in the middle.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### comes to rest and then draws nothing

- **Spec:** `harness`
- **Input:** The home screen.
- **Flow:** 1) Wait until the engine is ready and the app has settled. 2) Read the number of frames twice.
- **Purpose:** Tests wait for rest instead of waiting for time; looking must not wake the app.
- **Expected output:** The second number is the first one, and the app says that it is settled.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### drops two files

- **Spec:** `harness`
- **Input:** `Notes.txt` and `Quarterly report.docx`.
- **Flow:** 1) Hold both files over the window. 2) Take them away. 3) Drop both.
- **Purpose:** Opening by drag and drop is tested with this.
- **Expected output:** The app sees 2 files over the window, then none. It got both, by their whole paths, and only from the drop.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### finds the home screen by its test ids

- **Spec:** `harness`
- **Input:** No document.
- **Flow:** 1) Start the app. 2) Read the window and the elements of the home screen.
- **Purpose:** Every other test finds what it needs by the test ids of v1.0.
- **Expected output:** The content is 1280 by 828 points. There is one `empty-state` and one enabled `open-file-button` with a place in the window; an id that does not exist is found 0 times.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### kills the engine and sees it start again

- **Spec:** `harness`
- **Input:** The home screen.
- **Flow:** 1) Read the metrics. 2) Kill the engine process. 3) Wait until the engine is ready again.
- **Purpose:** What the app does after a crash is tested with this.
- **Expected output:** One more engine has started, and it uses memory.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### moves the mouse, turns the wheel and drags

- **Spec:** `harness`
- **Input:** The home screen.
- **Flow:** 1) Hover the Open button. 2) Turn the wheel by 120 over it. 3) Drag by 40, 30 points.
- **Purpose:** Scrolling, zooming with the wheel and selecting text are tested with these.
- **Expected output:** The app got the wheel movement, a press, the pointer on its way, and a release 40 and 30 points away from the press.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### presses a key, a key with modifiers, and types

- **Spec:** `harness`
- **Input:** The home screen.
- **Flow:** 1) Press Tab. 2) Press Ctrl/Cmd+Shift+F. 3) Press A. 4) Type `Hallo ß`.
- **Purpose:** Keys and text take the way of a real keyboard through the app.
- **Expected output:** An element has the focus after Tab. The app got the F key with the command and shift keys, the letter of the A key, and each letter of the text; `H` with Shift, and `ß` without a key.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### quits and starts again with the same data folder

- **Spec:** `harness`
- **Input:** `Notes.txt` was open before.
- **Flow:** 1) Quit. 2) Start with the same data folder. 3) Start with a new one.
- **Purpose:** What the app remembers is tested with this.
- **Expected output:** The program ends with exit code 0. The recent file is there in the same folder, and not in a new one.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### reads a pixel and takes a picture of the window

- **Spec:** `harness`
- **Input:** `Notes.txt`, open.
- **Flow:** 1) Wait for rest. 2) Read a pixel in the margin of the page. 3) Take a picture of the window.
- **Purpose:** Colours and whole pictures are compared with those of v1.0.
- **Expected output:** The margin is white. The picture is a PNG file of 1280 by 828 pixels times the scale.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### runs a command and lists all of them

- **Spec:** `harness`
- **Input:** `Notes.txt`, open.
- **Flow:** 1) List the commands. 2) Close the document with `documents.close`. 3) Run a command that is not there.
- **Purpose:** Menu items are driven this way.
- **Expected output:** The list has `documents.close`; the home screen shows again; the unknown command is refused.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### starts engines that die at once

- **Spec:** `harness`
- **Input:** The hook `VIEWDOCS_E2E_ENGINE_CRASH=boot`.
- **Flow:** 1) Start the app. 2) Wait until it gives up on the engine.
- **Purpose:** The screen for an engine that cannot start is tested with this.
- **Expected output:** The engine is started 4 times (3 restarts in a minute), then it is stopped.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### takes limits, the picker's answer and the theme of the system from its start

- **Spec:** `harness`
- **Input:** `Quarterly report.docx` (4,818 bytes), with a limit of 100 bytes and a dark system.
- **Flow:** 1) Read the settings. 2) Click Open without scripting an answer. 3) Read the state.
- **Purpose:** Limits are tested with small files, and a first start with both themes.
- **Expected output:** The saved theme is dark. The file is refused, and the home screen says so.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `keyboard_paths`

#### Tab comes to every control of every screen and round again

- **Spec:** `keyboard_paths`
- **Input:** A text with its search bar, the properties of a file, a workbook, slides with notes, and the home screen with recent files.
- **Flow:** On each screen: 1) Press Tab until the focus is where it began. 2) Compare the stops with the controls.
- **Purpose:** No control is out of reach, and no place keeps the keyboard.
- **Expected output:** It comes round; every control that is not off was a stop.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### from the home screen through Word, search, a workbook, a show and the dialogs without the mouse

- **Spec:** `keyboard_paths`
- **Input:** `Quarterly report.docx`, `Budget 2026.xlsx` and `Pitch deck.pptx`, which the picker answers with.
- **Flow:** 1) Tab to Open, Enter. 2) Page Down, Ctrl+F, a word, Enter, Escape. 3) Ctrl+O: the workbook; arrows, Ctrl+G and a cell. 4) Ctrl+O: the slides; F5, right arrow, Escape. 5) Tab to the file, Enter, Escape; ? and Escape. 6) Close every document from its properties.
- **Purpose:** Nobody is stuck without a mouse.
- **Expected output:** Page 2; two matches at least; the cells that the arrows and Go to name; the next step of the show; each dialog opens and gives the keyboard back; at last the home screen, where Tab still works.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `single_instance`

#### [P9-01] a second launch opens its file in the running app and ends

- **Spec:** `single_instance`
- **Input:** `Notes.txt` as the argument of a second launch with the same data folder.
- **Flow:** 1) Start the app. 2) Start the program again with the file, and once more with `Quarterly report.docx`, each time waiting for it to end. 3) Start it without a file.
- **Purpose:** Opening a file in the file manager while the app runs must not start a second app.
- **Expected output:** Each later launch ends without an error, so one app is left. The first window shows the file, then the other one in a second tab; the launch without a file changes nothing.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

### `walking_skeleton`

#### opens a file from the empty home screen

- **Spec:** `walking_skeleton`
- **Input:** `Notes.txt`, chosen in the scripted file picker; a new data folder.
- **Flow:** 1) Start the app. 2) Look for recent files. 3) Click Open file. 4) Wait for the page.
- **Purpose:** The way through every layer: window, command, platform, engine process, picture, window.
- **Expected output:** There are no recent files. The page of `Notes.txt` shows and the home screen is gone.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### remembers the file and opens it again from the list

- **Spec:** `walking_skeleton`
- **Input:** The data folder of the run before.
- **Flow:** 1) Read `settings.json`. 2) Quit and start again. 3) Click the file in the list of recent files.
- **Purpose:** What is kept between two runs, and that it holds nothing private.
- **Expected output:** The one entry has a name, a source id, a kind and a time; the path is nowhere but in the source id, and no text of the file is there. The list has one entry, and a click shows the page again.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

#### shows the page with the pixels of v1.0

- **Spec:** `walking_skeleton`
- **Input:** `Notes.txt`, open; the oracle picture `0@2.png` of v1.0.
- **Flow:** 1) Set 1.5 pixels per point and a zoom of 100 %, which is the scale of the oracle picture. 2) Wait for rest. 3) Take a picture of the window and cut the page out.
- **Purpose:** What the engine draws reaches the screen unchanged: not stretched, not shifted, in the right colours.
- **Expected output:** All of the page that is in the list has the pixels of the oracle, within the bar of the engine tests.
- **Latest result:** pass, 2026-12-25 (linux).
- **Latest result:** pass, 2026-12-25 (windows).

## The cases of v1.0

| # | Spec | Case | linux | windows |
|---|---|---|---|---|
| 1 | 01-shell | [F-DESK-01] the home screen has the drop zone, the three formats, an Open button and nothing else | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 2 | 01-shell | [F-DESK-02] dragging files over the window highlights the drop zone and leaving removes it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 3 | 01-shell | [F-DESK-03] dropping a file opens it, and a drop over an open document shows the veil first | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 4 | 01-shell | [F-DESK-04] every supported text and data format opens in the right viewer | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 5 | 01-shell | [F-DESK-05] a file is routed by its content, not its extension | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 6 | 01-shell | [F-DESK-06] the window title follows the open document | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 7 | 01-shell | [F-DESK-07] several documents can be open: switch from the properties dialog, and closing one selects the tab that slides into its place | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 8 | 01-shell | [F-DESK-08] opening a file that was already open again does not break the view | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 9 | 01-shell | [F-DESK-09] the home screen lists recent files newest first (five at most), reopens one, and clears the list | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 10 | 01-shell | [F-DESK-10] a recent file whose file was deleted reports that it cannot be found | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 11 | 01-shell | [F-DESK-11] a file the viewer cannot read shows one clear message per kind of problem | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 12 | 01-shell | [F-DESK-12] the engine process can crash and the app recovers | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 13 | 01-shell | [F-DESK-13] a file that changes on disk shows a banner; Reload shows the new content | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 14 | 01-shell | [F-DESK-14] full screen toggles from F11 and from the top-bar button | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 15 | 01-shell | [F-DESK-15] the application menu offers Open, and choosing it opens the scripted file | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 16 | 01-shell | [F-DESK-16] settings and recent files survive quitting and reopening the app | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 17 | 01-shell | [F-DESK-17] a document passed on the command line opens at startup | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 18 | 01-shell | [F-DESK-18] a file above the soft limit asks first: Cancel opens nothing, Open anyway opens it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 19 | 01-shell | [F-DESK-19] a file above the hard limit is refused with the limit in the message | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 20 | 02-word | [F-DESK-20] opens a Word document with real page pixels, the pager, the status bar and the thumbnails | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 21 | 02-word | [F-DESK-21] scrolling moves the page box and the current thumbnail, and the visible page is mounted | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 22 | 02-word | [F-DESK-22] only the pages near the viewport exist as elements, however long the document is | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 23 | 02-word | [F-DESK-23] thumbnails jump to their page and the page box, buttons and keys navigate | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 24 | 02-word | [F-DESK-24] Go to (Ctrl+G) opens a popover, jumps to a page, and shakes on a wrong number | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 25 | 02-word | [F-DESK-25] search marks every match, the current one in orange, steps with Enter and Shift+Enter and wraps | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 26 | 02-word | [F-DESK-26] search scrolls to the page of the current match and marks it there | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 27 | 02-word | [F-DESK-27] Match case narrows the results, no results is said in words, and closing clears the marks | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 28 | 02-word | [F-DESK-28] zoom: buttons, presets, fit modes, shortcuts and Ctrl+wheel; the limits hold | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 29 | 02-word | [F-DESK-29] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 30 | 02-word | [F-DESK-30] the outline shows three levels, collapses and expands, follows the page, and jumps to a heading | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 31 | 02-word | [F-DESK-31] pages in a document can differ in size: the landscape section has a wide page and a wide thumbnail | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 32 | 02-word | [F-DESK-32] links: web and mail ask first, scripts and files are blocked with a message, internal links navigate | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 33 | 02-word | [F-DESK-33] selecting text and copying it puts the document's text on the clipboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 34 | 02-word | [F-DESK-34] the review markup and field code switches change what the page shows | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 35 | 02-word | [F-DESK-35] paper colours: white by default, dark and sepia on request; pages stay white when the app theme is dark | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 36 | 02-word | [F-DESK-36] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 37 | 02-word | [F-DESK-37] the properties dialog shows the document's facts and closes with Escape or Done | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 38 | 02-word | [F-DESK-38] the sidebar toggles with F4 and the button, and the status bar can be hidden | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 39 | 02-word | [F-DESK-39] arrow keys scroll the focused page list natively | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 40 | 03-sheet | [F-DESK-45] opens a workbook: the grid is painted with a frozen header, headings, formats, cell bar, tabs and no pager | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 41 | 03-sheet | [F-DESK-46] selecting cells: click, shift+click and drag update the address, the formula and the quick stats | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 42 | 03-sheet | [F-DESK-47] arrow keys, Page keys, Home and End move the selection inside the used area; Shift extends | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 43 | 03-sheet | [F-DESK-48] Go to: from Ctrl+G and from the address box, with sheet names, and a wrong reference shakes | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 44 | 03-sheet | [F-DESK-49] sheet tabs switch sheets and reset the selection; hidden sheets are shown in italics | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 45 | 03-sheet | [F-DESK-50] the sheet list is hidden by default, opens with F4, marks hidden sheets and switches sheets | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 46 | 03-sheet | [F-DESK-51] zoom steps with Ctrl +/-, Ctrl+0 and the dropdown, and stays within 10% to 800% | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 47 | 03-sheet | [F-DESK-52] gridlines can be turned off from the More menu and come back | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 48 | 03-sheet | [F-DESK-53] search finds cells, steps through them with the selection following, names other sheets, and clears | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 49 | 03-sheet | [F-DESK-54] a link in a cell goes to its target sheet, and a web link asks before opening | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 50 | 03-sheet | [F-DESK-55] hovering a cell with a comment shows its note next to the pointer | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 51 | 03-sheet | [F-DESK-56] copying a selected range puts it on the clipboard as tab-separated text and says so | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 52 | 03-sheet | [F-DESK-57] the frozen header row stays while the body scrolls, and far rows load on demand | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 53 | 03-sheet | [F-DESK-58] recalculation is off by default, runs on request and updates stored results; hits in hidden rows are not offered | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 54 | 03-sheet | [F-DESK-59] charts, pictures, merged cells and conditional formats are drawn; a sheet can switch its own gridlines off | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 55 | 03-sheet | [F-DESK-60] a sheet of 200,000 rows opens quickly, jumps anywhere, and scrolls without long frames | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 56 | 03-sheet | [F-DESK-195] the formula bar keeps long text whole: it scrolls and selects from the keyboard, copies the selection, and opens to show every line | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 57 | 04-slides | [F-DESK-65] opens a presentation: slide thumbnails (hidden one marked), a slide fitted to the window, Present, collapsed notes | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 58 | 04-slides | [F-DESK-66] slides can be navigated with the pager, thumbnails and keys, including the hidden one | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 59 | 04-slides | [F-DESK-67] speaker notes: collapsed by default, toggled with N and the More menu, per slide, read-only | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 60 | 04-slides | [F-DESK-68] the slide grid (G) shows every slide, marks the current one, and picking a slide returns to it; Esc and More work too | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 61 | 04-slides | [F-DESK-69] search finds text on slides (including the hidden one), marks it, and moves to its slide | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 62 | 04-slides | [F-DESK-70] zoom and fit: the slide starts fitted to the page, zooming in lets it scroll, fit page restores it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 63 | 04-slides | [F-DESK-71] a hyperlink on a slide asks before opening, like any external link | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 64 | 04-slides | [F-DESK-72] Present starts a full-window show with the slide drawn by the engine and asks the window for full screen | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 65 | 04-slides | [F-DESK-73] in the show, click steps stay on the slide, hidden slides are skipped, and the show ends after the last slide | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 66 | 04-slides | [F-DESK-74] every advance and retreat key works in the show, a click on the stage advances, and Escape leaves | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 67 | 04-slides | [F-DESK-75] the show starts from the current slide, F5 starts it too, and the controls fade after a pause and return on movement | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 68 | 04-slides | [F-DESK-76] a slide with a stored advance time moves on by itself after its animations | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 69 | 04-slides | [F-DESK-77] the properties dialog counts slides and the sidebar toggles with F4 | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 70 | 05-dialogs | [F-DESK-80] the password dialog is a labelled modal that takes focus, validates input, reports wrong passwords in words and opens with the right one | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 71 | 05-dialogs | [F-DESK-81] cancelling the password dialog opens nothing and shows no error; five wrong passwords stop the attempts | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 72 | 05-dialogs | [F-DESK-82] the font notice lists what was replaced, appears once per open, and closes with OK, Enter or Escape | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 73 | 05-dialogs | [F-DESK-83] while a dialog is open the viewer behind it ignores the keyboard, and Escape closes the dialog | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 74 | 05-dialogs | [F-DESK-84] the shortcut list and the properties dialog open from the menu and the file chip and close with Escape or their button | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 75 | 05-dialogs | [F-DESK-85] a notification says what happened, sits above the status bar, disappears by itself, and a repeat folds into the same card | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 76 | 05-dialogs | [F-DESK-86] the changed-on-disk banner offers Reload, can be dismissed, and comes back when the file changes again | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 77 | 05-dialogs | [F-DESK-87] a file that fails to open next to an open document is a message, and the open document stays | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 78 | 05-dialogs | [F-DESK-88] a large file shows progress while it opens: the loading bar and the page-shaped skeleton | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 79 | 05-dialogs | [F-DESK-177] a notification card has its parts (tone badge, message, close, countdown), pauses under the pointer, closes on request, and Try again folds into the same card | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 80 | 05-dialogs | [F-DESK-176] the large-file and link questions follow the design: tone badge, one sentence, the subject in a box, a hint, the safe button focused | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 81 | 06-layout | [F-DESK-95] Word at every width: full layout from 1200 px, drawer sidebar and merged fit menu from 768 px, phone layout below | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 82 | 06-layout | [F-DESK-96] Excel at every width: the same layouts, with the cell bar, tabs and quick stats kept | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 83 | 06-layout | [F-DESK-97] PowerPoint at every width: Present stays on tablet and desktop, goes on the phone; notes and thumbnails adapt | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 84 | 06-layout | [F-DESK-98] the home screen fits every width: the drop zone is at most 520 px and 90% wide, nothing overflows | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 85 | 06-layout | [F-DESK-99] the window cannot be made smaller than 480 x 360 | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 86 | 06-layout | [F-DESK-100] resizing keeps the reader's place and recomputes the fit | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 87 | 06-layout | [F-DESK-101] both themes set every colour token of the design system as a CSS variable, and the spacing, radius and size tokens too | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 88 | 06-layout | [F-DESK-102] the chrome is dark in the dark theme while pages stay white, and the topbar, canvas and sidebar use their own surfaces | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 89 | 06-layout | [F-DESK-103] a new install takes the system's theme once and saves it; after that only an explicit Light or Dark counts | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 90 | 06-layout | [F-DESK-104] bars, controls and panels have the sizes of the design system | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 91 | 06-layout | [F-DESK-105] type follows the design system: Inter or the system font, 14/13/12 px sizes, weights and the mono face for cells | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 92 | 06-layout | [F-DESK-106] keyboard focus shows a 2 px accent outline on every control | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 93 | 06-layout | [F-DESK-107] with reduced motion requested, transitions and the shake animation are off | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 94 | 07-keyboard | [F-DESK-110] every shortcut of the design system works in a Word document | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 95 | 07-keyboard | [F-DESK-111] shortcuts in Excel and PowerPoint: Find, Go to, zoom, sidebar; Present, notes, grid and arrows | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 96 | 07-keyboard | [F-DESK-112] typing in a field never triggers a viewer shortcut | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 97 | 07-keyboard | [F-DESK-113] hovering an icon button shows its name and shortcut after about half a second | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 98 | 07-keyboard | [F-DESK-114] every control on every screen has an accessible name | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 99 | 07-keyboard | [F-DESK-115] roles and states: tabs, menus, toggles, search, progress and status are exposed | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 100 | 07-keyboard | [F-DESK-116] the top bar is reachable with Tab in a sensible order, and Enter or Space activates the focused control | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 101 | 07-keyboard | [F-DESK-117] popovers close on Escape, on an outside click and after a choice, and only one is open at a time | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 102 | 08-visual | [F-DESK-140] home screen, empty and with recent files, light and dark | not ported (P8-02) | not ported (P8-02) |
| 103 | 08-visual | [F-DESK-141] the drop veil over an open document | not ported (P8-02) | not ported (P8-02) |
| 104 | 08-visual | [F-DESK-142] the error screen for a file that cannot be read | not ported (P8-02) | not ported (P8-02) |
| 105 | 08-visual | [F-DESK-143] Word: continuous view with thumbnails, the outline, search highlights | not ported (P8-02) | not ported (P8-02) |
| 106 | 08-visual | [F-DESK-144] Word: single page, two pages, dark and sepia paper, the status bar | not ported (P8-02) | not ported (P8-02) |
| 107 | 08-visual | [F-DESK-145] Word: the zoom menu, the More menu, the Go to popover | not ported (P8-02) | not ported (P8-02) |
| 108 | 08-visual | [F-DESK-146] Excel: a workbook, a selection, a chart workbook, search, the More menu | not ported (P8-02) | not ported (P8-02) |
| 109 | 08-visual | [F-DESK-147] PowerPoint: the slide, notes, the slide grid, the slide show | not ported (P8-02) | not ported (P8-02) |
| 110 | 08-visual | [F-DESK-148] dialogs: password (also wrong), link, font notice, properties, shortcuts | not ported (P8-02) | not ported (P8-02) |
| 111 | 08-visual | [F-DESK-149] the large-file question | not ported (P8-02) | not ported (P8-02) |
| 112 | 08-visual | [F-DESK-150] tablet: Word with the sidebar drawer, a workbook, a deck | not ported (P8-02) | not ported (P8-02) |
| 113 | 08-visual | [F-DESK-151] phone: home, Word, a workbook, a deck, the More menu | not ported (P8-02) | not ported (P8-02) |
| 114 | 09-performance | [F-DESK-160] a long Word document (1,500 paragraphs) shows its first page within 2 seconds and says how many pages it has | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 115 | 09-performance | [F-DESK-161] jumping to the end and back shows the target page within 2 seconds | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 116 | 09-performance | [F-DESK-162] scrolling through the whole document never blocks a frame for long, and memory stays bounded | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 117 | 09-performance | [F-DESK-163] search over the whole long document answers within 3 seconds | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 118 | 09-performance | [F-DESK-164] a normal Word document shows its first page within 1.5 seconds of the request, and before any thumbnail | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 119 | 10-pdf | [F-PDF-01] [F-PDF-07] opens a PDF with real page pixels, the pager, the status bar and the thumbnails | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 120 | 10-pdf | [F-PDF-06] pages can differ in size: the landscape page is wide and so is its thumbnail | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 121 | 10-pdf | [F-PDF-19] thumbnails jump to their page; the pager, Go to and the keys navigate | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 122 | 10-pdf | [F-PDF-17] search marks every match, steps with Enter and Shift+Enter, wraps, and finds a word on a later page | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 123 | 10-pdf | [F-PDF-17] Match case narrows the results and no results is said in words | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 124 | 10-pdf | [F-PDF-17] selecting text and copying it puts the page's text on the clipboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 125 | 10-pdf | [F-PDF-18] the bookmark outline shows two levels, collapses, follows the page, and jumps through explicit and named destinations | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 126 | 10-pdf | [F-PDF-18] links: web and mail ask first, scripts and files are blocked, a named destination navigates, a script action is no link | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 127 | 10-pdf | [F-PDF-19] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 128 | 10-pdf | [F-PDF-19] paper colours: white by default, dark and sepia on request | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 129 | 10-pdf | [F-PDF-19] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 130 | 10-pdf | [F-PDF-21] the More menu of a PDF has layout and paper but no review markup or field codes; properties lists the facts | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 131 | 10-pdf | [F-PDF-05] a protected PDF asks for the password, reports a wrong one in words, and opens with the right one without keeping it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 132 | 10-pdf | [F-PDF-03] a PDF with a wrong cross-reference table is repaired: it opens, with a notice | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 133 | 10-pdf | [F-PDF-20] a damaged PDF shows one clear message and a good file clears it; a PDF under a .docx name opens by its content | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 134 | 10-pdf | [F-PDF-21] the home screen lists PDF among the formats, and a recent PDF reopens from it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 135 | 11-vector | [F-VEC-01] [F-VEC-03] [F-VEC-04] [F-VEC-05] [F-VEC-07] opens a VectorCraft document with one page per artboard, real pixels, the pager and the thumbnails | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 136 | 11-vector | [F-VEC-08] [F-VEC-09] [F-VEC-10] [F-VEC-16] clip groups, blend modes, outer glow and text are drawn on the first artboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 137 | 11-vector | [F-VEC-03] artboards can differ in size: the second is wide and so is its thumbnail | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 138 | 11-vector | [F-VEC-11] [F-VEC-12] [F-VEC-13] [F-VEC-14] live blend, radial repeat, envelope warp and an embedded image are drawn on the second artboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 139 | 11-vector | [F-VEC-19] thumbnails jump to their artboard; the pager, Go to and the keys navigate | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 140 | 11-vector | [F-VEC-17] search marks every match across artboards, steps, wraps, and finds a word on a later artboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 141 | 11-vector | [F-VEC-17] selecting text and copying it puts the artboard's text on the clipboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 142 | 11-vector | [F-VEC-18] the outline lists the artboards by name, follows the page and jumps to one | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 143 | 11-vector | [F-VEC-19] paper colours: dark and sepia on request, white again after | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 144 | 11-vector | [F-VEC-21] the More menu of a VectorCraft document has layout and paper but no review markup or field codes; properties lists the facts | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 145 | 11-vector | [F-VEC-01] a compressed document and one under the old .drawcraft name open | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 146 | 11-vector | [F-VEC-20] damaged and too-new documents show one clear message, and a VectorCraft file under a .docx name opens by its content | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 147 | 11-vector | [F-VEC-21] the home screen lists VectorCraft among the formats, and a recent document reopens from it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 148 | 12-design | [F-FIG-01] [F-FIG-03] opens a FigCraft document with one page per screen, the pager, the status bar and the thumbnails | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 149 | 12-design | [F-FIG-04] [F-FIG-05] [F-FIG-06] [F-FIG-07] [F-FIG-09] [F-FIG-10] [F-FIG-11] gradient, rounded card with its shadow, donut, inside stroke, boolean, background blur and text are drawn on Home | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 150 | 12-design | [F-FIG-03] screens can differ in size: the first is wide and so is its thumbnail | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 151 | 12-design | [F-FIG-12] instances draw their stored children and the second screen shows its own colours | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 152 | 12-design | [F-FIG-15] thumbnails jump to their screen; the pager, Go to and the keys navigate | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 153 | 12-design | [F-FIG-13] search marks every match across screens, steps, wraps, and finds a word on a later screen | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 154 | 12-design | [F-FIG-13] selecting text and copying it puts the screen's text on the clipboard | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 155 | 12-design | [F-FIG-14] the outline lists the document pages with their screens, follows the page and jumps to one | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 156 | 12-design | [F-FIG-15] paper colours: dark and sepia on request, white again after | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 157 | 12-design | [F-FIG-17] the More menu of a FigCraft document has layout and paper but no review markup or field codes; properties lists the facts | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 158 | 12-design | [F-FIG-01] a bare document.json opens like the archive | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 159 | 12-design | [F-FIG-16] damaged and too-new documents show one clear message, and a FigCraft file under a .docx name opens by its content | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 160 | 12-design | [F-FIG-17] the home screen lists Figma among the formats, and a recent document reopens from it | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 161 | 12-design | [F-FIG-18] [F-FIG-19] [F-FIG-20] [F-FIG-21] opens a Figma .fig: screens, stored outlines, a component override and property, stored text and search | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 162 | 13-tabs | [F-DESK-170] each open file is a tab in a 48 px strip above the top bar: format icon, name, the active one marked, the full name as tooltip | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 163 | 13-tabs | [F-DESK-171] a click, the arrow keys in the strip and Ctrl/⌘ Tab switch documents; stepping wraps around both ends | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 164 | 13-tabs | [F-DESK-172] the + after the last tab and Ctrl/⌘ T show the file picker, and each chosen file becomes a new tab | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 165 | 13-tabs | [F-DESK-173] closing: the tab that slides into its place takes over, the last tab falls back to its left neighbour; ×, middle click and Ctrl/⌘ W close; the last close shows the home screen | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 166 | 13-tabs | [F-DESK-174] a spinner tab while a file is still opening, and a dot on a tab whose file changed on disk (with a tooltip that says so) | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 167 | 13-tabs | [F-DESK-175] at phone width the strip scrolls inside itself: the page never scrolls sideways, the + stays reachable and its tooltip stays inside the window | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 168 | 14-sharpness | [F-DESK-180] pages are shown pixel for pixel at [1, 2]x, at every zoom and for every kind of document | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 169 | 14-sharpness | [F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at [1, 2]x | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 170 | 14-sharpness | [F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at [1, 2]x | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 171 | 14-sharpness | [F-DESK-183] text on a page is crisp at [1, 2]x: most of its ink is dark pixels, not soft grey ones | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 172 | 15-search | [F-DESK-184] Ctrl/⌘ K opens the palette with a short list of commands, narrows it as you type, runs one with Enter and closes with Escape | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 173 | 15-search | [F-DESK-185] Ctrl/⌘ Shift+F finds text in every open document: pages, slide notes and sheet cells, with excerpts, places and badges, typos included | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 174 | 15-search | [F-DESK-186] choosing a hit opens its document at the place with the find bar on the matched word: a note's slide, a sheet's cell, a Word page | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 175 | 15-search | [F-DESK-187] the find bar offers the document's own words when nothing was found, and clicking one runs the corrected search | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 176 | 15-search | [F-DESK-188] the outline filter keeps the matching headings and their parents, forgives typos, and says when none match | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 177 | 15-search | [F-DESK-189] the home screen filters the remembered files by name, typos included, once more are remembered than listed | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 178 | 15-search | [F-DESK-190] the palette is a panel near the top with a field and grouped rows, in the light and the dark theme | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 179 | 15-search | [F-DESK-191] at phone width the palette fits the window and its rows stay readable | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 180 | 16-memory | [F-DESK-192] hidden for a while, the app releases its caches and keeps the pages on screen; shown again, the page is intact and is not rendered again | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 181 | 16-memory | [F-DESK-192] a page scrolled to after the release is rendered again, and the engine decodes its picture again | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 182 | 16-memory | [F-DESK-194] when the engine process dies the window reloads and says the viewer restarted, and documents open again | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 183 | 16-memory | [F-DESK-194] an engine that dies at every start is tried three times and then given up on: the window says so and does not spin | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 184 | 17-fractional-scale | [F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at [1.25, 1.5]x, at any window width | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
| 185 | 17-fractional-scale | [F-DESK-196] a page zoomed in beyond the width still scrolls sideways at [1.25, 1.5]x (the fix does not hide real overflow) | pass, 2026-12-25 (linux) | pass, 2026-12-25 (windows) |
