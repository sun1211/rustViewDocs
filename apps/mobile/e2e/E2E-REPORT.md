# ViewDocs Mobile E2E Test Report

Folder: `apps/mobile/e2e/`

## What these tests are

- **E2E (end-to-end)** tests install the real mobile app on an iOS simulator or Android emulator, tap through the real screens, and check what the user sees.
- **Detox** is the framework that drives the app on the device.
- **Fixture** means a test document generated before the run (`e2e:fixtures`).
- **Real** tests (`e2e/real/`) run the shipping build with no test hooks. The other specs run an E2E build that has test hooks.
- **Expectation** is what the test checks at the end. If it fails, the test fails.

## How they run

Run from `apps/mobile`:

| Command | What it does |
|---|---|
| `pnpm e2e:ios` | Builds the iOS release E2E app, then runs the specs on the simulator |
| `pnpm e2e:ios:debug` | Same, with a debug build (needs `pnpm start:e2e` running in another terminal) |
| `pnpm e2e:ios:tablet` | Runs on an iPad simulator |
| `pnpm e2e:android` | Runs on an Android emulator (release build) |
| `pnpm e2e:android:debug` | Same, with a debug build (needs `pnpm start:e2e` running and a booted emulator; see `docs/mobile/convention.md`) |
| `pnpm e2e:real:ios` | Runs `e2e/real/` against the shipping build |

Fixtures are regenerated with `pnpm e2e:fixtures`. Shared driver code lives in `e2e/support/driver.ts`.

## Summary

<!-- SUMMARY -->

Latest full runs, 2026-11-17, Debug E2E build served by Metro (`pnpm start:e2e`):

| Platform | Device | Result |
|---|---|---|
| iOS | iPhone 17, iOS 26.5 simulator | pass: 9 of 9 spec files, 49 of 49 cases (24 min). Run twice that day: before and after the Android changes, same result |
| Android | Pixel 5, Android 15 (API 35) emulator, arm64, 3 GB RAM | pass with one gap: 48 of 49 cases pass, 1 is skipped on purpose (`[F-MOB-29]`, pinch). Not one uninterrupted run: the full run had 1 failure (`[F-MOB-38]`, an idle time limit), fixed, and `03-sheet.e2e.ts` was re-run alone (9 of 9) |

Android was run for the first time on this date. The Android project had no Detox set-up and could not start the engine; the changes are listed
in the Android section below.

## Test cases

### Formula bar (`specs/03-sheet.e2e.ts`)

| Case | What it checks | Latest result |
|---|---|---|
| `[F-MOB-82]` the formula bar's chevron (new) | On the `budget` fixture at G5, the chevron's label says "Show the whole text"; after a tap it says "Show one line" and the formula text (`SUM(C5:F5)`) is still there; a second tap restores the first label | pass, 2026-11-16 (iOS simulator, iPhone 17, iOS 26.5, Debug E2E build served by Metro) |
| `[F-MOB-33]` to `[F-MOB-40]` (rest of the spec, re-run) | The existing sheet cases, run together with the new one | pass, 2026-11-16 (9/9 in `03-sheet.e2e.ts`) |

Not covered by Detox: the long-press text selection menu (it is native UI that Detox cannot drive), so "select and copy" on a phone is checked only as far as the text being `selectable` (`ui-native` test `[F-NATIVE-12]`), not by hand on a device. Android: see the next section.

### All specs, per platform (2026-11-17)

Each row is one spec file in `specs/`. Times are the Jest time for the file.

| Spec | Cases | iOS (iPhone 17, iOS 26.5) | Android (Pixel 5, API 35) |
|---|---|---|---|
| `01-home` `[F-MOB-20]`..`[F-MOB-23]` | 4 | pass, 98 s | pass, 152 s |
| `02-word` `[F-MOB-24]`..`[F-MOB-32]` | 9 | pass, 274 s (9/9) | pass, 406 s (8 pass, 1 skipped: `[F-MOB-29]`) |
| `03-sheet` `[F-MOB-33]`..`[F-MOB-40]`, `[F-MOB-82]` | 9 | pass, 228 s (9/9) | full run: 8/9, `[F-MOB-38]` failed (361 s); after the fix, re-run alone: pass, 363 s (9/9) |
| `04-slides` `[F-MOB-41]`..`[F-MOB-45]` | 5 | pass, 178 s | pass, 221 s |
| `05-other-kinds` `[F-MOB-46]`..`[F-MOB-50]` | 5 | pass, 159 s | pass, 245 s |
| `06-dialogs` `[F-MOB-51]`..`[F-MOB-56]` | 6 | pass, 158 s | pass, 219 s |
| `07-search` `[F-MOB-57]`..`[F-MOB-59]` | 3 | pass, 83 s | pass, 203 s |
| `08-layout` `[F-MOB-60]`..`[F-MOB-62]` | 3 | pass, 98 s | pass, 274 s |
| `09-lifecycle` `[F-MOB-64]`..`[F-MOB-68]` | 5 | pass, 193 s | pass, 239 s |

### Cases and test code changed for Android (2026-11-17)

| Case or helper | What changed and why | Latest result |
|---|---|---|
| `[F-MOB-29]` pinching out zooms in (`02-word`) | Runs on iOS only (`itOnIos`). Detox has no pinch gesture on Android (no `pinch`, no `pinchWithAngle`), so on Android Jest reports it as **skipped**, not passed. The pinch gesture is therefore not tested on Android | iOS: pass, 2026-11-17. Android: skipped |
| `[F-MOB-38]` far rows of a 200,000-row sheet (`03-sheet`) | The test is unchanged. It failed on Android with "Wait for [LooperIdlingResource-…-mqt_v_js] to become idle timed out": opening the file keeps the app's JavaScript thread busy for about 90 s on the emulator in a debug build, and the limit was 60 s. Debug builds now allow 240 s (`DetoxTest.java`) | Android: pass after the change, 89 s for the case, 2026-11-17 (re-run of `03-sheet`) |
| `existsId` in `e2e/support/driver.ts` | Takes the first matching view. Detox on Android fails `toExist` when an id matches several views (the page canvases, the thumbnails: "matches 4 views"); it failed `[F-MOB-24]` and `[F-MOB-27]` until this changed | pass on both platforms, 2026-11-17 |
| Command answers while a dialog is up (`driver.ts`, `src/e2e/overlay.tsx`) | On Android a dialog is a separate window and Detox searches only the top window, so the result label could not be read while a "Shown with some changes" dialog was up (every Word test failed). The overlay now also writes each answer to `cache/e2e-result.txt` and the driver reads it with `adb run-as` when the label is out of reach | pass on Android, 2026-11-17 (all specs that open a document with warnings) |

### Android: what had to be added before any case could run

These are not test cases; they are the reasons the first Android attempts failed. They are listed so a failure of the same kind is recognised.

- Detox was not set up in `android/` (no test runner, no `DetoxTest.java`); `settings.gradle` and the `react {}` block looked for `apps/mobile/node_modules`, but the workspace hoists packages to the repo root.
- The engine could not start: the font pack and the fixtures were read from `MainBundlePath`, which does not exist on Android, and nothing copied them into the APK. The app showed "The viewer stopped. Restart ViewDocs to continue." They are now packed as APK assets (`copyViewdocsResources` in `android/app/build.gradle`) and read through `src/adapters/bundle-assets.ts`.
- The red "Open debugger to view warnings" toast (a Reanimated reduced-motion notice) covered the bottom of the screen in the debug build; the E2E hooks now hide that one message.

### Not covered on Android, or not run

- The pinch gesture (`[F-MOB-29]`): no Detox support on Android.
- The full suite on a release build (both platforms) and the iPad configuration (`e2e:ios:tablet`) were not run. The shipping-build smoke tests (`e2e/real/`) were: see the next section.
- Physical phones: Detox cannot drive them on iOS, and no Android phone was attached.
- The Android emulator was started with 3 GB of RAM (`-memory 3072`); the AVD's own 1.5 GB was not tried with the large fixtures.

### Release readiness runs (2026-11-17)

Run while preparing the stores (`apps/mobile/store/README.md`). `e2e/real/` runs the shipping code path: no test seam, no overlay, nothing recent.

| Case | Build and device | Latest result |
|---|---|---|
| `[F-MOB-80]` cold starts show the home screen every time, with nothing recent and none of the test seam | iOS Release build for the simulator (`ios.sim.real`), iPhone 17, iOS 26.5, with the new app icon and launch screen | pass, 2026-11-17 |
| `[F-MOB-81]` going to the background and coming back leaves the home screen as it was | same | pass, 2026-11-17 |
| `[F-MOB-80]` | Android `e2eRelease` build (`android.emu.real`: the release code and Hermes bytecode, the debug key, `INTERNET` added for Detox), Pixel 5, Android 15 | pass, 2026-11-17 |
| `[F-MOB-81]` | same | pass, 2026-11-17 |
| `[F-MOB-20]`..`[F-MOB-23]` (`01-home`, re-run) | Android Debug build after `INTERNET` and the localhost cleartext rule moved to `src/debug` | pass, 2026-11-17 (4/4) |

What changed in the set-up behind these runs:

- The shipping Android manifest has no `INTERNET` permission, so Detox cannot reach an app built from it. The Android "release" and "real" configurations in `.detoxrc.js` now build the `e2eRelease` build type (release code, debug key, the debug manifest's `INTERNET` and localhost rule). The shipping `release` build itself was checked without Detox: its APK declares no permission, its 64-bit libraries are 16 KB aligned, its JavaScript is Hermes bytecode, none of the seam's strings are in it, and it launches to the home screen.
- The Release build of the iOS app can stop on `ENOTEMPTY` when Finder has `ios/Pods` open; see `store/ios/README.md`.

### Android with R8 on (minified release build, 2026-11-17)

R8 was turned on for the release build (`enableProguardInReleaseBuilds`, Play's "DEX obfuscation 1%" warning). `e2eRelease` is `initWith release`, so the Android
"release" and "real" Detox configurations now run minified code. Pixel 5, Android 15 (API 35) emulator, arm64.

| Case | Build | Latest result |
|---|---|---|
| `[F-MOB-80]`, `[F-MOB-81]` (`e2e/real`) | Android `e2eRelease`, minified | **fail, then fixed, then pass (2/2)**. The instrumentation never reported ready: first `NoClassDefFoundError: androidx.tracing.Trace` (R8 had removed a class only the test APK needs), then `NoSuchMethodError: ReactHost.getCurrentReactContext` (renamed). Fixed with `android/app/proguard-e2e-rules.pro`, read by `e2eRelease` only |
| all specs (`pnpm e2e:android`) | Android `e2eRelease`, minified, full run | **28 pass, 1 skipped (`[F-MOB-29]`), 20 fail** of 49 (1734 s). The 20 are the next two rows |
| `[F-MOB-42]`, `[F-MOB-45]` (`04-slides`) | same | failed in the full run (`no answer for e2e command read ui-bitmap-entries`; `Expected "2"`), **pass when run alone, minified, 2026-11-17**. Treated as timing in a 29 minute run, not as R8: they also pass unminified |
| 18 Word-document cases: `[F-MOB-23]`..`[F-MOB-28]`, `[F-MOB-30]`..`[F-MOB-32]`, `[F-MOB-49]`, `[F-MOB-57]`, `[F-MOB-58]`, `[F-MOB-60]`..`[F-MOB-62]`, `[F-MOB-64]`..`[F-MOB-66]` | same, and the same `e2eRelease` with R8 switched off | **fail in both**: `no answer for e2e command {"cmd":"open","names":["report"]}; label says ""` (about 35 s each, no crash and no error in the log). So R8 did not cause them. **Open, cause not found.** The Android full runs of 2026-11-17 above were Debug builds; this is the first full run of the Android release configuration, and a Word file is opened there through the same seam that works in Debug |

The E2E build keeps React Native's class names (`-keepnames class com.facebook.react.**`, needed because Detox calls into React Native by name), so these runs do not
show that React Native survives renaming. That is covered by the shipping variant below.

| Check by hand, shipping release variant (`assembleRelease`: R8 with the shipping rules only, no seam, no `INTERNET`), through the system picker | Result, 2026-11-17 |
|---|---|
| Cold start, home screen | pass, no crash or JNI error in the log |
| Word: "Quarterly report.docx" | pass: 8 pages, text in the bundled fonts, the "Shown with some changes" notice |
| Excel: "Budget 2026.xlsx" | pass: cell text, column letters, row numbers and sheet tabs all drawn (Skia text, the case the Detox suite cannot see) |
| PowerPoint: "Pitch deck.pptx" | pass: slide 1 of 3, title, bullets, link, shapes, Present button |
| PDF: "Field manual.pdf" | pass: page 1 of 5, headings, text, red image, links |

The signed bundle (`app-release.aab`, versionCode 2, versionName 2.0, upload key) passes `check-16kb` (38 64-bit libraries aligned); 79% of its classes are renamed
(3078 of 3870 in the mapping file).

### Android App Bundle test, by hand (2026-11-17)

The upload artifact (`build:android:aab`, signed with the upload key, all four ABIs, 104.6 MB) was turned into the APKs Play sends to the Pixel 5 emulator
(`bundletool build-apks`: a 27 MB base, 33 MB of arm64 libraries, a language and a density split) and installed. This is not a Detox run: the suite cannot use
a bundle or the system file picker. Procedure: `apps/mobile/store/README.md`, "Test the bundle before uploading".

| What | Result, 2026-11-17 |
|---|---|
| `bundletool validate`; manifest permissions | valid; the only permission is the app's own internal one (no `INTERNET`, no storage) |
| 16 KB alignment, ABIs, JS | 38 64-bit libraries aligned; 19 libraries in each of 4 ABIs; Hermes bytecode; no test-seam strings; fonts present |
| Install from splits, cold start | `splits=[base, config.arm64_v8a, config.en, config.xxhdpi]`; starts in 0.7 to 1.5 s; no crash or JavaScript error in the log |
| Open a Word file from the system picker (Downloads) | pass: "Quarterly report.docx", 8 pages, text in the bundled fonts, the "Shown with some changes" notice |
| Open a PowerPoint file | pass: "Pitch deck.pptx", slide 1 of 3, text and shapes, Present button |
| Open a PDF | pass: "Field manual.pdf", 5 pages, headings, text, image, links |
| Open an Excel file | **fail, then fixed**: the grid showed lines and a selection but **no text** (cells, column letters, row numbers), though the formula bar read the cell. After the fix: pass, all text shown, tapping B5 selects it |
| Recent files after closing and reopening the app | pass: the opened file is listed |

**The sheet defect.** Android's Skia font manager answers an unknown font family ("System", or a document's "Calibri") with an empty typeface: it exists, but has no glyphs, so every
string measures 0 wide and nothing is drawn. iOS falls back by itself. `packages/ui-native/src/viewers/skia-context.ts` now replaces a font that measures 0 wide with the
generic `sans-serif` family. It affected every Android build, debug and release; it was **not** found by the Detox suite: `[F-MOB-33]` to `[F-MOB-40]` passed on Android with a blank grid
because they check that a bitmap reached the UI cache (`ui-bitmap-entries`), not that text is visible. The cases were not changed; a check that text is drawn (for example a probe of
the Skia text width) is still missing and would have caught this.

| Case | Build and device | Latest result |
|---|---|---|
| `[F-MOB-33]` to `[F-MOB-40]`, `[F-MOB-82]` (`03-sheet`, re-run after the font fix) | Android Debug build, Pixel 5, Android 15 | pass, 2026-11-17 (9/9) |
| same | iOS Debug build, iPhone 17, iOS 26.5 | pass, 2026-11-17 (9/9): the fix changes nothing where the font matches |

### Android package name changed to `com.docsview.app` (2026-11-17)

The Android application id (the package name Google Play reads) is now `com.docsview.app`, the name registered in the Play Console; it was `app.viewdocs.mobile`.
The source package (`namespace`) is unchanged, and the iOS bundle id is unchanged. The Detox driver's `adb run-as` fallback (`APP_ID` in `support/driver.ts`) follows the new id.

| What | Build and device | Latest result |
|---|---|---|
| The upload bundle's manifest says `package="com.docsview.app"`; valid; signed with the upload certificate; 16 KB aligned | `build:android:aab` | pass, 2026-11-17 |
| Install from splits, start, open a spreadsheet through the system picker (all cell text shown) | the bundle above on the Pixel 5 emulator | pass, 2026-11-17 |
| `[F-MOB-24]`..`[F-MOB-32]` (`02-word`, which reads command answers through `run-as` while a dialog is up) | Android Debug build | pass, 2026-11-17 (8 passed, `[F-MOB-29]` skipped on Android as before) |
| `[F-MOB-80]`, `[F-MOB-81]` (`e2e/real`) | Android `e2eRelease` build | pass, 2026-11-17 |

<!-- APPEND-HERE -->
