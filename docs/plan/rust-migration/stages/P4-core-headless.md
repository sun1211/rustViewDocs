# P4 · Core: libraries, platform, kernel, engine process and features (headless)

**Goal:** every `$SRC` core service and the Electron main-process glue run as commands of Rust features, with no UI. The
engine runs in its own supervised process.

**Paths:** `$SRC` paths are under `packages/core/` unless they start with `packages/` or `apps/`. Feature steps
(P4-08…P4-14) follow recipe `R:service`; platform steps follow `R:platform`.

```
P4-01 doc-rules, formats ─┬─► P4-02 views ─┬─► P4-04 viewer-model ─┐
                          ├─► P4-03 search ┘                       ├─► P4-08 engine process ─┐
                          └─► P4-06 platform ─► P4-05 kernel ──────┴─► P4-09 core features ──┴─► P4-10 documents
                                     └─► P4-07 macOS                                               └─► P4-11 render, view ─► P4-12, P4-13 ─► P4-14
```

## Steps

### P4-01 · `doc-rules`, `formats`, `redact`

Port from: `src/features/selection/`, `src/features/search/query.ts` (`findInText`), `src/features/grid-view/labels.ts`,
`src/features/render-plan/lru-cache.ts`, `src/features/outline/tree.ts`, `src/formats/*`, `src/domain/`, `src/errors/`,
`src/log/*` · Target: `libs/{doc-rules,formats,redact}`

**Implement**
1. `doc-rules`: helpers the engine **and** the app share: text selection geometry, `find_in_text`, A1 addresses and
   sheet limits, the byte LRU with pins, the outline tree.
2. `formats`: `detect_kind`, the format table, `limits_for`, the link classifier.
3. `redact` and the error → message-key table.

**Test** · `cargo nextest run -p vd-doc-rules -p vd-formats -p vd-redact`
1. Port the 35 listed cases (`links-limits` 13, `detect-kind` 10, `lru-pins` 4, `errors-log` 2, `misc-features` 2,
   `vector-kind` 2, `design-kind` 1, `pdf-kind` 1).
2. Write: every extension of the table routes right; a renamed file routes by content; offsets count UTF-16 units (an
   emoji before the match).

**Evaluate**
1. Test command → pass.

### P4-02 · `paged-view` + `grid-view`

Port from: `src/features/{paged-view,render-plan,grid-view,draw}/*` · Target: `libs/{paged-view,grid-view}`

**Implement**
1. `paged-view`: layouts, fit, visible range, zoom steps, `planBitmap`, tiles, scroll anchoring, render plan
   (priorities, cancel set, cache keys).
2. `grid-view`: prefix sums, visible window, frozen panes, merges, headers, overflow, `#####`, hit test, selection, copy
   as TSV, quick stats.
3. Chart and shape drawings as paint primitives, not SVG text.

**Test** · `cargo nextest run -p vd-paged-view -p vd-grid-view`
1. Port `grid-view` 10, `paged-view` 9, `render-plan` 5, `misc-features` 1 (**25**).
2. Write proptest: ranges never leave the bounds; `planBitmap` gives whole pixels at 1×, 1.25×, 1.5×, 2×.

**Evaluate**
1. Test command → pass.

### P4-03 · `search` library

Port from: `src/features/search/*` · Target: `libs/search`

**Implement**
1. Tokenizer, query parser, BM25, typo and prefix tolerance, rank fusion, chunking, snippets, `HybridIndex`, list
   ranking.

**Test** · `cargo nextest run -p vd-search`
1. Port `search-text` 35, `search-index` 30, `search-merge` 5 (**70**).
2. Write edges: empty query; unicode query; a document of 0 passages.

**Evaluate**
1. Test command → pass.

### P4-04 · `viewer-model`

Port from: `src/features/{outline,links,slide-show,view-settings,recents,capabilities,tabs,notifications,messages,host-policy,viewer-ui}/*`;
`packages/ui-dom/src/logic/*` · Target: `libs/viewer-model`

**Implement**
1. Outline rows, link rules, slide-show rules, view settings, recents order and filter, capabilities, tab order,
   notification queue, messages, restart and yield policies.
2. Fit, pager, Go to parser, viewport, virtual list, sheet selection.
3. The pure logic of the DOM UI: **keymap**, More-menu items, palette list, screen commands, number and date formats
   (`toLocaleString("en")`).

**Test** · `cargo nextest run -p vd-viewer-model`
1. Port the 43 listed cases (`logic` 17, `search-logic` 10, `host-policy` 6, `misc-features` 5, `tabs-notifications` 5).
2. Write: every key chord of the keymap resolves to one command per scope.

**Evaluate**
1. Test command → pass.

### P4-05 · Kernel + test kernel harness

Port from: no `$SRC` file; `$SX` `crates/kernel` (copy only if README Q1 allows; else for the design); ARCHITECTURE §6–§8
· Target: `crates/kernel`, `crates/test-support/src/kernel.rs`

**Implement**
1. Dispatcher, registry (duplicate ids fail), store with app slices and documents.
2. Io and Cpu pools with keys (latest wins) and generations; inbox; scheduler with `Clock`; event bus; effects;
   contributions; i18n lookup.
3. Test kernel: chosen features + fake platform + fake or real engine, run commands, wait until settled.

**Test** · `cargo nextest run -p vd-kernel -p vd-test-support`
1. Write one test per invariant I1, I2, I3, I6, I9 (§20): a failing command changes nothing; a stale completion is
   dropped; 1,000 queued jobs with one key run once at the end.
2. Write: duplicate command id → registry error.

**Evaluate**
1. Test command → pass.
2. Red check every invariant test (risk L); `cargo mutants` on `vd-kernel`.

### P4-06 · Platform: traits + fakes; files, settings store, fonts, paths, log, child process

Port from: `packages/node/src/*.ts`; `src/testing/platform.contract.ts`; `apps/desktop/src/main/engine-process.ts` ·
Target: `crates/platform`

**Implement**
1. `Platform` bundle: one module per trait of §7.4, each with a recording fake.
2. `StdFileSource` (read-only, size check before the read), `JsonKeyValueStore` (the two-level v1 file of §13, temp file
   + rename), `Paths` (debug and e2e builds use `ViewDocs-dev`).
3. `PackFontProvider` + system font folders, `TracingLogSink`, `EngineHost` (spawn, channel, kill, exit watcher).
4. Every other native returns `Unsupported`.

**Test** · `cargo nextest run -p vd-platform`
1. Port `contracts` cases 1–3, `adapters` 7 (**10**) as contract suites over the fake and the native.
2. Write: an existing v1.0 `settings.json` reads and writes back with its outer and inner unknown keys; a write that
   fails midway leaves the old file; a debug build never resolves the real `ViewDocs` folder; a deleted file →
   `NotFound`; killing the parent leaves no engine child.

**Evaluate**
1. Test command → pass.
2. `pgrep -f engine-host` after the run → nothing.

### P4-07 · Platform: macOS natives

Port from: `apps/desktop/src/main/{main,menu,file-gateway}.ts` · Target: `crates/platform/src/native/macos/`

**Implement**
1. **First** prove files opened from Finder: `winit` 0.30 has no event for them; use a custom application delegate
   (`application:openURLs:`) as its docs show.
2. File watcher (debounced; in-place rewrite and rename-over); `Power` (suspend, lock, idle seconds); `SystemTheme`.
3. Clipboard; picker (`rfd`); `muda` menu; link launcher; single instance that forwards argv.

**Test** · `cargo nextest run -p vd-platform`
1. Write a contract suite per trait (no `$SRC` unit case is owned here).
2. Write a scripted check: `open -a <bundle> file` reaches a running app and a cold start.

**Evaluate**
1. Test command → pass on this Mac.
2. The Finder check output (cold and running) is in the record.

### P4-08 · `ipc`, engine-host mode, `engine` feature

Port from: `packages/protocol/src/*`; `apps/desktop/src/engine/{boot,host,platform}.ts`,
`apps/desktop/src/main/{engine-process,restart-policy}.ts`; `src/services/{font-service,app-service,deadline}.ts` ·
Target: `libs/ipc`, `apps/viewdocs/src/engine_host.rs`, `features/domain/engine`

**Implement**
1. `libs/ipc`: versioned length-prefixed frames, size caps, requests in order, cancels applied on arrival, bounded
   requests in flight (channel chosen in P0-02).
2. Host mode `viewdocs --engine-host`: `RustEngine`, handle table, `catch_unwind` per request, `EngineMemory` release.
   The host never gets a path.
3. `engine` feature: `RemoteEngine` (implements `DocumentEngine`), supervision (0 / 500 / 2000 ms, give up at the 4th
   exit within 60 s), the deadline rule of §10, `EngineStatus`, fonts registered once per id and again after a
   restart, `EngineStats`.

**Test** · `cargo nextest run -p vd-ipc -p vd-feature-engine -p viewdocs`
1. Port `protocol` 14 (viewer-method cases as the same rule on engine requests), `restart-policy` 3,
   `other-services` cases 9, 12 (**19**).
2. Write, with a real child: kill it mid-render → `Crashed`, restart, the next open works; 4 deaths at boot →
   `Stopped`; a call that ignores its deadline → killed after the grace time, `Timeout`, a restart; a call that respects
   it → `Timeout`, **no** restart; an oversized frame is refused.
3. Write: a `.txt` corpus file renders through the child with the oracle's pixels.

**Evaluate**
1. Test command → pass.
2. `pgrep -f engine-host` after the run → nothing.
3. Red check every new test (risk L); `cargo mutants` on `vd-ipc` and `vd-feature-engine`.

### P4-09 · Core features: settings, recents, interaction, notifications

Port from: `src/services/{settings-service,recent-files-service,viewer-dialogs}.ts`,
`src/features/{notifications,messages,recents,view-settings}` · Target: `features/core/*`

**Implement**
1. `settings`: codec of §13, field fallbacks, first launch takes the system theme once.
2. `recents`: name, source id, kind, time; 20 kept, 5 shown.
3. `interaction`: dialog queue (password, large file, link, font notice, warnings, properties, shortcuts).
4. `notifications`: tone, countdown, repeat rule, at most 4 visible.

**Test** · `cargo nextest run -p vd-feature-settings -p vd-feature-recents -p vd-feature-interaction -p vd-feature-notifications`
1. Port the 6 listed cases (`other-services` 2, and 1 each of `design-kind`, `pdf-kind`, `vector-kind`,
   `viewer-service`).
2. Write: every `fixtures/data/v1.0/*/settings.json` value is read; unknown keys kept; a corrupt file gives defaults and
   is not overwritten until a change.
3. Write: recents never hold a full path or content (RULES §2.1 rule 4).

**Evaluate**
1. Test command → pass.

### P4-10 · `documents`: open pipeline, password, limits, warnings, reload, tabs

Port from: `src/services/{document-service,viewer-service,create-viewer}.ts`, `apps/desktop/src/engine/masked-viewer.ts`,
`packages/react/src/snapshot-store.ts` · Target: `features/domain/documents`

**Implement**
1. The open pipeline of §9.2; close with dispose; failed open as state with a retry.
2. Reload (new handle before the old one goes); file-changed notice; late warnings.
3. Tabs; reopening recents; unreadable picks.
4. After an engine crash every document of the old process is closed, as in `$SRC`.

**Test** · `cargo nextest run -p vd-feature-documents`
1. Port the 35 listed cases (`document-service` 10, `viewer-service` 9, `react` 5, `masked-viewer` 3, `memory` 3,
   `design-kind` 2, `pdf-kind` 1, `vector-kind` 1, `snapshot-hooks` 1).
2. Write: limit and limit + 1 for soft and hard size; cancel during the read, during the open, and in the password
   dialog; the read view holds no path.
3. Write: a `.txt` file opens through `RemoteEngine`.

**Evaluate**
1. Test command → pass.
2. Red check every new test (risk L); `cargo mutants` on the crate.

### P4-11 · `render` + `view`

Port from: `src/services/{render-service,view-service}.ts`;
`packages/react/src/{load-queue,document-ui-store,runtime,use-memory-release,is-gone}.ts*` · Target:
`features/domain/{render,view}`

**Implement**
1. `render`: priority queue (3 at once, background work waits 80 ms), shared in-flight renders, one byte-bounded cache
   (§16), tiles, thumbnails, cancel on scroll.
2. Memory release (hidden 30 s, idle, suspend) that keeps the pages on screen.
3. `view`: zoom, layout, paper, markup, field codes, anchor, current page, viewport and pixel ratio, settled zoom
   (90 ms).

**Test** · `cargo nextest run -p vd-feature-render -p vd-feature-view`
1. Port the 28 listed cases (`react` 8, `react/memory` 5, `core/memory` 3, `pdf-kind` 3, `vector-kind` 3, `design-kind` 2,
   `other-services` 2, `viewer-service` 2).
2. Write: the cache never passes its budget while 200 pages scroll by; a page re-rendered after a release has the same
   pixels.
3. Write (RS1): with a counting allocator, rendering one page peaks at ≤ 2 × its bytes in the app process, and no
   RGBA copy is left after the upload.

**Evaluate**
1. Test command → pass.

### P4-12 · `sheet`, `selection`, `find`

Port from: `src/services/{sheet-service,selection-service,search-service}.ts`;
`packages/react/src/{sheet-controller,use-search}.ts` · Target: `features/domain/{sheet,selection,find}`

**Implement**
1. `sheet`: 64-row bands fetched once, window caps, geometry, objects, cell info, quick stats, recalculation.
2. `selection`: pointer → position, rectangles, copy.
3. `find`: stale results dropped, hit cap, step and wrap, hidden rows skipped.

**Test** · `cargo nextest run -p vd-feature-sheet -p vd-feature-selection -p vd-feature-find`
1. Port the 18 listed cases (`react` 5, `other-services` 4, `viewer-service` 4, `memory` 2, `design-kind` 1,
   `pdf-kind` 1, `vector-kind` 1).
2. Write: a real `.xlsx` window equals the oracle.

**Evaluate**
1. Test command → pass.

### P4-13 · `outline`, `links`, `slide-show`

Port from: `src/services/{outline-service,link-service,slide-show-service}.ts` · Target:
`features/domain/{outline,links,slide-show}`

**Implement**
1. `outline`.
2. `links`: confirm, block, navigate, trust per document.
3. `slide-show`: hidden slides, clicks, auto-advance on the scheduler, presenter data, media items.

**Test** · `cargo nextest run -p vd-feature-outline -p vd-feature-links -p vd-feature-slide-show`
1. Port the 5 listed cases (`other-services` 2, `viewer-service` 2, `pdf-kind` 1).
2. Write: a real `.pptx` show gives the oracle's steps; a link in a closed document does nothing; a `javascript:` link
   is blocked.

**Evaluate**
1. Test command → pass.

### P4-14 · `search` feature

Port from: `src/services/{indexing-service,hybrid-search-service}.ts`, `apps/desktop/src/engine/yield-policy.ts`,
`packages/react/src/use-workspace-search.ts` · Target: `features/domain/search`

**Implement**
1. Indexing: pages → passages, slides with notes, visible sheets by row; time slices that give way to foreground
   requests for at most 250 ms; dropped on close.
2. Search over one or all documents, filters, did-you-mean.

**Test** · `cargo nextest run -p vd-feature-search`
1. Port `search-services` 21, `yield-policy` 3 (**24**).
2. Write: closing a document during indexing leaves no job and no memory.

**Evaluate**
1. Test command → pass.

## Phase gate

- [ ] `plan.py cases` of P4-01…P4-14 all ported and passing (318).
- [ ] Every `ViewerApi` method is in a Handoff as "command / job / selector `<id>`" or "not needed: <reason>".
- [ ] CI on 3 OSes (README Q2).
