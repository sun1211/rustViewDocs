# Architecture: ViewDocs (native Rust desktop)

This file describes how the Rust rebuild of the ViewDocs desktop app is built and why. It uses the **same method as
the ShareX Rust rebuild** (`shareX_Rust/docs/architect.md`) and the GitExt Rust rebuild
(`gitextension/docs/plan/05-rust-migration/ARCHITECTURE.md`):

- one app process, plus one supervised engine process (§10);
- a pure Rust core (contracts, the document engine, libraries, kernel, features) that runs without any UI;
- feature modules that own their state and commands;
- OS access only through platform traits, each with a fake;
- an `egui` UI that draws from state and sends intents;
- unit, integration, engine-oracle and E2E tests, with E2E driving the real binary through a control channel.

How to run the plan is in [`README.md`](README.md) and [`WORKFLOW.md`](WORKFLOW.md), and the rules are in [`RULES.md`](RULES.md).

| Name | What | Where |
|---|---|---|
| **`$SRC`** | The Electron/TypeScript app being ported, release v1.0.0. Read-only. Its tests and its engine output hold the expected values | branch `main` @ `7ee47e8` (`git show 7ee47e8:<path>`; this branch also keeps `apps/` and `packages/` frozen) |
| **`$REF`** | The Rust reference engines that `$SRC` `engine-ts` was ported from (WordCraft, DeckCraft, GridCraft, PdfCraft, VectorCraft, FigCraft). Read-only | `docs/research/<engine>/` in the main checkout (git-ignored) at the revisions in `docs/research/UPSTREAM.md` |
| Target | One binary `viewdocs` built from a Cargo workspace on branch `rust_migrate` | macOS (arm64, x64), Windows 10+ (x64), Linux (x64; X11, Wayland best-effort) |
| **Later (TODO, not in this plan)** | `apps/mobile` + `packages/ui-native` (iOS, Android) and `apps/vscode` (Doc View) stay TypeScript on `main`, and so do the `packages/*` they import | README §6 |

**Markers:**

- **Contract** = fixed by `$SRC`: `settings.json`, the supported-format table, file associations, `data-testid` values,
  feature ids `[F-…]`, keyboard shortcuts, limits and their defaults. Change one only with the owner's OK.
- **Proposed** = the intended design. A P0 spike confirms it.

---

## 1. Goals and quality attributes

| Priority | Attribute | Meaning for ViewDocs | Achieved by |
|---|---|---|---|
| 1 | **Safe with hostile files** | A malformed or malicious document never crashes the app, hangs it, exhausts memory, reaches the network or runs code | Engine in a supervised child process with deadlines (§10); bounded readers; no `unsafe`, no panics, checked arithmetic in engine crates (§12); fuzzing (P10) |
| 2 | **Never alter the user's file** | No write path to the source exists | No write method in `FileSource` or `DocumentEngine`; read-only open; the engine gets bytes, never a path |
| 3 | **Fidelity = `$SRC`** | Every page, slide, sheet window, text run, outline and find hit is what `$SRC` v1.0 shows | The engine port is checked against the **oracle**: `$SRC` engine output exported for the whole corpus (§17.3) |
| 4 | **Privacy** | Document content never leaves the device; no telemetry; no accounts | No network trait except `LinkLauncher`; redaction in logs; passwords in memory only |
| 5 | **Functional parity** | Everything the v1.0 desktop app does: 6 document kinds, home, tabs, paged viewer, sheet grid, slides + show, find, hybrid search palette, dialogs, notifications, responsive layouts, shortcuts | Migration map (Appendix B); every `$SRC` test ported; every `[F-…]` id traced (§17.2) |
| 6 | **Responsiveness** | First page < 1.5 s (10-page, < 5 MB); cached page switch < 16 ms; uncached render < 150 ms at 1080p; 60 fps scroll | Render jobs with priority and cancel; LRU texture cache; sheet band cache (§16) |
| 7 | **Pixel-exact display** | Every bitmap on screen has as many pixels as the device pixels it covers, on a device-pixel boundary, at 1×, 2× and fractional scales | `planBitmap` rule of `$SRC` ported to `libs/paged-view`; texture painter in `ui-kit` (§9.3) |
| 8 | **Compatibility** | v2 reads and writes v1's `settings.json` in place | Contract codec that keeps unknown keys (§13) |
| 9 | **Testability** | Every behaviour testable without a window; the real app testable end to end | Test kernel, fake platform, in-process engine, control channel (§17) |
| 10 | **Portability** | Same behaviour on 3 OSes | OS code only in `crates/platform`; per-OS differences as data |

## 2. Architectural principles

| # | Principle | Consequence for ViewDocs |
|---|---|---|
| P1 | **Everything is a command** | Every toolbar button, menu item, shortcut (`$SRC` `ui-dom/logic/keys.ts`), palette entry, drop, launch argument and test step runs a command id |
| P2 | **One write path** | Only commands change state. Engine results, file-changed events, power events, timer ticks and second-instance arguments arrive through the inbox as commands |
| P3 | **The engine only through `DocumentEngine`** | Parsing, layout and rasterising happen only in `engine/*` crates. Features call the `DocumentEngine` trait. Only `apps/viewdocs`, `tools/vd-dev` and tests construct an engine |
| P4 | **Bytes, never paths** | `FileSource` reads bytes; the engine (and the engine process) never sees a path. Nothing can write to the source |
| P5 | **Engine isolated** | The app talks to the engine in a child process (`viewdocs --engine-host`); a crash, hang or out-of-memory fails only its documents, and the supervisor restarts it with the `$SRC` policy |
| P6 | **Features are independent** | `documents` does not call `render`; it emits `DocumentOpened`, and `render` plans the first pages |
| P7 | **No blocking on the UI thread** | File reads, engine calls, indexing and settings writes run as jobs. The UI draws the last committed state and cached textures |
| P8 | **Draw from state, never change state while drawing** | Every frame draws from one read view and pushes intents |
| P9 | **Core has no UI dependency** | Contracts, engine, libraries, kernel and features run headless (tests, `vd-dev`) |
| P10 | **Documents are hostile input** | Every size, count, coordinate and string from a document is validated and limited before use (§12) |
| P11 | **Parity first** | Build what `$SRC` does. A difference needs an approved row in `README.md` §4 |

## 3. System context

```
                    ┌──────────────────────────────────────┐
 User ─────────────►│               viewdocs               │◄── OS: window, menu bar (muda), file dialogs, drag and drop,
 (mouse, keyboard,  │     app process (UI + core)          │    clipboard, default browser, open-file / second launch,
  drops, launch     │                                      │    power events (suspend, lock, idle), system theme,
  arguments)        │  supervises ──► viewdocs             │    system fonts, file associations
                    │                --engine-host         │
 Test runner ──────►│  control channel (e2e builds only)   │     (child process: the document engine; bytes in,
 (localhost TCP)    └──────────────────────────────────────┘      bitmaps and data out; no file, network or window)
```

There is no backend, no network use except opening a link in the default browser after confirmation, and no
telemetry. `$SRC` desktop has no update check, so neither does v2.

## 4. Building blocks

```
┌──────────────────────────────── ENTRY POINTS (L5) ─────────────────────────────────────────────────┐
│ apps/viewdocs (binary `viewdocs`): composition root · `--engine-host` mode · single instance         │
│ tools/vd-dev (binary `vd-dev`): developer CLI (info, text, png, sheet, find), in-process engine      │
└──────┬─────────────────────────────────────────────────────────────────────────┬────────────────────┘
       │ intents                                                                  │ control (e2e builds)
┌──────▼──────────────────────────────────────┐                     ┌────────────▼───────────┐
│ UI LAYER (L4)  shell · ui-kit · feature UIs  │                     │ crates/control         │
│ (one window: tabs, top bar, sidebar, viewer, │                     └────────────┬───────────┘
│  status bar, dialogs, notifications, palette)│                                  │
└──────┬───────────────────────────────────────┘                                  │
       │ intents / read view                                                      │
┌──────▼──────────────────────────────────────────────────────────────────────────▼─────────────────┐
│ KERNEL (L2) dispatcher · registry · store · jobs · inbox · scheduler · event bus · effects ·      │
│             policy · contributions · i18n                                                         │
└──────┬─────────────────────────────────────┬─────────────────────────┬───────────────────────────┘
       │ install / run commands              │ effects                 │ jobs
┌──────▼───────────────────────────────┐ ┌───▼───────────────────┐ ┌───▼─────────────────────────┐
│ FEATURES (L3; UI part L4)            │ │ PLATFORM (L1)         │ │ Io pool: file reads, engine │
│ core: settings, recents, interaction,│ │ traits + native impls │ │  calls (IPC), settings      │
│  notifications                       │ │ per OS + fakes;       │ │ Cpu pool: search index,     │
│ domain: engine, documents, render,   │ │ EngineHost (spawns    │ │  ranking, sheet bands       │
│  view, sheet, selection, find,       │ │ the engine process)   │ └─────────────────────────────┘
│  search, outline, links, slide-show  │ └───────────────────────┘
└──────┬───────────────────────────────┘
       │ pure calls / DocumentEngine trait
┌──────▼──────────────────────────────────────────────┐ ┌──────────────────────────────────────────────┐
│ LIBRARIES (L1): doc-rules, formats, paged-view,     │ │ ENGINE (L1): engine-base · engine-office ·   │
│ grid-view, search, viewer-model, redact, ipc        │ │ engine-pdf · engine-vector · engine-design · │
└─────────────────────────────────────────────────────┘ │ engine (detect, dispatch, capabilities)      │
 CONTRACTS (L0): DocumentEngine + handle traits,          └──────────────────────────────────────────────┘
 domain models, units, Bitmap, typed errors, ids, Origin, CancelToken, Deadline, command ids
```

| Block | Responsibility | Must never |
|---|---|---|
| **apps/viewdocs** | Composition root: logging, data folder, single instance, platform, kernel, features, shell, control channel (e2e build), first frame. `--engine-host` mode runs `engine/vd-engine` behind `libs/ipc` on stdin/stdout | contain behaviour |
| **tools/vd-dev** | Port of `$SRC` `tools/viewdocs-dev`; also writes the Rust side of the oracle comparison | ship in an installer |
| **Control channel** | Test-only: run commands, inspect state and UI, inject input and drops, read pixels, drive fakes | exist in release builds |
| **Shell** | Window, menu bar (`muda`), shortcut dispatch from the keymap, modal stack, notification area, drop handling, full screen, responsive breakpoints (1200 / 768 px), theme | change state while drawing |
| **UI kit** | Widgets with `$SRC` test ids and AccessKit roles; tokens (from `@viewdocs/tokens`); icons; Inter UI font; the **pixel-exact texture painter** | know any feature |
| **Feature UI** | A feature's screens, panels, dialogs, menu and palette contributions | change state directly; call the engine or do I/O |
| **Kernel** | Dispatcher, store, jobs, inbox, scheduler, event bus, effects, policy, contributions | contain document or engine logic |
| **Features** | Behaviour with state, one per `$SRC` service area (Appendix B) | reference another feature |
| **Libraries** | Pure ports of `$SRC` `core` domain/formats/features and `protocol` | depend on kernel, features, platform or UI |
| **Engine** | Pure port of `$SRC` `packages/engine-ts`: bytes in, bitmaps/text/data out | do I/O, read the clock, spawn threads, panic, or use `unsafe` |
| **Platform** | OS services behind traits, native implementations per OS, fakes that record calls | make product decisions |
| **Contracts** | The `DocumentEngine` contract, shared models and ids | contain logic |

## 5. Dependency rules

### 5.1 Layers

| Level | Crates | May depend on |
|---|---|---|
| L0 | `crates/contracts` (`vd-contracts`) | `serde`, `thiserror`, std |
| L1 | `engine/*` (`vd-engine-*`), `libs/*` (`vd-<name>`), `crates/platform` (`vd-platform`) | L0; each only the crates of its row in §5.3 / §5.4 |
| L2 | `crates/kernel` (`vd-kernel`) | L0, platform traits |
| L3 | `features/core/*`, `features/domain/*` (behaviour part, `vd-feature-<name>`) | L0, L1 libraries, L2, the `DocumentEngine` trait (never an engine crate) |
| L4 | `crates/ui-kit`, `crates/shell`, feature `ui` modules, `crates/control` | L0–L3, `egui`/`eframe` |
| L5 | `apps/viewdocs`, `tools/vd-dev` | everything |
| test | `crates/test-support`, `crates/e2e-client` | anything (dev-dependency only) |

### 5.2 Rules (checked by `cargo xtask layers` in CI)

| Rule | Purpose |
|---|---|
| L0–L3 never depend on `egui`, `eframe`, `winit`, `wgpu`, `muda`, `rfd`, `arboard` | headless core |
| Only `apps/*`, `tools/*` and tests depend on `vd-engine` (the concrete engine) | P3 |
| Engine crates depend on nothing but L0, `doc-rules`, `formats` (only `vd-engine`), each other along §5.4, and the approved pure crates of SD5 | pure, portable, fuzzable. `$SRC` `engine-ts` imports these same helpers from `@viewdocs/core` |
| A feature crate's `ui` module sits behind its cargo feature `ui`; only `apps/viewdocs` turns it on | the behaviour part builds and tests without `egui` |
| Engine crates: `#![forbid(unsafe_code)]`; clippy `indexing_slicing`, `arithmetic_side_effects`, `unwrap_used`, `expect_used`, `panic` = deny | hostile input (§12) |
| A feature never depends on another feature crate | independence |
| `std::process`, `std::fs`, `std::net`, `notify`, `windows`, `objc2`, `nix`, `#[cfg(target_os)]` and `unsafe` appear only in `crates/platform` and `apps/viewdocs` | one place for OS code |
| Feature `ui` modules never call the platform except `Dialogs` (open file picker) | UI draws and sends intents |

Features interact only through: **command by id** (`ctx.enqueue("render.plan", params)`), **events**
(`DocumentOpened`, `DocumentClosed`, `ViewChanged`, `SettingsChanged`, `EngineRestarted`, `MemoryRelease`), **shared
slices** (`OpenDocuments`, `ViewSettings`, `EngineStatus`, `Capabilities`) and **library calls**.

### 5.3 Library graph (ports of `$SRC` `packages/core`, `packages/protocol`)

| Library | Ports (`$SRC` `packages/core/src/…` unless named) | May depend on |
|---|---|---|
| `doc-rules` | the helpers the engine and the app share: `features/selection` (geometry, position, text), `findInText` (`features/search/query.ts`), A1 addresses and sheet limits (`features/grid-view/labels.ts`), `LruCache` (`features/render-plan`), `buildOutlineTree` (`features/outline`) | — |
| `formats` | `formats/{detect-kind,support,limits,links}`, `domain/rules` | — |
| `paged-view` | `features/{paged-view,render-plan,draw}` (layout modes, fit, visible range, `planBitmap`, tile plan, priorities, cache keys) | `doc-rules`, `formats` |
| `grid-view` | `features/grid-view` (prefix sums, visible window, frozen panes, merges, header labels, overflow, `#####`, hit test, selection, copy as TSV) | `doc-rules` |
| `search` | `features/search` (tokenizer, query parser, BM25, typo/prefix, weighted RRF, chunking, snippets, `HybridIndex`, list ranking) | `doc-rules` |
| `viewer-model` | `features/{outline,links,slide-show,view-settings,recents,capabilities,tabs,notifications,messages,host-policy,viewer-ui}`; the keymap and pure logic of `ui-dom/src/logic/*` (keys, more-items, palette, format, goto, pager) | `doc-rules`, `formats`, `paged-view`, `grid-view`, `search` |
| `redact` | `log/*` | — |
| `ipc` | `packages/protocol` frames (versioned, request/response/cancel/push, binary payload), requests in order with cancels applied on arrival (ADR 0027), the engine-host message set | — |

### 5.4 Engine graph (ports of `$SRC` `packages/engine-ts/src`)

| Crate | Ports | Lines (TS) | May depend on |
|---|---|---|---|
| `engine-base` | `package/{xml,opc,cfb}`, `crypto/*`, `image/*` (PNG, JPEG baseline + progressive + reduced, GIF, BMP, metafiles), `fonts/*` (TrueType, font db, substitution, measurement, bidi), `raster/*`, `scene/*`, `color.ts`, `js` (number and string helpers) | 5,621 | `doc-rules`, SD5 crates |
| `engine-office` | `word/*`, `formats/*` (doc, rtf, odt, html, md, txt), `slides/*`, `sheet/*` (+ `formula/*`), `chart/*`. One crate because these folders import each other in `$SRC` | 12,535 | `engine-base` |
| `engine-pdf` | `pdf/*` (syntax, repair, filters, CCITT, security, interpreter, fonts, colour, images, shadings, text, outline, display list, rasteriser) | 7,446 | `engine-base` |
| `engine-vector` | `vector/*` | 2,582 | `engine-base`, `engine-pdf` (display list) |
| `engine-design` | `design/*` (+ `figma/`) | 2,651 | `engine-base`, `engine-pdf`, `engine-vector`, `ruzstd` |
| `engine` | `engine.ts`, `index.ts`: `RustEngine` implements `DocumentEngine`: detect, open dispatch (OLE → decrypt or legacy; text formats; ZIP), `EngineCapabilities` (`TS_CAPABILITIES`), font registration. Built in P2-01 with one dispatch arm; each reader step adds its own | 173 | all engine crates, `formats` |

Layering rule of `$SRC` (convention §11.6.7) holds at compile time: `engine-base` cannot import a kind.

## 6. State model

```
Store
├─ version                          increments on every commit
├─ app slices
│   ├─ settings: ViewSettings (shared; theme, zoom, layout, paper, markup, field codes, gridlines, formulas,
│   │            sidebar, status bar)                       ├─ recents: RecentFiles (shared, five shown)
│   ├─ interaction: dialog queue (password, large file, link confirm, font notice, warnings, properties, shortcuts)
│   ├─ notifications: toasts + banners                     ├─ engine: EngineStatus (shared: starting, ready,
│   ├─ capabilities: PlatformCapabilities + EngineCapabilities (shared)      restarting n/3, stopped)
│   └─ search: hybrid index state per document, palette query, results
├─ documents (one per open file; the ViewDocs counterpart of ShareX "documents", read-only, no undo)
│   └─ Document {doc_id, source token, name, kind, info, warnings, missing fonts, status, changed-on-disk}
│       ├─ view: zoom, layout, paper, scroll anchor, current page/slide/sheet, viewport, device pixel ratio
│       ├─ render: cache index (keys → texture ids, bytes), pending requests, tile plan     (bounded: byte budget)
│       ├─ sheet: geometry, band cache, selection, cell info                               (bounded: maxCellWindow)
│       ├─ selection: from/to Pos, rectangles          ├─ find: query, options, hits, current
│       ├─ outline: tree, expanded, filter             └─ show: slide-show state, step, timers
└─ tabs: order, active doc id
```

| Concept | Rule |
|---|---|
| Slice | Owned by one feature; only its commands write it |
| Document | Created by `documents.open`, dropped by `documents.close`, which disposes the engine handle and drops textures |
| Shared slice | Type declared in contracts; anyone reads it, and only the owner writes it |
| View state | Hover, popover open, typed text in a field, scroll inertia: in the UI layer. Preferences go through `settings` as `$SRC` `updateView` does; per-document state (zoom, page, selection) stays in the document |
| Large data | Bitmaps live as GPU textures plus an `Arc<[u8]>` copy only while needed; never copied per frame. Paths never enter the read view (`source token` only) |

## 7. Interfaces

### 7.1 Rust API skeleton (Proposed; P1-01 makes it compile, later steps may add methods)

```rust
// ── crates/contracts (L0) ─────────────────────────────────────────────────────────────────
pub const ENGINE_API_VERSION: u32 = 4;                // Contract, from $SRC core/interfaces/document-engine.ts
pub enum DocumentKind { Word, Sheet, Slides, Pdf, Vector, Design }
pub struct Bitmap { pub width: u32, pub height: u32, pub rgba: Arc<[u8]> }       // straight alpha, as $SRC
pub struct SizePt(f64, f64); pub struct PointPt(f64, f64); pub struct RectPt { … }   // units in names (§2.3 of RULES)
#[derive(Clone, Default)] pub struct CancelToken(Arc<AtomicBool>);
pub struct Deadline(Instant);                           // passed in; the engine never reads the clock itself
pub enum EngineError { CorruptDocument(Detail), Limit(LimitKind), UnsupportedFormat(Detail),
                       NeedsPassword, WrongPassword, Cancelled, Timeout, Crashed }

/// The only door to document parsing. Implemented by vd-engine (RustEngine, in-process)
/// and by vd-feature-engine (RemoteEngine, over libs/ipc to the engine process).
pub trait DocumentEngine: Send + Sync {
    fn api_version(&self) -> u32;
    fn capabilities(&self) -> &EngineCapabilities;
    fn detect(&self, head: &[u8], name: &str) -> Option<EngineDetection>;
    fn open(&self, req: EngineOpenRequest, cancel: &CancelToken) -> Result<EngineDocument, EngineError>;
    fn register_fonts(&self, fonts: &[FontFile]) -> Result<(), EngineError>;
}
pub struct EngineOpenRequest { pub name: String, pub bytes: Arc<[u8]>, pub password: Option<Secret>,
                               pub limits: OpenLimits, pub today: CivilDateTime }   // TODAY(), NOW(): the engine reads no clock
pub enum EngineDocument { Word(Box<dyn WordHandle>), Pdf(..), Vector(..), Design(..), Slides(..), Sheet(..) }
pub trait PagedHandle {                                 // Word, Pdf, Vector, Design share the paged shape
    fn page_count(&self) -> u32;  fn page_size(&self, i: u32) -> SizePt;
    fn render(&self, r: &PageRenderRequest, c: &CancelToken) -> Result<Bitmap, EngineError>;
    fn render_area(&self, r: &AreaRenderRequest, c: &CancelToken) -> Result<Bitmap, EngineError>;
    fn hit_test(&self, page: u32, pt: PointPt) -> Option<Hit>;
    fn selection_rects(&self, from: Pos, to: Pos) -> Vec<PageRect>;
    fn text_runs(&self, page: u32) -> Vec<TextRun>;  fn text(&self, range: Option<(Pos, Pos)>) -> String;
    fn find(&self, q: &str, o: &FindOptions, c: &CancelToken) -> Result<Vec<FindHit>, EngineError>;
    fn outline(&self) -> Vec<OutlineItem>;  fn links(&self, page: u32) -> Vec<LinkRegion>;
}
// WordHandle: PagedHandle + set_view(WordView). SlidesHandle: slide_info, render, media, show (SlideShow).
// SheetHandle: sheets, styles, geometry, window(range), objects, cell_info, find, recalc (optional).
// Every member mirrors $SRC architect §4.4 one to one; no write method exists (contract test).

// ── crates/kernel (L2): the same shape as ShareX / GitExt ───────────────────────────────
pub trait Feature: Send + Sync + 'static { fn id(&self) -> &'static str; fn install(&self, ins: &mut Installer) -> Result<(), InstallError>; }
pub trait Command: Send + Sync + 'static {
    const ID: &'static str;                             // "view.zoomIn"
    type Params: DeserializeOwned + Serialize; type Output: Serialize;
    fn metadata() -> CommandMeta;                       // label key, icon, shortcut, menu place, origins
    fn enabled(_v: &ReadView, _p: &Self::Params) -> Result<(), Message> { Ok(()) }   // capability gating
    fn run(ctx: &mut Ctx, p: Self::Params) -> Result<Self::Output, CommandError>;     // no I/O; requests jobs
}
pub struct JobSpec { pub pool: Pool, pub key: Option<JobKey>, pub name: &'static str,
                     pub run: Box<dyn FnOnce(&JobEnv) -> CommandRequest + Send> }     // returns its completion
pub struct JobEnv<'a> { pub platform: &'a Platform, pub engine: &'a dyn DocumentEngine, pub cancel: &'a CancelToken, pub progress: &'a ProgressCell }
```

### 7.2 Command, dispatcher, jobs, events, effects

These follow ShareX §7.1–§7.8 without change:

- Commands are unique and namespaced (`documents.open`, `view.zoomIn`, `sheet.goto`, `show.next`).
- `run` writes only its own slices, emits events, records effects, requests jobs and enqueues follow-ups. It never
  does I/O.
- Jobs run on the Io or Cpu pool and return a completion command. **Latest wins**: a new render, hit test, find or
  window request with the same key cancels the older one, and a late completion is discarded.
- Events are delivered after a commit, in install order. Effects (write settings, open URL, copy text, full screen)
  run after the commit.

### 7.3 Feature UI

| Operation | Contract |
|---|---|
| `screens()` | full-window screens: home (`documents`), paged screen for Word/PDF/vector/design (`view`), sheet screen (`sheet`), slides screen + slide show + slide grid (`slide-show`), error and loading states (`documents`) |
| `panels()` | sidebar panels: thumbnails (`render`), outline (`outline`), sheet list (`sheet`); find bar (`find`); palette (`search`) |
| `dialogs()` | password, large file, link confirm, font notice, properties, shortcuts (`interaction`); shown because a slice says so, closed by an intent |
| `menu_items()`, `more_menu_items()`, `palette_items()` | metadata only; the shell builds the menu bar, the More menu and the palette from it |
| `notifications()` | toasts and banners (`notifications`; changed-on-disk banner from `documents`) |

Screen pattern (viewDocs CLAUDE.md rule 5 in egui form):

```rust
pub fn word_screen_vm(view: &ReadView, doc: DocId, ui_state: &PagedUiState) -> PagedScreenVm { … }   // every decision; unit-tested
pub fn render_word_screen(ui: &mut egui::Ui, vm: &PagedScreenVm, out: &mut Intents) { … }            // draws vm only
```

A `render_*` function only draws the view model. An `if`/`match` arm in it only calls another `render_*` function or
pushes an intent.

### 7.4 Platform traits (`crates/platform`; native per OS + fake)

| Trait | Operations | `$SRC` adapter |
|---|---|---|
| `FileSource` | `describe(path)`, `read(file) → bytes` (read-only, size-checked), `watch(file) → events` (`notify`, debounce); no write method (contract test) | `node/file-source.ts`, `main/file-gateway.ts` |
| `Dialogs` | open-file picker (`rfd`, the desktop portal on Linux; filters from the format table, multiple); **UI layer only** | `main/file-gateway.ts` `pickFiles` |
| `EngineHost` | spawn `viewdocs --engine-host`, the byte channel (pipe or shared memory, P0-02), kill, exit status | `main/engine-process.ts`, `engine/boot.ts` |
| `FontProvider` | system font folders per OS (data), read font bytes; the bundled pack with SHA-256 check | `node/fonts.ts` |
| `LinkLauncher` | open `http`, `https`, `mailto` in the default browser (only after core's policy) | `shell.openExternal` |
| `MediaPlayer` | open a copy of an audio or video file of a slide in the player of the system (known media types only, in the data folder); delete the copies | inline `<video>`, `<audio>` (README D9) |
| `Clipboard` | write text (`arboard`; X11 and Wayland themselves on Linux); read text in the e2e fake. Text fields use the clipboard of `eframe` | Electron `clipboard` |
| `KeyValueStore` | one JSON file of string values (§13), atomic (temp + rename), unknown keys kept | `node/key-value-store.ts` |
| `SingleInstance` | lock; forward argv to the running app → inbox. Files opened from Finder come through an application delegate (P4-07), also before start-up has finished | `main/main.ts` `requestSingleInstanceLock`, `open-file` |
| `Power` | suspend, lock-screen, system idle seconds → `MemoryRelease` (5 min idle, polled every 60 s) | `main/main.ts` `watchPower` |
| `SystemTheme` | dark or light, read once at first launch; animations on or off, asked in every frame | `nativeTheme`, `prefers-reduced-motion` |
| `NativeMenu` | menu bar from the menu model (`muda`; macOS app menu; window menu bar on Windows). Where `install` fails, as on Linux, the shell draws the same model in the window; clicks → inbox | `main/menu.ts` |
| `LogSink` | rotating file, redacted: `viewdocs.log`, `.1`, `.2` in the data folder, 1 MiB each | `node/log-sink.ts` |
| `Clock`, `Paths` | now, monotonic; data folder, temp, executable path | Node, `app.getPath` |

## 8. Communication rules

| From \ To | Dispatcher | Store write | Store read | Platform | Engine | Another feature |
|---|---|---|---|---|---|---|
| UI layer | intents | ✗ | read view | `Dialogs` only | ✗ | ✗ |
| Command | enqueue | own slices | own + shared | via jobs/effects | via jobs | ✗ (command id only) |
| Event handler | enqueue | ✗ | read view | ✗ | ✗ | ✗ |
| Job | completion command | ✗ | ✗ (inputs copied at start) | through traits | `DocumentEngine` | ✗ |
| Platform event source (watcher, power, second instance, menu, engine exit) | inbox → command | ✗ | ✗ | — | — | ✗ |
| Control channel | dispatch | ✗ | inspect | fakes | ✗ | ✗ |
| Library / engine crate | ✗ | ✗ | ✗ | ✗ | — | ✗ |

## 9. Runtime flows

### 9.1 Start-up

```
apps/viewdocs main
  1. `--engine-host`? → run RustEngine behind libs/ipc on the channel from the parent; never open a window → exit on EOF
  2. logging (redacting layer); single instance: forward argv to the running app → exit 0 (off in e2e runs, as $SRC)
  3. data folder (§13); build platform (native; e2e build: fakes chosen by VIEWDOCS_* variables, §17.4)
  4. build kernel; install core features (settings, recents, interaction, notifications), then domain features
  5. settings loads settings.json (unknown keys kept; first launch takes the system theme once)
  6. engine feature starts the engine process (EngineHost); registers the bundled font pack only, as `$SRC` (`engine/host.ts`)
  7. shell: window 1280×860 (min 480×360), menu bar, home screen
  8. (e2e build + env) start the control channel
  9. enqueue launch paths (argv, open-file) with origin Launch; they wait for EngineStatus::Ready, as $SRC queues them
 10. first frame
```

### 9.2 Open a document (the critical path; `$SRC` architect §7.1)

```
intent documents.open{file} ─► documents: new Document (status Opening) ─► Io job:
   FileSource.read (read-only) → size check: > hard limit → LimitError; > soft limit → interaction.confirmLargeFile
   → formats::detect_kind(head, name) → route or early "unsupported"
   → engine.open{bytes, name, limits} (in the engine process, deadline maxOpenMillis)
   ─ NeedsPassword → interaction.requestPassword → retry (bounded attempts, password in memory only) → cancel = nothing opens
   → documents.opened{info, warnings, missing fonts} → emit DocumentOpened → font notice / warnings once
DocumentOpened ─► view.init (fit) ─► render.plan (visible page first) ─► outline.load, search.index (time-sliced)
```

### 9.3 Render pipeline and pixel-exact display (`$SRC` architect §7.2)

1. `view` reports the viewport (scroll offset, size, zoom, device pixel ratio from egui `pixels_per_point`).
2. `libs/paged-view` gives the visible range, `planBitmap` (whole-pixel size + exact scale) and priorities (visible →
   one neighbour each side → thumbnails) plus a cancel set.
3. `render` checks the cache (key: doc, page, exact scale, tile, view hash). A miss is an Io job (key `render/<doc>/<page>`)
   calling `render`/`render_area` with a cancel token.
4. The completion uploads the bitmap as an egui texture (`TextureOptions::NEAREST`, no mipmaps) and records its bytes
   against the budget; least-recently-used unpinned entries are evicted.
5. The texture painter draws each texture at **its pixel size divided by the device pixel ratio, at a position snapped
   to device pixels**. During a zoom the previous texture is stretched and the exact one is requested after ~90 ms
   still (`useSettled` of `$SRC`). Above the tile threshold, `render_area` tiles cover the visible part.
6. The overlay (selection, find hits, link regions) is drawn from engine geometry; AccessKit nodes carry the text runs
   of mounted pages for screen readers.

### 9.4 Sheet pipeline

`libs/grid-view` turns scroll + viewport into a cell window with a prefetch margin → `sheet` fetches missing bands
with `window(range)` (Io job, latest wins), caches them, and the grid painter (port of `ui-dom/viewers/sheet-painter.ts`)
draws fills, borders, text with overflow rules, conditional formats, sparklines, charts (engine primitives) and images.
Selection, quick stats and copy-as-TSV come from the cached window. Recalculation is off by default and runs on request.

### 9.5 Slide show, links, reload, memory, engine recovery

| Flow | Steps |
|---|---|
| Slide show | `show.start{from}` → full-screen window state → engine `show` steps → frames as textures → timers from the timeline (scheduler) → Esc ends. Hidden slides skipped |
| Links | `links.activate` → `formats` classifier: internal → navigate; `http`/`https`/`mailto` → confirm (unless opted out for this document) → `LinkLauncher`; anything else blocked with a message. Linked content is never fetched |
| File changed | `FileSource.watch` event → inbox → banner + tab dot; `documents.reload` re-reads, opens a new handle, keeps page and zoom, disposes the old one |
| Memory release | `Power` (suspend, lock, 5 min idle polled every 60 s) or the window hidden for 30 s → `MemoryRelease{background\|suspend}` → `render` drops every texture except the pages on screen, the engine process drops its caches; `suspend` also drops sheet bands |
| Engine crash | exit seen by `EngineHost` → restart policy (0 / 500 / 2000 ms; the 4th exit within 60 s → `Stopped`) → `EngineRestarted` → **every open document is closed and the window shows the home screen** with the notice "The viewer restarted.", as `$SRC` does (`[F-DESK-194]`); opening a file works again. `Stopped` shows the `engine-stopped` screen, whose `engine-restart` button relaunches the app |

### 9.6 Frame loop and idle

The app wakes up on input, an inbox message, a due timer, a repaint request or a control request. It runs the
commands, draws from one read view, and sleeps. An idle app draws 0 frames.

## 10. Concurrency and process model

| Thread / process | Runs | Never |
|---|---|---|
| UI thread (winit loop) | frame loop, dispatcher, commands, event handlers, drawing, texture upload | block on a file, the engine or the disk |
| Io pool | file reads, engine requests (blocking IPC calls), settings writes | touch the store |
| Cpu pool | hybrid index building and ranking, outline filtering, sheet band shaping | touch the store |
| Platform event threads | file watcher, power events, single-instance listener, engine exit watcher | touch the store; they post to the inbox |
| **Engine process** (`viewdocs --engine-host`) | `RustEngine` and every open handle; one request thread serving requests FIFO, applying cancels on arrival (ADR 0027); `catch_unwind` at the request boundary turns a panic into `EngineError` for that request | open files, sockets, windows or children |
| Control server thread (e2e) | accept and forward | touch the store or UI |

- **Why a process, not a thread:** the `$SRC` E2E cases `[F-DESK-12]` and `[F-DESK-194]` require that an engine crash
  or a crash loop leaves the app up. A thread cannot be killed on a hang or an out-of-memory abort; a process can.
- **Deadlines** apply where `$SRC` has them: open, find and recalculation (`maxOpenMillis`, 60 s). The engine checks its
  `Deadline` in every long loop and answers `Timeout`; the process lives on. If no answer arrives within 5 s after the
  deadline, or within 60 s for any other request, the parent kills the process and continues as after a crash. `$SRC` has no
  kill (it abandons the call), so this is the approved difference L4 (README §4). There is no ping.
- **Yielding:** indexing gives way to foreground requests, in 4 ms steps and for at most 250 ms
  (`engine/yield-policy.ts`). It says nothing about hangs.
- **Bitmaps** cross the boundary as raw RGBA bytes (no codec: `$SRC` ADR 0026 measured that a codec does not pay).
  They go over the child's stdin/stdout pipe, not shared memory (spike P0-02: 19.2 MiB in 9.6 ms p95; `$SRC` waits
  48.9 ms for such a page; a mapped file was not clearly faster and puts page pixels on disk).
- Tests and `vd-dev` use the in-process `RustEngine`; the feature code is the same (it sees only the trait).

## 11. Error model

The kinds are the same as ShareX: `Unknown`, `InvalidParams`, `Forbidden`, `NeedsConfirm`, `Disabled(reason)`,
`Failed(key, detail)` and `Internal`. Engine and platform errors map to `Failed` in one `describe_error` (port of
`$SRC` `describeError`, one clear message per kind of problem, `[F-DESK-11]`):

- `EngineError::{CorruptDocument, Limit, UnsupportedFormat, NeedsPassword, WrongPassword, Timeout, Crashed}`;
- `StorageError`, `UnsupportedOnPlatformError`, `NotFoundError` (recent file deleted, `[F-DESK-10]`).

Cancellation is not an error. A failed open next to an open document is a message, and the open document stays.

## 12. Policy, safety and security

| Area | Rule (decided in core; the UI can never bypass it) |
|---|---|
| Opening | read-only; the engine gets bytes; **no write path exists** in `FileSource` or `DocumentEngine` (contract tests) |
| Size | over `softFileBytes` (100 MB desktop) → confirm; over `maxFileBytes` (512 MB) → `LimitError` with the limit in the message |
| Password | at most 5 attempts (`$SRC` `[F-DESK-81]`); password in memory only (`Secret`, zeroised on drop), never logged, stored or sent anywhere but the engine |
| Warnings, missing fonts | shown once per open; never block viewing |
| Links | only `http`, `https`, `mailto`, after confirmation; other schemes blocked with a message; external relationships never fetched |
| Macros, OLE, scripts, PDF actions | never executed; never turned into links |
| Recalculation | off by default; on request only, in the engine process, with a deadline |
| Reload | offered by a banner, never automatic |
| Settings | atomic write; schema-validated; unknown keys kept |
| Recents | name + source id + kind + time only; never content |
| Engine code | `forbid(unsafe_code)`; no `unwrap`/`expect`/`panic`/indexing without check (clippy deny); checked or saturating arithmetic on input-derived numbers; every recursion has a depth limit and every loop over records a count cap; check a size against its limit before allocating; no I/O, no clock (deadline passed in), no threads, no globals |
| Process | the engine process gets no file or network handles beyond its channel; the parent validates every frame (`libs/ipc`, size-capped) |
| Control channel | e2e build only; localhost; per-run token |

## 13. Persistence and compatibility contracts

| Contract | v1.0 file / value | Owner | Fixtures |
|---|---|---|---|
| Settings + recents | `settings.json`, two levels: `{"settings.json": "<JSON text>"}`. The inner text is `{version: 1, view: {zoom, layout, paper, appTheme, showMarkup, showFieldCodes, showGridlines, showFormulas, showSidebar, showStatusBar}, recents: [{name, sourceId, kind, openedAt}]}` plus unknown keys; at most 20 recents | `settings`, `recents` | `fixtures/data/v1.0/` |
| Supported formats, file associations, MIME types | `formats/support`, `apps/desktop/scripts/package.mjs` | `formats`, packaging | unit tests |
| `data-testid` values, `[F-…]` ids, shortcuts | Contract | contracts, `viewer-model` | E2E |
| Engine contract | `ENGINE_API_VERSION` 4 | contracts | engine contract suite |
| Engine-host protocol | new (`libs/ipc`), versioned; parent and child are always the same binary | `ipc` | unit tests |

- **Two levels matter:** v1 keeps only **string** values of the outer object. Reading it as a flat file would lose every
  setting and recent of the user, and writing a flat file would make v1 start empty.
- **Data folder**: a release build uses `dirs::config_dir()/ViewDocs`, the Electron `userData` folder of the packaged v1.
  Debug and e2e builds use `ViewDocs-dev` or `VIEWDOCS_DATA_DIR`, so no test ever touches the owner's files. (A dev run of
  `$SRC` uses `@viewdocs/desktop`; that folder is not migrated.) It holds `settings.json` and logs.
- **App id**: stays `app.viewdocs.desktop`; product name `ViewDocs`; executable `viewdocs`.
- **Codec rule** (from ShareX): `serde` struct with `#[serde(flatten)] extra: serde_json::Map`; readers fall back
  field by field like the `$SRC` zod `.catch` rules; round-trip tests on real v1.0 files.

## 14. Shared features and contribution points

| Point | Owner | Features contribute | Result |
|---|---|---|---|
| Commands | kernel registry | commands + metadata | menu bar, More menu, palette, shortcuts, control channel |
| Shortcuts | shell + `viewer-model` keymap | command id + chord + scope (format, dialog, field) | `[F-DESK-110..112]` behaviour; typing in a field never triggers a viewer shortcut |
| Screens per kind | shell | `view`, `sheet`, `slide-show` | one screen per document kind, chosen from `DocumentKind` |
| Sidebar panels | shell | thumbnails, outline, sheet list | F4 toggles; drawer below 1200 px |
| Notifications | `notifications` | message + tone + optional action | one stack above the status bar |
| Strings | kernel i18n | keys from `@viewdocs/i18n` catalogs `errors`, `search`, `ui`, `viewer`, `warnings` (same keys, English) | missing keys fail CI |

## 15. Observability

| Signal | Content |
|---|---|
| Per-document timeline | open, read, detect, engine open, first page, errors, durations (redacted) |
| Dispatcher log | command id, origin, duration, outcome |
| Metrics (control `app.metrics`) | frames drawn, textures and bytes, engine requests in flight and cancelled, engine RSS, app RSS, restarts |
| Perf marks | `VIEWDOCS_PERF_LOG`: start-up phases, first page, render times (port of the `$SRC` probes) |

## 16. Performance and resource architecture

| Concern | Answer |
|---|---|
| First page | open → first visible page rendered before thumbnails (`[F-DESK-164]`) |
| Long documents | only pages near the viewport are mounted (`[F-DESK-22]`); layout on first use as `$SRC` |
| High zoom | `render_area` tiles over the base bitmap |
| Big sheets | band cache; no engine call on the paint path; 200,000 rows scroll without long frames (`[F-DESK-60]`) |
| Page memory | one byte-bounded page cache of 192 MiB (a retina page is 13–19 MiB, so `$SRC`'s 64 MiB host budget alone would thrash) + 24 MiB for thumbnails and small items; the engine keeps `$SRC`'s own budgets. `$SRC` holds up to 280 MiB in three caches |
| Requests | at most 3 renders at once; background work waits until the foreground was quiet for 80 ms |

### 16.1 Resource rules (each has a test or a counter)

| # | Rule | Checked by |
|---|---|---|
| RS1 | **A page has one owner per stage.** Engine bitmap → channel → GPU texture. The app keeps no RGBA copy after upload (`Arc<[u8]>` moves, never `to_vec`); a re-upload asks the engine again | P4-11 allocation test: peak per page ≤ 2 × its bytes |
| RS2 | **Every texture is in a budget** (page cache or small cache); no `egui` image loader and no `file://` image | `app.metrics` textures and bytes |
| RS3 | **A frame needs a reason:** input, a result, a deadline (`request_repaint_after`: spinner, toast countdown, shake, transitions) or a change of state. No bare `request_repaint()`; hidden or fully covered window draws nothing | `app.metrics` frames; `cargo xtask ui-rule` |
| RS4 | **Nothing polls when idle.** Threads block; a timer under 1 s exists only while something is animating or pending. The `$SRC` 60 s idle check is the one periodic timer | resource harness CPU and wake-ups |
| RS5 | **Nothing optional at start:** only the bundled pack is registered; search index, dialogs, palette and thumbnails are built on first use | start time; counters |
| RS6 | **Big blocks go back to the OS.** After the last document closes, the app and engine return to §16.3 R4. A custom large-block allocator is added only if the measurement shows retained blocks | R4 gate |
| RS7 | **GPU set for a viewer:** one frame of latency, low-power adapter, memory-saving hints, glyph atlas side capped. Values and backend (wgpu or glow) come from spike P0-08, not from defaults. Windows (P10-01): OpenGL first, because it opens the window sooner; if that fails, whatever wgpu finds | P0-08 numbers; `with_first_that_works` tests |

### 16.2 What `$SRC` costs today (measured 2026-11-21, `docs/issue/desktop-resource-use-long-run.md`)

macOS footprint, all processes, M1, 1× display. Start: 0.42 s to home, 156 MB 15 s after spawn. Idle CPU 0.07 %.

| State | Total MB | Engine | Renderer + GPU + main |
|---|---:|---:|---:|
| R0 home, idle 30 min | 131 | 39 | 92 |
| R2 reading, at most 2 documents | 346 | 98 | 248 |
| R3 load, up to 4 documents (peak 1,143) | 964 | 574 | 390 |
| R4 20 min after every document closed | 268 | 45 | 223 |

The engine already gives memory back; the Electron cost is the renderer and GPU processes, which is what v2 removes.

### 16.3 Budgets (Proposed until README Q4; hard = never worse than `$SRC`)

R1 = one 4-page Word file open, idle; P0-06 measures its `$SRC` value. **Goals are estimates** and P0-08 corrects them.

| Metric | Hard gate | Goal |
|---|---|---|
| R0 home idle, footprint of both processes | ≤ 131 MB | ≤ 105 MB (P0-08: the `wgpu` shell alone is 66 MB; v1.0's engine is 39 MB) |
| R1 one document open, idle | ≤ `$SRC` | ≤ 120 MB |
| R2 reading / R3 load | ≤ 346 / 964 MB | ≤ 220 / 750 MB |
| R4 after all closed, minus R0 (`$SRC`: +137) | ≤ +60 MB | ≤ +20 MB |
| Memory, 200-page document | < 400 MB and ≤ `$SRC` | — |
| Idle: CPU over 5 min / frames in 10 s | ≤ 0.07 % / 0 | ≤ 0.02 % / 0 |
| Start → home screen | ≤ 0.42 s | ≤ 0.25 s |
| Open → first page, 10-page < 5 MB Word | < 1.5 s and ≤ `$SRC` | — |
| Cached page switch / uncached render at 1080p | < 16 ms / < 150 ms and ≤ `$SRC` | — |
| Long Word document: first page, jump to end, find | < 2 s, < 2 s, < 3 s (`[F-DESK-160..163]`) | — |
| Engine phases (`bench:engine`) | each ≤ `$SRC` median | — |
| Installed app on disk | ≤ `$SRC` (P0-06 measures it) | ≤ 25 % of it |

**Measuring** (`cargo xtask resource`, P5-09): release build without the control channel for absolute numbers; same
fixtures and steps as `apps/desktop/e2e/long-soak.mjs`; footprint summed over our processes, CPU time and wake-ups from
the OS; median of 3 runs (10 for latency), min and max kept. A median within 10 % of a limit gets 7 more runs; the limit
never moves. A retina footprint is NOT VERIFIED on `mac-primary` (both displays are 1×).

Not taken from the ShareX resource plan: tearing the UI stack down while no window is wanted. ShareX lives in the tray;
closing ViewDocs' window is not a long idle state that pays for an own frame loop.

## 17. Test system

### 17.1 Levels

| Level | What it runs | Where | Gate |
|---|---|---|---|
| **Unit** | libraries, engine modules, view-model functions, kernel mechanisms | `#[cfg(test)]`, `*/tests` | `cargo xtask ci` |
| **Engine contract** | the `$SRC` `documentEngineContract` suite over the whole corpus, against `RustEngine` in process **and** through the engine process | `engine/engine/tests/contract.rs`, `apps/viewdocs/tests/` | `cargo xtask ci` on 3 OSes |
| **Engine oracle** | every corpus file through `RustEngine`, compared with the `$SRC` output in `fixtures/oracle` (§17.3) | `engine/engine/tests/oracle.rs`, `cargo xtask oracle` | `cargo xtask ci` |
| **Integration: feature** | a test kernel with the feature + core features, the fake platform and the **real** in-process engine on corpus files; checks the store, emitted events and fake platform calls | `features/**/tests/*.rs` | `cargo xtask ci` |
| **Integration: platform contract** | one suite per trait, run against the fake and the native implementation (real files, real watcher, real child process) | `crates/platform/tests/contract/` | `cargo xtask ci` (native part on each OS) |
| **UI component** | `egui_kittest` tests of ui-kit widgets and screen view models | `crates/ui-kit/tests`, `features/**/tests/ui_*.rs` | `cargo xtask ci` |
| **E2E** | the real `viewdocs` binary built with `--features e2e`, driven through the control channel with the real engine process, real files and a real window | `apps/viewdocs/tests/e2e/<suite>.rs` | `cargo xtask e2e` on a desktop machine |
| **Visual** | Rust screenshot vs `$SRC` screenshot of the same state | `apps/viewdocs/tests/e2e/visual.rs` | `cargo xtask e2e --suite visual` |
| **Fuzz / perf / soak** | `cargo fuzz` per reader; budgets of §16; long session | `engine/fuzz/`, `apps/viewdocs/tests/perf/` | `cargo xtask fuzz`, `perf`, `soak` |

### 17.2 Porting `$SRC` tests

`plan.py cases <step>` lists the files and cases of a step; `tools/test-map.json` owns them. Totals at `7ee47e8` (runtime
counts of `vitest list`, so `it.each` rows are included):

| `$SRC` tests | Cases | Rust level and home |
|---|---|---|
| `packages/engine-ts/test` | 634 | unit tests in the `engine-*` crate of the module; contract and cross-kind cases in `engine` |
| `packages/core/test` | 238 | `libs` unit tests; services → feature tests on the test kernel |
| `packages/ui-dom/test` | 121 | `viewer-model` unit tests, `ui-kit` kittests, screen view models (10 cases of the VS Code shell are later work) |
| `packages/{react,protocol,node}/test`, `apps/desktop/test` | 24 + 14 + 7 + 9 | feature, `ipc`, platform contract and engine-host tests |
| `apps/desktop/e2e/specs` | 185 (191 runs: 6 cases run at 2 scales) | `apps/viewdocs/tests/e2e/<spec>.rs`: same case names with their `[F-…]` ids, same test ids, same expected values |
| `apps/desktop/e2e/visual/baselines/darwin` | 85 images | `cargo xtask visual` |
| `apps/desktop/e2e/*.mjs` benches | — | `cargo xtask perf`, `soak` |

Rules for each ported test:

1. Put `// Ported: <$SRC file> "<case name>"` above it, and keep the `[F-…]` id in the Rust test name.
2. Take the expected value from `$SRC` (the test, or the oracle), never from the Rust output.
3. Port a weak `$SRC` test as a strong test of what its name says.
4. Break the code once and see the test fail before you count it.
5. No `sleep`, no `#[ignore]`, no mocked unit under test.
6. **Trace contract** (port of `$SRC` `tools/check-trace.mjs`): `cargo xtask trace` lists every `[F-…]` id that appears
   in a `$SRC` desktop-scope test and fails while any id has no Rust test. Mobile (`F-MOB`, `F-NATIVE`) and VS Code ids
   are out of scope (README §6).

### 17.3 The engine oracle (the proof that the engine port is right)

`fixtures/oracle/export.ts` runs in a `$SRC` worktree (`vite-node`) with a fixed clock and writes, for every corpus file:

- `info.json`: kind, format, counts, page/slide sizes, info, warnings, missing fonts, or the typed error;
- `text/<page>.json`: text runs (with positions) of every page/slide up to 20; `outline.json`; `links/<page>.json`;
- `find.json`: hits for 3 fixed queries per document (one word, one phrase with case, one with no hit);
- `pixels/<page>@<scale>.png`: pages/slides/artboards/screens 1–3 at scales 1 and 2, plus one tile at scale 4;
- sheets: `sheets.json`, `geometry/<sheet>.json`, `window/<sheet>.json` (A1:Z200), `objects/<sheet>.json`, `cells.json`;
- slides: `show.json` (steps and frame times of the first 3 slides);
- foundation checks: `images/<name>.png` (every corpus image decoded by `$SRC` `image/decode.ts`) and
  `scenes/<name>@<scale>.png` (fixed scenes drawn by `scene/render-scene.ts`; `--scenes`), used by P0-04 and P1.

The corpus is `fixtures/corpus/`: the bytes the `$SRC` test builders and E2E fixture scripts generate, and the hostile files.
It is exported once (P0-07) and then frozen: the builders use random salts for encrypted files. The oracle is deterministic
from the frozen corpus.

**Bar** (D5): strings, counts and kinds equal; numbers within 1e-6; per image ≤ 0.1 % of pixels differ by more than 2 levels
in any channel. A file over the bar is a bug unless the owner approves a row in README §4.

**Why not byte-equal:** `sin`, `cos`, `tan`, `atan2`, `exp` and `log` may differ from V8 in the last bit. P0-04 measured
this Mac against V8 (`spikes/c-engine-slice/REPORT.md`) and picked the source. The engine calls only `engine-base::js`,
which uses:

- the `libm` crate for `sin`, `cos`, `tan`, `atan2`, `exp`, `log` (at most 1 ulp from V8);
- Rust `std` `powf` for `pow` (0 differences on macOS; not yet measured on Windows or Linux);
- V8's own `Math.hypot` algorithm (neither `std` nor `libm` matches it; the port matches every case).

### 17.4 Control channel, E2E client and fixtures

Same protocol shape as ShareX §7.13: localhost TCP, one JSON object per line, enabled only when
`VIEWDOCS_CONTROL_PORT` and `VIEWDOCS_CONTROL_TOKEN` are set in an e2e build.

| Method | Purpose |
|---|---|
| `auth` | per-run token |
| `engine.commands`, `engine.execute` | list and run commands (origin `Control`); menu items are driven this way |
| `state.inspect` | read the store (filter by feature or document) |
| `ui.inspect` | AccessKit tree: role, label, **id = `$SRC` `data-testid`**, bounds, enabled, value, plus frame number and settled flag |
| `ui.clickId`, `ui.dblClickId`, `ui.drag`, `ui.key`, `ui.text`, `ui.wheel`, `ui.hover` | inject input; `ui.text` types: each letter is a key press and its text |
| `ui.dropFiles`, `ui.dragOver`, `ui.dragLeave` | file drag and drop (replaces the Chrome DevTools drops of `$SRC`) |
| `ui.screenshot`, `ui.pixelAt`, `ui.pictures`, `ui.resize`, `ui.setScale`, `ui.minimize` | pixels (replaces `pixelAt` / `canvasColour`), the bitmaps on the screen with their size and place in device pixels, window size, device pixel ratio for 1×/2×/1.5× runs |
| `platform.fake.*` | answer the file picker (`VIEWDOCS_E2E_PICK`), read the clipboard and launched URLs, the full-screen wishes of the show (`platform.fake.fullScreen`; recorded, not carried out), read the menu and choose an entry of it (`platform.fake.menu`, `platform.fake.menuClick`), trigger power events, set the system theme, switch animations off (`platform.fake.motion`) |
| `platform.smallestWindow` | the smallest size the window tells the system, with its frame, in device pixels; `null` outside Windows |
| `engine.kill` | crash the engine process |
| `app.metrics`, `app.quit` | frames, textures, engine stats (`stats-result` of `$SRC`), count of render requests, restart count, RSS; quit |

**Settled** = no queued intents, no running jobs or engine requests, no due timers, no pending repaint. Tests wait for
settled or a condition; never for time, except where the behaviour is a delay (tooltips, toasts, auto-advance), as in
`$SRC`.

| Hook (e2e build only, names as `$SRC`) | Effect |
|---|---|
| `VIEWDOCS_DATA_DIR` | data folder |
| `VIEWDOCS_E2E_PICK` | answer of the file picker |
| `VIEWDOCS_E2E_LIMITS` | JSON that overrides `OpenLimits`, so size paths are tested with tiny files |
| `VIEWDOCS_E2E_RELEASE_MS` | delay before a hidden window releases memory |
| `VIEWDOCS_E2E_ENGINE_CRASH=boot` | the engine process dies at every start |
| `VIEWDOCS_E2E_SINGLE_INSTANCE=1` | new: keeps the instance lock on in an e2e run |

- `crates/e2e-client` offers the `$SRC` `e2e/lib/harness.mjs` helper names (`launch`, `relaunch`, `open_file`,
  `open_and_wait`, `by_id`, `text_of`, `count`, `press`, `expect_document`, `expect_page`, `pixel_at`, `go_home`) and sets the content size to 1280×828, as `$SRC` does.
- Every suite ends with the `$SRC` extra check in Rust form: no error-level log entry and no panic during the suite.
- `apps/viewdocs/tests/e2e/E2E-REPORT.md` keeps the `$SRC` format (Input, Flow, Purpose, Expected output, Latest
  result with date and machine), one entry per case (viewDocs CLAUDE.md rule 8).

## 18. Build variants and ViewDocs differences from ShareX

| Variant | Contains | Excludes |
|---|---|---|
| Release `viewdocs` | kernel, features, UI, native platform, engine (used by `--engine-host`) | control channel, fakes, test hooks (`cargo xtask ci` checks it) |
| E2E `viewdocs --features e2e` | release + control channel + fakes chosen by `VIEWDOCS_*` | — |
| Test kernel | kernel, selected features, fake platform, in-process engine | UI, engine process |

| # | Difference from ShareX | Why |
|---|---|---|
| V1 | A second process: the engine runs in `viewdocs --engine-host`, supervised | hostile input; `$SRC` crash-recovery E2E cases |
| V2 | "Documents" are open files, read-only, without undo or save | view-only product |
| V3 | A large pure engine (31k TS lines) is part of the port and has its own proof: the oracle (§17.3) | fidelity = `$SRC` |
| V4 | Test ids are `$SRC` `data-testid` values; test names keep the `[F-…]` ids; `cargo xtask trace` enforces coverage | 185 E2E cases port 1:1 |
| V5 | Pixel-exact display is an invariant with its own E2E cases at 1×, 2× and fractional scales | `$SRC` `[F-DESK-180..183, 196]` |

## 19. Stack decisions

| # | Decision | Rejected |
|---|---|---|
| SD1 | `egui`/`eframe` (wgpu unless spike P0-08 measures otherwise), AccessKit; `egui_kittest` for UI tests | Tauri/webview (keeps a browser), iced, Slint |
| SD2 | The engine is a **port of `$SRC` `engine-ts`**, including its own image decoders, TrueType parser and rasteriser, so pixels match the oracle | `image`, `ttf-parser`/`rustybuzz`, `tiny-skia`, `pdfium` (different pixels); depending on the `$REF` crates (they carry editors and UIs, and differ from what `$SRC` ships) |
| SD3 | No async runtime; Io and Cpu pools with `CancelToken`; a blocking framed channel to the engine process | `tokio` |
| SD4 | OS glue: `muda` (menu bar), `rfd`, `notify` + debouncer, `arboard`, `dirs`, `open`/`webbrowser` (links), an instance lock (P4-07 picks one), `objc2`/`windows`/`nix` only where a trait needs it; on Linux `zbus` (portal, logind), `x11rb` and `wl-clipboard-rs`, as L1 may not use `muda`, `rfd` or `arboard` (§5.2) | helper processes |
| SD5 | Pure crates the engine may use (same output by definition): `miniz_oxide` (inflate), `ruzstd` (`.fig` chunks), RustCrypto `sha1`, `sha2`, `md-5`, `aes`, `rc4`, `encoding_rs`, `indexmap`, and `libm` if P0-04 picks it | C libraries (`zstd`, OpenSSL) |
| SD6 | Serialization `serde`, `serde_json` (`preserve_order`), `postcard` for IPC headers; errors `thiserror`; logs `tracing` | — |
| SD7 | Tests: `cargo-nextest`, `pretty_assertions`, `proptest`, `cargo-fuzz`, `egui_kittest`, PNG compare (`png` crate) | — |
| SD8 | Packaging: `cargo-packager` (DMG + zip, signed + notarized; NSIS; AppImage + deb) with the `$SRC` file associations | electron-builder |
| SD9 | UI font (chrome only, §21.3): the `$SRC` order, Inter when installed, else the system font, mapped and not copied; a bundled Inter (OFL, `ATTRIBUTION.md` row) is the fallback. Pending README Q3. Document fonts stay the `@viewdocs/fonts` pack | always the bundled Inter (chrome then differs from v1.0 on a Mac without Inter) |

A new crate that is not in this table needs one line of reason in the Result note of the step that adds it.

## 20. Invariants

| # | Invariant |
|---|---|
| I1 | Every store change happens inside a command run by the dispatcher |
| I2 | A failed command leaves state, events, jobs and effects unchanged |
| I3 | Every entry point (UI, shortcut, menu, drop, launch, watcher, power, timer, control, jobs, engine exit) goes through the same pipeline and policy |
| I4 | No feature references another feature |
| I5 | L0–L3 build and run without any UI crate |
| I6 | No command performs I/O or blocks |
| I7 | No state change during drawing |
| I8 | No write path to a source document exists; the engine never receives a path |
| I9 | Every job ends with exactly one completion or a cancellation; outdated completions are discarded |
| I10 | `settings.json` keeps unknown keys and is written atomically |
| I11 | Every user-visible action has a command id and a UI element with the `$SRC` test id |
| I12 | Every bitmap on screen is drawn 1:1 on device pixels |
| I13 | An idle app draws 0 frames |
| I14 | Release builds contain no control channel or fakes |
| I15 | No document content, path or password appears in logs, settings (except recents as `$SRC`) or crash output |
| I16 | An engine crash or hang never takes the app down |

## 21. Design fidelity and UI quality

### 21.1 Which source wins

| Question | Source |
|---|---|
| How it looks | `docs/design/viewdocs-design-system.html` (revision 2 + the phone-only additions, which desktop ignores), with the deviations table of `docs/design/README.md` |
| How it behaves | `$SRC` |
| Proof on screen | the 85 `$SRC` baselines, refreshed for revision 2 on 2026-11-19. Design and baseline disagree and no deviation row explains it → ask the owner |

### 21.2 The design is data, and a test reads it

`[F-UI-02]` and `[F-UI-17]` compare the design with the stylesheet. Rust has no stylesheet, so they are ported as:

- `ui-kit::theme`: every token of the design's `tokens-json`, both themes, compared value by value.
- `ui-kit::style`: one named entry per `.vd-*` rule that the desktop shows (padding, gap, size, radius, fill, border,
  shadow, type style, state variants). Widgets take every number and colour from it.
- The test parses the design file: a rule or declaration with no entry fails; a rule that desktop does not show is in
  an allow-list with its reason (phone frames, mobile sheet).
- `cargo xtask ui-rule` rejects a colour or size literal in a widget or screen.

### 21.3 What `egui` does not give for free

Each row is a place where "same tokens" still looks different. P0-08 proves them; a row it cannot meet becomes a
README §4 candidate with a picture.

| Design uses | In `egui` |
|---|---|
| Floating panels: `radius-lg`, hairline, two-layer `shadow-card`, 8 px inset | two shadow shapes behind one rounded rect; the inset is layout |
| Brand gradient on the active document tab and the loading bar | a vertex-coloured mesh clipped to the pill; text on it uses `on-brand` |
| 1 px hairlines and the 2 px focus ring with offset | snapped to device pixels at 1×, 1.5×, 2× |
| Type: 13/500 labels, 24/400 display at -0.01 em, tabular numbers | one face per weight (400, 500); extra letter spacing; tabular digits by fixed advance if the font API has no feature switch |
| Ellipsis on file names and tabs | truncating galley with the full name in the tooltip |
| 100–150 ms transitions, spinner, shake, reduced motion | deadline repaints only (RS3); reduced motion draws the end state |
| UI font (SD9) | chrome text never matches Chromium pixel for pixel: D8 compares the chrome with a threshold |

### 21.4 Component map

| Design component | `ui-kit` | Step |
|---|---|---|
| `Button` (`action` = one per view), `IconButton`, `Menu`, `PageInput`, `SearchField`, `ZoomControls`, `ViewOnlyBadge` | controls | P5-02 |
| `Toast`, `NotificationStack`, `ConfirmModal`, `LoadingBar` | feedback | P5-02 |
| `TopBar`, `SearchBar`, `StatusBar`, `CellBar`, `SheetTabs`, `Sidebar`, `OutlineTree`, `DocumentTabs` | chrome | P5-03 |
| Dialog bodies, `EmptyState`, error and engine-stopped states, `FileChip`, command palette, slide-show bar | dialogs, states | P5-03 |
| Page, slide, thumbnail, grid | painters (engine pixels) | P5-04, P6-05 |

## Appendix A. Project structure

```
viewDocs/  (branch rust_migrate)
├─ Cargo.toml  rust-toolchain.toml  clippy.toml  deny.toml  rustfmt.toml
├─ crates/
│   ├─ contracts/      vd-contracts   L0: DocumentEngine + handles, models, units, Bitmap, errors, ids
│   ├─ platform/       vd-platform    L1: traits, native/{macos,windows,linux}, fake/
│   ├─ kernel/         vd-kernel      L2
│   ├─ ui-kit/         vd-ui-kit      L4: widgets, theme (tokens), icons, fonts, texture painter
│   ├─ shell/          vd-shell       L4: window, menu bar, shortcuts, modal stack, drops, layouts
│   ├─ control/        vd-control     L4 (feature e2e)
│   ├─ e2e-client/     vd-e2e-client  test
│   └─ test-support/   vd-test-support test: test kernel, corpus loader, oracle compare, PNG compare
├─ engine/
│   ├─ base/  office/  pdf/  vector/  design/      vd-engine-*  L1
│   ├─ engine/                                     vd-engine    L1 (RustEngine)
│   └─ fuzz/                                       cargo-fuzz targets per reader
├─ libs/
│   └─ doc-rules/  formats/  paged-view/  grid-view/  search/  viewer-model/  redact/  ipc/      vd-<name>  L1
├─ features/
│   ├─ core/    settings/  recents/  interaction/  notifications/
│   └─ domain/  engine/  documents/  render/  view/  sheet/  selection/  find/  search/  outline/  links/  slide-show/
├─ apps/
│   ├─ viewdocs/       L5: src/{main.rs,engine_host.rs}, tests/e2e/ (+ E2E-REPORT.md), tests/perf/
│   ├─ desktop/        $SRC (TypeScript), frozen; it stays after v2.0.0 because apps/mobile and apps/vscode import
│   │                  its files (gen-fixtures, engine host, restart policy, masked viewer, e2e helpers)
│   ├─ mobile/  vscode/   TypeScript, untouched (later plans)
├─ packages/           TypeScript, untouched (mobile and VS Code still use them)
├─ tools/vd-dev/       L5: developer CLI (port of tools/viewdocs-dev)
├─ fixtures/
│   ├─ corpus/  oracle/ (+ export.ts)  data/v1.0/  perf/  visual/src/
├─ assets/             fonts (Inter + the @viewdocs/fonts pack), icons, ATTRIBUTION.md
├─ packaging/          cargo-packager config, entitlements, file associations, .desktop
└─ xtask/              ci, layers, comments, ui-rule, i18n, assets, trace, clean, oracle, e2e, visual, perf, soak, fuzz, dist
```

## Appendix B. Mapping from `$SRC` (feature ← service / adapter / UI)

`ViewerApi` = the 47 remote methods of `packages/protocol/src/method-names.ts` + `onChange`. `plan.py check` fails when one has no row.

| Rust feature | `ViewerApi` methods | `$SRC` core service(s) | `$SRC` desktop / adapter | `$SRC` UI (ui-dom) owned |
|---|---|---|---|---|
| `settings` | `updateView` | `SettingsService`, `AppService` (settings load, capabilities) | `node/key-value-store.ts`; first-launch theme (`nativeTheme`) | theme toggle, More menu view switches |
| `recents` | `openRecent`, `clearRecents` | `RecentFilesService` | — | home recent list (with `documents`) |
| `interaction` | `answerDialog` | `viewer-dialogs.ts` (`DialogQueue`) | — | `components/dialogs.tsx` |
| `notifications` | — | `features/{notifications,messages}` | — | `components/notifications.tsx`, banners |
| `engine` | — | `FontService`, `deadline.ts`; supervision | `main/{engine-process,restart-policy}.ts`, `engine/{boot,host,platform}.ts`, `node/fonts.ts` | "viewer restarted" notice, `engine-stopped` screen |
| `documents` | `snapshot`, `onChange`, `pickAndOpen`, `openFiles`, `activate`, `close`, `reload`, `dismissFailure`, `dismissChange` | `DocumentService`, `ViewerService`, `createViewer`, `features/tabs` | `main/file-gateway.ts`, `engine/masked-viewer.ts`, `main.ts` (launch, drops, open-file) | home screen, drop zone and veil, `states.tsx`, `document-tabs.tsx`, `view-only-badge.tsx` |
| `render` | `renderPage`, `renderTile`, `thumbnail`, `releaseMemory` | `RenderService`; `react` `LoadQueue`, caches | `main.ts` (`watchPower`) | `viewers/{bitmap-canvas,page-frame}.tsx`, `thumbnail-list.tsx` |
| `view` | `pageSizes`, `pageContent`, `setWordView` | `ViewService`, `features/{paged-view,view-settings,viewer-ui}` | — | `screens/{word,pdf,vector,design}-screen.tsx`, `paged-chrome.tsx`, `viewers/paged-viewer.tsx`, `zoom-controls.tsx`, `page-input.tsx`, `top-bar.tsx`, `bars.tsx`, `sidebar.tsx`, `more-menu.tsx` |
| `sheet` | `sheetStyles`, `sheetGeometry`, `sheetWindow`, `sheetObjects`, `cellInfo`, `recalc` | `SheetService`, `features/grid-view`; `react` `SheetController` | — | `screens/sheet-screen.tsx`, `viewers/{sheet-viewer,sheet-painter}.ts(x)`, cell bar, tabs, sheet list |
| `selection` | `positionAt`, `selectText`, `selectCells`, `clearSelection`, `copySelection` | `SelectionService`, `features/selection` | Electron `clipboard` | `viewers/text-layer.tsx` (overlay + AccessKit) |
| `find` | `search`, `searchStep`, `clearSearch` | `SearchService` | — | find bar in `bars.tsx` |
| `search` | `prepareSearch`, `searchAll`, `suggest` | `IndexingService`, `HybridSearchService`, `features/search` | `engine/yield-policy.ts` | `command-palette.tsx`, outline filter, home filter |
| `outline` | `outline` | `OutlineService`, `features/outline` | — | outline panel in `sidebar.tsx` |
| `links` | `activateLink` | `LinkService`, `formats/links` | `shell.openExternal` | link confirm (with `interaction`) |
| `slide-show` | `slideInfos`, `media`, `startShow`, `showNext`, `showPrevious`, `showGoto`, `showFrame`, `showPresenter`, `stopShow` | `SlideShowService`, `features/slide-show` | full screen (`main.ts`) | `screens/slides-screen.tsx`, `viewers/{slideshow-screen,slide-media}.tsx`, `slideshow-parts.tsx` |
| `shell` | — | — | `main/{main,menu}.ts`, `preload`, `renderer/main.tsx` | `screens/viewer-app.tsx` (layout, breakpoints, keyboard), `popover.tsx`, `icon-button.tsx` |
