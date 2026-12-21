# Spike C (P0-04): draw scenes like v1.0, and the maths source

Machine: Apple M1, macOS. Node v24.16.0. Logs: `target/vd/P0-04/{test-r1,maths}.log`.

## What was ported

The parts of `fonts`, `raster`, `scene` and `color` that three of the 13 oracle scenes need: `text` (TrueType outlines,
kerning, anchor, wavy underline, strikethrough), `path` (cubic curves, linear gradient, stroke) and `shadow` (blurred
shadow). Not ported: font substitution and fallback, bidi, images, glow, soft edges, reflection, clips, rotation, dashes,
rounded corners, paper themes. Those scenes are refused with a typed error; P1 ports them.

## Pixels and speed

| Scene | Pixels differing from the oracle | Rust ms | `$SRC` ms, cold | `$SRC` ms, warmed |
|---|---|---|---|---|
| text@1 | 0 | 0.086 | 0.778 | 0.467 |
| text@2 | 0 | 0.135 | 1.275 | 0.395 |
| path@1 | 0 | 0.126 | 0.522 | 0.434 |
| path@2 | 0 | 0.449 | 1.599 | 1.640 |
| shadow@1 | 0 | 0.251 | 1.779 | 1.089 |
| shadow@2 | 0 | 0.987 | 3.799 | 3.272 |

Median of 10. "Cold" is the first 10 runs of a scene, "warmed" is after 200 more. The Rust spike handles fewer cases
than `$SRC`, so the real engine will not be quite this far ahead.

## Maths source

`v8/collect.mjs` records every distinct argument `$SRC` passes to a maths function while drawing the corpus (1,128
documents opened, 1,183 pages drawn). The corpus never calls `exp` or `ln`, so a second fixed sweep of 100,000 arguments
per function covers them. `cargo run --release --bin maths <dir>` compares with V8, bit for bit.

| Function | Real arguments | `std` differs | `libm` differs | Sweep: `std` | Sweep: `libm` |
|---|---|---|---|---|---|
| sin | 2,392 | 110 | 37 | 3,919 | 1,363 |
| cos | 1,245 | 54 | 13 | 4,711 | 1,372 |
| tan | 11 | 2 | 0 | 38,340 | 1,108 |
| atan2 | 40,021 | 6,866 | 70 | 17,929 | 170 |
| exp | 0 | – | – | 9,973 | 42 |
| ln | 0 | – | – | 919 | 104 |
| pow | 5 | 0 | 0 | 0 | 9,664 |
| hypot | 80,016 | 28,430 | 28,307 | 38,126 | 37,508 |

`libm` is off by at most 1 unit in the last place (2 for `hypot`). `std` and `libm` give identical pixels on the three
scenes.

**Choice: the `libm` crate**, with two exceptions that the numbers force:

- `pow`: Rust `std` (`powf`) matches V8 in all 100,005 cases here; `libm::pow` misses 9,664 of the sweep. **Checked on
  macOS only**: `std` calls the OS library, so Windows and Linux must be measured in their phase gates.
- `hypot`: `$SRC` uses it 46 times (stroke lengths, curve steps) and neither source matches V8. `math::hypot` ports V8's
  own algorithm and matches all 180,016 cases.
