# P2 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P2-01…P2-08 ported and passing (261) | `plan.py cases P2-0<n> --titles` against the Rust tests | 261 listed, 261 found; full gate `2077 tests run: 2077 passed`, `exit 0` (joint/ci4.log) | PASS |
| `oracle_text`, `oracle_word`, `oracle_slides`, `oracle_sheet` for every Office file | `cargo nextest run -p vd-engine -E 'test(oracle)'` | PASS each; `16 tests run: 16 passed` (gates/tests.log) | PASS |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

Written on 2026-12-25, long after the phase: its steps had been closed without this record. Everything was run again at `1b8ccde`.
How the cases were counted: 442 of the 633 titles of P1 to P3 stand word for word in a Rust test, 143 more by their number (`F-…`),
and the other 48 were looked up by hand; they have other names, which the records of their steps give.
