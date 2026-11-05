# Desktop performance: opening, loading and showing documents

Review and tuning of `apps/desktop` and of the packages it runs (engine, protocol, hooks, UI) for the time from "open this file" to
"the page is on screen". Date: 2026-11-05. Everything below was measured on one machine (Apple M1, 8 cores, 16 GB, macOS 27.2,
Electron 45.2.2, Node 24.16.0, built app, real engine in the utility process, display scale 1 unless a row says otherwise).

Status values as in `desktop-follow-ups.md`: **done**, **rejected** (tried, measured, not kept), **open**.

## 1. Result

| What the reader sees | Before | After | |
|---|---|---|---|
| Word, 4 pages: click on "Open" to first page (cold engine) | 118 ms | 59 ms | −50 % |
| Word, 90 pages: click to first page | 360 ms | 88 ms | −76 % |
| Word, 177 pages (`perf.mjs`): request to first page | 820 ms | 238 ms | −71 % |
| Slides, 3 slides: click to first slide | 28 ms | 16 ms | −43 % |
| Sheet, 200,000 rows (`perf.mjs`): request to grid | 1303 ms | 798 ms | −39 % |
| Retina display (scale 2), Word: open request to first page drawn | 177 ms | 75 ms | −58 % |
| Retina display: round trip of one 19 MiB page | 106 to 169 ms | 45 to 72 ms | −55 % |
| Thumbnails vs the page being read | thumbnails drawn first | page first, thumbnails after | |
| Launch to home screen (time to interactive) | 370 ms | 361 ms | within noise: see §4.1 |
| Scroll through 177 pages: slowest frame, jump to row 199,990 | 18 ms, 37 ms | 18 ms, 36 ms | unchanged |

Engine alone, in plain Node (`bench-engine.mjs`, median of 7 fresh hosts; the bitmap is 16.1 MiB: a Letter page at 2.5 px per point):

| Phase | Before | After | |
|---|---|---|---|
| Word page render (any page) | 65 to 68 ms | 19 ms | −71 % |
| Word second page render | 59 to 67 ms | 12 to 21 ms | −70 % |
| Slide render | 49 ms | 15 ms | −69 % |
| Open + first layout, 12 pages | 93 ms | 16 ms | −83 % |
| Open + first layout, 177 pages | 585 ms | 87 ms | −85 % |
| Open a 200,000-row sheet | 1160 ms | 970 ms | −16 % |

The pixels, text positions and sheet data did not change at all: every fixture digests to the same SHA-256 before and after (§6).
No file format, API, protocol message or dependency changed.

## 2. How it was measured

Nothing was changed before it had been measured. The probes are part of the repo (`desktop/convention.md`, "Performance probes"):

| Probe | Answers |
|---|---|
| `e2e/startup.mjs` | cold launches: window, first paint, home screen; click to first pixels of Word, Slides, Sheet (the clock runs inside the page, so Playwright's polling is not in the number) |
| `e2e/calls.mjs` | every viewer call with its wait and its bytes, and what the main thread spends on pixels (`DPR=2` for a retina display) |
| `e2e/bench-engine.mjs` | engine phases in Node: fonts, open, layout, render, thumbnail, text layer |
| `e2e/perf.mjs` (existing) | the 177-page document and the 200,000-row sheet in the built app |
| `e2e/profile-open.mjs`, `profile-sheet.mjs` | targets for `node --cpu-prof` |
| `e2e/digest-engine.mjs` | SHA-256 of page sizes, text runs, links, pixels at two scales and sheet windows for 17 fixtures: the oracle that an optimisation changed nothing |

"Before" is the repository at `HEAD` (packages reverted with `git stash`, rebuilt); "after" is the same probe on the new build.
Medians of 5 to 7 runs, each run a fresh process. One outlier (a 374 ms first page right after a rebuild) did not repeat in three
reruns, and is not used: repeat a number before believing it.

## 3. Findings that were fixed

### P-1 Painting the paper cost more than drawing the page: **done**

*Evidence.* A CPU profile of one 177-page document (layout + 12 renders) put `Canvas.fillRectFast` first, at 22 % of all time: 39 ms
of the 72 ms each page took. The constructor fills the whole bitmap with the paper colour by compositing every pixel on its own
(4.3 million closure calls and float blends for a Letter page at scale 3).
*Change.* `raster/canvas.ts` `fillBackground`: pixel 0 goes through the same `blend`, and the result is replicated with a 32-bit
`fill`. The canvas starts transparent and every pixel is covered completely, so all pixels end up with the same four bytes: the
result is identical by construction, for any colour and alpha.
*Result.* A page renders in 19 ms instead of 67 ms; slides likewise (49 to 15 ms). *Guard:* F-PERF-03 (byte equality with the generic
path for opaque, translucent and transparent colours at awkward sizes).

### P-2 Text measurement was quadratic and did string work per call: **done**

*Evidence.* The same profile: `FontDb.edges` 8.7 %, `FontDb.measure` 8.7 %, `TrueType.glyphId` 2 %, `FontDb.resolve` 1.3 %; layout of 177 pages
took 585 ms. `edges()` measured every prefix of every line again (n² glyph lookups), and each `measure()` built a key string
(`family.toLowerCase() + "|" + style`), walked the text with the string iterator and read advances through bounds-checked byte reads.
*Change.* `fonts/font-db.ts`: `edges()` is one pass with a running width (advances and kerning are integer font units, so each
running sum is exactly the width of the prefix, and the arithmetic after it is unchanged); `resolve()` answers from a table keyed by the
caller's string and style; `measure()` walks the text by index. `fonts/truetype.ts`: a flat table for Latin-1 glyph ids, a
per-glyph advance memo, and `hasKerning` so fonts without classic kerning skip the lookup.
*Result.* Open + layout of 177 pages 585 to 87 ms; 12 pages 93 to 16 ms. *Guard:* F-PERF-02 (`edges` equals the width of every
prefix measured on its own, bit for bit, for real fonts, synthesised bold and italic, substituted Office families, surrogate
pairs, lone surrogates and no fonts at all).

### P-3 The XML parser made a tree the slow way: **done**

*Evidence.* Opening the 200,000-row sheet: `parseXml` 17 % of the profile (plus allocation churn in the garbage collector, 14 %).
Per element it sliced the tag text, searched for whitespace, ran a regular expression per attribute, indexed the source one
character string at a time, and sliced end tags to compare names.
*Change.* `package/xml.ts`: `scanStartTag` reads plain `name attr="value"` tags by character code; end tags that equal the open
element's name are recognised in place; local names are cached per part. Anything unusual (control characters, non-ASCII names,
unquoted values, `/ >`, stray characters) returns to the original code path, which is kept as it was, so damaged input is judged
exactly as before. Every format goes through this parser.
*Result.* 200,000-row sheet 1160 to 970 ms in Node (1303 to 798 ms in the app); every
Word, Slides and Sheet part parses faster. *Guard:* F-PERF-04, a differential test against a verbatim copy of the old parser on
8,000 well-formed and 8,000 damaged random documents (same tree, or same error kind and message). A one-off sweep of **600,000**
documents (12 seeds, both modes) found no difference.

### P-4 Thumbnails starved the page being read: **done**

*Evidence.* `calls.mjs` on a 4-page document: three thumbnails (priority 2) were sent to the engine **before** the first page,
because the thumbnail column mounts one React pass earlier than the page frames, and the queue (3 slots, priority order) had
nothing more urgent to prefer at that moment. The engine renders on one thread, so the page waited for them: 20 to 40 ms at scale 1, and
with 19 MiB pages the thumbnails were drawn ~100 ms before the first page.
*Change.* `react/load-queue.ts`: background work (priority 2 and above) starts only while nothing more urgent runs, after 80 ms
without foreground activity, and one task at a time. A background task that is cancelled while it waits leaves the queue at once
(during a long scroll it can wait long, and scrolled-away thumbnails must not pile up). Pages and neighbours are unchanged.
*Result.* Pages first, then thumbnails one by one (visible in `calls.mjs`); while the reader scrolls, thumbnails wait for a pause,
which also takes load off the engine during scrolling. *Guards:* F-PERF-01 (unit: order, one at a time, immediate cancellation) and
F-DESK-164 (end to end: first page within 1.5 s **and before any thumbnail**; it fails on the original code with "a thumbnail
(112 ms) was drawn before the page (150 ms)").

## 4. What was reviewed and found to be at its floor

### 4.1 Launch to home screen: Electron's own process spawns

Traced across main, engine and renderer on 7 cold launches (milliseconds since `electron.launch`):

| t | Event |
|---|---|
| 214 | main: engine process forked |
| 284 | main: window created (the `BrowserWindow` constructor takes ~70 ms) |
| 317 | preload starts; 335: the engine process starts running `host.cjs` (**~120 ms after the fork**) |
| 339 | DOMContentLoaded; 345: `ready-to-show`, message port delivered |
| 354 to 364 | engine `main()`; core services and fonts ready (10 ms); `ready` sent |
| 369 | home screen in the DOM |

Two chains of about 150 ms (fork to engine ready; window to home screen) run in parallel and end together, so shortening one does not
shorten the launch. The shell code (`main.ts`, `engine-process.ts`, `file-gateway.ts`, preload, renderer entry, menu) has no hot path
of its own: it does no work between the two chains, the renderer paints a skeleton before the first snapshot, the bundle is 328 KB
(React DOM is most of it; no zod in the renderer), and the font pack costs 7 ms. **`apps/desktop/src` is therefore unchanged**;
all gains come from the packages it hosts.

### 4.2 Tried and rejected

| Idea | Measured | Verdict |
|---|---|---|
| Idle warm-up: open and draw a built-in document in the idle engine right after boot | Plain Node, cold process: first open 55 to 33 ms. Inside the utility process the warm-up ran in 26 ms and the first real open improved only from 59 to 55 ms | **rejected** and removed: Electron's V8 is already warm enough on this path; ~120 lines for 4 ms |
| Minify the engine bundle (2.2 MB) | compile 25 to 23.4 ms (whitespace and syntax); 20.7 ms with identifier mangling | **rejected**: error classes are told apart by name across the process boundary, so names must stay; 1.6 ms is not worth a build change |
| Per-glyph (clustered) coverage buffers in `fillPolylines` | would cut the scan of a text run's bounding box by about 3x | **rejected**: the float residue of earlier glyphs on a row is part of today's coverage, so a few pixels would differ by one level; needs an owner decision on pixel tolerance (§5, O-4) |

## 5. Open (with the data to decide)

| Id | Area | Status | Data | Suggested next step |
|---|---|---|---|---|
| O-1 | Sheet open | open | 200,000 rows: ~970 ms; profile: tree build 200 ms, garbage collection 250 ms (16 %), cell loop 144 ms, workbook assembly 54 ms. **All sheets of a workbook are parsed at open**, though one is shown | (a) hand the `row` elements to the cell loop as they close and drop them, so no sheet-sized tree exists; (b) parse sheets on first use. (b) changes when a damaged sheet's error or warning appears (at open today, at first use after), so it needs a decision |
| O-2 | Cost of retina pages | open | A 19.2 MiB page: ~25 ms to draw, ~20 ms to cross the port (structured clone; `MessagePortMain` cannot transfer an `ArrayBuffer`) | tiles from a smaller page size than 4096 px; or draw in the renderer from the engine's scene (large change, different pixels); or a fast lossless codec if its cost stays below the copy |
| O-3 | One core draws | open | the engine's single thread draws every page; at scale 2 a burst of three pages takes ~100 ms | `worker_threads` pool inside the utility process, font bytes in a `SharedArrayBuffer`, page scenes transferred; the host is the app's business (convention §5.5) |
| O-4 | Glyph coverage scan | open | `fillPolylines` is now the largest slice of a render (15 % of the remaining profile) | clustered buffers (see §4.2) if pixel-level changes of one level are acceptable; otherwise leave |
| O-5 | V8 code cache | open | Plain Node: bundle load 30 to 13.5 ms, first open path 95 to 69 ms. Not measured inside Electron after the warm-up result | measure inside the utility process first. If it helps, generate it **at build time** with the same Electron binary and ship it in the app: a cache written at run time is executed without re-reading the source (V8 checks only a length and flags hash), so a writable cache is a code-injection surface |
| O-6 | Cancelling work already sent | open | a `cancel` frame waits behind the request frames in the same port and a render cannot be interrupted, so after a fast zoom up to `MAX_CONCURRENT_LOADS` (3) stale pages still render | let the host read frames between renders and drop aborted requests before they start |
| O-7 | Engine crash loop | open | `engine-process.ts` respawns at once on every exit and the window reloads each time; a crash at boot would spin. A `describe` waiting in `describeWaiters` is never settled if the engine dies | back-off and a limit, a visible "viewer stopped" state, settle waiters on exit |
| O-8 | Truncation warning never shown | open (not a speed issue) | `DocumentService.open` copies `handle.warnings` when the document is registered, but Word layout is lazy and adds `pages-truncated` only after it. Verified with `maxPages: 5`: warnings at registration `["fonts-substituted"]`, after layout `["pages-truncated", "fonts-substituted"]` | read warnings after the first layout, or make the handle compute them eagerly; changes what the dialog shows, so it is not folded into this performance change |

## 6. Verification

- `pnpm check`: typecheck, lint, boundaries (389 modules), comment rule, trace (244 ids), assets: all green.
- `pnpm test`: 42 files, 433 tests green (11 new: F-PERF-01 to 04).
- End to end (`node e2e/run.mjs`): **131/131** on the final build, including the 42 pixel-baseline scenes, so no visible pixel of the UI moved.
  F-DESK-164 is new; F-DESK-160 is tightened from 5 s to 2 s (it takes ~0.36 s).
- `digest-engine.mjs`: the 17 fixtures (39 page bitmaps at two scales each, text runs, links, 8 sheets) hash identically to the original engine.
- Differential parser sweep: 600,000 random documents identical to the original parser (§3, P-3).
- Plan ids: F-PERF-01 to 04 and F-DESK-164 in `plan/desktop-app-plan.md` §2.4 to §2.5.

## 7. Re-measuring

```bash
pnpm bench:startup 7          # launch and first-open numbers of §1 (rebuilds the app first)
pnpm bench:calls              # per-call waits and bytes; pnpm bench:calls:retina for a retina display
pnpm bench:perf               # 177-page document and the 200,000-row sheet
pnpm bench:engine 7           # engine phases in plain Node
pnpm bench                    # all four above with one build
pnpm bench:digest after.json  # compare with a digest taken before the change (cmp before.json after.json)
```

Rules of thumb learned here: run each probe at least three times and keep the median; take the "before" from the same probe
(stash, build, measure, restore); a plain-Node experiment is a hypothesis for Electron, not a result (§4.2, warm-up).
