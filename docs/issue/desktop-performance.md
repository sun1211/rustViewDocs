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
| Minify the engine bundle (2.2 MB) | compile 25 to 23.4 ms (whitespace and syntax); 20.7 ms with identifier mangling | **rejected** for speed alone; **revised in §8**: whitespace and syntax minification is now on for size (names stay, so error names are unchanged) |
| Per-glyph (clustered) coverage buffers in `fillPolylines` | would cut the scan of a text run's bounding box by about 3x | **rejected**: the float residue of earlier glyphs on a row is part of today's coverage, so a few pixels would differ by one level; needs an owner decision on pixel tolerance (§5, O-4) |

## 5. Open (with the data to decide)

| Id | Area | Status | Data | Suggested next step |
|---|---|---|---|---|
| O-1 | Sheet open | **done** (round 3, F-PERF-20, F-PERF-21) | 200,000 rows: ~970 ms; profile: tree build 200 ms, garbage collection 250 ms (16 %), cell loop 144 ms, workbook assembly 54 ms. **All sheets of a workbook are parsed at open**, though one is shown | (a) hand the `row` elements to the cell loop as they close and drop them, so no sheet-sized tree exists; (b) parse sheets on first use. (b) changes when a damaged sheet's error or warning appears (at open today, at first use after), so it needs a decision **Round 3:** rows and shared strings are read as the part is parsed (no sheet-sized tree), and only the first sheet is parsed at open, the others when first used (a sheet that cannot be read becomes a one-cell placeholder with a `sheet-skipped` warning when shown). Five sheets of 40,000 rows: open 637 → 185 ms. Parsing nothing at open was tried first and moved a 580 ms parse in front of the first request after open (closing the file waited 400 to 500 ms), so the first sheet is parsed at open. |
| O-2 | Cost of retina pages | **closed, not built (measured)** | A 19.2 MiB page: ~25 ms to draw, ~20 ms to cross the port (structured clone; `MessagePortMain` cannot transfer an `ArrayBuffer`) | tiles from a smaller page size than 4096 px; or draw in the renderer from the engine's scene (large change, different pixels); or a fast lossless codec if its cost stays below the copy **Round 3:** a lossless run-length code costs about 75 % of the 12 to 15 ms the wire takes for a 13 MiB page (encode 4.8 ms on the engine thread, decode 2.9 ms on the renderer thread; 63 % of the raw size and 21 ms to decode on a scanned page), against a threshold of 50 %. Stamped wire time in the app: 12 to 15 ms (13.1 MiB), 17 to 27 ms (19.5 MiB). [ADR 0026](../adr/0026-no-bitmap-codec-no-rasteriser-pool.md); plan §8.4. |
| O-3 | One core draws | **closed, not built (measured)** | the engine's single thread draws every page; at scale 2 a burst of three pages takes ~100 ms | `worker_threads` pool inside the utility process, font bytes in a `SharedArrayBuffer`, page scenes transferred; the host is the app's business (convention §5.5) **Round 3:** a pool of three warmed workers draws a burst of three retina pages in 24 to 32 ms instead of 59 ms in the engine alone, but in the app the slowest of the three calls was 45 against 40 ms at DPR 1 and 68 against 61 ms at DPR 2: the bitmaps still cross to the renderer one after another, which serial drawing had been hiding. [ADR 0026](../adr/0026-no-bitmap-codec-no-rasteriser-pool.md); plan §8.7. |
| O-4 | Glyph coverage scan | open (decision D-4 a: not now) | `fillPolylines` is now the largest slice of a render (15 % of the remaining profile) | clustered buffers (see §4.2) if pixel-level changes of one level are acceptable; otherwise leave **Round 3:** text is no longer the dominant cost after round 3 phase 1; revisit only if the profile says so (plan §8.6). |
| O-5 | V8 code cache | **done** (§8) | Inside the utility process: compile of the engine bundle 23 to 4 ms (the minified 1.6 MB bundle); made at build time by the same Electron binary and shipped read-only | — |
| O-6 | Cancelling work already sent | **done** (round 3, F-PERF-18) | a `cancel` frame waits behind the request frames in the same port and a render cannot be interrupted, so after a fast zoom up to `MAX_CONCURRENT_LOADS` (3) stale pages still render | let the host read frames between renders and drop aborted requests before they start **Round 3:** the protocol server queues requests and starts one per turn of the event loop; a `cancel` is applied the moment it arrives, so a request that has not started is dropped (and still answered once) before it renders. [ADR 0027](../adr/0027-memory-release-and-protocol-v3.md). |
| O-7 | Engine crash loop | **done** (round 3, F-DESK-193, F-DESK-194) | `engine-process.ts` respawns at once on every exit and the window reloads each time; a crash at boot would spin. A `describe` waiting in `describeWaiters` is never settled if the engine dies | back-off and a limit, a visible "viewer stopped" state, settle waiters on exit **Round 3:** the engine is restarted with a back-off (0, 0.5 and 2 s) and given up after three exits in a minute; the window says "The viewer restarted." after a restart and shows a stopped screen with a Restart button after giving up; `describe` waiters are settled when the engine dies. |
| O-8 | Truncation warning never shown | **done** (round 3, F-VIEWER-16) | `DocumentService.open` copies `handle.warnings` when the document is registered, but Word layout is lazy and adds `pages-truncated` only after it. Verified with `maxPages: 5`: warnings at registration `["fonts-substituted"]`, after layout `["pages-truncated", "fonts-substituted"]` | read warnings after the first layout, or make the handle compute them eagerly; changes what the dialog shows, so it is not folded into this performance change **Round 3:** Word snapshots read the handle's warnings live; a warning that layout adds after the open dialog (`pages-truncated`) is a late warning and reaches the reader as one notice. Other kinds keep the open-time list (a deck learns its substituted fonts only while it is drawn, and a notice for that would pop up over the slide show). |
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

## 8. Start-up, idle and package size (2026-11-07)

Second round, on the same machine: the time from launch to the home screen, what the app does while idle, the size of what
ships, and packaging (`desktop-follow-ups.md` §1).

### 8.1 Result

| What | Before | After | |
|---|---|---|---|
| Launch to home screen in the DOM (median of 11 cold launches, A/B run back to back) | 350 ms | 325 ms | −7 %; the engine is no longer on the critical path |
| Engine bundle `host.cjs` | 2.84 MB | 1.59 MB | −44 % (+1.35 MB code cache, macOS arm64 build only) |
| Compile of the engine bundle inside the utility process (`new Script`) | 23 ms | 4 ms | code cache (O-5); engine ready 316 to 296 ms |
| First pixels after "Open": Word 4 pages / slides / sheet / Word 90 pages (`startup.mjs`, 7 runs) | 74 / 16 / 16 / 99 ms | 67 / 17 / 15 / 101 ms | unchanged (within noise) |
| `app.asar` | — | 11 to 12 MB | bundles and font pack only, no source maps, no `node_modules` |
| Installers | — | DMG 114 MB (arm64), 117 MB (x64); NSIS 106 MB; AppImage 119 MB; deb 104 MB | Electron itself is ~95 % of each |

"Home screen in the DOM" is read inside the page by a `MutationObserver` (the time Playwright's `waitForSelector` adds, ~50 ms,
is not in it). Measured with a throw-away probe injected into the built bundles; the repeatable probe is still `pnpm bench:startup`.

### 8.2 Where the launch goes (after)

| t (ms since launch) | Event |
|---|---|
| 134 | main process runs `main.cjs` (Electron's own start before that) |
| 180 | `app.whenReady`: engine forked, window created |
| 270 | engine runs `boot.cjs`; 274: `host.cjs` compiled from the cache; 296: services and fonts ready |
| 296 | renderer: bundle starts; 311: port delivered; 315: loading state in the DOM |
| 317 | first snapshot from the engine; home screen in the DOM |

Medians of 11 cold launches of the final build with timing probes in the bundles (the cache regenerated for the probed bundle,
see S-2). The engine is now ready ~20 ms before the renderer asks, so the launch ends with the renderer's chain. What is left on
both chains is Electron's process start (~90 to 120 ms from fork or `new BrowserWindow` to the first line of script), and neither
can be moved before `app.whenReady`.

### 8.3 Findings that were fixed

*S-1 The 2.8 MB engine bundle was the entry file.* The utility process reads and compiles its entry before the first line runs, so
the engine started ~45 ms after an entry of a few bytes would. **Fix:** `src/engine/boot.ts` is the entry; it loads `host.cjs`
through `vm.Script` with the CommonJS wrapper (same `exports`, `require`, `__dirname`).

*S-2 V8 code cache (O-5).* `scripts/make-code-cache.mjs` runs at the end of the build with this repo's Electron binary in Node mode,
boots the bundle against a stand-in parent port (so the functions of every start are compiled), and writes `host.cjs.cache`. The
utility process accepts it (`cachedDataRejected` false); compile drops from 23 to 4 ms. V8 ties the cache to the source
(length included): any edit of `host.cjs` after the build, a timing probe for instance, makes V8 refuse it, so measure with a cache
regenerated for the edited file. The cache is never written at run time
(the code-injection concern of O-5); a refused or missing cache only means a normal compile. `package.mjs` ships it only in the
target that matches the build machine.

*S-3 zod was bundled twice.* `packages/core/node_modules/{zod,zustand}` were links into `node_modules/.pnpm/` left by an older install
layout, while the other packages resolved the hoisted copy: two copies of zod 4.6.7, ~0.8 MB each. `pnpm install` does not remove
the links. **Fix:** a build plugin (`dedupePackages` in `build.mjs`) bundles one folder per `name@version`, whatever the layout;
the renderer gets `resolve.dedupe` for React and zustand.

*S-4 Minification.* Whitespace and syntax only: 2.07 to 1.59 MB after S-3. Identifier mangling would save 0.1 MB more but needs
`keepNames` (error names are read in logs, `new.target.name`), and `keepNames` wraps every inner closure in a `__name()` call that
runs on each call of the enclosing function: first pixels of a slide went from 16 to 22 ms and of Word 90 pages from 99 to 116 and 128 ms (two runs).
Rejected.

### 8.4 Tried and rejected

| Idea | Measured | Verdict |
|---|---|---|
| Mount React before the port arrives (a transport that queues frames) | home 456 to 475 ms by Playwright, no change in the DOM time | **rejected**: main already delivers the port at DOMContentLoaded without waiting for the engine, so the UI was mounting as early as it can |
| Create the window after the engine has started | engine 10 to 20 ms earlier, window 400 ms later | **rejected**: the two compete only a little for the CPU |
| Full minification with `keepNames` | see S-4 | **rejected** |

### 8.5 Idle

Five seconds idle on the home screen, `app.getAppMetrics()`: CPU ~0 in every process (no timers, no polling; `requestAnimationFrame`
runs only while scrolling or during a slide transition). Working set: main 170 MB (with the test debugger attached), GPU 88 MB, renderer
113 MB (JS heap ~10 MB), engine 122 MB, network service 48 MB. In the engine, 9.4 MB are the font pack bytes and ~13 MB the JS heap;
the rest is the runtime. Nothing to fix; loading the font pack lazily would save the 9.4 MB but changes core's boot contract
(`createViewer` resolves when the pack is registered) for ~8 ms of start.

### 8.6 Packaging

`pnpm dist` / `dist:mac` / `dist:win` / `dist:linux` / `dist:all`, and `pnpm build:full` (check, test, every platform), see
`desktop/convention.md` "Packaging". All six installers were built on one Apple-silicon Mac. Two electron-builder default
toolsets ship x86_64-only tools for macOS (`makensis`, the AppImage tools), which fail with "bad CPU type" without Rosetta;
`package.mjs` selects the newer toolsets (`nsis` 1.2.1, `appimage` 1.0.3) on that host. A full `dist:all` takes ~12 minutes there,
most of it in `compression: "maximum"`.
