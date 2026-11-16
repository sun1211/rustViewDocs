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
| `pnpm e2e:android` | Runs on an Android emulator |
| `pnpm e2e:real:ios` | Runs `e2e/real/` against the shipping build |

Fixtures are regenerated with `pnpm e2e:fixtures`. Shared driver code lives in `e2e/support/driver.ts`.

## Summary

<!-- SUMMARY -->

## Test cases

### Formula bar (`specs/03-sheet.e2e.ts`)

| Case | What it checks | Latest result |
|---|---|---|
| `[F-MOB-82]` the formula bar's chevron (new) | On the `budget` fixture at G5, the chevron's label says "Show the whole text"; after a tap it says "Show one line" and the formula text (`SUM(C5:F5)`) is still there; a second tap restores the first label | pass, 2026-11-16 (iOS simulator, iPhone 17, iOS 26.5, Debug E2E build served by Metro) |
| `[F-MOB-33]` to `[F-MOB-40]` (rest of the spec, re-run) | The existing sheet cases, run together with the new one | pass, 2026-11-16 (9/9 in `03-sheet.e2e.ts`) |

Not covered by Detox: the long-press text selection menu (it is native UI that Detox cannot drive), so "select and copy" on a phone is checked only as far as the text being `selectable` (`ui-native` test `[F-NATIVE-12]`), not by hand on a device. Android was not run.

<!-- APPEND-HERE -->
