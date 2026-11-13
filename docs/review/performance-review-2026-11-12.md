# Performance review, round 3: start-up, idle, long sessions and images

Date: 2026-11-12. Branch `task/search-01-hybrid-core` at `fe7bd70`. Machine: Apple M1, 8 cores, 16 GB, macOS 27.2, Electron 45.2.2,
Node 24.16.0. Same machine as the earlier rounds.

The earlier rounds are recorded in [`issue/desktop-performance.md`](../issue/desktop-performance.md) (round 1, 2026-11-05: open, load,
display; round 2, §8, 2026-11-07: start-up, idle, size). This review does **not** repeat them. It does two things:

1. It checks every item from those rounds against the code as it is now: is it still in place, and was anything that was open
   since implemented? (§2)
2. It looks for **new** problems in four scenarios the earlier rounds did not cover in depth: starting the app (cold, after the
   OS has booted), going from idle back to active, keeping the app open for a long time, and image processing. (§3 to §6)

The new features since round 2 are all in scope: the PDF, vector and Figma kinds, document tabs, pixel-exact display
(`a51958f`, `02e6902`) and hybrid search (`740df43` and the commits after it).

Status values: **done**, **kept** (done earlier and still in place), **open**, **new** (found in this review).

The fix for every finding is planned in [`plan/performance-round-3-plan.md`](../plan/performance-round-3-plan.md).

## 1. Summary

| # | Finding | Scenario | Evidence | Impact | Effort | Status, measured (2026-11-13) |
|---|---|---|---|---|---|---|
| N-1 | `Canvas.drawImage` allocates objects for every pixel | images | measured: 504 ms to draw one photo at retina page width; an allocation-free loop does it in 61 ms | **high**: a page with one photo takes 10 to 25 times as long as a text page (19 ms) | M | **done.** `drawImage` without objects per pixel, byte-identical (F-PERF-08, digest): 3000 × 2000 into a retina page 562 → 134 ms, at scale 1.5 291 → 56 ms (target under 90 ms at retina **not met**) |
| N-2 | Slides read the same picture from the ZIP again for every slide, so it is decoded once per slide | images, long session | measured: `OpcPackage.bytes` returns a new array on every call (4.2 ms for 2 MB); `ImageCache` is keyed by array identity | **high**: a 12 MP master background costs ~0.95 s to decode on *every* slide, and up to 64 copies of 46 MiB stay in memory | S | **done.** One decode per document however many slides or drawings show a picture (F-PERF-05): photo deck, 8 slides, thumbnails after the first 11,719 → 5 ms; first slide 1,760 → 704 ms |
| N-3 | Slide-show transitions draw both slides from scratch on every frame | images, active | code: `show.frame` → `raster(prev)` and `raster(slide, 0, 0)` on every frame | **high**: transitions run at a few frames per second; with photos, about one | S | **done.** A transition draws its two slides once (F-PERF-06): frames in the 1 s fade 1 → 27, first frame 689 → 51 ms (`bench:show`) |
| N-4 | Decoded images and their reduced copies have no memory budget | long session | code: `WeakMap` with no budget in `ImageCache`, plus one reduced copy per scale in `reduce.ts` | **high**: memory grows with every photo viewed; 46 MiB per 12 MP photo | M | **done.** One byte budget (256 MiB desktop), released per document on close (F-PERF-11): pictures held after the soak run 817 → 253 MiB |
| N-5 | PDF: large images are box-filtered again on every render, thumbnail and tile | images | code: the `shrunk` cache is created in `newTarget`, so it lasts one render | medium to high for scanned PDFs | S | **done.** PDF reductions are kept between renders, thumbnails and tiles (F-PERF-07, F-PERF-09): scan PDF, zoom step 255 → 174 ms |
| N-6 | JPEG decoding takes ~80 ms per megapixel and always decodes at full size | images | measured: 12 MP JPEG in 951 ms, PNG in 276 ms | high for photo-heavy files; the fix changes pixels, so the owner must decide | L | **done** (6a and 6b, decision D-1 b). 6a: the decoder is faster and byte-identical (F-PERF-10): 12 MP JPEG 1,418 → 561 ms (target under 300 ms **not met**). 6b: reduced-size decode for overview sizes within the agreed tolerance (F-PERF-24): thumbnails of pages not yet decoded 2,927 → 678 ms (photo document) and 1,926 → 278 ms (scan PDF); page-sized draws unchanged |
| N-7 | Nothing reacts to the window being hidden, to idle time or to memory pressure | idle | code: `RenderService.trim()` is never called; the UI caches are never trimmed | medium: up to ~550 MB of pixels stay held while the app is in the background | S | **done.** Hidden 30 s, idle 5 min, suspend or lock release the host bitmaps and decoded pictures and keep the pages on screen (F-PERF-14, F-DESK-192): after 40 s hidden host bitmaps 63 → 0 MiB, pictures 253 → 0 MiB; coming back 3 ms with no render. (macOS working-set figures were not reliable; the app's own counters are the evidence) |
| N-8 | The UI keeps the pixels of closed documents | long session | code: nothing calls `deletePrefix` on the UI caches | medium: up to 192 MB held for nothing after closing documents | S | **done** (F-PERF-13). UI bitmaps after closing two documents 190 → 5 MiB |
| N-9 | The same pixels are cached twice (engine 256 MB, UI 192 MB) | long session, idle | code: `RenderService` and `createRuntime` budgets | medium | S | **done.** Host cache 256 → 64 MiB on desktop (F-PERF-12); the UI keeps the pages on screen |
| N-10 | Search indexing competes with reading and churns the PDF page cache | active | code: `PAGE_CACHE = 10`; the indexer interprets every page through that cache | medium: after indexing, the page being read is interpreted again and its images are decoded again | M | **done** (F-PERF-16, F-PERF-17, F-PERF-18). Fast zoom of a page of a 300-page PDF while indexing 1,148 → 516 ms; search ready after 3 → 2 s; fast scroll: requests that ran to the end 166 → 43, cancelled 0 → 115 (`bench:interact`) |
| N-11 | The UI draws page bitmaps with `putImageData` on the main thread, and keeps the bytes as well as the canvas | images | code: `bitmap-canvas.tsx` | medium; not measured here (use `bench:calls`) | M | **not needed (measured).** `putImageData` took 0.8 to 3.6 ms per retina page, under the plan's 4 ms threshold |
| N-12 | While one sheet is open, its UI cell map grows without limit | long session | code: `SheetController.cells` | low to medium (large sheets only) | S | **done** (F-PERF-15). The UI cell map is capped at 256 tiles and never drops the visible ones |
| N-13 | Every snapshot rebuilds every document object, so all subscribers re-render | active | code: `buildSnapshot`, `useActiveDocument` | low | S | **done** (F-PERF-19, F-UI-18). Snapshots keep the objects of unchanged documents; thumbnail scrolling renders once per frame |
| N-14 | Engine bundle +22 % since round 2 (1.59 MB to 1.94 MB) | start-up | measured: no start-up regression in an A/B run (§3) | low; worth a size guard | S | **done.** Build prints the sizes against budgets: engine bundle 1,918 KB (budget 2,253 KB), renderer 380 KB (450 KB). Start-up A/B against the build before round 3: home screen visible 355 to 363 ms against 367 to 419 ms, first pixels of each kind unchanged |

Effort: S = about a day with tests, M = a few days, L = a week or more, or it needs a decision.

Recommended order: **N-2, N-3, N-5** (small, local, no pixel change), then **N-1** (the largest gain, with a byte-equality
guard like F-PERF-03), then **N-4, N-7, N-8, N-9** together as one memory-budget change, then **N-10**. N-6 needs an owner
decision on pixels, like O-4.

## 2. Status of the earlier findings

### 2.1 Fixed in rounds 1 and 2: still in place

| Id | What | Status now | How checked |
|---|---|---|---|
| P-1 | Paper fill in one pass (`Canvas.fillBackground`) | **kept** | code unchanged; guard F-PERF-03 |
| P-2 | Linear `edges()`, cached `resolve` and `measure` | **kept** | code unchanged; guard F-PERF-02 |
| P-3 | Fast XML tag scanner | **kept** | `package/xml.ts` unchanged since `734cbc7`; guard F-PERF-04 |
| P-4 | Thumbnails wait behind the visible page | **kept** | `load-queue.ts` unchanged since `3281725`; guard F-DESK-164 |
| O-5 / S-2 | V8 code cache for the engine bundle | **kept** | the build still writes `host.cjs.cache` (1,447 KB) |
| S-1 | Small `boot.cjs` entry that loads `host.cjs` | **kept** | `apps/desktop/src/engine/boot.ts` |
| S-3 | One copy of each package in the bundles | **kept** | `dedupePackages` in the build |
| S-4 | Whitespace and syntax minification only | **kept** | |

The guards were not re-run in this review. Only the start-up probe was run (§3).

### 2.2 Open in rounds 1 and 2

At the time of the review none of the open items had been implemented. The **Status** column below was added after round 3 (2026-11-13); the other columns are as found:

| Id | Area | Status | What the code does today |
|---|---|---|---|
| O-1 | Sheet open | **open** → **done** (round 3, F-PERF-20, F-PERF-21): rows and shared strings are read as they are parsed and only the first sheet is parsed at open; a workbook of five sheets of 40,000 rows opens in 185 ms instead of 637 ms | `sheet/xlsx.ts:452-462` still parses every sheet into a full tree when the file opens |
| O-2 | Cost of retina bitmaps over the port | **open** → **closed, not built** (measured, ADR 0026): a run-length code costs about 75 % of the 12 to 15 ms the wire takes for a text page, against a threshold of 50 % | Unchanged. With pixel-exact display (`a51958f`), bitmaps are always requested at exactly `zoom × dpr`, so a retina page is always the full 13 to 19 MiB. The slide show sends one such bitmap per animation frame (see N-3) |
| O-3 | One thread draws everything | **open** → **closed, not built** (measured, ADR 0026): a worker pool draws a three-page burst in 24 to 32 ms instead of 59 ms in the engine alone, but not faster in the app (45 against 40 ms at DPR 1, 68 against 61 ms at DPR 2) | Unchanged. Search indexing (N-10) now runs on the same thread too |
| O-4 | Glyph coverage scan | **open** → still open (decision D-4 a: not now) | Unchanged |
| O-6 | Cancelling work already sent | **open** → **done** (round 3, F-PERF-18, ADR 0027) | `protocol/src/server.ts` still starts a request as soon as its frame arrives. A render runs synchronously, so a `cancel` queued behind it cannot stop the next request either |
| O-7 | Engine crash loop | **open** → **done** (round 3, F-DESK-193, F-DESK-194) | `engine-process.ts:31-37` still respawns with no back-off or limit, and `describeWaiters` in `main.ts` is never settled when the engine dies. This matters more for long sessions: one bad file can make the window reload over and over |
| O-8 | Truncation warning never shown | **open** → **done** (round 3, F-VIEWER-16): for Word documents | `document-service.ts:99` still copies `handle.warnings` before the first Word layout |

## 3. Starting the app after the OS has booted

### 3.1 Measurement: no regression since round 2

`pnpm bench:startup` on HEAD gave 526 ms (5 runs), then 458 ms (7 runs, no rebuild), to the home screen. Round 1 recorded
361 ms. To find out whether the code got slower, the round-2 commit `424d50d` was built in a separate worktree and both builds
were run alternately (5 cold launches each, two rounds; the machine had booted 27 minutes earlier and its 15-minute load
average was 9.8):

| Median, ms | base `424d50d` r1 | HEAD r1 | base r2 | HEAD r2 |
|---|---|---|---|---|
| first window object | 348 | 389 | 354 | 356 |
| renderer DOMContentLoaded | 369 | 409 | 369 | 376 |
| home screen visible | 480 | 534 | 474 | 457 |
| Word 4 pages: click to first pixels | 66 | 69 | 67 | 67 |
| Slides: click to first pixels | 16 | 19 | 16 | 17 |
| Sheet: click to first pixels | 15 | 15 | 15 | 15 |
| Word 90 pages: click to first pixels | 95 | 94 | 95 | 80 |

**Verdict:** HEAD and the round-2 build are within noise of each other. The difference from the 361 ms in round 1 is the
machine's state today, not the code. The round-2 conclusion still holds: the launch ends with Electron's own process start.

### 3.2 N-14 The engine bundle grew 22 %: **new**, low

`host.cjs` is 1.94 MB now (1.59 MB in round 2), and its cache is 1.45 MB (1.32 MB). The growth comes from the PDF, vector and
Figma engines and from search, and every byte is read and compiled before `ready`. Without the cache, the compile takes
28 to 30 ms in plain Node. The cache hides this today, but a refused cache (a different Electron version, or the platform
without a shipped cache, S-2) pays for it.

*Suggested:* a size budget in `scripts/build.mjs` (warn above, say, 2.2 MB) so growth is noticed when it happens. Splitting
the engines into lazily loaded chunks is possible with `vm.Script` per kind, but is not worth it at this size.

### 3.3 Not measured: start with a cold disk cache

Every cold launch above ran with the OS file cache warm (the app had just been built). The first launch after an OS boot
also reads Electron's framework, the 1.9 MB bundle, its 1.4 MB cache and the 9.3 MB font pack from disk. Round 2 rejected
loading the font pack lazily for ~8 ms with a warm cache. With a cold disk cache the cost may be larger.

*Suggested probe:* `sudo purge` before each launch in `startup.mjs` (a `--cold` flag), then decide on lazy font-pack loading
from that number.

## 4. Going from idle to active, and back

### 4.1 N-7 Nothing reacts to hiding, idle time or memory pressure: **new**, medium

`RenderService.trim(fraction)` and `LruCache.trimTo` exist, but nothing calls them (searched every package and `apps/desktop`).
No code listens to window `hide`/`minimize`, `powerMonitor` idle/suspend, `visibilitychange` or memory pressure. While the
app sits in the background, it keeps:

- the engine bitmap cache: up to 256 MiB (`render-service.ts:28`);
- the UI bitmap cache: up to 192 MiB (`react/src/runtime.tsx:12`);
- the canvases of the mounted pages: visible pages plus two on each side (`PAGE_BUFFER = 2`), 13 to 19 MiB each on retina;
- every decoded image (N-4).

That is up to ~550 MB of pixels for an app that is doing nothing. Round 2 (§8.5) measured idle on the *home screen* only,
which is why this did not show up.

*Suggested:* on window `hide`/`minimize`, and after some minutes of `powerMonitor.getSystemIdleTime()`, have main send
`trim` to the engine, which drops its bitmap cache (the UI holds the pages on screen) and the decoded images (N-4). In the
UI, trim the bitmap cache down to the mounted pages. Keep the visible canvases, so that coming back is instant: becoming
active again then costs nothing, and only scrolling away re-renders. This needs a new protocol method (`trim`) and a
platform hook. **Measure** with a probe that opens a 90-page document, scrolls through it, hides the window and reads
`app.getAppMetrics()` before and after.

### 4.2 N-10 Search indexing competes with reading: **new**, medium

Once search has been used (`searchWarm`), every document that opens is indexed in the engine. The indexer runs 12 ms slices
on the same thread as rendering, with a time limit of 120 s and up to 24 M characters per document
(`formats/limits.ts:48`). Two side effects:

1. **The PDF page cache is churned.** `pdf/handle.ts` keeps `PAGE_CACHE = 10` interpreted pages, and the interpreted page
   holds its decoded images (`interp.ts:638-645`). The indexer calls `textRuns(p)` for every page, which goes through
   `interpreted(p)`. After indexing a 300-page PDF, the page the reader is on has been evicted, so the next render, zoom or
   tile interprets it again **and decodes all its images again**.
2. **Reading waits on indexing.** A page request that arrives during a slice waits up to 12 ms, plus the time of the unit
   in progress (one Word page, one PDF page or 500 sheet rows), which can be longer.

*Suggested:* (a) let PDF text extraction skip the display-list cache, so the indexer interprets pages without displacing
the reader's pages (a separate one-entry cache, or `pageText` without the display list); (b) have the indexer pause while
foreground requests are in flight. The host can count them in `serveViewer` and expose a "busy" flag through the
`yieldToHost` hook that `createViewer` already accepts. **Measure:** open a 300-page PDF, start a search, then time a zoom on
page 1 before and after indexing finishes.

### 4.3 N-13 Every snapshot re-renders everything that subscribes: **new**, low

`ViewerService.buildSnapshot` makes new `documents[]` objects on every publish, and the client stores the snapshot as it
arrives. `useActiveDocument` then returns a new object every time, and everything keyed on it (`useDocumentUi`'s `patch`,
memoised children with a `doc` prop) re-renders. Publishes come from indexing (three per document), slide-show steps,
dialogs and recents. This is cheap today, but it grows with the number of tabs.

*Suggested:* structural sharing in `createSnapshotStore`: keep the previous `ViewerDocument` when its fields are shallowly
equal.

### 4.4 Also noted (low)

- `ThumbnailList` calls `setScrollTop` on every `scroll` event (not once per frame like `PagedViewer`), which re-renders the
  list. Use one `requestAnimationFrame`, as `paged-viewer.tsx:102-105` does.
- The slide show calls `setIdle(false)` on every `pointermove` (`slideshow-screen.tsx:85`), so it re-renders while the mouse
  moves. Return early when it is already not idle.

## 5. Keeping the app open for a long time

### 5.1 N-8 The UI keeps the pixels of closed documents: **new**, medium

When a document closes, the engine drops its bitmaps (`ViewerService.dropDocument` → `RenderService.invalidate`). The UI
caches are keyed `docId:revision:…` (`use-resource.ts:86,101,108,115`), but nothing removes them: `bitmaps`, `content`,
`sizes` and `outlines` are only ever LRU-evicted. Bitmaps of an old revision (after a Word view change) also stay until they
are evicted. After a session of opening and closing documents, up to 192 MiB of pixels nobody can see stay in the renderer.

*Suggested:* in the runtime, subscribe to the snapshot store. When a document id disappears, call `deletePrefix(id + ":")` on
all four caches. When a document's revision changes, drop the keys of its older revisions.

### 5.2 N-9 The same pixels are cached twice: **new**, medium

Every bitmap the UI asked for is in the engine cache (256 MiB) and in the UI cache (192 MiB), because the port copies it.
The engine cache only helps when the UI cache misses, which, with identical keys (document, page, exact scale, view), means
"the UI already evicted it". Its other user, `RenderService.prefetch`, is never called from the desktop app.

*Suggested:* lower the engine budget (`renderBudgetBytes`) to ~64 MiB on desktop, enough for thumbnails and a few
neighbours, or cache only thumbnails there. This saves up to ~190 MiB with no change to what the user sees. Do it together
with N-7.

### 5.3 N-4 Decoded images have no memory budget: **new**, high

- `ImageCache` (`scene/render-scene.ts:27-38`) keeps every decoded image in a `WeakMap` keyed by the source byte array, at
  full size: 4 bytes per pixel, with images up to `MAX_IMAGE_PIXELS = 40 M` (160 MiB each). The entry lives as long as the
  scene that refers to the bytes, which for Word is the whole time the document is open.
- `reduceBox` (`raster/reduce.ts:8`) keeps, *for each decoded image*, one reduced copy per `(fx, fy)` factor pair it has
  seen. Every zoom step, thumbnail scale and DPR adds one.
- Thumbnails decode every picture in the document as the thumbnail column scrolls.

A Word report with 40 phone photos (12 MP) that the user scrolls through holds 40 × 46 MiB ≈ 1.8 GiB of decoded pixels in
the engine process until the document closes.

*Suggested:* one byte-budgeted LRU (`LruCache` already exists in core, so build an engine-side equivalent) for decoded images
**and** their reduced copies, keyed by a stable picture id (part name; see N-2), with a desktop budget of ~256 MiB. Drop it
on `trim` (N-7). Better still, keep only the reduced copy that was last used and drop the full-size decode when the picture
is never drawn at full size.

### 5.4 N-2 Slides decode the same picture once per slide: **new**, high (fix is small)

`OpcPackage.bytes(name)` (`package/opc.ts:84-99`) inflates the part with `unzipSync(..., { filter })` **every time it is
called** and returns a new `Uint8Array`. Measured: two reads of the same part are not the same array (`a === b` is false),
and each read of a 2 MB part costs 4.2 ms.

The slide renderer calls it while it builds each slide's scene (`slides/render.ts:446,517,534`), including for the master
and layout decorations that every slide repeats. Because `ImageCache` is keyed by array identity, **a picture on the master
is decoded once per slide**, and each decoded copy is held for as long as that slide's scene is cached (up to 64,
`slides/handle.ts:36`).

A 12 MP JPEG background on the master costs ~0.95 s to decode (N-6) the first time *each* slide is drawn (the page,
its thumbnail, a show frame and indexing all draw the slide), and up to 64 × 46 MiB ≈ 2.9 GiB is held.

Word reads each picture once while parsing (`word/docx.ts:425,1207`), so it shares the bytes between pages. It still
decodes the same image twice when two drawings refer to the same part.

*Suggested:* memoise `OpcPackage.bytes` per part name for media parts (or keep a deck-level `Map<partName, Uint8Array>`), so
the same picture is always the same array. That gives one inflate and one decode per picture per document. The pixels are
identical by construction, so `bench:digest` must not change.

### 5.5 N-12 The UI cell map of an open sheet grows without limit: **new**, low to medium

`SheetController.cells` (`react/src/sheet-controller.ts:19`) adds every cell of every tile that was scrolled into view and
never removes any while that sheet is shown. Core's band cache is bounded (`MAX_BANDS`); the UI copy is not. Scrolling
through a 200,000-row sheet ends with the whole sheet as `CellView` objects in the renderer. The controller is disposed
when the sheet or document changes, so this only grows within one view.

*Suggested:* evict tiles far from the viewport (keep, for example, 64 tiles in LRU order, then remove their cells and their
`loaded` keys).

### 5.6 Related open item

O-7 (crash loop, never-settled waiters) matters more in long sessions. See §2.2.

## 6. Image processing

### 6.1 N-1 `Canvas.drawImage` allocates objects for every pixel: **new**, high

`raster/canvas.ts:277-315`: for every destination pixel, `sampleBilinear` makes a new `Rgba` object, builds three closures
(`cl`, `at`, `mixc`) and calls `mixc` four times, each time reading eight bytes through `at`. The caller then spreads the
result into another object (`{ ...px, a: … }`) and calls `blend`. This is the same pattern as P-1 (the paper fill) before
round 1, applied to pictures.

Measured in plain Node through vite-node on the TypeScript sources (median of 5):

| Picture → destination | Today | Allocation-free prototype |
|---|---|---|
| 3000×2000 → 1700×1133 (page width at scale 1.5) | 216 ms | — |
| 3000×2000 → 2550×1700 (page width on retina) | **504 ms** | **61 ms** (8×) |
| `reduceBox` 3000×2000 by 12 (thumbnail; first time) | 27 ms | — |

A text page renders in 19 ms (round 1), so **one full-width photo makes a page 10 to 25 times slower to draw**. This applies
to Word, Slides and the slide show, and to the thumbnails of those pages.

*Suggested:* a fast path for the common case: an axis-aligned picture with no flip and an opaque or plain-alpha source.
Walk the rows with precomputed source rows and columns and inline the bilinear mix and the source-over blend, with no
objects. To keep pixels **byte-identical** (the rule round 1 followed), the inlined blend must do exactly what `blend`
does (same rounding), checked by a differential test against the current code at awkward sizes, crops, flips and alphas
(like F-PERF-03), and by `bench:digest` on the fixtures. The prototype's 61 ms used simpler rounding, so the real number will
be a little higher.

### 6.2 N-5 PDF images are reduced again on every render: **new**, medium to high

`pdf/raster.ts:66-68` creates the `shrunk` cache inside `newTarget`, which runs once per render. So every page render,
every thumbnail and **every tile** box-filters each large image again from full size. Scanned PDFs (one 2500×3300 image per
page) pay this on every view. `shrink` also clamps both coordinates with `Math.min` for every source pixel. Like N-1, the
image paint goes through `fillPolylines` with a `PaintFn` closure that returns a new object for every pixel
(`raster.ts:437-442`).

*Suggested:* move the cache of reduced copies to the PDF handle, keyed by `PdfImage` and bounded together with N-4, and give
upright images the same allocation-free path as N-1. The pixels do not change.

### 6.3 N-3 Slide-show transitions draw both slides on every frame: **new**, high (fix is small)

`slides/handle.ts:123-125`: during a transition, `frame(timeMs)` calls `raster(prevSlide, …)` (fully built) and
`raster(st.slide, scale, 0, 0)` (step 0 at time 0) **on every animation frame**. Both bitmaps are the same for the whole
transition; only `compositeTransition` depends on time. At full-screen retina size (~2880×1800, 20 MiB), each frame costs
two full slide renders, the composite, a 20 MiB copy over the port (O-2) and `putImageData`. With a photo on either slide,
each render adds the N-1 cost, so a 1 s transition shows one or two frames.

*Suggested:* cache `from` and `to` for the current `(prevSlide, slide, scale)` in the show controller, and drop them when
the step changes. Each frame then costs only the composite. The pixels do not change. A frame-time probe (frames drawn
during a 1 s fade at retina size) would show the gain and guard it.

### 6.4 N-6 JPEG decoding is slow and always full size: **new**, high, needs a decision

Measured (`image/jpeg.ts`, `image/png.ts`, a 4000×3000 picture, median of 3): **JPEG 951 ms**, PNG 276 ms, 46 MiB decoded
each. Pictures in documents are mostly drawn far smaller than they are: a 12 MP photo at page width on a retina display is
about 2550 px wide, and a thumbnail is about 240 px.

*Options:* (a) make the IDCT and colour conversion faster (typed-array blocks, integer IDCT; the decoder was not profiled
here, so profile it first with `node --cpu-prof`); (b) **decode at a reduced size in the DCT domain** (1/2, 1/4 or 1/8 of
the size, as libjpeg does) when the largest size it will be drawn at allows it. That is 4 to 64 times fewer pixels to
decode and store, and it fixes most of N-4 at the same time. (b) changes the pixels (a different filter than "decode, then
box-reduce"), so, like O-4, it needs an owner decision on pixel tolerance. (a) does not.

### 6.5 N-11 The UI draws bitmaps on the main thread and keeps two copies: **new**, medium, not measured here

`bitmap-canvas.tsx:7-17` wraps the bytes in `ImageData` and calls `putImageData` synchronously on the main thread, for every
page, tile, thumbnail and show frame. The canvas then has its own backing store, while the `Uint8Array` stays in the UI
bitmap cache, so every visible page is held twice in the renderer.

*Suggested:* `createImageBitmap(imageData)` (done off the main thread in Chromium) and draw it with a `bitmaprenderer`
context (`transferFromImageBitmap`), or cache the `ImageBitmap` instead of the bytes and `close()` it on eviction. Pages are
opaque, so premultiplied alpha does not change their pixels. Check thumbnails of pages with transparent images separately.
The pixel-exact rule (`a51958f`) is not affected, because the size stays exactly the bitmap's. **Measure first** with
`pnpm bench:calls:retina`, which already reports what the main thread spends on pixels.

## 7. What was not covered

- Idle with documents open was not measured. N-7 and N-9 are from reading the code; the probe suggested in §4.1 would put
  numbers on them.
- A cold-disk start (§3.3) and GPU or canvas behaviour after a long hide (Chromium may evict the backing stores of hidden
  canvases) were not measured.
- Vector and Figma rendering were only reviewed for the paths they share with Word and Slides (`renderScene`, `ImageCache`,
  `reduceBox`). N-1 and N-4 apply to them through those paths.
- No code was changed. The guards of rounds 1 and 2 were not re-run, apart from the start-up probe.

## 8. How the numbers were taken

```bash
pnpm bench:startup 5                      # HEAD, after a rebuild
node apps/desktop/e2e/startup.mjs 7       # HEAD again, no rebuild
# A/B: the round-2 commit built in a separate git worktree, both probes run alternately, 5 launches each, two rounds
git worktree add --detach <dir> 424d50d && (cd <dir> && pnpm install --prefer-offline --frozen-lockfile && pnpm --filter @viewdocs/desktop build)
node <dir>/apps/desktop/e2e/startup.mjs 5 ; node apps/desktop/e2e/startup.mjs 5   # ×2
```

The image numbers came from throw-away scripts run with `npx vite-node` against the TypeScript sources: `Canvas.drawImage` and
`reduceBox` on a synthetic opaque 3000×2000 picture; an allocation-free bilinear prototype for comparison; `OpcPackage.bytes`
identity and time on a 41-part ZIP with a 2 MB part; `decodeJpeg` and `decodePng` on a 4000×3000 picture made with `sips`.
They are plain Node: treat them as a hypothesis for Electron, as round 1 advised, and confirm each fix with `bench:engine`
or `bench:calls` and a new fixture that has a large photo (Word and Slides, including a picture on the slide master).

Rules for the fixes, as in round 1: measure before and after with the same probe, keep the median of at least three runs,
prove that the pixels did not change with `pnpm bench:digest` wherever the finding says "pixels do not change", and add a
plan id and a guard test for each change.
