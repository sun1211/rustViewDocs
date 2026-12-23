# P4 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P4-01…P4-14 ported and passing (318) | `plan.py cases P4-<n>`, last gate of P4 at `bd8c116` | `35+25+70+43+0+10+0+19+6+35+28+18+5+24 = 318`; each step's record has ported = listed (P4-01: its 35 cases in 29 tests); `1772 tests run: 1772 passed, 2 skipped`, `exit 0` | PASS |
| Every `ViewerApi` method in a Handoff | each of the 48 names of `viewer-api.ts` looked up in `results/P4-*.md` | 48 methods, none missing | PASS |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

Not in this gate: P4-07 (macOS platform) is TODO and needs a Mac. It lists no case, so the first item does not depend on it.
