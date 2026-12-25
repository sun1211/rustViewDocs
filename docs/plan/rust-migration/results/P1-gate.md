# P1 phase gate

| Item | Command | Evidence | Verdict |
|---|---|---|---|
| Cases of P1-01…P1-07 ported and passing (54) | `plan.py cases P1-0<n> --titles` against the Rust tests | 54 listed, 54 found; full gate `2077 tests run: 2077 passed`, `exit 0` (joint/ci4.log) | PASS |
| Corpus images byte-equal | `cargo nextest run … -E 'test(oracle)'` | `PASS … image_corpus_decodes_byte_equal_to_the_oracle` (gates/tests.log) | PASS |
| 13 scenes within the D5 bar | same | `PASS … scene_oracle_exported_scenes_are_within_the_bar` | PASS |
| No panic under proptest | same, `test(hostile_generated)` | `hostile_generated_{xml,zip,compound_file,images,fonts}`, 5 of 5 PASS | PASS |
| CI on 3 OSes | – | README Q2 has no answer; only Windows was run | OPEN (owner) |

Written on 2026-12-25, long after the phase: its steps had been closed without this record. Everything was run again at `1b8ccde`.
How the cases were counted: 442 of the 633 titles of P1 to P3 stand word for word in a Rust test, 143 more by their number (`F-…`),
and the other 48 were looked up by hand; they have other names, which the records of their steps give.
