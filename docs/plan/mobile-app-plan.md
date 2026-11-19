# Plan: the mobile viewer (`apps/mobile`, `@viewdocs/ui-native`, Detox end-to-end)

Inputs: [`architect.md`](../architect.md) §1, §4.5, §6.3, §6.5, §12, §14.2 (spike T1), §14.3, §15,
[`convention.md`](../convention.md) §0, §2, §3, §5.4, §6, §8, §15, §17, §18, [`desktop-app-plan.md`](desktop-app-plan.md) (the UI
this app must match), [`search-plan.md`](search-plan.md) §4 (mobile is deferred there), and the sibling project
`voxclone/packages/mobile` (`CLAUDE.md`, `README.md`, `.detoxrc.js`, `e2e/`, `src/e2e/`, `metro.config.js`, `android/`, `ios/`,
`docs/e2e-testing.md`), cited as `$VOX`.

Scope: **display and view only**, like desktop. The app opens the same six document kinds (Word, Sheet, Slides, PDF, vector,
design), shows them, searches them and lets the user read them. There is no edit, save, export, share-out or print path. Files
come **in** (picker, "Open in", Android VIEW intents); nothing goes out except a confirmed external link and copied text.

Toolchain: **bare React Native, no Expo** (architect §6.3, convention §18). Native projects (`ios/`, `android/`) are committed and
configured in Xcode and Gradle files. End-to-end tests use **Detox** (ADR 0028, card MOB-04; the 0026 slot went to performance round 3), replacing the Maestro line in the
convention.

Status: **in progress (2026-11-13).** The iOS app runs on the simulator with all six document kinds, search, dialogs, the slide show,
supervised engine recovery and the Detox suite; Android is scaffolded and not run. Card by card: §8. Open work: [`issue/mobile-follow-ups.md`](../issue/mobile-follow-ups.md).

---

## 1. What `$VOX` teaches, and what we take

`$VOX` is a bare React Native 0.84 app in a pnpm monorepo that runs heavy work (voice models) on a **background runtime**
(`react-native-bare-kit` worklet) and is tested with Detox on simulators, emulators and attached Android phones. Most of its
plumbing carries over; its Expo modules do not.

| `$VOX` piece | Here | Why |
|---|---|---|
| Committed `ios/` + `android/`, RN community CLI, Metro, CocoaPods, Gradle | **Take** | Same toolchain rule (architect §6.3) |
| `metro.config.js`: `watchFolders: [repoRoot]`, `nodeModulesPaths`, `unstable_enableSymlinks`, `unstable_enablePackageExports`, `.js` → source resolution for relative imports | **Take** | Our sources use `.js` relative imports (convention §7); `node-linker=hoisted` (convention §2) |
| Gradle/Podfile `resolveNodeModules()` that finds `react-native` in the package or the hoisted root | **Take** | Hoisted workspace |
| `rm -rf app/build app/.cxx` instead of `gradlew clean` after a reinstall | **Take** | Stale autolinking CMake cache (`$VOX` CLAUDE.md, Android §3) |
| Background runtime via `react-native-bare-kit`, worklet bundle built by a script, `verify-worker-bundle.js` checks **the artifact that ships** | **Candidate A** of spike T1 (MOB-01) | Architect §6.3 asks for a background runtime; `$VOX` proves this one works in the bare workflow |
| Android `SoLoader.init(this, SOLOADER_ENABLE_SYSTEMLOAD_WRAPPER_SOSOURCE)` before `loadReactNative` (libbare-kit needs `libnativehelper.so`) | **Take if A wins** | Without it the whole merged `libappmodules.so` fails to load |
| `WorkerSession`: every call bounded, liveness proven by a bounded probe, one mutex, a `degraded` state, one retry for stale state only, a dead runtime is a typed error | **Adapt** (MOB-13) | The engine host must survive a runaway document; desktop's `restart-policy.ts` is the same idea for a process |
| `AppState` background → release memory; `memoryWarning` → release now; not on `inactive` | **Take** (MOB-14) | Low-memory kills (`lmkd`) hit backgrounded apps holding large buffers (`$VOX` `docs/issues/002`) |
| E2E seam: `src/e2e/hooks.ts` no-op, Metro swaps in `hooks.e2e.tsx` when a build flag is set; command overlay; answers as `"<id>\|<value>"`; shipped bundle contains none of it | **Take** (MOB-33) | Detox cannot call JS; the seam keeps test code out of releases |
| `.detoxrc.js` (iOS sim, Android emulator, attached Android; `debug` and `release`; a separate `real` smoke suite), `e2e/bin/applesimutils` shim, `jest.config.js` + `ts-jest` | **Take** (MOB-32) | Proven configuration |
| Driver helpers: `byLabel(...).atIndex(0)`, `scrollUntilVisible`, `unsynced()`, uppercase headings, `DETOX_NO_SYNC` | **Take** (MOB-34) | Known iOS/Android quirks already solved |
| Lenso folder layout (`navigation/`, `screens/Feature/FeatureScreen.tsx` + `.styled.ts`, `components/atoms`, `theme/`) | **Adapt** | Screens live in `@viewdocs/ui-native`, not the app; the app keeps navigation, host and adapters |
| "No multi-line conditional JSX in `return`" | Already a rule here (convention §8, stricter) | |
| `expo`, `expo-modules-core`, `expo-sqlite`, `expo-sharing`, `expo-clipboard`, `expo-document-picker`, `expo-file-system`, `use_expo_modules!`, `patch-expo-react-native-factory.js`, `src/shims/expo*` | **Do not take** | Convention §18: no Expo in `apps/mobile` or `ui-native` |
| `react-native-mmkv`, `expo-sqlite` for app data | **Not needed** | Settings and recents are core's `KeyValueStore` in the host (MOB-12); there is no database |
| `@qvac/*`, audio, permissions | **Not needed** | The viewer needs no microphone, network or model download |

Replacements for the Expo modules `$VOX` uses: `@react-native-documents/picker` (picker, copy to the app's cache),
`@react-native-clipboard/clipboard`, React Native's `Linking` (external links after the policy check). Every one is listed with its Pod,
Gradle and licence in `apps/mobile/DEPENDENCIES.md` (MOB-09).

---

## 2. Target shape

```
┌──────────────── React Native UI runtime (Hermes) ────────────────┐
│ apps/mobile: index.js → App.tsx (providers, navigation)          │
│   @viewdocs/ui-native screens ── @viewdocs/react hooks           │
│   createRemoteViewer(transport)          UI-side adapters:       │
│                                          picker, clipboard,      │
│                                          Linking, AppState       │
└───────────────│ protocol frames (MOB-11) │ control messages ─────┘
┌───────────────▼──────── background runtime (spike T1) ───────────┐
│ apps/mobile/src/engine/host.ts (composition root)                │
│   createViewer({ engine: createTsEngine(), files, store, … })    │
│   serveViewer(masked viewer, transport)                          │
│   host adapters: FileSource (read-only, app sandbox),            │
│   KeyValueStore (settings file), font pack, log sink             │
└──────────────────────────────────────────────────────────────────┘
```

This is the desktop process model (ADR 0020) moved onto threads: the UI never imports the engine or core services, it only
sees file **tokens**, never paths (desktop `masked-viewer.ts`), and everything that reads a document runs off the UI thread.

```
apps/mobile/                       @viewdocs/mobile (MOB-06)
├── index.js  app.json  metro.config.js  babel.config.js  react-native.config.js  tsconfig.json
├── .detoxrc.js  DEPENDENCIES.md  README.md
├── ios/  android/                 committed native projects
├── scripts/                       build-engine-bundle, verify-engine-bundle, verify-no-e2e, gen-file-types, …
├── src/
│   ├── App.tsx                    providers → navigation → ViewerRoot (ui-native)
│   ├── navigation/                route names, param types, the stack
│   ├── engine/                    host.ts (background runtime entry), platform.ts (MOBILE_PLATFORM), masked viewer
│   ├── runtime/                   start/stop the background runtime, transport, supervisor (MOB-10, 11, 13)
│   ├── adapters/                  UI-side: picker, clipboard, links, lifecycle, open-in
│   ├── shared/messages.ts         typed control messages (like desktop `src/shared`)
│   └── e2e/                       hooks.ts (no-op) · hooks.e2e.tsx · Overlay · commands · fixtures (E2E build only)
├── test/                          unit tests (Vitest for plain TS, Jest RN preset for components)
└── e2e/                           Detox: jest.config.js, jest.real.config.js, support/, specs/, real/, bin/
packages/ui-native/                @viewdocs/ui-native (MOB-20): theme, primitives, viewers, screens, Skia painters
docs/convention.md §21          Active platform convention (MOB-05)
```

---

## 3. Cards, step by step

Each card is one branch `task/MOB-nn-<kebab-title>` (convention §17) and one or more Conventional Commits with `Refs: MOB-nn`.
**Every card updates the documents it touches in the same branch** (the "Docs" line; §5 is the full matrix). Done means
`pnpm check` and `pnpm test` pass, plus the card's own checks.

### Phase A: decide (no app code merged)

**MOB-01 Spike T1: the background runtime.** On a `spike/mobile-runtime` branch (never merged), build a bare RN app that opens one
Word page, one slide and one sheet window through `createViewer` + `createTsEngine` on each candidate:

| Candidate | What it is | For | Against |
|---|---|---|---|
| A. `react-native-bare-kit` worklet | Bare runtime on its own thread; IPC byte stream; bundle made by a script | Working in `$VOX`; separate heap that can be stopped and restarted; engine is plain ES2022 | Not Hermes, so a second JS engine to support; bytes cross as a stream (needs a frame codec); native size; Android SoLoader fix |
| B. `react-native-worklets` worker runtime | A second Hermes runtime | Same JS engine as the UI and as the convention's Hermes job | Running a large module graph (not single worklet functions) there must be proven; buffer transfer must be measured |
| C. UI JS thread, time-sliced | Fallback named in architect §6.3 | No native code | No isolation; frames drop during layout; tighter limits |

Measure on one mid-range Android phone and one older iPhone (simulator numbers do not count): runtime boot, open → first page for
a 10-page Word file, a 50-slide deck and a 200,000-row CSV window, the time and copies for one 4 MiB bitmap to reach the screen,
peak memory, and whether a runaway document can be stopped without killing the app. **Exit:** architect §14.3 T1 criterion met for
the chosen candidate, numbers written into the ADR. Recommended order: A (known), then B, with C measured as the baseline.
Docs: architect §14.2 (T1 row → decided), §15 risk 3.

**MOB-02 Spike T2, mobile column.** Run the large-document cases of T2 on the chosen runtime on the same two devices; check
`limitsFor("mobile")`, `renderBudgetFor("mobile")` (16 MiB) and `searchLimitsFor("mobile")` against them and change the numbers in
`packages/core/src/formats/limits.ts` if the data says so (with a test). Docs: architect §11 budgets (mobile row), §14.2 T2.

**MOB-03 ADR 0011: mobile platform and engine host** (number reserved in architect §14.1). Records: React Native version (pinned,
new architecture on), Hermes for the UI, the T1 winner and its numbers, what runs on which runtime (§2 above), the transport and
codec, the adapter list, how the font pack reaches the host, and the **React version alignment**: React Native pins an exact
`react` version and the workspace is hoisted, so the workspace `react`/`react-dom`/`@types/react` are pinned to that version with
`pnpm.overrides` (desktop follows; one React major, convention §5.3). Also decides the component-test runner for `ui-native`
(Jest with the `react-native` preset and `@testing-library/react-native`; Vitest stays for plain TypeScript). Docs: architect §6.3
(Proposed → decided), §14.1 row, convention §2 (unit tests row), §5.4.

**MOB-04 ADR 0028: Detox for mobile end-to-end tests** (written as 0028). Replaces Maestro (convention §2, §15; architect §12 step 8). Reasons:
gray-box sync with the RN bridge and animations, specs in TypeScript in this repo, test names carry `[F-…]` ids for
`check:trace`, proven in `$VOX`. Limits written down: no physical iPhone/iPad (Detox drives the simulator only); system UI in
another process (document picker, share sheet, "Open in" chooser) cannot be tapped, so the app is entered through the E2E seam
and a launch URL instead, and the real system UI is a manual checklist (MOB-36). Docs: convention §2, §15, architect §12.

**MOB-05 `docs/convention.md` §21 (Active).** Like `convention.md` §20: folders and what each may import (UI runtime vs
background runtime), rules (no paths in the UI, no network in release, no Expo, no document content in logs, every native dependency
in `DEPENDENCIES.md`), build/run/test commands, the end-to-end suite table and test-writing rules, test hooks (only in the E2E build).
Filled as cards land; created now with the rules. Docs: convention platform table (Future → Active), docs/README.md.

### Phase B: scaffold

**MOB-06 Create `apps/mobile`.** `npx @react-native-community/cli init` at the ADR 0011 version into `apps/mobile`, then trim to
§2: package `@viewdocs/mobile` (private, `0.0.0`), display name "ViewDocs" (working name, convention "Placeholder names"), bundle
id / application id from the owner. iOS: deployment target from the RN version, `PrivacyInfo.xcprivacy`, no usage descriptions
(no camera, microphone, photos). Android: `minSdk` from the RN version, **no `INTERNET` permission in the release manifest** (the
debug manifest adds it for Metro and Detox), `network_security_config.xml` cleartext to `localhost`/`10.0.2.2` in debug only.
A grep check (`scripts/check-no-expo.mjs`, run by `pnpm check`) fails on any `expo` package or `use_expo_modules!`.
Done when `pnpm --filter @viewdocs/mobile ios` and `android` show the template screen. Docs: convention §1 and §3 (`[future]` →
`[now]`), architect §1 and §12 layout, `apps/mobile/README.md`.

**MOB-07 Monorepo wiring.** `metro.config.js` (watch the repo root, both `node_modules` paths, symlinks and package exports on,
`.js` relative imports resolved to `.ts`/`.tsx`, the E2E seam swap of MOB-33, a `cacheVersion` to bump when the resolver
changes), `babel.config.js` (RN preset; the Reanimated/worklets plugin last), `tsconfig.json` (extends the base, `jsx:
react-native`, `lib: ["ES2022"]`, RN types), Gradle `settings.gradle` / `app/build.gradle` and the `Podfile` find `react-native`
in the hoisted root (`$VOX` `resolveNodeModules`), React versions aligned per ADR 0011. `index.js` is an allowed default-export
entry (convention §7). Done when a debug build loads `@viewdocs/core` from the workspace and shows its version. Docs:
`docs/convention.md` §21 "Build".

**MOB-08 Repo tooling knows the new folders.** Root `package.json`: `typecheck` adds `packages/ui-native` and `apps/mobile`;
scripts `mobile:ios`, `mobile:android`, `e2e:ios`, `e2e:android`, `e2e:android:device`. `.dependency-cruiser.cjs`: new rules
`ui-native-allowed-deps` (core, react, ui-native, tokens, i18n), `ui-native-no-node`, `mobile-ui-not-engine` (only
`apps/mobile/src/engine/**` and tests may import `engine-ts`), and `ui-dom`/`ui-native` never import each other. `eslint.config.js`
applies the §8 render rule to `ui-native` and `apps/mobile`. `tools/check-trace.mjs` also walks `*.e2e.ts` (Detox specs) and
`*.test.tsx`. `tools/check-comments.mjs` already covers `apps/*/{src,scripts,e2e,test}`; confirm it ignores `ios/` and `android/`.
`.gitignore`: `ios/Pods`, `ios/build*`, `android/**/build`, `android/.cxx`, `e2e/.artifacts`. `pnpm-workspace.yaml`
`onlyBuiltDependencies` gains what the native packages need. Done when `pnpm check` is green with the empty app.
Docs: convention §2, §6 (rules), `packages/README.md`, `CLAUDE.md`/`AGENTS.md` (mobile commands).

**MOB-09 `apps/mobile/DEPENDENCIES.md` and attributions.** One row per native dependency (purpose, iOS Pod, Android Gradle, new
architecture support, Android 16 KB page-size support, licence). `ATTRIBUTION.md` rows for every bundled asset (icons, app icon,
fonts) so `pnpm check:assets` passes. Docs: convention §5.4.

### Phase C: the engine host

**MOB-10 Host entry and bundle.** `src/engine/host.ts` mirrors desktop `src/engine/host.ts`: `createTsEngine({ decodedImageBytes })`,
`createViewer({ … profile: "mobile", limits: limitsFor("mobile"), renderBudgetBytes: renderBudgetFor("mobile"), platform:
MOBILE_PLATFORM, yieldToHost })`, `maskViewer`, `serveViewer`. A build script bundles it for the T1 runtime and a verify script
checks the shipped bundle (exists, hash recorded, entry runs, no test code) and runs before every native build (`$VOX` lesson: check
the artifact, not the inputs). Done when the app logs "engine ready" on both OSes. Docs: mobile convention "Processes".

**MOB-11 Transport and frame codec.** A `Transport` (protocol §5.2) over the runtime's channel. If the channel carries bytes (A),
add a codec to `@viewdocs/protocol` (`encodeFrame` / `decodeFrame`: JSON head + binary payloads, length-prefixed, size-capped,
zod-validated after decode) with no platform API, so web can reuse it; bitmaps cross once, without base64. Unit tests round-trip
every frame shape; the existing `F-PROTO-*` tests also run over the codec transport. No method change, so `PROTOCOL_VERSION` stays.
Docs: architect §4.1 protocol row, convention §5.2.

**MOB-12 Adapters.** Host side: `FileSource.read` reads the app-sandbox copy read-only, `describe` returns name and current size
(recents check the hard limit first, F-VIEWER-12), ids are opaque tokens; `KeyValueStore` is a JSON settings file in the app's
support folder with atomic replace; `LogSink` writes redacted entries to the native log (no document text, no paths). UI side,
reached through typed control messages (`src/shared/messages.ts`): picker (`@react-native-documents/picker`, copy into the
cache, then hand the host a sandbox path), clipboard, `Linking.openURL` for a `SafeUrl`. Font pack: copied from
`@viewdocs/fonts` into the native bundle at build time, hashes checked against `manifest.json` at build time, read by the host at
boot. Done when a picked `.docx` opens and settings survive a restart. Docs: architect §4.4 (mobile column), §5.2 persistence.

**MOB-13 Supervisor and recovery.** Every call into the runtime is bounded; a bounded probe proves life after boot, after resume and
after any error; a failed probe marks the session dead and the UI shows `EngineStoppedState` with Restart; a restart policy caps
retries (move desktop's pure `restart-policy.ts` to core so both apps use one, with its tests). Done when killing the runtime
mid-render recovers or says so. Docs: architect §10.1 trust boundaries.

**MOB-14 Lifecycle and memory.** `AppState` `background` → `viewer.releaseMemory("high")` and UI caches drop; `active` → probe;
`memoryWarning` → release now; not on `inactive`. `@viewdocs/react` `use-memory-release` gets visibility from the host instead of
a DOM global (MOB-18). Done when a background/foreground cycle keeps the reader's place. Docs: mobile convention.

**MOB-15 `MOBILE_PLATFORM` and capability data.** `src/engine/platform.ts` from architect §4.5's Android/iOS columns:
`fonts.system`, `file-watch`, `multi-window`, `print`, `slides.presenter`: none; `text-selection`, `sheet.recalc`: partial;
`slides.media`: none until a bare-compatible player is chosen. The UI hides "none" (architect §4.5 UI rule). Docs: architect §4.5
table notes.

**MOB-16 The engine on the mobile runtime.** Run core's and the engine's contract suites on the T1 runtime: for A with the `bare`
command-line runtime on CI hosts, plus an in-app `selftest` command in the E2E build that runs the corpus on the device and
reports pass/fail. Add the Hermes compat job named in convention §15 if it does not exist yet. Docs: convention §15, architect §12
CI list.

### Phase D: shared code before the native UI

**MOB-17 Move DOM-free screen logic into core.** `ui-dom/src/logic` holds pager, go-to, fit, viewport, virtual list, sheet selection,
more-menu items, screen commands, palette ranking and formatting. Audit file by file; what has no DOM type moves to core
(`features/paged-view`, `features/grid-view`, or a new `features/viewer-ui`) with its tests and ids unchanged; keyboard maps and
class names stay in `ui-dom`. Convention §5.4: "shared logic that is not DOM/RN specific belongs in core". Done when `ui-dom`
imports the moved code from core and the desktop E2E suite passes. Docs: architect §4.3 modules table.

**MOB-18 `@viewdocs/react` runs under React Native.** Audit for DOM globals (`document`, visibility, `structuredClone`,
`requestIdleCallback`) and replace them with host inputs; add a Jest RN-preset test that renders the provider and loads one page
from a fake viewer. Docs: convention §5.3.

**MOB-19 Tokens and strings for React Native.** `ui-native/theme` builds theme objects from `@viewdocs/tokens` (light, dark, paper
colours) with a test that every token is used; the ICU formatter in `ui-dom/src/i18n.ts` moves to a shared pure place (core)
so `ui-native` uses the same `t()`. Docs: convention §16.

### Phase E: `@viewdocs/ui-native`

Every component is tested with Jest + Testing Library (RN) in `packages/ui-native/test/`, test names `[F-NATIVE-nn] …`. Screens
follow the design system's phone layout (desktop F-DESK-95..98 phone widths are the reference), with touch instead of keys.

**MOB-20 Package and primitives.** Package manifest (convention §5.8), theme provider, buttons, icon buttons (same icon set as
`ui-dom`, through `react-native-svg`), bottom sheet, modal dialog, toast, safe-area aware top bar and status bar.

**MOB-21 Bitmap view.** Draws engine RGBA bitmaps with `@shopify/react-native-skia` (image from pixel data, no PNG round trip).
Keeps the sharpness invariant of desktop F-DESK-180: request at on-screen device pixels (`PixelRatio`), draw 1:1.

**MOB-22 Paged viewer** (Word, PDF, vector, design). Virtualised list of page frames, pinch zoom and pan
(`react-native-gesture-handler` + `react-native-reanimated`), re-request at the exact scale once the zoom settles, tiles above the
maximum side, thumbnails drawer, page box and go-to, outline sheet, review markup and paper switches.

**MOB-23 Sheet viewer.** Skia painter drawing exactly what `features/grid-view` decided (architect §6.5): frozen panes, headings,
gridlines, merged cells, charts and pictures; tap and drag-handle selection; cell info sheet; tabs; quick stats; go-to.

**MOB-24 Slides.** Slide pager, slide grid, notes panel, slide show (full screen, landscape, tap and swipe advance, frames from the
engine, auto-advance).

**MOB-25 Dialogs and notices as data.** Password (with wrong-password and attempt limit), external-link confirm, large file, font
and reader warnings, properties, notifications, failed-open card, opening progress.

**MOB-26 Search.** Find bar with hits, stepping and did-you-mean; search across open documents and the command palette from core's
hybrid search (search-plan §4 "Mobile" lands here); outline filter.

**MOB-27 Home and settings.** Open button, recents with filter, empty and error states, theme (light/dark; the first launch takes the system's once and saves it), about with font
licences.

**MOB-28 Accessibility.** Every control has an accessibility label and role; page text exposed to screen readers from engine
text runs (reduced, architect §4.5); reduced motion respected; Dynamic Type for chrome text.

Docs for Phase E: `packages/README.md` row, architect §6.5 status paragraph and §13 mobile column, design `README.md` (mobile
deviations).

### Phase F: app shell and OS integration

**MOB-29 Composition and navigation.** `App.tsx`: safe area → host bridge → `ViewerRoot` from `ui-native`; native-stack navigation;
rotation and tablet layouts; Android back button behaves like the on-screen back.

**MOB-30 iOS "Open in".** Document types (UTIs) in `Info.plist` are **generated from core's format table** by
`scripts/gen-file-types.mjs` (desktop does the same for its file associations) with a check that the committed file matches.
An incoming file URL is copied into the sandbox and opened like a picked file. Done when a file sent from Files or another app
opens. Docs: mobile convention.

**MOB-31 Android `VIEW` and `SEND` intents.** Intent filters for the same MIME types, generated by the same script into
`AndroidManifest.xml`; `content://` data is copied into the sandbox through the picker library or a small native module (read-only,
size checked before the copy finishes). Done when "Open with ViewDocs" from a file manager opens the file, cold and warm. Docs:
mobile convention.

### Phase G: Detox end-to-end

**MOB-32 Install and configure Detox.** Dev dependencies `detox`, `jest`, `ts-jest`, `@types/jest` in `apps/mobile`.
`.detoxrc.js` copied from `$VOX` and renamed: apps `ios.e2e.debug|release`, `android.e2e.debug|release`, `ios.real.release`,
`android.real.release`; devices `simulator` (`DETOX_IOS_DEVICE`, default an iPhone, plus an iPad configuration), `emulator`
(`DETOX_AVD`), `attached` (`DETOX_ADB_NAME`); configurations `ios.sim.*`, `android.emu.*`, `android.att.*`, `*.real`. Build
commands set `VIEWDOCS_E2E=1` for the E2E kind only; architectures limited to the host's (`DETOX_IOS_ARCHS`,
`DETOX_ANDROID_ABIS`). Android: `androidTestImplementation('com.wix:detox:+')`, `DetoxTest.java` in `androidTest`,
`testBuildType` from `-DtestBuildType`, the Detox Maven folder resolved for the hoisted layout. iOS: `e2e/bin/applesimutils`
shim on `PATH` in the `e2e:ios*` scripts. `e2e/jest.config.js` (one worker, `ts-jest` isolated modules, Detox runner and
reporter), `e2e/jest.real.config.js`, `e2e/tsconfig.json`, artifacts in `e2e/.artifacts` (screenshots on failure, video on CI).
Scripts: `start:e2e`, `e2e:ios`, `e2e:ios:debug`, `e2e:android`, `e2e:android:debug`, `e2e:android:device`, `e2e:real:ios`,
`e2e:real:android`, `e2e:clean`. Done when an empty spec launches the app on both platforms.

**MOB-33 The E2E seam.** `src/e2e/hooks.ts` (production no-op: `Host` passes children through) and `hooks.e2e.tsx`, which Metro
resolves instead when `VIEWDOCS_E2E=1`. It mounts a small corner overlay: a one-line JSON command box and an always-mounted
`e2e-result` label answering `"<id>|<value>"`. Commands, mirroring the desktop hooks of convention §15:

| Command | Does | Desktop equivalent |
|---|---|---|
| `reset` | Clears settings, recents and caches; remounts the app | fresh `VIEWDOCS_DATA_DIR` |
| `open <fixture…>` | Writes embedded fixtures into the sandbox and opens them through the same `FileSource` path as a picked file | `VIEWDOCS_E2E_PICK` |
| `pick <fixture…>` | Answers the next picker call instead of the system picker | `VIEWDOCS_E2E_PICK` |
| `limits <json>` | Overrides the open limits (tiny files exercise the size paths) | `VIEWDOCS_E2E_LIMITS` |
| `engine fake <script>` | Uses `FakeDocumentEngine` for UI-only tests | `VIEWDOCS_E2E_FAKE_ENGINE` |
| `crash` | Stops the background runtime | `VIEWDOCS_E2E_ENGINE_CRASH` |
| `read <what>` | Returns cache sizes, the snapshot summary, or a digest and size of a shown bitmap (Detox cannot read Skia pixels) | `__viewdocsUiStats`, `pixelAt` |
| `selftest` | Runs the engine corpus on the device (MOB-16) | — |

Fixtures are generated from the desktop fixture scripts (`apps/desktop/e2e/make-fixtures.mjs`) into
`src/e2e/fixtures.generated.ts` (gitignored, E2E build only); large performance files are generated in the app by a command.
`scripts/verify-no-e2e.mjs` bundles once with and once without the flag and fails if the release bundle contains a seam sentinel.
Command logic (`commands.ts`, `controller.ts`) is RN-free and unit-tested.

**MOB-34 Driver.** `e2e/support/driver.ts` from `$VOX`: `byLabel(…).atIndex(0)`, `byId`, `tapLabel`, `seeText`, `seeId`,
`scrollUntilVisible`, `unsynced()` for progress and spinners, `command()` with sequence ids, `launchFresh()`, `openFixture()`,
`readStats()`, uppercase-heading helper. New interactive elements get a unique `testID` or label (rule in mobile convention).

**MOB-35 Specs.** One file per area, every test named `[F-MOB-nn] …` (§4):

| Spec | Covers |
|---|---|
| `01-home` | home screen, open, recents (newest first, reopen, clear, missing file), failed open per problem, size limits |
| `02-word` | first page drawn, scrolling and virtualisation, thumbnails, go-to, pinch zoom and re-render, tiles at high zoom, outline, links, review markup, paper |
| `03-sheet` | grid, selection, tabs, frozen header, far rows on demand, go-to, search in cells, cell links, charts and pictures |
| `04-slides` | pager, slide grid, notes, slide show (advance, hidden slides, end, auto-advance) |
| `05-other-kinds` | PDF, vector and design files open and draw |
| `06-dialogs` | password (wrong, cancel, limit), link confirm, large file, warnings, properties, notifications |
| `07-search` | find bar, did-you-mean, search across documents, palette, outline filter |
| `08-layout` | phone and tablet, rotation keeps the place, dark theme with white pages, Android back button, safe areas |
| `09-lifecycle` | background and return, memory warning, runtime crash and recovery, restart gives up after the cap |
| `10-open-in` | a launch URL / VIEW intent opens the file; an unsupported file is refused with a message |
| `11-performance` | first page and jump budgets (MOB-37), bounded caches after a long scroll |
| `12-visual` | screenshots of key screens compared with per-device baselines (`element.takeScreenshot` + pixel compare) |
| `real/00-boot` | **shipping build, no seam:** cold start five times, background and return, open a bundled sample |

**MOB-36 Run matrix and manual checklist.** iOS simulator (iPhone and iPad), Android emulator (API 35, arm64 on Apple silicon),
attached Android phone. Not automatable and kept as a manual release checklist in the mobile convention: the system document
picker, "Open in" from Files and another app, a physical iPhone, low-memory devices. Docs: mobile convention "End-to-end suite".

### Phase H: performance and release

**MOB-37 Performance and memory on devices.** Budgets per platform (from architect §11, revised by MOB-02): first page of a normal
Word file, jump to the end of a long one, sheet first paint and far jump, slide show frame time, peak memory. A `bench` overlay
command and `e2e/bench.mjs` print the numbers; findings go to `issue/mobile-performance.md`. The `11-performance` spec enforces
loose thresholds as desktop's `09-performance` does.

**MOB-38 Packaging.** App icon and launch screen (with attributions), version bump script, signing from files outside the repo
(`~/.gradle/gradle.properties`, Xcode automatic signing), Hermes bytecode, release manifests without network permission, privacy
manifest, Android 16 KB page-size check of every native library, TestFlight and Play internal track (architect §12 "Delivery").
Docs: mobile convention "Packaging".

### Phase I: close

**MOB-39 Documentation sweep.** Walk the §5 matrix and confirm each row landed; mark this plan's cards done; move planned ids into
the trace-checked tables; record the verification run (counts of unit tests and Detox tests per platform) like
desktop-app-plan §5.

---

## 4. Feature ids

Ids are written here in back-quotes on purpose: `pnpm check:trace` reads every `| F-… |` first-column row in `docs/plan/` and
fails until a test carries the id. **A card moves its ids into a plain table row when it adds their tests.**

| Range | Area | Card | Test location |
|---|---|---|---|
| `F-MOB-01`…`09` | Host: boot, transport and codec, adapters, masked tokens, supervisor, lifecycle, capabilities | MOB-10…15 | `apps/mobile/test/` |
| `F-MOB-10`…`19` | E2E seam: commands, controller, release bundle has no seam | MOB-33 | `apps/mobile/test/` |
| `F-MOB-20`…`99` | User-visible scenarios, one per Detox test (§3 MOB-35 table, numbered in spec order) | MOB-35 | `apps/mobile/e2e/specs/*.e2e.ts` |
| `F-NATIVE-01`…`40` | `ui-native` components and screens | MOB-20…28 | `packages/ui-native/test/` |
| existing ids | Moved logic keeps its `F-UI-*` ids | MOB-17 | `packages/core/test/` |

Ids that have a test now (each row is a plain table row, so `pnpm check:trace` requires its test). Detox ids were each verified on the iOS
simulator (iPhone 17, iOS 26.5); Jest and Vitest ids run in `pnpm test`.

| Id | Behaviour | Card | Test | Status |
|---|---|---|---|---|
| F-MOB-01 | boots core and the real engine, opens a Word file from the sandbox and renders its first page as pixels | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-02 | the viewer works over the direct transport the UI runtime uses: frames cross it and answers come back, without structuredClone | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-03 | describes a path by name and size, reads it, and maps device errors to typed errors without the path | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-04 | the UI sees opaque tokens, never sandbox paths: recents carry tokens and an unknown token is refused | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-05 | the first three exits within a minute restart the host after 0, 500 and 2000 ms, and the fourth gives up | MOB-10…15 | `packages/core/test/features/host-policy.test.ts` | done |
| F-MOB-06 | releasing memory leaves open documents readable and the host's bitmap cache empty | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-07 | the mobile platform hides what a phone cannot do: no print, presenter view, system fonts, file watching or windows | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-08 | with nothing pending the indexer waits one turn of the event loop and goes on | MOB-10…15 | `packages/core/test/features/host-policy.test.ts` | done |
| F-MOB-09 | an end-to-end override of the open limits reaches the engine: a tiny file becomes a large one | MOB-10…15 | `apps/mobile/test/` | done |
| F-MOB-10 | parses plain JSON and the hex form the driver sends (iOS turns typed quotes into curly ones) | MOB-33 | `apps/mobile/test/` | done |
| F-MOB-11 | executes each command against the app and answers with its own id so a stale answer is never mistaken for it | MOB-33 | `apps/mobile/test/` | done |
| F-MOB-12 | queues picker answers in order and cancels when none is queued (system UI cannot be driven) | MOB-33 | `apps/mobile/test/` | done |
| F-MOB-13 | the About credits list each bundled font family once, with its styles, licence and what it stands in for, read from the font pack's manifest | MOB-27 | `apps/mobile/test/` | done |
| F-MOB-14 | the version the settings sheet shows is the Android versionName | MOB-27 | `apps/mobile/test/` | done |
| F-MOB-20 | a fresh install shows the home screen with the open button, the supported formats and no recent files | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-21 | the Open file button asks the picker and opens what it answers: the first page is drawn | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-22 | a cancelled picker leaves the home screen as it was | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-23 | an opened file is remembered: it is listed newest first on the home screen after the app restarts | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-24 | the first page is drawn and the chip says which page of how many is being read | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-25 | scrolling moves the page chip on: after a long scroll the chip no longer says page 1 | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-26 | the page box goes to a page, and an unknown page keeps the box open | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-27 | the drawer shows page thumbnails; choosing one goes to that page and closes the drawer | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-28 | the outline lists the headings; choosing one goes to its page | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-29 | pinching out zooms in: the zoom grows and the page is drawn again at the new scale | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-30 | the More sheet changes the paper; reopening it shows the new value | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-31 | the properties dialog names the file and its page count, and closing the file returns to the home screen | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-32 | a link in the document asks before opening, shows its address, and opens it in the browser only after Open link | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-33 | a workbook opens on its first sheet: the grid is drawn, A1 is selected and the sheet tabs are listed (hidden sheets marked) | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-34 | tapping the grid selects the cell under the finger | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-35 | go to a cell names it, and the formula bar shows its formula | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-36 | a reference that names no cell keeps the box open | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-37 | the sheet tabs switch sheets, and a new sheet starts at A1 | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-38 | far rows load on demand: row 150,000 of a 200,000-row sheet is reached at once and only its cells are held | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-39 | a workbook of text-only formats (CSV) opens as a sheet | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-40 | the More sheet offers gridlines and recalculation for a workbook | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-41 | the first slide is drawn and the bottom bar says 1 / 3 | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-42 | Next and Previous step through the slides and stop at the ends | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-43 | the slide grid lists every slide; choosing one goes to it and closes the grid | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-44 | speaker notes are shown from the More sheet, read-only, for the slide being read | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-45 | Present starts a full-screen show: Next plays the click animations and then moves on (skipping the hidden slide), and Exit returns to the document | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-46 | a PDF opens and its first page is drawn | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-47 | a vector art file opens and its artboard is drawn | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-48 | an interface design opens and its first screen is drawn | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-49 | a plain text file opens as a document and a Markdown file draws its heading | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-50 | a file whose extension lies is routed by its content: a workbook saved as .docx opens as a sheet | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-51 | a password-protected file asks for the password; a wrong one says so and asks again; the right one opens it | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-52 | cancelling the password dialog opens nothing and returns to the home screen | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-53 | a file above the soft size limit asks before it is read; cancelling reads nothing | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-54 | a file above the hard limit is refused with a message naming the limit | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-55 | a file that is not a document and an old binary file each say what is wrong; Choose another file returns to the picker | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-56 | a document the reader approximated says so once: the warnings dialog lists what changed and OK closes it | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-57 | the find bar counts the matches of a query and steps through them | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-58 | a query that matches nothing says so, and the arrows are disabled | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-59 | a search hit in a workbook selects its cell and names the cell in the address box | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-60 | rotating to landscape keeps the page being read, and the pages are drawn again for the new width | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-61 | the dark theme changes the app, not the paper: the theme is saved and the pages stay drawn | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-62 | the status bar and the top bar do not overlap: the file chip is reachable below the system clock | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-64 | going to the background and coming back keeps the reader's place and the document | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-65 | a memory warning empties the host's bitmap cache and the document stays readable | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-66 | when the engine dies the app recovers: it restarts, says so, and the document can be opened again | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-67 | an engine that keeps dying is given up on after three restarts: the stopped screen offers Restart, which starts it again | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-68 | a liveness probe on a healthy engine answers true and changes nothing on screen | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-80 | cold starts of the shipping build show the home screen every time, with nothing recent and none of the test seam | MOB-35 | `apps/mobile/e2e/real/` | done |
| F-MOB-81 | going to the background and coming back leaves the home screen as it was (shipping build) | MOB-35 | `apps/mobile/e2e/real/` | done |
| F-MOB-82 | the formula bar's chevron opens the formula text to every line and closes it again | MOB-35 | `apps/mobile/e2e/specs/` | done |
| F-MOB-83 | the home top bar opens the settings sheet with its four groups, and Done closes it | MOB-35 | `apps/mobile/e2e/specs/` | written, not run |
| F-MOB-84 | the theme chips save the choice at once, and the saved theme is still there after the app restarts | MOB-35 | `apps/mobile/e2e/specs/` | written, not run |
| F-MOB-85 | paper, layout and the three switches are saved as the stored settings they stand for; a phone offers no two-page layout | MOB-35 | `apps/mobile/e2e/specs/` | written, not run |
| F-MOB-86 | clearing the recent files asks first: Cancel keeps the list, Clear empties it, and the files are not touched | MOB-35 | `apps/mobile/e2e/specs/` | written, not run |
| F-MOB-87 | About shows the version and opens the bundled fonts with their licences; Back returns to the settings | MOB-35 | `apps/mobile/e2e/specs/` | written, not run |
| F-NATIVE-01 | a theme carries every colour of its token set and the shared spacing, radii, sizes and type scale | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-02 | with no saved choice the system decides, and a saved light or dark choice wins over it | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-03 | fills placeholders and plural branches from the shared catalog; an unknown key shows itself | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-04 | the mobile strings are in the catalog and none is empty, apart from the silent 'cancelled' error | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-05 | a button calls back when pressed and not when disabled | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-06 | the password dialog keeps Open disabled until something is typed, passes the text on, and says when it was wrong | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-07 | the link and large-file questions show what they are about and answer yes or no | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-08 | the warnings dialog lists each kind once and adds the replaced fonts only when the reader did not report them | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-09 | the home state offers Open file and lists the recent files with their age; choosing one opens it by its token | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-10 | an error says what is wrong and offers Try again only while the file is known | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-11 | the items depend on the kind, never exceed eight, and leave out the keyboard shortcuts on a phone | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-12 | the formula is selectable text; the chevron opens it to the whole text and closes it again | MOB-20…28 | `packages/ui-native/test/` | done |
| F-NATIVE-13 | a segmented control marks the chosen chip as checked and reports a different choice, never the chosen one again | MOB-27 | `packages/ui-native/test/` | done |
| F-NATIVE-14 | a switch says whether it is on and reports the opposite when pressed | MOB-27 | `packages/ui-native/test/` | done |
| F-NATIVE-15 | the settings sheet has the design's groups and rows, saves each choice at once as one stored setting, asks before clearing the recent list, and opens the bundled fonts and the version | MOB-27 | `packages/ui-native/test/` | done |
| F-NATIVE-16 | the layout choices and the words of the fonts page come from the device and the catalog | MOB-27 | `packages/ui-native/test/` | done |

---

## 5. Documents to update (matrix)

| Document | Change | Card |
|---|---|---|
| `docs/adr/0011-mobile-platform.md` | new: RN version, runtime, threads, transport, adapters, React pin, test runners | MOB-03 |
| `docs/adr/0028-detox-mobile-e2e.md` | new: Detox replaces Maestro, limits (number 0026 was taken) | MOB-04 |
| `docs/architect.md` | §1 status; §4.1 protocol codec; §4.3 moved logic; §4.4/§4.5 mobile notes; §5.2 persistence; §6.3 decided design; §6.5 status; §10.1; §11 mobile budgets; §12 layout, CI (Maestro → Detox), delivery; §13 mobile column; §14.1 ADR 0011, 0026; §14.2 T1, T2 resolved; §15 risk 3; §16 phase 6 | MOB-01…39 |
| `docs/convention.md` | platform table (mobile Active); §1 status; §2 E2E and unit-test rows; §3 `[now]` for `apps/mobile`, `ui-native`, `docs/mobile`; §5.3–5.4; §6 new rules; §15 mobile row and test hooks; §16 | MOB-03…19 |
| `docs/convention.md` §21 | new, Active | MOB-05, then every card |
| `docs/README.md` | index: this plan, `convention.md` §21, new issue file | MOB-05, MOB-37 |
| `docs/plan/search-plan.md` §4 | "Mobile and web" → mobile done | MOB-26 |
| `docs/plan/desktop-app-plan.md` §4 | "touch pinch on mobile widths" points here | MOB-22 |
| `docs/design/README.md` | mobile deviations and touch targets | MOB-20…28 |
| `docs/issue/mobile-follow-ups.md`, `issue/mobile-performance.md` | new | MOB-36, MOB-37 |
| `packages/README.md` | `ui-native` row; mobile commands | MOB-08, MOB-20 |
| `apps/mobile/README.md`, `DEPENDENCIES.md` | new | MOB-06, MOB-09 |
| `CLAUDE.md`, `AGENTS.md` | mobile commands, "no Expo", Detox run lines | MOB-08, MOB-32 |
| `.dependency-cruiser.cjs`, `eslint.config.js`, `tools/check-trace.mjs`, root `package.json`, `pnpm-workspace.yaml`, `.gitignore` | rules and scripts for the new folders | MOB-08 |
| `tools/trace-exemptions.json` | only with the owner's approval | — |

---

## 6. Risks

1. **Runtime choice (T1).** Candidate A puts the engine on a second JS engine (Bare), not Hermes; B is newer. Either way the
   contract suite must run on what ships (MOB-16).
2. **Memory.** Android kills backgrounded apps holding large buffers (`$VOX` issue 002). Mobile budgets are small; MOB-14 and
   MOB-37 own it.
3. **iOS has no JIT for third-party JS engines.** Layout of long Word files and recalculation may be slow; limits and lazy
   layout are the levers, measured in MOB-02.
4. **React version alignment.** React Native pins an exact React; the hoisted workspace forces one copy (ADR 0011).
5. **Native dependency churn** (new architecture support, 16 KB pages, RN upgrades). Every dependency is a `DEPENDENCIES.md` row
   and an RN upgrade is an ADR (convention §5.4).
6. **Detox limits.** No physical iPhone, no out-of-process system UI; covered by the seam, launch URLs and a manual checklist.
7. **Two UI packages drifting.** Logic lives in core (MOB-17); both UIs read the same state; visual baselines on both.

## 7. Not in this round

iOS share extension and Files provider extension, slide media playback, presenter view, print and PDF export of the view, system
fonts, multi-window on iPad, a web build of `ui-native`, store listings.

---

## 8. Status by card (2026-11-13)

Legend: **done** = built and verified here; **partial** = built, with the gap named; **not done** = not started. "iOS" means the iOS
simulator (iPhone 17, iOS 26.5); nothing was run on a physical device, an iPad or Android.

| Card | Status | Notes |
|---|---|---|
| MOB-01 Spike T1 | partial | Candidate C (UI thread, time-sliced) runs the real engine on Hermes: boot 119 ms, open 106 ms, first page 234 ms (simulator, development build; does not count for the criterion). A rejected (needs `bare-stow`), B not measured. **Devices not measured.** |
| MOB-02 Spike T2, mobile column | not done | `limitsFor("mobile")` is unchanged and unmeasured on a phone |
| MOB-03 ADR 0011 | done | [`adr/0011-mobile-platform.md`](../adr/0011-mobile-platform.md); React Native 0.88.1, no React override needed |
| MOB-04 Detox ADR | done | written as [`adr/0028-detox-mobile-e2e.md`](../adr/0028-detox-mobile-e2e.md) |
| MOB-05 mobile convention | done | [`convention.md` §21](../convention.md) |
| MOB-06 create `apps/mobile` | partial | iOS builds and runs; Android is the template project (release `INTERNET` removal, `network_security_config` not done). `check:mobile` forbids Expo |
| MOB-07 monorepo wiring | done (iOS) | Metro watches the repo root, resolves `.js` to sources, consumes built `dist/` |
| MOB-08 tooling | done | typecheck, boundaries (4 rules), lint overrides, trace reads `*.e2e.ts`, Vitest/Jest split |
| MOB-09 DEPENDENCIES | done | [`apps/mobile/DEPENDENCIES.md`](../../apps/mobile/DEPENDENCIES.md); no new bundled assets, so no attribution rows |
| MOB-10 host entry | done | `src/engine/host.ts`; runs in the UI runtime, so there is no separate bundle or verify script |
| MOB-11 frame codec | not done | not needed while the host shares the JS thread (direct transport); needed for a byte-stream or worker runtime |
| MOB-12 adapters | done (iOS) | sandbox reads, atomic settings, picker, clipboard, links, fonts copied at build time; settings and recents survive a restart (F-MOB-23) |
| MOB-13 supervisor | done | probe, back-off, give-up after three, stopped screen, Restart (F-MOB-05, 66, 67); `nextRestart`/`createYield` moved to core |
| MOB-14 lifecycle and memory | partial | background release after a delay, `releaseMemory("suspend")` on the memory-warning command, place kept across background (F-MOB-64, 65). The native `memoryWarning` event is wired to the UI cache trim and `releaseMemory("suspend")` but only the command path is covered by a test |
| MOB-15 `MOBILE_PLATFORM` | done | F-MOB-07 |
| MOB-16 engine on the mobile runtime | partial | the real engine runs the host tests on Node (F-MOB-01…09) and the app on Hermes; no Hermes contract-suite job and no in-app `selftest` |
| MOB-17 shared logic in core | partial | moved: fit, pager, viewport, virtual list, go-to, sheet selection, byte formatting, outline rows, recents filter, restart and yield policies, ICU formatter, icon paths (tokens). Not moved: palette ranking, keys, screen commands |
| MOB-18 `@viewdocs/react` on RN | done | runs unchanged under React Native (notifications and search handoff hooks moved in from ui-dom) |
| MOB-19 tokens and strings | done | theme from tokens (F-NATIVE-01, 02), shared `t()` (F-NATIVE-03, 04), `mobile.json` catalog |
| MOB-20 package and primitives | done | theme, text, buttons, sheets, dialogs, toasts, top bar, icons |
| MOB-21 bitmap view | done | Skia from RGBA, 1:1 at device pixels |
| MOB-22 paged viewer | done | pinch with preview, settle-then-sharpen, tiles at high zoom, thumbnails, outline, go-to, links, markup and paper. Not done: text selection and copy by long press |
| MOB-23 sheet viewer | partial | Skia painter (desktop's rules through a Canvas2D-shaped context), frozen panes, tap selection, tabs, go-to, formula bar, far rows, search hits, links. Charts and pictures are wired (`object-images.ts`) but not covered by a test; no drag-handle selection |
| MOB-24 slides | done | pager, grid, notes, slide show with the engine's frames. No media (declared `none`) |
| MOB-25 dialogs | done | password (wrong, cancel), link, large file, warnings, properties, failed open, opening progress |
| MOB-26 search | partial | find bar, hits, stepping, did-you-mean, outline filter. The command palette and search across documents are not built |
| MOB-27 home and settings | done, device run pending | home with open, recents (filter, clear), errors, and the settings sheet of the design (Settings button in the home top bar): theme, paper, layout, markup, gridlines, status bar, Clear recent files (asks first), About with the bundled fonts and the version (F-NATIVE-13…16, F-MOB-13, 14 pass; the Detox cases F-MOB-83…87 are written and not yet run on a device) |
| MOB-28 accessibility | partial | labels and roles on every control, live regions for notices, reduced motion respected. Page text for screen readers and Dynamic Type checks are not done |
| MOB-29 composition and navigation | partial | one shell and screens by kind; no navigation stack, no Android back handling, tablet layout only offers spreads |
| MOB-30 iOS "Open in" | not done | |
| MOB-31 Android intents | not done | |
| MOB-32 Detox config | done (iOS) | iPhone and iPad configurations, Android configured but not run |
| MOB-33 E2E seam | done | `reset`, `open`, `pick`, `limits`, `crash`, `probe`, `memwarn`, `read`; the release bundle contains none of it (`verify:no-e2e`). No `engine fake` or `selftest` yet |
| MOB-34 driver | done | |
| MOB-35 specs | partial | `01`…`09` (48 tests) pass in one run on the iPhone simulator (Debug build, 1452 s); `real/00-boot` (2 tests) passes on a Release build without the seam. Not written: `10-open-in`, `11-performance`, `12-visual` |
| MOB-36 run matrix | partial | iPhone simulator, and the Android emulator (debug build, 2026-11-17); no iPad run, no physical device; manual checklist is in the convention |
| MOB-37 performance on devices | not done | |
| MOB-38 packaging | partial | done 2026-11-17: icons and launch screens (iOS and Android), release manifests without network or storage permission, upload-key signing config, Hermes path, version script, 16 KB check, store kits and text check. 2026-11-17 (later): R8 on in release (Play's DEX obfuscation warning); the Android 15 edge-to-edge warning is down to React Native and react-native-screens code (see the convention). Left for the owner: upload key, Apple team, accounts, URLs, first upload; iOS screenshots, devices |
| MOB-39 documentation sweep | partial | this section, the ADRs, the convention, README and DEPENDENCIES; `docs/design/README.md` and `search-plan.md` §4 not updated |

