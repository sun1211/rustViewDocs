# VS Code extension release checklist (Doc Viewer, `apps/vscode`)

Plan: [`../plan/vscode-extension-plan.md`](../plan/vscode-extension-plan.md) (VS5-07, §12). Rules: [`../vscode/convention.md`](../vscode/convention.md).

**How to read this page.** A ticked box means *a person did that check on that system* and wrote the date and VS Code version beside it.
Nothing here is ticked for a person. The **Automated** column says what the suites already proved, on the macOS machine named in the
header below; it is evidence, not a substitute for the human columns. Run the checks in a **clean profile**
(`code --user-data-dir <empty> --extensions-dir <empty>`) with the VSIX installed (`pnpm vscode:package`, then `code --install-extension`).

Automated runs recorded here: macOS (Darwin 27.2, arm64), VS Code 1.146.0, 2026-11-14, extension 0.1.0.
Columns: **mac** = macOS by a person · **win** = Windows · **lin** = Linux · **rem** = one remote window (Dev Container, SSH or WSL).

## A. Things only a person can check

| # | Check | mac | win | lin | rem |
|---|---|---|---|---|---|
| A1 | **Restricted Mode.** Open a folder with Workspace Trust *on* and choose "No, I don't trust the authors". The extension is listed as enabled in limited mode, a document of each kind opens and renders. (A development host and a command-line folder are trusted, so no suite can force this.) | ☐ | ☐ | ☐ | ☐ |
| A2 | **VoiceOver** (macOS): the page's hidden text layer is read inside the webview; the toolbar buttons are announced with their labels; the password dialog is announced and takes focus. | ☐ | — | — | — |
| A3 | **NVDA** (Windows) and **Orca** (Linux): the same three checks as A2. | — | ☐ | ☐ | — |
| A4 | Keyboard only: reach and operate every toolbar button, the sidebar tabs, the find bar and every dialog without the mouse; the focus ring is visible in Light, Dark and High Contrast. | ☐ | ☐ | ☐ | ☐ |
| A5 | After a dialog closes (password, large file, warnings, link confirmation) the focus is back in the document, not on the body. | ☐ | ☐ | ☐ | ☐ |
| A6 | High Contrast Dark and High Contrast Light: every screen is readable, no text on a same-colour background (compare with `test/e2e/visual/<platform>/*-hc.png`; the baselines exist for macOS only). | ☐ | ☐ | ☐ | ☐ |
| A7 | **Clean profile, VSIX:** install the VSIX, open one file of every kind, close VS Code, reopen it: the tabs restore with their page. | ☐ | ☐ | ☐ | ☐ |
| A8 | A document's file is unchanged after viewing (checksum before and after, plus the modification time). Automated on macOS by `[F-VSC-07]`. | ☐ | ☐ | ☐ | ☐ |
| A9 | Native menus: "Open with Doc Viewer" in the Explorer context menu (single file, several files, a folder-less selection); "Reopen Editor With…" lists Doc Viewer. | ☐ | ☐ | ☐ | ☐ |
| A10 | Paths with spaces, accents, CJK characters and a very long path (Windows: over 260 characters) open and name the tab correctly. | ☐ | ☐ | ☐ | ☐ |
| A11 | The packaged VSIX is the only thing installed: no other extension is needed, and the Output channel "Doc Viewer" shows no path, file name or content while a document is opened and a wrong password is tried. | ☐ | ☐ | ☐ | ☐ |
| A12 | Window scaling: 100 %, 150 % and 200 % (Windows and Linux), a Retina and a non-Retina display on macOS: pages are sharp (no resampling blur) and the same size as the text editor's zoom level implies. | ☐ | ☐ | ☐ | — |
| A13 | The ten-minute soak: open the 177-page and the 200,000-row documents, switch tabs and windows for ten minutes; VS Code stays responsive and `Developer: Show Running Extensions` shows no runaway time. | ☐ | ☐ | ☐ | ☐ |
| A14 | Marketplace and Open VSX: publisher account, token, the extension published as a **pre-release**, the listing page (README, icon, categories) checked. Owner task (plan Q2). | ☐ | — | — | — |

## B. Feature map (plan §6)

Each row is the desktop feature, the VS Code surface, and the evidence. **Automated** names the specs that run on macOS.

| Desktop feature | In VS Code | Automated | mac | win | lin | rem |
|---|---|---|---|---|---|---|
| Home, drop zone, open button | Explorer, Open With…, drag onto the editor area, `Doc Viewer: Open File…` | `integration/02-editors`, `e2e/01-open`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| Routing by content | The editor is chosen by extension; the viewer by content (renamed files open as what they are) | `e2e/01-open` | ☐ | ☐ | ☐ | ☐ |
| Window title | Tab title is the file name (VS Code's own); the viewer's top bar shows it too | — for the tab title; the top bar is checked by `e2e/01-open` | ☐ | ☐ | ☐ | ☐ |
| Several documents, tabs | VS Code editor tabs, one session each | `unit/sessions`, `e2e/07-lifecycle` | ☐ | ☐ | ☐ | ☐ |
| Recent files | VS Code "Open Recent" | — (VS Code's own) | ☐ | ☐ | ☐ | ☐ |
| Clear error per problem | Error state with **Reopen with Text Editor** | `e2e/06-dialogs`, `e2e/11-visual` | ☐ | ☐ | ☐ | ☐ |
| Engine crash recovery | Worker restart policy, **Restart** button after a crash loop | `unit/engine-supervisor`, `integration/04-engine`, `e2e/07-lifecycle` | ☐ | ☐ | ☐ | ☐ |
| File changed on disk | Reload banner, "gone" state | `unit/file-gateway`, `e2e/07-lifecycle` | ☐ | ☐ | ☐ | ☐ |
| Full screen | Zen mode (`workbench.action.toggleZenMode`) for the slide show | `e2e/04-slides`, `e2e/09-keys` | ☐ | ☐ | ☐ | ☐ |
| Application menu | Command palette, editor title and Explorer context menus | `integration/03-commands`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| Settings persist | `settings.json` in `globalStorageUri` and `contributes.configuration` | `unit/registry-context-config`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| Command line open | `code report.docx` opens the custom editor | `e2e/01-open` (a file given on VS Code's command line) | ☐ | ☐ | ☐ | ☐ |
| Soft and hard limits | Core dialogs and refusal; size from `workspace.fs.stat` | `unit/file-gateway`, `e2e/06-dialogs`, `e2e/10-trust-remote-hostile` | ☐ | ☐ | ☐ | ☐ |
| Word, PDF: paged view, thumbnails, go-to, search, zoom | ui-dom screens unchanged | `e2e/02-word-pdf` | ☐ | ☐ | ☐ | ☐ |
| Sheets, slides, slide show, vector, design | ui-dom screens unchanged | `e2e/03-sheet`, `e2e/04-slides`, `e2e/05-vector-design` | ☐ | ☐ | ☐ | ☐ |
| Command palette and content search | ui-dom palette in the webview; **Search Open Documents** across tabs | `integration/03-commands`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| Keyboard shortcuts | Keys reach the webview; keys VS Code takes first have `docViewer.*` keybindings | `e2e/09-keys` | ☐ | ☐ | ☐ | ☐ |
| Links | Core policy and confirmation, then `env.openExternal` | `e2e/06-dialogs`, `unit/engine-supervisor` | ☐ | ☐ | ☐ | ☐ |
| Copy | Core copy to VS Code's clipboard | `e2e/06-dialogs` | ☐ | ☐ | ☐ | ☐ |
| Memory release when hidden | Webview visibility, window focus, idle worker stop | `unit/watchdog-and-memory`, `integration/04-engine`, `scripts/perf.mjs` | ☐ | ☐ | ☐ | ☐ |
| Printing, export | Not in ViewDocs v1 either | — | — | — | — | — |

## C. Feature ids (plan §11)

| Id | Feature | Automated (macOS) | mac | win | lin | rem |
|---|---|---|---|---|---|---|
| F-VSC-01 | Frames and control messages cross the channel; foreign messages ignored | `unit/relay`, `unit/post-message-transport`, `webview/bridges` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-02 | Each tab is its own session; nothing leaks between tabs | `unit/sessions` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-03 | The webview sees tokens, never a path or URI | `unit/sessions`, `unit/log-and-html`, `e2e/10` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-04 | The engine starts on first open and stops after idle; activation under 100 ms | `integration/00-activate`, `integration/04-engine`, `e2e/07` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-05 | A crashed engine restarts; a crash loop stops with Restart | `unit/engine-supervisor`, `integration/04-engine`, `e2e/07` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-06 | A hung engine is terminated by the watchdog; VS Code stays responsive | `unit/watchdog-and-memory`, `e2e/07` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-07 | Files are read through `workspace.fs`, size-checked first, never written | `unit/file-gateway`, `integration/01-files-and-logs` (hash and mtime unchanged) | ☐ | ☐ | ☐ | ☐ |
| F-VSC-08 | Logs carry no paths, names or content | `unit/log-and-html`, `integration/01-files-and-logs` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-09 | Light, dark and high-contrast themes follow VS Code, or the pinned theme | `e2e/08-workbench`, `e2e/11-visual` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-10 | Every openable format opens with the screen of its kind | `integration/02-editors`, `e2e/00` to `e2e/05`, `e2e/10` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-11 | Split, close and reload keep sessions and view state | `integration/02-editors`, `e2e/07-lifecycle` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-12 | Binary formats open by default; text formats only through Open With or Preview | `unit/manifest`, `integration/02-editors`, `e2e/01-open` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-13 | The manifest's file types equal core's openable formats | `unit/manifest` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-14 | Corrupt, protected, too-large and unsupported files behave as on desktop | `integration/02-editors`, `e2e/06-dialogs`, `e2e/11-visual` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-15 | Every `docViewer.*` command acts on the active viewer and is hidden elsewhere | `integration/03-commands`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-16 | Every shortcut works exactly once inside a viewer | `e2e/09-keys` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-17 | Explorer and editor-title menus open, reopen and drive the viewer | `unit/editor-and-commands`, `e2e/08-workbench` (the native Explorer menu is run through its command) | ☐ | ☐ | ☐ | ☐ |
| F-VSC-18 | External links pass core's policy; copy reaches VS Code's clipboard | `unit/engine-supervisor`, `e2e/06-dialogs` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-19 | Shell settings apply live; view preferences persist | `unit/registry-context-config`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-20 | A changed or deleted file shows the banner or the gone state; Reload shows the new content | `unit/file-gateway`, `e2e/07-lifecycle` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-21 | The slide show enters and leaves full screen and restores the layout | `e2e/04-slides`, `e2e/09-keys` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-22 | Search Open Documents finds hits across tabs and opens the find bar at the hit | `integration/03-commands`, `e2e/08-workbench` | ☐ | ☐ | ☐ | ☐ |
| F-VSC-23 | Remote windows (Dev Container, SSH, WSL) open and render documents | **Not a remote window.** `e2e/10` opens every kind from a virtual file system, which is the path a remote window uses (`workspace.fs`); the placement `["ui","workspace"]` and the bitmap cost over a network are **unmeasured** | ☐ | ☐ | ☐ | ☐ |
| F-VSC-24 | Restricted Mode and virtual file systems open documents | Virtual file system and the manifest flags: `e2e/10`, `unit/manifest`. **Restricted Mode itself is not proven** (see A1) | ☐ | ☐ | ☐ | ☐ |
| F-VSC-25 | The hostile corpus never blocks the extension host | `e2e/10` (typed error or best-effort result for every file; VS Code answers commands during each open) | ☐ | ☐ | ☐ | ☐ |

## D. Release steps (owner)

- [ ] Every row above is ticked on macOS, Windows, Linux and one remote window, or has an issue filed.
- [ ] `apps/vscode/package.json` `version` and `CHANGELOG.md` agree; the VSIX is under 20 MB.
- [ ] `pnpm check`, `pnpm test`, `pnpm vscode:test:integration`, `pnpm vscode:e2e`, desktop `pnpm e2e` and the mobile unit tests are green on the release commit.
- [ ] Published as a **pre-release** to the VS Code Marketplace and Open VSX (publisher and tokens are the owner's).
