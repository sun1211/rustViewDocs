# ViewDocs: quick reference for AI agents

<!-- AGENTS.md is a byte-for-byte copy of this file: edit CLAUDE.md, then `cp CLAUDE.md AGENTS.md`. -->

Rust code: follow `docs/plan/rust-migration/README.md` and `WORKFLOW.md` only. TypeScript code: read
`docs/convention.md` (rules) and `docs/architect.md` (design) first.

## Core rules

1. Non-UI logic lives in `@viewdocs/core`; Office parsing only in `@viewdocs/engine-ts` via `DocumentEngine` (§0, §11.6).
2. View-only: no write/save API anywhere; the engine gets bytes, never a path (§11.4).
3. Documents are hostile input: named limits, typed errors, nothing executed or fetched (§11.2).
4. No document content, paths or passwords in logs, settings or recents (§13).
5. **No inline conditions in JSX**: `{a ? <X/> : ""}` → `{renderX(a)}` (§8).
6. **Comment every step as you write it**: guards, limits, formulas, workarounds (§7.1); a hook checks each edit.
7. Commits: Conventional Commits, **no `Co-Authored-By:` or AI trailer** (§17.1).
8. **Keep E2E reports in sync:** when you add, change, remove or re-run an E2E, integration, visual or perf test case, update its entry in the matching report (`apps/desktop/e2e/E2E-REPORT.md`, `apps/mobile/e2e/E2E-REPORT.md`, `apps/vscode/test/e2e/E2E-REPORT.md`, `apps/vscode/test/integration/INTEGRATION-REPORT.md`) and record the latest result (pass/fail, date).

## Platform traps

- Mobile: bare React Native, **no Expo**; Metro reads built `dist/`, so run `pnpm typecheck` after editing a package.
- VS Code: the engine runs only in the worker, never on the extension host; suites run built `dist/`.

## How to answer

Address the specific point directly; skip unrelated or long background explanations. Lead with **what can go wrong
and what should be done about it**, with just enough context that someone new to the code can follow.

## Before finishing

TypeScript: `pnpm check` then `pnpm test`. Rust: `cargo xtask ci`.
