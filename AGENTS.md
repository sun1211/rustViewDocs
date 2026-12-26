# ViewDocs: quick reference for AI agents

<!-- AGENTS.md is a byte-for-byte copy of this file: edit CLAUDE.md, then `cp CLAUDE.md AGENTS.md`. -->

Follow `docs/plan/rust-migration/README.md`, `WORKFLOW.md` and `RULES.md`; the design is in `ARCHITECTURE.md`. The TypeScript apps
that this one was ported from (`$SRC`) are only in the history: `git show 7ee47e8:<path>`.

## Core rules

1. Layers: rules in `libs`, state in `features`, documents only in `engine`; `cargo xtask layers` checks it.
2. View-only: no write/save API anywhere; the engine gets bytes, never a path.
3. Documents are hostile input: named limits, typed errors, nothing executed or fetched.
4. No document content, paths or passwords in logs, settings or recents.
5. **Comment every step as you write it**: guards, limits, formulas, workarounds; `cargo xtask comments` checks it.
6. Commits: Conventional Commits, **no `Co-Authored-By:` or AI trailer**.
7. **Keep the E2E report in sync:** when you add, change, remove or re-run a window test, renew `apps/viewdocs/tests/e2e/E2E-REPORT.md`
   with `cargo xtask e2e`; never edit it by hand.

## How to answer

Address the specific point directly; skip unrelated or long background explanations. Lead with **what can go wrong
and what should be done about it**, with just enough context that someone new to the code can follow.

## Before finishing

`cargo xtask ci`.
