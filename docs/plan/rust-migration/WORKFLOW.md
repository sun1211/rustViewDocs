# Workflow · one step at a time, no agents

One working session does each step by itself, in the main thread: **Implement → Test → Evaluate → Close**. No
sub-agents, no orchestrator, no parallel steps (README D12), except as README D13 allows. `plan.py` below means
`python3 docs/plan/rust-migration/tools/plan.py`.

## 1. The loop

```
                 ┌────────────── round 1 evaluate FAILS: send back, fix once ───────────────┐
                 ▼                                                                           │
 START ─► IMPLEMENT ─► TEST ─► EVALUATE ─► all rows PASS? ── yes ─► CLOSE ─► next step       │
                                               │ no                                          │
                                               ├── round 1 ───────────────────────────────────┘
                                               └── round 2 ─► STOP: write the gap report, ask the owner
```

| Round | Evaluate result | What happens |
|---|---|---|
| 1 | every row PASS | **Close** (§6) |
| 1 | any row FAIL or NOT VERIFIED | **Fix** (§7): back to Implement with only the failing rows, then Test, then a full Evaluate (round 2) |
| 2 | every row PASS | **Close** |
| 2 | any row FAIL or NOT VERIFIED | **Stop** (§8): no round 3. Write the gap report, set `GAP`, ask the owner what the gap is. Start no other step |

An owner answer to a gap grants exactly one more round, with the same rule: if it fails, stop and ask again.

**Stop early, before Evaluate,** when Implement or Test meets one of these. Record it as a gap (§8) and ask:

- a fact the card, `$SRC` (code, tests, docs) and `$REF` do not give;
- a `$SRC` expected value that looks wrong, or a test that cannot be ported as written;
- **the oracle bar is missed and the cause is not a porting error you can see**: report the first operation that differs
  (text runs and geometry first, pixels last) with the numbers. Never widen the bar, skip the file or re-export the
  oracle (it changes only when `$SRC` changes, README §5);
- a step that needs a machine, key or person the session does not have (`Runs on` column);
- a change outside the card's target paths, a new dependency or crate not in ARCHITECTURE Appendix A, a contract change
  (RULES §3.3), or code from `$SX` while README Q1 is open.

## 2. Before a step

| # | Do | Pass when |
|---|---|---|
| S1 | `git status --short && git switch rust_migrate && git log --oneline -3` | no files of yours uncommitted; foreign files are left alone (RULES §3.7) |
| S2 | `plan.py check && plan.py next` | `check` prints `OK`; pick the **first** line of `next` that this machine can run |
| S3 | `df -h . \| tail -1` | ≥ 15 GB free (14 GB when the plan was revised). Less: `cargo xtask clean`, or put `CARGO_TARGET_DIR` on the system volume |
| S4 | On `rust_migrate`: `plan.py start <step>`, commit `docs(plan): start <step>` (board + record), then `git switch -c vd/<step>`. The board changes only on `rust_migrate`; the record changes on the branch | board says `IN-PROGRESS`; `results/<step>.md` exists with empty sections |
| S5 | `plan.py brief <step>` | you have read: the design sections, the card, the tests to port, the `$REF` path, the handoffs of the dependencies |

`$SRC` worktree (needed by P0-02, P0-04, P0-06, P0-07, P8-01, P9-05, P10-01, P10-06): `git worktree add ../viewDocs-src
7ee47e8 && cd ../viewDocs-src && pnpm install --frozen-lockfile && pnpm build`. `$REF` is git-ignored: it exists only in
the main checkout (`docs/research/<engine>/`). `$SX` is read at its pin: `git -C ../shareX_Rust show c554a1b9:<path>`.

## 3. Implement

**Input:** the brief, the card's **Implement** list, the `$SRC` / `$REF` files the card names. **Output:** commits on
`vd/<step>` that touch no test file, and the record's *Implement* section.

| # | Do | Pass when |
|---|---|---|
| I1 | Read only the files the card names. For an engine file, open the `$REF` item its `// Engine:` line names first, then follow `$SRC` line by line (recipe `R:engine`) | every card item has its source located |
| I2 | **Interface:** write the public types, traits and signatures the card needs, bodies `todo!()`. Commit `feat(<scope>): interface for <step>` | `cargo check -p <crates>` exits 0 |
| I3 | Do the card's Implement items **in order**. Comment each step as you write it (RULES §2.1 rule 6). Engine code calls only `engine-base::js` for maths and number formatting. One commit per item or a small group, `Refs: <step>` | each item done; the card's target paths only |
| I4 | Self-check: `cargo check -p <crates> --all-targets`, `cargo clippy --no-deps -p <crates> --all-targets -q -- -D warnings`, `cargo xtask layers comments ui-rule` (from P0-01 on) | all exit 0 |
| I5 | `git grep -n 'todo!()' -- <target paths>` | no hit outside tests |
| I6 | Fill *Implement* in the record: commits, files, assumptions, open questions | an open question → stop (§1) |

Implement writes **no** acceptance test. A `#[cfg(test)]` helper the interface needs is fine.

## 4. Test

**Input:** the card's **Test** list, `plan.py cases <step> --titles`, the `$SRC` test files it lists, the oracle files the
card names, the public interface from I2. Tests come from the spec (RULES §1, §5), never from the bodies written in I3:
open only the public signatures. **Output:** commits that touch test files only, and the record's *Test* section.

| # | Do | Pass when |
|---|---|---|
| T1 | `plan.py cases <step> --titles > target/vd/<step>/cases.txt` | the file lists every case and its count |
| T2 | Port each listed case, every `.each` row included: same case name with its `[F-…]` id, same test ids, the expected value copied from `$SRC` or the oracle, a `// Ported: <$SRC file> "<case>"` line. A weak `$SRC` case is ported as a strong test of its name (note it) | one Rust test per listed case |
| T3 | Write the card's extra tests (the "Write" items), including its `oracle_<kind>` test when named | each named in the card exists |
| T4 | Make sure the RULES §4.4 minimum exists for each behaviour: 1 invalid or empty input, 1 boundary, 1 error value, 1 failure path (cancel, deadline, engine crash, file deleted) where it applies | listed in the record per behaviour |
| T5 | Run the card's test command; full output to `target/vd/<step>/test-r<round>.log`, read its tail | the summary line is in the record |
| T6 | Sort each failure: **code bug** → record it, leave the test red, do not touch code (Evaluate will fail it); **test bug** (typo, wrong import, wrong fixture path) → fix the test, never its expected value; **`$SRC` or oracle value looks wrong** → stop (§1) | each failure has a class |
| T7 | Count: `git grep -c '// Ported:' -- <test paths>` sums to the `plan.py cases` total | equal, or each difference named in the record |
| T8 | Commit `test(<scope>): port <step> cases`. Fill *Test* in the record | committed; record filled |

Never in Test: `sleep` (except where the behaviour is a delay, RULES §5), `#[ignore]`, `todo!()` in a test, a mock of the
unit under test, an expected value computed by the code under test, an assertion that is only `is_ok()` / not-empty /
"was called", a regenerated oracle file.

## 5. Evaluate

**Input:** the committed `vd/<step>` head, the card's **Evaluate** list, the record. Evaluate trusts nothing written in
Implement or Test: it re-runs everything. **Output:** the record's *Evaluate round <n>* table and verdict.

| # | Do | Pass when |
|---|---|---|
| E1 | `git status --short` | empty: evaluate a commit, not a working tree |
| E2 | `git diff --stat rust_migrate...HEAD`; `git log --stat rust_migrate..HEAD` | only the card's target paths and `results/<step>.md`; Implement commits have no test file, Test commits have only test files; no file under `fixtures/oracle` changed |
| E3 | Run **each** item of the card's Evaluate list. One table row per item: criteria, command, 1–3 verbatim decisive lines, log path, verdict | every row has real output |
| E4 | `plan.py cases <step>` against the `// Ported:` count from T7 | equal |
| E5 | **Red check:** for ≥ 5 new tests (risk L: every new test), make the smallest code break → run → RED → restore → GREEN. For an oracle test: shift one coordinate or one colour level. Risk L also: `cargo mutants -p <crate> --in-diff <(git diff rust_migrate...HEAD)`, list survivors | each one RED then GREEN; `git status --short` empty again; survivors explained or killed by a test in round 2 |
| E6 | Quality scan: `git grep -nE 'sleep\(|#\[ignore\]|todo!\(' -- <test paths>`; read the new tests for weak-only assertions | no hit (a delay behaviour names its `$SRC` case); none weak |
| E7 | Review the diff for what no tool checks: view-only (no write path), hostile input (limits checked before allocating, bounded walks), privacy (RULES §2.1 rule 4), behaviour against the cited `$SRC` code | nothing found, or a row FAIL with the line |
| E8 | Regression: `cargo xtask ci` (+ the step's E2E specs with `--repeat 3` for UI steps; + `cargo xtask oracle` for engine steps from P3-08 on). Full output to `target/vd/<step>/ci-r<round>.log` | exit 0; counts in the record |
| E9 | Verdict: every row PASS → `Verdict: CLOSE`. Any FAIL or NOT VERIFIED → round 1 `Verdict: FIX`, round 2 `Verdict: STOP` | verdict line written |

A check that needs another OS is never in a step's Evaluate list: it is in the phase gate (§9). A check in the list that
cannot run here is NOT VERIFIED, which is a failure.

## 6. Close

| # | Do |
|---|---|
| C1 | Write the record's *Handoff*: at most 8 facts the next steps need (public API, decisions, traps) |
| C2 | Commit the record on `vd/<step>`: `docs(plan): evaluate <step>` |
| C3 | `git switch rust_migrate && git merge --no-ff vd/<step>` (message `feat(<scope>): <step> <title>`, footer `Refs: <step>`) |
| C4 | `plan.py set <step> CLOSED <merge sha>` (refuses unless the last round has only PASS rows and `Verdict: CLOSE`); commit the board `docs(plan): close <step>` with `Refs: <step>` |
| C5 | Push `rust_migrate` (never forced) **only if README Q2 is answered yes**; `git branch -d vd/<step>` |
| C6 | If this closed the phase: run the phase gate (§9). Otherwise go to §2 for the next step |

## 7. Fix (round 2, once)

| # | Do |
|---|---|
| F1 | From the round 1 table, list the failing rows only, with their evidence and log |
| F2 | **Implement:** change only what those rows need. A code bug: no code change before a test that reproduces it exists (RULES §5.11) — if T6 already left one red, use it; if not, write it first in a `test(…)` commit. A crash or hang fix also adds its crafted file to the hostile corpus |
| F3 | **Test:** run the step's full test command again (`test-r2.log`); add a regression test for any bug that had none |
| F4 | **Evaluate:** run all of §5 again as round 2, not only the failed rows |

Never in Fix: change an expected value or an oracle file, delete or weaken a test, widen a bar, widen the card's scope.

## 8. Stop: the gap report

| # | Do |
|---|---|
| G1 | Write `## Gap` in the record: the failing rows with verbatim evidence; what rounds 1 and 2 changed; the suspected cause (for the oracle: the first differing operation); what is missing (fact, decision, machine, key); 2 options and a recommendation |
| G2 | Commit the record on `vd/<step>`: `docs(plan): gap <step>`. Do not merge |
| G3 | `git switch rust_migrate`, `plan.py set <step> GAP <first failing row, one line>`, commit the board `docs(plan): gap <step>`. Do not push |
| G4 | End the session with the question to the owner: *"<step> cannot close: <gap in one line>. Options: A …, B …. I recommend …"* |

When the owner answers: on `vd/<step>`, write the answer under `## Owner answer` in the record (and README §4 if it
approves a difference from `$SRC`); on `rust_migrate`, `plan.py set <step> IN-PROGRESS`; then run one more round from
Implement on `vd/<step>`.

## 9. Phase gate

After the last step of a phase closes, the phase's "Phase gate" checklist is evaluated like a step, with
`results/P<n>-gate.md` and the same loop (one fix round, then stop and ask). A gate failure names the step it belongs
to; the fix is done on a `vd/<step>-fix` branch. Every item is ticked only with its command output in the gate record.
The "CI on 3 OSes" item needs a push: while README Q2 is open, it is a gap for the owner. Then `plan.py check` must print
`OK`.

## 10. Record (`results/<step>.md`, written by `plan.py start`)

```markdown
# <step> · <title>

## Implement (round 1)
- commits:
- files:
- assumptions:
- questions: none

## Test (round 1)
- ported: unit / e2e (plan.py cases: unit <n> · e2e <n>)
- written:
- run:
- failures and class:

## Evaluate (round 1)
| Item | Criteria | Command | Evidence (verbatim) | Log | Verdict |
|---|---|---|---|---|---|

Red checks:
Full CI:
Verdict:

## Handoff
-
```

A fix round appends `## Implement (round 2)`, `## Test (round 2)`, `## Evaluate (round 2)`. A stop appends `## Gap`;
the owner's reply goes in `## Owner answer` (each one allows one more round). `plan.py set <step> CLOSED` refuses unless
the last Evaluate round has only PASS rows and a `Verdict: CLOSE` line, and no round past 2 without an owner answer.
