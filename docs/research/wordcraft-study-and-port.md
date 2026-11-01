# WordCraft → view-only document engine for a TypeScript stack

Source studied: `docs/research/wordcraft` (WordCraft v0.13.2, Rust 2024, MIT OR Apache-2.0).
Target: a **view-only** document app. Core in Node/TypeScript, Electron desktop, React (TS) web, React Native mobile.

**How reliable this is:** the WordCraft facts (crates, entry points, signatures, asset paths, coupling) were read from the source. Nothing was compiled or run. Statements about third-party runtimes (Hermes, napi-rs, npm libraries) and all effort estimates are my own judgement from general knowledge and must be verified in a spike before you commit.

---

## 1. What WordCraft is

A clean-room, Rust-native word processor (about 333k Rust lines: 16 crates, 3 apps, `xtask`). It reads and writes `.docx`, imports/exports `.odt .rtf .html .md .tex .txt`, opens legacy `.doc` and password-protected files, and exports PDF. The UI is egui; it runs natively and in the browser via WASM. Every action is a "command"; the rules are strict: no panics in non-test code, no `unsafe`, hostile-input bounds on everything read from files.

Most of the code is editing machinery. What a viewer needs is one pipeline:

```
bytes ─► reader ─► Document ─► layout() ─► DocLayout{pages} ─► display list (Draw[]) ─► raster (RGBA) / PDF
 .docx etc.        (model)     (pagination)   Placed items        glyph runs, fills,        vello_cpu
                                                                  images, shapes
```

| Stage | Crate | Entry point (verified) |
|---|---|---|
| Open | `docx`, `docbin`, `formats`; dispatch in `engine/src/io.rs` | `wordcraft_docx::read(&[u8])`, `read_with_password`, `read_xml`; `wordcraft_docbin::read_with_password`; `wordcraft_formats::import_on(ext, bytes, &SectionProps)` |
| Model | `doc` | `Document { body, parts, styles, numbering, comments, revisions, settings, media … }`, `Arc`-shared blocks |
| Layout | `layout` | `layout(&Document, &mut LayoutCache, &LayoutOptions) -> DocLayout { pages: Vec<Page> }` |
| Display list | `layout::display` | `page_display(doc, page, &DisplayOptions) -> Vec<Draw>` (`Glyphs`, `Fill`, `Line`, `Image`, `Shape`, `Path`, `Rotated`, `Clip`, `Art`, …) |
| Raster | `render` | `render_page(doc, page, scale, &RenderOptions) -> Rendered` (`to_straight()` RGBA, `to_png`), `render_area` for tiles |
| Hit testing | `layout::hit` | `DocLayout::hit(page, x, y, story) -> Option<Pos>`, `object_at`, `caret`, selection rects |

## 2. Crate map: keep, trim, drop

Line counts include tests.

| Crate | Lines | Verdict | Notes |
|---|---|---|---|
| `geom` | 1.3k | keep | units (pt, twips, EMU), rects |
| `doc` | 24k | keep | pure-data model; editing helpers (`edit.rs`, `math_edit.rs`, `ime_text.rs`) can go later |
| `fonts` | 7k | keep | font DB, HarfRust shaping, Word-font substitution (Calibri→Carlito…), bidi, color glyphs, OpenType MATH, WOFF/WOFF2 |
| `layout` | 36k (about 24k without tests) | keep | line breaking, pagination, tables, floats and wrap, notes, headers/footers, fields, vertical text, math, WordArt. **The most valuable and hardest part to rewrite** |
| `render` | 4.5k | keep | vello_cpu raster; dark and sepia paper; works on wasm |
| `docx` | 38k | keep (read side) | OOXML incl. charts, SmartArt, VML, OMML, encryption; write side removable |
| `metafile` | 3.6k | keep | WMF/EMF pictures |
| `proof` | 16k | keep (use as is) | `layout` imports it for hyphenation (`para/justify.rs`) and squiggles (`para/proof.rs`); deps are tiny; set `proofing: false` |
| `docbin` | 8.8k | optional | legacy `.doc` |
| `formats` | 23k | optional | TXT, MD, HTML, RTF, ODT, LaTeX import; gate by feature |
| `pdf` | 4.5k | optional | needs external git dep `craft-pdf` + a krilla patch |
| `engine` | 74k | **drop** | editor session/undo/commands. Copy only the ~150-line extension dispatch from `io.rs` |
| `ui-egui` | 83k | **drop** | read `canvas.rs` (lines ~905–990) for the page-texture pattern; nothing else |
| `mcp`, `zotero`, `control-key`, `apps/*`, `xtask`, `packaging` | – | drop | |

Roughly 75–95k lines of source for the viewer core, tests included, versus 333k.

## 3. Features worth preserving

Fonts/styles/themes and style inheritance; paragraphs (indents, tabs with leaders, borders, widow/orphan, drop caps, hyphenation, line numbers); lists including CJK numbering; tables (merged cells, banded styles, repeated header rows, rows splitting across pages, floating tables); sections, columns, headers/footers, page borders, watermarks, page-number fields; pictures, shapes, text boxes, WordArt, charts, SmartArt, equations (OMML), EMF/WMF; footnotes/endnotes, TOC, links, bookmarks; read-only review (comments in balloons, tracked changes, "No Markup"); bidi/RTL, CJK line-break rules, vertical text. Viewer-ready extras already in the code: `ViewMode::{Print, Web, Read, Draft, Outline}`, dark/sepia paper, `layout::outline` for a headings pane, password decryption.

## 4. The decision your stack forces: Rust-in-TS vs rewrite in TS

WordCraft is Rust. "Core in Node + TypeScript" can mean two different things. Choose before doing anything else.

### Path A (recommended): keep the Rust engine, wrap it in a TypeScript package

The TS core is a **thin, stable API** (`@app/core`) over the Rust engine compiled to the target each platform can run. All app code, state, UI and tests are TypeScript. Fidelity comes from WordCraft's layout, which you do not rewrite.

| Platform | How the engine runs | Notes (verify in spike) |
|---|---|---|
| Node / tests / CLI | WASM (`wasm-bindgen --target nodejs`) or a native addon via `napi-rs` | napi-rs gives threads (vello_cpu `multithreading`); WASM is simpler and identical to web |
| Electron | `napi-rs` addon in the main or a utility process, or WASM in a renderer Worker | keep heavy work out of the UI renderer |
| Web (React) | WASM in a Web Worker | the repo already builds for `wasm32-unknown-unknown` (clock via `js-sys`, no threads: `render::default_threads()` is 0 on web) |
| React Native | **native module** (Rust as a static lib for iOS/Android through JSI, UniFFI or similar) | I believe Hermes does not run WebAssembly, so the WASM route probably does not work on RN. Confirm. Fallbacks: a JSC build, or render on a server |

The same Rust crate gives all of these through different thin bindings. TS code never sees Rust types, only the contract in §6.

**Rendering rule for Path A:** let Rust rasterise (`render_page` → RGBA) and have each shell only display bitmaps plus an overlay layer (selection, search hits, links) drawn in React/RN. Do not try to draw the `Draw::Glyphs` list in Canvas2D: it carries font-face and glyph IDs, and Canvas `fillText` cannot draw by glyph ID. (Alternative: export glyph outlines as paths. That is extra work and larger payloads.)

### Path B: rewrite the engine in TypeScript

Only if native/WASM binaries are forbidden. Scope: `doc` + `docx` + `layout` + `fonts` + `render` is about 100k Rust lines of logic that must match Word's pagination. I would plan this as many person-months and a long tail of fidelity bugs. WordCraft's own roadmap is 150–230 hours from beta for the original authors. Do a reduced-scope rewrite only (see §10).

**My recommendation:** Path A. Rewrite nothing at first; spend the effort on the TS API, the shells and fonts. Revisit Path B only if the RN spike fails and you cannot ship a native module.

## 5. Monorepo layout

```
repo/
  engine/                      # Rust workspace, copied subset of WordCraft
    Cargo.toml                 # root manifest (see §7)
    crates/{geom,doc,fonts,metafile,proof,layout,render,docx,docbin,formats}/
    assets/{fonts,hyphenation,spelling}/
    crates/viewer-core/        # NEW: open + layout + render + hit-test, plain Rust API
    bindings/wasm/             # NEW: wasm-bindgen wrapper
    bindings/node/             # NEW (optional): napi-rs wrapper
    bindings/mobile/           # NEW: JSI/UniFFI wrapper for React Native
  packages/
    core/                      # @app/core  — TS API + loader per platform (§6)
    ui-react/                  # shared React components (page list, toolbar, outline…)
  apps/
    desktop/                   # Electron
    web/                       # React + Vite
    mobile/                    # React Native
```

Keep `engine/crates/<name>/` and `engine/assets/` at that relative depth. The fonts and proof crates embed assets with paths like `../../../assets/fonts/*.ttf`, `../../../assets/hyphenation/*` and `../../../../assets/spelling/ru-extra.txt` (verified), and they break if the layout changes.

## 6. The TypeScript core contract

Design this first; every shell depends on it. Keep it small and serialisable (no Rust types cross the boundary).

```ts
// packages/core/src/index.ts
export interface Engine {
  open(file: { name: string; bytes: Uint8Array }, opts?: { password?: string }): Promise<DocHandle>;
}

export interface DocHandle {
  readonly pageCount: number;
  pageSize(i: number): { w: number; h: number };                     // points
  render(i: number, scale: number, o?: RenderOpts): Promise<Bitmap>; // RGBA, straight alpha
  renderArea(i: number, area: Rect, scale: number, o?: RenderOpts): Promise<Bitmap>;
  hitTest(page: number, x: number, y: number): Hit | null;          // text pos / link / object
  selectionRects(from: Pos, to: Pos): Rect[];                       // for the overlay layer
  text(range?: [Pos, Pos]): string;
  find(query: string, o?: { matchCase?: boolean }): FindHit[];
  outline(): OutlineItem[];                                          // headings -> page
  info(): { title?: string; author?: string; words: number; encrypted: boolean };
  setView(v: { mode: 'print'|'web'|'read'; width?: number; dark?: boolean; markup?: 'all'|'none' }): void;
  dispose(): void;
}
export type Bitmap = { width: number; height: number; rgba: Uint8Array };
export class NeedsPassword extends Error {}  export class WrongPassword extends Error {}
```

Map each member to the verified Rust API:

| Contract | Rust source |
|---|---|
| `open` | dispatch ported from `engine/src/io.rs` (§8 step 4) |
| `pageCount`, `pageSize` | `DocLayout.pages`, `Page { w, h }` |
| `render`, `renderArea` | `render::render_page`, `render::render_area` |
| `hitTest` | `DocLayout::hit`, `object_at`; links from `Draw::Glyphs.link` via `page_display` |
| `selectionRects` | `layout/src/hit.rs` |
| `text` | `Document::plain_text(StoryRef)` (`doc/src/document.rs:331`) |
| `find` | `Document::para_paths` + `Paragraph::plain_text`, then `DocLayout.index` for the page |
| `outline` | `layout::outline::levels` |
| `info` | `doc.core` (`CoreProps`), `doc::count_words` |
| `setView` | `LayoutOptions { view, web_width, read_height, hide_deleted, comment_balloons }`, `RenderOptions { dark, read_paper }` |
| password errors | strings `wordcraft_docx::PASSWORD_REQUIRED` / `WRONG_PASSWORD` mapped to the two error classes |

The loader picks the implementation per platform (`wasm` in Web/Node, `napi` in Electron main, `native` in RN) behind the same interface, so UI code never branches by platform.

## 7. Step-by-step: build the Rust engine subset

**Step 0: tools.** Rust 1.95+ (`rust-version` in the root manifest), `wasm32-unknown-unknown`, `wasm-bindgen-cli` (or `wasm-pack`), Node LTS. Keep `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `ATTRIBUTION.md` and the OFL texts in `assets/fonts/`.

**Step 1: copy the crates.**

```sh
SRC=/Users/tam/data/ai/viewDocs/docs/research/wordcraft
DST=~/projects/app/engine
mkdir -p $DST/crates $DST/assets
for c in geom doc fonts metafile proof layout render docx docbin formats; do /bin/cp -R $SRC/crates/$c $DST/crates/$c; done
/bin/cp -R $SRC/assets/fonts $SRC/assets/hyphenation $SRC/assets/spelling $DST/assets/
/bin/cp $SRC/LICENSE-MIT $SRC/LICENSE-APACHE $SRC/NOTICE $SRC/ATTRIBUTION.md $SRC/rustfmt.toml $SRC/clippy.toml $DST/
```

(`/bin/cp` because the source's AGENTS.md warns `cp` may be aliased interactive.) Do not copy `engine`, `ui-egui`, `mcp`, `zotero`, `control-key`, `pdf`, `apps/`, `xtask/`, `packaging/`, `docs/brand/`, `assets/app-icon/`.

**Step 2: root `Cargo.toml`.** From the source manifest keep `[workspace]` (resolver 3, `members = ["crates/*", "bindings/*"]`), `[workspace.package]`, `[workspace.lints.*]`, the `[profile.*]` blocks, the internal path dependencies for the copied crates and only the third-party dependencies they use (`kurbo, thiserror, serde, serde_json, log, chrono, rayon, unicode-*, regex*, skrifa, harfrust, wuff, brotli-decompressor, vello_cpu, image, quick-xml, zip, miniz_oxide, cfb, encoding_rs, chardetng, aes, sha1, sha2, hmac, base64, getrandom, zeroize`). **Omit** `craft-pdf`, `craft-update`, `egui*`, `eframe`, `rfd`, `arboard` and the whole `[patch.crates-io]` block (krilla/egui/winit forks; only the PDF writer and UI need them). Add anything `cargo check` reports as undefined.

**Step 3: compile bottom-up, then record a test baseline.**

```sh
cargo check -p wordcraft-geom
cargo check -p wordcraft-doc
cargo check -p wordcraft-fonts -p wordcraft-metafile -p wordcraft-proof
cargo check -p wordcraft-docx -p wordcraft-docbin -p wordcraft-formats
cargo check -p wordcraft-layout
cargo check -p wordcraft-render
cargo test  -p wordcraft-geom -p wordcraft-doc -p wordcraft-fonts -p wordcraft-metafile -p wordcraft-proof \
            -p wordcraft-docx -p wordcraft-docbin -p wordcraft-formats -p wordcraft-layout -p wordcraft-render
```

Internal dependency graph (from manifests): `geom → doc → {docx, docbin, formats(+metafile), layout(+fonts, proof, metafile)} → render`. None of these depend on `engine` or `ui-egui`. Note which tests fail on the untouched copy (some need `CRAFT_FONTS_DIR`; `hayro-*` dev-dependencies belong to `pdf`, which you did not copy).

**Step 4: `viewer-core` crate: the open layer.** Replaces `engine::io`. Deps: the copied crates plus `serde_json`. Add `[lints] workspace = true` and the `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, …)]` attribute like the other crates.

```rust
pub fn open(name: &str, bytes: &[u8], password: Option<&str>) -> Result<Document, String> {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let page = SectionProps::default();
    if matches!(ext.as_str(), "docx"|"docm"|"dotx"|"dotm"|"doc"|"dot") && wordcraft_docx::is_encrypted(bytes) {
        return finish(wordcraft_docx::read_with_password(bytes, password).map_err(|e| e.to_string())?);
    }
    let doc = if bytes.starts_with(b"PK\x03\x04") && matches!(ext.as_str(), "docx"|"docm"|"dotx"|"dotm") {
        wordcraft_docx::read(bytes).map_err(|e| e.to_string())?
    } else if matches!(ext.as_str(), "doc"|"dot") {
        wordcraft_docbin::read_with_password(bytes, password).map_err(|e| e.to_string())?
    } else if ext == "txt" { wordcraft_formats::txt::import_on(bytes, &page) }
    else if ext == "xml" { wordcraft_docx::read_xml(bytes).map_err(|e| e.to_string())? }
    else if let Some(r) = wordcraft_formats::import_on(&ext, bytes, &page) { r? }
    else { return Err(format!("{name}: unsupported format")) };
    finish(doc)
}
fn finish(mut d: Document) -> Result<Document, String> { d.ensure_nonempty(); load_embedded_fonts(&d); Ok(d) }
```

Port from the original `engine/src/io.rs`:
1. `open_by_content`, `signature_contradicts` and their helpers (`after_bom`, `looks_like_web_page`, `is_word_xml`): files whose extension lies (RTF saved as `.doc`, HTML as `.doc`, renamed `.docx`). Real-world inputs do this often.
2. Password handling: `open_binary_doc` maps `DocbinError::{PasswordRequired, WrongPassword}` to the docx string constants; do the same so §6's error classes work.
3. `load_embedded_fonts`: `wordcraft_docx::embedded_fonts(&doc)` → `wordcraft_fonts::decode_font_file` → `FontDb::global().add_document_fonts(files)`.
4. `fit_pictures` for HTML/MD/ODT/RTF (pictures arrive at pixel size and are shrunk to text width). The original calls the engine's `cmd::paste::each_para`; write your own walker over `Block::{Para, Table}` (`doc/src/block.rs`), using `Arc::make_mut` and `p.touch()`.
5. Skip `refresh_date_fields` (engine): a viewer should show stored DATE/TIME results.

**Step 5: layout + render + a PNG test binary (first go/no-go).** Port the engine's `render_png` (`engine/src/io_ext.rs`):

```rust
let lo = LayoutOptions { proofing: false, ..Default::default() };
let l  = wordcraft_layout::layout(&doc, &mut LayoutCache::new(), &lo);
let png = wordcraft_render::render_page(&doc, &l.pages[page], scale, &Default::default()).to_png();
```

Render three real documents (plain, table+picture, headers+footnotes) and compare with Word/LibreOffice. If pages look wrong, check fonts (Step 7) before suspecting layout.

**Step 6: `proof`.** Keep it unchanged and set `proofing: false`. `layout` needs it for hyphenation (`proof::hyphen::{Limits, hyphen_points_in}`, `proof::vi`), `ProofLang`, and the cache key (`dictionary_generation()` in `layout/src/cache.rs`). Decoupling (a `spellcheck` Cargo feature) is optional and only after everything works.

**Step 7: fonts (the biggest fidelity lever).**
- `FontDb::global()` has bundled OFL fonts (Source Sans 3, Source Serif 4, Inter, JetBrains Mono); native builds also scan system fonts; **wasm and RN get no system fonts**.
- Missing families get substitutes in order: metric-compatible open fonts (Carlito for Calibri, Caladea for Cambria, Liberation for Arial/Times/Courier), then system fonts, then bundled ones (`fonts/src/word.rs`).
- Ship Carlito, Caladea and Liberation (record each in `ATTRIBUTION.md`) and register them at startup via the user-font path (`FontDb::load_user_fonts(dir)`; the web app's `font_store.rs` shows how bytes reach `FontDb`). Add a CJK/Arabic font if you need those scripts (`CRAFT_FONTS_DIR` / `storytold/craft-fonts` are the project's optional source; check the licence).
- Never bundle proprietary fonts (Calibri, Cambria, Aptos).
- Check: the same `.docx` should produce the same page count here as in Word.

**Step 8: bindings.** Create one Rust façade (`viewer-core`) with exactly the §6 operations on a handle holding `Document` + `DocLayout` + a persistent `LayoutCache`, then one wrapper per platform:
- **WASM:** `wasm-bindgen`; `render` returns `Uint8Array` from `Rendered::to_straight()`. Run in a Web Worker; transfer buffers.
- **Node/Electron addon (optional):** `napi-rs` with `render` on a thread pool.
- **React Native:** see §9.

Check on wasm early: `cargo check --target wasm32-unknown-unknown -p wordcraft-layout -p wordcraft-render -p wordcraft-docx -p wordcraft-formats -p wordcraft-docbin -p viewer-core`. The source already handles: `js-sys` clock in `layout`/`formats`/`pdf`; `getrandom` `wasm_js` in `docx`; no `multithreading` in `render` on wasm; no system font scan.

**Step 9: panic and resource guards.** The engine's `Session::run` normally catches panics; a viewer skips `Session`. Wrap open/layout/render: `catch_unwind` natively; on wasm build with unwind or isolate in a Worker you can recreate. Add file-size, page-count and render-scale caps (the readers already cap zip entry/inflated sizes and XML depth/element counts).

## 8. Step-by-step: TypeScript side

**Step 10: `@app/core`.** Implement the §6 contract. One loader module per backend; `import('@app/core')` selects by environment. Put all engine calls in a Worker (web), a utility process (Electron) or a background thread (RN). Define the password flow: `open` rejects with `NeedsPassword`; the UI asks and retries with `password`.

**Step 11: page cache and scheduling (in TS).** Port the pattern from `ui-egui/src/canvas.rs` (~905–990): render only visible pages plus one neighbour; cache by `(page, scale)` with LRU eviction; `scale = zoom × devicePixelRatio`; for large zoom use `renderArea` tiles for the visible rectangle (the Rust side clamps image size with `MAX_SIDE`); thumbnails at small scale (about 0.2). Keep one engine handle per open document so `LayoutCache` stays warm. Layout of the full document happens at `open`; measure it on a 200-page file and show progress if slow.

**Step 12: overlay layer (selection, search, links).** Pages are bitmaps; everything interactive is TS drawn on top:
- pointer → `hitTest(page, x/zoom, y/zoom)` (convert px to points);
- drag selection → `selectionRects(from, to)`, drawn as translucent boxes;
- links → `Hit.link`; open externally or jump to a bookmark;
- find → `find()`, boxes over results, scroll to page;
- copy → `text(range)`.

**Step 13: shells.**
- **Web (React + Vite):** virtualised vertical list of `<canvas>` or `<img>` pages (`putImageData` from the RGBA buffer), toolbar, outline sidebar, thumbnails, password dialog. WASM and fonts load in a Worker.
- **Electron:** same React app as web in the renderer, with the engine in the main/utility process over IPC (transfer ArrayBuffers; avoid JSON for bitmaps). Add file associations, drag-drop, recent files. Do not enable Node integration in the renderer.
- **React Native:** FlatList of pages; show each bitmap with `react-native-skia` or an `Image` from a file/base64; pinch-zoom with gesture handler + tiles; overlay with Skia or absolutely positioned views. Memory is the constraint: keep a small page cache and render tiles at high zoom.

**Step 14: hardening and tests.** Golden-image tests: render a corpus of `.docx/.doc/.rtf/.md/.odt` files to PNG in CI and diff (WordCraft's approach is in `xtask/src/visual_diff.rs`; read it, not copy). Add hostile-file tests (WordCraft's `docx` hostile-input tests and `doc/src/cfb_guard.rs` are good sources). Unit-test the TS contract against the WASM backend in Node.

**Step 15: rename and slim.** Rename `wordcraft-*` crates; remove the write paths (`docx/src/write*`, `wordml2003_write.rs`, `formats` exporters); feature-gate `odt`, `rtf`, `latex`, `html`, `markdown`, `legacy-doc`. Optionally `pdf` (see §11).

## 9. React Native: the risky part

- **The question to answer in the first week:** can the engine run on a phone at acceptable speed and size? Everything else is well-trodden.
- **My understanding, to verify:** Hermes (RN's default engine) does not execute WebAssembly. So Path A on mobile means compiling the Rust engine as a native library per ABI (iOS arm64 / simulator, Android arm64-v8a / x86_64 / armeabi) and exposing it through JSI or a generated binding (UniFFI/Rust bindings for RN). The Rust pipeline itself has no GUI/OS dependency (it is the same code that builds for wasm), so cross-compiling should be feasible. Check: `vello_cpu` and `harfrust` are pure Rust (per the source's dependency comments), which helps.
- **Size:** the bundled fonts are about 4.2 MB and hyphenation about 0.9 MB; add Carlito/Caladea/Liberation and a CJK font if needed. Measure the compiled library per ABI.
- **Fonts on mobile:** there is no system font scan in the Rust code on wasm; on native targets the scanner reads platform font folders (`system_font_dirs`), which may not work on iOS/Android. Plan to register fonts explicitly from app assets.
- **Fallback if native is blocked:** render on a server (Node + the napi/WASM engine) and stream page bitmaps. This changes the product (needs network) so decide with the team.

## 10. Path B (TypeScript rewrite) map, only if you must

What would need an npm equivalent, with candidates to evaluate (not verified here):

| Rust piece | Rust dependency | TS candidate |
|---|---|---|
| ZIP / inflate | `zip`, `miniz_oxide` | `fflate`, `jszip` |
| XML | `quick-xml` | `sax-ts`, `fast-xml-parser` (watch memory on large parts) |
| Legacy `.doc` container | `cfb` | `cfb` (SheetJS) |
| Encodings | `encoding_rs`, `chardetng` | `TextDecoder`, `iconv-lite`, `jschardet` |
| Crypto (password files) | `aes`, `sha*`, `hmac` | Node `crypto` / WebCrypto |
| Shaping | `harfrust`, `skrifa` | `harfbuzzjs` (itself WASM), `fontkit`, `opentype.js` |
| Bidi, line breaking, graphemes | `unicode-bidi`, `unicode-linebreak`, `unicode-segmentation` | `bidi-js`, `linebreak`, `Intl.Segmenter` |
| Hyphenation | `proof::hyphen` + `.pat` files | `hyphen`/`hypher` with the same pattern files |
| Raster | `vello_cpu` | Canvas2D / `skia-canvas` (Node) / `react-native-skia` |
| Images | `image` | browser decoders, `sharp` (Node), RN image |

Order of work (reduced scope first): `docx` reader for text, styles, numbering, tables, images → simple paragraph layout and pagination → fonts and shaping → tables, headers/footers, footnotes → floats and wrap → shapes, charts, math. Keep the Rust crate as the **oracle**: render the same corpus with both and diff. This makes Path B testable. Expect fidelity to trail the Rust engine for a long time, and the layout crate (about 24k non-test lines with many Word-specific rules documented in `docs/layout-parity.md`) to be the long pole.

## 11. Optional: PDF export

Only if needed. Copy `crates/pdf` and add the three things it needs: `craft-pdf = { git = "https://github.com/storytold/craft-libs", rev = "92d392cf…", default-features = false, features = ["write"] }`; the `[patch.crates-io] krilla` entry at the same revision (the source says the writer rejects an unpatched krilla at compile time); and GitHub access at build time. Use the revision in the root `Cargo.toml` (`docs/shared-pdf.md` quotes a different one, `b926b5c0…`). `wordcraft_pdf::export(&doc, &PdfOptions::default())` returns the bytes. In the TS contract, add `exportPdf(): Promise<Uint8Array>`.

## 12. Risks and checks

1. **Licensing.** Code is MIT OR Apache-2.0. Verify the licence of each asset in `ATTRIBUTION.md` (hyphenation patterns, spelling lists) before shipping. `docs/brand/` carries a separate licence file; do not reuse ArtCraft/WordCraft branding.
2. **Git dependencies** (`craft-pdf`, `craft-update`, `craft-i18n`, forked egui/winit): none are needed for the viewer core. Keep it that way unless you add PDF.
3. **Fidelity is "alpha"** by the project's own account (`ROADMAP.md`: about 60% of Word parity). Known gaps are in `docs/gaps.md`, `docs/layout-parity.md`, `docs/file-format-parity.md` (read the tables, not the very long header lines).
4. **First-layout time.** The API lays out the whole document at once; the 1.4 ms figure in the README is incremental relayout after an edit, not first layout. Measure it.
5. **Fonts differ per platform**, which changes line breaks and page counts. Bundle metric-compatible fonts and test per platform.
6. **Panics.** The engine's safety net is in `engine`, which you drop. Add your own guard (Step 9).
7. **Mobile feasibility** (§9) is the largest unknown.
8. **Toolchain.** Rust 1.95 / edition 2024 and `unsafe_code = "forbid"` are workspace rules; your binding crates can't use `unsafe` if they inherit the lints, and JSI/napi glue usually needs it. Give binding crates their own lint settings.

## 13. Suggested order and estimates

My estimates, one developer familiar with Rust and TS. Not measured.

| Phase | Outcome | Estimate |
|---|---|---|
| Spike A: Steps 1–5 | engine subset compiles; `docx → PNG` correct on 3 files | 2–3 days |
| Spike B: RN feasibility | engine builds for iOS and Android; one page rendered in a test app; size and speed measured | 3–5 days |
| Go/no-go | choose Path A or reduced Path B based on spikes A and B | – |
| Steps 6–9 | fonts, proof decision, WASM binding, guards | 1–1.5 weeks |
| Steps 10–12 | `@app/core`, page cache, overlay | 1–2 weeks |
| Step 13 | web, Electron, RN shells | 2–4 weeks |
| Steps 14–15 | tests, hardening, rename, slimming | 1 week |

## 14. Where to look in the source

`docs/architecture.md` (layers, data flow) · `AGENTS.md` (project rules) · `crates/doc/src/{lib,document,block,para}.rs` (model) · `crates/docx/src/{read,package}.rs`, `read/story/*` · `crates/layout/src/lib.rs` (`layout`, `LayoutOptions`, `Page`, `ViewMode`), `pass.rs`, `flow.rs`, `page.rs`, `table_flow.rs`, `floats.rs`, `notes.rs`, `para/`, `display.rs`, `display/page.rs`, `hit.rs`, `outline.rs` · `crates/render/src/{lib,media}.rs` · `crates/fonts/src/{word,fontdb}.rs` · `crates/engine/src/{io,io_ext}.rs` (dispatch to port) · `crates/ui-egui/src/canvas.rs` (page-texture caching pattern) · `apps/wordcraft-web/` (wasm build, IndexedDB font store, iframe host) · `docs/{layout-parity,file-format-parity,gaps}.md` (known limits).

---

# Part B: How to study the source and create the new project from it

Part A (§1–§14) says *what* to take. This part is the *method*: how to read WordCraft's code efficiently, and how to turn a copy of it into a new project, with checks you can run at each step. Everything here was verified by reading the source or by running the helper script below; **nothing was compiled**, because no Rust toolchain is installed on the machine I used. Steps that need `cargo` are marked.

## 15. Study the source

### 15.1 Orient in 15 minutes (shell only, no Rust needed)

Run from `docs/research/wordcraft`:

```sh
# 1. size of each crate (lines of Rust, tests included)
for c in crates/*; do echo "$c $(find $c -name '*.rs' | xargs cat | wc -l)"; done

# 2. who depends on whom (the layer graph)
for c in crates/*; do echo "$(basename $c): $(grep -o 'wordcraft-[a-z-]*' $c/Cargo.toml | sort -u | grep -v "wordcraft-$(basename $c)\$" | tr '\n' ' ')"; done

# 3. a crate's public surface = its lib.rs
grep -n '^pub fn\|^pub struct\|^pub enum\|^pub mod\|^pub use' crates/layout/src/lib.rs

# 4. where the real weight is inside a crate
find crates/layout/src -name '*.rs' | xargs wc -l | sort -rn | head -15
```

What you should see (measured): `ui-egui` 83k and `engine` 74k lines dominate; the viewer path (`geom` → `doc` → `docx` → `layout` → `render`) never depends on them. `layout/src/tests.rs` alone is 12k lines, so skip test files when counting real logic.

Then read, in this order, and stop when you can answer the question next to each:

| # | Read | Time (my estimate) | Question you must be able to answer |
|---|---|---|---|
| 1 | `README.md` "What works today", `docs/architecture.md` ("Layers", "Data flow") | 20 min | What are the 5 stages from bytes to pixels? |
| 2 | `AGENTS.md` | 15 min | Which rules must my new code obey (no panics, hostile input, assets)? |
| 3 | `crates/doc/src/lib.rs`, `block.rs`, `para.rs`, `position.rs` | 1 h | What is a `Document`, a `Block`, a `Paragraph`, a `Run`, a `Pos`? Why `Arc`? |
| 4 | `crates/docx/src/lib.rs`, `read.rs` (`read`, `read_opened`), `package.rs` | 1 h | How does a zip become XML parts, and parts become a `Document`? |
| 5 | `crates/layout/src/lib.rs` (`layout`, `LayoutOptions`, `Page`, `DocLayout`) | 1 h | What goes in and what comes out of layout? |
| 6 | `layout/src/pass.rs`, `flow.rs`, `page.rs` | 3–4 h | How does a list of blocks become pages? Why does layout run several passes? |
| 7 | `layout/src/para/` (`builder.rs`, `lines.rs`, `justify.rs`) | 3–4 h | How is a paragraph shaped, broken into lines and aligned? |
| 8 | `layout/src/display.rs`, `display/page.rs`, `display/lines.rs` | 1–2 h | What is a `Draw` and how is it produced? |
| 9 | `render/src/lib.rs` (`render_page`, `render_region`) and `fonts/src/word.rs` | 2 h | How are draws painted, and how is a font chosen? |
| 10 | `engine/src/io.rs` (`read_bytes`, `open_by_content`) | 30 min | How is the file format picked? (This is the dispatch you port.) |

Skip `engine/src/cmd/*`, `ui-egui`, `mcp`, `zotero` for the viewer.

### 15.2 The technique that works: trace one feature end to end

Reading crates one by one is slow. Pick one visible feature and follow it through every stage with `grep`. Example verified in the source: **bold text**.

| Stage | Where (file:line at the time of study) | What happens |
|---|---|---|
| 1. File | `<w:b/>` inside `<w:rPr>` of `word/document.xml` | the OOXML markup |
| 2. Reader | `crates/docx/src/read/props.rs:246` `"w:b" => c.bold = Some(on_off(k))` inside `fn rpr` (line 224) | XML element → `CharProps` |
| 3. Model | `crates/doc/src/props/char_props.rs:247` `pub bold: Option<bool>` | `None` means "inherit" |
| 4. Style resolution | `crates/doc/src/resolve.rs:20` `ResolvedChar { bold: bool, … }`, built by `resolve_char` (line 360) | merges document defaults, paragraph style, character style and direct formatting |
| 5. Font choice and layout | `crates/layout/src/para/builder.rs:131` `(synth_bold, synth_italic) = …`; face from `fonts::word` | picks a bold face, or marks "embolden synthetically" when none exists |
| 6. Draw list | `crates/layout/src/display/lines.rs:288` `Draw::Glyphs { …, synth_bold, … }` | glyph ids, positions, flags |
| 7. Pixels | `crates/render/src/lib.rs:682–701` `let outline_stroke = if *synth_bold { face.upem * 0.03 } else { 0.0 } + darken` | strokes the outline slightly to fake bold |

Repeat the exercise for 3–4 features and you will have read most of the viewer path: a **table border** (`w:tcBorders`), a **page break**, a **footnote**, a **picture** (`w:drawing`), a **hyperlink**. Commands to use:

```sh
grep -rn '"w:b"' crates/docx/src                      # find the reader for an element
grep -rn 'bold' crates/doc/src/props/char_props.rs    # find the model field
grep -rn 'synth_bold' crates/layout/src crates/render/src   # follow it to layout and render
```

Keep a notes file per trace: file, line, one-sentence role. This becomes the map you use when something renders wrong.

### 15.3 Study by running things (needs Rust 1.95+; I could not run these)

```sh
cargo test -p wordcraft-doc            # model tests: shortest feedback loop
cargo test -p wordcraft-layout         # layout tests (12k lines; use a filter to read one)
cargo test -p wordcraft-docx
cargo run --release -p wordcraft-cli -- convert samples/in.docx out.pdf
cargo run --release -p wordcraft-cli -- inspect in.docx          # structure as JSON: good for learning the model
cargo run --release -p wordcraft-cli -- text in.docx
```

`wordcraft-cli inspect` and `text` are the quickest way to see what the reader produced for a real file before reading any layout code. To keep these commands you must also copy `apps/wordcraft-cli` (which depends on `engine`); do that in the **study copy**, not in your new project.

### 15.4 Use the tests as documentation

The tests pin down behaviour that code alone doesn't explain.

| Learn about | Read |
|---|---|
| line breaking, tabs, justification | `crates/layout/src/tests.rs`, `tests/bidi.rs`, `tests/ligature.rs` |
| pagination, keep-with-next, tables across pages | `crates/layout/src/tests/pages.rs`, `tests/linear.rs` |
| reading hostile or odd files | `crates/docx/src/read/*/tests*`, `crates/doc/src/cfb_guard.rs` |
| format round trips | `crates/formats/src/*/tests.rs` |

Tip: a test shows a minimal input and the exact expected output, so find the test for your feature first (`grep -rn "fn .*footnote" crates/layout/src/tests*`).

### 15.5 Keep a "known limits" list while you read

Before building on a feature, check `docs/layout-parity.md`, `docs/file-format-parity.md` and `docs/gaps.md`. Read the tables, not the very long header lines. Write down every limit that affects documents you care about (floating tables, some pagination cases, ink, OLE objects).

### 15.6 Studying with Claude Code (optional)

Open the copied repo in Claude Code and ask narrow, checkable questions, one per trace in §15.2. Examples:

- "Trace how `w:tcBorders` becomes a drawn line: list each file and function in order, with line numbers."
- "Which functions in `crates/layout` call `wordcraft_proof` and why? What would break if I removed it?"
- "List every `include_bytes!`/`include_str!` path in the crates I'm keeping and say whether each resolves in my scaffold."

Ask it to quote file:line so you can verify; models can misremember details.

## 16. Create the new project from the source

### 16.1 The scaffold helper (verified)

`docs/research/tools/scaffold.py` copies chosen crates and assets, writes a minimal root `Cargo.toml` with only the workspace dependencies those crates use, and reports problems before you ever run `cargo`: workspace dependencies missing from the root, path dependencies outside your subset, git dependencies, and unresolved `include_bytes!`/`include_str!` paths.

```sh
python3 -I docs/research/tools/scaffold.py \
  docs/research/wordcraft  ~/projects/app/engine \
  geom doc fonts metafile proof layout render docx docbin formats
```

Result when I ran it on the real source (output in my scratch folder):

| Source | Crates | Workspace deps emitted | Problems found |
|---|---|---|---|
| WordCraft | geom doc fonts metafile proof layout render docx docbin formats | 36 (all resolved in the root manifest) | **none**; all `include_bytes!`/`include_str!` paths resolve; result is 13 MB with assets |
| DeckCraft | geom color metafile model fonts text anim render pptx format | 24 | `pptx` has a dev-dependency on `deckcraft-engine` (tests only; remove that dev-dependency and the tests that use it) |
| GridCraft | core numfmt formula functions model calc xlsx chart | 17 | none |

What this proves: the dependency closure of the kept crates is self-contained (no git dependencies, no hidden path dependencies), the relative asset paths survive the copy, and the emitted manifest lists every dependency the crates ask for. What it does **not** prove: that the code compiles, that versions resolve together, or that tests pass. Only `cargo` can show that.

Known gaps of the script (fix by hand):
- Internal path entries appear only for crates that another kept crate depends on. Leaf crates (`docx`, `docbin`, `formats`, `render`) are workspace members by the `crates/*` glob but have no `[workspace.dependencies]` line, so add `wordcraft-docx = { path = "crates/docx" }` etc. when your new crate uses them.
- No `[patch]` block is emitted. That is intended: the patches in the source (egui, winit, krilla) are for the UI and PDF only.
- It does not copy `LICENSE-*`, `NOTICE`, `ATTRIBUTION.md`, `rustfmt.toml`, `clippy.toml`; copy those yourself.

### 16.2 Create the project, step by step

1. **Run the scaffold** (above) into `engine/` of your repo. Copy the licence and config files.
2. **Add your own crate** `crates/viewer-core/` with `Cargo.toml` (`[lints] workspace = true`, dependencies on the crates you use) and `src/lib.rs` starting with the same `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]` line the other crates carry. Add its internal path entries to the root manifest.
3. **Check offline what you can**: `python3 -I scaffold.py …` has no problems; `git init && git add -A && git commit` (a clean first commit of the untouched copy is your baseline to diff against).
4. **Compile bottom-up** (needs Rust 1.95+): `cargo check -p wordcraft-geom`, then `doc`, then `fonts metafile proof`, then `docx docbin formats`, then `layout`, then `render`. Fix only what the compiler reports; don't refactor yet.
5. **Baseline tests**: `cargo test -p …` for the same crates; record failures on the untouched copy so later failures are yours. (Some tests may need `CRAFT_FONTS_DIR` or removed dev-dependencies.)
6. **Write the first end-to-end function** in `viewer-core`: open bytes → `Document` → `layout` → `render_page` → PNG (Part A §5 / Step 5, with the code to copy from `engine/src/io_ext.rs::render_png`). Render three real documents and look at the PNGs.
7. **Commit**, then do the trimming and renaming of Part A Step 13 in small commits, running `cargo check` after each.
8. **Only then** build the TypeScript bindings (Part A §6–§8).

### 16.3 Rules to keep while you create

- **Keep the directory depth** (`crates/<name>/src/…`, `assets/` at the root) until you have changed every `include_bytes!`/`include_str!` path; the scaffold check in §16.1 tells you if you broke one.
- **Change one thing per commit** and run the compiler after each; failures then point at the last change.
- **Keep the original as an oracle**: render the same corpus with the untouched Rust copy and with your modified copy, and compare PNGs. Any difference came from your change.
- **Obey the source's clean-room and asset rules** (`AGENTS.md`): don't add Microsoft/Adobe assets or proprietary fonts; every asset needs an `ATTRIBUTION.md` row.
- **Don't edit the research copy.** Work in your own repo; the research tree is read-only reference.

### 16.4 What to do when something doesn't compile or render right

| Symptom | First check |
|---|---|
| `workspace dependency X not found` | the root manifest lacks that entry; re-run the scaffold or copy the line from the source root |
| `couldn't read …/assets/…` | directory depth changed; re-run the include-path check |
| a test fails on the untouched copy | needs `CRAFT_FONTS_DIR` or a removed dev-dependency; note it and move on |
| text is the wrong font or wraps differently | fonts (Part A Step 7): metric-compatible fonts are missing |
| a page looks wrong | trace the feature (§15.2) to find the stage; compare `inspect` output with the draw list |
| crash on a file | check `docs/` limits and add the file to your hostile-input tests |

### 16.5 Summary of the learning path

1. §15.1 orient (1 hour) → 2. §15.2 trace 3–4 features (a day) → 3. §16.1 scaffold and check offline (minutes) → 4. §16.2 compile and baseline (hours, needs Rust) → 5. first PNG (hours) → 6. trim, rename, then bindings.

The time figures are my estimates for someone comfortable with Rust, not measurements.
