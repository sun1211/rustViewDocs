# Desktop convention (`apps/desktop`)

Status: **Active.** Adds to [`../convention.md`](../convention.md); it may not relax it. Process model: [ADR 0020](../adr/0020-desktop-process-model.md).

## Processes and folders

| Folder | Runs in | May import | Must not |
|---|---|---|---|
| `src/main` | Electron main | `electron`, Node, `@viewdocs/core/formats` | parse documents, read document bytes, keep services |
| `src/engine` | Electron **utility process** | `core`, `engine-ts`, `node`, `protocol` | import `electron` at runtime (type imports only), touch windows or dialogs |
| `src/preload` | sandboxed preload | `electron` (ipcRenderer, contextBridge, webUtils) | expose more than the bridge in `shared/messages.ts` |
| `src/renderer` | sandboxed renderer | `ui-dom`, `react`, `protocol`, `tokens`, `i18n` | import Node, Electron, the engine or the Node adapters |
| `src/shared` | all of the above | types and constants only | hold logic |

Boundaries are enforced by dependency-cruiser (`renderer-no-node`, `renderer-no-electron`, `desktop-engine-only-in-host`).

## Rules

1. The window has `contextIsolation`, `sandbox`, no `nodeIntegration`; navigation, new windows, webviews and every
   permission request are denied. The page has a strict CSP (`default-src 'none'`, scripts and styles from the bundle only,
   images from `data:`/`blob:`, no network).
2. The renderer receives **one** `MessagePort` to the engine process (`viewdocs:connect` → `viewdocs:port`) and three bridge
   functions: full screen, and the files of a drop. It never receives a path: file ids in snapshots are per-session tokens.
3. Paths enter only through main: the open dialog, launch arguments, `open-file` and drops (read by the preload with
   `webUtils`, then filtered by main: absolute, supported extension, at most 64).
4. The engine process may use Node (it reads files read-only and the settings file) but never opens a window, a socket or a child.
5. Settings live in `settings.json` in the app data folder, written by core through `NodeKeyValueStore`. No telemetry, no network.
6. UI state that is a preference (theme, sidebar, status bar, layout, markup, paper) goes through `updateView`; state that
   belongs to one open document (zoom, current page, selection) stays in the renderer.

## Build, run, test

```bash
pnpm install
pnpm --filter @viewdocs/desktop build      # tsc -b of the packages, esbuild (main, engine, preload), vite (renderer), fonts, engine code cache
pnpm desktop                               # build and start
pnpm e2e                                   # build, then drive the app with Playwright (screenshots in apps/desktop/e2e/screenshots)
cd apps/desktop && node e2e/run.mjs --spec=02 --grep=search   # one spec file, tests whose name contains "search" (does NOT rebuild)
cd apps/desktop && node e2e/run.mjs --spec=08 --update-baselines   # rewrite the pixel baselines of this platform
node apps/desktop/e2e/perf.mjs             # timings on a 177-page document and a 200,000-row sheet (after a build)
```

The engine process starts from `dist/engine/boot.cjs`, a few hundred bytes that load `host.cjs` (the engine bundle) with the V8 code
cache `host.cjs.cache`. The build makes that cache with this repo's Electron binary (`scripts/make-code-cache.mjs`); it is never
written at run time (`issue/desktop-performance.md` §8). Node-side bundles are minified for whitespace and syntax only: identifiers
keep their names, so error names in logs stay readable and no `keepNames` wrappers slow the hot paths. One copy of each
`name@version` is bundled, whatever the install layout.

### Packaging

```bash
pnpm dist                   # installers for this machine's platform and architecture (build first), into apps/desktop/release/<version>/
pnpm dist:mac | dist:win | dist:linux     # one platform (macOS: DMG + zip; Windows: NSIS; Linux: AppImage + deb)
pnpm dist:all               # every platform: macOS arm64 + x64, Windows x64, Linux x64
pnpm build:full             # pnpm check, pnpm test, then dist:all
cd apps/desktop && node scripts/package.mjs --dir --skip-build   # unpacked app folder only, from the existing dist/ (quick check)
```

`scripts/package.mjs` stages `dist/` without source maps and with a dependency-free `package.json` per target, so the asar holds only
the bundles and the font pack (~12 MB). The code cache ships only in the target that matches the build machine (another V8 build
would refuse it). File associations come from core's format table (office formats only: plain text, web pages and CSV keep
their own default apps). Fuses: no `ELECTRON_RUN_AS_NODE`, no `NODE_OPTIONS`, no `--inspect`, app code from the asar only.
macOS and Windows builds are signed only when electron-builder finds a certificate (`CSC_LINK` or the keychain); otherwise they are
unsigned and macOS shows the Gatekeeper warning. Building Windows on macOS does not edit the `.exe` resources (that needs Windows);
there is no app icon yet (Electron's default is used).

Performance probes (not part of the pass/fail suite; they print numbers, and `issue/desktop-performance.md` says how to read them).
Every `pnpm bench*` script below rebuilds the desktop app first, so the numbers always belong to the current sources; a number after the
script name is passed on to the probe:

```bash
pnpm bench                  # startup + calls + perf + engine in one go, one build
pnpm bench:startup [runs]   # cold launches: window, first paint, home screen; click to first pixels of Word, Slides, Sheet
pnpm bench:calls            # every viewer call with its wait and bytes, and the main thread's paint cost
pnpm bench:calls:retina     # the same at a device scale factor of 2 (19 MiB pages); waits 1.5 s before opening (CALLS_SETTLE_MS=0 for the first moments of the app)
pnpm bench:perf             # 177-page Word document and the 200,000-row sheet: first page, scrolling, jump to the end
pnpm bench:engine [runs]    # engine phases in plain Node: fonts, open, layout, render, thumbnail
pnpm bench:digest a.json    # SHA-256 of every fixture's pages, text runs and sheet windows: an optimisation must not change it
pnpm bench:images [runs]    # image micro-benchmarks on the sources: drawImage, reduceBox, JPEG and PNG decoding, a scanned PDF page
pnpm bench:photos           # bench:engine plus 12 MP photo documents: a Word report, a deck with a photo on its master, a scanned PDF (BENCH_REDUCED_JPEG=0 turns reduced-size decoding off, for an A/B run)
pnpm bench:soak [--hide=N]  # a long session in the built app: opens the photo documents, scrolls, closes, hides; memory per process and the app's own cache sizes
pnpm bench:show [runs]      # frames drawn during a one-second fade of the slide show at a retina scale (cold and warm)
pnpm bench:interact         # fast scroll (renders run or cancelled) and a zoom while search indexing runs; --app=<folder> measures another build
node apps/desktop/e2e/startup.mjs 5 --cold   # cold launches after `sudo -n purge` (only where that is allowed without a password)
```

Budgets (a warning in the build log, never a failure): the engine bundle `host.cjs` 2.2 MB and the renderer scripts 450 KB. The build prints
both sizes, so growth is seen when it happens.

The CPU profiles are run by hand (`NODE_OPTIONS="--cpu-prof --cpu-prof-dir=prof" npx vite-node apps/desktop/e2e/profile-open.mjs`;
`profile-sheet.mjs <file.xlsx>` for a big sheet) and read in the Chrome DevTools performance panel.

### End-to-end suite

`apps/desktop/e2e/` has one spec file per area, run in file-name order, each with its own app instance (fresh settings folder):

| Spec | Covers |
|---|---|
| `01-shell` | home screen, drag and drop, formats, recents, window title, crash recovery, file changed on disk, full screen, application menu, settings across restarts, launch arguments, size limits |
| `02-word` | pages, thumbnails, go to, search, zoom and tiles, outline, links, copy, review markup, paper, layouts, properties |
| `03-sheet` | grid, selection, keys, tabs, sheet list, zoom, gridlines, search, links, notes, copy, frozen header, recalculation, charts, 200,000 rows |
| `04-slides` | thumbnails, navigation, notes, slide grid, search, zoom, links, slide show (keys, clicks, timing) |
| `05-dialogs` | password, size questions, font notice, shortcut list, properties, toasts, banner, failed open, progress |
| `06-layout` | every window size per format, resizing, colour, spacing, radius, size and type tokens in both themes, system theme, focus ring, reduced motion |
| `07-keyboard` | every shortcut per format, typing in fields, tooltips, accessible names and roles, tab order, popovers |
| `08-visual` | pixel baselines (light and dark) of screens, menus, dialogs, tablet and phone layouts |
| `09-performance` | time budgets and bounded memory for a long Word document |

Rules for writing a test: name it `[F-DESK-nn] …` with an id from the plan; wait for the state a user would see (a selector, a
page box value, pixels), never for a fixed time, except where the behaviour is a delay (tooltips, toasts); read pixels from the
canvas with `pixelAt` / `canvasColour`; keep the mouse parked (`visual` does) so no hover state leaks into a picture; stub the
OS-level effects (`shell.openExternal`, full screen) in the main process instead of performing them. After changing the app, run
`pnpm e2e` (or `node scripts/build.mjs` first): `node e2e/run.mjs` alone tests whatever was built last.

Visual baselines live in `apps/desktop/e2e/visual/baselines/<platform>/`. UI text depends on the system font, so each platform
has its own folder; a missing baseline fails the run until `--update-baselines` is used and the new images are reviewed by eye.

Test hooks (convention §15), read only in `main.ts` and only when started with `--e2e`:
`VIEWDOCS_DATA_DIR=<dir>` (settings folder) and `VIEWDOCS_E2E_PICK=<path;path>` (answers the open dialog).
