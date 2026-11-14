# VS Code extension: follow-ups

Open items after the first implementation of `apps/vscode` (2026-11-14). Decision: [ADR 0029](../adr/0029-vscode-extension.md) (numbers in "Measurements").
Plan: [`../plan/vscode-extension-plan.md`](../plan/vscode-extension-plan.md). People's checks: [`../review/vscode-checklist.md`](../review/vscode-checklist.md).

Status values as in `desktop-follow-ups.md`: **done**, **rejected** (tried, measured, not kept), **open**. A performance miss against a budget of plan VS5-03
is a card here (fix in the app, or a core/protocol card under I4).

## Performance

| # | Item | Status |
|---|---|---|
| VSC-P1 | **First open of a window is not reliably within 1.5 x desktop's.** Production bundle: 402, 832 and 1364 ms against a limit of 515 ms; worker boot 94, 205 and 214 ms. The two slow runs started seconds after a rebuild, the fast one ran on settled files, so a first-use cost of freshly written files is the hypothesis; it was not isolated. To do: run the probe on a VSIX installed in a clean profile (the real first open after installing), once right after installing and once after a restart; if the slow first use is real, look at starting the worker before the first document is asked for (its idle cost was not measured) and at what the worker loads at boot (a 1.9 MB bundle and the 9 MB font pack). | open |
| VSC-P2 | **A reopen is inside the budget with no margin** (medians of five: 295, 307, 317 ms against a limit of 318 ms). 79 to 93 % of it is the webview of the new tab coming up (a new page, its own 393 KB script, React mount). Any growth of the webview bundle or of start-up work in `ui-dom` breaks it. To do: make the build fail, not only warn, when `webview/main.js` passes its 450 KB budget (393 KB today), and look at what the app does before the first paint in an embedded shell. | open |
| VSC-P3 | **Memory is measured with a noisy instrument.** The empty-window baseline moved between 721 and 999 MiB across runs, so "held after hiding" came out at 78, -302 and -321 MiB. It supports "gives back what it held", not a number. A better instrument would be the worker's own accounting plus the webview process on its own (`webContents` metrics per frame), neither of which `app.getAppMetrics()` separates. | open |
| VSC-P4 | **No per-call frame throughput numbers** (`renderPage` at scale 1 and 2, `renderTile`, `thumbnail`, `sheetWindow` against `pnpm bench:calls`) and no measurement of whether VS Code moves typed arrays to the webview by transfer or by copy. Plan VS0-03 asked for them; the first-page and scroll numbers are their end-to-end consequence. | open |
| VSC-P5 | Before hiding, VS Code holds more than desktop for the same two documents (743 to 1196 MiB against 481 and 643 MiB over an empty window): the extension host with the worker, and one webview process per tab. Not in a budget; worth knowing before a user keeps many large tabs open. | open |

## Remote, trust and platforms (need a person or another machine)

| # | Item | Status |
|---|---|---|
| VSC-R1 | **Remote windows** (Dev Container, SSH, WSL) were not run (F-VSC-23). `extensionKind ["ui","workspace"]` (D7) and the cost of moving rendered bitmaps over a network are unmeasured; the E2E uses a virtual file system, which is the `workspace.fs` path a remote window uses. Plan VS0-03 step 3 and VS4-01. | open |
| VSC-R2 | **Restricted Mode** could not be forced in any automated run (F-VSC-24; a development host and a command-line folder are trusted). Checklist A1. | open |
| VSC-R3 | **Windows and Linux** were not run: the suites, the visual baselines (macOS only, `test/e2e/visual/darwin`), path handling (spaces, accents, over 260 characters), 125 to 200 % scaling. | open |
| VSC-R4 | **Screen readers** (VoiceOver, NVDA, Orca) and the manual keyboard and High Contrast passes: checklist A2 to A6. | open |
| VSC-R5 | **Publishing** (Marketplace, Open VSX) and the licence of the extension (ADR 0001 is open; `apps/vscode/LICENSE` says all rights reserved). Owner. | open |
| VSC-R6 | **VS Code for the Web** (plan VS6, a browser extension host with a Web Worker) is not started; an owner decision after this release. | open |

## Tests and tooling

| # | Item | Status |
|---|---|---|
| VSC-T1 | The perf script's Go to key, pressed right after a document opened, did not open the popover in the first three script runs (each waited 30 s) and did in the six runs from the fourth on; the E2E key specs pass every time, and the script now waits 5 s, prints what it saw and falls back to the command. Suspected: the key lands before the webview has the keyboard. Not proven. | open |
| VSC-T2 | One run of the visual spec failed all four of its tests (a dialog never appeared) before the toast and thumbnail waits were added, and passed in each of the nine later runs (two of them wrote baselines). Its output was not kept, so the cause is unknown; the E2E harness now keeps a failing run's work folder for this reason. | open |
| VSC-T3 | **The E2E harness left a work folder of about 24 MB in the temp directory for every run** (13 were found). A passing run now removes it; a failing run keeps it and says where. | done |
| VSC-T4 | **The visual baselines had VS Code's "extensions are temporarily disabled" toast and half-drawn thumbnails baked in.** The harness now clears notifications and waits until every thumbnail has its bitmap before it takes a shot. | done |

## Observations on shared code (not changed here)

| # | Item | Status |
|---|---|---|
| VSC-S1 | A damaged `.docx` (`corrupt.docx`) shows "This file can't be opened. This file type can't be opened (docx). Open a Word, Excel or PowerPoint file." The second sentence reads as if the type were unsupported, not the file damaged. It is the shared error copy of core and ui-dom, so desktop shows the same; see `test/e2e/visual/darwin/failed-open-dark.png`. A core/i18n card, not a VS Code one. | open |
| VSC-S2 | **Seven desktop visual baselines are stale at HEAD** (F-DESK-143 to 147, 150, 151: 0.45 to 6.12 % of pixels, limit 0.4 %). The tab strip was restyled on 2026-11-12 (`8dc6745`, `e7654ea`) after the baselines were refreshed on 2026-11-08. Found by the VS Code plan's gate (I6): the desktop E2E fails identically with the plan's shared-package changes set aside. Not rewritten here (desktop is out of scope). To do on the desktop side: refresh with `node scripts/build.mjs` then `node e2e/run.mjs --spec=08-visual --update-baselines` from `apps/desktop`, and look at the images first (the failures cascade: later diffs of 5 to 6 % come from the first one). | open |
