# ADR 0026: No bitmap transport codec and no rasteriser pool (measured)

- **Status:** Accepted (2026-11-13)
- **Deciders:** project (performance round 3, plan decisions D-3 and D-5: "spike first, go or no-go by a threshold")
- **Supersedes:** nothing. Closes review items O-2 and O-3 of `docs/review/performance-review-2026-11-12.md` and plan ids
  `F-PERF-23` and `F-PERF-26` as **not built**.

## Context

After the first four phases of round 3 two large ideas were left, both gated by the plan on a measurement:

- **O-2, a lossless run-length code for the bitmaps that cross the port** (decision D-3). Pages are mostly paper colour, so the
  payload should shrink a lot. Threshold: encode + transfer + decode under 50 % of today's structured-clone time for text
  pages, and no worse than +10 % for photo pages.
- **O-3, a `worker_threads` pool inside the engine process that draws pages in parallel** (decision D-5). Trigger: a burst of
  three retina pages still over 60 ms after phase 3. Measured trigger: 87 to 100 ms in the app (`bench:calls:retina`), 59 to
  66 ms in the engine alone, so the spike was warranted.

Both were prototyped on a throw-away basis and measured on this machine (8 cores, macOS), with the real fixtures, first in Node
and then in the built app. Nothing of either is in the tree; the prototype of the pool is kept outside the repository.

### O-2: the run-length code

| Page (retina scale 2.5, 1530 × 1980) | raw clone in Node | RLE size | encode | clone of the code | decode | RLE total |
|---|---|---|---|---|---|---|
| Word report (text) | 1.8 ms | 7 % | 4.8 ms | 1.8 ms | 2.9 ms | 9.6 ms |
| Word photo report | 1.1 ms | 30 % | 3.6 ms | 1.1 ms | 1.0 ms | 5.6 ms |
| Scanned PDF (JPEG page) | 1.0 ms | 63 % | 4.6 ms | 1.1 ms | 21.3 ms | 27.0 ms |

The code is lossless on all three. In the app, the wire of a page (stamped in the engine process, read when the message reaches
the renderer) was 12 to 15 ms for 13.1 MiB and 17 to 27 ms for 19.5 MiB. A codec has to cost under half of that: it would add
about 5 ms of encode on the engine's single thread (which also draws the next page) and 3 ms of decode on the renderer's main
thread, for roughly 75 % of today's wire time on text pages and far more on scans. **No-go** by the plan's own threshold.

### O-3: the pool

Burst of three retina text pages (scale 3), engine only, on real page scenes:

| | burst |
|---|---|
| serial on the engine's thread (warm) | 59 ms |
| pool of three workers, cold workers | 53 ms |
| pool of three workers, after a synthetic warm-up of three pages each | 32 ms |
| pool of three workers, warm | 24 ms |

A page scene is 8 KiB and clones in 0.05 ms; the workers start in 137 ms and read the font pack in 12 ms each. The warm-up
(about 190 ms of CPU per worker, in the background) is needed: a worker's first pages are 2 to 2.5 times slower than the engine
thread's. So in isolation the pool is 2.4 times faster. In the app, with a pool that started 200 ms after the engine was ready, a
warm-up, and the file opened 1.5 s later, the same burst (calls to `renderPage`, latency of the slowest of the three):

| | workers 3 | no pool |
|---|---|---|
| DPR 1, first burst | 45 to 47 ms | 40 to 41 ms |
| DPR 1, second burst | 39 to 45 ms | 39 to 41 ms |
| DPR 2, first burst | 68 ms | 61 to 63 ms |
| DPR 2, second burst | 91 ms | 91 ms |

**No user-visible gain, slightly worse.** The three pages are finished together, and their bitmaps then cross to the renderer one
after another, 12 to 27 ms each at DPR 2, on the engine process's main thread and the renderer's. Serial drawing hides most of
that transfer behind the drawing of the next page; the pool shortens only the part that was already hidden. At DPR 1 the drawing is
too short (about 8 ms per page) for the extra messages and thread wake-ups to pay off. An Electron utility process cannot hand a
`MessagePortMain` to a worker thread, so the workers cannot send to the renderer themselves.

## Decision

1. **The bitmap transport stays a plain structured clone** of `{ width, height, rgba }`. No codec is added; `PROTOCOL_VERSION`
   is not touched for it.
2. **The engine draws on its own thread.** No `worker_threads` pool, no `SharedArrayBuffer` font sharing, no cancel flag.
3. **Revisit** only when one of these changes the numbers: a transport that does not copy (a shared-memory bitmap between the
   engine and the renderer), a page cost that is much larger than the transfer (heavier effects, a larger default scale), or an
   engine process that serves several windows at once. The measurements above are the baseline to beat; the scripts are
   `bench:calls` and `bench:calls:retina` (which now let the app settle for 1.5 s before opening a file, so background work is
   in its steady state; `CALLS_SETTLE_MS=0` gives the old behaviour).

## Consequences

- The retina page burst stays at 87 to 100 ms in the app; the wire (12 to 27 ms a page) is now the largest single piece of it.
  The next real gain is in how bitmaps cross, not in how they are drawn.
- No new moving parts in the engine process (threads, shared memory, crash handling of workers), and no extra memory (three
  more V8 isolates and their glyph caches).
- The negative results are kept as numbers here so that the question is not opened again without something new.

## Compliance

- Plan §8.4 and §8.7 and feature ids `F-PERF-23`, `F-PERF-26` are marked "not built (measured)".
- `docs/desktop/convention.md` keeps the probe list that reproduces the numbers (`bench:calls:retina`, `bench:engine`).
