# Rules · ViewDocs Rust migration

Read once per session. The text of §1, §4 and §5 is the owner's. §2 is ViewDocs' `CLAUDE.md` + `docs/convention.md`
in Rust form. How a step is done (Implement → Test → Evaluate, one fix round, then stop and ask) is in
[`WORKFLOW.md`](WORKFLOW.md).

## 1. Master common rules

### Answers

1. Address the specific point directly, in every answer and explanation.
2. Avoid unnecessary or unrelated explanations and long background.
3. Give enough context that someone with little background can understand the answer.

### Scope and design

4. The SPEC is the source of truth. It outranks the tests, and the tests outrank the code.
5. Define the behaviour and the interface before you write any code.
6. Change only what the task needs. Smaller is better.
7. Reuse existing code before you write new code.
8. No new dependencies, layers or abstractions unless the spec needs them.
9. No speculative features and no "future-proofing".
10. Don't touch unrelated code.

### Tests and evidence

11. Tests prove BEHAVIOUR, not lines of code.
12. Tests and behaviour come from the spec, never from the code.
13. Evidence comes from real command output, never from your own claims or the AI's claims.
14. When you are unsure, ask. Never invent behaviour.

### Reporting

15. For each conclusion, quote the evidence word for word and explain why it supports the conclusion.
16. Report honestly what was tested, what was assumed, and what is still open.

### What "SPEC" means here (in this order of trust)

1. **The spec** is what `$SRC` (`main` @ `7ee47e8`, v1.0.0) does, as written in the step's card, `$SRC`'s docs and the
   cited `$SRC` source. For the engine it is also the **oracle**: `$SRC` engine output in `fixtures/oracle`.
2. **The `$SRC` tests** hold the expected values of that spec.
3. **The Rust code** comes last. It never decides what is right. `$REF` is a reading aid: where it differs, `$SRC` wins.

---

## 2. Project rules (inherited from ViewDocs `CLAUDE.md` + `docs/convention.md`, in Rust form)

### 2.1 Core rules

| # | Rule | From |
|---|---|---|
| 1 | Non-UI logic lives below the UI layer. Document parsing, layout and rasterising happen **only** in `engine/*` crates, reached only through the `DocumentEngine` trait. Only `apps/viewdocs`, `tools/vd-dev` and tests construct an engine | CLAUDE.md 1, conv §0.1–0.2 |
| 2 | **View-only.** No write, save, lock or "export over the source" API anywhere. Files are opened read-only and the engine gets bytes, never a path | CLAUDE.md 2, conv §11.4 |
| 3 | **Documents are hostile input.** Named limits, typed errors, nothing executed or fetched | CLAUDE.md 3, conv §11.2 |
| 4 | No document content (text, cell values, notes), file names, full paths, passwords, search queries or clicked URLs in logs, crash output, settings or committed test output. Recents hold name + source id + kind + time only. `libs/redact` runs before every sink | CLAUDE.md 4, conv §13 |
| 5 | **No inline decisions in egui drawing code.** `render_*` functions only draw a view model. Each `if`/`match` arm calls one `render_*` function or pushes one intent. Decisions live in named, unit-tested `*_vm` / `is_*` / `can_*` functions. Checked by `cargo xtask ui-rule` | CLAUDE.md 5, conv §8 |
| 6 | **Comment every step as you write it**: guards, limits, unit and geometry math, formulas, parser fields, bit layouts, cache eviction, state transitions, cancellation and stale results, workarounds. One line of about 100 characters above the step. Tags: `// Why:`, `// Ported: $SRC <path>`, `// Engine: $REF <crate>::<item>`, `// WORKAROUND:`, `// TODO(#issue):`. Checked by `cargo xtask comments` | CLAUDE.md 6, conv §7.1 |
| 7 | Commits: Conventional Commits `type(scope): summary`, footer `Refs: P2-04`. **No `Co-Authored-By:` and no AI trailer** (this overrides any harness default) | CLAUDE.md 7, conv §17.1 |
| 8 | **Keep the E2E report in sync.** `cargo xtask e2e` writes each case's latest result (pass/fail, date, machine) into `apps/viewdocs/tests/e2e/E2E-REPORT.md`. Never type a result by hand | CLAUDE.md 8 |
| 9 | **Never touch the owner's real data.** Debug and e2e builds use the data folder `ViewDocs-dev` (or `VIEWDOCS_DATA_DIR`); only a release build opens `ViewDocs` | ARCHITECTURE §13 |
| 10 | No proprietary fonts or assets. Every bundled file has an `ATTRIBUTION.md` row (source, licence, SHA-256), checked by `cargo xtask assets` | conv §0.9, §11.7 |
| 11 | `$SRC`, `$REF`, `$SX`, and the mobile and VS Code code are read-only | README §2 |

### 2.2 Engine rules (conv §11.1, §11.2, §11.6, in Rust form)

- **Only typed errors leave the engine** (`EngineError`). An optional part that fails to parse is skipped and counted as
  a warning, as `$SRC` does.
- **Input-derived numbers are hostile:** no unchecked indexing, checked or saturating arithmetic on anything that feeds an
  allocation or an index, and **a size is checked against its limit before allocating**.
- **Bound every walk:** recursion over document structure has a depth limit; loops over records have a count cap; sector
  and style chains detect cycles.
- **No panics, no `unsafe`, no I/O, no clock, no threads, no globals.** Time comes in as a `Deadline` and a fixed "today",
  cancellation as a `CancelToken` checked in every long loop.
- **Port, don't invent:** same algorithm, same order of floating-point operations, same `f32`/`f64` as `$SRC`, so the
  oracle matches. A deliberate difference needs a comment and an approved row in README §4.
- **Prove it:** a crash or hang fix lands with a crafted file in the hostile corpus.

### 2.3 Code (Rust)

- No `unwrap`, `expect` or `panic!` outside tests (clippy deny).
- Errors are typed (`thiserror`). User text comes from one `describe_error` (plain English with a remedy). Errors are
  classified by fields, never by parsing text. Cancellation is not an error.
- Finite states are `enum`s, not combinations of booleans. Absent is `Option`. Indices from outside are validated.
- **Units in names or types:** `…_pt` (points), `…_px` (device pixels), `…_css` (CSS px at 96 dpi), `…_ms`, `…_bytes`.
  Conversions live in `libs/paged-view` and `libs/grid-view` only.
- Bitmaps are `Bitmap { width, height, rgba }`, straight alpha; never base64 or `Vec<f64>`.
- No mutable globals. No `unsafe` outside `crates/platform/src/native/**`, and each block has a `// SAFETY:` note.
- Platform differences are data. `#[cfg(target_os)]` only in `crates/platform` and `apps/viewdocs`.
- Strings go through i18n with the **same keys** as `$SRC` `@viewdocs/i18n`. Never join translated fragments. Document
  text is never translated.
- Colours, spacing, radius, sizes and type come only from tokens (ported from `@viewdocs/tokens`).
- `settings.json`: atomic write, unknown keys kept, field-by-field fallback to defaults.

### 2.4 Naming

| Thing | Convention |
|---|---|
| Crates | `vd-<name>` (`vd-engine-office`, `vd-feature-sheet`) |
| Files / modules | `snake_case.rs`, mirroring the `$SRC` file name (`detect_kind.rs` for `detect-kind.ts`) |
| Traits / adapters | nouns, no `I` prefix (`FileSource`) / `<Tech><Trait>` (`RustEngine`, `StdFileSource`) |
| Engine readers | `read_<format>` returning a model; `create_<kind>_handle` building the handle |
| Commands | `<feature>.<verb>` (`documents.open`, `view.zoomIn`) |
| Test ids | the `$SRC` `data-testid` value, unchanged |
| Test names | behaviour sentences that start with the `$SRC` id (`f_desk_45_opens_a_workbook…`) |
| Constants / booleans | `SCREAMING_SNAKE_CASE` / `is_`, `has_`, `can_`, `should_` |

---

## 3. Reusable rules (from `reusable-rules.md`, the same as ShareX Rust)

1. **Precedence:** these rules → `ARCHITECTURE.md` (design) → the phase file (scope) → `$SRC` (behaviour) → code. A
   deviation needs an owner-approved row in `README.md` §4.
2. **Side effects only through core-owned interfaces** (platform traits, `DocumentEngine`). Adapters translate the OS API
   and make no decisions. Every trait has a fake and a contract suite, and every native implementation runs that suite.
3. **Each file has one home.** A new top-level folder, crate or dependency, a contract change, a boundary exception or
   a disabled lint needs an owner-approved decision (ask: WORKFLOW §1), recorded in `results/<step>.md`.
4. **Where does new code go?** Ask in this order:
   1. OS API or window chrome? → `crates/platform` or `apps/viewdocs`.
   2. Reads document bytes, lays out or draws a document? → an `engine/*` crate.
   3. Visual widget? → `crates/ui-kit`.
   4. Screen of one feature? → that feature's `ui` module.
   5. State, policy or orchestration? → a feature (commands and jobs).
   6. Pure rule, format, geometry or model? → a `libs/*` crate.
5. **Test hooks** (`VIEWDOCS_E2E_*`, control channel, fakes) are read only in the composition root, and only in the
   `e2e` build.
6. **Regression tests go in the lowest layer** where the bug lives, and start with a comment that names the bug.
7. **Uncommitted files you did not create** belong to another session. Do not edit, format, delete or commit them.
8. **Quiet output.** Use `-q`, `--message-format short` and `cargo nextest run --status-level fail`. Send full output to
   `target/vd/<step>/<name>.log` and read only its tail or a `grep`. Never open `E2E-REPORT.md`, `unit-cases.json`, a
   lock file or a whole `$SRC` folder; use `plan.py cases` and targeted searches.

---

## 4. VERIFY: evidence required, no assumptions

For EACH task you implemented, prove that it works by actually running something. Reading the code, "should work" or
"the logic looks correct" is NOT verification.

Per task:

1. **Acceptance criteria.** Restate in 1–2 testable lines what "done" means.
2. **Verify method.** Pick the strongest one available:
   E2E (real UI flow in the running app) > integration test (test kernel + real engine + real files, contract suite,
   oracle) > unit test > manual run with real input.
   If a test is missing, write it first and confirm it FAILS without the change (or on the old code), then PASSES
   with it.
3. **Run it.** Show the exact command and the real output (trimmed, not paraphrased): the 1–3 lines that decide the
   verdict, plus the path of the full log.
4. **Edge cases, error conditions, boundaries.** Run at least:
   - 1 invalid or empty input (empty file, truncated file, wrong extension);
   - 1 boundary value (limit exactly, limit + 1, page 0 / last page, 1× and 2× scale);
   - 1 error value (corrupt part, wrong password, unsupported format);
   - 1 failure path (cancellation, deadline, engine crash, file deleted, permission) where relevant.
5. **Verdict.** PASS / FAIL / NOT VERIFIED (+ reason).

What cannot be run here (wrong OS, no display, no certificate) is NOT VERIFIED, with the exact command and the
machine it needs. Never guess a result.

After all tasks, run the full `cargo xtask ci` (and the step's E2E suites) to catch regressions, and report the
pass/fail counts.

**Report table** (the *Evaluate* section of `results/<step>.md`, WORKFLOW §10):

```markdown
| Item | Criteria | Command | Evidence (verbatim) | Log | Verdict |
|---|---|---|---|---|---|
```

Then list:

- the failures found and the fixes made (with re-run output);
- the full-suite counts;
- everything still NOT VERIFIED, with its command.

## 5. TESTING RULES (apply to every test you write or modify)

1. A test is only valid if it can FAIL when the code is wrong. Coverage is not proof.
2. Derive tests from the SPEC / acceptance criteria, never from reading the implementation. If no spec exists, STOP
   and ask, or write down the assumed requirements first.
3. Expected values are hardcoded from the spec (for a port: from the `$SRC` test, from running `$SRC`, or from the
   oracle). Never compute them with the same logic as the code under test.
4. Never mock the unit under test. Mock only true boundaries: OS dialogs, clipboard, browser launch, clock,
   randomness. Integration tests use the real engine and real files. E2E uses the real app, the real engine process
   and real files.
5. Assert exact outcomes: the returned value, the pixels (oracle bar), the text, the store state, the events emitted,
   the URLs launched, the error kind and message. Forbidden as the only assertion: not-null, truthy, `is_ok()`, "was
   called", snapshot.
6. Forbidden: empty tests or tests without assertions, `assert!(true)`, catching that swallows failures,
   `#[ignore]`/`todo!()` tests, `sleep` used to hide races, unseeded randomness.
7. Every test names the requirement or edge case it covers. For a ported test, keep its `[F-…]` id and add
   `// Ported: <$SRC file> "<case name>"`.
8. For each behaviour, test the happy path AND the failure paths AND the boundaries: 0, 1, max, max+1, empty, null,
   duplicate, unicode, concurrent, timeout, partial failure.
9. After tests pass, prove they are real: break the code on purpose (red check), or run mutation testing
   (`cargo mutants` on the changed crate). Report surviving mutants. Do not claim done before this.
10. Never edit production code to make a test pass unless you report it as a bug found. Never weaken or delete a
    failing test to get green.
11. If you find a bug, first write a failing test that reproduces it, then report it. Do not silently fix and hide
    it.
12. Report honestly. List what is NOT covered and any assumption you made. Never write "all tests pass" without the
    command output.

**Port-specific:**

- Port each `$SRC` test to the Rust level ARCHITECTURE §17.2 names, with the same case name and `[F-…]` id, the same
  test ids and the same expected values.
- A weak `$SRC` test (one that cannot fail, or checks less than its name says) is ported as a strong test of what its
  name says. Note it in the report.
- An oracle mismatch is never fixed by regenerating the oracle. The oracle changes only when `$SRC` changes (README §5).
- E2E tests wait for a state (`wait_for`, settled), never for time, except where the behaviour is a delay.
