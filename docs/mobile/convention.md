# Mobile convention (`apps/mobile`, `packages/ui-native`)

Status: **Active.** Adds to [`../convention.md`](../convention.md); it may not relax it. Decisions: [ADR 0011](../adr/0011-mobile-platform.md)
(platform, runtime, host), [ADR 0028](../adr/0028-detox-mobile-e2e.md) (Detox). Plan: [`../plan/mobile-app-plan.md`](../plan/mobile-app-plan.md).

Mobile is **bare React Native 0.88, new architecture, Hermes**. No Expo. The native projects (`ios/`, `android/`) are committed and
configured in Xcode and Gradle files.

## Processes and folders

| Folder | Runs in | May import | Must not |
|---|---|---|---|
| `apps/mobile/src/engine` | the engine host (today the UI's JavaScript thread, behind a `Transport`) | `core`, `engine-ts`, `protocol`, `engine/host-io` | touch a native module, the file system, the clipboard or the network (it receives them as `HostIo`) |
| `apps/mobile/src/runtime` | UI runtime | `core`, `protocol`, `engine/host` (to start it) | decide anything about documents |
| `apps/mobile/src/adapters` | UI runtime | React Native, native modules, `core` types | hold viewer logic; log document content |
| `apps/mobile/src/e2e` | UI runtime, **E2E build only** | anything above | be reachable from a shipping bundle |
| `apps/mobile/src/App.tsx`, `index.js` | UI runtime | `ui-native`, `react`, `core`, adapters | import `engine-ts` |
| `packages/ui-native` | UI runtime | `core` (types and pure layers), `react`, `tokens`, `i18n`, RN libraries | import the engine, a transport, `ui-dom` or Node |

Boundaries are enforced by dependency-cruiser (`ui-native-allowed-deps`, `ui-dom-not-native`, `mobile-ui-not-engine`,
`mobile-no-desktop-ui`) and `pnpm check:mobile` (no Expo anywhere).

## Rules

1. **View only.** No write, save, export, share-out or print path. Files come in (picker, "Open in", Android VIEW intents); nothing
   goes out except a confirmed external link and copied text. `saveDocuments` of the picker library is never imported.
2. **The UI never sees a path.** File ids in snapshots are per-session tokens (`engine/masked-viewer.ts`); the host resolves them.
   Picked files are copied into the cache first; the host reads that copy, read-only.
3. **No network in a shipping build.** The release manifests carry no `INTERNET` permission and no usage descriptions; Metro and Detox
   need the network only in debug. Nothing in a document is fetched.
4. **No document content, paths or passwords in logs.** Logging goes through core's `Log` to `adapters/native-log-sink.ts`, the one
   file allowed to call `console` (ADR 0011 §9).
5. **No Expo.** Every native dependency is a row of [`apps/mobile/DEPENDENCIES.md`](../../apps/mobile/DEPENDENCIES.md): purpose, iOS Pod,
   Android Gradle, new-architecture support, 16 KB page-size support, licence. A React Native upgrade is an ADR.
6. **Heavy work is the host's.** The UI runtime never calls `engine-ts` or core services. It uses the viewer proxy
   (`createRemoteViewer`) through `@viewdocs/react` hooks. A call into the host is bounded; the supervisor proves it is alive.
7. **Pixels are 1:1.** A page is requested at its on-screen device pixels (`PixelRatio`) and drawn 1:1 (desktop F-DESK-180). The
   layout plan (`layoutPages` with `devicePixelRatio`) and the bitmap request use the same `planBitmap`.
8. **Touch targets are 44 pt**; icon buttons carry a label (it is the accessible name and the test label).
9. **Rendering rule §8 applies** to every `.tsx` here (ESLint). **Inline step comments §7.1 apply** to everything, including Detox specs.
10. **Test hooks exist only in the E2E build** (`VIEWDOCS_E2E=1`). `scripts/verify-no-e2e.mjs` bundles with and without the flag and fails
    if the release bundle contains a seam sentinel.

## Build and run

```text
pnpm install
pnpm typecheck                      # builds packages/*/dist: Metro consumes the built packages
pnpm --filter @viewdocs/mobile ios  # development build in the simulator (Metro on :8081)
pnpm --filter @viewdocs/mobile start:e2e   # Metro for the E2E debug build (VIEWDOCS_E2E=1, cache reset)
```

- **Metro resolves workspace packages to their built `dist/`.** After changing a package under `packages/`, run `pnpm typecheck` (or
  `tsc -b`) before reloading the app, or the app runs the old code.
- Hoisted install (`node-linker=hoisted`): `metro.config.js` watches the repo root and resolves `.js` relative imports to `.ts`/`.tsx`.
- Native changes (a new native dependency): `cd apps/mobile/ios && pod install`, then rebuild. The iOS font and fixture resources are
  copied by the `Copy ViewDocs resources` run-script phase (`scripts/copy-resources.mjs`).
- Node for Xcode script phases comes from `ios/.xcode.env` and the machine-local `ios/.xcode.env.local`.

## End-to-end suite

Run from `apps/mobile`. iOS simulator (iPhone 17 on iOS 26.5 by default; `DETOX_IOS_DEVICE`, `DETOX_IOS_OS` override):

```text
pnpm e2e:ios:debug         # build the E2E app (Debug, needs `pnpm start:e2e` running) and run every spec
pnpm e2e:ios               # the same against a Release build: the JS bundle is embedded, no Metro needed
pnpm e2e:ios:tablet        # iPad Air 11-inch (M4)
pnpm e2e:real:ios          # shipping build, no seam: e2e/real
```

Android emulator (the AVD is `Pixel_5_API_35`; `DETOX_AVD` overrides). Needs `ANDROID_HOME`, an emulator that is already booted
(give it 3 GB: `emulator -avd Pixel_5_API_35 -memory 3072`, the AVD's own 1.5 GB is too small for the large fixtures) and `pnpm start:e2e`
running. The debug build is the only Android configuration run so far:

```text
DETOX_ANDROID_ABIS=arm64-v8a pnpm e2e:android:debug    # arm64 only: the emulator on Apple silicon; halves the native build
```

What differs on Android (each is handled in the suite; do not undo it):

- **Resources are APK assets, not files.** `copyViewdocsResources` (`android/app/build.gradle`) runs `scripts/copy-resources.mjs` into the
  APK's assets; the host reads fonts and fixtures through `src/adapters/bundle-assets.ts` (`MainBundlePath` does not exist on Android).
- **A dialog is a separate window.** Detox searches only the top window, so with a dialog up it cannot see `e2e-result`. The overlay also
  writes each answer to `cache/e2e-result.txt` and the driver reads it with `adb run-as` (debug builds only).
- **`toExist` fails on an ambiguous matcher** ("matches 4 views"): use `existsId` / `byIdAt`, which take the first match.
- **Detox has no pinch gesture on Android**, so `[F-MOB-29]` runs on iOS only and is reported as skipped on Android.
- **Idle limits are long in debug** (`DetoxTest.java`): the engine runs on the UI JS thread and opening the 200,000-row fixture holds it for
  about 90 s on the emulator.

| Spec | Covers | Ids |
|---|---|---|
| `01-home` | home, picker, recents, relaunch | F-MOB-20…23 |
| `02-word` | first page, scrolling, go-to, thumbnails, outline, pinch, More sheet, properties, links | F-MOB-24…32 |
| `03-sheet` | grid, selection, go-to, formula bar, tabs, far rows, CSV, gridlines | F-MOB-33…40 |
| `04-slides` | pager, grid, notes, slide show | F-MOB-41…45 |
| `05-other-kinds` | PDF, vector, design, text formats, renamed files | F-MOB-46…50 |
| `06-dialogs` | password, large file, hard limit, failed opens, warnings | F-MOB-51…56 |
| `07-search` | find bar, no results, cell hits | F-MOB-57…59 |
| `08-layout` | rotation keeps the place, theme, top bar below the status bar | F-MOB-60…62 |
| `09-lifecycle` | background and return, memory warning, engine crash, give-up and Restart, liveness probe | F-MOB-64…68 |
| `real/00-boot` | the shipping build with no seam: cold starts, background | F-MOB-80, 81 |

Test-writing rules:

- Names are `[F-MOB-nn] behaviour sentence`; `pnpm check:trace` reads them.
- Open documents with `openFixture(name)` (desktop's fixtures); a dialog the open raises is answered through `pickFixture` + the
  "Open file" button (the app awaits the open; the `open` command would wait for the dialog).
- Containers (`screen-*`) are asserted with `toExist`; leaves with `toBeVisible`. **Skia canvases are neither visible nor readable to Detox:**
  use `seeDrawnPage()`, which also checks that a bitmap reached the UI cache.
- New interactive elements get a unique `testID` (`<area>-<thing>`, kebab-case) and an accessibility label.
- The seam's commands (`reset`, `open`, `pick`, `limits`, `crash`, `probe`, `memwarn`, `read`) are in `src/e2e/commands.ts`.

### Manual release checklist (not automatable, MOB-36)

Detox cannot drive these: the **system document picker** (Files, iCloud, Drive), **"Open in"** from Files and from another app, a
**physical iPhone and iPad**, and **low-memory devices**. Before a release: pick each kind from Files; open from Mail and Files;
check the picker's cancel; run the app on the oldest supported iPhone and a 3 GB Android phone and open the large fixtures.

## Packaging (MOB-38, partly done)

What the repository holds is in `apps/mobile/store/README.md` (status, permission audit, owner-only steps) with a kit per store.

Done:

- **App icon and launch screen** on both platforms, from the project's own artwork (no third-party asset). iOS: `scripts/gen-ios-assets.mjs`
  writes the 1024 px opaque icon and the launch logo; Android: adaptive icon plus the Android 12+ splash (`values-v31`).
- **Release manifests without network or storage permission.** `INTERNET` and the localhost cleartext rule are in `src/debug` only; the Android
  build type `e2eRelease` (release code, debug key) reads that folder so Detox can drive a release-style build. It is never uploaded.
  iOS: no usage description in `Info.plist`.
- **Signing from files outside the repo.** Android: the upload key comes from `~/.gradle/gradle.properties`; the release build never uses the
  debug key unless `-PviewdocsDebugSigning=true` is passed (local checks only), and `bundleRelease` stops without a key. iOS: automatic
  signing with the team chosen in Xcode.
- **Hermes bytecode** in release (`hermesCommand` points at the `hermes-compiler` package: the React Native default path does not exist in
  this monorepo).
- **R8 (minify, obfuscate, shrink resources)** in release (`enableProguardInReleaseBuilds = true`). Google Play flags an app whose DEX code is
  under 25% obfuscated. 79% of the classes are renamed now (3078 of 3870 in the mapping file). `app/proguard-rules.pro` keeps only the Java side of
  JNI bindings that the libraries do not keep themselves (Skia, Reanimated, Worklets, screens' `NativeProxy`); a missing rule does not fail the
  build, the app crashes at the first call from native code, so after adding a native library run `pnpm e2e:real:android` and the Android
  release E2E (`e2eRelease` is `initWith release`, so it is minified too; it also reads `app/proguard-e2e-rules.pro`, the classes Detox
  reflects into by name, which the shipping bundle never reads). The obfuscation map is inside the `.aab`
  (`BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map`) and Play Console picks it up from there.
- **Edge-to-edge deprecations (Android 15)**: the app's own code, theme and manifest use none of the deprecated window APIs. R8 removed the
  copies in Material Components and `androidx.activity` (unreferenced code is dropped). What is left sits in libraries and cannot be removed
  from this repo: React Native `WindowUtilKt` (`setStatusBarColor`, `setNavigationBarColor`, `layoutInDisplayCutoutMode`, needed to make the
  bars transparent on Android 7 to 14) and react-native-screens `FormSheetDialog`. React Native 0.88.1 and screens 4.30.1 were the latest
  releases on 2026-11-17 and still contain them. Do not strip the calls with `-assumenosideeffects`: on Android 7 to 14 the status bar would
  turn opaque.
- **Versions**: `pnpm --filter @viewdocs/mobile version:set <name> [build]` writes Android and iOS together; `version:check` (part of
  `pnpm check:mobile`) fails when they differ.
- **Privacy manifest** (`PrivacyInfo.xcprivacy`) and the Android **16 KB** check (`scripts/check-16kb.mjs <file.apk|file.aab>`).
- **Store texts**: `scripts/check-store-text.mjs` (part of `pnpm check:mobile`) enforces the store limits and fails on a listing that
  promises "Open with" or another feature the app does not have.

Not done: iOS screenshots, a physical-device run, the first upload to the Play internal track and TestFlight. Open in / "Open with" (MOB-30, MOB-31) is a missing feature, not packaging, and no listing mentions it.

Building the Release configuration of the iOS app on a Mac with a Finder window open on `ios/Pods` can stop on `ENOTEMPTY`; see
`apps/mobile/store/ios/README.md`, "Building the Release configuration here".
