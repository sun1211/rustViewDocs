# P3 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P1, P2 and P3 ported (54 + 261 + 318), except the 2 that test the TypeScript fixture builder | `plan.py cases P<n>-0<m> --titles` against the Rust tests | 633 listed, 633 found; the 2 are not in the list | PASS |
| Every corpus file as v1.0 | `cargo xtask oracle` | `1458 files, 3465 pictures, worst 0.0000 %`, `1458 files checked, 0 problem(s)`, `exit 0` (gates/oracle.log) | PASS |
| Engine phases at most those of v1.0 | `cargo xtask perf --repeat 5` | `29 phases, 0 slower than v1.0` (P10-01/perf-5.log) | PASS |
| `vd-dev` works | `cargo nextest run -p vd-dev` | `PASS … every_command_prints_what_v1_printed` (gates/tests.log) | PASS |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

Written on 2026-12-25, long after the phase: its steps had been closed without this record. Everything was run again at `1b8ccde`.
How the cases were counted: 442 of the 633 titles of P1 to P3 stand word for word in a Rust test, 143 more by their number (`F-…`),
and the other 48 were looked up by hand; they have other names, which the records of their steps give.
