# Spike A · engine process (card P0-02)

Measured on `mac-primary` (Apple M1, macOS 27), release build, 2026-12-22.
Command: `cargo run --release --manifest-path spikes/a-engine-process/Cargo.toml -- --measure`

| Measure | Result | Bar |
|---|---|---|
| Small request round trip (1000) | p50 0.011 ms, p95 0.044 ms | p95 < 1 ms |
| 13.1 MiB, pipe / mapped file (30) | p50 3.82 / 3.12 ms, p95 4.63 / 4.15 ms | — |
| 19.2 MiB, pipe / mapped file (30) | p50 5.71 / 6.08 ms, p95 9.56 / 8.45 ms | ≤ `$SRC` wait |
| `$SRC` 19.2 MiB page (`pnpm bench:calls:retina`) | quickest `renderPage` 48.9 ms (includes rendering) | — |
| Cancel of a running request | 0.48 ms | applied on arrival |
| Kill of a stuck child (20) | max 8.64 ms from the decision | < 100 ms |
| Panic / `abort` | parent sees "exited" (exit 101 / SIGABRT) | child exited |
| Crash loop | delays 0, 500 ms, 2 s; stopped at the 4th exit | `$SRC` restart policy |
| Children left after 20 runs | 0 (`pgrep -f engine-host`) | none |

**Recommendation: the pipe.** The mapped file is not clearly faster (it wins at 13 MiB and loses at the 19 MiB median),
and it needs `unsafe`, a temp file that holds page pixels (document content on disk) and its cleanup.

Not measured: Windows and Linux; encode time of a real frame header; transfer while the pipe is busy with other requests.
