# P5 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P5-01…P5-09 ported and passing (32) | `plan.py cases P5-0<n>`, last gate of P5 at `ec2d08d` | `7+7+16+0+0+0+0+2+0 = 32`; each step's record has ported = listed; `1879 tests run: 1879 passed (21 slow), 2 skipped`, `exit 0` | PASS |
| R4 and size within the hard gates | `cargo xtask resource` (P5-09, on this Windows PC) | `33.430 MB …; hard 60 MB: ok`, `34.093 MB (…); hard 262.9 MB: ok` | PASS here |
| Start and R0 within the hard gates | same | `1.504 s …; hard 0.42 s: OVER`, `145.160 MB …; hard 131 MB: OVER` | OPEN: over on this PC; the gates are those of `mac-primary` (P7-07), Windows is P9-03 |
| `walking_skeleton` 20/20 on `mac-primary` | – | only on this Windows PC: `80/80 passed`, `20/20 rounds without a failure` (P5-07) | OPEN (needs a Mac) |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

The numbers of `resource` are those of P5-09; they were not measured again after P5-08.
