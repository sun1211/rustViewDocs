# 0029: VS Code extension (Doc View)

- Status: accepted (2026-11-14), with the open items listed under "Not proven"
- Date: 2026-11-14
- Deciders: owner

Plan: [`../plan/vscode-extension-plan.md`](../plan/vscode-extension-plan.md). Rules: [`../vscode/convention.md`](../vscode/convention.md).
Checks that need a person: [`../review/vscode-checklist.md`](../review/vscode-checklist.md).

## Context

ViewDocs is a view-only viewer with its engine, core and screens already shared by desktop and mobile. VS Code is another shell: people keep Word,
Excel, PowerPoint and PDF files in the same folders as their code, and the editor already provides tabs, splits, Open With, recents, remote access,
file watching, settings and keybindings. A viewer that lives inside VS Code gets all of that and adds only the document.

Three constraints shape it:

- **The extension host thread is shared by every extension.** A parse that takes ten seconds, or a hostile file that exhausts memory, would freeze or
  kill all of them. Convention §0.4 already says untrusted bytes run only in the engine; here that means a worker, not the host thread.
- **The screens must be reused, not ported** (convention §0.1). They are in `@viewdocs/ui-dom` and run in a webview unchanged, except for what the
  window owns (home, tabs, open button, drop zone, theme choice), which an *embedded* shell leaves to the host.
- **A custom read-only editor is VS Code's own contract** for "show this file type": no save, no dirty state, nothing that could write the file.

## Decision

The extension is **Doc View**, id **`DocView`**, publisher `DocViewer` (the Marketplace publisher; full id `DocViewer.DocView`), in `apps/vscode`. D1 to D12 are the plan's decisions (§5.2); the third
column says what showed them to hold.

| # | Decision | Shown by |
|---|---|---|
| D1 | A `CustomReadonlyEditorProvider`, view types `docViewer.document` (default for binary formats) and `docViewer.preview` (option for text formats) | integration `02-editors`; E2E `01-open` |
| D2 | The engine runs in a `worker_threads` Worker of the extension host: heap cap, `terminate()` for a hang, `error`/`exit` for a crash. One per window, started on the first open, stopped after the idle time. The `child_process.fork` fallback was **not needed** | E2E `07-lifecycle` (exit, hang and out-of-memory on purpose; VS Code answers throughout), integration `04-engine` |
| D3 | One core `ViewerService` per editor tab, all in the one worker, sharing the engine, the font pack and the settings store | unit `sessions` (documents, dialogs and failures stay separate); E2E `07-lifecycle` (a split makes two sessions of one file; closing one leaves the other) |
| D4 | The host relays protocol frames between the webview and the session's `MessagePort` without decoding them; the worker validates with zod | unit `relay`, `post-message-transport` |
| D5 | The host reads bytes with `workspace.fs` (`stat` first, `readFile` after), transfers the buffer; the worker never opens a path | unit `file-gateway`; integration `01-files-and-logs` (hash and mtime unchanged); E2E `10` (virtual file system) |
| D6 | `ui-dom`'s `ViewerRoot` in an embedded shell: additive `HostBridge` fields, theme, commands, restored page and host-owned keys from the host | `packages/ui-dom/test/embedded.test.tsx` (F-UI-21); `webview/page.test.tsx` |
| D7 | `extensionKind ["ui", "workspace"]` | manifest test only. **Not measured** over a real remote window (see "Not proven") |
| D8 | Binary formats `priority: "default"`; text-like formats `priority: "option"` plus "Open Preview to the Side" | unit `manifest`; E2E `01-open` |
| D9 | View preferences stay in core's `SettingsService` under `globalStorageUri`; `contributes.configuration` holds only shell behaviour | unit `registry-context-config`; E2E `08-workbench` |
| D10 | Password, large-file, warnings and link-confirm dialogs are ui-dom's, inside the webview | E2E `06-dialogs`; the visual baselines show the dialog in the VS Code theme |
| D11 | `retainContextWhenHidden: true` plus ui-dom's memory release when hidden (ADR 0027) | unit `watchdog-and-memory` (the policy: hidden 30 s, window blurred 60 s, idle stop); `scripts/perf.mjs` (see Measurements) |
| D12 | `untrustedWorkspaces: { supported: true }`, `virtualWorkspaces: true` | unit `manifest`; E2E `10`. Restricted Mode itself **not proven** |

### Isolation contract (plan §3), as it came out

- **I1/I2:** the extension is `apps/vscode/**`; `apps/desktop` and `apps/mobile` are untouched. Four desktop helpers were **ported** with the header
  `Ported from apps/desktop/src/<path> @ <commit>` and their own tests: `masked-viewer`, `restart-policy`, `yield-policy`, `platform`.
- **I3 (shared packages, additive only):** `packages/ui-dom` (the embedded shell: optional `HostBridge` fields, `embedded` logic and states, the capture-phase
  key claim, `restorePage`; new strings in `packages/i18n/catalogs/en/ui.json`), and `packages/core/src/features/search/merge.ts`
  (`mergeSearchResponses`, F-SEARCH-25, so a search across tabs ranks as one index would). No signature changed and no behaviour changed for an existing caller.
- **I5 (shared infra, append-only):** root `package.json` (`vscode:*` scripts; `apps/vscode` appended to `typecheck`), `.dependency-cruiser.cjs` (rules scoped to
  `^apps/vscode`), `vitest.config.ts` (the `vscode` alias), `eslint.config.js`, `pnpm-lock.yaml`.

### Boundaries and checks

Seven dependency-cruiser rules (`vscode-api-only-in-host`, `vscode-host-never-parses`, `vscode-webview-no-node`, `vscode-webview-no-node-builtins`,
`vscode-shared-is-plain`, `vscode-shared-no-node-builtins`, `vscode-engine-no-ui`) keep the three runtimes apart. The test hooks (`DOCVIEWER_E2E*`) are inert
unless `DOCVIEWER_E2E=1`.

### New dependencies (all development-time; the VSIX bundles everything it runs, `dependencies: false`)

| Package | Version | Licence | Use |
|---|---|---|---|
| `@types/vscode` | 1.101.0 (pinned to `engines.vscode`) | MIT | types of the API |
| `@vscode/vsce` | 4.1.1 | MIT | packaging (`createVSIX`) |
| `@vscode/test-cli` | 0.0.15 | MIT | integration test runner |
| `@vscode/test-electron` | 3.1.0 | MIT | finds, downloads and starts VS Code; installs the VSIX in a profile |
| `pixelmatch` | 8.0.0 | ISC | visual baseline comparison |
| `pngjs` | 7.0.0 | MIT | PNG decode and encode for the baselines |
| `playwright-core` | 1.64.1 | Apache-2.0 | drives the real VS Code (`_electron`), as the desktop E2E does |
| `esbuild` | 0.28.2 | MIT | the three bundles (already used by desktop) |

`engines.vscode` is `^1.101.0` (Q1). The font pack's licences ship in `dist/fonts/licenses` with `ATTRIBUTION.md`. The extension's own licence follows the
project's, which is still undecided (ADR 0001): `apps/vscode/LICENSE` says "All rights reserved" for the pre-release, and a Marketplace listing needs the real licence first.

## Findings that were not in the plan

- **VS Code carries webview messages as JSON.** An `undefined` inside an array arrives as `null`, so answering the password dialog with
  Cancel (an `undefined` password) reached the worker as `null` and did nothing. The worker's edge now restores `null` arguments of a request to
  `undefined` (`restoreUndefinedArguments`, unit-tested). Any new field must survive JSON: no `NaN`, `Infinity`, `Map` or class instance.
- **Q7 (a second prompt on external links):** `env.openExternal` shows no extra VS Code prompt in the tested version, so the user sees core's
  confirmation once (the "keep both" recommendation never came into play). Checked on VS Code 1.146.0 only.
- **Keys VS Code forwards also fire VS Code's own binding** unless the viewer claims them in the capture phase. The viewer now claims every key it acts on,
  and `09-keys` checks that each shortcut acts exactly once. Full screen for the slide show is
  `workbench.action.toggleZenMode`; the E2E recognises it by the `nostatusbar` and `fullscreen` classes it puts on the workbench, and leaving restores the layout.
- **A development host and a command-line folder are trusted**, so Restricted Mode cannot be forced by any suite here.
- **Hostile corpus (VS4-04).** Typed error: a zip bomb, XML nested a hundred thousand deep, a design file of noise, an empty file, a truncated file. Best-effort document: an entity
  bomb, twenty thousand zip entries, a relationship that climbs out of the package, a cell far past the grid, a PDF whose page tree contains itself. In every case other VS Code commands were answered within
  about 100 ms during the open, and a normal document opened afterwards.

## Measurements

All on one machine: macOS (Darwin 27.2, arm64), VS Code 1.146.0, the window set to 1700 x 950, `scripts/perf.mjs` against the desktop probe's own
fixtures (a 3000-paragraph Word file of 177 pages, a 200,000-row sheet; identical bytes).

Procedure (`scripts/perf.mjs`, run on the production bundles: the webview is minified, 393 KB against 1543 KB in the development build):
activation; the first document of a window (the worker starts); the same document closed and opened again five times (median); a scroll of the whole
document and of its first 50 pages in 40 animation frames; the 200,000-row sheet and a jump to row 199,990; then both documents open and scrolled and every
ViewDocs tab hidden for 40 s, and what the whole VS Code process tree holds over an **empty window of the same age** (an empty window is 1.2 to 1.4 GB in its
first minute and about 0.7 to 1.0 GB after 40 s, so a baseline taken at start says nothing). The desktop side is the same procedure on the same fixtures in the
same session (an ad-hoc script modelled on `apps/desktop/e2e/perf.mjs` and `soak.mjs`, not kept in the repository).

| What | Desktop (same session) | VS Code, production bundle | Budget (plan VS5-03) |
|---|---|---|---|
| Activation, no document | n/a | 3 ms inside the extension in every production run (2 to 17 ms across all runs); **30 ms for the whole activation** (reading and compiling the bundle included; one run of `[F-VSC-04]`, which asserts under 100 ms) | under 100 ms: **met** |
| Worker boot (spawn to `ready`) | n/a (started with the app) | 94, 205, 214 ms | none |
| First page, first document of the window | 319, 343, 344 ms | 402, 832, 1364 ms | within 1.5 x desktop (515 ms): **met once, missed twice** |
| First page, document closed and opened again | 212 ms (median of 5; 203 to 259) | 295, 307, 317 ms (median of 5 each; single opens 249 to 509) | within 1.5 x desktop (318 ms): **met, with almost no margin** |
| Of that, until the viewer app is on screen (webview) | n/a | 243, 242, 295 ms on a reopen; 355 to 588 ms on the first open | none |
| Scroll through all 177 pages, slowest frame | 19, 20 ms | 18 to 24 ms | none |
| Sheet of 200,000 rows, to the grid | 1345, 1311 ms | 1071 to 1470 ms | none |
| Jump to row 199,990 | 76, 57 ms | 47, 49, 102 ms | none |
| Held over an empty window of the same age, both documents open | 481, 643 MiB | 743 to 1196 MiB | none |
| **Held after every tab is hidden for 40 s** | 90, 135 MiB | 78, below 0 (-302), below 0 (-321) MiB | at or below desktop: **met in these runs** |

Reading these numbers:

- **The first open is not reliably within budget.** The two slow runs (832 and 1364 ms, worker boot 205 and 214 ms) started seconds after the bundles were
  rebuilt; the same bundle on settled files gave 402 ms and a 94 ms boot. Earlier runs on the development bundle gave 418 to 677 ms. A first use of freshly
  written files is a hypothesis; it was **not isolated**. A person's first open after installing the extension is such a first use. Open item.
- **The reopen is inside the budget by a hair** (a limit of 318 ms against medians of 295 to 317 ms). The webview, a new page with its own bundle for every tab,
  is 79 to 93 % of it (242 to 295 ms); desktop pays none of that on a reopen. The minified bundle is faster than the development one (single reopens of about
  350 ms against medians of five of about 305 ms; not the same statistic, so the gain is indicative). Open item: any growth of the webview bundle or of the page's start-up work will break this budget.
- **Memory after hiding is at or below desktop's, but the measurement is noisy.** The empty-window baseline itself moved between 721 and 999 MiB across runs, which
  is why the figure goes below zero: macOS compresses memory of a window that has been idle. Read it as "the extension gives back what it held", not as a precise
  number. Before hiding VS Code holds more than desktop (one more process tree: extension host with the worker, and a webview per tab). The worker's own accounting
  after the hide: render caches 63 MiB to 0, pictures 0, JS heap about 80 MiB unchanged.
- **Scrolling and the sheet are on a par with desktop**; the jump is a fraction of a frame budget. The same fixtures measured on an earlier day for
  `docs/issue/desktop-performance.md` (238 ms first page, 798 ms grid) were faster than any desktop run here, so absolute numbers depend on the day: only same-session
  comparisons are used above.
- Each figure is one launch of VS Code; the ranges are launches. Three production runs and six development runs were made in all (three development runs ended
  early on a script defect, fixed).

## Not proven (kept visible on purpose)

- **Remote windows (F-VSC-23, D7).** No Dev Container, SSH or WSL window was available. The E2E opens every kind from a virtual file system, which is the
  `workspace.fs` path a remote window uses, but `extensionKind ["ui","workspace"]` and the cost of moving rendered bitmaps over a network are **unmeasured**.
- **Restricted Mode (F-VSC-24).** See above; checklist A1.
- **Windows and Linux.** Nothing was run there. Visual baselines exist for macOS only (`test/e2e/visual/darwin`); the procedure for the others is
  `pnpm vscode:e2e --spec=11 --update-baselines` on that system, and looking at the images.
- **Screen readers** (VoiceOver, NVDA, Orca) and the manual keyboard and High Contrast passes are checklist rows A2 to A6.
- **Spikes as separate throwaway projects.** The plan's VS0-02 to VS0-04 were not run as isolated spikes: each question was answered by building the
  real path and its tests. In particular there are **no per-call frame throughput numbers** (`renderPage` at scale 1 and 2, `renderTile`, `thumbnail`,
  `sheetWindow` against `pnpm bench:calls`); the first-page and scroll numbers above are the end-to-end consequence.
- **VS Code for the Web (VS6)** is not started: the owner decides after this release.
- **Publishing** to the VS Code Marketplace and Open VSX is the owner's (publisher account and tokens).

## Consequences

- A person reads Office files without leaving VS Code, with the same engine, limits, dialogs and search as desktop. Nothing is written, nothing leaves the machine.
- One more shell to keep green: every change to `ui-dom`, `core` or the protocol now has three consumers, and the desktop E2E, the mobile unit tests and
  the VS Code suites run at each gate (plan I6).
- The embedded shell is a contract with the host (`HostBridge`); a field added there must stay optional.
- The memory policy, the restart policy and the watchdog have their own copies of numbers (30 s hidden, 60 s blurred, 0/500/2000 ms back-off, five-second pings);
  they are settings or constants in one place each and are covered by unit tests.

## Compliance

`pnpm check` (typecheck, lint, the seven boundary rules, comments, trace) and `pnpm test`; `pnpm vscode:test:integration` and `pnpm vscode:e2e` in a real VS Code;
`pnpm vscode:perf` for the budgets; `pnpm vscode:package` installs the VSIX into a clean profile and opens every kind; the manual rows in
`docs/review/vscode-checklist.md` before a release.
