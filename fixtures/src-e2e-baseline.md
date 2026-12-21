# v1.0 E2E baseline

`pnpm e2e` twice in the v1.0 worktree (`7ee47e8`) on `mac-primary`, 2026-12-22: `221/221 passed` both times.
Only the 1080×1920 display was connected, so the 1280-wide window of the suite was clamped to 1080.
Regenerate: `python3 fixtures/baseline.py`.

| Case | Spec | Title | Run 1 | Run 2 |
|---|---|---|---|---|
| [F-DESK-01] | 01-shell.spec | the home screen has the drop zone, the three formats, an Open button and nothing else | ok | ok |
| [F-DESK-02] | 01-shell.spec | dragging files over the window highlights the drop zone and leaving removes it | ok | ok |
| [F-DESK-03] | 01-shell.spec | dropping a file opens it, and a drop over an open document shows the veil first | ok | ok |
| [F-DESK-04] | 01-shell.spec | every supported text and data format opens in the right viewer | ok | ok |
| [F-DESK-05] | 01-shell.spec | a file is routed by its content, not its extension | ok | ok |
| [F-DESK-06] | 01-shell.spec | the window title follows the open document | ok | ok |
| [F-DESK-07] | 01-shell.spec | several documents can be open: switch from the properties dialog, and closing one selects the tab that slides into its place | ok | ok |
| [F-DESK-08] | 01-shell.spec | opening a file that was already open again does not break the view | ok | ok |
| [F-DESK-09] | 01-shell.spec | the home screen lists recent files newest first (five at most), reopens one, and clears the list | ok | ok |
| [F-DESK-10] | 01-shell.spec | a recent file whose file was deleted reports that it cannot be found | ok | ok |
| [F-DESK-11] | 01-shell.spec | a file the viewer cannot read shows one clear message per kind of problem | ok | ok |
| [F-DESK-12] | 01-shell.spec | the engine process can crash and the app recovers | ok | ok |
| [F-DESK-13] | 01-shell.spec | a file that changes on disk shows a banner; Reload shows the new content | ok | ok |
| [F-DESK-14] | 01-shell.spec | full screen toggles from F11 and from the top-bar button | ok | ok |
| [F-DESK-15] | 01-shell.spec | the application menu offers Open, and choosing it opens the scripted file | ok | ok |
| [F-DESK-16] | 01-shell.spec | settings and recent files survive quitting and reopening the app | ok | ok |
| [F-DESK-17] | 01-shell.spec | a document passed on the command line opens at startup | ok | ok |
| [F-DESK-18] | 01-shell.spec | a file above the soft limit asks first: Cancel opens nothing, Open anyway opens it | ok | ok |
| [F-DESK-19] | 01-shell.spec | a file above the hard limit is refused with the limit in the message | ok | ok |
| [F-DESK-20] | 02-word.spec | opens a Word document with real page pixels, the pager, the status bar and the thumbnails | ok | ok |
| [F-DESK-21] | 02-word.spec | scrolling moves the page box and the current thumbnail, and the visible page is mounted | ok | ok |
| [F-DESK-22] | 02-word.spec | only the pages near the viewport exist as elements, however long the document is | ok | ok |
| [F-DESK-23] | 02-word.spec | thumbnails jump to their page and the page box, buttons and keys navigate | ok | ok |
| [F-DESK-24] | 02-word.spec | Go to (Ctrl+G) opens a popover, jumps to a page, and shakes on a wrong number | ok | ok |
| [F-DESK-25] | 02-word.spec | search marks every match, the current one in orange, steps with Enter and Shift+Enter and wraps | ok | ok |
| [F-DESK-26] | 02-word.spec | search scrolls to the page of the current match and marks it there | ok | ok |
| [F-DESK-27] | 02-word.spec | Match case narrows the results, no results is said in words, and closing clears the marks | ok | ok |
| [F-DESK-28] | 02-word.spec | zoom: buttons, presets, fit modes, shortcuts and Ctrl+wheel; the limits hold | ok | ok |
| [F-DESK-29] | 02-word.spec | at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap | ok | ok |
| [F-DESK-30] | 02-word.spec | the outline shows three levels, collapses and expands, follows the page, and jumps to a heading | ok | ok |
| [F-DESK-31] | 02-word.spec | pages in a document can differ in size: the landscape section has a wide page and a wide thumbnail | ok | ok |
| [F-DESK-32] | 02-word.spec | links: web and mail ask first, scripts and files are blocked with a message, internal links navigate | ok | ok |
| [F-DESK-33] | 02-word.spec | selecting text and copying it puts the document's text on the clipboard | ok | ok |
| [F-DESK-34] | 02-word.spec | the review markup and field code switches change what the page shows | ok | ok |
| [F-DESK-35] | 02-word.spec | paper colours: white by default, dark and sepia on request; pages stay white when the app theme is dark | ok | ok |
| [F-DESK-36] | 02-word.spec | page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls | ok | ok |
| [F-DESK-37] | 02-word.spec | the properties dialog shows the document's facts and closes with Escape or Done | ok | ok |
| [F-DESK-38] | 02-word.spec | the sidebar toggles with F4 and the button, and the status bar can be hidden | ok | ok |
| [F-DESK-39] | 02-word.spec | arrow keys scroll the focused page list natively | ok | ok |
| [F-DESK-45] | 03-sheet.spec | opens a workbook: the grid is painted with a frozen header, headings, formats, cell bar, tabs and no pager | ok | ok |
| [F-DESK-46] | 03-sheet.spec | selecting cells: click, shift+click and drag update the address, the formula and the quick stats | ok | ok |
| [F-DESK-47] | 03-sheet.spec | arrow keys, Page keys, Home and End move the selection inside the used area; Shift extends | ok | ok |
| [F-DESK-48] | 03-sheet.spec | Go to: from Ctrl+G and from the address box, with sheet names, and a wrong reference shakes | ok | ok |
| [F-DESK-49] | 03-sheet.spec | sheet tabs switch sheets and reset the selection; hidden sheets are shown in italics | ok | ok |
| [F-DESK-50] | 03-sheet.spec | the sheet list is hidden by default, opens with F4, marks hidden sheets and switches sheets | ok | ok |
| [F-DESK-51] | 03-sheet.spec | zoom steps with Ctrl +/-, Ctrl+0 and the dropdown, and stays within 10% to 800% | ok | ok |
| [F-DESK-52] | 03-sheet.spec | gridlines can be turned off from the More menu and come back | ok | ok |
| [F-DESK-53] | 03-sheet.spec | search finds cells, steps through them with the selection following, names other sheets, and clears | ok | ok |
| [F-DESK-54] | 03-sheet.spec | a link in a cell goes to its target sheet, and a web link asks before opening | ok | ok |
| [F-DESK-55] | 03-sheet.spec | hovering a cell with a comment shows its note next to the pointer | ok | ok |
| [F-DESK-56] | 03-sheet.spec | copying a selected range puts it on the clipboard as tab-separated text and says so | ok | ok |
| [F-DESK-57] | 03-sheet.spec | the frozen header row stays while the body scrolls, and far rows load on demand | ok | ok |
| [F-DESK-58] | 03-sheet.spec | recalculation is off by default, runs on request and updates stored results; hits in hidden rows are not offered | ok | ok |
| [F-DESK-59] | 03-sheet.spec | charts, pictures, merged cells and conditional formats are drawn; a sheet can switch its own gridlines off | ok | ok |
| [F-DESK-60] | 03-sheet.spec | a sheet of 200,000 rows opens quickly, jumps anywhere, and scrolls without long frames | ok | ok |
| [F-DESK-195] | 03-sheet.spec | the formula bar keeps long text whole: it scrolls and selects from the keyboard, copies the selection, and opens to show every line | ok | ok |
| [F-DESK-65] | 04-slides.spec | opens a presentation: slide thumbnails (hidden one marked), a slide fitted to the window, Present, collapsed notes | ok | ok |
| [F-DESK-66] | 04-slides.spec | slides can be navigated with the pager, thumbnails and keys, including the hidden one | ok | ok |
| [F-DESK-67] | 04-slides.spec | speaker notes: collapsed by default, toggled with N and the More menu, per slide, read-only | ok | ok |
| [F-DESK-68] | 04-slides.spec | the slide grid (G) shows every slide, marks the current one, and picking a slide returns to it; Esc and More work too | ok | ok |
| [F-DESK-69] | 04-slides.spec | search finds text on slides (including the hidden one), marks it, and moves to its slide | ok | ok |
| [F-DESK-70] | 04-slides.spec | zoom and fit: the slide starts fitted to the page, zooming in lets it scroll, fit page restores it | ok | ok |
| [F-DESK-71] | 04-slides.spec | a hyperlink on a slide asks before opening, like any external link | ok | ok |
| [F-DESK-72] | 04-slides.spec | Present starts a full-window show with the slide drawn by the engine and asks the window for full screen | ok | ok |
| [F-DESK-73] | 04-slides.spec | in the show, click steps stay on the slide, hidden slides are skipped, and the show ends after the last slide | ok | ok |
| [F-DESK-74] | 04-slides.spec | every advance and retreat key works in the show, a click on the stage advances, and Escape leaves | ok | ok |
| [F-DESK-75] | 04-slides.spec | the show starts from the current slide, F5 starts it too, and the controls fade after a pause and return on movement | ok | ok |
| [F-DESK-76] | 04-slides.spec | a slide with a stored advance time moves on by itself after its animations | ok | ok |
| [F-DESK-77] | 04-slides.spec | the properties dialog counts slides and the sidebar toggles with F4 | ok | ok |
| [F-DESK-80] | 05-dialogs.spec | the password dialog is a labelled modal that takes focus, validates input, reports wrong passwords in words and opens with the right one | ok | ok |
| [F-DESK-81] | 05-dialogs.spec | cancelling the password dialog opens nothing and shows no error; five wrong passwords stop the attempts | ok | ok |
| [F-DESK-82] | 05-dialogs.spec | the font notice lists what was replaced, appears once per open, and closes with OK, Enter or Escape | ok | ok |
| [F-DESK-83] | 05-dialogs.spec | while a dialog is open the viewer behind it ignores the keyboard, and Escape closes the dialog | ok | ok |
| [F-DESK-84] | 05-dialogs.spec | the shortcut list and the properties dialog open from the menu and the file chip and close with Escape or their button | ok | ok |
| [F-DESK-85] | 05-dialogs.spec | a notification says what happened, sits above the status bar, disappears by itself, and a repeat folds into the same card | ok | ok |
| [F-DESK-86] | 05-dialogs.spec | the changed-on-disk banner offers Reload, can be dismissed, and comes back when the file changes again | ok | ok |
| [F-DESK-87] | 05-dialogs.spec | a file that fails to open next to an open document is a message, and the open document stays | ok | ok |
| [F-DESK-88] | 05-dialogs.spec | a large file shows progress while it opens: the loading bar and the page-shaped skeleton | ok | ok |
| [F-DESK-177] | 05-dialogs.spec | a notification card has its parts (tone badge, message, close, countdown), pauses under the pointer, closes on request, and Try again folds into the same card | ok | ok |
| [F-DESK-176] | 05-dialogs.spec | the large-file and link questions follow the design: tone badge, one sentence, the subject in a box, a hint, the safe button focused | ok | ok |
| [F-DESK-95] | 06-layout.spec | Word at every width: full layout from 1200 px, drawer sidebar and merged fit menu from 768 px, phone layout below | ok | ok |
| [F-DESK-96] | 06-layout.spec | Excel at every width: the same layouts, with the cell bar, tabs and quick stats kept | ok | ok |
| [F-DESK-97] | 06-layout.spec | PowerPoint at every width: Present stays on tablet and desktop, goes on the phone; notes and thumbnails adapt | ok | ok |
| [F-DESK-98] | 06-layout.spec | the home screen fits every width: the drop zone is at most 520 px and 90% wide, nothing overflows | ok | ok |
| [F-DESK-99] | 06-layout.spec | the window cannot be made smaller than 480 x 360 | ok | ok |
| [F-DESK-100] | 06-layout.spec | resizing keeps the reader's place and recomputes the fit | ok | ok |
| [F-DESK-101] | 06-layout.spec | both themes set every colour token of the design system as a CSS variable, and the spacing, radius and size tokens too | ok | ok |
| [F-DESK-102] | 06-layout.spec | the chrome is dark in the dark theme while pages stay white, and the topbar, canvas and sidebar use their own surfaces | ok | ok |
| [F-DESK-103] | 06-layout.spec | a new install takes the system's theme once and saves it; after that only an explicit Light or Dark counts | ok | ok |
| [F-DESK-104] | 06-layout.spec | bars, controls and panels have the sizes of the design system | ok | ok |
| [F-DESK-105] | 06-layout.spec | type follows the design system: Inter or the system font, 14/13/12 px sizes, weights and the mono face for cells | ok | ok |
| [F-DESK-106] | 06-layout.spec | keyboard focus shows a 2 px accent outline on every control | ok | ok |
| [F-DESK-107] | 06-layout.spec | with reduced motion requested, transitions and the shake animation are off | ok | ok |
| [F-DESK-110] | 07-keyboard.spec | every shortcut of the design system works in a Word document | ok | ok |
| [F-DESK-111] | 07-keyboard.spec | shortcuts in Excel and PowerPoint: Find, Go to, zoom, sidebar; Present, notes, grid and arrows | ok | ok |
| [F-DESK-112] | 07-keyboard.spec | typing in a field never triggers a viewer shortcut | ok | ok |
| [F-DESK-113] | 07-keyboard.spec | hovering an icon button shows its name and shortcut after about half a second | ok | ok |
| [F-DESK-114] | 07-keyboard.spec | every control on every screen has an accessible name | ok | ok |
| [F-DESK-115] | 07-keyboard.spec | roles and states: tabs, menus, toggles, search, progress and status are exposed | ok | ok |
| [F-DESK-116] | 07-keyboard.spec | the top bar is reachable with Tab in a sensible order, and Enter or Space activates the focused control | ok | ok |
| [F-DESK-117] | 07-keyboard.spec | popovers close on Escape, on an outside click and after a choice, and only one is open at a time | ok | ok |
| [F-DESK-140] | 08-visual.spec | home screen, empty and with recent files, light and dark | ok | ok |
| [F-DESK-141] | 08-visual.spec | the drop veil over an open document | ok | ok |
| [F-DESK-142] | 08-visual.spec | the error screen for a file that cannot be read | ok | ok |
| [F-DESK-143] | 08-visual.spec | Word: continuous view with thumbnails, the outline, search highlights | ok | ok |
| [F-DESK-144] | 08-visual.spec | Word: single page, two pages, dark and sepia paper, the status bar | ok | ok |
| [F-DESK-145] | 08-visual.spec | Word: the zoom menu, the More menu, the Go to popover | ok | ok |
| [F-DESK-146] | 08-visual.spec | Excel: a workbook, a selection, a chart workbook, search, the More menu | ok | ok |
| [F-DESK-147] | 08-visual.spec | PowerPoint: the slide, notes, the slide grid, the slide show | ok | ok |
| [F-DESK-148] | 08-visual.spec | dialogs: password (also wrong), link, font notice, properties, shortcuts | ok | ok |
| [F-DESK-149] | 08-visual.spec | the large-file question | ok | ok |
| [F-DESK-150] | 08-visual.spec | tablet: Word with the sidebar drawer, a workbook, a deck | ok | ok |
| [F-DESK-151] | 08-visual.spec | phone: home, Word, a workbook, a deck, the More menu | ok | ok |
| [F-DESK-160] | 09-performance.spec | a long Word document (1,500 paragraphs) shows its first page within 2 seconds and says how many pages it has | ok | ok |
| [F-DESK-161] | 09-performance.spec | jumping to the end and back shows the target page within 2 seconds | ok | ok |
| [F-DESK-162] | 09-performance.spec | scrolling through the whole document never blocks a frame for long, and memory stays bounded | ok | ok |
| [F-DESK-163] | 09-performance.spec | search over the whole long document answers within 3 seconds | ok | ok |
| [F-DESK-164] | 09-performance.spec | a normal Word document shows its first page within 1.5 seconds of the request, and before any thumbnail | ok | ok |
| [F-PDF-01] | 10-pdf.spec | [F-PDF-07] opens a PDF with real page pixels, the pager, the status bar and the thumbnails | ok | ok |
| [F-PDF-06] | 10-pdf.spec | pages can differ in size: the landscape page is wide and so is its thumbnail | ok | ok |
| [F-PDF-19] | 10-pdf.spec | thumbnails jump to their page; the pager, Go to and the keys navigate | ok | ok |
| [F-PDF-17] | 10-pdf.spec | search marks every match, steps with Enter and Shift+Enter, wraps, and finds a word on a later page | ok | ok |
| [F-PDF-17] | 10-pdf.spec | Match case narrows the results and no results is said in words | ok | ok |
| [F-PDF-17] | 10-pdf.spec | selecting text and copying it puts the page's text on the clipboard | ok | ok |
| [F-PDF-18] | 10-pdf.spec | the bookmark outline shows two levels, collapses, follows the page, and jumps through explicit and named destinations | ok | ok |
| [F-PDF-18] | 10-pdf.spec | links: web and mail ask first, scripts and files are blocked, a named destination navigates, a script action is no link | ok | ok |
| [F-PDF-19] | 10-pdf.spec | at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap | ok | ok |
| [F-PDF-19] | 10-pdf.spec | paper colours: white by default, dark and sepia on request | ok | ok |
| [F-PDF-19] | 10-pdf.spec | page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls | ok | ok |
| [F-PDF-21] | 10-pdf.spec | the More menu of a PDF has layout and paper but no review markup or field codes; properties lists the facts | ok | ok |
| [F-PDF-05] | 10-pdf.spec | a protected PDF asks for the password, reports a wrong one in words, and opens with the right one without keeping it | ok | ok |
| [F-PDF-03] | 10-pdf.spec | a PDF with a wrong cross-reference table is repaired: it opens, with a notice | ok | ok |
| [F-PDF-20] | 10-pdf.spec | a damaged PDF shows one clear message and a good file clears it; a PDF under a .docx name opens by its content | ok | ok |
| [F-PDF-21] | 10-pdf.spec | the home screen lists PDF among the formats, and a recent PDF reopens from it | ok | ok |
| [F-VEC-01] | 11-vector.spec | [F-VEC-03] [F-VEC-04] [F-VEC-05] [F-VEC-07] opens a VectorCraft document with one page per artboard, real pixels, the pager and the thumbnails | ok | ok |
| [F-VEC-08] | 11-vector.spec | [F-VEC-09] [F-VEC-10] [F-VEC-16] clip groups, blend modes, outer glow and text are drawn on the first artboard | ok | ok |
| [F-VEC-03] | 11-vector.spec | artboards can differ in size: the second is wide and so is its thumbnail | ok | ok |
| [F-VEC-11] | 11-vector.spec | [F-VEC-12] [F-VEC-13] [F-VEC-14] live blend, radial repeat, envelope warp and an embedded image are drawn on the second artboard | ok | ok |
| [F-VEC-19] | 11-vector.spec | thumbnails jump to their artboard; the pager, Go to and the keys navigate | ok | ok |
| [F-VEC-17] | 11-vector.spec | search marks every match across artboards, steps, wraps, and finds a word on a later artboard | ok | ok |
| [F-VEC-17] | 11-vector.spec | selecting text and copying it puts the artboard's text on the clipboard | ok | ok |
| [F-VEC-18] | 11-vector.spec | the outline lists the artboards by name, follows the page and jumps to one | ok | ok |
| [F-VEC-19] | 11-vector.spec | paper colours: dark and sepia on request, white again after | ok | ok |
| [F-VEC-21] | 11-vector.spec | the More menu of a VectorCraft document has layout and paper but no review markup or field codes; properties lists the facts | ok | ok |
| [F-VEC-01] | 11-vector.spec | a compressed document and one under the old .drawcraft name open | ok | ok |
| [F-VEC-20] | 11-vector.spec | damaged and too-new documents show one clear message, and a VectorCraft file under a .docx name opens by its content | ok | ok |
| [F-VEC-21] | 11-vector.spec | the home screen lists VectorCraft among the formats, and a recent document reopens from it | ok | ok |
| [F-FIG-01] | 12-design.spec | [F-FIG-03] opens a FigCraft document with one page per screen, the pager, the status bar and the thumbnails | ok | ok |
| [F-FIG-04] | 12-design.spec | [F-FIG-05] [F-FIG-06] [F-FIG-07] [F-FIG-09] [F-FIG-10] [F-FIG-11] gradient, rounded card with its shadow, donut, inside stroke, boolean, background blur and text are drawn on Home | ok | ok |
| [F-FIG-03] | 12-design.spec | screens can differ in size: the first is wide and so is its thumbnail | ok | ok |
| [F-FIG-12] | 12-design.spec | instances draw their stored children and the second screen shows its own colours | ok | ok |
| [F-FIG-15] | 12-design.spec | thumbnails jump to their screen; the pager, Go to and the keys navigate | ok | ok |
| [F-FIG-13] | 12-design.spec | search marks every match across screens, steps, wraps, and finds a word on a later screen | ok | ok |
| [F-FIG-13] | 12-design.spec | selecting text and copying it puts the screen's text on the clipboard | ok | ok |
| [F-FIG-14] | 12-design.spec | the outline lists the document pages with their screens, follows the page and jumps to one | ok | ok |
| [F-FIG-15] | 12-design.spec | paper colours: dark and sepia on request, white again after | ok | ok |
| [F-FIG-17] | 12-design.spec | the More menu of a FigCraft document has layout and paper but no review markup or field codes; properties lists the facts | ok | ok |
| [F-FIG-01] | 12-design.spec | a bare document.json opens like the archive | ok | ok |
| [F-FIG-16] | 12-design.spec | damaged and too-new documents show one clear message, and a FigCraft file under a .docx name opens by its content | ok | ok |
| [F-FIG-17] | 12-design.spec | the home screen lists Figma among the formats, and a recent document reopens from it | ok | ok |
| [F-FIG-18] | 12-design.spec | [F-FIG-19] [F-FIG-20] [F-FIG-21] opens a Figma .fig: screens, stored outlines, a component override and property, stored text and search | ok | ok |
| [F-DESK-170] | 13-tabs.spec | each open file is a tab in a 48 px strip above the top bar: format icon, name, the active one marked, the full name as tooltip | ok | ok |
| [F-DESK-171] | 13-tabs.spec | a click, the arrow keys in the strip and Ctrl/⌘ Tab switch documents; stepping wraps around both ends | ok | ok |
| [F-DESK-172] | 13-tabs.spec | the + after the last tab and Ctrl/⌘ T show the file picker, and each chosen file becomes a new tab | ok | ok |
| [F-DESK-173] | 13-tabs.spec | closing: the tab that slides into its place takes over, the last tab falls back to its left neighbour; ×, middle click and Ctrl/⌘ W close; the last close shows the home screen | ok | ok |
| [F-DESK-174] | 13-tabs.spec | a spinner tab while a file is still opening, and a dot on a tab whose file changed on disk (with a tooltip that says so) | ok | ok |
| [F-DESK-175] | 13-tabs.spec | at phone width the strip scrolls inside itself: the page never scrolls sideways, the + stays reachable and its tooltip stays inside the window | ok | ok |
| [F-DESK-180] | 14-sharpness.spec | pages are shown pixel for pixel at [1, 2]x, at every zoom and for every kind of document | ok | ok |
| [F-DESK-181] | 14-sharpness.spec | thumbnails and the slide grid are shown pixel for pixel at [1, 2]x | ok | ok |
| [F-DESK-182] | 14-sharpness.spec | the sheet grid and the slide show are shown pixel for pixel at [1, 2]x | ok | ok |
| [F-DESK-183] | 14-sharpness.spec | text on a page is crisp at [1, 2]x: most of its ink is dark pixels, not soft grey ones | ok | ok |
| [F-DESK-184] | 15-search.spec | Ctrl/⌘ K opens the palette with a short list of commands, narrows it as you type, runs one with Enter and closes with Escape | ok | ok |
| [F-DESK-185] | 15-search.spec | Ctrl/⌘ Shift+F finds text in every open document: pages, slide notes and sheet cells, with excerpts, places and badges, typos included | ok | ok |
| [F-DESK-186] | 15-search.spec | choosing a hit opens its document at the place with the find bar on the matched word: a note's slide, a sheet's cell, a Word page | ok | ok |
| [F-DESK-187] | 15-search.spec | the find bar offers the document's own words when nothing was found, and clicking one runs the corrected search | ok | ok |
| [F-DESK-188] | 15-search.spec | the outline filter keeps the matching headings and their parents, forgives typos, and says when none match | ok | ok |
| [F-DESK-189] | 15-search.spec | the home screen filters the remembered files by name, typos included, once more are remembered than listed | ok | ok |
| [F-DESK-190] | 15-search.spec | the palette is a panel near the top with a field and grouped rows, in the light and the dark theme | ok | ok |
| [F-DESK-191] | 15-search.spec | at phone width the palette fits the window and its rows stay readable | ok | ok |
| [F-DESK-192] | 16-memory.spec | hidden for a while, the app releases its caches and keeps the pages on screen; shown again, the page is intact and is not rendered again | ok | ok |
| [F-DESK-192] | 16-memory.spec | a page scrolled to after the release is rendered again, and the engine decodes its picture again | ok | ok |
| [F-DESK-194] | 16-memory.spec | when the engine process dies the window reloads and says the viewer restarted, and documents open again | ok | ok |
| [F-DESK-194] | 16-memory.spec | an engine that dies at every start is tried three times and then given up on: the window says so and does not spin | ok | ok |
| [F-DESK-196] | 17-fractional-scale.spec | a Word page at fit width never makes the viewport scroll sideways at [1.25, 1.5]x, at any window width | ok | ok |
| [F-DESK-196] | 17-fractional-scale.spec | a page zoomed in beyond the width still scrolls sideways at [1.25, 1.5]x (the fix does not hide real overflow) | ok | ok |
