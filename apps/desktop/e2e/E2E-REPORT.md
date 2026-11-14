# ViewDocs Desktop E2E Test Report

Folder: `apps/desktop/e2e/`

## What these tests are

- **E2E (end-to-end)** tests start the real built desktop app (Electron), open real documents, and check what the user sees.
- **Electron** runs the app as a desktop window. **Playwright** drives that window the way a user would.
- **Fixture** means a test document or generated file prepared before the test (for example a sample Word, Excel, PDF or slide file).
- **Visual** tests also compare screenshots with stored baseline images.
- **Expectation** is what the test checks at the end. If it fails, the test fails.

## How they run

Run from `apps/desktop`:

| Command | What it does |
|---|---|
| `pnpm e2e` | Builds the app, then runs the E2E specs in `e2e/specs/` through `e2e/run.mjs` |

Shared helpers live in `e2e/lib/`: `harness.mjs` (launches the app and opens documents) and `visual.mjs` (screenshot comparison). `fixtures.mjs` and the `make-*.mjs` scripts generate the test documents. `perf.mjs`, `soak.mjs`, `startup.mjs` and the `bench-*.mjs` scripts are benchmarks, not tests, and are not documented here.

## Summary

<!-- SUMMARY -->

## Test cases

<!-- APPEND-HERE -->
