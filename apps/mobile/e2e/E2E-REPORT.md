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
- Release builds on both platforms, the iPad configuration (`e2e:ios:tablet`) and the shipping-build smoke tests (`e2e/real/`, `[F-MOB-80]`, `[F-MOB-81]`) were not run in this session.
- Physical phones: Detox cannot drive them on iOS, and no Android phone was attached.
- The Android emulator was started with 3 GB of RAM (`-memory 3072`); the AVD's own 1.5 GB was not tried with the large fixtures.

<!-- APPEND-HERE -->
