# DeckCraft → view-only presentation engine for a TypeScript stack

Source studied: `docs/research/deckcraft` (DeckCraft v0.13.1, Rust 2024, MIT OR Apache-2.0, "alpha").
Target: a **view-only** slide viewer/player. Core in Node/TypeScript, Electron desktop, React (TS) web, React Native mobile.

Sibling doc: [`wordcraft-study-and-port.md`](wordcraft-study-and-port.md). DeckCraft and WordCraft come from the same team and share conventions (crate layering, `Rgb`/pixmap pipeline with `vello_cpu`, "never crash" rules, wasm support), so the cross-platform strategy there (Path A: Rust engine behind a TS API; the React Native risk) applies here unchanged. This doc covers what is specific to presentations.

**How reliable this is:** DeckCraft facts (crates, signatures, paths, coupling) were read from the source. Nothing was compiled or run. Statements about Hermes, napi-rs, npm libraries and all effort estimates are my judgement and must be checked in a spike.

---

## 1. What DeckCraft is

An open-source PowerPoint-style editor in pure Rust: about 202k lines in 24 crates, 3 apps and `xtask` (its `docs/architecture.md`). It imports/exports `.pptx`, has its own `.deckcraft` format (zip + JSON + media), plays slide shows with transitions and animations, exports PDF, and has an egui UI that also runs in the browser (WebGPU/WebGL2). By its own roadmap it is about 55% "ready for real work"; `.pptx` exchange (real-deck corpus, round-trip losses, EMF/SVG, embedded fonts) is named as a weak area.

The viewer pipeline is short:

```
bytes ─► pptx::import_checked ─► Presentation ─► render::render_slide ─► RGBA pixels
 .pptx    (+ format::repair)      masters, layouts,  (vello_cpu, CPU)      per slide
                                  slides, shapes     render::place_slide ─► text layouts, links, shapes (hit-testing)
                                  anim::Timeline / ShowState / transition_frame ─► slide show
```

| Stage | Crate | Entry point (verified) |
|---|---|---|
| Open | `pptx`, `format`; dispatch in `engine/src/cmd/file.rs` (`open_other`) | `deckcraft_pptx::sniff(bytes)`, `import_checked(bytes) -> Result<(Presentation, Vec<String>), PptxError>` (the strings name slides that were lost), `deckcraft_format::repair(&mut p)`; native files: `deckcraft_format::sniff` / `load_checked` |
| Model | `model` | `Presentation { slide_size (pt), slides: Vec<Arc<Slide>>, masters, sections, custom_shows, show, props, media, embedded_fonts, … }` |
| Raster | `render` | `render_slide(&Presentation, index, &RenderOpts) -> Image { width, height, pixels }` (`Image::to_straight()` gives non-premultiplied RGBA); `render_layout`, `render_shape(s)`; panics inside the renderer become a blank image |
| Hit-testing / text | `render::placed`, `text` | `place_slide(&pres, index) -> Placed { texts: Vec<PlacedText>, links: Vec<PlacedLink>, shapes }`; `TextLayout::hit(Point)`, `caret`, `selection_rects`, `spans` |
| Show | `anim`, `render::transition` | `ShowState` (navigation, hidden slides, custom shows, loop, timings), `Timeline::new(slide, w, h)` (click steps; per-shape/paragraph state), `render_transition(pres, index, t, opts) -> Image`, `transition_layers`, `composite_transition` |

`RenderOpts` has a `Default` (scale 1.0, no edit chrome); useful fields: `scale` (pixels per point), `state` (per-shape animation callback `Fn(ShapeId) -> ShapeState`), `show_hidden`, `size`/`offset`/`clear`, `transparent_background`, `date_text`/`now` (date fields), `threads`.

## 2. Crate map: keep, trim, drop

Lines include tests.

| Crate | Lines | Verdict | Notes |
|---|---|---|---|
| `geom` | 5.9k | keep | EMU/pt units, transforms, about 180 preset-shape generators from ECMA-376 |
| `color` | 0.8k | keep | RGB/HSL and DrawingML colour transforms |
| `metafile` | 7.2k | keep | EMF/WMF to a neutral vector model |
| `model` | 9.3k | keep | presentation tree, themes, placeholder inheritance (`resolve`) |
| `fonts` | 3.3k | keep, **see §6** | HarfRust shaping, font DB, Office-font substitutes. No fonts are bundled in the repo |
| `text` | 5.9k | keep | shaping glue, UAX #9 bidi, UAX #14 line breaking, autofit, caret/hit testing |
| `anim` | 6.1k | keep | animations, transitions, Morph, show state machine. Pure logic, no UI |
| `render` | 14.5k | keep | slide rasteriser (fills, outlines, effects, pictures, tables, charts, WordArt-like warp, 3-D bevel/extrude, Morph) |
| `pptx` | 20.5k | keep (read side) | OOXML PresentationML/DrawingML reader; `write/` removable. Depends on `engine` only as a **dev-dependency** (tests) |
| `format` | 2.1k | keep | `.deckcraft` zip + JSON, `repair`, RTF/Markdown/outline to slides |
| `pdf` | 1.4k | optional | needs the external `craft-pdf` git dependency and a krilla patch |
| `engine` | 42.7k | **drop** | editor session, undo, 320 commands. Copy only the open dispatch and `fonts.rs::install_embedded_fonts` |
| `ui-egui` | 44.9k | **drop** | editor UI; read `canvas`/thumbnail code only as reference |
| `mcp`, `apps/*`, `xtask` | – | drop | |
| `media` + `h264`, `hevc`, `vp9`, `av1`, `opus`, `ogg`, `matroska`, `isobmff`, `bitstream` | about 59k | **drop** | clean-room codecs and demuxers for audio/video in slides. In your stack, play embedded media with `<video>`/`<audio>` (web, Electron) or native players (RN). See §7 |

Viewer source: roughly 75k lines including tests, out of 202k. Estimate from `wc -l`.

Internal dependency graph (from manifests): `geom`, `color`, `metafile` standalone → `model` (color, geom) → `text` (+fonts), `anim`, `format` → `render` (anim, color, fonts, geom, metafile, model, text) and `pptx` (color, geom, model). No cycle with `engine`.

## 3. Features worth preserving

Master/layout/placeholder inheritance and themes; text (runs, bullets, columns, vertical text, autofit, fields, hyperlinks, bidi, line breaking); about 150+ preset shapes, custom geometry, connectors, groups; fills (solid, gradient, picture, pattern), outlines with dashes/arrowheads, shadow, glow, soft edges, reflection, 3-D bevel/extrude; pictures with crop and corrections, tables with styles, charts (including `chartex`), SmartArt (as groups; the importer keeps a `dgm` drawing), EMF/WMF; sections, notes, comments; slide shows with transitions (including 3-D and Morph), per-shape animation, hidden slides, custom shows, hyperlink jumps (`anim::LinkJump`, `safe_url`). `Opaque` shapes keep unmodelled XML for round trip (irrelevant for a viewer).

## 4. The decision your stack forces

Same choice as in the WordCraft doc (§4 there):

- **Path A (recommended): keep the Rust engine, wrap it in `@app/core`.** WASM for web and Node, native addon (napi-rs) for Electron, a native library for React Native. Rust rasterises slides to RGBA; shells show bitmaps plus a TS overlay (links, text selection, notes, thumbnails).
- **Path B: rewrite in TypeScript.** Much less attractive than for documents, because the renderer carries DrawingML effects (blur filters, 3-D, soft edges), about 180 preset shapes, chart rendering and a text engine with shaping. A reduced-scope rewrite is described in §10.

Why Path A fits slides well: a slide has a fixed size, so "render slide N at scale S" is a perfect bitmap contract. Layout is per-slide, so there is no whole-document pagination pass to wait for, and rendering the first visible slide is fast to start.

## 5. Monorepo layout

```
repo/
  engine/                       # Rust workspace: subset of DeckCraft
    Cargo.toml
    crates/{geom,color,metafile,model,fonts,text,anim,render,pptx,format}/
    crates/viewer-core/         # NEW: open + slide info + render + hit-test + show state
    bindings/{wasm,node,mobile}/
    assets/fonts/               # YOU supply these (§6)
  packages/{core,ui-react}/     # @app/core (TS contract), shared React UI
  apps/{desktop (Electron), web (React+Vite), mobile (React Native)}/
```

The DeckCraft crates have no relative `include_bytes!` asset paths outside `fonts` (I found none in the crates other than the font build script), so the directory layout is less rigid than in WordCraft, but keep `crates/<name>/` anyway.

## 6. Fonts: the biggest gotcha in this project

- **DeckCraft ships no fonts.** `assets/` holds only app icons. `fonts/build.rs` embeds fonts from an *optional external checkout* (`CRAFT_FONTS_DIR`, repo `storytold/craft-fonts`), and explicitly excludes Source Sans 3, Source Serif 4, Source Han and Noto CJK. Without it, `CRAFT_FONTS` is empty.
- The last-resort face (Ubuntu Light) comes from the `epaint_default_fonts` crate, which belongs to egui. The workspace patches it to a `storytold/egui` fork; for a viewer, plain crates.io `epaint_default_fonts = "0.37"` is the dependency to try first (the `fonts` manifest asks for `"0.37"`).
- `fonts::substitutes()` maps Office fonts to open ones: Calibri→**Carlito**, Cambria→**Caladea**, Arial/Helvetica→**Liberation Sans**, Times New Roman→**Liberation Serif**, Courier New/Consolas→**Liberation Mono**, Aptos/Segoe UI/Tahoma/Verdana→**Inter**, Georgia/Garamond/Palatino→**Merriweather**, Century Gothic/Avenir/Futura→**Montserrat/Poppins**, Franklin Gothic→**Open Sans**. These must be *present* in the font DB at run time, or text falls back and line breaks change.
- Native builds scan system font folders. **wasm does not** (those parts are `cfg(not(target_arch = "wasm32"))`), so on the web and on mobile you must register fonts yourself with `FontDb::global().add_font(bytes)` (verified signature: `pub fn add_font(&self, bytes: Vec<u8>) -> usize`).
- Embedded fonts: `Presentation.embedded_fonts` + `deckcraft_fonts::embedded_sfnt(&media.data)` extract usable TrueType/OpenType (EOT-wrapped is handled; MicroType Express subsets are not). Port `engine/src/fonts.rs::install_embedded_fonts` (10 lines) to load them per document.
- `engine/src/fonts.rs::missing_fonts(&Presentation)` lists families the deck uses that the machine lacks. Port it to show a "fonts substituted" notice.

**Action:** collect OFL fonts for the substitution table (Carlito, Caladea, Liberation, Inter, Merriweather, Montserrat, Poppins, Open Sans), plus a CJK font if you need CJK, record each licence, and register them at startup on every platform that has no system fonts. Never bundle proprietary fonts (Calibri, Cambria, Aptos…).

## 7. Audio and video

`media` and the nine codec crates (about 59k lines) exist so DeckCraft can decode and play slide media itself. A viewer doesn't need to:

- `Presentation.media: Vec<MediaItem>` holds the bytes (`MediaItem.data`); `ShapeKind::Media` references them (`m.media`, `duration_ms`, size).
- Extract the bytes in TS and play them with HTML `<video>`/`<audio>` (web, Electron) or `react-native-video` / platform players (mobile). Position the element over the bitmap using the shape's rectangle from `place_slide(...).shapes`.
- DeckCraft's `engine` fills missing clip length/size with `deckcraft_media::probe_headers`. A viewer can get the duration from the media element instead.
- Animated GIF pictures: `RenderOpts.gif_times` selects the frame by time; otherwise frame 1 is drawn.

## 8. The TypeScript contract

```ts
export interface Engine { open(file: {name: string; bytes: Uint8Array}): Promise<Deck>; }

export interface Deck {
  readonly slideCount: number;
  readonly slideSize: { w: number; h: number };              // points
  slideInfo(i: number): { title?: string; hidden: boolean; notes?: string; section?: string };
  render(i: number, scale: number, o?: { showHidden?: boolean; transparent?: boolean }): Promise<Bitmap>;
  links(i: number): { rect: Rect; kind: 'url'|'slide'|'action'; target: string }[];    // from place_slide
  textRuns(i: number): { rect: Rect; text: string }[];                                 // for select/copy/search
  hitTest(i: number, x: number, y: number): { shapeId: number; link?: string } | null;
  media(i: number): { shapeId: number; rect: Rect; mime: string; bytes: Uint8Array }[];
  outline(): { index: number; title: string }[];
  find(q: string): { slide: number; rect: Rect }[];
  show: ShowController;                                        // §9
  info(): { title?: string; author?: string; missingFonts: string[]; warnings: string[] };
  dispose(): void;
}
export interface ShowController {
  start(opts?: { fromSlide?: number; customShow?: string }): void;
  readonly step: { slide: number; click: number; clicks: number };
  next(): Promise<Frame>; prev(): Promise<Frame>; goto(slide: number): Promise<Frame>;
  frame(t: number): Promise<Bitmap>;   // renders the animated/transition state at time t
}
export type Bitmap = { width: number; height: number; rgba: Uint8Array };
```

Mapping to verified Rust APIs:

| Contract | Rust |
|---|---|
| `open` | `pptx::sniff` → `import_checked` → `format::repair`; install embedded fonts (§6) |
| `slideSize` | `Presentation.slide_size` (points) |
| `render` | `render::render_slide(&pres, i, &RenderOpts { scale, ..Default::default() })` → `Image::to_straight()` |
| `links`, `textRuns`, `hitTest` | `render::place_slide` → `Placed { texts, links, shapes }`; `PlacedLink { rect, link, shape, text }`; `TextLayout::hit` for caret/selection |
| `media` | `Presentation.media` + `ShapeKind::Media` |
| `outline` | `Presentation.slides` titles (via placeholder text) and `sections` |
| `show` | `anim::ShowState`, `Timeline`, `render::render_transition`, `RenderOpts.state` |
| `missingFonts` | ported `engine/src/fonts.rs::missing_fonts` |

Binary results (`Bitmap`, media) should cross the boundary as transferable `ArrayBuffer`s, never JSON.

## 9. Slide show mode

The show is mostly plain logic in `anim`, which is renderer-independent:

1. `ShowState` decides navigation: hidden slides, custom shows, looping, rehearsed timings, and what a click does (`ShowState::click`).
2. For each slide build `Timeline::new(slide, w, h)`. It groups the animation list into click steps (`steps()`, `step_is_auto`, `step_duration`, `total_duration`, `locate(time)`) and gives per-shape/per-paragraph state at any time.
3. Render a frame by passing that state to `RenderOpts.state` (a callback `Fn(ShapeId) -> ShapeState`: visibility, opacity, offset, scale, rotation, clip, tint). In the binding, hold the `Timeline` in Rust and expose `frame(t)`, so the callback never crosses the language boundary.
4. Transitions: `render_transition(pres, index, t, opts)` renders a transition frame at `t ∈ [0, 1]`; `render::composite_transition` is the CPU compositor. DeckCraft's own show instead renders the old and new slide once and composites cached textures on the GPU each frame (`anim::transition_layers` gives textured quads and `layer_mesh` the 3-D meshes). Do the same in the shell if you need 60 fps: send both slide bitmaps once, send `Layer`s per frame, draw them with WebGL/Skia. The CPU path is simpler to start with.
5. Presenter view (notes, next slide, timer) is a UI concern: `slideInfo(i).notes` + `render(i+1)`.

Check: how fast `render_transition` is on large slides at 1080p on your lowest-end device. Heavy effects (`needs_filters`: blur-based shadows/glow) are the slow path.

## 10. Step-by-step: build the Rust engine subset

**Step 0: tools.** Rust 1.95+ (root manifest `rust-version`), `wasm32-unknown-unknown`, `wasm-bindgen-cli`, Node LTS. Keep `LICENSE-*`, `NOTICE`, `ATTRIBUTION.md`.

**Step 1: copy the crates.**

```sh
SRC=/Users/tam/data/ai/viewDocs/docs/research/deckcraft
DST=~/projects/app/engine
mkdir -p $DST/crates
for c in geom color metafile model fonts text anim render pptx format; do /bin/cp -R $SRC/crates/$c $DST/crates/$c; done
/bin/cp $SRC/LICENSE-MIT $SRC/LICENSE-APACHE $SRC/NOTICE $SRC/ATTRIBUTION.md $SRC/rustfmt.toml $SRC/clippy.toml $DST/ 2>/dev/null
```

Do not copy `engine`, `ui-egui`, `mcp`, `pdf` (until needed), `media`, the codec crates, `apps/`, `xtask/`, `packaging/`.

**Step 2: root `Cargo.toml`.** Keep `[workspace]` (resolver 3, `members = ["crates/*", "bindings/*"]`), `[workspace.package]`, `[workspace.lints.*]` (the DeckCraft block also allows `large_enum_variant`, `result_large_err`, `self_named_constructors`), profiles, the ten internal path dependencies, and only the third-party dependencies they use: `kurbo, thiserror, serde, serde_json, log, proptest, rayon, unicode-*, chrono, skrifa, harfrust, vello_cpu, vello_common, image, quick-xml, zip`. Omit `craft-media`, `craft-pdf`, `craft-update`, `craft-ui`, `i_overlay` (used only by `engine`), `egui*`, `eframe`, `rfd`, `arboard`, `web-time`, and the whole `[patch.crates-io]` block. Add `epaint_default_fonts = "0.37"` from crates.io for the `fonts` crate. Add anything `cargo check` reports as undefined.

**Step 3: compile bottom-up, then record a baseline.**

```sh
cargo check -p deckcraft-geom -p deckcraft-color -p deckcraft-metafile
cargo check -p deckcraft-model
cargo check -p deckcraft-fonts -p deckcraft-text -p deckcraft-anim -p deckcraft-format
cargo check -p deckcraft-pptx -p deckcraft-render
cargo test  -p deckcraft-geom -p deckcraft-color -p deckcraft-metafile -p deckcraft-model \
            -p deckcraft-fonts -p deckcraft-text -p deckcraft-anim -p deckcraft-format -p deckcraft-render
```

`pptx` tests need `deckcraft-engine` (dev-dependency), which you don't copy, so remove those tests or skip the crate's tests at first. Record which tests fail on the untouched copy.

**Step 4: `viewer-core`: open.** Port `open_other` / `open_checked` from `engine/src/cmd/file.rs`, trimmed:

```rust
pub fn open(name: &str, bytes: &[u8]) -> Result<(Presentation, Vec<String>), String> {
    if deckcraft_format::sniff(bytes) {
        let (p, _media_damage) = deckcraft_format::load_checked(bytes).map_err(|e| e.to_string())?;
        install_embedded_fonts(&p);
        return Ok((p, vec![]));
    }
    if deckcraft_pptx::sniff(bytes) {
        let (mut p, lost) = deckcraft_pptx::import_checked(bytes).map_err(|e| e.to_string())?;
        deckcraft_format::repair(&mut p);
        install_embedded_fonts(&p);
        return Ok((p, lost));
    }
    if deckcraft_pptx::is_encrypted(bytes) { return Err("password-protected presentation".into()); }
    // optional: .txt/.md/.rtf outline -> slides via deckcraft_format::{outline_to_slides, markdown_to_slides, rtf}
    Err(format!("{name}: not a presentation"))
}
```

Notes: DeckCraft itself **cannot open password-protected `.pptx`** (`is_encrypted` only detects them and the engine refuses). If you need encrypted files, the sibling WordCraft/GridCraft crates implement Office decryption (agile, standard); you would adapt `wordcraft_docx::crypt`, which is an extra project. Skip `probe_clips` (needs the `media` crate). Legacy `.ppt` and `.odp` are unsupported in DeckCraft (roadmap item).

**Step 5: render one slide to PNG (go/no-go).**

```rust
let img = deckcraft_render::render_slide(&pres, 0, &RenderOpts { scale: 2.0, ..Default::default() });
// img.width, img.height, img.to_straight() -> RGBA
```

Encode with the `image` crate (already a dependency) for the CLI test. Render three decks: text-heavy, picture/table-heavy, and one with charts/shapes/effects. Compare with PowerPoint, Keynote or LibreOffice. If text wraps differently, fix fonts (§6) before blaming the renderer.

**Step 6: placement data.** Call `place_slide` and serialise `links`, `shapes` (rectangles) and text spans for the TS overlay. Check that coordinates are slide points; the TS side multiplies by `scale`.

**Step 7: bindings.** One Rust façade (`viewer-core`) with the §8 operations on a handle holding `Presentation`; wrappers: WASM (`wasm-bindgen`, in a Web Worker), napi-rs for Electron, native library + JSI/UniFFI for React Native. The WASM behaviour to verify: `render` enables `vello_cpu` `multithreading` only on non-wasm; `text` uses `chrono` without the `clock` feature on wasm, so date fields **keep their saved text** there (pass `RenderOpts.now` from JS if you want live dates). `needs_filters(pres, slide)` marks slides whose blur effects need worker threads (`RenderOpts.threads`, doc comment: "required when effects use filters"); on wasm threads are 0, so confirm blur effects render correctly single-threaded.

**Step 8: guards.** The renderer already turns a panic inside it into a blank image (`render::panics_caught()`), and the importer is lenient and bounded. Still wrap `open` in your own `catch_unwind`/Worker boundary, and cap file size, slide count and render scale (`render::MAX_SIDE` clamps image size).

## 11. Step-by-step: TypeScript side

1. **`@app/core`**: implement §8; one backend loader per platform; all engine calls off the UI thread (Worker / utility process / background thread).
2. **Slide list and thumbnails**: render each slide at a small scale (about 0.25) lazily as thumbnails scroll into view; cache by `(slide, scale)`; the main view renders the current slide at `zoom × devicePixelRatio`.
3. **Overlay layer**: links (`links(i)` rectangles scaled to the view), text selection and copy (`textRuns`, `hitTest`), search highlights (`find`), media elements positioned over their shapes.
4. **Show mode**: full screen, keyboard/click/swipe next/prev through `show.next()/prev()`, optional presenter view, cursor hiding, laser pointer as a TS overlay.
5. **Shells**: web (React + Vite; fullscreen API), Electron (same React app, engine in main/utility process over IPC with transferable buffers), React Native (`FlatList` of slide images via Skia/`Image`, a pager for show mode, memory-aware cache, native video components for media).
6. **Tests**: golden PNGs per sample deck in CI; hostile-file tests (the `pptx` crate documents bounded reads: it caps sizes and depth in `opc.rs` and `xml.rs`; read those limits and add your own corpus); run the TS contract tests against the WASM backend in Node.

## 12. Path B map: rewriting in TypeScript

Only for a reduced scope. Rough order: PPTX package/XML → slide, master, layout, theme resolution (placeholder inheritance) → text layout (shaping with `harfbuzzjs`, bidi `bidi-js`, line breaking `linebreak`, `Intl.Segmenter`) → shapes (preset geometry; the 180 generators in `geom` are the long pole) → fills/outlines → pictures/tables → charts → effects (blur, 3-D) → animations/transitions. Draw with Canvas2D (web/Electron) or `react-native-skia` (mobile), so the display path is one drawing API instead of a bitmap. Keep the Rust renderer as the test oracle. Expect effects, SmartArt, charts and Morph to trail for a long time.

## 13. Risks and checks

1. **Fonts** (§6): no bundled fonts, no system scan on wasm. The most likely cause of "looks wrong".
2. **PPTX fidelity**: alpha; the project names `.pptx` exchange as a weak area. See `docs/file-format-parity.md`, `docs/gaps.md`, `docs/animation-parity.md`, `docs/slideshow-parity.md`.
3. **External git dependencies**: `craft-media`, `craft-pdf`, `craft-update`, `craft-ui` (all `storytold/craft-libs`) and forked egui/winit. A viewer without `pdf` and `media` needs none of them, except the `epaint_default_fonts` crate (use crates.io).
4. **Encrypted decks and legacy formats** are not supported.
5. **Effects cost**: blur-based effects and 3-D need CPU time; measure on the weakest target (mobile).
6. **Mobile feasibility** is the largest unknown (same as the WordCraft doc §9).
7. **Binding crates** need `unsafe` (JSI/napi glue); give them their own lint settings since the workspace sets `unsafe_code = "forbid"`.
8. **Licensing**: code MIT OR Apache-2.0; check each font and asset licence; do not reuse ArtCraft/DeckCraft branding (`docs/brand/`).

## 14. Suggested order and estimates

My estimates, one developer familiar with Rust and TS. Not measured.

| Phase | Outcome | Estimate |
|---|---|---|
| Spike A: Steps 1–5 | engine subset compiles; `pptx → PNG` correct on 3 decks | 2–3 days |
| Spike B: fonts + RN feasibility | fonts registered on wasm; engine on iOS/Android; size and speed measured | 3–5 days |
| Go/no-go | | – |
| Steps 6–8 | placement data, bindings, guards | 1 week |
| §11 core + web | slide list, thumbnails, overlay, show mode | 2–3 weeks |
| Electron + RN shells | | 2–4 weeks |
| Hardening, tests, rename, slimming | | 1 week |

## 15. Where to look in the source

`docs/architecture.md` · `AGENTS.md` · `crates/pptx/src/lib.rs` (`sniff`, `import_checked`), `read/` · `crates/format/src/lib.rs` (`repair`, `.deckcraft`) · `crates/model/src/lib.rs` (`Presentation`) · `crates/render/src/{lib,slide,opts,placed,transition,raster}.rs` · `crates/text/src/lib.rs` (`TextLayout`) · `crates/anim/src/{lib,timeline,show,transition}.rs` · `crates/fonts/src/{fontdb,fallback,lib}.rs`, `build.rs` · `crates/engine/src/cmd/file.rs` (open dispatch), `engine/src/fonts.rs` (embedded and missing fonts) · `docs/{file-format-parity,animation-parity,slideshow-parity,gaps}.md`.
