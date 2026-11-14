# VS Code extension convention (`apps/vscode`)

Status: **Active.** Adds to [`../convention.md`](../convention.md); it may not relax it. Decision: [ADR 0029](../adr/0029-vscode-extension.md).
Plan: [`../plan/vscode-extension-plan.md`](../plan/vscode-extension-plan.md). Release checks: [`../review/vscode-checklist.md`](../review/vscode-checklist.md).

The extension is **Doc View** (extension id `DocView`, publisher `DocViewer`, full id `DocViewer.DocView`; commands, settings, view types and context keys keep the prefix `docViewer` from the first name, because renaming them would silently break saved settings and keybindings).
It shows Word, Excel, PowerPoint, PDF, VectorCraft and design files in an editor tab. **It never writes a document file.**

## Processes and folders

Three places run code, and a folder belongs to exactly one of them:

| Folder | Runs in | May import | Must not |
|---|---|---|---|
| `src/extension.ts`, `src/host/**` | the extension host (Node, the thread every extension shares) | `vscode`, `core`, `protocol` (types), `src/shared` | parse a document or import `engine-ts` / `node`; decode a protocol frame; import `react` or `ui-dom` |
| `src/engine/**` | the engine worker (`worker_threads`, one per window) | `core`, `engine-ts`, `node`, `protocol`, `src/shared` | import `vscode`, `ui-dom`, `react`, the host or the webview; open a socket or a child process |
| `src/webview/**` | the webview (a sandboxed iframe, Chromium) | `ui-dom`, `react`, `core` (types and pure layers), `protocol`, `tokens`, `i18n`, `src/shared` | import Node built-ins, `vscode`, the host or the engine; know a path or URI |
| `src/shared/**` | any of the three | `core` types, `protocol` types | import Node built-ins, `vscode` or `react`; hold behaviour that belongs to one side |

Boundaries are enforced by dependency-cruiser (`vscode-api-only-in-host`, `vscode-host-never-parses`, `vscode-webview-no-node`,
`vscode-webview-no-node-builtins`, `vscode-shared-is-plain`, `vscode-shared-no-node-builtins`, `vscode-engine-no-ui`,
plus the repo's `apps-are-independent`). `pnpm check:boundaries` fails the build when one is crossed.

## Rules

1. **View only.** No write, save, export, rename or delete path to a document, anywhere. The host reads with `workspace.fs.readFile` and
   `stat`; nothing else on `workspace.fs` is called. The editor is a `CustomReadonlyEditorProvider`, so VS Code offers no save and no dirty state.
2. **Hostile bytes never run on the extension host thread.** The host passes bytes to the worker; only the worker parses (convention §0.4).
   A hang costs the worker (the watchdog terminates it), not the other extensions. The worker has a heap cap (`docViewer.engine.memoryLimitMb`).
3. **The webview never sees a path or URI.** File ids that cross are per-session tokens (`src/engine/masked-viewer.ts`); the host keeps the
   token table per session and resolves a token only for the session it was issued to.
4. **One channel, only protocol frames.** The host relays frames between the webview and the worker's `MessagePort` without decoding them
   (`relay.ts`); control messages (`ready`, `theme`, `command`, …) are a separate, closed set (`src/shared/messages.ts`). A foreign
   message is ignored, never forwarded. The worker's `serveViewer` validates every request with zod, as on desktop.
5. **No network, no fetching.** The extension contacts nothing and sends no telemetry. The webview's CSP is
   `default-src 'none'; script-src 'nonce-…'; style-src ${cspSource}; img-src ${cspSource} data: blob:; media-src blob:; font-src ${cspSource};
   connect-src 'none'; base-uri 'none'; form-action 'none'`. A link in a document goes through core's policy and the user's confirmation,
   then `env.openExternal`.
6. **No document content, path, file name or password in logs.** Logs go through core's `Log` (redacting) to the "Doc View" output
   channel; nothing in `src` calls `console` (ESLint `no-console`).
7. **Limits are core's.** `limitsFor("desktop")` and the large-file, password and warning dialogs come from core and ui-dom unchanged.
   The host checks the hard limit **before** it reads the whole file.
8. **Commands are the API.** Every action reachable from a menu, a keybinding or the palette is a `docViewer.*` command routed to the active
   editor's webview, so it behaves the same everywhere. Menus use `when` clauses on `activeCustomEditorId =~ /^docViewer\./` and the context
   keys `docViewer.active`, `docViewer.kind`, `docViewer.engineStopped`.
9. **Keys act exactly once.** A key VS Code forwards from the webview is claimed in the capture phase by the viewer, so VS Code's binding
   does not also act. The shortcuts the host owns (open, close tab, next and previous tab, search all) are listed in `package.json`
   `contributes.keybindings` and are tested by `test/e2e/specs/09-keys.spec.mjs`.
10. **Settings:** view preferences stay in core's `SettingsService` (`context.globalStorageUri`). `contributes.configuration` holds shell
    behaviour only (`docViewer.theme`, `docViewer.engine.*`). Nothing is stored in two places.
11. **JSON loses `undefined`.** A webview message is serialised as JSON: an `undefined` in an array arrives as `null`. ViewDocs has no `null`
    (§7), so `restoreUndefinedArguments` (`src/shared/post-message-transport.ts`) turns it back at the worker's edge. Any new message
    field must survive JSON (no `NaN`, `Infinity`, `Map`, class instance).
12. **House rules unchanged:** no `null`, no `any`, no `console.*`, no TS `enum`, named exports, `.js` relative imports, JSDoc on exports,
    inline step comments (§7.1, `pnpm check:comments`, which also reads `.mjs` here), no inline conditions in JSX (§8).
13. **Ported code carries its source.** A desktop helper the extension needs is copied, never imported (`apps-are-independent`), with the
    header `// Ported from apps/desktop/src/<path> @ <commit>; keep behaviour in step.` and tests of its own.
14. **Shared packages change only additively** and only for a card marked SHARED in the plan (the embedded shell of `ui-dom`, the
    cross-tab merge in `core/features/search`). Desktop and mobile behaviour, tests and baselines stay as they were.
15. **Test hooks are inert unless `DOCVIEWER_E2E=1`.** The control channel, the test API returned from `activate`, the engine break
    switches and the limit overrides exist only in a run started for tests; the packaged extension never sets the variable.

## Build, run, test

```text
pnpm install
pnpm vscode:build                 # tsc -b of the packages, then the host, worker and webview bundles and the font pack (apps/vscode/dist)
pnpm vscode:watch                 # rebuild on change; then F5 in apps/vscode ("Run Doc View") opens the fixture workspace
pnpm test                         # unit and webview tests (root vitest; `vscode` is aliased to test/support/vscode-fake.ts)
pnpm vscode:test:integration      # the real VS Code (the installed one, or downloaded once), extension loaded from source
pnpm vscode:e2e                   # Playwright (_electron) over the real VS Code; --spec=<n>, --grep=<text>, --update-baselines
pnpm vscode:perf                  # scripts/perf.mjs: activation, worker boot, first page, scroll, sheet, memory after hiding
pnpm vscode:package               # apps/vscode/DocView-<version>.vsix (production build, installs into a clean profile)
code --install-extension apps/vscode/DocView-<version>.vsix
```

- **Build before you test.** The integration and E2E suites run the built `dist/`; a stale `dist/` tests the old code. `pnpm vscode:e2e` and
  `pnpm vscode:test:integration` build first unless given `--no-build`.
- **Package build artefacts** (`dist/`, the VSIX) are git-ignored. A VSIX under 20 MB ships only `dist/**`, `media/`, the manifest, the
  README, the CHANGELOG and the LICENSE (`.vscodeignore`); `package.mjs` checks the list and the size.
- **The font pack ships brotli-compressed** (the fonts are 80 % of the VSIX). `scripts/pack-fonts.mjs` writes `dist/fonts/files/<name>.ttf.br` next to the
  unchanged manifest (3.7 MB where the zip's deflate needs 4.5 MB; `dist` is 6 MB instead of 12 MB on disk); a compressed font is cached by content in
  `.tsbuild/fonts-br`, so only the first build pays for the slow quality (about 20 s). The worker's `src/engine/font-pack.ts` decodes the files in parallel
  and uses a font only if its decoded SHA-256 equals the manifest's, as `readFontPack` does for plain files; decoding adds about 20 ms to an engine start.
  **No font is subset or re-encoded:** Carlito and Liberation are under the OFL with a Reserved Font Name, so a modified font could not keep its name, and
  the pack's hashes (convention §11.7) stay those of the original files. The Node bundles stay as they are: identifier minification saves 44 KB deflated and
  needs `keepNames`, which slowed desktop opening by up to 20 % (desktop-performance §8, S-4). `build.mjs` warns when the pack passes 4 MB.
- **VS Code found:** `DOCVIEWER_VSCODE_PATH` (the executable) wins, then a VS Code installed in the usual place, then a download to `.vscode-test/`.
- `apps/vscode/.vscode/launch.json` has "Run Doc View" (the fixture workspace with only this extension) and "Run Doc View (empty window)".

### Test layers

| Layer | Where | Runs in | Covers |
|---|---|---|---|
| Unit | `test/unit` | vitest (node), `vscode` faked | supervisor, restart policy, watchdog, memory policy, relay, gateway, sessions, transport, messages, manifest equals core's formats, nls keys |
| Webview | `test/webview` | vitest (jsdom) | host bridge, theme bridge, view state, the embedded shell around the real `ui-dom` |
| Integration | `test/integration` | the real VS Code extension host (`@vscode/test-cli`) | activation under 100 ms, editors open, context keys, commands, config, the worker lifecycle |
| End to end | `test/e2e/specs` | the real VS Code window driven by Playwright | every kind on screen, dialogs, keys, themes, lifecycle, hostile corpus, remote-style file systems, the installed VSIX, visual baselines |

Test-writing rules:

- Test names are `[F-VSC-nn] behaviour sentence`; `pnpm check:trace` reads them against the plan's §11.2.
- The E2E harness (`test/e2e/lib/harness.mjs`) writes its own profile (`user-data-dir`, `extensions-dir`) in a short temp folder (a socket path may
  not exceed about 100 characters on macOS). It talks to the extension through `DOCVIEWER_E2E_CONTROL=<dir>` (`in.json`, `out.json`):
  `state`, `break` (exit, hang, oom), `openWith`, `explorerOpen`, `command`.
- A webview ignores Playwright's `click()` (its pointer overlay needs the move first): use the harness `click` / `clickId`.
- Other hooks: `DOCVIEWER_E2E_LIMITS` (open limits as JSON), `DOCVIEWER_E2E_ENGINE_CRASH=boot`, `DOCVIEWER_E2E_RELEASE_MS` (memory release
  delay), `DOCVIEWER_MEMFS_ROOT` (the virtual file system test extension).
- **Visual baselines** are per platform in `test/e2e/visual/<platform>/` (UI text depends on the system font). Dark, Light and High Contrast
  for each kind, plus the password dialog and a failed open. `--update-baselines` rewrites them: **look at the images before committing**, and
  never refresh a baseline to make a failing run pass without knowing why it moved.

## What a person must check (not automatable)

Restricted Mode (a development host and a command-line folder are trusted, so it cannot be forced), screen readers (VoiceOver, NVDA), the
Windows and Linux runs, a Dev Container / SSH / WSL window, and publishing to the Marketplace and Open VSX are in
[`../review/vscode-checklist.md`](../review/vscode-checklist.md). Ticking a row means a person did it on that system.
