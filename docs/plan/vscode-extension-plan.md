# Plan: ViewDocs for Visual Studio Code (`apps/vscode`)

Status: **Implemented in `apps/vscode` on 2026-11-14 (phases VS0 to VS5); VS6 not started (owner decision); checks that need a person are open** (written
2026-11-13). Card ids are `VS<phase>-<nn>`; feature ids are `F-VSC-<nn>`. What is built, what was measured and what is not: §11.2, §12 and
[ADR 0029](../adr/0029-vscode-extension.md); the human checks are in [`../review/vscode-checklist.md`](../review/vscode-checklist.md).

> **Names as built.** The owner named the extension **Doc View**, with id **`DocView`** and publisher **`DocViewer`** (full id `DocViewer.DocView`), not "ViewDocs" / `viewdocs.viewdocs`
> (Q2). Wherever the cards below say `viewdocs.*` read `docViewer.*`: view types `docViewer.document` and `docViewer.preview`, commands, settings
> (`docViewer.theme`, `docViewer.engine.*`) and context keys. Palette titles read `Doc View: …`, the Output channel is "Doc View", the VSIX is
> `DocView-<version>.vsix`, the root scripts are `pnpm vscode:*`. The icon is `docs/design/icon.svg`. The cards are left as written. History of the names, all on 2026-11-14: the display name was first "Doc Viewer" and the id `DocViewer`; the Marketplace
> required the manifest publisher to equal the publisher id it is published under (`DocViewer`), and refused the display name "Doc Viewer" as too similar to the existing "Docx Viewer", so the
> display name became "Doc View" and the extension id `DocView`.

Inputs: the GitExt VS Code extension (`gitextension/apps/vscode`, its plan `gitextension/docs/plan/03-vscode/` and
GitExt ADR 0018), cited as `$GITEXT`; [`architect.md`](../architect.md) §1, §4.4, §4.5, §6.1, §6.5, §7, §10, §11;
[`convention.md`](../convention.md) §0, §5, §6, §7.1, §8, §11, §13, §15, §17; [ADR 0020](../adr/0020-desktop-process-model.md)
(desktop process model), [ADR 0027](../adr/0027-memory-release-and-protocol-v3.md) (memory release, protocol v3);
[`desktop-app-plan.md`](desktop-app-plan.md) (the UI layers this plan reuses); [`../desktop/convention.md`](../desktop/convention.md).

Scope: **view only**, as everywhere in ViewDocs. The extension opens Word, Excel, PowerPoint, PDF, VectorCraft and design
(FigCraft, Figma `.fig`) files inside VS Code, shows them, searches them and lets the user read them. There is no edit,
save, export or "save over the source" path, and the extension never writes a document file.

> **Trace note.** `pnpm check:trace` turns every row whose **first** column is an `F-…` id in any `docs/plan/*.md` into a
> required test. This plan therefore lists its planned ids in the **second** column of card-keyed tables (§11). When a card
> lands, its row is added to the "Built" table of §11.2 with the id in the first column, in the same commit as its tests.

---

## 1. Why

ViewDocs already has all its logic outside any shell:

- `@viewdocs/core` (the `ViewerApi` facade, `createViewer`, limits, link policy, search, settings),
- `@viewdocs/engine-ts` (the only parser; pure TypeScript, runs on Node, browsers and Hermes),
- `@viewdocs/node` (read-only file source, key-value store, log sink, font pack reader),
- `@viewdocs/protocol` (zod-validated RPC over any `Transport`), `@viewdocs/react` (hooks), `@viewdocs/ui-dom`
  (every screen of the design system).

The desktop app is one shell around them (ADR 0020). Developers read specs, reports, decks, sheets and PDFs that sit in
their repositories. Today VS Code shows "The file is not displayed in the text editor because it is either binary or
uses an unsupported text encoding" for a `.docx`, `.xlsx`, `.pptx` or `.fig`. A VS Code extension is **another app
shell**, exactly as `$GITEXT` is for GitExt:

- The VS Code **extension host is a Node process**: it can run core, the engine and the Node adapters, the same way the
  Electron utility process does. Because documents are hostile, the engine runs in a **worker thread** of the extension
  host, never on the extension host's own thread (§5.2 D2).
- A VS Code **webview** is a sandboxed browser page: it runs `@viewdocs/ui-dom` and talks to the engine through
  `@viewdocs/protocol` over a `postMessage` transport, the same way the desktop renderer talks over a `MessagePort`.
- A **custom read-only editor** (`CustomReadonlyEditorProvider`) is VS Code's own way to say "this extension shows files
  of these types". VS Code then owns tabs, splits, "Open With…", recents, the explorer, file watching and remote access.

## 2. Goal and non-goals

**Goal.** An extension, `apps/vscode`, that opens every openable format of [`SUPPORTED_FORMATS`](../../packages/core/src/formats/support.ts)
in a VS Code editor tab with the same viewer the desktop app shows (paged Word/PDF view, sheet grid, slides and slide
show, vector and design canvases, search, outline, thumbnails, zoom, go-to, properties, copy), on Windows, macOS, Linux
and in remote windows (SSH, WSL, Dev Containers).

**Non-goals.**

- No new viewer logic in the app. Everything that is not VS Code glue comes from core and ui-dom (convention §0.1).
- No change in what the desktop and mobile apps do (the isolation contract, §3).
- No editing, saving or export (convention §0.3). No text-editor integration that writes (no "convert to Markdown").
- No home screen, document tabs, recents list or file drop zone **inside** the webview: VS Code provides tabs, the
  explorer, "Open Recent" and drag-to-editor.
- No VS Code for the Web (vscode.dev, github.dev) in v1. It is feasible later because the engine runs in browsers; it is
  tracked as VS6 (deferred, §8).
- No telemetry, no network, no accounts (architect §2.1 #4).

## 3. Isolation contract (every VS card obeys it)

`$GITEXT` forbade any change to shared packages because its desktop renderer was not shared. ViewDocs is different: the
screens already live in `@viewdocs/ui-dom` and **must** be reused (convention §0.1), so a few **additive** changes to
shared packages are allowed, each in its own card with its own tests.

| # | Rule |
|---|---|
| I1 | **New code lives in `apps/vscode/**`.** Other files a VS card may add: this plan, `docs/adr/0029-vscode-extension.md`, `docs/vscode/convention.md`, `docs/review/vscode-checklist.md`. |
| I2 | **`apps/desktop/**` and `apps/mobile/**` are never edited.** A desktop helper the extension also needs (`masked-viewer.ts`, `restart-policy.ts`, `yield-policy.ts`, `platform.ts`) is **ported** (rule `apps-are-independent`), with the header `// Ported from apps/desktop/src/<path> @ <commit>; keep behaviour in step.` and its own tests. |
| I3 | **Shared packages change only additively** and only in cards marked **SHARED** (today: VS2-01 in `ui-dom`; VS3-09 may add one core function). Additive means: new optional fields, new exports, no signature change, no behaviour change for existing callers. Each SHARED card adds tests in the package and re-runs the desktop E2E suite (`pnpm e2e`) and the mobile unit tests unchanged. |
| I4 | **A missing core capability is not worked around in the app.** If the extension needs new viewer behaviour, the card stops and a core card is written (in the plan that owns that area), additive, with `F-…` ids. VS Code glue (URI mapping, webview wiring, commands) stays in the app. |
| I5 | **Shared infra is append-only:** root `package.json` (new `vscode:*` scripts; `apps/vscode` appended to the `typecheck` list), `.dependency-cruiser.cjs` (new rules scoped to `^apps/vscode`), root `vitest.config.ts` (one `vscode` alias), `pnpm-lock.yaml` (regenerated). No existing rule, script or setting changes meaning. |
| I6 | **Every phase gate** runs `pnpm check`, `pnpm test`, `pnpm e2e` (desktop) and the mobile unit tests, and they are green with no baseline rewritten. |

## 4. Guiding principles

| # | Principle |
|---|---|
| G1 | **VS Code owns the window, ViewDocs owns the document.** Tabs, splits, explorer, "Open With…", recents, file watching, remote access, keybinding UI, settings UI, output logs are VS Code's. The page, sheet, slide and canvas views, dialogs and notifications of a document are ui-dom's, inside the webview. |
| G2 | **Hostile bytes never run on the extension host thread.** The host reads bytes and passes them on; only the engine worker parses (convention §0.4). A hung or crashing document costs the worker, not VS Code's extension host (which runs every other extension). |
| G3 | **Same core, same safety.** Limits (`limitsFor("desktop")`), the large-file and password dialogs, the link policy and confirmation, and redacted logs come from core unchanged. |
| G4 | **One worker, one session per editor.** One engine worker per VS Code window; each open editor tab is a **session** with its own `ViewerService` (sharing the engine, font pack and settings store). Closing the tab closes the session and frees its document. |
| G5 | **Commands are the API.** Every action reachable from a menu, keybinding or the palette is a `viewdocs.*` command routed to the active editor's webview, so it behaves the same everywhere and is testable from the integration harness. |
| G6 | **The webview never sees a path or URI.** File ids crossing into the webview are per-session tokens (port of `masked-viewer.ts`), exactly as in the desktop renderer (desktop convention rule 2). |
| G7 | **House rules unchanged:** no `null`, no `any`, no `console.*`, no TS `enum`, named exports (VS Code's `activate`/`deactivate` are named exports already), `.js` relative imports, JSDoc on exports, inline step comments (§7.1), no inline conditions in JSX (§8). |

## 5. Target architecture

### 5.1 Picture

```
VS Code window
┌───────────────────────────────────────────────────────────────────────────────────────────────┐
│ Explorer: report.docx  budget.xlsx  deck.pptx  spec.pdf  logo.fig     (right click: Open With ViewDocs)
│ Editor tab "budget.xlsx"  ── custom editor "viewdocs.document" ── webview (ui-dom, embedded shell)
│ Editor tab "deck.pptx"    ── another webview, another session
│ Command palette: ViewDocs: Find / Go to Page / Zoom In / Start Slide Show / Properties / Show Logs …
│ Output: "ViewDocs" (LogOutputChannel, redacted)                                                │
└───────────────────────────────────────────────────────────────────────────────────────────────┘
      ▲ vscode API                                   ▲ webview.postMessage (protocol frames + control)
┌─────┴──────────────────────────────────────────────┴───────────────────────────────────────────┐
│ Extension host (Node, VS Code's)          apps/vscode/src/host                                 │
│  extension.ts → ExtensionHost (composition root, disposables)                                  │
│  editor/     ViewDocsEditorProvider (CustomReadonlyEditorProvider), session registry, serializer│
│  engine/     EngineSupervisor: start worker lazily, restart policy, watchdog, idle stop,       │
│              relay of protocol frames webview ⇄ worker (opaque, not decoded)                    │
│  files/      FileGateway: vscode.workspace.fs stat/readFile (any scheme), file watchers        │
│  workbench/  commands, context keys, menus, configuration bridge, links, clipboard, logs, theme│
│  webview/    HTML + CSP builder, nonce, initial state                                          │
└──────────────────────────────────────┬──────────────────────────────────────────────────────────┘
                                       │ worker_threads MessagePort (structured clone, ArrayBuffer transfer)
┌──────────────────────────────────────┴──────────────────────────────────────────────────────────┐
│ Engine worker (worker_threads, resourceLimits)   apps/vscode/src/engine                         │
│  createTsEngine + readFontPack (once) · per session: createViewer → maskViewer → serveViewer      │
│  HostFileSource (bytes from the host) · NodeKeyValueStore (globalStorage/settings.json)           │
│  clipboard / launcher / log → messages to the host                                                │
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
         @viewdocs/core · @viewdocs/engine-ts · @viewdocs/node · @viewdocs/protocol (public exports only)
```

### 5.2 Decisions

| # | Decision | Recommendation | Why | Confirmed by |
|---|---|---|---|---|
| D1 | Surface | **`CustomReadonlyEditorProvider`**, view type `viewdocs.document` | VS Code's own contract for "show this file type"; read-only by API (no save, no dirty state) | VS0-02 |
| D2 | Where the engine runs | **A `worker_threads` Worker of the extension host**, with `resourceLimits` (heap cap). One per window, started on first open, stopped after idle | The extension host thread is shared by every extension: a long parse there freezes them all. A worker gives a heap cap, `terminate()` for a hang, and an `error`/`exit` event for a crash. Fallback if the spike fails: `child_process.fork` with `ELECTRON_RUN_AS_NODE=1` (what `$GITEXT` uses for askpass) | VS0-02 |
| D3 | Sessions | **One `ViewerService` per editor tab**, all in the one worker, sharing the engine, the font pack and the settings store | The facade has one active document and one dialog queue; a tab must not see another tab's password dialog or failure. Sharing the engine keeps memory near desktop. Fallback: a scoped facade over one viewer (needs a core card, I4) | VS0-02 |
| D4 | Frame path | Host **relays** protocol frames between the webview and a per-session worker `MessagePort` **without decoding** them; the worker's `serveViewer` validates every request with zod (as in desktop) | The host stays dumb and fast; validation stays in one place | VS0-03 |
| D5 | File access | The host reads bytes with **`vscode.workspace.fs`** (works for `file:`, remote and virtual file systems), checks size first, transfers the `ArrayBuffer` to the worker. The worker never opens a path | One code path for local, remote and virtual workspaces; read-only by construction | VS0-02 |
| D6 | UI | **`@viewdocs/ui-dom`'s `ViewerRoot` in an "embedded" shell** (VS2-01, additive): no home, no document tabs, no open button, no drop zone, no in-app theme choice; theme and commands come from the host | Reuse, not port (convention §0.1); VS Code owns window concerns (G1) | VS2-01 |
| D7 | Extension kind | **`["ui", "workspace"]`** (prefer the local UI side) | In a remote window, rendered bitmaps (MBs per page) would otherwise cross the network on every scroll; the document bytes cross once through `workspace.fs`. Local fonts are available. Re-decided by measurement | VS0-03 |
| D8 | Text formats | Binary formats get `priority: "default"`; text formats (`txt`, `md`, `html`, `htm`, `csv`, `tsv`, `rtf`, the JSON-based `vectorcraft`, `drawcraft`, `figcraft`) get `priority: "option"` plus a "Open Preview to the Side" command | VS Code's text editor must stay the default for files people edit as text | VS2-05 |
| D9 | Settings | Core's `SettingsService` (in `settings.json` under `context.globalStorageUri`) stays the source of truth for view preferences. `contributes.configuration` holds only shell behaviour (theme following, engine memory cap, text-format behaviour) | Nothing is stored in two places (same rule as `$GITEXT` D3) | VS3-05 |
| D10 | Dialogs | Password, large-file, warnings, link-confirm dialogs are **ui-dom's, inside the webview** | One code path and the design system's look; a native modal would need the host to decode frames (breaks D4). Revisit only if the spike finds focus problems | VS0-04 |
| D11 | Webview lifetime | `retainContextWhenHidden: true`, plus ui-dom's existing memory release when hidden (ADR 0027) | A reload on every tab switch would re-render pages and lose the scroll position; ADR 0027 already gives memory back when hidden | VS0-04 |
| D12 | Workspace trust | `untrustedWorkspaces: { supported: true }`, `virtualWorkspaces: true` | The viewer executes nothing from the workspace and writes nothing (architect §10) | VS4-02 |

### 5.3 Package layout

```
apps/vscode/
├── package.json             ← extension manifest + workspace package "@viewdocs/vscode" (private)
├── tsconfig.json            ← references core, engine-ts, node, protocol, react, ui-dom, tokens, i18n
├── scripts/
│   ├── build.mjs            ← esbuild: host (cjs), engine worker (cjs), webview (iife + css); copies the font pack
│   ├── package.mjs          ← build, package README, `vsce package`
│   └── run-e2e.mjs          ← downloads VS Code (@vscode/test-electron) and runs the Playwright specs
├── .vscodeignore  README.md  CHANGELOG.md  LICENSE  media/viewdocs.png  media/viewdocs.svg
├── src/
│   ├── extension.ts         ← activate / deactivate only
│   ├── host/                ← may import vscode, node:*, core (types, formats), protocol (types); never engine-ts or node pkg
│   │   ├── extension-host.ts
│   │   ├── editor/          ← editor-provider.ts, session-registry.ts, webview-html.ts
│   │   ├── engine/          ← engine-supervisor.ts, restart-policy.ts (ported), watchdog.ts, relay.ts
│   │   ├── files/           ← file-gateway.ts, file-watch.ts
│   │   └── workbench/       ← commands.ts, context-keys.ts, configuration.ts, links.ts, clipboard.ts, log-channel.ts, theme.ts
│   ├── engine/              ← worker entry; may import core, engine-ts, @viewdocs/node, protocol; never vscode
│   │   ├── worker.ts  sessions.ts  host-file-source.ts  masked-viewer.ts (ported)  platform.ts  yield-policy.ts (ported)
│   ├── shared/              ← message types and pure helpers (no vscode, no node:*, no React, no DOM)
│   │   ├── messages.ts      ← host ⇄ worker, host ⇄ webview control messages
│   │   └── post-message-transport.ts
│   └── webview/             ← browser side; may import ui-dom, react, protocol, tokens, i18n; never vscode, node, engine
│       ├── index.tsx  host-bridge.ts  theme-bridge.ts  view-state.ts  vscode-api.ts
└── test/
    ├── support/             ← vscode-fake.ts (in-memory `vscode` module), fixture paths
    ├── unit/                ← vitest (Node): host logic, worker sessions with the fake engine, shared helpers
    ├── webview/             ← vitest + jsdom: host bridge, theme bridge, embedded app over an in-process pair
    ├── integration/         ← @vscode/test-cli + @vscode/test-electron: real VS Code, fixture workspace
    └── e2e/                 ← Playwright `_electron` over the downloaded VS Code; specs `NN-area.spec.mjs`
```

Boundary rules appended to `.dependency-cruiser.cjs` (VS0-05):

| Rule | From | Must not import |
|---|---|---|
| `vscode-api-only-in-host` | `^apps/vscode/src/(?!host/|extension\.ts)` | the `vscode` module |
| `vscode-host-never-parses` | `^apps/vscode/src/(host|shared|webview)` and `extension.ts` | `^packages/(engine-ts|node)/` |
| `vscode-webview-no-node` | `^apps/vscode/src/webview` | Node built-ins, `src/host`, `src/engine` |
| `vscode-shared-is-plain` | `^apps/vscode/src/shared` | `vscode`, Node built-ins, `react`, `src/(host|engine|webview)` |
| `vscode-engine-no-ui` | `^apps/vscode/src/engine` | `vscode`, `react`, `^packages/(ui-dom|react)/` |

### 5.4 Key mechanisms

- **Open.** VS Code calls `openCustomDocument(uri)` → the provider creates a `ViewDocsDocument` (URI only, no bytes) →
  `resolveCustomEditor(document, panel)` → the session registry creates a session id, the supervisor asks the worker for a
  session (`{ type: "session-open", sessionId, port, file: { id: token, name, size } }`) → the worker creates the session's
  viewer and calls `viewer.openFiles([file])` → the viewer's `FileSource.read` asks the host for the bytes → the host reads
  them with `workspace.fs.readFile` and transfers the buffer. The large-file dialog (soft limit) and the hard-limit refusal
  happen in core before any read, because `describe` gives the size from `workspace.fs.stat`.
- **Frames.** Host: `webview.onDidReceiveMessage` → if it is a protocol frame (`isFrame`), `port.postMessage(frame)`;
  `port.on("message")` → `webview.postMessage(frame)`. Anything else on the webview channel is either a typed control
  message (`ready`, `set-title`, `fullscreen`, `reopen-as-text`, `restart-engine`) or ignored. Bitmaps (typed arrays) are
  transferred, not copied, on the worker side; the VS0-03 spike measures the webview leg.
- **Commands into the webview.** `viewdocs.find`, `viewdocs.zoomIn`, … → the registry finds the active session's panel →
  `panel.webview.postMessage({ control: "command", command })` → the webview's host bridge hands the ui-dom `Command` to
  the app (new optional `HostBridge.onCommand`, VS2-01).
- **Clipboard and links.** The session viewer's `Clipboard.writeText` and `LinkLauncher.open` post `{ type: "clipboard" }`
  / `{ type: "open-url" }` to the host, which calls `vscode.env.clipboard.writeText` / `vscode.env.openExternal`. The URL
  reaching the host is a `SafeUrl` that already passed core's policy and the user's confirmation.
- **File changes.** `FileSource.watch` in the worker asks the host for a watch; the host uses
  `workspace.createFileSystemWatcher(new RelativePattern(dir, base))` and forwards change and delete events; core raises
  its change notice (F-VIEWER-15) and ui-dom shows the Reload banner.
- **Theme.** The webview reads VS Code's `body` class (`vscode-light`, `vscode-dark`, `vscode-high-contrast`,
  `vscode-high-contrast-light`) with a `MutationObserver` and passes `theme` to the embedded shell (VS2-01). The design
  tokens stay ViewDocs's; only light/dark (and high-contrast outlines) follow VS Code. Setting `viewdocs.theme` can pin it.
- **Memory.** Hidden webviews release their bitmaps (ui-dom's `useMemoryRelease`). The host sends
  `{ type: "release-memory", level: "background" }` to the worker when the VS Code window loses focus for a while and
  `"suspend"` when no ViewDocs editor is visible; with no session open for `viewdocs.engine.idleStopSeconds` (default
  300) the worker is terminated.
- **Crash and hang.** Worker `exit`/`error` (including `ERR_WORKER_OUT_OF_MEMORY`) → every session is marked gone → each
  webview shows `EngineStoppedState` with "Restart engine" → the restart policy (ported) decides; a restart reopens the
  documents of the open tabs. A watchdog pings the worker while requests are in flight; no answer for
  `viewdocs.engine.hangTimeoutSeconds` (default 30) → `terminate()` → same path.

## 6. Feature parity map (desktop feature → VS Code surface → card)

| Desktop feature (desktop plan id) | In VS Code | Card |
|---|---|---|
| Home, drop zone, open button (F-DESK-01..03) | Explorer, `Open With…`, drag a file onto the editor area, `ViewDocs: Open File…` | VS2-05, VS3-01 |
| Routing by content (F-DESK-04, 05) | Core detection inside the worker; the custom editor is chosen by extension, the viewer by content | VS1-02 |
| Window title (F-DESK-06) | Tab title is the file name (VS Code); `setTitle` ignored | VS2-03 |
| Several documents, tabs (F-DESK-07, F-UI-14) | VS Code editor tabs, one session each | VS2-04 |
| Recent files (F-DESK-09, 10) | VS Code "Open Recent"; core recents unused (embedded shell hides them) | VS2-01 |
| Clear error per problem (F-DESK-11) | ui-dom error state, plus "Reopen with Text Editor" | VS2-06 |
| Engine crash recovery (F-DESK-12) | Worker restart policy, `EngineStoppedState` | VS1-03, VS2-06 |
| File changed on disk (F-DESK-13) | Workspace file watcher → core notice → Reload banner | VS3-06 |
| Full screen (F-DESK-14) | Zen mode / `workbench.action.toggleFullScreen` (spike VS0-04) | VS3-07 |
| Application menu (F-DESK-15) | Command palette, editor title and explorer context menus | VS3-01, VS3-03 |
| Settings persist (F-DESK-16) | `settings.json` in `globalStorageUri` + `contributes.configuration` | VS3-05 |
| Command line open (F-DESK-17) | `code report.docx` opens the custom editor (VS Code) | VS2-05 |
| Soft and hard limits (F-DESK-18, 19) | Core dialogs and refusal, size from `workspace.fs.stat` | VS1-04 |
| Word, PDF paged view, thumbnails, go-to, search, zoom (F-DESK-20..28 and the rest of the desktop table) | ui-dom screens unchanged inside the webview | VS2-03 |
| Sheets, slides, slide show, vector, design screens | ui-dom screens unchanged; slide show uses the full-screen mapping | VS2-03, VS3-07 |
| Command palette and content search (F-SEARCH, ADR 0025) | ui-dom palette inside the webview for its own document; "Search Open Documents" across tabs | VS2-03, VS3-09 |
| Keyboard shortcuts (F-UI-03) | Keys reach the webview; keys VS Code takes first get `viewdocs.*` keybindings | VS3-02 |
| Links (F-VIEWER-09) | Core policy + confirm in the webview, `vscode.env.openExternal` | VS3-04 |
| Copy (F-DESK copy rows) | Core copy → `vscode.env.clipboard` | VS3-04 |
| Memory release when hidden (ADR 0027) | Webview visibility + window focus + idle worker stop | VS1-03, VS2-03 |
| Printing, export | Not in ViewDocs v1 either | — |

## 7. Phases

| Phase | Goal | Gate (all required) | Cards |
|---|---|---|---|
| **VS0** Foundations | ADR, spikes, scaffold, build, harnesses | Dev host opens `sample.docx` from a fixture workspace in a webview that renders page 1 through the worker; unit and integration harness green; `pnpm check`, `pnpm test`, `pnpm e2e` green | 8 |
| **VS1** Engine and host core | Messages, worker sessions, supervisor, file gateway, logs, composition root | Integration: open, close, reopen, crash and restart, hang and watchdog, idle stop; no path in any webview frame or log | 6 |
| **VS2** Custom editor and webview | Embedded ui-dom shell, webview page, custom editor for every format | Every openable format opens in a tab with the right screen; password and large-file flows work; restore after window reload | 6 |
| **VS3** Workbench integration | Commands, keys, menus, links, clipboard, settings, file watch, slide show, cross-tab search | Every row of §6 assigned to VS3 is reachable from the palette, a menu and (where defined) a key | 9 |
| **VS4** Remote, trust, security | Remote windows, untrusted and virtual workspaces, security review, hostile corpus | Remote pass in a Dev Container; hostile corpus through the extension leaves VS Code responsive | 4 |
| **VS5** Quality and release | E2E, visual baselines, performance, accessibility, i18n, packaging, docs | `vsce package` clean; checklist ticked on macOS, Windows, Linux and one remote; Marketplace pre-release (human step) | 8 |
| **VS6** VS Code for the Web (deferred) | Browser extension entry with a Web Worker engine | Owner decision first | 1 |

Order: VS0 → VS1 (VS1-01, VS1-02 first) → VS2 (VS2-01 can start in parallel with VS1, it only touches ui-dom) → VS3 and VS4
in parallel → VS5 closes. VS5-01 (E2E harness) starts as soon as VS2-04 lands.

```
VS0-01 ─┐
VS0-02 ─┼─► VS0-05 ─► VS0-06 ─► VS0-07 ─► VS0-08 ─► VS1-01 ─► VS1-02 ─┬─► VS1-03..06 ─► VS2-02..06 ─┬─► VS3-* ─┐
VS0-03 ─┤                                                            │                            ├─► VS4-* ─┼─► VS5-*
VS0-04 ─┘                                             VS2-01 (ui-dom, SHARED) ────────────────────┘          │
                                                                                     VS5-01 (after VS2-04) ───┘
```

---

## 8. Cards

Card fields: **Lane** (DOCS, SPIKE, INFRA, HOST, ENGINE, WEBVIEW, SHARED, QA), **Size** (S ≤ ½ day, M ≤ 2 days, L ≤ 5 days),
**Depends on**, **Read first**, **Creates / modifies**, **Steps**, **Acceptance**, **Verify**, **Out of scope**.
Every code card ends with `pnpm check` and `pnpm test` green (CLAUDE.md), and commits use Conventional Commits with scope
`vscode` (or the package for a SHARED card), no co-author or AI trailers (convention §17.1).

### Phase VS0: Foundations

#### VS0-01 · ADR 0029 and the VS Code convention
- **Lane:** DOCS · **Size:** S · **Depends on:** —
- **Read first:** this plan §2–§5; ADR 0020; `docs/adr/0000-template.md`; `docs/desktop/convention.md`; `$GITEXT` ADR 0018.
- **Creates / modifies:** `docs/adr/0029-vscode-extension.md`; `docs/vscode/convention.md`; `docs/README.md` (one plan row).
- **Steps:**
  1. ADR: context (another shell; why a worker and not the host thread; why a custom read-only editor), decisions D1–D12, the isolation contract I1–I6, new dependencies with licences (`@types/vscode`, `@vscode/vsce`, `@vscode/test-cli`, `@vscode/test-electron`; `esbuild` and `playwright-core` already used), consequences, open questions Q1–Q7 (§9).
  2. `docs/vscode/convention.md`, modelled on the desktop one: the folder table of §5.3 (runs in / may import / must not), webview rules (CSP of VS2-02, no path, one channel), worker rules (never `vscode`, never a socket or child), build/run/test commands.
  3. Status `Proposed`; the owner flips it to `Accepted` after the VS0 spikes.
- **Acceptance:** ADR lists D1–D12 with the spike that confirms each; convention has the folder table and the commands.
- **Verify:** links resolve; `pnpm check:trace` still green (no first-column `F-` id added).
- **Out of scope:** code.

#### VS0-02 · Spike A: engine worker inside the extension host
- **Lane:** SPIKE · **Size:** M · **Depends on:** —
- **Read first:** `apps/desktop/src/engine/host.ts`, `apps/desktop/scripts/build.mjs` (steps 1, 5, 6); `packages/node/src/*`; VS Code docs "Custom Editor API", "Bundling Extensions".
- **Creates / modifies:** `apps/vscode/spike/` (throwaway; deleted by VS0-05); findings in ADR 0029 "Spike results".
- **Steps:**
  1. Minimal extension: esbuild host bundle (`platform: node`, `format: cjs`, `external: ["vscode"]`) and a worker bundle with core, engine-ts, `@viewdocs/node`; copy the font pack next to the worker.
  2. Register a `CustomReadonlyEditorProvider` for `*.docx`; in `resolveCustomEditor` start a `Worker` with `resourceLimits: { maxOldGenerationSizeMb: 3072 }`, read the file with `workspace.fs.readFile`, transfer it, render page 1 at scale 1, send the bitmap to a bare webview that paints it on a canvas.
  3. Create **two** `createViewer` instances sharing one engine and one font pack (D3); open two documents; check that snapshots, dialogs and failures stay separate; record the extra memory of the second viewer.
  4. Measure: `process.versions.node` of the extension host (stable and insiders), worker boot time (with and without fonts), bundle sizes, memory after opening the 177-page perf fixture, time to first page.
  5. Break it on purpose: an infinite loop in the worker (`terminate()` works and the host survives), heap exhaustion (`ERR_WORKER_OUT_OF_MEMORY` arrives, VS Code stays usable), a `process.exit` in the worker.
  6. Recommend `engines.vscode` (Q1) and record whether a `child_process.fork` fallback is needed (D2).
- **Acceptance:** results table in the ADR (Node version, sizes, times, memory, the three failure cases); D2, D3, D5 confirmed or replaced.
- **Verify:** F5 run with output captured; numbers repeated 3 times.
- **Out of scope:** structure, tests, UI.

#### VS0-03 · Spike B: frame throughput and remote placement
- **Lane:** SPIKE · **Size:** M · **Depends on:** VS0-02
- **Read first:** `packages/protocol/src/{frames,server,client}.ts`; `apps/desktop/e2e/calls.mjs` (the call benchmark); ADR 0027.
- **Creates / modifies:** spike code; results in ADR 0029.
- **Steps:**
  1. Relay real protocol frames (`serveViewer` in the worker, `createRemoteViewer` in the webview) through the host, opaque (D4).
  2. Measure round trip and throughput for `renderPage` at scale 1 and 2, `renderTile`, `thumbnail`, `sheetWindow`; compare with the desktop numbers from `pnpm bench:calls`. Check whether typed arrays arrive in the webview as typed arrays (and whether VS Code transfers `ArrayBuffer`s or copies/serializes them).
  3. Remote: run the extension in a Dev Container (or SSH) as `workspace` and as `ui`; measure first page and scroll cost for both (D7).
  4. If the webview leg is too slow, evaluate: smaller scale for thumbnails, JPEG/PNG encoding of bitmaps in the worker for remote only (would need a protocol option: core card, I4), or tile-only rendering.
- **Acceptance:** numbers for every call, local and remote; D4 and D7 confirmed or replaced, with the threshold used ("first page under 500 ms locally for the perf fixture").
- **Out of scope:** optimisation beyond the decision.

#### VS0-04 · Spike C: keyboard, focus, visibility and full screen in a webview
- **Lane:** SPIKE · **Size:** S · **Depends on:** VS0-02
- **Read first:** `packages/ui-dom/src/logic/keys.ts` (the shortcut map), `packages/react/src/use-memory-release.ts`; VS Code "Webview API" (keyboard forwarding, `retainContextWhenHidden`).
- **Creates / modifies:** results table in ADR 0029 (one row per shortcut of the design system).
- **Steps:**
  1. For every shortcut in ui-dom's map (Ctrl/Cmd+F, +G, +K, +Shift+F, +C, +0, +=, +-, F5, F11, PageUp/Down, arrows, Escape, Home/End): does the webview get it, does VS Code also act on it (for example Ctrl+G "Go to Line", Ctrl+K chords, F11), or does VS Code take it first?
  2. Check `document.visibilityState` and `visibilitychange` in a retained webview when its tab is hidden, when the window is minimised, and when another editor group covers it (D11).
  3. Try full screen for the slide show: `workbench.action.toggleZenMode`, `workbench.action.toggleFullScreen`, `workbench.action.maximizeEditor`; record which restores cleanly on Escape.
  4. Check focus after dialogs inside the webview, and that the ui-dom dialogs trap focus correctly in VS Code (D10).
- **Acceptance:** the key table with "webview / VS Code / both" per key; the chosen full-screen command; D10, D11 confirmed.

#### VS0-05 · Scaffold `apps/vscode` and boundary rules
- **Lane:** INFRA · **Size:** M · **Depends on:** VS0-01, VS0-02
- **Read first:** convention §3, §5.8, §6; `.dependency-cruiser.cjs`; `apps/desktop/{package.json,tsconfig.json}`; root `package.json`, `vitest.config.ts`.
- **Creates / modifies:** `apps/vscode/{package.json,tsconfig.json,.vscodeignore,README.md,CHANGELOG.md,LICENSE}`, `media/`, stub files of §5.3; `.dependency-cruiser.cjs` (append the five rules of §5.3); root `package.json` (append `apps/vscode` to `typecheck`; scripts `vscode:build`, `vscode:watch`, `vscode:test:integration`, `vscode:e2e`, `vscode:package`); root `vitest.config.ts` (alias `vscode` → `apps/vscode/test/support/vscode-fake.ts`); delete `apps/vscode/spike/`.
- **Steps:**
  1. `@viewdocs/vscode`, `private: true`, `type: module`; dependencies on the workspace packages the desktop app uses minus Electron, plus `react`/`react-dom` at the desktop's versions; devDependencies `@types/vscode` (pinned to Q1), `@vscode/vsce`, `@vscode/test-cli`, `@vscode/test-electron`, `esbuild`, `playwright-core`.
  2. Manifest skeleton: `name: viewdocs`, `displayName: ViewDocs`, `publisher` (Q2), `engines.vscode` (Q1), `main: ./dist/host/extension.cjs`, `extensionKind` (D7), `capabilities` (D12), `categories: ["Visualization", "Other"]`, one command `viewdocs.about`.
  3. `tsconfig.json` with `"lib": ["ES2022", "DOM", "DOM.Iterable"]`, `jsx: react-jsx`, references to the packages; `noEmit` (esbuild bundles).
  4. Boundary rules with a deliberate violation tried once per rule (an `import "vscode"` in `src/webview`, an engine import in `src/host`), then removed.
- **Acceptance:** `pnpm i && pnpm check && pnpm test` green with the new package; each new boundary rule fails on its deliberate violation; `git diff --stat main -- apps/desktop apps/mobile packages` is empty.
- **Verify:** `pnpm check:boundaries`; `pnpm typecheck`.
- **Out of scope:** bundling (VS0-06).

#### VS0-06 · Build: three bundles, fonts, dev launch
- **Lane:** INFRA · **Size:** M · **Depends on:** VS0-05
- **Read first:** `apps/desktop/scripts/build.mjs`; `$GITEXT/apps/vscode/esbuild.mjs`; VS0-02 results.
- **Creates / modifies:** `apps/vscode/scripts/build.mjs`; `apps/vscode/.vscode/{launch.json,tasks.json}` (inside the app, the root `.vscode` stays untouched); `test/fixtures/workspace/` (copies of a few files from the existing fixture corpus: one per kind, a password file, a corrupt file).
- **Steps:**
  1. `tsc -b` of the referenced packages first (Metro-style consumers aside, the host imports built `dist/` like desktop does).
  2. Host: `src/extension.ts` → `dist/host/extension.cjs` (`node`, `cjs`, target from VS0-02, `external: ["vscode"]`, `keepNames`).
  3. Worker: `src/engine/worker.ts` → `dist/engine/worker.cjs` (`node`, `cjs`).
  4. Webview: `src/webview/index.tsx` → `dist/webview/main.js` + `main.css` (`browser`, `iife`, `chrome` target of the VS Code Electron, `@viewdocs/ui-dom/styles.css` bundled; no inline script or style).
  5. Font pack: copy `packages/fonts/{manifest.json,files,licenses,ATTRIBUTION.md}` to `dist/fonts` (as desktop step 5).
  6. `--watch` for all three; `launch.json` "Run ViewDocs" opens the fixture workspace in an Extension Development Host.
  7. Print bundle sizes; record them in the ADR.
- **Acceptance:** `pnpm vscode:build` produces the three bundles and `dist/fonts`; F5 starts the dev host and `ViewDocs: About` runs; a watch rebuild takes under 2 s.
- **Out of scope:** VSIX (VS5-06).

#### VS0-07 · Test harnesses: unit fake, integration, E2E skeleton
- **Lane:** QA · **Size:** M · **Depends on:** VS0-06
- **Read first:** `$GITEXT/apps/vscode/test/support/vscode-fake.ts`; `apps/desktop/e2e/lib/harness.mjs`; convention §15.
- **Creates / modifies:** `test/support/vscode-fake.ts` (window, workspace.fs, commands, env, Uri, EventEmitter, Disposable: only what the host uses); `test/integration/` with `.vscode-test.mjs` (`@vscode/test-cli`) and one test that activates the extension; `test/e2e/lib/harness.mjs` (Playwright `_electron.launch` on the VS Code binary from `@vscode/test-electron`, with `--extensionDevelopmentPath`, a temp `--user-data-dir` and `--extensions-dir`, `--disable-workspace-trust` off, the fixture workspace) and a helper that finds the custom editor's webview frame (outer webview iframe → `active-frame`).
- **Steps:**
  1. Unit: one test of the fake itself and one host-pure test.
  2. Integration: activate, run `viewdocs.about`, assert the extension is active.
  3. E2E: launch, open `sample.docx` through `vscode.openWith`, wait for the webview frame, take a screenshot.
- **Acceptance:** `pnpm test` runs the unit tests from the root; `pnpm vscode:test:integration` and `pnpm vscode:e2e` pass locally; E2E screenshots land in `apps/vscode/test/e2e/screenshots/` (git-ignored).
- **Notes:** if Playwright cannot reach into the webview iframes, fall back to `wdio-vscode-service` (Q6) and record it in the ADR.

#### VS0-08 · The vertical slice
- **Lane:** HOST · **Size:** S · **Depends on:** VS0-07
- **Steps:** keep the spike's flow in the real structure, behind stubs: open `sample.docx` → worker → page 1 in the webview, painted by the real ui-dom paged viewer (embedded flag not there yet: the full `ViewerRoot` is acceptable for this slice).
- **Acceptance:** integration test "opens a Word document in a ViewDocs editor and the session reports ready"; E2E screenshot shows page 1.
- **Gate VS0** is checked here.

### Phase VS1: Engine and host core

#### VS1-01 · Shared messages and the post-message transport
- **Lane:** HOST · **Size:** S · **Depends on:** VS0-08
- **Read first:** `apps/desktop/src/shared/messages.ts`; `packages/protocol/src/{transport,frames}.ts`; `$GITEXT/apps/vscode/src/shared/post-message-transport.ts`.
- **Creates / modifies:** `src/shared/messages.ts`, `src/shared/post-message-transport.ts`, tests.
- **Steps:**
  1. `ToWorker`: `session-open { sessionId, file }` (with the port), `session-close`, `read-result { requestId, bytes | error }`, `describe-result`, `watch-event { watchId, kind: "change" | "delete" }`, `release-memory`, `ping`, `stats` (E2E only).
  2. `FromWorker`: `ready`, `read { requestId, token }`, `describe { requestId, token }`, `watch { watchId, token }`, `unwatch`, `clipboard { text }`, `open-url { url }`, `log { entry }` (already redacted by core), `pong`, `stats-result`.
  3. `ToWebview` control: `command { command }`, `theme { theme }`, `engine { status: "stopped" | "restarted" }`. `FromWebview` control: `ready`, `fullscreen { on }`, `reopen-as-text`, `restart-engine`. Every control message has a `control` discriminant; protocol frames never do.
  4. `createPostMessageTransport({ post, listen })` implementing `@viewdocs/protocol`'s `Transport` (`send`, `onMessage`, `close`); `isFrame` and `isControl` guards.
- **Acceptance:** unit tests: guards reject foreign messages; a protocol client and server talk over two connected fake ports; `close` drops later sends.

#### VS1-02 · Engine worker: boot and sessions
- **Lane:** ENGINE · **Size:** L · **Depends on:** VS1-01
- **Read first:** `apps/desktop/src/engine/{host,masked-viewer,platform,yield-policy}.ts`; `packages/core/src/services/create-viewer.ts`; `packages/core/src/interfaces/platform.ts` (`FileSource`).
- **Creates / modifies:** `src/engine/{worker,sessions,host-file-source,masked-viewer,platform,yield-policy}.ts` (the last three ported with headers, I2); unit tests with `FakeDocumentEngine` from `@viewdocs/core/testing`.
- **Steps:**
  1. Boot once: `createTsEngine({ decodedImageBytes })`, `readFontPack(fontsDir)`, `NodeKeyValueStore(<globalStorage>/settings.json)` (path from `workerData`), limits `limitsFor("desktop")` (with the same `VIEWDOCS_E2E_LIMITS` hook, inert unless the E2E flag is set), log sink that posts entries to the host.
  2. `HostFileSource implements FileSource`: `read` and `describe` round-trip to the host by token; `watch` registers a host watch; `pick` returns `undefined` (the webview has no open button; VS Code opens files).
  3. `session-open`: `createViewer({...shared, files, clipboard, launcher, platform: VSCODE_PLATFORM, profile: "desktop", renderBudgetBytes, yieldToHost })` → `maskViewer` → `serveViewer(masked, portTransport(port), { onLoad })` → `viewer.openFiles([file])`. Keep `{ viewer, stop }` per session id.
  4. `session-close`: `stop()`, `viewer.dispose()` (closes the document), forget the session.
  5. `VSCODE_PLATFORM`: the desktop declaration minus what the shell lacks; decide `file-watch` (full), `slides.media` (check webview `media-src blob:`), full screen via host.
  6. Foreground-load accounting is per worker (sum of the sessions), so indexing in one tab yields to rendering in another.
- **Acceptance:** unit tests: two sessions do not see each other's documents, dialogs or failures; closing a session frees its document; tokens, never paths, appear in every frame; a read error becomes core's typed failed-open state.
- **Out of scope:** supervisor (VS1-03).

#### VS1-03 · Engine supervisor: lifecycle, restart, watchdog, idle stop
- **Lane:** HOST · **Size:** M · **Depends on:** VS1-02
- **Read first:** `apps/desktop/src/main/{engine-process,restart-policy}.ts`.
- **Creates / modifies:** `src/host/engine/{engine-supervisor,restart-policy,watchdog,relay}.ts`, tests with a fake `Worker`.
- **Steps:**
  1. Lazy start on the first session; `resourceLimits.maxOldGenerationSizeMb` from `viewdocs.engine.memoryLimitMb` (default from VS0-02); `workerData` with the fonts and storage paths.
  2. Per session: `new MessageChannel()`, `port1` relayed to the webview (`relay.ts`), `port2` sent with `session-open` (transfer list).
  3. Restart policy ported from desktop (0, 500, 2000 ms; give up after the fourth exit in a minute). On restart, reopen the documents of the open tabs; webviews get `engine { status: "restarted" }`, then a new connection.
  4. Watchdog: while any request is in flight, `ping` every 5 s; no `pong` within `hangTimeoutSeconds` → `terminate()` → restart path; logged as a warning without file names.
  5. Idle stop: no session for `idleStopSeconds` → `terminate()`.
  6. Memory: window focus lost for 60 s → `release-memory background`; no visible ViewDocs editor → `suspend`.
- **Acceptance:** unit tests for each transition (start, crash → restart, crash loop → stopped, hang → terminate, idle → stop, focus → release); integration test kills the worker and sees the tab recover.

#### VS1-04 · File gateway: read-only bytes from any file system
- **Lane:** HOST · **Size:** M · **Depends on:** VS1-01
- **Creates / modifies:** `src/host/files/{file-gateway,file-watch}.ts`, tests.
- **Steps:**
  1. Token table per session: token → `vscode.Uri` (the URI never leaves the host).
  2. `describe(token)`: `workspace.fs.stat` → `{ id: token, name: basename, size }`.
  3. `read(token)`: stat again; refuse above the hard limit before reading (defence in depth; core also checks); `workspace.fs.readFile`; transfer `bytes.buffer` to the worker.
  4. Never call any `workspace.fs` write, rename, delete or `WorkspaceEdit`; a unit test scans the host source for those calls and fails if one appears.
  5. `watch(token)`: `createFileSystemWatcher(new RelativePattern(Uri.joinPath(uri, ".."), basename))`, forward change/delete, dispose on `unwatch` or session close.
- **Acceptance:** unit tests: size refusal before read; read errors map to a typed failure; watch events reach the worker; the "no write API" scan passes. Integration: a file's mtime and hash are unchanged after open, search, copy and close.

#### VS1-05 · Logs: output channel, redaction, show logs
- **Lane:** HOST · **Size:** S · **Depends on:** VS1-01
- **Steps:** `vscode.window.createOutputChannel("ViewDocs", { log: true })`; worker log entries (already redacted by core's log) and host warnings go to it at their level; command `viewdocs.showLogs`. The host never logs a path, URI, file name or document text (convention §0.7, §13).
- **Acceptance:** unit test: a host log call with a URI in its context is rejected by a guard; integration: opening a password file leaves no file name or password in the channel.

#### VS1-06 · Composition root
- **Lane:** HOST · **Size:** S · **Depends on:** VS1-03, VS1-04, VS1-05
- **Creates / modifies:** `src/extension.ts`, `src/host/extension-host.ts`.
- **Steps:** `activate` builds `ExtensionHost(context)` (supervisor, gateway, log, session registry, provider, commands) and pushes it to `context.subscriptions`; `deactivate` disposes (closes sessions, terminates the worker). Nothing else constructs services (G4).
- **Acceptance:** integration: activation under 100 ms without opening a document (the worker is not started); deactivation leaves no worker thread.
- **Gate VS1** is checked here.

### Phase VS2: Custom editor and webview

#### VS2-01 · ui-dom: the embedded shell (SHARED, additive)
- **Lane:** SHARED · **Size:** M · **Depends on:** VS0-04 (key table) · may run in parallel with VS1
- **Read first:** `packages/ui-dom/src/screens/{host,viewer-app,chrome,paged-chrome}.tsx`, `packages/ui-dom/src/logic/{keys,more-items,screen-commands}.ts`; convention §8.
- **Creates / modifies:** `packages/ui-dom/src/screens/host.ts` (new optional fields only), `viewer-app.tsx` and the screens that read them; tests in `packages/ui-dom/test/`; a new id row in `desktop-app-plan.md` §2.3 (first column, with the test).
- **Steps:**
  1. `HostBridge` gains optional fields, all defaulting to today's behaviour:
     - `shell?: "app" | "embedded"`: embedded hides the home screen, document tabs, the "+"/Open button, the drop zone and veil, the recents list, the theme choice in the palette and more menu, and the "open" command;
     - `theme?: "light" | "dark"`: when set, it wins over `snapshot.view.appTheme` and the system preference;
     - `onCommand?(listener: (command: Command) => void): () => void`: commands from the host go through the same `dispatch` as keys;
     - `reopenAsText?(): void`: shown as an action on the error state and in the more menu when present.
  2. With nothing open in embedded mode (the open failed or the document was closed), show the error state or an empty state, never the home screen.
  3. Every decision is a named function (no inline conditions in JSX, §8).
- **Acceptance:** new ui-dom tests (`[F-UI-21]` or the next free id): embedded mode renders no home, tabs, open button or drop zone; `theme` wins; host commands reach the screen; `reopenAsText` appears on the error state. **Desktop E2E suite green with no baseline rewritten; mobile unit tests green.**
- **Out of scope:** any VS Code code.

#### VS2-02 · Webview HTML and content security policy
- **Lane:** HOST · **Size:** S · **Depends on:** VS1-06
- **Read first:** `$GITEXT/apps/vscode/src/host/webviews/html.ts`; desktop `index.html` CSP.
- **Creates / modifies:** `src/host/editor/webview-html.ts`, tests.
- **Steps:** pure `buildWebviewHtml({ cspSource, nonce, scriptUri, styleUri, initialState })` with CSP `default-src 'none'; script-src 'nonce-…'; style-src ${cspSource}; img-src ${cspSource} data: blob:; media-src blob:; font-src ${cspSource}; connect-src 'none'; base-uri 'none'; form-action 'none'`; initial state as an inert JSON block with `<` escaped; nonce from `crypto.randomUUID`.
- **Acceptance:** unit tests assert the policy string, the escaping, and that the HTML has no inline script without the nonce.

#### VS2-03 · Webview entry, host bridge and theme bridge
- **Lane:** WEBVIEW · **Size:** M · **Depends on:** VS2-01, VS2-02
- **Creates / modifies:** `src/webview/{index.tsx,host-bridge.ts,theme-bridge.ts,view-state.ts,vscode-api.ts}`, tests in `test/webview/`.
- **Steps:**
  1. `acquireVsCodeApi()` once; transport over it (`post` → `postMessage`, `listen` → `window` message events, frames only).
  2. `createRemoteViewer(transport)`; render `<ViewerRoot viewer host={bridge} />` with `shell: "embedded"`.
  3. `HostBridge`: `canFullscreen: true`, `setFullscreen` / `toggleFullscreen` → control message; `resolveDroppedFiles` → `[]`; `setTitle` no-op; `theme` from the theme bridge; `onCommand` from control messages; `reopenAsText` → control; `restarted` from the initial state.
  4. Theme bridge: map the `body` classes to light/dark; observe changes; high contrast adds a `vd-hc` class for stronger outlines (CSS in the app, not in ui-dom).
  5. View state: save `{ page, zoom, sheet }` with `vscode.setState` so a restored webview (VS2-04) starts where it was.
  6. Engine status: `stopped` renders `EngineStoppedState` with "Restart engine" → control `restart-engine`.
- **Acceptance:** webview tests over an in-process protocol pair with the fake engine: the document renders, a host command zooms, a theme change switches tokens, the stopped state sends `restart-engine`.

#### VS2-04 · The custom read-only editor provider
- **Lane:** HOST · **Size:** M · **Depends on:** VS2-03
- **Creates / modifies:** `src/host/editor/{editor-provider,session-registry}.ts`, tests, integration tests.
- **Steps:**
  1. `registerCustomEditorProvider("viewdocs.document", provider, { webviewOptions: { retainContextWhenHidden: true }, supportsMultipleEditorsPerDocument: true })`.
  2. `openCustomDocument(uri)`: a document object holding the URI; `dispose` releases nothing else (no bytes held).
  3. `resolveCustomEditor(document, panel)`: webview options (`enableScripts`, `localResourceRoots: [dist/webview, dist/fonts?]`), HTML from VS2-02, register the session (token for the URI, supervisor session, relay), track `panel.onDidChangeViewState` (active session for commands, visibility for memory), `panel.onDidDispose` → close the session.
  4. Restore after a window reload: VS Code calls `resolveCustomEditor` again for restored tabs; the webview's saved view state is applied after the document is ready.
  5. Two tabs of the same file are two sessions (D3).
- **Acceptance:** integration tests: open, split the editor (two sessions), close one, close all (worker idle), reload window (tabs restored with their page). Unit: registry picks the active session; dispose closes the session once.

#### VS2-05 · Manifest: file types, priorities, activation
- **Lane:** HOST · **Size:** S · **Depends on:** VS2-04
- **Creates / modifies:** `apps/vscode/package.json` (`contributes.customEditors`, commands), a generator `scripts/gen-selectors.mjs` and its test.
- **Steps:**
  1. Generate the `customEditors[0].selector` list from core's `SUPPORTED_FORMATS` (openable rows only) so the manifest cannot drift from core; a unit test fails if the manifest and core disagree.
  2. Priorities by D8: binary formats `default`; text formats `option`. (VS Code allows one priority per editor contribution, so there are two contributions with the same webview implementation: `viewdocs.document` (default) and `viewdocs.preview` (option).)
  3. Commands `viewdocs.openFile` (`showOpenDialog` filtered by the extensions, then `vscode.openWith`), `viewdocs.openPreviewToSide` (for the active text file, `vscode.openWith(uri, "viewdocs.preview", ViewColumn.Beside)`), `viewdocs.reopenAsText` (`vscode.openWith(uri, "default")`).
  4. No `activationEvents` beyond what VS Code infers from `customEditors` and `commands`.
- **Acceptance:** generator test; integration: a `.docx` opens in ViewDocs by default, a `.md` opens in the text editor by default and in ViewDocs through "Open Preview to the Side"; `code fixture.xlsx` from the command line opens ViewDocs.

#### VS2-06 · Failures, passwords and limits inside the editor
- **Lane:** QA · **Size:** S · **Depends on:** VS2-05
- **Steps:** integration/E2E for: corrupt file (error state with "Reopen with Text Editor"), unsupported legacy (`.ppt` is not registered; a renamed file is routed by content), password file (dialog, wrong password retry, cancel), soft-limit dialog (Cancel and Open anyway), hard-limit refusal, engine stopped (Restart engine).
- **Acceptance:** each flow has a test tagged with its id (§11).
- **Gate VS2** is checked here.

### Phase VS3: Workbench integration

#### VS3-01 · Commands and context keys
- **Lane:** HOST · **Size:** M · **Depends on:** VS2-04
- **Creates / modifies:** `src/host/workbench/{commands,context-keys}.ts`; manifest `commands`.
- **Steps:**
  1. Commands routed to the active session's webview: `viewdocs.find`, `viewdocs.findNext`, `viewdocs.findPrevious`, `viewdocs.goToPage`, `viewdocs.zoomIn`, `viewdocs.zoomOut`, `viewdocs.zoomReset`, `viewdocs.fitWidth`, `viewdocs.fitPage`, `viewdocs.toggleSidebar`, `viewdocs.showOutline`, `viewdocs.startSlideShow`, `viewdocs.properties`, `viewdocs.shortcuts`, `viewdocs.palette`, `viewdocs.copy`, `viewdocs.reload`. Each maps to an existing ui-dom `Command`; a unit test fails if a command maps to a name ui-dom does not know.
  2. Host commands: `viewdocs.openFile`, `viewdocs.openPreviewToSide`, `viewdocs.reopenAsText`, `viewdocs.restartEngine`, `viewdocs.showLogs`, `viewdocs.about`.
  3. Context keys: `viewdocs.active` (a ViewDocs editor is focused), `viewdocs.kind` (`word`, `sheet`, `slides`, `pdf`, `vector`, `design`), `viewdocs.engineStopped`. The kind comes from the webview (`control: "kind"`) after the document opens.
  4. `enablement`/`when` so commands appear in the palette only when they make sense (`startSlideShow` only for slides).
- **Acceptance:** integration test runs every command against a fixture of the right kind and checks the effect through the E2E harness or the session's snapshot (E2E stats hook).

#### VS3-02 · Keybindings
- **Lane:** HOST · **Size:** S · **Depends on:** VS3-01, VS0-04
- **Steps:** for each key VS Code takes first (spike table), contribute a keybinding with `when: activeCustomEditorId == 'viewdocs.document' || activeCustomEditorId == 'viewdocs.preview'` that runs the matching `viewdocs.*` command; make sure the webview does not also act on it (the keydown does not reach it, or the webview ignores the forwarded one). Keys the webview gets first need no keybinding.
- **Acceptance:** E2E: every shortcut in the design system's list does its action exactly once inside a ViewDocs editor and VS Code's own action does not fire.

#### VS3-03 · Menus
- **Lane:** HOST · **Size:** S · **Depends on:** VS3-01
- **Steps:** `explorer/context` "Open with ViewDocs" for supported extensions (`resourceExtname` list generated like VS2-05); `editor/title` icons (find, zoom out, zoom in, slide show for slides, reopen as text) when `viewdocs.active`; `editor/title/context` "Reopen with Text Editor"; `commandPalette` `when` clauses hiding session commands outside a ViewDocs editor.
- **Acceptance:** manifest test: every menu entry references a declared command; integration: the explorer entry opens the file in ViewDocs.

#### VS3-04 · Links and clipboard
- **Lane:** HOST · **Size:** S · **Depends on:** VS1-02
- **Steps:** host handlers for `open-url` (`vscode.env.openExternal(Uri.parse(url))`; it is a `SafeUrl` confirmed in the webview) and `clipboard` (`vscode.env.clipboard.writeText`). Record whether VS Code's own "open external website?" prompt appears after ViewDocs's confirmation; if it does, document the double prompt or ask the owner (Q7).
- **Acceptance:** integration: a link in the fixture asks once (core) and calls `openExternal` with the URL; a `javascript:` or `file:` link is blocked by core and never reaches the host; copy puts the selected text on the clipboard.

#### VS3-05 · Settings
- **Lane:** HOST · **Size:** S · **Depends on:** VS1-06
- **Creates / modifies:** `src/host/workbench/configuration.ts`; manifest `contributes.configuration`.
- **Steps:**
  1. `viewdocs.theme`: `"followVSCode"` (default) | `"light"` | `"dark"` → pushed to webviews as `theme`.
  2. `viewdocs.engine.memoryLimitMb`, `viewdocs.engine.idleStopSeconds`, `viewdocs.engine.hangTimeoutSeconds` (restart the worker on change when no session is open, otherwise on next start).
  3. View preferences (sidebar, status bar, markup, paper, dark paper…) stay in core's settings through `updateView`; not mirrored (D9).
  4. Settings file in `context.globalStorageUri` (created if missing; the folder is the extension's, never the workspace's).
- **Acceptance:** unit tests for the mapping; integration: changing `viewdocs.theme` updates an open editor; a view preference survives a reload.

#### VS3-06 · File changed or deleted on disk
- **Lane:** HOST · **Size:** S · **Depends on:** VS1-04
- **Steps:** wire VS1-04 watch events to core's change notice; delete shows core's "file is gone" state; reload (`viewdocs.reload` or the banner button) re-reads through the gateway.
- **Acceptance:** E2E: modify the fixture on disk → banner → Reload shows the new content; delete → the gone state.

#### VS3-07 · Slide show and full screen
- **Lane:** HOST · **Size:** S · **Depends on:** VS0-04, VS3-01
- **Steps:** `fullscreen { on }` from the webview → the command chosen by the spike (track the state the host set, so leaving restores only what ViewDocs changed); Escape and the end of the show leave it.
- **Acceptance:** E2E: start the show from the palette, step with keys, Escape restores the layout.

#### VS3-08 · Status and progress (native touches)
- **Lane:** HOST · **Size:** S · **Depends on:** VS3-01
- **Steps:** while a document opens longer than 500 ms, `window.withProgress({ location: ProgressLocation.Window })` with the file name only in the tab, not in the log; nothing else in the status bar (the ui-dom status bar stays inside the editor; one place for page and zoom).
- **Acceptance:** unit test of the delay; no status bar item when no ViewDocs editor is active.

#### VS3-09 · Search open documents (across tabs)
- **Lane:** ENGINE · **Size:** M · **Depends on:** VS1-02, VS3-01
- **Read first:** ADR 0025; `docs/plan/search-plan.md`; `ViewerApi.searchAll`.
- **Steps:**
  1. Command `viewdocs.searchOpenDocuments`: a `QuickPick` with the query typed by the user; the worker runs `searchAll` on every session and merges the responses.
  2. Merging ranked responses is core logic: if core has no function that merges several `SearchResponse`s with its fusion rules, write a core card first (I4) that adds one (additive, `F-SEARCH-…` id).
  3. Choosing a hit reveals that tab and hands the hit to its webview (`control: "find-hit"` → ui-dom's pending find, already used by the palette).
- **Acceptance:** integration: three open documents, one query, hits from each, picking one opens the find bar at the hit.
- **Gate VS3** is checked here.

### Phase VS4: Remote, trust and security

#### VS4-01 · Remote windows
- **Lane:** QA · **Size:** M · **Depends on:** VS2-05
- **Steps:** run the integration suite in a Dev Container and over Remote SSH (or WSL on Windows) with the extension placed per D7; confirm `workspace.fs` reads remote files, the worker runs on the UI side, and the frame cost matches the VS0-03 numbers.
- **Acceptance:** remote checklist rows ticked; numbers recorded in the ADR.

#### VS4-02 · Untrusted and virtual workspaces
- **Lane:** HOST · **Size:** S · **Depends on:** VS2-05
- **Steps:** declare D12; integration test in Restricted Mode (open works); open a file from a virtual file system (a test `FileSystemProvider` registered by the test extension).
- **Acceptance:** both tests pass.

#### VS4-03 · Security review
- **Lane:** QA · **Size:** M · **Depends on:** VS3-04
- **Steps:** review against architect §10 and convention §11: CSP; `localResourceRoots` limited to `dist/webview` and `dist/fonts`; the host ignores non-frame, non-control messages; zod validation in the worker; no path, URI or file name in a webview frame (E2E probe scans every frame of a session); no write call anywhere (VS1-04 scan); worker never opens a socket or child (a unit test scans `src/engine`); external links only after policy and confirmation. Record findings in `docs/review/`.
- **Acceptance:** review file with findings fixed or carded.

#### VS4-04 · Hostile corpus through the extension
- **Lane:** QA · **Size:** S · **Depends on:** VS1-03
- **Steps:** open each file of the engine's hostile corpus in a ViewDocs editor; assert VS Code stays responsive (another command runs within 1 s during the open), the worker either fails the open with a typed error or is restarted, and no other extension is blocked.
- **Acceptance:** an integration test per corpus file (or one parametrised test with ids).
- **Gate VS4** is checked here.

### Phase VS5: Quality and release

#### VS5-01 · End-to-end suite
- **Lane:** QA · **Size:** L · **Depends on:** VS2-04 (starts early), closes after VS3
- **Steps:** Playwright specs over the real VS Code, one file per area, test names carrying `[F-VSC-nn]`: `01-open` (each kind, routing by content, default vs option editors, command line), `02-word-pdf` (pages, thumbnails, search, go-to, zoom), `03-sheet` (grid, tabs, frozen rows, cell info), `04-slides` (slides, show, keys), `05-vector-design`, `06-dialogs` (password, limits, links), `07-lifecycle` (split, close, reload window, file change, engine crash and restart, idle stop), `08-workbench` (commands, keys, menus, theme). Runner `scripts/run-e2e.mjs` with `--spec` and `--grep` like desktop.
- **Acceptance:** suite green on macOS locally; every `F-VSC` id has a test (`pnpm check:trace`).

#### VS5-02 · Visual baselines
- **Lane:** QA · **Size:** M · **Depends on:** VS5-01
- **Steps:** pixelmatch baselines of the webview frame for one screen per kind in VS Code Light, Dark and High Contrast; stored under `apps/vscode/test/e2e/visual/<platform>/`; `--update-baselines` as in desktop (review the images first).
- **Acceptance:** baselines committed for macOS; the procedure documented for Windows and Linux.

#### VS5-03 · Performance
- **Lane:** QA · **Size:** M · **Depends on:** VS5-01
- **Steps:** a `scripts/perf.mjs` measuring activation time, worker boot, first page of the 177-page fixture, scroll through 50 pages, the 200,000-row sheet scroll, and memory after hiding all ViewDocs tabs; compare with the desktop's `pnpm bench:perf`. Budgets: activation < 100 ms without a document; first page within 1.5× desktop; memory after hiding at or below desktop's.
- **Acceptance:** numbers in the ADR; any miss becomes a card (fix in the app, or a core/protocol card under I4).

#### VS5-04 · Accessibility
- **Lane:** QA · **Size:** S · **Depends on:** VS5-01
- **Steps:** screen reader pass (VoiceOver, NVDA) on the hidden text layer inside the webview; keyboard-only navigation of every screen; High Contrast themes; focus returns to the editor after dialogs.
- **Acceptance:** checklist rows ticked; issues filed.

#### VS5-05 · Localisation
- **Lane:** HOST · **Size:** S · **Depends on:** VS3-03
- **Steps:** manifest strings in `package.nls.json` (English) taken from the same wording as `@viewdocs/i18n`; the webview uses the ui catalog with `vscode.env.language` passed in the initial state (fallback English).
- **Acceptance:** unit test: every `%key%` in the manifest exists in `package.nls.json`.

#### VS5-06 · Packaging
- **Lane:** INFRA · **Size:** M · **Depends on:** VS5-01
- **Read first:** `$GITEXT/apps/vscode/scripts/build-package-readme.mjs`, `package` script.
- **Steps:**
  1. `.vscodeignore`: ship only `dist/**` (host, worker, webview, fonts with licences and `ATTRIBUTION.md`), `media/`, `package.json`, `package.nls.json`, `README.md`, `CHANGELOG.md`, `LICENSE`; no sources, tests, maps.
  2. `scripts/package.mjs`: build in production mode, write the Marketplace README (screenshots from E2E), `vsce package --no-dependencies` (everything is bundled) → `apps/vscode/viewdocs-<version>.vsix`. One universal VSIX (pure JavaScript, no native code).
  3. Size budget: VSIX under 20 MB (fonts are ~9 MB); record the size.
  4. Install the VSIX in a clean VS Code profile; open each kind.
- **Acceptance:** `pnpm vscode:package` clean (no `vsce` warnings); clean-profile install works on macOS, Windows, Linux.

#### VS5-07 · Release: checklist, Marketplace, Open VSX
- **Lane:** DOCS · **Size:** S · **Depends on:** VS5-06
- **Steps:** `docs/review/vscode-checklist.md` (one row per §6 line and per §11 id, three OSes plus one remote); version and CHANGELOG; publishing to the VS Code Marketplace and Open VSX as **pre-release** is a human step (publisher account, tokens: Q2).
- **Acceptance:** checklist ticked; the owner publishes.

#### VS5-08 · Documentation
- **Lane:** DOCS · **Size:** S · **Depends on:** VS5-06
- **Steps:** `architect.md` §1 platform row and a new §6.6 "VS Code extension" (process picture of §5.1); `docs/README.md` plan row; `CLAUDE.md` and `AGENTS.md` one line ("VS Code: `apps/vscode`, read `docs/vscode/convention.md`"); `apps/vscode/README.md` (Marketplace page); ADR 0029 status `Accepted`.
- **Acceptance:** docs updated; links resolve.
- **Gate VS5** is checked here, with the definition of done (§12).

### Phase VS6: VS Code for the Web (deferred, owner decision)

#### VS6-01 · Spike: browser extension host
- **Lane:** SPIKE · **Size:** M · **Depends on:** VS5 done and the owner's go-ahead
- **Steps:** a `browser` entry (`dist/web/extension.js`, `platform: browser`) that runs the engine in a Web Worker (engine-ts already runs in browsers, architect §1 "Web"), reads bytes through `workspace.fs`, loads fonts through `asWebviewUri`/`fetch` of extension resources, limits `limitsFor("web")`. Measure on vscode.dev with a GitHub repository.
- **Acceptance:** go/no-go note with numbers; if go, a follow-up plan.

---

## 9. Open questions (owner)

| # | Question | Recommendation |
|---|---|---|
| Q1 | Minimum VS Code version (`engines.vscode`) | The lowest version whose extension host Node and webview Chromium run the bundles (VS0-02); start from `^1.101.0` like `$GITEXT` |
| Q2 | Extension id and publisher | `viewdocs.viewdocs`, display name **ViewDocs**; Marketplace publisher and Open VSX namespace are human tasks |
| Q3 | Licence of the extension | The project licence (ADR 0001, still open); the font pack's licences ship in `dist/fonts/licenses` |
| Q4 | Default editor for text-like formats (`md`, `html`, `csv`, `txt`, `rtf`, craft JSON) | `option` (D8): VS Code's text editor stays the default |
| Q5 | Telemetry | None (architect §2.1 #4) |
| Q6 | Webview E2E tool | Playwright `_electron` over the downloaded VS Code (same tool as desktop); `wdio-vscode-service` only if Playwright cannot reach the webview frames |
| Q7 | Double prompt on external links (core's confirm, then VS Code's "open external website?") | Keep both in v1 (safety first); revisit after VS3-04 |

## 10. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Bitmaps through `webview.postMessage` are slower than a `MessagePort` | Spike VS0-03 before building; options there (scale, tiles, encoding as a core/protocol card) |
| R2 | A hostile document blocks VS Code's extension host | Engine only in the worker (G2, boundary rule `vscode-host-never-parses`); watchdog and `terminate()`; hostile corpus test VS4-04 |
| R3 | Several sessions in one worker use too much memory | Shared engine and font pack (D3); heap cap; memory release on hide and blur; idle stop; numbers in VS5-03 |
| R4 | Keys taken by VS Code before the webview (Ctrl+G, Ctrl+K chords, F11) | Spike VS0-04, keybindings VS3-02, E2E "exactly once" checks |
| R5 | The embedded shell changes desktop behaviour | Additive optional fields only (I3); desktop E2E and baselines unchanged at every gate (I6) |
| R6 | Ported desktop helpers drift | Port headers with the source commit (I2); a drift check in each phase gate (`git log` of the source files since the noted commit) |
| R7 | Remote windows move bitmaps over the network | `extensionKind` prefers `ui` (D7), measured in VS0-03 and VS4-01 |
| R8 | Text-like formats steal the default editor from people who edit them | `priority: "option"` (D8) |
| R9 | Webview restored after reload before the worker is up | The webview waits for its connection; the session is created in `resolveCustomEditor`, never before |
| R10 | VS Code API changes for custom editors or webviews | Pin `@types/vscode` to `engines.vscode`; integration tests on stable and insiders before each release |

## 11. Feature ids

### 11.1 Planned (card → id; moved to §11.2 when the card lands)

(Empty: every row below landed and moved to §11.2. The shared row F-UI-21 is in `desktop-app-plan.md` §2.3.)

### 11.2 Built

Landed 2026-11-14 in `apps/vscode`, with the tests that carry each id (`[F-VSC-nn]` in the test name). The shared rows of the plan landed in their own plans:
F-UI-21 (`desktop-app-plan.md` §2.3, `packages/ui-dom/test/embedded.test.tsx`) and F-SEARCH-25 (`search-plan.md`, `packages/core/test/features/search-merge.test.ts`).

| Id | Feature | Card | Tests |
|---|---|---|---|
| F-VSC-01 | Protocol frames and control messages cross the webview channel; foreign messages are ignored | VS1-01 | unit, webview |
| F-VSC-02 | Each editor tab is its own session: documents, dialogs and failures do not leak between tabs | VS1-02 | unit |
| F-VSC-03 | The webview only ever sees tokens, never a path, URI or file system name | VS1-02 | unit, E2E |
| F-VSC-04 | The engine starts on the first open and stops after the idle time | VS1-03 | unit, integration, E2E (activation under 100 ms is the first integration test) |
| F-VSC-05 | A crashed engine restarts and the open tabs reopen; a crash loop stops with a Restart button | VS1-03 | unit, webview, integration, E2E |
| F-VSC-06 | A hung engine is terminated by the watchdog and VS Code stays responsive | VS1-03 | unit, E2E |
| F-VSC-07 | Files are read through VS Code's file system, size-checked first, and never written | VS1-04 | unit, integration |
| F-VSC-08 | Logs go to the ViewDocs output channel without paths, names or content | VS1-05 | unit, integration |
| F-VSC-09 | The webview follows VS Code's light, dark and high-contrast themes, or the pinned theme | VS2-03 | webview, E2E |
| F-VSC-10 | Every openable format opens in a ViewDocs editor with the screen of its kind | VS2-04 | unit, webview, integration, E2E |
| F-VSC-11 | Splitting, closing and reloading the window keep sessions and view state right | VS2-04 | unit, webview, integration, E2E |
| F-VSC-12 | Binary formats open in ViewDocs by default; text formats only through Open With or Open Preview to the Side | VS2-05 | unit, integration, E2E |
| F-VSC-13 | The manifest's file types equal core's openable formats | VS2-05 | unit |
| F-VSC-14 | Corrupt, password-protected, too-large and unsupported files behave as in desktop, with Reopen with Text Editor | VS2-06 | unit, webview, integration, E2E |
| F-VSC-15 | Every `viewdocs.*` command acts on the active ViewDocs editor and is hidden elsewhere | VS3-01 | unit, webview, integration, E2E |
| F-VSC-16 | Every design-system shortcut works exactly once inside a ViewDocs editor | VS3-02 | unit, E2E |
| F-VSC-17 | Explorer and editor title menus open, reopen and drive the viewer | VS3-03 | unit, E2E |
| F-VSC-18 | External links pass core's policy and open with VS Code; copy reaches VS Code's clipboard | VS3-04 | unit, E2E |
| F-VSC-19 | Shell settings apply live; view preferences persist in the extension's storage | VS3-05 | unit, E2E |
| F-VSC-20 | A file changed or deleted on disk shows the banner or the gone state, and Reload shows the new content | VS3-06 | unit, E2E |
| F-VSC-21 | The slide show enters and leaves full screen and restores the layout | VS3-07 | unit, webview, E2E |
| F-VSC-22 | Search Open Documents finds hits across tabs and opens the find bar at the picked hit | VS3-09 | unit, integration, E2E |
| F-VSC-23 | Remote windows (Dev Container, SSH or WSL) open and render documents | VS4-01 | E2E. **Limit:** no real remote window was available; the E2E opens every kind from a virtual file system, which is the `workspace.fs` path a remote window uses. Remote placement (`["ui","workspace"]`) and the bitmap cost over a network are unmeasured: checklist column "rem" |
| F-VSC-24 | Restricted Mode and virtual file systems open documents | VS4-02 | unit, E2E. **Limit:** the virtual file system and the manifest flags are tested; Restricted Mode itself could not be forced (a development host and a command-line folder are trusted): checklist A1 |
| F-VSC-25 | The hostile corpus never blocks the extension host | VS4-04 | E2E |
| F-VSC-26 | The font pack ships brotli-compressed (3.7 MB instead of 4.5 MB in the VSIX); the worker decodes it to the very bytes of the plain pack and uses only fonts that match the manifest's SHA-256 | VS5-06 | unit, E2E (every render uses the decoded fonts) |

## 12. Definition of done (whole plan)

Status on 2026-11-14 (macOS, VS Code 1.146.0). `[x]` means done and checked by the command named; `[ ]` means not done, with the reason.

- [ ] Every card of VS0–VS5 done; VS6 decided by the owner. **Partly.** Every card is implemented. What a card asked for and could not be done here is open: remote
  windows, Restricted Mode, Windows and Linux, screen readers, Marketplace publishing, per-call frame throughput (`docs/issue/vscode-follow-ups.md`). VS6 is not decided.
- [x] Every §11.1 row moved to §11.2 with a test; `pnpm check:trace` green (499 ids).
- [ ] `pnpm check` [x], `pnpm test` [x] (108 files, 1154 tests; mobile `ui-native` 11 tests), `pnpm vscode:test:integration` [x] (20 tests), `pnpm vscode:e2e` [x] (110 tests),
  `pnpm e2e` (desktop, baselines unchanged) **not green: 207 of 214 pass; the 7 failures are visual baselines (F-DESK-143 to 147, 150, 151) and are not caused by this
  plan.** They fail identically (0.52, 4.83, 4.99, 0.45, 0.80, 0.67 and 6.12 % of pixels) with this plan's changes to `packages/ui-dom`, `core` and `i18n` set aside: the
  desktop tab strip was restyled on 2026-11-12 (`8dc6745`, `e7654ea`), four days after the baselines were refreshed (2026-11-08). No desktop baseline was rewritten.
- [x] `git diff main -- apps/desktop apps/mobile` empty; shared-package diffs limited to the SHARED cards (`ui-dom` embedded shell, `core/features/search/merge.ts`, one i18n catalog).
- [ ] `docs/review/vscode-checklist.md` ticked on macOS, Windows, Linux and one remote window. **Not done:** the checklist exists with the automated evidence; every box that needs a person is unticked.
- [x] VSIX (5.3 MB, 40 files) installs in a clean VS Code profile and opens every kind (`e2e/10`); a document file's hash and modification time are unchanged after viewing (`[F-VSC-07]`). macOS only.
- [x] Docs: ADR 0029 accepted (with its "Not proven" list), `docs/vscode/convention.md`, architect §1 and §6.6, `docs/README.md`, `CLAUDE.md`/`AGENTS.md` line, Marketplace README, CHANGELOG.
- Performance (VS5-03, numbers in ADR 0029): activation 30 ms whole (budget 100); reopen within 1.5 x desktop with no margin; the first open of a window is not reliably within it
  (402 to 1364 ms against 515 ms); memory after hiding at or below desktop's, measured with a noisy instrument. The misses are cards in `docs/issue/vscode-follow-ups.md` (VSC-P1, VSC-P2).

## 13. How to run

```bash
pnpm install
pnpm vscode:build                 # tsc -b of the packages, then host, worker and webview bundles and the font pack
pnpm vscode:watch                 # rebuild on change; then F5 in apps/vscode ("Run Doc View") opens the fixture workspace
pnpm test                         # unit and webview tests (root vitest, `vscode` aliased to the fake)
pnpm vscode:test:integration      # real VS Code (the installed one, or downloaded once), fixture workspace
pnpm vscode:e2e                   # Playwright over VS Code; --spec=<n> --grep=<text> --update-baselines
pnpm vscode:perf                  # activation, worker boot, first page, scroll, sheet, memory after hiding (see ADR 0029)
pnpm vscode:package               # apps/vscode/DocView-<version>.vsix
code --install-extension apps/vscode/DocView-<version>.vsix
```
