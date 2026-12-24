# P6 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P6-01…P6-08 ported and passing (107 E2E, 33 unit) | `plan.py cases P6-0<n>`; last gate of P6 at `39868c3` | E2E `13+4+3+43+17+13+6+8 = 107`, unit `0+0+0+16+8+1+0+8 = 33`; each step's record has ported = listed; `2017 tests run: 2017 passed`, `exit 0` | PASS |
| The 107 E2E cases green 3 times in a row | `cargo xtask e2e --repeat 3`, on this Windows PC | `411/411 passed`, `3/3 rounds without a failure` (P6-08/e2e-all-2.log) | PASS here |
| The same on `mac-primary` | – | not run: no Mac | OPEN (needs a Mac) |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

The run at `890cc74`; after it only the script that takes the pictures and the report were changed.
