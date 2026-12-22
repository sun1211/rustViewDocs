# P0 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| README Q2 answered; if yes, `rust.yml` green on 3 OSes | — | Q2 has no answer; nothing is pushed. Windows and Linux are not run | OPEN (owner) |
| 5 spike reports with numbers, passed or decided; pipe or shared memory and the maths source in ARCHITECTURE | `ls spikes/*/REPORT.md`; `grep -n 'P0-02\|P0-04' ARCHITECTURE.md` | a, b, c, d, e reports; line 420 `pipe, not shared memory (spike P0-02…)`; line 617 `P0-04 measured`. P0-03 passed after the owner chose A | PASS |
| `fixtures/{corpus,oracle,perf,data}` and the `$SRC` E2E baseline committed | `git ls-files fixtures` | corpus 1461, oracle 10225, perf 3, data 4, `src-e2e-baseline.md` | PASS |

Open for the owner: Q2. Until then this item stays open in every gate; later steps go on (owner: record it and move on).
