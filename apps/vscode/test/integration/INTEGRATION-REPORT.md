# ViewDocs VS Code Integration Test Report

Folder: `apps/vscode/test/integration/`

## What these tests are

- **Integration** tests run inside the real VS Code extension host (the process where the extension runs), with the extension loaded from source.
- They check activation, commands, file opening, logging and the document engine working together. They do not drive pixels like E2E tests do.
- **Fixture** means a document in `test/fixtures/workspace/`.
- **Expectation** is what the test checks at the end. If it fails, the test fails.

## How they run

Run from the repo root (or `apps/vscode`):

| Command | What it does |
|---|---|
| `pnpm vscode:test:integration` | Builds the extension, then runs all integration specs |
| `pnpm vscode:test:integration -- --no-build` | Runs on the existing build without rebuilding |
| `pnpm vscode:test:integration -- --grep=<text>` | Runs tests whose name contains the text |

The runner config is `.vscode-test.mjs`. Shared helpers live in `test/integration/helpers.mjs`.

## Summary

<!-- SUMMARY -->

## Test cases

<!-- APPEND-HERE -->
