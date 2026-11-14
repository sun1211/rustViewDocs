# ViewDocs VS Code E2E Test Report

Folder: `apps/vscode/test/e2e/`

## What these tests are

- **E2E (end-to-end)** tests start the real VS Code window with the Doc Viewer extension, open real documents, and drive the UI with Playwright.
- **Fixture** means a test document in `test/fixtures/workspace/`.
- **Visual** tests compare screenshots with stored baselines in `test/e2e/visual/<platform>/`.
- **Hostile corpus** means deliberately broken or malicious documents that must not crash the viewer.
- **Expectation** is what the test checks at the end. If it fails, the test fails.

## How they run

Run from the repo root (or `apps/vscode`):

| Command | What it does |
|---|---|
| `pnpm vscode:e2e` | Builds the extension, then runs every E2E spec in `test/e2e/specs/` |
| `pnpm vscode:e2e -- --spec=<name>` | Runs one spec file |
| `pnpm vscode:e2e -- --grep=<text>` | Runs tests whose name contains the text |
| `pnpm vscode:e2e -- --no-build` | Runs on the existing build without rebuilding |
| `pnpm vscode:e2e -- --update-baselines` | Rewrites visual baselines (review the images before committing) |

VS Code is found through `DOCVIEWER_VSCODE_PATH`, then an installed copy, then a download. Shared helpers live in `test/e2e/lib/` (`harness.mjs`, `visual.mjs`).

## Summary

<!-- SUMMARY -->

## Test cases

<!-- APPEND-HERE -->
