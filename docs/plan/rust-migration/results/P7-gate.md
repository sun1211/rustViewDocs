# P7 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P7-01…P7-07 ported (66 E2E, 19 unit) | `plan.py cases P7-0<n>` | E2E `13+8+11+13+8+6+7 = 66`, unit `14+1+2+0+0+0+2 = 19`; each step's record has ported = listed; with the 107 of P6 173 of 185 | PASS |
| They are green, three times in a row | `cargo xtask e2e --repeat 3`, on this Windows PC | `690/690 passed`, `3/3 rounds without a failure` at `d37d310` (joint/e2e.log) | PASS here; OPEN on a Mac |
| `cargo xtask trace` | same | `trace: 401 ids, 0 missing` | PASS |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

- `trace` said `402 ids, 68 missing` at first. 67 of them were cases of Word, slides and the fast paths whose Rust tests have been there
  since P1 and P2, without the id of v1.0 in the source. Each was matched by its title, and 130 tests now name their case. The
  68th, `F-UI-21`, is the shell inside VS Code, which README §6 leaves out; `trace` now skips that file.
- The report called three passing cases "not ported", because their names had been changed; it knows them now.
- P7-07 itself stays a gap: its limits for start, memory and CPU were measured on a Mac.
