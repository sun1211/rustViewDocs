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

<!-- APPEND-HERE -->
