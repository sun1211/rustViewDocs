# Plan: the desktop viewer (UI layers and `apps/desktop`)

Inputs: [`design/viewdocs-design-system.html`](../design/viewdocs-design-system.html) (tokens, components, screens),
[`architect.md`](../architect.md) §4.1, §5.3, §5.4, §6.1, §6.5, §7, §11, [`convention.md`](../convention.md) §5.2–5.4, §8, §16,
[ADR 0020](../adr/0020-desktop-process-model.md). Earlier plans: [`core-implementation-plan.md`](core-implementation-plan.md),
[`full-implementation-study.md`](full-implementation-study.md) (core and engine, done).

Scope: **display and view only.** The viewer opens Word, Excel and PowerPoint files, shows them, searches them and
lets the user read them quickly. There is no edit, save, export, share or print path anywhere (design "Principles", #6).

## 1. What was built

| Layer | Package / folder | Contents |
|---|---|---|
| Facade | `@viewdocs/core/services` | `ViewerApi` (the one interface a UI talks to), `ViewerService`, `DialogQueue`, `createViewer` |
| RPC | `@viewdocs/protocol` | frames, zod method table, `serveViewer`, `createRemoteViewer`, in-process transport |
| Hooks | `@viewdocs/react` | provider, snapshot store, cached and cancellable page/sheet loading, search, outline, show |
| UI | `@viewdocs/ui-dom` | every component and screen of the design system, canvas sheet painter, paged viewer, show |
| App | `apps/desktop` | Electron main, engine utility process, preload, renderer, build, end-to-end tests |
| Data | `@viewdocs/tokens`, `@viewdocs/i18n` | design tokens (checked against the design file), `ui.json` catalog |

## 2. Feature ids (tests are named `[F-…]`; `pnpm check:trace` enforces it)

### 2.1 Viewer facade (core)

| Id | Feature | Status |
|---|---|---|
| F-VIEWER-01 | Open files, track the active document, close with cleanup | done |
| F-VIEWER-02 | A failed open is state (with the file to retry); cancel is not an error | done |
| F-VIEWER-03 | Password, link, large-file and warning dialogs as data (`DialogQueue`) | done |
| F-VIEWER-04 | Page and slide rendering, thumbnails, page content, with validated indices | done |
| F-VIEWER-05 | Search with stepping, wrap-around and clearing | done |
| F-VIEWER-06 | Sheet geometry, windows, cell info, recalculation, quick stats | done |
| F-VIEWER-07 | Slide show state in the snapshot (steps, frames, presenter data) | done |
| F-VIEWER-08 | Word view changes (markup, field codes, paper) bump the revision and reset derived state | done |
| F-VIEWER-09 | Link policy outcomes (navigate, ask, blocked, dead) | done |
| F-VIEWER-10 | View preferences persist; old settings files read with the new defaults | done |
| F-VIEWER-11 | Disposing cancels dialogs and closes every document | done |
| F-VIEWER-12 | A recent file's current size is checked against the hard limit before it is read; a recent file that is gone is a failed open | done |
| F-VIEWER-13 | A picked file that cannot be read is a failed open, and cancelling the dialog is not an error | done |
| F-VIEWER-14 | Search does not offer cells in hidden rows | done |
| F-VIEWER-15 | A file changed on disk raises a notice that can be dismissed, and a later change raises it again | done |

### 2.2 Protocol and hooks

| Id | Feature | Status |
|---|---|---|
| F-PROTO-01 | Calls and typed-array bitmaps cross the transport | done |
| F-PROTO-02 | Bad arguments, unknown methods and malformed frames never reach core | done |
| F-PROTO-03 | Cancellation reaches the host | done |
| F-PROTO-04 | Snapshots are pushed; older ones are ignored | done |
| F-PROTO-05 | Typed errors are rebuilt without leaking messages | done |
| F-PROTO-06 | Disposing rejects pending calls and aborts running ones | done |
| F-PROTO-07 | The number of requests in flight is bounded | done |
| F-PROTO-08 | The client's method names equal the host's method table; `dismissChange` crosses the transport | done |
| F-REACT-01 | Prioritised request queue (visible first; cancelled work never starts) | done |
| F-REACT-02 | Per-document UI state (zoom, fit, current page) | done |
| F-REACT-03 | Snapshot store never goes back in time | done |
| F-REACT-04 | Sheet controller fetches only tiles inside the used area, once each | done |
| F-REACT-05 | Search hits grouped by page | done |
| F-REACT-06 | A call that lost the race with a closing document ("gone") is ignored; other failures still surface | done |

### 2.3 UI

| Id | Feature | Status |
|---|---|---|
| F-UI-01 | Message catalog: every key used exists; ICU plurals | done |
| F-UI-02 | Tokens equal the design file's token export; CSS variables | done |
| F-UI-03 | Keyboard shortcuts of the design system as a pure map | done |
| F-UI-04 | Page box, go-to, formatting and fit-zoom logic | done |
| F-UI-05 | More menu: at most 8 items, per format, capability-gated, no edit/save/share/export | done |
| F-UI-06 | Virtualised page list, scroll anchoring, outline flattening | done |
| F-UI-07 | Sheet cell selection and reveal-scrolling | done |
| F-UI-08 | Home and error states | done |
| F-UI-09 | Password, link, large-file, warnings, properties and shortcut dialogs | done |
| F-UI-10 | Search bar, sheet tabs, notes, status bar, outline, top bar per format | done |
| F-UI-11 | Interactions: page box, search keys, go-to, password, buttons, zoom menu | done |
| F-UI-12 | Whole app over the protocol: home, Word, Excel, PowerPoint, dialogs, theme, drop | done |
| F-UI-13 | Sheet painter: windowing, frozen rows, headings, hashes, marks, gridlines | done |
| F-UI-14 | Document tabs: one tab per open file, "+" opens the picker, close/switch by click, middle click and keys | done |
| F-UI-15 | Notifications: levels, title, action, close, countdown that pauses, repeats fold, failed open as an error card | done |
| F-UI-16 | Confirmation dialogs: badge, subject box, hint and a safe default button | done |
| F-UI-17 | The app stylesheet contains every `.vd-*` rule of the design sheet with all its declarations (the app may add layout declarations, never lack one) | done |
| F-UI-21 | Embedded shell (a host that owns the window, such as a VS Code editor tab): no home screen, document tabs, open button, drop zone, recent list or theme choice; the host's theme and commands win; keys the app handles are claimed and keys of the shell (open, tabs) are left to it; "Reopen with Text Editor" on the error state and in the More menu (`docs/plan/vscode-extension-plan.md`, VS2-01) | done |

### 2.4 Desktop app

The end-to-end suite (`apps/desktop/e2e/`, run with `pnpm e2e`) drives the **built** Electron app, one spec file per area; every
test name carries its id. `node e2e/run.mjs --spec=<n> --grep=<text>` runs a part; `--update-baselines` rewrites the pixel
baselines (review the images first).

| Id | Feature | Where | Status |
|---|---|---|---|
| F-DESK-01 | The home screen has the drop zone, the three formats, an Open button and nothing else | E2E `01-shell` | done |
| F-DESK-02 | Dragging files over the window highlights the drop zone and leaving removes it | E2E `01-shell` | done |
| F-DESK-03 | Dropping a file opens it, and a drop over an open document shows the veil first | E2E `01-shell` | done |
| F-DESK-04 | Every supported text and data format opens in the right viewer | E2E `01-shell` | done |
| F-DESK-05 | A file is routed by its content, not its extension | E2E `01-shell` | done |
| F-DESK-06 | The window title follows the open document | E2E `01-shell` | done |
| F-DESK-07 | Several documents can be open: switch from the properties dialog, and closing one selects the tab that slides into its place | E2E `01-shell` | done |
| F-DESK-08 | Opening a file that was already open again does not break the view | E2E `01-shell` | done |
| F-DESK-09 | The home screen lists recent files newest first (five at most), reopens one, and clears the list | E2E `01-shell` | done |
| F-DESK-10 | A recent file whose file was deleted reports that it cannot be found | E2E `01-shell` | done |
| F-DESK-11 | A file the viewer cannot read shows one clear message per kind of problem | E2E `01-shell` | done |
| F-DESK-12 | The engine process can crash and the app recovers | E2E `01-shell` | done |
| F-DESK-13 | A file that changes on disk shows a banner; Reload shows the new content | E2E `01-shell` | done |
| F-DESK-14 | Full screen toggles from F11 and from the top-bar button | E2E `01-shell` | done |
| F-DESK-15 | The application menu offers Open, and choosing it opens the scripted file | E2E `01-shell` | done |
| F-DESK-16 | Settings and recent files survive quitting and reopening the app | E2E `01-shell` | done |
| F-DESK-17 | A document passed on the command line opens at startup | E2E `01-shell` | done |
| F-DESK-18 | A file above the soft limit asks first: Cancel opens nothing, Open anyway opens it | E2E `01-shell` | done |
| F-DESK-19 | A file above the hard limit is refused with the limit in the message | E2E `01-shell` | done |
| F-DESK-20 | Opens a Word document with real page pixels, the pager, the status bar and the thumbnails | E2E `02-word` | done |
| F-DESK-21 | Scrolling moves the page box and the current thumbnail, and the visible page is mounted | E2E `02-word` | done |
| F-DESK-22 | Only the pages near the viewport exist as elements, however long the document is | E2E `02-word` | done |
| F-DESK-23 | Thumbnails jump to their page and the page box, buttons and keys navigate | E2E `02-word` | done |
| F-DESK-24 | Go to (Ctrl+G) opens a popover, jumps to a page, and shakes on a wrong number | E2E `02-word` | done |
| F-DESK-25 | Search marks every match, the current one in orange, steps with Enter and Shift+Enter and wraps | E2E `02-word` | done |
| F-DESK-26 | Search scrolls to the page of the current match and marks it there | E2E `02-word` | done |
| F-DESK-27 | Match case narrows the results, no results is said in words, and closing clears the marks | E2E `02-word` | done |
| F-DESK-28 | Zoom: buttons, presets, fit modes, shortcuts and Ctrl+wheel; the limits hold | E2E `02-word` | done |
| F-DESK-29 | At very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap | E2E `02-word` | done |
| F-DESK-30 | The outline shows three levels, collapses and expands, follows the page, and jumps to a heading | E2E `02-word` | done |
| F-DESK-31 | Pages in a document can differ in size: the landscape section has a wide page and a wide thumbnail | E2E `02-word` | done |
| F-DESK-32 | Links: web and mail ask first, scripts and files are blocked with a message, internal links navigate | E2E `02-word` | done |
| F-DESK-33 | Selecting text and copying it puts the document's text on the clipboard | E2E `02-word` | done |
| F-DESK-34 | The review markup and field code switches change what the page shows | E2E `02-word` | done |
| F-DESK-35 | Paper colours: white by default, dark and sepia on request; pages stay white when the app theme is dark | E2E `02-word` | done |
| F-DESK-36 | Page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls | E2E `02-word` | done |
| F-DESK-37 | The properties dialog shows the document's facts and closes with Escape or Done | E2E `02-word` | done |
| F-DESK-38 | The sidebar toggles with F4 and the button, and the status bar can be hidden | E2E `02-word` | done |
| F-DESK-39 | Arrow keys scroll the focused page list natively | E2E `02-word` | done |
| F-DESK-45 | Opens a workbook: the grid is painted with a frozen header, headings, formats, cell bar, tabs and no pager | E2E `03-sheet` | done |
| F-DESK-46 | Selecting cells: click, shift+click and drag update the address, the formula and the quick stats | E2E `03-sheet` | done |
| F-DESK-47 | Arrow keys, Page keys, Home and End move the selection inside the used area; Shift extends | E2E `03-sheet` | done |
| F-DESK-48 | Go to: from Ctrl+G and from the address box, with sheet names, and a wrong reference shakes | E2E `03-sheet` | done |
| F-DESK-49 | Sheet tabs switch sheets and reset the selection; hidden sheets are shown in italics | E2E `03-sheet` | done |
| F-DESK-50 | The sheet list is hidden by default, opens with F4, marks hidden sheets and switches sheets | E2E `03-sheet` | done |
| F-DESK-51 | Zoom steps with Ctrl +/-, Ctrl+0 and the dropdown, and stays within 10% to 800% | E2E `03-sheet` | done |
| F-DESK-52 | Gridlines can be turned off from the More menu and come back | E2E `03-sheet` | done |
| F-DESK-53 | Search finds cells, steps through them with the selection following, names other sheets, and clears | E2E `03-sheet` | done |
| F-DESK-54 | A link in a cell goes to its target sheet, and a web link asks before opening | E2E `03-sheet` | done |
| F-DESK-55 | Hovering a cell with a comment shows its note next to the pointer | E2E `03-sheet` | done |
| F-DESK-56 | Copying a selected range puts it on the clipboard as tab-separated text and says so | E2E `03-sheet` | done |
| F-DESK-57 | The frozen header row stays while the body scrolls, and far rows load on demand | E2E `03-sheet` | done |
| F-DESK-58 | Recalculation is off by default, runs on request and updates stored results; hits in hidden rows are not offered | E2E `03-sheet` | done |
| F-DESK-59 | Charts, pictures, merged cells and conditional formats are drawn; a sheet can switch its own gridlines off | E2E `03-sheet` | done |
| F-DESK-60 | A sheet of 200,000 rows opens quickly, jumps anywhere, and scrolls without long frames | E2E `03-sheet` | done |
| F-DESK-195 | The formula bar keeps long text whole: it scrolls and selects from the keyboard, copies the selection (not the cells), refuses every edit, and opens to show every line | E2E `03-sheet` | done |
| F-DESK-65 | Opens a presentation: slide thumbnails (hidden one marked), a slide fitted to the window, Present, collapsed notes | E2E `04-slides` | done |
| F-DESK-66 | Slides can be navigated with the pager, thumbnails and keys, including the hidden one | E2E `04-slides` | done |
| F-DESK-67 | Speaker notes: collapsed by default, toggled with N and the More menu, per slide, read-only | E2E `04-slides` | done |
| F-DESK-68 | The slide grid (G) shows every slide, marks the current one, and picking a slide returns to it; Esc and More work too | E2E `04-slides` | done |
| F-DESK-69 | Search finds text on slides (including the hidden one), marks it, and moves to its slide | E2E `04-slides` | done |
| F-DESK-70 | Zoom and fit: the slide starts fitted to the page, zooming in lets it scroll, fit page restores it | E2E `04-slides` | done |
| F-DESK-71 | A hyperlink on a slide asks before opening, like any external link | E2E `04-slides` | done |
| F-DESK-72 | Present starts a full-window show with the slide drawn by the engine and asks the window for full screen | E2E `04-slides` | done |
| F-DESK-73 | In the show, click steps stay on the slide, hidden slides are skipped, and the show ends after the last slide | E2E `04-slides` | done |
| F-DESK-74 | Every advance and retreat key works in the show, a click on the stage advances, and Escape leaves | E2E `04-slides` | done |
| F-DESK-75 | The show starts from the current slide, F5 starts it too, and the controls fade after a pause and return on movement | E2E `04-slides` | done |
| F-DESK-76 | A slide with a stored advance time moves on by itself after its animations | E2E `04-slides` | done |
| F-DESK-77 | The properties dialog counts slides and the sidebar toggles with F4 | E2E `04-slides` | done |
| F-DESK-80 | The password dialog is a labelled modal that takes focus, validates input, reports wrong passwords in words and opens with the right one | E2E `05-dialogs` | done |
| F-DESK-81 | Cancelling the password dialog opens nothing and shows no error; five wrong passwords stop the attempts | E2E `05-dialogs` | done |
| F-DESK-82 | The font notice lists what was replaced, appears once per open, and closes with OK, Enter or Escape | E2E `05-dialogs` | done |
| F-DESK-83 | While a dialog is open the viewer behind it ignores the keyboard, and Escape closes the dialog | E2E `05-dialogs` | done |
| F-DESK-84 | The shortcut list and the properties dialog open from the menu and the file chip and close with Escape or their button | E2E `05-dialogs` | done |
| F-DESK-85 | A notification says what happened, sits above the status bar, disappears by itself, and a repeat folds into the same card | E2E `05-dialogs` | done |
| F-DESK-86 | The changed-on-disk banner offers Reload, can be dismissed, and comes back when the file changes again | E2E `05-dialogs` | done |
| F-DESK-87 | A file that fails to open next to an open document is a message, and the open document stays | E2E `05-dialogs` | done |
| F-DESK-88 | A large file shows progress while it opens: the loading bar and the page-shaped skeleton | E2E `05-dialogs` | done |
| F-DESK-95 | Word at every width: full layout from 1200 px, drawer sidebar and merged fit menu from 768 px, phone layout below | E2E `06-layout` | done |
| F-DESK-96 | Excel at every width: the same layouts, with the cell bar, tabs and quick stats kept | E2E `06-layout` | done |
| F-DESK-97 | PowerPoint at every width: Present stays on tablet and desktop, goes on the phone; notes and thumbnails adapt | E2E `06-layout` | done |
| F-DESK-98 | The home screen fits every width: the drop zone is at most 520 px and 90% wide, nothing overflows | E2E `06-layout` | done |
| F-DESK-99 | The window cannot be made smaller than 480 x 360 | E2E `06-layout` | done |
| F-DESK-100 | Resizing keeps the reader's place and recomputes the fit | E2E `06-layout` | done |
| F-DESK-101 | Both themes set every colour token of the design system as a CSS variable, and the spacing, radius and size tokens too | E2E `06-layout` | done |
| F-DESK-102 | The chrome is dark in the dark theme while pages stay white, and the topbar, canvas and sidebar use their own surfaces | E2E `06-layout` | done |
| F-DESK-103 | A new install takes the system's theme once and saves it; after that only an explicit Light or Dark counts (there is no Auto) | E2E `06-layout` | done |
| F-DESK-104 | Bars, controls and panels have the sizes of the design system | E2E `06-layout` | done |
| F-DESK-105 | Type follows the design system: Inter or the system font, 14/13/12 px sizes, weights and the mono face for cells | E2E `06-layout` | done |
| F-DESK-106 | Keyboard focus shows a 2 px accent outline on every control | E2E `06-layout` | done |
| F-DESK-107 | With reduced motion requested, transitions and the shake animation are off | E2E `06-layout` | done |
| F-DESK-110 | Every shortcut of the design system works in a Word document | E2E `07-keyboard` | done |
| F-DESK-111 | Shortcuts in Excel and PowerPoint: Find, Go to, zoom, sidebar; Present, notes, grid and arrows | E2E `07-keyboard` | done |
| F-DESK-112 | Typing in a field never triggers a viewer shortcut | E2E `07-keyboard` | done |
| F-DESK-113 | Hovering an icon button shows its name and shortcut after about half a second | E2E `07-keyboard` | done |
| F-DESK-114 | Every control on every screen has an accessible name | E2E `07-keyboard` | done |
| F-DESK-115 | Roles and states: tabs, menus, toggles, search, progress and status are exposed | E2E `07-keyboard` | done |
| F-DESK-116 | The top bar is reachable with Tab in a sensible order, and Enter or Space activates the focused control | E2E `07-keyboard` | done |
| F-DESK-117 | Popovers close on Escape, on an outside click and after a choice, and only one is open at a time | E2E `07-keyboard` | done |
| F-DESK-140 | Home screen, empty and with recent files, light and dark | E2E `08-visual` | done |
| F-DESK-141 | The drop veil over an open document | E2E `08-visual` | done |
| F-DESK-142 | The error screen for a file that cannot be read | E2E `08-visual` | done |
| F-DESK-143 | Word: continuous view with thumbnails, the outline, search highlights | E2E `08-visual` | done |
| F-DESK-144 | Word: single page, two pages, dark and sepia paper, the status bar | E2E `08-visual` | done |
| F-DESK-145 | Word: the zoom menu, the More menu, the Go to popover | E2E `08-visual` | done |
| F-DESK-146 | Excel: a workbook, a selection, a chart workbook, search, the More menu | E2E `08-visual` | done |
| F-DESK-147 | PowerPoint: the slide, notes, the slide grid, the slide show | E2E `08-visual` | done |
| F-DESK-148 | Dialogs: password (also wrong), link, font notice, properties, shortcuts | E2E `08-visual` | done |
| F-DESK-149 | The large-file question | E2E `08-visual` | done |
| F-DESK-150 | Tablet: Word with the sidebar drawer, a workbook, a deck | E2E `08-visual` | done |
| F-DESK-151 | Phone: home, Word, a workbook, a deck, the More menu | E2E `08-visual` | done |
| F-DESK-170 | Each open file is a tab in a 48 px strip above the top bar: format icon, name, the active one marked, the full name as tooltip; no strip on the home screen | E2E `13-tabs` | done |
| F-DESK-171 | A click, the arrow keys in the strip, Home and End, and Ctrl/⌘ Tab and Shift+Tab switch documents; stepping wraps around both ends | E2E `13-tabs` | done |
| F-DESK-172 | The + after the last tab and Ctrl/⌘ T show the file picker; each chosen file is a new tab; a cancelled picker changes nothing | E2E `13-tabs` | done |
| F-DESK-173 | Closing: the tab that slides into its place takes over, the last tab falls back to its left neighbour; ×, middle click and Ctrl/⌘ W close; the last close shows the home screen | E2E `13-tabs` | done |
| F-DESK-174 | A spinner tab while a file is opening; a dot and a tooltip on a tab whose file changed on disk; Reload clears the dot | E2E `13-tabs` | done |
| F-DESK-175 | At phone width the strip scrolls inside itself: no sideways page scroll (tooltip included), the + stays reachable, the active tab stays in view | E2E `13-tabs` | done |
| F-DESK-176 | The large-file and link questions follow the design: tone badge, one sentence, the subject in a box (mono URL), a hint, the safe button focused; Enter on the focused button answers | E2E `05-dialogs` | done |
| F-DESK-177 | A notification card has a tone badge and close, with no edge line or countdown bar; the timer pauses under the pointer; close removes it; Try again folds into the same card (×2) | E2E `05-dialogs` | done |
| F-DESK-180 | Pages are shown pixel for pixel at 1x and 2x, at every zoom and for every kind of document (Word, PDF, vector, design): bitmap size equals the device pixels covered, on a device pixel | E2E `14-sharpness` | done |
| F-DESK-181 | Page thumbnails (120 CSS px), slide thumbnails and the slide grid are requested at their on-screen device width and shown pixel for pixel | E2E `14-sharpness` | done |
| F-DESK-182 | The sheet grid canvas and the slide show frame are shown pixel for pixel | E2E `14-sharpness` | done |
| F-DESK-183 | Text on a page is crisp: most of its ink is fully dark pixels, not soft grey ones (guard against a return to blur) | E2E `14-sharpness` | done |
| F-DESK-196 | At a fractional display scale (125% and 150%) a document that fits the width never makes the viewport scroll sideways at any window width, and one zoomed in still does | E2E `17-fractional-scale` | done |
| F-DESK-184 | Ctrl/⌘ K opens the command palette with a short list of commands and the open documents; typing narrows it, Enter runs the command, Ctrl/⌘ K and Escape close it | E2E `15-search` | done |
| F-DESK-185 | Ctrl/⌘ Shift+F finds text in every open document (Word pages, slide notes, sheet cells) with places, excerpts, marks and signal badges; a typo is found as a "Similar" hit; filters narrow it and an unknown one is shown | E2E `15-search` | done |
| F-DESK-186 | Choosing a text hit opens its document at the place (a sheet's cell selected on its sheet, a note's slide, a Word page far from the first) with the find bar on the matched word | E2E `15-search` | done |
| F-DESK-187 | The find bar offers the document's own close words after "No results"; clicking one runs the corrected search | E2E `15-search` | done |
| F-DESK-188 | The outline filter keeps matching headings and their parents, forgives typos, still navigates, says when nothing matches and restores the outline when cleared | E2E `15-search` | done |
| F-DESK-189 | The home screen filters the remembered files by name (typos included) once more are remembered than listed, and a match opens | E2E `15-search` | done |
| F-DESK-190 | The palette in the light and the dark theme: default list and text hits (visual baselines) | E2E `15-search` | done |
| F-DESK-191 | At phone width the palette fits the window and lists its rows | E2E `15-search` | done |
| F-DESK-160 | A long Word document (1,500 paragraphs) shows its first page within 2 seconds and says how many pages it has | E2E `09-performance` | done |
| F-DESK-161 | Jumping to the end and back shows the target page within 2 seconds | E2E `09-performance` | done |
| F-DESK-162 | Scrolling through the whole document never blocks a frame for long, and memory stays bounded | E2E `09-performance` | done |
| F-DESK-163 | Search over the whole long document answers within 3 seconds | E2E `09-performance` | done |
| F-DESK-164 | A normal Word document shows its first page within 1.5 seconds of the request, and before any thumbnail | E2E `09-performance` | done |
| F-DESK-120 | The renderer never sees file paths; launch and drop paths are filtered | `test/masked-viewer.test.ts` | done |

### 2.5 Performance work

Found and measured with the probes of `convention.md` §20; the findings, numbers and what is left are in
`issue/desktop-performance.md`. Each id guards one change so that it cannot be undone quietly.

| Id | Feature | Where | Status |
|---|---|---|---|
| F-PERF-01 | Background requests (thumbnails) wait for the page being read, run one at a time, and leave the queue the moment they are cancelled | `react/test/react.test.ts` | done |
| F-PERF-02 | Text metrics (`edges`, `measure`, face lookup) give exactly the numbers of their plain definitions | `engine-ts/test/perf-equivalence.test.ts` | done |
| F-PERF-03 | The page background fills the canvas with the bytes that compositing it pixel by pixel would give | `engine-ts/test/perf-equivalence.test.ts` | done |
| F-PERF-04 | The XML parser's fast paths read documents (well-formed and damaged) exactly like the general reader | `engine-ts/test/xml-differential.test.ts` | done |

Round 3 (2026-11-12 to 13: images, memory, long sessions, start-up) continues the numbering with `F-PERF-05` to `F-PERF-26`, `F-PROTO-09`,
`F-UI-18`, `F-DESK-192` to `F-DESK-194` and `F-VIEWER-16`; their table, with what each guards, what was measured and what was
measured to be not worth building, is [`performance-round-3-plan.md`](performance-round-3-plan.md) §8 and §9, and the decisions are in
[ADR 0026](../adr/0026-no-bitmap-codec-no-rasteriser-pool.md) and [ADR 0027](../adr/0027-memory-release-and-protocol-v3.md).

## 3. Performance

Measured with `apps/desktop/e2e/perf.mjs` on the development machine (Apple silicon, built app, real engine in the
utility process). Budgets are architect §11. The probes, the before and after of the 2026-11-05 tuning and what is still open are in
`issue/desktop-performance.md`.

| Case | Result | Budget |
|---|---|---|
| 177-page Word document (3,000 paragraphs): open to first page | 238 ms (820 ms before the tuning of `issue/desktop-performance.md`) | < 1.5 s for a 10-page file |
| Scroll through all 177 pages (40 steps) | slowest frame 19 ms, 5 page frames mounted | 60 fps, bounded memory |
| 200,000-row sheet (3.6 MB): open to first paint | 0.8 s (1.3 s before) | window of cells only |
| Same sheet: jump to row 199,990 and show its value | 36 ms | no engine call on the scroll hot path |
| Word, 4 pages, cold engine: click to first page | 59 ms (118 ms before) | < 1.5 s for a 10-page file |

The budgets are also enforced by the end-to-end suite (`09-performance`, F-DESK-160…164 and F-DESK-60): first page of the long
document under 2 s, a normal document's first page under 1.5 s and before any thumbnail, a jump to the first or last page under 2 s with the target page's own pixels drawn, the slowest frame while
scrolling the whole document under 200 ms with at most 12 page frames mounted, a search over 1,500 paragraphs under 3 s, and for
the 200,000-row sheet: open under 12 s, jump under 3 s, slowest frame under 120 ms. The thresholds leave room for a loaded CI
machine; the probe above gives the real numbers.

How it is fast: pages are virtualised (only the visible range plus two neighbours exist as elements); bitmaps are cached
twice (host LRU by bytes, UI LRU by bytes) with a stale bitmap shown stretched while a new zoom renders; requests go
through a priority queue (visible 0, neighbours 1, thumbnails 2: thumbnails wait for the page being read and for a quiet moment, and
run one at a time) and are cancelled when a page leaves the viewport (never started if still waiting); bitmaps are requested at the exact scale the page has on screen (once the zoom has settled) and shown 1:1 on device pixels; above 4096 px per side
only tiles of the visible part are rendered; sheets fetch 64 × 32 cell tiles inside the used area and paint only the
visible range from prefix sums; scroll events are handled once per animation frame; snapshots coalesce to one per tick.

## 4. Not in this round (tracked in `issue/desktop-follow-ups.md`)

Signing, notarisation and an app icon (packaging itself landed later: `pnpm dist:all`, `convention.md` §20.4 "Packaging"), print and PDF export of the view,
presenter view, system fonts, auto-update, multiple windows, and touch pinch on mobile widths. Visual baselines exist for
macOS only; Windows and Linux baselines are made by running `--update-baselines` on those systems.

## 5. Verification (2026-11-05)

- `pnpm check`: typecheck, lint (with the §8 rendering rule), boundaries, comments for every `.ts`/`.tsx`/`.mjs` file in packages,
  apps and tools (the end-to-end scripts included), trace (239 ids), assets: all green.
- `pnpm test`: 40 files, 422 tests (unit, component, integration): all green.
- `pnpm e2e`: 130 tests in 9 spec files and 16 app instances (114 ids plus one "no console or page errors" check per suite). The last
  complete run was 129/130; the one failure was a visual baseline captured with real full screen on a different display size, fixed
  by stubbing full screen for that picture, and the visual spec then passed twice in a row (18/18) against baselines that had been
  written by a separate run, which shows the pictures are deterministic.

### 5.1 Defects the end-to-end suite found (all fixed, with unit tests where the logic lives in a package)

| Area | Defect | Fix |
|---|---|---|
| Open | a recent file bypassed the size limits; a picked or recent file that vanished rejected the call and logged an unhandled `not-found` | size is read before the file; both are failed opens (F-VIEWER-12, 13); late calls on a closing document are ignored (`isGone`, F-REACT-06) |
| Launch | legacy `.ppt` was silently dropped by the launch filter | known-extension filter so the viewer can say "old binary format" |
| Full screen | F11 could only enter full screen | F11 toggles; PowerPoint uses it to present |
| Zoom | at high zoom tiles asked for the whole page width and were not re-planned on scroll; fit width used the current page, not the widest; fit zoom stayed stale when scrollbars vanished | quantised scroll with horizontal clip; widest page; reserved scrollbar gutter and client-size reporting |
| Two-page layout | Fit width fitted one page, so page 1 was cut off at the right edge and the window scrolled sideways | the fit unit is a whole spread (F-UI-04, F-DESK-36) |
| Top bar | at tablet width the "Fit page" label wrapped onto two lines | no wrapping, no shrinking (F-DESK-97) |
| Sheets | Shift+arrow could not shrink a range; Go to, links and search on another sheet landed at A1; search offered cells in hidden rows | `focusCell`, `pendingJump`, hidden-row filter (F-VIEWER-14) |
| Dialogs | keys such as PageDown scrolled the viewer behind an open dialog | the page behind a dialog is `inert`; focus moves into the dialog and back (F-DESK-83) |
| Notice | dismissing "file changed on disk" did nothing | `dismissChange` through core and the protocol (F-VIEWER-15, F-PROTO-08) |
| Copy | Ctrl+C was swallowed by the key handler | copy is left to the browser and mapped to engine positions |

### 5.2 Known limits of the suite

Visual baselines exist for macOS only (`issue/desktop-follow-ups.md` §9); real OS full screen is stubbed (§15); the system scheme a new
install reads is pinned at launch and later changes are emulated (§16). The suite pins its window to 1280 x 828 content pixels in `launch()` because a
smaller display clamps the default window and changes the layout under test (a run on a 1080 px wide screen failed at least 17 tests
before this was added).
