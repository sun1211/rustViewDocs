# Architecture: ViewDocs (cross-platform document viewer)

This document explains how the ViewDocs monorepo is built and why: platforms, packages, the capability interfaces
that isolate the document engine and the operating system, data, runtime flows, compatibility contracts, security,
and the decisions behind them.

ViewDocs is a **read-only viewer** for Microsoft Office documents:

- **Word** documents (`.docx` and friends),
- **Excel** workbooks (`.xlsx` and friends),
- **PowerPoint** presentations (`.pptx`).

It has two aims:

- Move **all non-UI functionality into one platform-neutral `packages/core`** (TypeScript).
- Build **desktop (Windows, macOS, Linux), web and mobile (iOS, Android)** apps that use core directly.

The structure, rules, test strategy and planning process are adapted from ShareX
(`/Users/tam/data/ai/shareX/docs/architect.md`, cited as `$SHAREX`). The functionality is **ported to TypeScript**
from three open-source Rust engines studied in [`research/`](research/): **WordCraft** (documents), **DeckCraft**
(presentations) and **GridCraft** (spreadsheets), cited as `$WORDCRAFT`, `$DECKCRAFT`, `$GRIDCRAFT`. The Rust code is
the behaviour reference at the revisions in [`research/UPSTREAM.md`](research/UPSTREAM.md); the engine that ships is
`@viewdocs/engine-ts` ([ADR 0018](adr/0018-typescript-is-the-engine.md)).

| Document | Answers |
|---|---|
| `architect.md` (this) | How the system fits together and why |
| [`convention.md`](convention.md) | Repo-wide code rules (boundaries, engine and OS access, TypeScript, engine coding rules, rendering, testing) |
| [`research/wordcraft-study-and-port.md`](research/wordcraft-study-and-port.md) | What WordCraft does, which crates to keep, how to scaffold and port, how to study the source |
| [`research/deckcraft-study-and-port.md`](research/deckcraft-study-and-port.md) | The same for presentations (fonts, slide show, media) |
| [`research/gridcraft-study-and-port.md`](research/gridcraft-study-and-port.md) | The same for spreadsheets (data API, grid painting, recalculation) |
| [`research/craft-anything-study-and-port.md`](research/craft-anything-study-and-port.md) | How file/format detection and AI-assisted "rebuild" work; reusable detection ideas |
| [`plan/`](plan/), [`adr/`](adr/), [`testing/`](testing/), [`design/`](design/), [`flow/`](flow/), [`review/`](review/), [`issue/`](issue/) | Phases and task cards, decision records, test strategy, UI design, behaviour specs, reviews, issues (folders exist; content is written as each phase starts) |

**Status:** core, the TypeScript engine (`@viewdocs/engine-ts`), the Node adapters and the data packages exist and
pass their contract suites (feature status in [`plan/full-implementation-study.md`](plan/full-implementation-study.md)
§7). The UI layers (`@viewdocs/protocol`, `@viewdocs/react`, `@viewdocs/ui-dom`) and the **desktop app** (`apps/desktop`,
Electron) exist and are verified end to end ([`plan/desktop-app-plan.md`](plan/desktop-app-plan.md), [ADR 0020](adr/0020-desktop-process-model.md)).
Web and mobile are later phases.

**Markers:**

- **Contract**: fixed by an external standard or by a published ViewDocs interface (supported file formats, the
  `DocumentEngine` interface, `engineApiVersion`). Change only through an ADR.
- **Proposed**: the intended design. A spike or ADR confirms it.

**Evidence level of the research:** the three Rust engine studies were done by reading source; the Rust code has not
been compiled here. What the viewer does is defined by the TypeScript port and its tests; claims about speed and
mobile feasibility are checked by spikes (§14.3) before they become a Contract.

---

## 1. Platforms

| Platform | App | UI tech | Where the engine runs | Parity target | Status |
|---|---|---|---|---|---|
| Desktop (Windows, macOS, Linux) | `apps/desktop` | Electron renderer (React DOM) | `@viewdocs/engine-ts` in an Electron **utility process** | **Full** (all four document kinds, all viewer features) | **First** |
| Web | `apps/web` | React DOM SPA / PWA | `@viewdocs/engine-ts` in a **Web Worker** | Full viewing; smaller size limits, bundled fonts only | Second |
| Mobile (iOS, Android) | `apps/mobile` | React Native (bare, no Expo) + Skia | `@viewdocs/engine-ts` behind a `Transport` on the **UI's JavaScript thread, time-sliced** today; a worker runtime is the planned step (ADR 0011, spike T1 open) | Viewing with tighter memory and size limits | Third |
| VS Code | `apps/vscode` ("Doc View") | `@viewdocs/ui-dom` in a VS Code **webview** (embedded shell) | `@viewdocs/engine-ts` in a **`worker_threads` Worker** of the extension host, one per window, one session per editor tab (ADR 0029, §6.6) | All kinds in an editor tab, desktop limits; tabs, menus, keys, remote and settings are VS Code's | Built; human checks open (`review/vscode-checklist.md`) |
| CLI | `apps/cli` | none (Node) | `@viewdocs/engine-ts` in process | Render a page/slide/sheet to PNG, dump text, run the golden corpus (test harness) | Fourth (small) |

**The central problem:** Office files are large, complex and hostile, and the same viewer must run on three
platforms with very different CPU, memory and threading. The architecture answers it the way ShareX answered
"capture is an OS privilege":

1. **Core never touches the engine's internals or the OS.** It owns the logic that is plain TypeScript (what to
   show, which pages to render, caching, search planning, selection geometry, grid layout math, slide-show
   navigation, policies) and calls **capability interfaces** (§4.4). The key one is `DocumentEngine`.
2. **What a platform or engine supports is data** (`PlatformCapabilities`, `EngineCapabilities`, §4.5). The UI
   reads it to show, disable or hide features. Shared code never branches on the platform.
3. **The engine is a black box with a versioned API.** It is one pure TypeScript package that runs unchanged on
   Node, browsers and Hermes, always off the UI thread. A faster implementation of one hot path (for example WASM
   for rasterisation) could replace a module inside it without touching core or apps (ADR 0018).

---

## 2. Goals and drivers

### 2.1 Quality attributes (priority order)

| # | Attribute | Meaning | Mechanisms |
|---|---|---|---|
| 1 | **Safe with hostile files** | A malformed or malicious document never crashes the app, hangs it, exhausts memory, reaches the network or runs code | Engine isolated in a worker/utility process/background runtime with limits; bounded readers; no macro/OLE execution; no external fetch; link policy (§10) |
| 2 | **Never alter the user's file** | The viewer cannot modify, save over or lock-corrupt a document | No write API exists in the engine contract; files opened read-only (§9.3) |
| 3 | **Fidelity** | The page, slide or sheet looks like what Office shows | Port of the reference engines feature by feature (`F-…` ids); metric-compatible fonts (§4.7); golden corpus and tolerance (§9, `testing/`) |
| 4 | **Privacy** | Document content never leaves the device; no telemetry; no accounts | No network adapter in the interface set; redaction in logs; document passwords never persisted |
| 5 | **Responsiveness** | Fast first paint, smooth scroll and zoom, cancelable work | Lazy page/tile rendering, LRU cache, stale-request cancellation, worker isolation (§7.2) |
| 6 | **Reuse across platforms** | Apps compose core; they never reimplement logic | `packages/core` owns all non-UI logic; interfaces + contract suites; boundary CI |
| 7 | **Accessibility** | Screen readers and keyboard users can read the document | Hidden text layer from engine text runs; keyboard navigation; ARIA (§11) |
| 8 | **Native feel per platform** | File associations, share sheets, menus, gestures | Platform shells own chrome and integration |

### 2.2 Constraints

- `packages/core` **and `packages/engine-ts`** run on **Node (Electron main, utility processes, CLI),
  browsers/Web Workers (renderer, web) and Hermes (React Native)**. Both compile with `"lib": ["ES2022"]` and **no DOM
  or Node types**.
- **View only.** No editing, no saving, no export that changes the source. Printing and "save as PDF/PNG of the
  view" are allowed later (they write new files; they never write the source).
- **No network by default.** The viewer needs none. External links open in the system browser after a policy
  check (§10).
- **Fonts:** Office documents use proprietary fonts. The project never bundles them; it substitutes
  metric-compatible open fonts (§4.7).
- **Licences:** the three reference engines are MIT OR Apache-2.0 (as read from their manifests). Ported code
  keeps their notices (ADR 0001, **Proposed**: the project's own licence is decided by the owner) and every bundled
  asset and font has an attribution row.
- **One language:** the whole product, engine included, is TypeScript (ADR 0018). There is no Rust, WASM or native
  engine build.

---

## 3. System context

### 3.1 Target

```mermaid
flowchart LR
  user([User])
  subgraph Monorepo["viewDocs monorepo"]
    subgraph Apps
      d["apps/desktop<br/>(Electron: Win, macOS, Linux)"]
      w["apps/web<br/>(React SPA / PWA)"]
      m["apps/mobile<br/>(React Native, bare)"]
      c["apps/cli<br/>(Node)"]
    end
    subgraph Packages
      core["@viewdocs/core"]
      proto["@viewdocs/protocol"]
      uidom["@viewdocs/ui-dom"]
      uinat["@viewdocs/ui-native"]
      react["@viewdocs/react"]
      eng["@viewdocs/engine-ts"]
      node["@viewdocs/node"]
      fonts["@viewdocs/fonts"]
      tokens["@viewdocs/tokens"]
      i18n["@viewdocs/i18n"]
    end
  end
  subgraph External
    os[["OS: file system, file dialogs, default browser, print, share sheet"]]
    store["Update feed / app stores"]
  end
  user --> d & w & m & c
  d --> os
  d --> store
```

### 3.2 Package dependency graph

```mermaid
flowchart TB
  d["apps/desktop"] --> uidom & core & proto & react & eng & node & fonts & tokens & i18n
  w["apps/web"] --> uidom & core & proto & react & eng & fonts & tokens & i18n
  m["apps/mobile"] --> uinat & core & react & eng & fonts & tokens & i18n
  c["apps/cli"] --> core & eng & node & fonts
  uidom["@viewdocs/ui-dom"] --> react --> core
  uinat["@viewdocs/ui-native"] --> react
  proto["@viewdocs/protocol"] --> core
  eng["@viewdocs/engine-ts"] --> core
  node["@viewdocs/node"] --> core
```

| External system | Data sent | Offline behaviour |
|---|---|---|
| Default browser (external links) | The URL the user clicked, after confirmation | Not applicable |
| Update feed (desktop) | App version only | Skipped |
| App stores (mobile) | — | — |

There is **no** upload destination, account, cloud storage or AI service in v1.

---

## 4. Packages

### 4.1 Responsibilities and dependencies

| Package | Layer | Contains | Depends on |
|---|---|---|---|
| **`@viewdocs/core`** | Domain + formats + application | **All non-UI, non-engine functionality:** models, format detection, the `DocumentEngine` contract and typed errors, paged-view and grid-view geometry, render scheduling and cache policy, search/selection/outline/link logic, slide-show controller, view settings, recent files, services, vanilla stores, interfaces, log, `testing/` contract suites and fakes | Approved pure-JS libraries only (`zod`, `zustand/vanilla`, `fflate`), listed in `packages/core/DEPENDENCIES.md` |
| `@viewdocs/protocol` | Transport contract | RPC frames (JSON + binary), service registry, `createRemoteServices(transport)`, `serveServices(services, transport)`, in-process transport | `core` (types), `zod` |
| `@viewdocs/react` | UI bindings | Hooks over services/stores (`useDocument`, `usePage`, `useSheetWindow`, `useSearch`, `useOutline`, `useSlideShow`, `useViewSettings`, `useCapabilities`, `useRecents`), provider. No DOM or React Native imports | `core`, `protocol`, React |
| `@viewdocs/ui-dom` | UI (DOM) | App shell, document tabs/windows, paged viewer (Word, Slides), thumbnail strip, outline pane, sheet viewer with canvas grid painter, slide-show screen, search bar, dialogs (password, warnings, link confirm), text layer. **Shared by desktop renderer and web** | `react`, `tokens`, `i18n`, core pure layers |
| `@viewdocs/ui-native` | UI (React Native) | The same screens for mobile: pager/list of pages, Skia grid painter, gestures, native sheets | `react`, `tokens`, `i18n`, core pure layers, React Native, `react-native-skia` |
| **`@viewdocs/engine-ts`** | Engine | **The document engine** (ADR 0018): the only code that parses, lays out and rasterises Office files. Implements `DocumentEngine` for Word, Slides and Sheets; pure TypeScript, no platform APIs; runs off the UI thread on every platform | `core` (interfaces, domain types), `fflate` |
| `@viewdocs/node` | Adapters (Node) | `NodeFileSystem` (read-only open), `NodeKeyValueStore`, `NodeProcessLauncher`, log sink, system-font discovery | `core`, Node libs |
| `@viewdocs/fonts` | Data | OFL font pack (metric-compatible substitutes), manifest with licences, substitution table mirror | — |
| `@viewdocs/tokens` | Design data | Theme tokens (light/dark, paper colours, accent), spacing/type scale | — |
| `@viewdocs/i18n` | Content data | UI catalogs, plural rules (English source) | — |

**Why the engine is one package:** the same TypeScript runs on every platform, so there is nothing to split by
target. Where it runs (utility process, Web Worker, background runtime) is decided by a thin host in each app's
composition root, not by a separate package (§4.8). **Why `@viewdocs/node` exists:** desktop main and the CLI need
the same Node adapters (ShareX ADR 0013 precedent).

### 4.2 `@viewdocs/core` internal layers

```
packages/core/src/
├── domain/      ← pure: models, value objects, document kinds, view state types, rules. No I/O.
├── formats/     ← pure: detection (magic bytes + ZIP/OLE part names), supported-format matrix,
│                  size/limit rules, URL scheme rules, text/number helpers
├── features/    ← pure feature logic: paged-view, grid-view, render-plan, selection, search, outline,
│                  links, slide-show, view-settings, recents, capabilities…
├── services/    ← application services (orchestration, events, policies, interface calls)
├── stores/      ← zustand/vanilla stores (metadata only)
├── wiring/      ← `connectStores(services, stores)`: written once, reused by every app
├── interfaces/  ← capability contracts implemented by adapter packages and apps (§4.4)
├── errors/, log/
└── testing/     ← fakes (FakeDocumentEngine…), contract suites, fixture loader, golden-image compare
```

Allowed imports go downward only: `wiring → stores → services → features → formats → domain`. `interfaces`,
`errors`, `log` may be imported from anywhere. Nothing imports `testing` outside tests. dependency-cruiser
enforces it (`convention.md` §5.1).

### 4.3 `@viewdocs/core` modules

| Layer / module | Contents | Ported / derived from |
|---|---|---|
| `domain/models` | `DocumentKind` (`word` · `sheet` · `slides` · `pdf` · `vector` · `design`), `DocumentInfo`, `OpenRequest`, `OpenLimits`, `PageInfo`, `SlideInfo`, `SheetInfo`, `Bitmap`, `Rect/Point/Size` (with space brands), `Pos`, `Hit`, `Link`, `OutlineItem`, `FindHit`, `Warning`, `RecentFile`, `ViewSettings` | Interfaces of `$WORDCRAFT` (`Document`, `Page`, `Pos`), `$DECKCRAFT` (`Presentation`, `Placed`), `$GRIDCRAFT` (`Workbook`, `Sheet`, `Cell`) reduced to what a viewer shows |
| `domain/rules` | Page/zoom bounds, tile size, maximum bitmap side, memory budgets, grid limits (1,048,576 × 16,384), safe link schemes | `$WORDCRAFT render::MAX_SIDE`, `$GRIDCRAFT core` limits |
| `formats/detect` | `detectKind(head, name)`: ZIP → read the central directory names (`word/`, `xl/`, `ppt/`, `[Content_Types].xml`), OLE signature → legacy kind hint, `{\rtf`, SQLite-free; extension only breaks ties. The engine's own sniff is authoritative; this first pass routes and shows early errors | `$CRAFT_ANYTHING engine/src/target.rs::sniff` (byte-signature table), `$WORDCRAFT engine/io.rs signature_contradicts / open_by_content`, `$GRIDCRAFT xlsx::sniff`, `$DECKCRAFT pptx::sniff` |
| `formats/support` | Supported-format matrix as data: extension → kind → engine capability flags (password, legacy, import-only) | Research docs, §9.1 |
| `formats/limits` | `OpenLimits` defaults per platform (max file bytes, max pages laid out, time budget, memory) | Engines' own caps (`$GRIDCRAFT` 512 MB/part, 1 GB/package) as the upper bound |
| `formats/links` | Link classifier: internal anchor / http(s) / mailto / blocked scheme | Convention §11.4 |
| `features/paged-view` | Continuous / facing / single-page layout from page sizes; fit width/page; visible page range; zoom steps; tile plan for high zoom; scroll anchoring | `$WORDCRAFT ui-egui canvas` pattern (cache, tiles) |
| `features/render-plan` | Which `(page, scale, tile)` to request, priority (visible → neighbours → thumbnails), cancel set, cache keys, LRU eviction by bytes | Same |
| `features/grid-view` | Prefix sums for column widths/row heights, visible window, frozen panes, merged cells, header labels (A…XFD), text overflow and clipping decisions, `#####` rule, hit-test cell, selection model, copy-as-TSV | `$GRIDCRAFT ui-egui` rules (reference only), `model::LineInfo` |
| `features/selection` | Pointer → `Pos` mapping requests, selection rectangles, copy text assembly (word/slides) | `$WORDCRAFT layout::hit`, `$DECKCRAFT text::TextLayout` |
| `features/search` | Query normalisation and next/previous for the in-document find (engines' `find`); and **hybrid search** ([ADR 0025](adr/0025-hybrid-search.md)): tokenizer, query parser, BM25, typo and prefix tolerance, weighted RRF fusion, chunking, snippets, the in-memory `HybridIndex`, ranking of the app's own lists, metrics | Engines' `find`; `gitextension/docs/researchs/hybrid_search.md` |
| `features/outline` | Heading tree, slide titles/sections, sheet tabs → one `OutlineItem` tree | `$WORDCRAFT layout::outline`, `$DECKCRAFT Presentation.sections` |
| `features/slide-show` | Controller over the engine's show state (clicks, auto-advance, hidden slides, custom shows, presenter data) | `$DECKCRAFT anim::ShowState / Timeline` |
| `features/view-settings` | Zoom, layout mode, theme (light/dark/sepia paper), markup visibility (comments, tracked changes), formula display (sheets) | `$WORDCRAFT RenderOptions`, `LayoutOptions` |
| `features/capabilities` | `PlatformCapabilities` and `EngineCapabilities` derivation and helpers | §4.5 |
| `features/recents` | Recent files ordering and de-duplication | — |
| `services/*` | See §4.6 | Engines' open dispatch, CLI shells |
| `stores/*` | `createDocumentsStore`, `createViewStore`, `createRenderStore`, `createSearchStore`, `createShowStore`, `createSettingsStore` | — |
| `errors`, `log` | Typed errors (§10 of the convention), `describeError`, log facade, `redact` | `$GRIDCRAFT io.rs` message style (plain-English remediation) |
| `testing` | Fakes for every interface, contract suites, `compareImages`, fixture loader | — |

### 4.4 Capability interfaces (**Proposed**)

```ts
// ---- the document engine -----------------------------------------------------
export type DocumentKind = "word" | "sheet" | "slides" | "pdf" | "vector" | "design"

/** The only door to Office parsing. Implemented by @viewdocs/engine-ts (ADR 0018). */
export interface DocumentEngine {
  readonly engineApiVersion: number                    // Contract: bumped on any breaking change
  readonly capabilities: EngineCapabilities           // per kind: formats, password, show, recalc…
  /** Authoritative content sniff (the engine knows its own formats); `undefined` = not a supported document. */
  detect(head: Uint8Array, name: string): Promise<EngineDetection | undefined>
  /** Reads bytes only: no path, no file system, no network. Rejects with typed errors (NeedsPasswordError, …). */
  open(req: EngineOpenRequest, signal?: AbortSignal): Promise<EngineDocument>
  /** Fonts the engine may use (metric-compatible substitutes, user fonts). Idempotent per font id. */
  registerFonts(fonts: readonly FontFile[]): Promise<void>
}
export interface EngineOpenRequest {
  readonly name: string
  readonly bytes: Uint8Array
  readonly password?: string                           // memory only, never persisted or logged
  readonly limits: OpenLimits
}
export type EngineDocument = WordHandle | PdfHandle | VectorHandle | DesignHandle | SlidesHandle | SheetHandle

interface HandleBase {
  readonly kind: DocumentKind
  readonly info: DocumentInfo                          // title, author, counts, encrypted, source format
  readonly warnings: readonly Warning[]                // what the reader skipped or repaired
  readonly missingFonts: readonly string[]             // families substituted
  dispose(): void                                      // frees engine memory; idempotent
}

// ---- Word: paged, raster -----------------------------------------------------
export interface WordHandle extends HandleBase {
  readonly kind: "word"
  readonly pageCount: number
  pageSize(index: number): SizePt
  setView(view: WordView): void                        // print · web · read; markup visibility; field codes; dark paper
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>      // scale = device px per point
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>  // tile for high zoom
  hitTest(page: number, pt: PointPt): Hit | undefined  // text position / link / object
  selectionRects(from: Pos, to: Pos): readonly RectPt[]
  textRuns(page: number): readonly TextRun[]           // for the accessibility text layer and copy
  text(range?: { from: Pos; to: Pos }): string
  find(query: string, opts: FindOptions): readonly FindHit[]
  outline(): readonly OutlineItem[]
  links(page: number): readonly LinkRegion[]
}

// ---- PDF: paged, raster (ADR 0021) -------------------------------------------
// The Word shape without re-layout: pages are fixed, so the only view option is the paper theme.
export interface PdfHandle extends HandleBase {
  readonly kind: "pdf"
  readonly pageCount: number
  pageSize(index: number): SizePt                      // crop box after /Rotate, times /UserUnit
  setView(view: PdfView): void                         // paper theme (light · dark · sepia): pixels only
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  hitTest(page: number, pt: PointPt): Hit | undefined
  selectionRects(from: Pos, to: Pos): readonly { page: number; rect: RectPt }[]
  textRuns(page: number): readonly TextRun[]
  text(range?: { from: Pos; to: Pos }): string
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>
  outline(): readonly OutlineItem[]                    // bookmarks; explicit, named and name-tree destinations resolved
  links(page: number): readonly LinkRegion[]           // URI and GoTo only: scripts and launch actions never become links
}

// ---- Vector art: paged, raster (ADR 0022) -----------------------------------
// A VectorCraft document: one page per artboard, the PDF shape (fixed pages, paper theme only). The file is the editable model as JSON;
// the engine evaluates live blends, repeats and envelopes, effects (blur, shadow, glow) and gradients when it draws.
export interface VectorHandle extends HandleBase {
  readonly kind: "vector"
  readonly pageCount: number                           // artboards
  pageSize(index: number): SizePt                      // the artboard rectangle, in points
  setView(view: PdfView): void                         // paper theme (light · dark · sepia): pixels only
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  hitTest(page: number, pt: PointPt): Hit | undefined
  selectionRects(from: Pos, to: Pos): readonly { page: number; rect: RectPt }[]
  textRuns(page: number): readonly TextRun[]           // one run per laid-out line of point and area text
  text(range?: { from: Pos; to: Pos }): string
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>
  outline(): readonly OutlineItem[]                    // the artboards, by name
  links(page: number): readonly LinkRegion[]           // none: object URLs are not links
}

// ---- Interface design: paged, raster (ADR 0023) ------------------------------
// A FigCraft document: one page per screen (a top-level frame of a document page), the PDF shape. The file stores the editor's results (layout, instances,
// variable modes), so the engine draws the stored scene: shapes, paints, strokes, effects, masks, booleans, text.
export interface DesignHandle extends HandleBase {
  readonly kind: "design"
  readonly pageCount: number                           // screens
  pageSize(index: number): SizePt                      // the screen's box, in design units
  setView(view: PdfView): void                         // paper theme (light · dark · sepia): pixels only
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  hitTest(page: number, pt: PointPt): Hit | undefined
  selectionRects(from: Pos, to: Pos): readonly { page: number; rect: RectPt }[]
  textRuns(page: number): readonly TextRun[]           // one run per laid-out line of text nodes
  text(range?: { from: Pos; to: Pos }): string
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>
  outline(): readonly OutlineItem[]                    // document pages with their screens
  links(page: number): readonly LinkRegion[]           // none: text links and prototype actions are not links
}

// ---- Slides: paged, raster ---------------------------------------------------
export interface SlidesHandle extends HandleBase {
  readonly kind: "slides"
  readonly slideCount: number
  readonly slideSize: SizePt
  slideInfo(index: number): SlideInfo                   // title, hidden, notes text, section
  render(req: SlideRenderRequest, signal?: AbortSignal): Promise<Bitmap>
  links(index: number): readonly LinkRegion[]
  textRuns(index: number): readonly TextRun[]
  hitTest(index: number, pt: PointPt): Hit | undefined
  media(index: number): readonly MediaItem[]            // bytes + rect; played by the UI, never by the engine
  find(query: string, opts: FindOptions): readonly FindHit[]
  outline(): readonly OutlineItem[]
  show: SlideShow                                        // start, next, prev, goto, frame(t)
}

// ---- Sheet: data, drawn by TypeScript ---------------------------------------
export interface SheetHandle extends HandleBase {
  readonly kind: "sheet"
  readonly sheets: readonly SheetSummary[]               // name, visibility, tab colour
  styles(): readonly StyleRecord[]                       // deduplicated; cells reference ids
  geometry(sheet: number): SheetGeometry                 // widths, heights, hidden lines, freeze, merges, flags
  window(sheet: number, range: CellRange): readonly CellView[]   // display text + style id + conditional look
  objects(sheet: number): SheetObjects                   // charts as drawing primitives, images, comments, links, sparklines
  cellInfo(sheet: number, row: number, col: number): CellInfo
  find(query: string, opts: FindOptions): readonly FindHit[]
  recalc?(sheet?: number): Promise<void>                 // optional (EngineCapabilities.sheet.recalc)
}

// ---- system: reached only through these -------------------------------------
export interface FileSource {                           // read-only by construction: there is no write method
  pick(req: PickRequest, signal?: AbortSignal): Promise<readonly OpenedFile[] | undefined>
  read(file: OpenedFile, signal?: AbortSignal): Promise<Uint8Array>
  watch?(file: OpenedFile, listener: () => void): Unsubscribe          // optional "file changed, reload?"
}
export interface FontProvider { systemFamilies(): Promise<readonly string[]>; fontBytes(family: string, style: string): Promise<Uint8Array | undefined> }
export interface LinkLauncher { open(url: SafeUrl, signal?: AbortSignal): Promise<void> }   // only after core's policy check
export interface Clipboard { writeText(text: string): Promise<void> }
export interface KeyValueStore { get(key: string): string | undefined; set(key: string, value: string): void; delete(key: string): void }
export interface Clock { now(): number }
export interface LogSink { write(entry: LogEntry): void }
export interface Printer { printImages(pages: AsyncIterable<Bitmap>, settings: PrintSettings): Promise<void> }  // later phase
export interface MediaHost { mount(item: MediaItem, rect: RectPx): MediaSession }  // DOM <video>/<audio> or native player; UI-owned

// ---- interaction (flows that need the user) ---------------------------------
export interface ViewInteraction {
  requestPassword(req: PasswordRequest): Promise<string | undefined>
  confirmExternalLink(req: LinkConfirmRequest): Promise<boolean>
  showWarnings(req: WarningsRequest): Promise<void>          // "fonts substituted", "parts skipped"
  confirmLargeFile(req: LargeFileRequest): Promise<boolean>
}
```

**Coordinates and units:** page and slide geometry is in **points** (`…Pt`); bitmaps in **device pixels**
(`…Px`); sheet geometry in **CSS pixels at 96 dpi** (`…Css`), the unit GridCraft stores row heights and column
widths in. Branded types prevent mixing (convention §7).

**Bitmaps** are `Bitmap { width, height, rgba: Uint8Array }` with **straight (non-premultiplied) alpha**, matching
`Rendered::to_straight()` in WordCraft and `Image::to_straight()` in DeckCraft. They cross the worker/process and
protocol boundaries as transferable buffers, never base64 or number arrays. A draw-list output for platform painters
is **Proposed** for `engineApiVersion` 2 (ADR 0018, spike T3).

**Adapter matrix:**

| Interface | Desktop main / utility (Node) | Desktop renderer | Web | Mobile | CLI |
|---|---|---|---|---|---|
| `DocumentEngine` | `engine-ts` in the utility process | — (via protocol) | `engine-ts` in a Web Worker | `engine-ts` on a background runtime (spike T1) | `engine-ts` in process |
| `FileSource` | Electron dialogs + `NodeFileSystem` (read-only) | — | File System Access API / `<input type=file>` / drag-drop | document picker + share intent | argv paths |
| `FontProvider` | OS fonts via `@viewdocs/node` | — | none (bundled pack only) | none or platform fonts (spike S4) | OS fonts |
| `LinkLauncher` | `shell.openExternal` | — | `window.open` with `noopener` | `Linking` | — |
| `Clipboard` | Electron `clipboard` | — | Async Clipboard API | `@react-native-clipboard/clipboard` (candidate) | stdout |
| `KeyValueStore` | JSON file in the app-data folder | — | `localStorage`/IndexedDB | MMKV | JSON file |
| `MediaHost` | — | DOM `<video>`/`<audio>` | DOM | native video/audio components | — |
| `Printer` | `webContents.print` | — | `window.print` | `react-native-print` (candidate) | — |
| `ViewInteraction` | forwards to renderer dialogs | dialogs in `ui-dom` | dialogs in `ui-dom` | native sheets | flags / fail |

Every adapter runs the matching `@viewdocs/core/testing` contract suite. `document-engine.contract.ts` runs the **same
corpus** against `engine-ts` on every runtime it ships on: Node, a browser worker and Hermes (§9.2).

### 4.5 Platform and engine capabilities (**Proposed**; confirmed by spikes T1–T3, S4, S5)

Differences are data. The UI reads them and hides or disables features; shared code never branches on platform.
**UI rule:** a feature **unsupported on this platform** is hidden; a feature supported but **unavailable now**
(e.g. the file needs a password, fonts missing) is **shown disabled with a hint** and a way to fix it.

```ts
export type ViewerFeature =
  | "open.word" | "open.sheet" | "open.slides" | "open.password" | "open.legacy"
  | "view.paged" | "view.read-mode" | "view.dark-paper" | "view.markup" | "view.field-codes"
  | "search" | "outline" | "thumbnails" | "text-selection" | "copy" | "links.external"
  | "sheet.charts" | "sheet.images" | "sheet.recalc" | "sheet.cond-format"
  | "slides.show" | "slides.presenter" | "slides.transitions" | "slides.animations" | "slides.media"
  | "fonts.system" | "fonts.embedded" | "print" | "export.pdf" | "file-watch" | "multi-window"
export type PlatformCapabilities = Readonly<Record<ViewerFeature, "full" | "partial" | "none">>
export type EngineCapabilities = Readonly<Record<DocumentKind, { readonly formats: readonly string[]; readonly password: boolean; readonly legacy: readonly string[] }>>
```

**Platform scope table.** F = full · R = reduced (the note says how) · — = not available. This table is the scope
reference for the phase gates.

| Feature area | Windows | macOS | Linux | Web | Android | iOS | CLI |
|---|---|---|---|---|---|---|---|
| Open `.docx` `.doc` `.rtf` `.odt` `.html` `.md` `.txt` (Word kind) | F | F | F | R (size cap) | R (size cap) | R (size cap) | F |
| Open `.xlsx` `.xls` `.xlsb` `.ods` `.csv` (Sheet kind) | F | F | F | R (size cap) | R (size/row cap) | R | F |
| Open `.pptx` (Slides kind) | F | F | F | R | R | R | F |
| Password-protected `.docx` `.doc` `.xlsx` | F | F | F | F | F | F | F |
| Password-protected `.pptx`, legacy `.ppt`, `.odp` | — | — | — | — | — | — | — |
| Page/slide render, zoom, scroll, thumbnails | F | F | F | F | R (memory) | R (memory) | R (single image) |
| Text selection and copy | F | F | F | F | R (long-press) | R | R (`text`) |
| Search, outline | F | F | F | F | F | F | R |
| Comments and tracked-change display toggle | F | F | F | F | F | F | — |
| Dark / sepia paper, read mode | F | F | F | F | F | F | — |
| System fonts | F | F | F | — (bundled pack) | R | R | F |
| Document-embedded fonts | F | F | F | F | F | F | F |
| Sheet grid: freeze panes, merges, conditional formats, sparklines | F | F | F | F | F | F | — |
| Sheet charts and images | F | F | F | F | F | F | — |
| Sheet recalculation (optional, off by default) | F | F | F | R (worker, size cap) | R | R | F |
| Slide show (full screen, transitions, animations) | F | F | F | F | R | R | — |
| Presenter view | F | F | F | R | — | — | — |
| Embedded media playback | F | F | F | F | F | F | — |
| External links (confirmed) | F | F | F | F | F | F | — |
| Print / export PDF of the view | F (phase 7) | F | F | R (`window.print`) | R | R | R |
| File associations, drag-drop, recent files | F | F | F | R (drag-drop, File Handling) | R (share intent) | R (share extension) | — |
| Multi-window / tabs | F | F | F | R (tabs) | — | — | — |
| Watch file for changes | F | F | F | — | — | — | — |

### 4.6 Services (`@viewdocs/core/services`)

| Service | Owns | Dependencies |
|---|---|---|
| `AppService` | Boot, settings load, capability derivation, update check (desktop), log setup | all |
| `DocumentService` | **The open pipeline** (§7.1): read → size check → detect → engine open → password/warnings flow → handle registry; close and dispose; reload; one `Document` entry per open file | `FileSource`, `DocumentEngine`, `FontService`, `ViewInteraction`, `Clock` |
| `RenderService` | Render scheduling and cancellation, tile requests, LRU bitmap cache with a byte budget, thumbnails, memory pressure response | `DocumentEngine` handles |
| `ViewService` | Per-document view state: zoom, layout mode, scroll anchor, current page/slide/sheet, theme, markup toggles | `RenderService` |
| `SheetService` | Windowed fetch of cells with band cache, geometry cache, objects (charts as primitives), cell info, optional recalc | `SheetHandle` |
| `SelectionService` | Pointer → position, selection rectangles, copy to `Clipboard` | handles, `Clipboard` |
| `SearchService` | In-document find, result navigation (optionally starting at a place), highlight rectangles, cancellation of stale queries | handles |
| `IndexingService` | The in-memory hybrid index of the open documents: pages, slides and sheet rows read in time slices, progress, limits, dropped on close or layout change | handles, `Clock` |
| `HybridSearchService` | Ranked text search across the open documents (exact, lexical, approximate, fused), filters, paging over a fixed pool, coverage, did-you-mean | `IndexingService` |
| `OutlineService` | Merged outline tree per document | handles |
| `LinkService` | Link classification (core policy), internal navigation, external launch with confirmation | `LinkLauncher`, `ViewInteraction` |
| `SlideShowService` | Show state, steps, auto-advance timers, presenter data, media cues | `SlidesHandle` |
| `FontService` | Registers the bundled pack and optional system/user fonts with the engine; reports missing fonts | `FontProvider`, `DocumentEngine` |
| `RecentFilesService` | Recent list (name + opaque handle, never content) | `KeyValueStore` |
| `SettingsService` | **View preferences only** (theme, default zoom, limits), schema-validated | `KeyValueStore` |
| `PrintService` (phase 7) | Render pages at print scale, send to `Printer` | `RenderService`, `Printer` |

Rules:

- Services expose intention-named methods and `on<Event>(listener): Unsubscribe`. They never import stores or UI.
- Stores hold **metadata only**: open documents (id, name, kind, counts, status), view state, render-cache index
  (keys, not pixels), search state, show state. Bitmaps travel as bytes through dedicated calls.
- `wiring/connectStores(services, stores)` is written once and reused by every app.

### 4.7 Fonts (decision input, **Proposed**)

Fonts are the single biggest fidelity factor (research: DeckCraft ships none; WordCraft bundles only its own UI
families; none bundles Calibri/Cambria/Aptos, by licence).

- `@viewdocs/fonts` ships an **OFL pack** with a manifest (family, style, licence, source, SHA-256): Carlito
  (Calibri), Caladea (Cambria), Liberation Sans/Serif/Mono (Arial, Times New Roman, Courier New), Inter, plus the
  families DeckCraft's substitution table names (Merriweather, Montserrat, Poppins, Open Sans) and a CJK family
  decided in spike S4. Every file has an attribution row.
- `FontService` registers the pack with the engine at startup (`DocumentEngine.registerFonts`), then the OS fonts
  where the platform allows (`FontProvider`). **Web and mobile have no system-font access**, so the pack is mandatory
  there.
- Fonts embedded in a document are loaded by the engine per document. Missing fonts are reported in
  `missingFonts` and shown once per document ("n fonts substituted").
- Proprietary fonts are never bundled (convention §0, rule 9).

### 4.8 The engine package `@viewdocs/engine-ts`

```
packages/engine-ts/src/
├── engine.ts       TsDocumentEngine: detect, open dispatch (OLE → decrypt or legacy; text formats; ZIP), capabilities
├── index.ts        createTsEngine(): the public entry
├── package/        foundation: xml (bounded parser), opc (ZIP parts and relationships, limits), cfb (OLE compound files)
├── crypto/         foundation: SHA-1/256/384/512, AES, ECMA-376 Agile and Standard decryption
├── image/          foundation: PNG, JPEG (baseline + progressive), GIF, BMP decoders with pixel limits
├── fonts/          foundation: TrueType parser, font database, metric-compatible substitution, measurement
├── raster/         foundation: path flattening and the signed-area software rasteriser
├── scene/          foundation: scene model (draw items in points), paper themes, scene → bitmap
├── color.ts        foundation: colour helpers and unit conversions
├── chart/          shared by kinds: chart model → drawing primitives
├── formats/        Word inputs other than docx: doc, rtf, odt, html, markdown, text
├── word/           docx reader, model, layout (pagination, tables, notes, columns, floats), WordHandle
├── slides/         pptx reader, themes, preset shapes, slide renderer, animations and transitions, SlidesHandle
├── pdf/            PDF syntax (xref, repair, filters, security), content interpreter, fonts, colour, images, shadings, text, outline, PdfHandle; the display list and rasteriser (shader paints, transparency groups) the vector kind reuses
├── design/         FigCraft reader (zip or JSON), Figma `.fig` reader (`figma/`: container, kiwi, scene, paints, text), model, shapes, paints, lowering of the stored scene, effects, text, DesignHandle
├── vector/         VectorCraft reader (gzip, JSON, images), model, lowering to the display list, gradients, meshes, effects, live blends/repeats/envelopes, text, VectorHandle
└── sheet/          xlsx/xlsb/xls/ods/csv readers, number formats, conditional formats, formula engine, SheetHandle
```

- **Layering:** foundation folders (`package`, `crypto`, `image`, `fonts`, `raster`, `scene`) never import the kind
  folders (`word`, `slides`, `sheet`, `pdf`, `vector`, `design`, `chart`, `formats`); dependency-cruiser enforces it.
- **Lazy work:** a handle parses on open and lays out or renders on first use; sheet cells are fetched in windows;
  rendered slide scenes are cached with a bound.
- **The host is not the engine.** Each app wraps `createTsEngine()` in its own worker or process host in the
  composition root and exposes the same `DocumentEngine` through `@viewdocs/protocol` messages. The engine itself
  knows nothing about workers, processes or transports.
- **Porting rule:** each module names the reference it ports (`// Engine: $DECKCRAFT anim::Timeline`). Behaviour the
  viewer does not need (editing, commands, MCP, UI, PDF writing, media codecs) is not ported (convention §11.6).
- The reference sources stay outside the build (`docs/research/<engine>/` is read-only; revisions in
  `research/UPSTREAM.md`).

---

## 5. Data architecture

### 5.1 Domain model

```mermaid
erDiagram
  APP_SETTINGS ||--o{ RECENT_FILE : remembers
  OPEN_DOCUMENT ||--|| ENGINE_HANDLE : "owns (dispose on close)"
  OPEN_DOCUMENT ||--|| VIEW_STATE : "has"
  OPEN_DOCUMENT ||--o{ WARNING : "reported by reader"
  OPEN_DOCUMENT }o--|| DOCUMENT_KIND : "is"
  VIEW_STATE ||--o{ RENDERED_TILE : "cache keys"
  OPEN_DOCUMENT ||--o| SEARCH_STATE : "may have"
  OPEN_DOCUMENT ||--o| SLIDE_SHOW : "slides only"
```

- App-owned data: view preferences, recent file entries, window/tab layout. **No document content is stored**
  except in memory while open.
- An **open document** lives in memory (and the documents store as metadata) until closed. Closing disposes the
  engine handle and drops cached bitmaps.

### 5.2 Persistence by platform

| Concern | Desktop | Web | Mobile | CLI |
|---|---|---|---|---|
| App data folder | OS app-data dir | IndexedDB | app documents dir | none |
| `settings.json` (view preferences, schema-versioned) | app-data folder | IndexedDB (same JSON) | MMKV (same JSON) | — |
| Recent files | name + path/handle in `settings.json` | name + File System Access handle in IndexedDB (permission re-asked) | name + security-scoped URI | — |
| Bitmap cache | memory only | memory only | memory only (aggressive eviction) | — |
| Logs | rotating file, redacted | console (dev) | OS log | stderr |
| Secrets | **none stored.** Document passwords live in memory for the open session only | | | |

### 5.3 Settings schema

Core defines one zod schema for `settings.json` with a `version` field and a migration list (readers accept every
version, writers emit the current one, unknown keys are preserved). It holds **view preferences only**: theme,
default zoom and layout, limits overrides, recent files, window state.

---

## 6. Platform architectures

### 6.1 Desktop (`apps/desktop`): Electron, first and full

```mermaid
flowchart LR
  subgraph Main["Electron main (Node): composition root"]
    boot["create-services.ts"]
    svc["@viewdocs/core services + stores + wiring"]
    ad["adapters: @viewdocs/node (fs read-only, kv, launcher, fonts) · dialogs · clipboard · print"]
    host["@viewdocs/protocol serveServices(ipcTransport)"]
    os["OS integration: single instance · file associations · drag-drop · recent docs · auto-update"]
    boot --> svc --> ad
    svc --> host
  end
  subgraph Eng["utilityProcess: engine"]
    eng["@viewdocs/engine-ts — open, layout, render"]
  end
  subgraph Pre["preload (contextBridge)"]
    bridge["window.viewdocsBridge: send/onMessage only"]
  end
  subgraph Ren["Renderer windows (React DOM, sandboxed)"]
    ui["document window · viewer · thumbnails · outline · dialogs"]
  end
  host <--> bridge <--> ui
  svc <--> Eng
  ad
```

- **The renderer never imports Node, Electron or native modules.** It sees services only through the bridge
  (ShareX ADR 0006).
- **Core services and the engine run together in one utility process** ([ADR 0020](adr/0020-desktop-process-model.md)),
  never in main or the renderer: engine handles have synchronous methods, so the services that hold them must live next
  to them. Main keeps windows, dialogs, clipboard, the OS browser and launch arguments. If the process crashes it is
  restarted and the window reloads; the app stays up (§10).
- The renderer is connected to that process by a `MessagePort` that main creates; `@viewdocs/protocol` runs over it.
  Bitmaps are structured-cloned typed arrays; the renderer draws them on `<canvas>` (`ImageData`) and caches them.
- The renderer never sees a file path: the engine process swaps paths for per-session tokens (`engine/masked-viewer.ts`).
- Several documents share the engine process; a second process can be started for a document that needs a long layout
  so other documents stay responsive (decided with the measurements of spike T2).
- Windows: file associations for the supported extensions through the installer; macOS: document types in
  `Info.plist`, Open Recent, notarized DMG; Linux: `.desktop` file with MIME types, AppImage/deb.

### 6.2 Web (`apps/web`)

| Area | Implementation | Notes |
|---|---|---|
| Engine | `engine-ts` in a Web Worker | One worker per document kind or per document; the main thread only draws |
| Open | File System Access API, `<input type=file>`, drag-drop, PWA File Handling | Files never uploaded; read in the page |
| Fonts | Bundled OFL pack only | Browsers do not expose system font files |
| Size limits | Lower defaults (decided in spike T2) | Show a clear message when exceeded |
| Entry points | PWA install, File Handling | |

### 6.3 Mobile (`apps/mobile`)

**Status (ADR 0011, 2026-11-13):** React Native 0.88.1 (new architecture, Hermes). The engine host (`apps/mobile/src/engine/host.ts`) is the desktop
host with the device behind `HostIo`; it runs on the UI's JavaScript thread behind a `Transport` and a supervisor (restart with back-off).
Candidate A (`react-native-bare-kit`) was dropped (it needs `bare-stow` linking and a second JS engine); candidate B (a second Hermes
runtime, `react-native-worklets` Bundle Mode) is unmeasured. **Spike T1 on devices is open.** The UI is `@viewdocs/ui-native` (Skia bitmaps
and sheet grid, Gesture Handler pinch). End-to-end: Detox on the iOS simulator (ADR 0028).

- UI in React Native with `@viewdocs/ui-native`; page list/pager with pinch zoom; Skia grid painter for sheets.
- Engine: `engine-ts` on a **background JavaScript runtime** so layout never blocks the UI thread (for example a
  second Hermes runtime through a worklet/worker library). **Open risk (spike T1):** which library gives a
  background runtime in the bare workflow, how bytes cross into it, and how fast Hermes (no JIT on iOS) lays out and
  renders. Fallback if no background runtime is viable: run on the JS thread in small time-sliced steps with
  tighter limits.
- Memory is the constraint: small bitmap cache, tile rendering at high zoom, thumbnails at low scale, lower file
  limits.
- Entry points: open-in / share intent (Android), share extension and Files integration (iOS).
- **Toolchain: bare React Native, no Expo.** `apps/mobile` is a plain React Native app with committed native projects
  (`ios/`, `android/`), Metro, CocoaPods and Gradle. Native integration (the engine module, share extension, intent
  filters, file-type registration, signing) is configured directly in Xcode and Gradle files, not through config
  plugins. Libraries are chosen for bare-workflow support (document picker, clipboard, print, MMKV, Skia). The React
  Native version and architecture (new architecture/JSI) are fixed by ADR 0011 after spike T1. Metro needs the
  monorepo settings that go with `node-linker=hoisted` (watch folders, `unstable_enableSymlinks`-style options as
  the chosen version requires).

### 6.4 CLI (`apps/cli`)

`viewdocs render <file> --page N --scale S -o out.png`, `viewdocs text <file>`, `viewdocs info <file>`,
`viewdocs corpus <dir>` (render everything, compare with goldens). It is the cheapest end-to-end harness for engine
changes and CI.

### 6.5 Shared UI (`@viewdocs/ui-dom` and `@viewdocs/ui-native`)

| Screen / component | Source of behaviour | Implementation note |
|---|---|---|
| App shell, tabs/windows, start screen with recents | — | Menu model from capabilities |
| Paged viewer (Word, Slides) | `$WORDCRAFT` canvas/scroll patterns | Virtualised list of page frames; bitmaps drawn on canvas; overlay layer for selection, search hits, links |
| Text layer | Engine `textRuns` | Positioned, transparent DOM spans (web/desktop) for selection, find-in-page and screen readers |
| Thumbnail strip | `render` at low scale | Lazy, cancelable |
| Outline pane | `OutlineService` | Headings / slides / sheets |
| Sheet viewer | `$GRIDCRAFT` grid rules | Canvas painter (`ui-dom`) or Skia painter (`ui-native`) driven by core `features/grid-view` |
| Slide-show screen, presenter view | `$DECKCRAFT anim` | Full-screen canvas; bitmaps from `SlideShow.frame(t)`; media via `MediaHost` |
| Dialogs: password, warnings, external-link confirm, large file | `ViewInteraction` | Thin dialogs answering the interaction requests |
| Search bar, status bar, zoom controls | — | Capability-driven |

Implementation status of this table: every row exists in `packages/ui-dom` (`components/`, `viewers/`, `screens/`) and is
shown in `apps/desktop`; the presenter view and print are not built (`plan/desktop-app-plan.md` §4).

### 6.6 VS Code extension (`apps/vscode`)

**Doc View** (extension id `DocView`) opens Word, Excel, PowerPoint, PDF, VectorCraft and design files in an editor tab. It is view-only:
the editor is a `CustomReadonlyEditorProvider`, the host reads bytes with `workspace.fs` and never writes. Decision: ADR 0029. Rules:
[`convention.md` §22](convention.md). Plan: [`plan/vscode-extension-plan.md`](plan/vscode-extension-plan.md).

```
VS Code window
  Editor tab "budget.xlsx"  ── custom editor "docViewer.document" ── webview (ui-dom, embedded shell)
  Editor tab "deck.pptx"    ── another webview, another session
  Command palette · Explorer and editor-title menus · keybindings · Output "Doc View" (redacted)
        ▲ vscode API                                  ▲ webview.postMessage (protocol frames + control messages)
Extension host (Node, shared with every extension)       apps/vscode/src/host, extension.ts
  ExtensionHost: composition root          DocViewerEditorProvider + SessionRegistry (one session per tab)
  EngineSupervisor: lazy start, restart policy, watchdog, idle stop, memory policy
  SessionRelay: protocol frames webview ⇄ worker, opaque (never decoded here)
  FileGateway: workspace.fs stat/readFile (any scheme), size-checked first, file watchers, tokens per session
        │ worker_threads MessagePort (structured clone, ArrayBuffer transfer)
Engine worker (resourceLimits heap cap)                  apps/vscode/src/engine
  createTsEngine + font pack once · per session: createViewer → maskViewer → serveViewer
  HostFileSource (bytes from the host) · clipboard, link and log requests go back to the host as messages
        @viewdocs/core · @viewdocs/engine-ts · @viewdocs/node · @viewdocs/protocol
```

- **Why a worker.** The extension host thread belongs to every extension; a long parse there freezes them all. The worker gives a heap cap
  (`docViewer.engine.memoryLimitMb`), `terminate()` for a hang, and `error`/`exit` events for a crash. Hostile bytes never run on the host thread.
- **Sessions.** Each tab is its own core `ViewerService` in the one worker, sharing the engine, the font pack and the settings store, so a password
  dialog or a failure never reaches another tab. Closing the tab closes the session.
- **One channel.** The webview and the worker speak the protocol of §4; the host only relays frames and carries a small closed set of control
  messages (`ready`, `theme`, `command`, …). Files are tokens to the webview; it never sees a path or URI.
- **Shell.** ui-dom's `ViewerRoot` runs in an *embedded* shell (additive `HostBridge` fields: no home, tabs, open button or drop zone; theme, commands,
  restored page and host-owned keys come from the host). VS Code owns the window: tabs, splits, Open With, recents, remote, settings, logs.
- **Lifecycle.** The worker starts on the first open, restarts with back-off after a crash (0, 500, 2000 ms; four exits in a minute stop it with a
  Restart button), is terminated when it stops answering pings for `hangTimeoutSeconds`, gives memory back when tabs are hidden or the window
  loses focus, and stops after `idleStopSeconds` with no session. The extension declares `extensionKind ["ui", "workspace"]`, untrusted and virtual
  workspace support.
- **Not here:** printing, export, telemetry, any network access. Opening in VS Code for the Web (a browser extension host with a Web Worker) is a
  deferred spike (plan VS6).

---

## 7. Runtime flows

Services are shared across apps. Flows show desktop; web and mobile differ in adapters.

### 7.1 Open a document

```mermaid
sequenceDiagram
  participant UI as UI (renderer)
  participant DS as DocumentService
  participant FS as FileSource
  participant DE as DocumentEngine (utility process)
  participant VI as ViewInteraction
  UI->>DS: open(file)
  DS->>FS: read(file) (read-only)
  DS->>DS: size check against OpenLimits → confirmLargeFile if over soft limit
  DS->>DS: detectKind(head, name) → route or early "unsupported" error
  DS->>DE: open({bytes, name, limits})
  alt needs password
    DE-->>DS: NeedsPasswordError
    DS->>VI: requestPassword
    VI-->>DS: password | cancel
    DS->>DE: open({..., password})
  end
  DE-->>DS: handle (info, warnings, missingFonts)
  DS->>VI: showWarnings (once, if any)
  DS-->>UI: documentOpened(id, kind, info)
```

Steps: **1.** read bytes (never a write handle); **2.** reject over the hard size limit; **3.** TS detection routes
to the right engine module and shows early errors for unsupported kinds (legacy `.ppt`, encrypted `.pptx`);
**4.** engine open inside the isolated process with time and memory limits; **5.** password retry loop (bounded
attempts, password in memory only); **6.** register result, show warnings once; **7.** the view requests the first
page/slide/window.

### 7.2 Render pipeline (Word and Slides)

1. `ViewService` reports the viewport (scroll offset, size, zoom, device pixel ratio).
2. `features/paged-view` computes the **visible page range**; `features/render-plan` turns it into requests
   ordered by priority (visible → one neighbour each side → thumbnails) and a **cancel set** for pages that scrolled
   away.
3. `RenderService` checks the LRU cache (key: document id, page, **exact scale**, tile, view-settings hash); a miss
   becomes `handle.render(...)` with an `AbortSignal`, at exactly the scale asked for (see "Pixel-exact display" below).
4. The bitmap is stored (byte budget enforced; least-recently-used evicted) and an event `pageReady` fires.
5. The UI draws it; the overlay layer draws selection, search hits and link regions from engine geometry.

**Pixel-exact display.** A bitmap that is not shown 1:1 on device pixels is resampled by the browser, and that smears text and thin
lines even for a 1 % mismatch (measured: the share of fully dark text pixels was 29 % with arbitrary ratios and about 50 % at exactly 1:1).
So the invariant is: every bitmap on screen has as many pixels as the device pixels it covers and sits on a device pixel boundary.
`planBitmap` (core, `paged-view/coordinates`) gives a page's whole-pixel size and the scale that makes the engine return exactly it (the
engines round up, `bitmapSize`, so the same rounding predicts them); `layoutPages` takes the device pixel ratio and lays pages out in
those sizes with positions snapped; `PageFrame`, tiles, thumbnails, the slide show frame and the sheet canvas draw each bitmap at its
own pixel size divided by the ratio. During a zoom the previous bitmap is stretched to the page box and the exact one is requested once
the zoom has been still for ~90 ms (`useSettled`). Thumbnails are requested at their on-screen width in device pixels, not at a fixed
small scale. In the engine, pictures drawn smaller than they are are box-filtered by whole factors before the final bilinear step
(`raster/reduce`), axis-aligned plain boxes and rules are filled on whole pixels, and upright text runs have their baseline moved onto a
pixel row. `[F-DESK-180]` to `[F-DESK-183]` check all of it at 1x and 2x.

At high zoom, `renderArea` tiles for the visible rectangle replace whole-page bitmaps. Layout of a Word document is
done by the engine on first use (all pages at once, as the reference `layout()` does); first-layout time on a large
document is a budgeted metric (§11), measured in spike T2. Incremental layout is the planned lever if the budget is
missed.

### 7.3 Sheet pipeline

1. `features/grid-view` converts scroll offset and viewport to a **cell window** plus a prefetch margin (prefix sums
   over `geometry`).
2. `SheetService` fetches missing bands with `handle.window(...)` (never whole sheets: a sheet may address 17 billion
   cells), caches them, and exposes them synchronously to the painter.
3. The painter (canvas or Skia) draws fills, borders, text with overflow rules, conditional formats, sparklines;
   charts are drawn from the engine's drawing primitives; images from bytes.
4. Selection and copy-as-TSV are computed in core from the cached window.
5. Recalculation is **off by default**: cached values from the file are shown; the user may request it
   (capability-gated).

### 7.4 Slide show

`SlideShowService.start(from)` → engine `show.start` → each step `show.next()` returns the frame description (new
bitmap or composited transition frame) → the screen draws it; auto-advance timers and media cues are driven from the
engine's timeline; hidden slides skipped per show settings; Esc exits. Presenter view adds notes text and the next
slide bitmap.

### 7.5 Links

`LinkService.activate(link)` → `formats/links` classifies: internal anchor (navigate within the document), `http(s)`
and `mailto` (confirm unless the user chose "don't ask for this document", then `LinkLauncher`), anything else is
**blocked** with a message. External relationships inside the file (linked images, external workbook links) are
**never fetched**.

### 7.6 Reload and file watching

On a change notification (desktop), `DocumentService` offers a reload; reload re-reads the bytes, opens a new
handle, keeps the view state where possible (same page/zoom) and disposes the old handle.

---

## 8. Extensibility

- **The engine is replaceable** behind `DocumentEngine`, and modules inside it are replaceable behind their own
  boundaries (for example a WASM rasteriser or `harfbuzzjs` shaping, each by ADR). A replacement only has to pass
  the contract suite and the goldens.
- **Format support is data** (`formats/support`); adding a format the engine already reads is a data and test change.
- **Fonts are a pack**; adding a family is a manifest row plus an attribution row.
- There is **no plugin API** in v1.

---

## 9. Compatibility contracts

### 9.1 Supported formats (Contract: read-only)

What `@viewdocs/engine-ts` reads (`TS_CAPABILITIES`); confirmed by corpus tests per spike S5.

| Kind | Read | Not supported |
|---|---|---|
| word | `.docx` `.docm` `.dotx` `.dotm`, legacy `.doc` `.dot`, `.rtf`, `.odt`, `.html`, `.md`, `.txt`; password-protected `.docx` (Agile, Standard) and `.doc` (XOR obfuscation, RC4, RC4 CryptoAPI) | `.pages`, `.wps`, `.tex`, Word 2003 XML and Flat OPC `.xml` (in the reference engine, not ported yet) |
| sheet | `.xlsx` `.xlsm` (macros ignored), `.xlsb`, `.ods`, legacy `.xls` (BIFF8), `.csv` `.tsv`; password-protected `.xlsx` (Agile, Standard) and `.xls` (RC4, RC4 CryptoAPI) | `.numbers`, pivot interactivity; `.xls` with XOR obfuscation |
| slides | `.pptx` `.ppsx` `.potx` | password-protected `.pptx`, legacy `.ppt`, `.odp` |

### 9.2 Contracts and fixtures

| Contract | Version marker | Core module | Fixture |
|---|---|---|---|
| `DocumentEngine` interface and message shapes | `engineApiVersion` (integer) | `interfaces/document-engine`, `domain/models` | `fixtures/engine-contract/` |
| Service protocol | `protocolVersion` | `@viewdocs/protocol` | client N ↔ host N tests |
| `settings.json` | `version` | `services/settings` | `fixtures/settings/` |
| Supported-format matrix | data version | `formats/support` | `fixtures/corpus/` per format |
| Golden renders | `engine-ts` commit recorded in the golden manifest | `testing/compare-images` | `fixtures/golden/` + tolerance in the manifest |
| Link policy, size limits | unit tests | `formats/links`, `formats/limits` | unit tests |

**Rules** (convention §14): readers accept every version; writers emit the current one; unknown fields are preserved.
The **corpus** contains only documents we may redistribute (created for the project or under a clear licence) with a
`MANIFEST.md` row each. Goldens are produced by `engine-ts` at a pinned commit (the **oracle** for regression).
Fidelity is checked separately against reference renders from Office or LibreOffice, with a recorded tolerance.

### 9.3 Never alter the source

No `write`, `save`, `export-to-source` or `lock` method exists in `FileSource` or `DocumentEngine`. Files are opened
read-only; the engine receives bytes, not a path. Printing and "export the view" (later) create new files elsewhere.

---

## 10. Security architecture

### 10.1 Trust boundaries

| Boundary | Untrusted input | Controls |
|---|---|---|
| The document file | Arbitrary bytes: zip bombs, deep XML, huge dimensions, crafted fonts and images, malformed OLE | Engine readers are bounded (zip entry/total sizes and ratio, XML depth, grid limits, pixel limits, sector-chain checks) and tested by the hostile corpus; **plus** `OpenLimits` (file size, time, memory), engine in an isolated worker/utility process, kill-and-restart on breach |
| Embedded content | Macros (VBA), OLE objects, external relationships, linked images/workbooks, scripts in HTML import | **Never executed, never fetched.** Macro parts are ignored; HTML input is rendered by the engine, never by a browser |
| Links | `javascript:`, `file:`, custom schemes, phishing | Scheme allow-list (`http`, `https`, `mailto`), confirmation, no auto-open |
| Renderer ↔ main (desktop) | Compromised renderer | `contextIsolation`, `sandbox`, no `nodeIntegration`, zod-validated IPC, CSP, no remote content in privileged windows |
| Embedded media | Media bytes from the file | Played by the platform's media stack inside the renderer sandbox; no network URLs; the user can disable autoplay |
| Passwords | Document passwords | In memory only, passed to the engine, cleared on close, never logged, never in settings or recents |
| Logs, crash reports | Leakage | Never log document text, file contents, full paths, passwords; `redact` before every sink |
| Engine code | Bugs reachable from crafted files (exceptions, runaway loops, huge allocations) | Memory-safe language; every loop and recursion over document structure is bounded; sizes are checked before allocation; only typed errors leave the engine (convention §11.6); a stuck engine is killed by the host's deadline |

### 10.2 Secrets

There are **no persistent secrets**. If a feature ever needs one (e.g. a future cloud source), it gets a
`SecureStore` interface by ADR.

---

## 11. Cross-cutting

- **Performance budgets (Proposed, verified in spikes T1/T2):** open to first page visible: < 1.5 s for a
  10-page, < 5 MB document on desktop; page switch (cached) < 16 ms; uncached page render < 150 ms at 1080p;
  scroll at 60 fps with only cached bitmaps drawn; sheet scroll draws from the band cache without engine calls on
  the hot path; memory: < 400 MB resident on desktop for a 200-page document, < 150 MB bitmap cache on mobile.
- **Cancellation:** every open, render, find and recalc takes an `AbortSignal`; scrolling away cancels pending
  renders; closing a document aborts everything for it.
- **Threading:** desktop main stays light; the engine runs in the utility process; the renderer only draws. Web:
  the engine in a Worker. Mobile: the engine on a background runtime, never the UI JS thread (spike T1).
- **Isolation and recovery:** an engine bug, hang or out-of-memory surfaces as `EngineError`/`TimeoutError` for
  that document; the engine process or worker is restarted; other documents are unaffected.
- **i18n:** `@viewdocs/i18n` catalogs (English source), ICU plurals; CI checks missing keys. Document text is never
  translated.
- **Theming:** `@viewdocs/tokens` → CSS variables (DOM) / theme object (RN); light and dark only (a new install takes the system's once, then the saved choice rules); dark paper inverts
  lightness in the engine renderer (reference: `RenderOptions.dark`) while pictures stay unchanged.
- **Accessibility:** a hidden **text layer** from engine `textRuns` gives selection, find-in-page and screen-reader
  access for rasterised pages; keyboard navigation for pages, slides and cells; ARIA roles for lists, tabs and the
  grid (`role=grid`, with the visible window mirrored); reduced-motion setting for slide transitions.
- **Observability:** log facade (console in dev, rotating file in release), per-document timeline (open, layout,
  first page, errors, durations), all redacted.

---

## 12. Repository layout, build & delivery

```
viewDocs/
├── CLAUDE.md  AGENTS.md
├── docs/                     architect.md · convention.md · research/ · plan/ · adr/ · testing/ · design/ · flow/ · review/ · issue/
├── apps/
│   ├── desktop/              Electron: src/main · src/preload · src/renderer · src/engine (utility) · build/
│   ├── web/                  Vite React SPA/PWA           [Phase 5]
│   ├── mobile/               bare React Native (ios/, android/)  [Phase 6: started; iOS simulator verified]
│   └── cli/                  Node CLI                     [Phase 7]
├── packages/
│   ├── core/  protocol/  react/  ui-dom/  ui-native/
│   ├── engine-ts/  node/
│   ├── fonts/  tokens/  i18n/
├── tools/                    viewdocs-dev, check-comments, check-trace, check-assets, clean; later gen-fixtures, golden-generator
└── package.json / pnpm-workspace.yaml / tsconfig.base.json / turbo.json / .dependency-cruiser.cjs / eslint.config.js
```

- **Workspace:** pnpm + Turborepo; ESM everywhere; TypeScript `strict`. The engine is built like every other package
  (`tsc -b`); there is no native or WASM build.
- **CI (Proposed order):**
  1. install → boundaries → typecheck → lint (incl. render rule and comments check) → trace and assets checks
  2. `core` and `engine-ts` unit + fixture tests on Node, then browser (Vitest browser mode), then Hermes (compat job)
  3. engine contract suite on the **corpus + hostile corpus** on Node, browser and Hermes, on ubuntu, macOS, Windows
  4. golden-image comparison (engine output vs goldens; later software rasteriser vs platform painters, ADR 0018)
  5. `ui-dom` component tests · 6. desktop E2E (Playwright-Electron) · 7. web E2E (Playwright)
  8. mobile unit + **Detox** (ADR 0028) · 9. i18n check · 10. packaging (signed on release tags)
- **Delivery:** desktop via electron-builder (NSIS + DMG + AppImage/deb) with electron-updater; web as a static PWA;
  mobile via TestFlight / Play internal.

---

## 13. Functional migration map (engine → core → platforms)

Legend: ✅ full · ◐ reduced · — not applicable. The authoritative per-platform scope is the §4.5 table.
"Reference" names the Rust code that defines the behaviour; "engine-ts module" names where the port lives
(`packages/engine-ts/src`, ADR 0018).

| Reference (Rust source) | engine-ts module | Core module / service | Desktop | Web | Mobile |
|---|---|---|---|---|---|
| Open dispatch, password flow (`$WORDCRAFT engine/io.rs`, `$GRIDCRAFT engine/io.rs`, `$DECKCRAFT engine/cmd/file.rs`) | `engine.ts`, `package/{opc,cfb,xml}`, `crypto/*` | `DocumentService`, `formats/detect-kind` | ✅ | ✅ | ✅ |
| Page layout (text wrap around floats, charts and SmartArt in documents) and rasterisation (`$WORDCRAFT layout`, `render`) | `word/{docx,layout,handle}`, `scene/*`, `raster/*`, `fonts/*`, `image/*` | `WordHandle` + `RenderService`, `features/paged-view`, `features/render-plan` | ✅ | ✅ | ◐ |
| Other Word inputs (`$WORDCRAFT docbin`, `formats`) | `formats/{doc,rtf,odt,html,markdown,text}` | same `WordHandle` | ✅ | ✅ | ✅ |
| PDF syntax, repair, filters and security (`$PDFCRAFT cos`, `filters`, `crypt`, `hayro-syntax`) | `pdf/{objects,parser,document,filters,ccitt,crypt}` | `DocumentService`, `formats/detect-kind` | ✅ | ✅ | ✅ |
| PDF page rendering: interpreter, fonts, colour, images, shadings, patterns (`$PDFCRAFT hayro-interpret`, `hayro`) | `pdf/{interp,page,display,font/*,colorspace,functions,image,shading,raster}` over `raster/canvas` | `PdfHandle` + `RenderService` (paged path shared with Word) | ✅ | ✅ | ◐ |
| PDF text runs, find, bookmarks and links (`$PDFCRAFT render/text`, `inspect`) | `pdf/{text,outline,handle}` | `SelectionService`, `OutlineService`, `features/paged-view` | ✅ | ✅ | ✅ |
| VectorCraft files, model and drawing: layers, groups, clips, appearance stacks, gradients, meshes, effects, live blends, repeats and envelopes, text (`$VECTORCRAFT format`, `doc`, `render`, `effects`) | `vector/{read,model,lower,gradient,mesh,effects,live,text,handle}` over `pdf/{display,raster}` and `raster/{canvas,blur}` | `VectorHandle` + `RenderService` (paged path shared with Word and PDF) | ✅ | ✅ | ◐ |
| FigCraft files, model and drawing: the stored scene of frames, shapes, vector networks, paints, strokes, shadows, blurs, masks, booleans, text (`$FIGCRAFT format`, `doc`, `render`, `text`) | `design/{read,model,shapes,paint,lower,text,handle}` over `pdf/{display,raster}` and `raster/{canvas,blur}` | `DesignHandle` + `RenderService` (paged path shared with Word, PDF and vector) | ✅ | ✅ | ◐ |
| Slide rendering, SmartArt drawings, shadows (`$DECKCRAFT render`, `model`, `text`) | `slides/{deck,render,shapes,theme}`, `chart/chart`, `scene/offset` | `SlidesHandle` + `RenderService` | ✅ | ✅ | ◐ |
| Slide show, animations, transitions (`$DECKCRAFT anim`) | `slides/{anim,handle}` (`show` controller, `frame(t)`) | `SlideShowService`, `features/slide-show` | ✅ | ✅ | ◐ |
| Slide media (`$DECKCRAFT media` replaced by platform players) | `slides/handle` `media()` | `MediaHost` | ✅ | ✅ | ✅ |
| Cell data, number formats, conditional formats (`$GRIDCRAFT numfmt`, `engine/display.rs`, `engine/cf.rs`) | `sheet/{xlsx,xlsb,xls,ods,csv,numfmt,cf,handle}` | `SheetHandle` + `SheetService` | ✅ | ✅ | ✅ |
| Grid painting rules (`$GRIDCRAFT ui-egui`, reference only) | — (data only) | `features/grid-view` + painters in UI packages | ✅ | ✅ | ✅ |
| Charts and sparklines (`$GRIDCRAFT chart` primitives) | `chart/chart`, `sheet/handle` `objects()` | `SheetHandle.objects` + `features/draw/svg` + painters | ✅ | ✅ | ✅ |
| Recalculation (`$GRIDCRAFT calc`, `functions`) | `sheet/formula/{ast,eval,functions,recalc,dates,value}` | `SheetService.recalc` (optional) | ✅ | ◐ | ◐ |
| Hit testing, selection, text (`$WORDCRAFT layout::hit`, `$DECKCRAFT text`) | `word/handle`, `slides/handle` (runs with glyph edges) | `SelectionService`, `features/selection` | ✅ | ✅ | ◐ |
| The viewer as one API for a UI (open, render, search, sheet windows, show, settings) | — | `ViewerApi`, `ViewerService`, `DialogQueue`, `createViewer` (`core/services`) | ✅ | ✅ | ✅ |
| Service RPC (requests, cancellation, pushed snapshots, validation) | — | `@viewdocs/protocol` | ✅ | ✅ | ✅ |
| Hooks: page and tile bitmaps, sheet windows, search, outline, show | — | `@viewdocs/react` | ✅ | ✅ | — |
| Screens and components of the design system, canvas grid painter, paged viewer, slide show | — | `@viewdocs/ui-dom` | ✅ | ✅ | — |
| Desktop shell: windows, dialogs, clipboard, links, launch and drop, engine process | — | `apps/desktop` | ✅ | — | — |
| Hybrid search across open documents, the command palette and list filters (`gitextension/docs/researchs/hybrid_search.md`, ADR 0025) | — (reads text through `textRuns`, `slideInfo`, `window`) | `features/search`, `IndexingService`, `HybridSearchService`, `ViewerApi.searchAll` | ✅ | ✅ | ✅ |
| Outline (`$WORDCRAFT layout::outline`, `$DECKCRAFT sections`) | `word/layout` headings, slide titles, sheet names | `OutlineService`, `features/outline` | ✅ | ✅ | ✅ |
| Font substitution and embedded fonts (`$WORDCRAFT fonts`, `$DECKCRAFT fonts`) | `fonts/{truetype,font-db}` | `FontService`, `@viewdocs/fonts` | ✅ | ◐ (pack only) | ◐ |
| Comments, tracked changes display (`$WORDCRAFT LayoutOptions`) | `word/layout` (markup, field codes, view modes, paper) | `ViewService` markup toggles | ✅ | ✅ | ✅ |
| PDF export (`$WORDCRAFT pdf`, `$DECKCRAFT pdf`, `$GRIDCRAFT pdf`) | not ported | `PrintService` (phase 7, optional) | ◐ | ◐ | ◐ |
| Editor, undo, commands, MCP, UI crates | **not ported** (view-only) | **Not ported** (view-only) | — | — | — |

Feature-level status (ids `F-WORD-*`, `F-SLIDES-*`, `F-SHEET-*`, `F-CORE-*`) is kept in
[`plan/full-implementation-study.md`](plan/full-implementation-study.md) §7; the PDF kind (`F-PDF-*`) in
[`plan/pdf-view-plan.md`](plan/pdf-view-plan.md); the vector kind (`F-VEC-*`) in [`plan/vector-view-plan.md`](plan/vector-view-plan.md); the design kind (`F-FIG-*`) in [`plan/design-view-plan.md`](plan/design-view-plan.md).

---

## 14. Architecture decisions

### 14.1 To be written as ADRs in Phase 0

| ADR | Decision |
|---|---|
| 0001 | Project licence and attribution of the MIT OR Apache-2.0 engines (**owner decision**) |
| 0002 | Monorepo `apps/*` + `packages/*` + `tools/*`; pnpm + Turborepo (Cargo removed by 0018) |
| 0003 | **All non-UI, non-engine functionality in `@viewdocs/core`**, layered `domain → formats → features → services → stores` |
| 0004 | Platform and engine differences are **data** (`PlatformCapabilities`, `EngineCapabilities`) |
| 0005 | The engine is reached only through `DocumentEngine`; interfaces + contract suites for every adapter |
| 0006 | Apps consume services through `@viewdocs/protocol`; renderer never touches Node, the engine or the OS |
| 0007 | ~~Engines are Rust, one module per document kind, three adapter packages~~ superseded by 0018 |
| 0008 | Word and Slides render to bitmaps in the engine; **Sheets are data drawn by TypeScript** (draw lists Proposed by 0018) |
| 0009 | View-only: no write API in any interface (§9.3) |
| 0010 | No persistent secrets; document passwords in memory only |
| 0011 | Desktop = Electron with the engine in a utility process; mobile = bare React Native (no Expo), engine on a background runtime |
| 0012 | Fonts: OFL metric-compatible pack, never proprietary fonts |
| 0013 | ~~Rust workspace rules~~ superseded by 0018 (engine rules are convention §11.6) |
| 0014 | ~~Vendoring the three engines~~ superseded by 0018 (reference revisions in `research/UPSTREAM.md`) |
| 0015 | Golden images from the engine oracle; tolerance policy |
| 0016 | ~~TypeScript engine as a temporary adapter~~ superseded by 0018 |
| 0017 | Developer CLI lives in `tools/viewdocs-dev` |
| 0018 | **TypeScript is the document engine** (`@viewdocs/engine-ts`); Rust engines are the read-only reference |
| 0020 | **Desktop process model:** services and engine in one utility process; protocol to the renderer; path-masking; new UI packages and dependencies |
| 0021 | **PDF is the fourth document kind:** a paged raster like Word (`ENGINE_API_VERSION` 1 → 2), drawn by the engine's own interpreter and rasteriser; view-only, hostile input |
| 0024 | **Figma `.fig` files open as designs:** a second input of the `design` kind (kiwi message, zstd and deflate chunks, stored outlines and glyph layouts, instances expanded from their mains); one new engine dependency, `fzstd`; no `ENGINE_API_VERSION` change |
| 0025 | **Hybrid search across open documents:** exact, lexical (BM25) and approximate (typo, prefix) signals fused by weighted RRF in `core`; in-memory index per open document, no persisted text, no semantic signal in v1; `ViewerApi` gains `prepareSearch`, `searchAll`, `suggest`, the find an anchor; `PROTOCOL_VERSION` 2 |
| 0026 | **No bitmap transport codec and no rasteriser pool (measured):** a run-length code costs about 75 % of the wire time it would save on text pages, and a worker pool draws a three-page burst 2.4 times faster in isolation but not faster in the app, where the transfer to the renderer is the critical path; the engine keeps drawing on its own thread, bitmaps stay a plain structured clone |
| 0011 | **Mobile platform and engine host:** React Native 0.88.1 (peer `react ^19.3` matches the workspace, no override), the host as a `HostIo`-parameterised composition root behind a `Transport`, a supervisor with back-off, Skia drawing 1:1, the font pack copied into the bundle at build time; the runtime choice (UI thread today, worker runtime later) waits for T1 on devices |
| 0028 | **Detox for mobile end-to-end tests** (the plan reserved 0026; 0026 and 0027 went to performance round 3): an E2E-build-only seam with a command overlay, desktop's fixtures, picker and browser doubles; Skia canvases proven by a bitmap probe; physical iPhones and the system picker stay manual |
| 0027 | **Memory release, ordered requests and `PROTOCOL_VERSION` 3:** `ViewerApi.releaseMemory("background" \| "suspend")`, a FIFO request server that applies cancels on arrival, `ServeOptions` (`onLoad`, `defer`), cache budgets per platform profile, `lateWarnings` in snapshots |
| 0023 | **Interface designs (FigCraft) are the sixth document kind:** one page per screen (`ENGINE_API_VERSION` 3 → 4); the file stores the editor's results, so the engine draws the stored scene through the shared display list (plus backdrop blur and boolean ops); view-only, hostile input |
| 0022 | **Vector art (VectorCraft) is the fifth document kind:** one page per artboard (`ENGINE_API_VERSION` 2 → 3), lowered to the PDF display list (plus shader paints and transparency groups); view-only, hostile input |

### 14.2 Pending

| Topic | Decided by |
|---|---|
| Product name and scope `@viewdocs/*` (working names) | Owner |
| Project licence | Owner (ADR 0001) |
| Complex-script shaping through `harfbuzzjs` (WASM) and Noto fonts | Owner (ADR 0019, **Proposed**) |
| How the engine gets a background runtime on React Native (bare workflow) and how fast Hermes runs it | Spike T1 (`plan/mobile-app-plan.md` MOB-01, then ADR 0011) |
| Memory and first-layout time limits per platform; file size caps | Spike T2 |
| Draw lists painted by the platform instead of engine bitmaps (`engineApiVersion` 2) | Spike T3 |
| Complex-script shaping library (`harfbuzzjs` or other) | ADR after the first right-to-left or Indic corpus file |
| CJK and extra font families in the pack | Spike S4 |
| Fidelity tolerance and the redistributable corpus | Spike S5 |
| Legacy `.ppt`/`.odp` and encrypted `.pptx` (not supported by the engine today) | Owner after v1 |
| Print / export-view format and phase | Owner |

### 14.3 Spikes (Phase 0)

| Spike | Question | Exit criterion |
|---|---|---|
| T1 | **Mobile runtime:** run `engine-ts` on a background JavaScript runtime in a bare React Native app on iOS and Android; move bytes in and bitmaps out without copies where possible | One page, one slide and one sheet window shown on both OSes; open and render times recorded on a mid-range device |
| T2 | **Performance and limits:** first-layout time, memory and render latency on large documents (200 pages, 50 MB deck, 1M-row CSV) on Node, a browser worker and Hermes | Budgets of §11 met or revised with data; limits recorded; hot paths profiled |
| T3 | **Draw lists:** paint the engine scene with Canvas2D and Skia; compare with the software rasteriser | Same pixels within tolerance on the corpus; speed and memory compared; decision recorded as an ADR 0008 amendment |
| S4 | **Fonts:** registration on every runtime; correct line breaks and page counts with Carlito/Caladea/Liberation; CJK choice | Same page count as the reference viewer on the corpus; licence rows complete |
| S5 | **Fidelity and oracle:** build the redistributable corpus, goldens and reference renders; define tolerance | Engine renders within tolerance of the references; hostile corpus never crashes or hangs on any runtime |

---

## 15. Risks

1. **Fidelity depends on porting effort.** The reference engines are alpha themselves (WordCraft ~60% of Word
   parity; DeckCraft ~55%; GridCraft ~75% by their own estimates), and the port covers a subset of them (feature
   status in `plan/`). Some files will render imperfectly.
2. **Speed in JavaScript** (spike T2), especially first layout of large Word documents and recalculation.
3. **Mobile** (spike T1): a background runtime in bare React Native and Hermes speed without a JIT on iOS.
4. **Fonts** (§4.7) change line breaks and page counts; web and mobile have no system fonts.
5. **Complex scripts** (Arabic, Indic) need a shaping library that is not chosen yet.
6. **Unsupported inputs** the market expects: encrypted `.pptx`, legacy `.ppt`.
7. **Drift from the reference:** upstream fixes are not picked up automatically; moving to a newer reference
   revision is a deliberate change (`research/UPSTREAM.md`).

---

## 16. Roadmap summary (details in [`plan/`](plan/))

| Phase | Deliverable | Platforms |
|---|---|---|
| 0 | Monorepo, boundaries, CI, ADRs, spikes T1–T3, S4, S5, corpus plan | — |
| 1 | `@viewdocs/core` foundations; `@viewdocs/engine-ts` for **Word**; developer CLI renders a docx to PNG (**done**) | all (tests on Node; browser and Hermes jobs next) |
| 2 | **Slides** and **Sheets** in `engine-ts` + core features (show, links, media, grid-view); contract suites for all three kinds (**done**; remaining features tracked in `plan/`) | all |
| 3 | Desktop app: shell, open/recent/associations, paged viewer, text layer, search, outline, thumbnails, sheet viewer, slide show | desktop |
| 4 | Hardening: hostile corpus, limits, recovery, accessibility, i18n | desktop |
| 4a | **PDF** as a fourth kind (ADR 0021): engine (`engine-ts/src/pdf`), core plumbing, `PdfScreen`, unit and end-to-end tests (**done**; known gaps in `plan/pdf-view-plan.md`) | desktop first, all through the shared paged path |
| 4b | **Vector art** as a fifth kind (ADR 0022): engine (`engine-ts/src/vector`), core plumbing, `VectorScreen`, unit and end-to-end tests (**done**; known gaps in `plan/vector-view-plan.md`) | desktop first, all through the shared paged path |
| 4c | **Interface design** as a sixth kind (ADR 0023): engine (`engine-ts/src/design`), core plumbing, `DesignScreen`, unit and end-to-end tests (**done**; known gaps in `plan/design-view-plan.md`) | desktop first, all through the shared paged path |
| 5 | Web (PWA) | web |
| 6 | Mobile: bare React Native app, `@viewdocs/ui-native`, engine on a background runtime, Detox end-to-end ([`plan/mobile-app-plan.md`](plan/mobile-app-plan.md), **planned**) | iOS, Android |
| 7 | Print/export view, CLI, optional recalc UI, packaging polish → **v1.0** | all |

---

## 17. Glossary

| Term | Meaning |
|---|---|
| Kind | `word`, `sheet` or `slides`: which engine and viewer handle a document |
| Engine | `@viewdocs/engine-ts`, the TypeScript port of WordCraft, DeckCraft and GridCraft behind `DocumentEngine` |
| Reference | The Rust engines in `docs/research/<engine>/` at the revisions in `research/UPSTREAM.md`; they define the behaviour the port follows |
| Handle | The engine object for one open document; disposed on close |
| Bitmap | Straight-alpha RGBA pixels produced by the engine for a page/slide/tile |
| Window (sheet) | A rectangular range of cells fetched for display |
| Capability table | Data describing what a platform or engine supports; the UI hides or disables features from it |
| Contract | A format or interface fixed externally or by ViewDocs that must be read/written identically |
| Contract suite | Shared tests every adapter must pass |
| Oracle | `engine-ts` at a pinned commit, used to produce golden images |
| Corpus | The redistributable set of test documents |
| `$WORDCRAFT`, `$DECKCRAFT`, `$GRIDCRAFT`, `$CRAFT_ANYTHING` | `docs/research/wordcraft`, `…/deckcraft`, `…/gridcraft`, `…/craft-anything` |
| `$SHAREX` | `/Users/tam/data/ai/shareX/docs`, the project this structure is adapted from |
