# Plan: performance round 3 (fix every finding of the 2026-11-12 review)

Inputs: [`review/performance-review-2026-11-12.md`](../review/performance-review-2026-11-12.md) (findings N-1 to N-14, and the status of
O-1 to O-8), [`issue/desktop-performance.md`](../issue/desktop-performance.md) (rounds 1 and 2, the probes, the rules), [`convention.md`](../convention.md)
§7, §11.2, §11.6, §15, §17, [`architect.md`](../architect.md) §4.1, §6.1, §7.2, §11.

Scope: every **new** finding (N-1 to N-14 and the low items of review §4.4), and every item still **open** from rounds 1 and 2
(O-1 to O-4, O-6 to O-8). Items that need an owner decision are planned too, but they are marked and wait for the decision
in §2.

Status: **implemented** (2026-11-13). Every step is built or was ruled out by its own measurement; each section ends with
the result where it differs from the plan, and the review's §1 table has the measured numbers. The round landed as one commit
(`941829f`, also merged as `51787cd` through the mobile branch), not one commit per step as rule 3 asks; the ids were switched on
together in §9. A follow-up review against this plan fixed the gaps it found (late sheet warnings, the indexing yield during dialogs,
the media bytes kept by open packages, a timing-sensitive protocol test) and brought this document in line with the code.

## 0. Rules for this round

These rules are the ones that made rounds 1 and 2 safe. They apply to every step.

1. **Measure first, with the same probe, before and after.** Use the median of at least three runs, each in a fresh
   process. Phase 0 adds the probes and fixtures that the later phases need. No optimisation starts before its "before"
   number exists.
2. **Pixels do not change unless a decision says so.** Every step marked "pixels: identical" must leave
   `pnpm bench:digest` byte-identical on all fixtures, including the new photo fixtures of phase 0. The steps that change
   pixels (N-6b, O-4, possibly O-3) wait for decision D-1 or D-4.
3. **One step, one commit, one guard.** Each step lands with the test named by its id (`[F-PERF-…]`, `[F-DESK-…]`,
   `[F-VIEWER-…]`). Commits use Conventional Commits with no co-author or AI trailers (§17.1).
4. **Ids become live when their step lands.** `tools/check-trace.mjs` reads every `| F-…-NN |` row in `docs/plan/*.md` and
   fails `pnpm check` if no test carries that id. Until a step is implemented, its id is written **in backticks** in the
   tables below (`` | `F-PERF-05` | ``), which the checker does not read. The commit that implements a step removes the
   backticks from its row and sets the status to **done**.
5. **Before finishing each phase:** `pnpm check`, `pnpm test`, `node apps/desktop/e2e/run.mjs` (all specs, visual
   baselines included), `pnpm bench:digest` compared with the digest taken before the phase, and the phase's probes.
   Remember that vitest runs `ui-dom`, `react` and `protocol` tests against core's built `dist/` (run `pnpm typecheck`
   first), and that the digest and the E2E suite run the last build (`pnpm bench:build`).
6. **The code conventions still hold:** no `null`, no `any`, no `console.*`, no TS `enum`, named exports, `.js` relative
   imports, JSDoc on exports, an inline step comment in every function (`pnpm check:comments`), typed errors, and limits
   checked before allocating.

## 1. Overview

| Phase | Items | Pixels | Risk | Depends on |
|---|---|---|---|---|
| 0 Measurement | photo fixtures, image bench, soak probe, show-fps probe, digest baseline, `--cold` start | — | none | — |
| 1 Image fast paths | N-2, N-3, N-5, N-1 (+ PDF image path), N-6a | identical | low to medium (differential tests) | 0 |
| 2 Memory lifecycle | N-4, N-9, N-8, N-7, N-12 | identical | medium (new protocol method) | 1 (N-2 gives stable picture ids) |
| 3 Responsiveness | N-10a, N-10b, O-6, N-13, low items | identical | low | 0 |
| 4 Robustness | O-7, O-8 | identical | low | — |
| 5 Larger items | O-1a, N-11, N-14, O-2 (spike), and with a decision: O-1b, N-6b, O-4, O-3 | identical, except where a decision allows | medium to high | 1 to 3 measured |

Expected gains, from review numbers (to be confirmed by the phase 0 probes):

| Case | Today | Target after the phase |
|---|---|---|
| Word page with one full-width 12 MP photo, retina, first render | ~1.5 s (decode 0.95 s + draw 0.5 s) | phase 1: < 0.35 s (decode faster, draw ~8× faster) |
| Same page drawn again (zoom, thumbnail) | ~0.5 s | phase 1: < 0.08 s |
| 70-slide deck with a 12 MP master background: thumbnails of all slides | ~70 decodes ≈ 66 s of engine time; up to 2.9 GiB held | phase 1: 1 decode; phase 2: ≤ the decoded-image budget |
| Slide-show fade, retina | a few frames per second | phase 1: frame time ≈ composite + transport (~40 ms), ~25 fps |
| Background, documents open | up to ~550 MB of pixels held | phase 2: visible pages only (~100 MB on retina) |
| PDF page after indexing finished | interpreted and images decoded again | phase 3: unchanged cache, no extra work |

## 2. Decisions needed before implementing

These are the owner's to make. Each has a recommendation. The steps that depend on them are marked "waits for D-n".

| Id | Question | Options | Recommendation |
|---|---|---|---|
| D-1 | N-6b: may JPEG pictures that are drawn at half size or less be decoded at reduced size in the DCT domain (1/2, 1/4, 1/8)? This changes pixels: a different filter than "decode in full, then box-reduce". | (a) no, only the byte-identical decoder speed-up (N-6a); (b) yes, with a tolerance: max channel difference ≤ 8 and a mean ≤ 1 against today's output on the photo fixtures; visual baselines refreshed after review | **(b)**, after N-6a and N-4 have landed and been measured. It cuts decode work and memory 4 to 64 times for thumbnails and page-width photos |
| D-2 | O-1b: may sheets be parsed when first shown instead of at open? A damaged sheet's warning would then appear when the tab is opened, not when the file opens. | (a) keep eager; (b) lazy, with the sheet list, names, visibility and tab colours still read at open | **(b)**, after O-1a. Most workbooks are opened to look at one sheet |
| D-3 | O-2: try a fast lossless codec for bitmaps over the port? | (a) leave it; (b) a spike with a go/no-go threshold (§8.4) | **(b)**: pages are mostly paper colour, so a run-length code should be small and fast; the spike decides |
| D-4 | O-4: clustered coverage buffers in `fillPolylines`. A few pixels change by one level. | (a) no; (b) yes, under the same tolerance rule as D-1 | **(a) for now.** Revisit after phase 1, when text again dominates the profile |
| D-5 | O-3: a `worker_threads` pool for rasterising, inside the engine process | (a) no; (b) ADR 0026 and a spike after phases 1 to 3 | **(b)**, but only if, after phase 3, a burst of three retina pages still takes over 60 ms |
| D-6 | N-7: when to release memory | hide or minimise for ≥ 30 s; system idle ≥ 5 min; OS suspend or screen lock: release at once | **as stated.** The pages on screen are always kept, so coming back costs nothing unless the user scrolls |
| D-7 | N-9: engine bitmap cache budget on desktop | 256 MiB today | **64 MiB** (web 32, mobile 16) |
| D-8 | N-4: budget for decoded pictures and their reduced copies | none today | **256 MiB desktop**, 128 web, 64 mobile, as a new `OpenLimits.maxDecodedImageBytes` |

**As built:** D-1 (b), D-2 (b), D-3 (b: spike, no-go), D-4 (a), D-5 (b: spike, no-go), and D-6, D-7 and D-8 with the recommended
values.

## 3. Phase 0: measurement and fixtures

Nothing in phases 1 to 5 can be judged without these. None of them changes the product.

### 3.1 Photo fixtures (test builders, no binary assets)

`packages/engine-ts/test/fixtures/` gets builders that make large pictures in code, so nothing big is committed:

- `photoPng(w, h, seed)`: a deterministic noisy gradient, deflated, so it neither compresses to nothing nor decodes trivially.
- `photoJpeg(...)`: a small **test-only baseline JPEG encoder** (`fixtures/jpeg-encoder.ts`, ~150 lines: 4:4:4 and 4:2:0,
  optional restart interval, standard quantisation tables). It gives deterministic JPEGs of any size.
- `photoDocx({ photos: n, w, h })`: Word, one full-width picture per page.
- `photoDeck({ slides: n, masterPhoto: true })`: Slides, with a picture on the **slide master** that every slide shows.
- `scanPdf({ pages: n, w, h })`: PDF, one page-sized DCT or Flate image per page (`fixtures/pdf.ts` already builds PDFs).

Small, real JPEGs for the decoder's differential test (progressive, CMYK, Adobe YCCK, odd sizes) are made once with
`sips` or ImageMagick from the synthetic images and committed under `packages/engine-ts/test/fixtures/images/` (a few KB
each). They are generated from our own pixels, so there is nothing to license. Their SHA-256 values are listed in a README
next to them.

`apps/desktop/e2e/make-perf-fixtures.mjs` writes the four documents (12 MP pictures) for the probes.

### 3.2 Probes

| Probe | New or extended | Answers |
|---|---|---|
| `e2e/bench-engine.mjs` | extended | photo cases: decode, first render, second render, thumbnail of the photo docx, deck and scan PDF; decodes counted |
| `e2e/bench-images.mjs` | new | micro-benchmarks of `Canvas.drawImage`, `reduceBox`, `decodeJpeg`, `decodePng`, PDF `drawImage`, at fixed sizes (the numbers of review §6) |
| `e2e/soak.mjs` | new | built app: open the four photo fixtures and the 177-page document, scroll each through, close two, hide the window for 40 s, show it; prints `app.getAppMetrics()` working set per process and the e2e-only cache statistics (§5.4) after each step |
| `e2e/show-fps.mjs` | new | built app at DPR 2: start a show on the photo deck with a 1 s fade, count frames drawn and the median frame time |
| `e2e/startup.mjs --cold` | extended | runs `sudo -n purge` before each launch when allowed, otherwise prints that the cold mode is unavailable; manual only (review §3.3) |

Scripts: `pnpm bench:images`, `pnpm bench:soak`, `pnpm bench:show` next to the existing `bench:*` scripts. Built in addition:
`pnpm bench:photos` (the photo cases of `bench-engine.mjs`, used for the N-6b A/B) and `pnpm bench:interact` (fast zoom and fast
scroll while indexing runs, the measurement of §6.2 and §6.3). They print medians,
like the others, and are not part of the pass/fail suite.

### 3.3 Baselines

Take and keep, in the PR description of each phase: `pnpm bench:digest before.json` (now including the photo fixtures),
`bench:engine 7`, `bench:images`, `bench:calls:retina`, `bench:soak`, `bench:show`, `bench:startup 7`.

## 4. Phase 1: image fast paths (pixels identical)

### 4.1 N-2 Slides: one decode per picture: `F-PERF-05`

*Problem:* `OpcPackage.bytes` inflates the part again on every call and returns a new array, so `ImageCache` (keyed by
array identity) decodes a master or layout picture once per slide (review §5.4).

*Change:*
1. `package/opc.ts`: an LRU cache of inflated parts keyed by the stored part name, used only for **media parts**
   (`/media/` in the path, or a picture MIME type from `mimeForPart`), with a byte budget (default 64 MiB, bounded by
   `maxTotalBytes`). XML parts stay uncached: they are parsed once and their text is dropped. `bytes()` returns the cached
   array on a hit, so the same picture is always the same `Uint8Array`.
2. The arrays are treated as read-only everywhere they are used. Add a comment on `bytes()`, and check with a grep that no
   caller writes into one.
3. `word/docx.ts:425,1207` get the same identity for free: two drawings of one part now share one decode.

*Pixels:* identical by construction.
*Guard:* `[F-PERF-05]` in `engine-ts/test/perf-equivalence.test.ts`: `bytes()` returns the same array twice; rendering
every slide of `photoDeck({ slides: 70 })` calls the decoder once for the master picture (a test-only counter through an
optional `decode` hook in `ImageCache`'s constructor, default `decodeImage`); the bitmaps equal those of a fresh engine.
*Measure:* `bench:engine`, photo deck thumbnails, before and after.

### 4.2 N-3 Slide-show transitions: draw each slide once per transition: `F-PERF-06`

*Problem:* `show.frame` renders `from` and `to` again on every animation frame (`slides/handle.ts:123-125`).

*Change:*
1. In the show controller, a one-entry cache `{ prevSlide, slide, scale, from, to }`. It is filled on the first frame of
   a transition and cleared by `next`, `previous`, `goto`, `start` and `dispose`, and whenever the key changes.
2. `compositeTransition` keeps taking the two bitmaps. Check that it does not write into its inputs (read it; copy first if
   it does).
3. Morph keeps its per-frame scene (it interpolates shapes), but the two `render(…)` scene builds are already cached by
   the 64-slide cache, so nothing changes there.

*Pixels:* identical: the same two bitmaps, composited the same way.
*Guard:* `[F-PERF-06]` in `slides-effects.test.ts`: frames at t = 0, 0.25, 0.5 and 1.0 of a fade, push and wipe are
byte-equal to frames from a controller with the cache disabled; `renderScene` runs exactly twice for the whole transition
(test-only counter, as in 4.1).
*Measure:* `bench:show` (frames per second during a 1 s fade at DPR 2), before and after.

### 4.3 N-5 PDF: keep reduced images across renders: `F-PERF-07`

*Problem:* `pdf/raster.ts:66-68` makes the `shrunk` cache once per render, so every page render, thumbnail and tile
box-filters each large image again.

*Change:*
1. Move the cache to the PDF handle: `WeakMap<PdfImage, Map<number, PdfImage>>`, created in `createPdfHandle` and passed in
   `PdfRenderOptions`. The entries die with the `PdfImage`, which dies with the interpreted page (bounded by
   `PAGE_CACHE`). Phase 2 (N-4) adds them to the global budget.
2. `shrink`: compute the source row once per output row, and drop the per-pixel `Math.min` when the block is inside the
   image (the common case); keep the clamped loop for the last row and column. The arithmetic per pixel is unchanged.

*Pixels:* identical.
*Guard:* `[F-PERF-07]` in `pdf-render.test.ts`: page, thumbnail and four tiles of `scanPdf` rendered with one handle are
byte-equal to the same renders from fresh handles; the second render does not call `shrink`'s block loop (counter).
*Measure:* `bench:engine` scan PDF: page, thumbnail, 4 tiles.

### 4.4 N-1 `Canvas.drawImage` without objects per pixel: `F-PERF-08`

*Problem:* `raster/canvas.ts:277-315` makes an object and three closures for every pixel. Drawing a 3000×2000 picture at
2550×1700 takes 504 ms; an allocation-free loop takes 61 ms (review §6.1).

*Change:*
1. `sampleBilinear` becomes `sampleInto(img, u, v, out: Float64Array)`. The four-tap arithmetic is written out in the same
   order of operations (`(at(x0,y0)·(1−fx) + at(x1,y0)·fx)·(1−fy) + (…)·fy`). It writes into one scratch array per call of
   `drawImage`.
2. Precompute, per destination row, `v` and its clamped `y0`, `y1` and `fy`, and per destination column, `u`, `x0`, `x1`
   and `fx` (two typed arrays of the destination width). These are the same expressions as today, evaluated once instead of
   once per pixel.
3. A private `blendRgba(i, r, g, b, a)` holds the body of `blend` (the same statements, the same `Math.round`). `blend`
   calls it, so there is only one copy of the compositing arithmetic.
4. The fast loop calls `blendRgba` directly. Pixels with `a === 0` are skipped, as today (`px.a > 0`).
5. `clipBox`, `clipMask` and `blendFn` are honoured inside `blendRgba` exactly as today. No separate path, so no second
   behaviour to test.
6. `reduceBox` (already typed-array code) stays. Its per-buffer cache moves into the N-4 budget in phase 2.

*Pixels:* identical. The prototype of the review used other rounding; this plan keeps every expression.
*Guard:* `[F-PERF-08]` in `engine-ts/test/perf-equivalence.test.ts`: a verbatim copy of today's `drawImage` and
`sampleBilinear` as the reference (as `xml-differential` keeps the old parser). 2,000 random cases: source sizes 1 to 300
px, transparent and opaque sources, crops, flips, opacities, destinations that are fractional, partly off-canvas, smaller
(with box reduction) and larger, with and without `clipBox`, `clipMask` and `blendFn`. Output bytes must be equal.
*Measure:* `bench:images` (target: the 504 ms case under 90 ms) and `bench:engine` photo docx.
*Result:* built as planned, byte-identical. The retina case went from 562 to 134 ms, so the 90 ms target was **not met**; the rest
is the bilinear arithmetic itself, kept operand for operand so the pixels do not change. At scale 1.5: 291 to 56 ms.

### 4.5 PDF image paint without objects per pixel: `F-PERF-09`

*Problem:* `pdf/raster.ts:416-443` paints images through `fillPolylines` with a `PaintFn` that allocates an array in
`bilinearOrNearest` and an object for its result, for every pixel.

*Change:*
1. Upright images (the matrix has no rotation or shear, which covers almost every scan and photo): rasterise the
   destination rectangle row by row with the same inverse-matrix sampling, the same `smooth` rule and the same
   `bilinearOrNearest` arithmetic (written into a scratch array), and composite through the canvas's coverage path. The
   quad's edge coverage must equal what `fillPolylines` gives: for an upright quad that is the fractional area at the four
   edges, so compute it the same way, or, simpler and safer, keep `fillPolylines` for the **edge rows and columns** and use
   the direct loop for the **interior**, where coverage is exactly 1.
2. Rotated and sheared images keep today's path.

*Pixels:* identical.
*Guard:* `[F-PERF-09]` in `pdf-render.test.ts`: a differential test against the old `drawImage` with random matrices
(upright, flipped, fractional edges, rotated), stencils, `/Interpolate` on and off, soft masks and clip paths, byte-equal.
*Measure:* `bench:engine` scan PDF.
*Result (built differently, same guard):* there is no separate loop for the inside of upright images. Every image, rotated or not,
still gets its coverage from the same polygon accumulation, now through `Canvas.fillPolylinesInto`, which asks the paint for a colour
in a scratch array and composites it with `blendRgba`. The work per pixel that was removed is the allocation: the array of
`bilinearOrNearest` and the colour object. This is byte-identical by construction (the same accumulation, the same sampling
arithmetic, the same compositing), keeps one path for every matrix, and was enough: scan PDF zoom step 255 to 174 ms with §4.3.

### 4.6 N-6a JPEG decoder speed-up: `F-PERF-10`

*Problem:* a 12 MP JPEG decodes in 951 ms. The code shows why (`image/jpeg.ts`): `idct8x8` rebuilds its 64-entry cosine
table with `Math.cos` and allocates two `Float32Array`s **for every block**; Huffman decoding reads one bit at a time and
looks up a `Map` after each bit; colour conversion builds a new array with `planes.map` for every pixel.

*Change (all byte-identical):*
1. The cosine table is a module constant, computed with the same expression into a `Float32Array` (so the same float32
   values). `idct8x8` takes a scratch `t` from its caller.
2. Huffman: a 9-bit lookahead table built from the same `(length, code) → symbol` pairs, with the bit-by-bit `Map` path
   kept for longer codes. The bit reader keeps its exact `0xFF00` and marker behaviour; with a lookahead it must not read
   past a marker, so the lookahead path is used only when at least 16 bits are buffered without a marker, and the old path
   handles the rest.
3. `toRgba`: per-plane row and column index arrays (`Math.floor(y·sy)`, `Math.floor(x·sx)`) computed once; plain local
   variables instead of `s`; the same YCbCr, CMYK and clamping expressions.
4. Profile first (`node --cpu-prof` on `bench-images.mjs`), and do the three changes in the order of the profile.

*Pixels:* identical (same symbols, same float32 IDCT, same conversion).
*Guard:* `[F-PERF-10]` in `engine-ts/test/jpeg-differential.test.ts`: a verbatim copy of today's decoder as the reference.
Every JPEG in `fixtures/images/`, 500 encoder-made JPEGs (random sizes 1 to 64 px, 4:4:4 and 4:2:0, restart intervals),
and 5,000 mutations of them (flipped bytes, truncations, marker damage) give equal output, or both give `undefined`.
*Measure:* `bench:images` (target: 12 MP under 300 ms).
*Result:* built as planned, byte-identical on valid and damaged files. A 12 MP JPEG went from 1,418 to 561 ms, so the 300 ms target
was **not met**: the Huffman decode is now the floor. N-6b (§8.5) reduces the work for thumbnails and overviews instead.

## 5. Phase 2: memory lifecycle (pixels identical)

### 5.1 N-4 One budget for decoded pictures: `F-PERF-11`

*Problem:* `ImageCache` (a `WeakMap`), `reduceBox`'s module-level `REDUCED` map and the PDF `shrunk` maps have no byte
budget (review §5.3).

*Change:*
1. A new engine module `image/picture-cache.ts`: `PictureCache`, a byte-budgeted LRU (the same algorithm as core's
   `LruCache`; the engine cannot import feature code from core beyond its interfaces, so it gets its own small copy or uses
   the exported `LruCache` if the boundaries allow it; check `pnpm check:boundaries`). Keys:
   - decoded pictures: by source `Uint8Array` identity, through a `WeakMap<Uint8Array, number>` id table (stable since N-2);
   - reduced copies: by `(picture id, fx, fy)`;
   - PDF decoded images and their reductions: by `PdfImage` identity, through the same id table.
2. `ImageCache.get`, `reduceBox` and the PDF `ImageRef.get` / `shrink` go through it. A picture evicted and needed again is
   decoded again, with the same bytes and the same result.
3. Its budget is `OpenLimits.maxDecodedImageBytes` (D-8). Add it to `formats/limits.ts` for the three profiles and to
   `resolveLimits`, and pass the limits to `createTsEngine` (engine-wide, shared by all documents).
4. One picture larger than the whole budget is decoded, drawn and not kept, as `LruCache.set` already does for values
   above the budget.
5. `PictureCache.clear()` is the hook that N-7 calls.

*Pixels:* identical.
*Guard:* `[F-PERF-11]` in `engine-ts/test/picture-cache.test.ts`: the budget is never exceeded (sum of byte lengths); LRU
order; a re-decoded picture gives equal bitmaps; a 1 MiB budget with the photo docx renders every page byte-equal to an
unlimited budget; `clear()` frees everything.

### 5.2 N-9 Smaller engine bitmap cache: `F-PERF-12`

*Change:* `apps/desktop/src/engine/host.ts` passes `renderBudgetBytes` to `createViewer`. The value comes from a new
`renderBudgetFor(profile)` in `core/formats/limits.ts` (D-7: 64 / 32 / 16 MiB), so web and mobile hosts use it too.
*Guard:* `[F-PERF-12]` in `core/test`: `renderBudgetFor` values, and `createViewer` uses it when the host passes none.
*Measure:* `bench:soak` engine working set after the scroll step.

### 5.3 N-8 The UI forgets closed documents and old revisions: `F-PERF-13`

*Change:* in `react/src/runtime.tsx` `createRuntime`, subscribe to the snapshot store. Keep the last
`Map<docId, revision>`. When an id disappears, call `deletePrefix(`${id}:`)` on `bitmaps`, `content`, `sizes` and
`outlines`. When a revision changes, delete the keys `${id}:${old}:` of the older revision. The subscription is torn down in
`ViewerProvider`'s cleanup together with `snapshots.disconnect`.
*Guard:* `[F-PERF-13]` in `react/test/react.test.ts`: with a fake viewer, closing a document empties its entries in all four
caches; a revision bump removes the old revision's entries and keeps the other documents' entries.

### 5.4 N-7 Release memory when hidden, idle or suspended: `F-PERF-14`, `F-PROTO-09`, `F-DESK-192`

*Change:*
1. **Core.** `ViewerApi.releaseMemory(level: "background" | "suspend"): Promise<void>`. In `ViewerService` it calls
   `render.trim(0)` and the engine's new optional `DocumentEngine.releaseMemory?(): void`, which `createTsEngine` implements
   as `PictureCache.clear()`. "suspend" also drops `SheetService` bands. The search index is **not** dropped: rebuilding it
   costs more than it holds.
2. **Protocol.** Add `releaseMemory` to `METHODS` and `METHOD_NAMES` with the schema
   `z.tuple([z.enum(["background", "suspend"])])`, and bump `PROTOCOL_VERSION` to 3.
3. **UI.** A new hook `useMemoryRelease()` in `react` (used once in `ViewerRoot`):
   - `visibilitychange` to hidden starts a 30 s timer (D-6). When it fires, the hook trims the UI `bitmaps` cache to the
     **pinned keys** and calls `viewer.releaseMemory("background")`. Becoming visible again cancels the timer.
   - `LruCache` gets `pin(key)` and `unpin(key)`. `usePageBitmap`, `useTileBitmap` and `useThumbnail` pin their key while
     mounted and enabled, and unpin it in their effect cleanup. `trimTo` skips pinned entries. This keeps the canvases'
     sources, so a page on screen stays sharp and nothing re-renders on return.
4. **Desktop main.** `powerMonitor` `suspend` and `lock-screen` post `{ type: "release-memory", level: "suspend" }` to the
   engine (a new `ToEngine` message, handled in `host.ts` by calling `viewer.releaseMemory`). A 60 s poll of
   `powerMonitor.getSystemIdleTime()` sends `"background"` once when idle reaches 5 min (D-6). The poll is one timer in
   main; it stops while the window is hidden, because the renderer path covers that case.
5. **E2E-only statistics.** With `--e2e`, a `{ type: "stats" }` request returns `render.cachedBytes`,
   `PictureCache.bytes` and the UI's `bitmaps.bytes`, through a test hook in `main.ts` (the pattern of the existing E2E
   hooks, convention §15). `bench:soak` and the E2E test read it.

*Pixels:* identical. Behaviour: when the user returns, pages on screen are drawn at once; pages scrolled to after that are
rendered again (and their pictures decoded again).
*Added by the follow-up review:* the engine's release also drops the media parts each open package keeps (§4.1: up to 64 MiB per
Word, sheet or slide package, outside the picture budget). The engine tracks the packages of the open documents and forgets one when
its document is disposed; `TsDocumentEngine.mediaBytes` is the probe. Bytes that a document model or a cached slide scene still
refers to stay alive through that reference, so the release frees what nothing else holds.
*Guards:*
- `[F-PERF-14]` in `core/test`: `releaseMemory` empties the render cache and calls the engine hook; open documents still
  render the same bytes afterwards.
- `[F-PROTO-09]` in `protocol/test`: the method crosses the transport, and a bad level is a validation error.
- `[F-DESK-192]` in a new `e2e/specs/16-memory.spec.mjs`: open the photo docx and scroll; emulate a hidden page
  (`page.evaluate` dispatching `visibilitychange` with an overridden `document.visibilityState`, as the suite already
  emulates other states) and advance the timer (`--e2e` shortens it to 1 s through `VIEWDOCS_E2E_RELEASE_MS`); the stats
  show the engine caches at 0 and the UI cache at the pinned pages only; when shown again, the visible page canvas still
  matches its pixels (the check of `14-sharpness`) with no new `renderPage` for it.
*Measure:* `bench:soak`: working sets before and after the hide step.

### 5.5 N-12 Bounded UI cell map for sheets: `F-PERF-15`

*Change:* `react/src/sheet-controller.ts`: tiles are kept in LRU order (a `Map<string, readonly number[]>` from tile key to
the cell keys it added). Past 256 tiles (about 520,000 cells at 64 × 32), the oldest tiles that are **not in the current
visible range** are dropped: their cells are deleted and their `loaded` key removed, so they are fetched again when needed.
A failed tile (not cancelled) is still marked loaded, as today, so it is not retried in a loop.
*Guard:* `[F-PERF-15]` in `react/test`: scrolling a fake 200,000-row sheet top to bottom never holds more than the cap;
scrolling back refetches; the visible tiles are never evicted.

## 6. Phase 3: responsiveness (pixels identical)

### 6.1 N-10a PDF text without churning the page cache: `F-PERF-16`

*Change:* `pdf/handle.ts`: a second LRU for text runs (`runsCache`, 64 pages; runs are small). `textRuns(i)` and `find`
read the display cache when the page is there; otherwise they interpret the page, keep **only the runs** in `runsCache`,
and do not insert the display list into the display cache. `render`, `renderArea`, `links` and hit tests keep using the
display cache. Images are decoded lazily on paint (`interp.ts:638-645`), so interpreting for text never decodes pictures.
*Guard:* `[F-PERF-16]` in `pdf-text.test.ts`: render page 0, then read the text of pages 1 to 300; page 0 is still in the
display cache (render it again with a counter on `interpretPage` that stays at 1 for page 0); the runs are equal to those
read through the display path.

### 6.2 N-10b Indexing gives way to the page being read: `F-PERF-17`

*Change:*
1. `protocol/src/server.ts`: `serveViewer(viewer, transport, options?: { onLoad?: (foreground: number) => void })`. It
   counts running requests whose method is not one of `searchAll`, `suggest` or `prepareSearch`, and reports the count when
   it changes.
2. `apps/desktop/src/engine/host.ts` keeps that count and passes `createViewer` a `yieldToHost` that waits a 0 ms timer,
   then, while the count is above 0, waits in 4 ms steps, **at most 250 ms per slice**, so indexing always finishes.
3. `searchLimitsFor("desktop").sliceMillis` goes from 12 to 8.

*Result:* built as planned, with one change from the follow-up review: the opening calls (`pickAndOpen`, `openFiles`,
`openRecent`, `reload`) do not count either. They stay pending while the file picker or an open dialog (password, large file) waits
for the user, and counting them held indexing to one 8 ms slice every quarter of a second for as long as the dialog was up. The
measurement used `bench:interact` instead of a new `bench:calls` case.

*Guard:* `[F-PERF-17]` in `core/test` (indexing with a fake busy host: no slice starts while busy until the 250 ms cap, then
it goes on; the results equal those of an idle run) and in `protocol/test` (the count excludes search methods and returns to
0 after errors and cancellations).
*Measure:* a new case in `bench:calls`: open a 300-page PDF with search warm, then time the zoom of page 1 while indexing
runs.

### 6.3 O-6 Requests cancelled before they start never run: `F-PERF-18`

*Problem:* `serveViewer` starts a request when its frame arrives. A render runs synchronously, so `cancel` frames queued
behind it are read only after the next requests have started.

*Change:* `server.ts`: incoming `req` frames go into a FIFO, and one `setImmediate` (or `setTimeout(0)` in non-Node hosts,
through an injected `defer`) drains it. `cancel` frames are applied **on arrival**: they abort a running request, or remove
a queued one (answered with a cancelled wire error, so each request still gets exactly one response). Each drain starts
**one** request whose body is synchronous, then defers again, so frames that arrived during a render (cancels most of all)
are read before the next request starts. `MAX_IN_FLIGHT` counts queued plus running.
*Guard:* `[F-PERF-18]` in `protocol/test`: three renders queued then two cancelled behind a slow (synchronous) first one:
the cancelled ones never call the viewer, and each gets one "cancelled" response; ordering of uncancelled requests is
kept; the in-flight limit still answers "busy".
*Measure:* `bench:calls` fast zoom: the number of stale renders after a zoom (today up to `MAX_CONCURRENT_LOADS` = 3).

### 6.4 N-13 Snapshots keep unchanged objects: `F-PERF-19`

*Change:* `react/src/snapshot-store.ts` `accept`: before `setState`, reuse the previous `ViewerDocument` for every
document whose fields are shallowly equal (arrays such as `warnings`, `missingFonts` and `sheets` compared element-wise),
and the previous `view`, `recents`, `capabilities` and `searchIndex` when they are equal. The snapshot object itself is
new, so subscribers still see the new revision.
*Guard:* `[F-PERF-19]` in `react/test`: an index-progress snapshot leaves `useActiveDocument()` returning the same object;
a changed document gets a new object.

### 6.5 Low items: `F-UI-18`

- `ThumbnailList`: the scroll handler stores the position in a ref and updates state once per `requestAnimationFrame`, like
  `PagedViewer`.
- `SlideshowScreen` `wake`: `setIdle(false)` only when it is idle; the timer is still restarted on every move.

*Guard:* `[F-UI-18]` in `ui-dom/test`: twenty scroll events within one frame render the list once; pointer moves while
not idle do not re-render the show.

## 7. Phase 4: robustness

### 7.1 O-7 Engine crash back-off and a visible state: `F-DESK-193`, `F-DESK-194`

*Change:*
1. `apps/desktop/src/main/restart-policy.ts` (pure): `nextRestart(history: readonly number[], now: number)` returns
   `{ restart: true, delayMs }` with delays 0, 500 ms and 2 s for the first three exits within 60 s, then
   `{ restart: false }`.
2. `engine-process.ts` uses it. When it gives up, it calls a new `EngineEvents.onGiveUp`.
3. `main.ts`: on every engine exit, all `describeWaiters` resolve with `[]` and `engineReady` becomes false. On give-up,
   main sends `CHANNELS.engineStatus` (`"stopped"`) to the window. The preload exposes `onEngineStatus` on the bridge, and
   the renderer shows the existing failure screen with "The viewer stopped. Restart ViewDocs to continue." and a Restart
   button (`app.relaunch()` through a new channel).
4. After a successful restart, the reloaded window shows a notification "The viewer restarted" (desktop follow-ups §7).
   Main passes a `?restarted=1` query to `loadFile`, and `ViewerRoot` reads it through `HostBridge`.

*As built:* the first three exits within 60 s restart the engine (after 0, 500 and 2000 ms); a fourth within that minute is given up
on. Main reloads the window with `?restarted=1` and the UI shows "The viewer restarted"; give-up sends `"stopped"` and the renderer
replaces the app with `EngineStoppedState` and its Restart button.
*Guards:* `[F-DESK-193]` in `apps/desktop/test/restart-policy.test.ts`: the delays, the window and the give-up.
`[F-DESK-194]` in `e2e/specs/16-memory.spec.mjs` (or `01-shell`): kill the engine process (its pid from
`app.getAppMetrics()`, type `Utility`); the window reloads and shows the notification; with
`VIEWDOCS_E2E_ENGINE_CRASH=boot` (an `--e2e`-only hook that makes `host.ts` exit at boot), the app shows the "stopped" state
after three tries and does not spin.

### 7.2 O-8 Warnings that appear after layout reach the user: `F-VIEWER-16`

*Change:*
1. `ViewerService.describe` reads `d.handle.warnings` (live) instead of the copy made at registration. The Word handle's
   `warnings` getter is cheap: it is a map over warnings plus a `fonts.missing` over the document's font names. Check that
   with a profile of `buildSnapshot` on the 177-page document; memoise per layout revision if it is not.
2. `pageSizes(docId)` forces the full layout for Word. After it, compare the warning codes with those already shown for
   that document; if new ones appeared (`pages-truncated`), publish, and push a "warning" notification with the same text
   the open dialog uses. The open-time dialog stays as it is, so no extra dialog interrupts reading.

*Guard:* `[F-VIEWER-16]` in `core/test`: with `maxPages: 5`, the snapshot after `pageSizes` lists `pages-truncated` and
the notification is queued once (not again on the next `pageSizes`).
*Result (built differently):*
- Core does not push the notification. `ViewerDocument` gained `lateWarnings` (the warnings the open dialog could not list), and
  `ViewerApp` turns each one into a "warning" notice, once per document, kind and count.
- Live warnings are read only for **Word and sheets**. Decks learn their substituted fonts and PDFs their skipped images as pages
  are drawn; surfacing that as a late notice broke six E2E specs (the slide-show and palette baselines, and F-DESK-172 "cancelling is
  silent"), so those kinds keep the open dialog's list.
- Sheets were added by the follow-up review, for §8.2: a sheet that cannot be read when it is first shown adds `sheet-skipped`.
  The count above the dialog's count is late, and `sheetGeometry` publishes when it changes. Before, that warning never reached the
  user: only the placeholder cell showed.

## 8. Phase 5: larger items

### 8.1 O-1a Stream sheet rows into the cell loop: `F-PERF-20`

*Problem:* opening the 200,000-row sheet builds the whole `sheetData` tree, then walks it; garbage collection takes 16 %
of the open.

*Change:*
1. `package/xml.ts`: `parseXml(src, limits, hooks?: { onClose?: (node: XNode, depth: number) => boolean })`. When `onClose`
   returns `true`, the closed node is **not** appended to its parent (it was handed over). Node counting and depth limits
   are unchanged, and error paths are unchanged.
2. `sheet/xlsx.ts`: the worksheet is parsed with a hook that takes each `row` whose parent is `sheetData` and runs today's
   row body (`parseSheet` lines 326-380, moved into a `readRow(row, …)` function) at once. Everything else in
   `parseSheet` runs after the parse, on the much smaller tree.
3. The shared-strings part gets the same treatment for `si` (it can be as large as the sheet).

*Pixels and data:* identical models.
*Guard:* `[F-PERF-20]`: `xml-differential.test.ts` gains a hooked mode (a hook that hands over and collects nodes, then
re-attaches them, must give the same tree and the same errors on the 16,000 random documents); `sheet.test.ts` compares the
`WorkbookModel` of every sheet fixture and of a generated 50,000-row workbook, streamed and unstreamed, deeply equal.
*Measure:* `bench:perf` and `bench:engine` 200,000-row open (today ~970 ms in Node, 798 ms in the app), and a CPU profile
for the share of garbage collection.

### 8.2 O-1b Parse sheets on first use (waits for D-2): `F-PERF-21`

*Change:* the workbook reader keeps each sheet's part name and parses it on the first `geometry`, `window`, `objects`,
`cellInfo` or `find` that needs it (the first sheet is parsed at open, see the result below). A sheet that fails then becomes an empty sheet with an error placeholder, and its
warning is added to `handle.warnings` (which reaches the user through 7.2). Recalculation and defined names that refer to
other sheets parse those sheets on demand.
*Guard:* `[F-PERF-21]` in `sheet.test.ts`: open reads one sheet; switching sheets parses the next; models equal to the
eager ones; a damaged second sheet opens the workbook and warns when shown.
*Result (built, D-2 b):* guard tests are in `sheet-lazy.test.ts` (six). Opening a workbook of five sheets of 40,000 rows each
went from 637 ms to 185 ms (Node), because only the first sheet is read at open; a sheet that cannot be read becomes a one-cell
placeholder, `sheet-skipped` is counted once when it is first shown and reaches the reader as a late warning (§7.2), and
recalculation reads the sheets a formula refers to.
*A trade-off found by the final E2E run:* the first version parsed nothing at open (71 ms for that workbook). For a one-sheet
workbook the whole parse then moved in front of the first `sheetGeometry` call (580 ms for the 200,000-row fixture) and a
request sent just after the file appeared, such as closing it, waited 400 to 500 ms behind it (it made F-DESK-88 fail three times
in five runs; HEAD takes 15 to 24 ms). The first sheet, which the viewer shows at once, is therefore parsed at open, while the
loading bar is up; the other sheets stay lazy.

### 8.3 N-11 The UI draws bitmaps off the main thread: `F-PERF-22`

*First:* `bench:calls:retina` and a Performance trace of scrolling the photo docx: how long `putImageData` blocks the main
thread for a 13 to 19 MiB page. Continue only if it is above ~4 ms per page.

*Change:* `ui-dom/src/viewers/bitmap-canvas.tsx`: `createImageBitmap(new ImageData(…), { premultiplyAlpha: "none",
colorSpaceConversion: "none" })`, then draw it on a `bitmaprenderer` context with `transferFromImageBitmap`. A stale result
is discarded if the bitmap prop changed meanwhile. Keep `drawBitmap` with `putImageData` for the slide show, where frames
replace each other and ordering matters, unless the trace shows a gain there too. Pages are opaque, so their pixels are
identical. Thumbnails of pages with transparent pictures are opaque too (paper background).
*Guard:* `[F-PERF-22]`: the `14-sharpness` E2E spec passes unchanged (one bitmap pixel per device pixel, exact values),
plus a `ui-dom` test that a superseded bitmap is never drawn over a newer one.
*Result (not built):* the first step of this section decided it. `putImageData` blocked the main thread for 0.8 to 3.6 ms per
retina page (13 to 19.5 MiB) in `bench:calls:retina` (three runs), 0.1 ms per thumbnail, always under the 4 ms threshold.

### 8.4 O-2 Bitmap transport codec, spike first (waits for D-3): `F-PERF-23`

*Spike (1 to 2 days, throw-away branch):* a run-length code over 32-bit pixels (runs of equal pixels, literal blocks), the
encoder in the engine and the decoder in the renderer, measured on the retina pages of the fixtures with `bench:calls:retina`.
**Go** if encode + transfer + decode is under 50 % of today's structured-clone time for text pages and no worse than +10 %
for photo pages (where the encoder falls back to raw automatically when the code grows past 90 % of the raw size).
*If go:* `protocol` carries `Bitmap` as `{ width, height, rgba }` or `{ width, height, rle }`; core's `Bitmap` type is
unchanged on both sides (the client decodes before resolving); version bump.
*Guard:* `[F-PERF-23]`: the round trip is byte-identical on random and fixture bitmaps; the size bound on the decoder
(`width × height × 4`) is enforced before allocating (hostile peer).
*Result (no-go, [ADR 0026](../adr/0026-no-bitmap-codec-no-rasteriser-pool.md)):* the code is lossless and small on text pages (7 %
of the raw size) but costs 4.8 ms to encode and 2.9 ms to decode for a page whose whole wire time in the app is 12 to 15 ms
(measured by stamping the response frame in the engine process): about 75 % of today's time against a threshold of 50 %. On a
scanned page the code is 63 % of the raw size and decoding takes 21 ms. Not built.

### 8.5 N-6b Reduced-size JPEG decoding (waits for D-1): `F-PERF-24`

*Change:* `decodeJpeg(bytes, maxPixels, scaleDenom: 1 | 2 | 4 | 8)`, with a scaled IDCT (8×8 → 4×4, 2×2, 1×1, DC only).
`PictureCache` keys gain the denominator. `renderScene` and the PDF path ask for the largest denominator that keeps the
drawn size at or below the decoded size (computed from the destination size in device pixels, as `reduceBox` already does).
*Guard:* `[F-PERF-24]`: the tolerance of D-1 against today's output on the photo fixtures; denominator 1 byte-identical to
N-6a; visual baselines reviewed and refreshed in their own commit.
*Result (built, D-1 b), changed three times by what the measurements showed:*
1. *The transform is the exact box average, not a truncated IDCT.* A scaled IDCT that keeps only the low N × N coefficients
   (what libjpeg does) differed from "decode, then box-reduce" by a mean of up to 3.8 and a maximum of 12 on real photos, and
   by more on 4:2:0 files, because it is a different filter and subsampled chroma came out coarser than the reduced pixels. The
   decoder instead folds the inverse DCT and the box filter into one 8-coefficient-to-N-sample matrix per axis (using all the
   coefficients), and gives subsampled components proportionally more samples per block. Against the box-reduced full decode:
   largest difference 4 to 7 and mean 0.1 to 0.8 on real files and encoder-made photos at 1/2, 1/4 and 1/8.
2. *The denominator divides the painter's block size.* The painter averages blocks of `floor(f)` source pixels per device pixel
   (f), then samples bilinearly. The first rule, "largest power of two that keeps one source pixel per device pixel", left a
   leftover of 1.5 to 2 pixels at some sizes; a rule that bounded the leftover still averaged a block of 16 where today's output
   averages 17, and on the fixtures (a gradient plus noise) a different block size is a different noise realisation: a scan over
   2 to 26 source pixels per device pixel gave a mean up to 1.5 and a maximum of 8, over the agreed mean of 1. The rule that meets
   the tolerance by construction is the largest of 8, 4 and 2 that divides `floor(f)` on both axes, else 1: the total block is then
   exactly today's, the output differs by at most 7 (mean at most 0.8) where a reduction is made and is byte-identical where it is
   not. The price: floors of 9, 11, 13, … are not reduced.
3. *Only overview-sized draws are reduced (`floor(f)` ≥ 8), and a full decode that exists already is reused.* With the rule of 2
   applied to every size, the end-to-end A/B on the photo document (`bench:photos`, reduced decode on against off, three runs) gave
   a faster first page (375 against 681 ms) and faster thumbnails (709 against 1197 ms), but a zoom step of 718 ms against 97 ms,
   because every step to a block size with another divisor decoded the picture again, and for the scan PDF a thumbnail after the
   page decoded the 8 MP picture a second time (447 ms against 27 ms). A page is zoomed; an overview has one size. So page-sized
   draws stay on the full decode (byte-identical to the path before round 3, whatever was drawn before), thumbnails and overviews
   use the reduced decode when no full decode is kept, and the full decode is used when it is (`PictureKeeper.peek`).
Final measurement (`bench:photos`, Node, reduced decode on against off, median of three runs): first render 703 against 689 ms and
zoom 101 against 104 ms (page-sized: the same path); thumbnails of the pages not yet decoded 678 against 1208 ms for the photo
document (−44 %) and 278 against 851 ms for the scan PDF (−67 %); the deck, whose slides share one master photo, is unchanged.
A 12 MP 4:2:0 JPEG decodes in 561 ms in full, 324 ms at 1/2, 195 ms at 1/4 and 147 ms at 1/8 (`bench:images`; the Huffman decode is
the floor). Images with a mask (`/SMask`, `/Mask`) are never reduced (the mask is resampled onto the picture). Digest: all 33
fixtures of the oracle are byte-identical to the build before round 3; only the new `photoLong` key is added. Trade-off that remains:
a thumbnail's pixels can differ by at most 7 levels (mean 0.8) from the full-decode path depending on whether the full picture was
decoded when it was drawn; and a picture drawn first as a thumbnail and then as a page is decoded twice (the small copy, then the full
picture), as the full picture is decoded once either way, this costs the small copy's decode (150 ms at 1/8 for a 12 MP photo).

### 8.6 O-4 Clustered coverage (waits for D-4): `F-PERF-25`

As described in `desktop-performance.md` §4.2. Planned only if D-4 is (b): differential test with the agreed tolerance,
then digest and baselines refreshed in their own commit.

### 8.7 O-3 Parallel rasterising (waits for D-5): `F-PERF-26`

ADR 0026 first: a `worker_threads` pool (2 to 4 workers) inside the engine process; font bytes in a `SharedArrayBuffer`;
scenes and display lists structured-cloned to a worker (their size is measured in the spike); decoded pictures transferred
or decoded in the worker that draws them (each worker has its own `PictureCache` share). Cancellation through a shared
`Int32Array` flag that `renderScene` checks every 200 items, as it checks the signal now.
*Guard:* `[F-PERF-26]`: renders on the pool byte-equal to the main thread; cancellation within one check interval; a
worker that crashes is replaced.
*Result (no-go, [ADR 0026](../adr/0026-no-bitmap-codec-no-rasteriser-pool.md)):* the trigger was met (a burst of three retina
pages: 87 to 100 ms in the app), so the spike was built: a pool of three workers started 200 ms after the engine is ready,
with the fonts in shared memory, a shared cancel flag, scenes cloned in (8 KiB, 0.05 ms) and bitmaps transferred back, with
a synthetic warm-up because a cold worker draws 2 to 2.5 times slower. In the engine alone the burst fell from 59 ms to 24 to 32 ms;
in the app the slowest of the three calls was 45 against 40 ms at DPR 1 and 68 against 61 ms at DPR 2: the bitmaps still cross to
the renderer one after another (12 to 27 ms each at DPR 2), and serial drawing had been hiding that transfer behind the next
page. Not built; the prototype is not in the tree.

### 8.8 N-14 Bundle size budget (no id)

`apps/desktop/scripts/build.mjs` prints a warning when `host.cjs` exceeds 2.2 MB or the renderer bundle exceeds 450 KB, and
`desktop/convention.md` "Performance probes" names the budget. It is a warning, not a failure, so that a feature is never
blocked by it; the reviewer sees it in the build log.

## 9. Feature ids

The ids are written in backticks until their step lands (rule 4). The step's commit removes the backticks and sets
**done**.

| Id | Feature | Where | Phase | Status |
|---|---|---|---|---|
| F-PERF-05 | A picture part is inflated and decoded once per document, however many slides, layouts or drawings show it | `engine-ts/test/perf-equivalence.test.ts` | 1 | **done** |
| F-PERF-06 | A slide-show transition draws its two slides once; every frame is byte-equal to the uncached composite | `engine-ts/test/slides-effects.test.ts` | 1 | **done** |
| F-PERF-07 | PDF images reduced for one render are reused by later renders, thumbnails and tiles, with equal bytes | `engine-ts/test/pdf-render.test.ts` | 1 | **done** |
| F-PERF-08 | `Canvas.drawImage` gives exactly the bytes of the per-pixel reference, without objects per pixel | `engine-ts/test/perf-equivalence.test.ts` | 1 | **done** |
| F-PERF-09 | PDF upright images paint exactly the bytes of the reference path | `engine-ts/test/pdf-render.test.ts` | 1 | **done** |
| F-PERF-10 | The faster JPEG decoder gives exactly the old decoder's output, on valid and damaged files | `engine-ts/test/jpeg-differential.test.ts` | 1 | **done** |
| F-PERF-11 | Decoded pictures and their reduced copies stay within one byte budget, with equal pixels when decoded again | `engine-ts/test/picture-cache.test.ts` | 2 | **done** |
| F-PERF-12 | The host's bitmap cache budget follows the platform profile | `core/test` | 2 | **done** |
| F-PERF-13 | The UI caches forget a closed document and a document's older layouts | `react/test/react.test.ts` | 2 | **done** |
| F-PERF-14 | Releasing memory empties the host caches (and the media bytes the open packages kept) and keeps the pages on screen | `core/test`, `react/test`, `engine-ts/test/picture-cache.test.ts` | 2 | **done** |
| F-PROTO-09 | `releaseMemory` crosses the transport; bad levels never reach core | `protocol/test` | 2 | **done** |
| F-DESK-192 | Hidden for a while, the app releases its caches; shown again, the page on screen is intact and is not rendered again | E2E `16-memory` | 2 | **done** |
| F-PERF-15 | The UI cell map of a sheet stays bounded while scrolling and never drops the visible tiles | `react/test` | 2 | **done** |
| F-PERF-16 | Reading a PDF's text for search does not push the pages being viewed out of the page cache | `engine-ts/test/pdf-text.test.ts` | 3 | **done** |
| F-PERF-17 | Search indexing waits while the page being read is requested, at most a bounded time per slice; opening calls that wait on the user do not hold it back | `core/test`, `protocol/test` | 3 | **done** |
| F-PERF-18 | A request cancelled before it starts never reaches the viewer and still gets exactly one answer | `protocol/test` | 3 | **done** |
| F-PERF-19 | Snapshots keep the objects of unchanged documents, so nothing re-renders for them | `react/test` | 3 | **done** |
| F-UI-18 | Thumbnail scrolling renders once per frame; the slide show does not re-render on every pointer move | `ui-dom/test` | 3 | **done** |
| F-DESK-193 | The engine is restarted with back-off three times and given up on at a fourth exit within a minute | `apps/desktop/test/restart-policy.test.ts` | 4 | **done** |
| F-DESK-194 | After an engine restart the user is told; after giving up the app shows a stopped state instead of looping | E2E `16-memory` | 4 | **done** |
| F-VIEWER-16 | Warnings that appear after the open dialog (pages truncated by layout, a sheet that cannot be read when first shown) reach the snapshot and a notification, once | `core/test` | 4 | **done** |
| F-PERF-20 | Sheet rows and shared strings are read as they are parsed, with models equal to the tree-based reader | `engine-ts/test/xml-differential.test.ts`, `sheet.test.ts` | 5 | **done** |
| F-UI-20 | A slide's audio and video players abandon their load before their blob URLs are revoked, so changing slides quickly never makes the browser fetch a revoked URL (the other source of the same console error) | `ui-dom/test/slide-media.test.tsx` | 5 | **done** |
| F-UI-19 | A sheet picture's blob URL is revoked only after its load has finished, so switching sheets quickly no longer logs "ERR_FILE_NOT_FOUND" (found by the final E2E run) | `ui-dom/test/object-images.test.ts` | 5 | **done** |
| F-PERF-21 | Sheets are parsed when first used, with equal models; a damaged sheet warns when shown | `engine-ts/test/sheet-lazy.test.ts` | 5 (D-2) | **done** |
| `F-PERF-22` | Page bitmaps are drawn from an image bitmap off the main thread, pixel for pixel, and never out of order | E2E `14-sharpness`, `ui-dom/test` | 5 | **not built (measured):** `putImageData` takes 0.8 to 3.6 ms per retina page, under the 4 ms threshold of §8.3 |
| `F-PERF-23` | Bitmaps cross the port in a lossless run-length code, byte-identical and bounded before allocating | `protocol/test` | 5 (D-3) | **not built (measured no-go):** about 75 % of the wire time on text pages, far more on scans, against a threshold of 50 % (ADR 0026) |
| F-PERF-24 | JPEG pictures drawn small are decoded at reduced size, within the agreed tolerance | `engine-ts/test/jpeg-reduced.test.ts` | 5 (D-1) | **done** |
| `F-PERF-25` | Clustered glyph coverage within the agreed tolerance | `engine-ts/test` | 5 (D-4) | **not built:** D-4 (a); text is not the dominant cost after phase 1 |
| `F-PERF-26` | Pages rasterised on a worker pool are byte-equal to the main thread and can be cancelled | `engine-ts/test` | 5 (D-5) | **not built (measured no-go):** 2.4 times faster in isolation, no gain in the app (ADR 0026) |

## 10. Order of work and checkpoints

1. **Phase 0** (1 to 2 days). Checkpoint: the baseline numbers are recorded in the PR description, and the digest includes
   the photo fixtures.
2. **Phase 1** in the order N-2, N-3, N-5, N-1, PDF image path, N-6a (about 5 to 7 days). Checkpoint: digest unchanged,
   `bench:images`, `bench:engine` and `bench:show` against the targets of §1.
3. **Phase 2** in the order N-4, N-9, N-8, N-7, N-12 (about 4 to 5 days). Checkpoint: `bench:soak` before and after; the
   E2E suite including `16-memory`.
4. **Phase 3** in the order N-10a, O-6, N-10b, N-13, low items (about 3 days). Checkpoint: `bench:calls` fast zoom and the
   indexing case.
5. **Phase 4** (about 2 days).
6. **Phase 5:** O-1a and N-11 (measurement first), N-14; then the decision-gated items, each in its own PR.

After each phase, update:
- `review/performance-review-2026-11-12.md` §1 table: a status column with **done** and the measured result;
- `issue/desktop-performance.md` §5: the O-items that are closed, with their numbers;
- `issue/desktop-follow-ups.md` §7 (engine crash UX) and §18 (performance);
- `desktop-app-plan.md` §2.5: a pointer to this plan's ids, and §3 if a budget changes;
- the user memory notes, if a new pitfall was found (for example a probe that needs a rebuild).

## 11. Not in this round

- Lazy font-pack loading: decided by the `--cold` probe of phase 0. If a cold start reads the pack in more than ~30 ms,
  it gets its own small plan (it changes core's boot contract, review §3.3).
- System fonts, print, presenter view and the other non-performance follow-ups in `issue/desktop-follow-ups.md`.
- A semantic search signal (ADR 0025 §3).
