# PdfCraft → view-only PDF engine for a TypeScript stack

Source studied: `docs/research/pdfcraft` (PdfCraft v0.18.1, Rust 2024, MIT OR Apache-2.0, revision in [`UPSTREAM.md`](UPSTREAM.md)).
Target: a **view-only** PDF viewer as a fourth document kind (`pdf`) next to Word, Slides and Sheets. Core and engine in
TypeScript ([ADR 0018](../adr/0018-typescript-is-the-engine.md)), Electron desktop, React (TS) web, React Native mobile.

Sibling docs: [`wordcraft-study-and-port.md`](wordcraft-study-and-port.md), [`deckcraft-study-and-port.md`](deckcraft-study-and-port.md),
[`gridcraft-study-and-port.md`](gridcraft-study-and-port.md). Same team conventions (strict layering, byte-slice APIs,
never-panic rules). Two differences matter:

1. **PdfCraft is an editor, and its renderer is borrowed.** PdfCraft is an Acrobat-class suite (edit, forms, signatures,
   redaction, OCR, optimise, preflight). Its page rasteriser is the vendored `hayro` family (`hayro-interpret` → `vello_cpu`);
   its own replacement (`model` + a DisplayList, ADR-0004 there) is a 406-line stub. So the *behaviour reference* for a viewer
   is two layers: PdfCraft's own `cos` / `filters` / `crypt` / `render::text` / `inspect`, and the vendored `hayro-*` crates it
   renders with. About 90 % of PdfCraft (editing, forms, JS, XFA, signing, OCR, printing, the egui UI) is not a viewer.
2. **A PDF page is a paged raster, like Word.** The viewer contract is the Word shape (page sizes, bitmaps, text runs, links,
   outline, find), not the Sheet "data API". The existing `PagedViewer` serves it unchanged.

**How reliable this is:** crate names, file names, line counts (`wc -l`, tests included), constants, enum variants and entry
points were read from the source. Nothing was compiled or run. Statements about Hermes, TS libraries, fidelity and all
estimates are my judgement; verify them with the tests this round adds.

---

## 1. What PdfCraft is

A desktop PDF suite in pure Rust: 35 crates in `crates/` (its `docs/architecture.md`, dated 2026-10-10, still says 31; `prc`,
`prc-render` and others arrived since), 3 apps (egui desktop, CLI + MCP, WASM web) and `xtask`. Reads PDF 1.0–2.0 with any
revision chain, xref tables and streams, hybrid files, object streams, damaged files (repaired and logged) and all standard
security revisions R2–R6. Stage: early (its `docs/gaps.md` history mentions "pre-alpha" and "alpha" gates);
that file ranks "Rendering is borrowed and its fidelity unmeasured" as gap 2 (110–190 h to parity with Acrobat, their estimate).
About 436k lines of Rust sit in `crates/` (`wc -l`, tests included), 147k of them the egui UI.

The viewer pipeline:

```
bytes ─► cos::Document::open_with_password ──► xref (table | stream | hybrid | repair-by-scan) ─► objects (lazy, cached, decrypted on load)
  (hayro_syntax::Pdf::new_with_password is the renderer's own reader of the same bytes)
page tree ─► Page { MediaBox/CropBox, /Rotate, /UserUnit, inherited /Resources, content streams (concatenated) }
hayro_interpret::interpret_page(page, &mut Context, &mut dyn Device)         Device = the drawing contract
  ├─ hayro::render_into(…, RenderSettings{x_scale, y_scale, width, height, x_offset, y_offset, bg_color}) ─► vello_cpu ─► RGBA (tiles = offset + size)
  └─ render::text device (records glyphs, ignores paint) ─► PageText { glyphs[], line_of[], space_before[] } ─► search, selection, copy
inspect() ─► DocInfo { pages, outline, links, annotations, fields, fonts, layers, attachments, transitions }
```

| Stage | Where | Entry point (verified) |
|---|---|---|
| Open | `cos`; `vendor/hayro-syntax` | `Document::open(bytes)`, `Document::open_with_password(bytes, Some(pw))`; `Pdf::new_with_password(data, pw)` falls back to `xref::fallback` (rebuild by scanning `N G obj` headers) when `root_xref` fails. Errors: `CosError::{NotPdf, Syntax, MissingObject, NeedsPassword, WrongPassword, Security, …}`; `LoadPdfError::{Decryption, Invalid}` |
| Objects | `cos::object`, `document/{reader,xref,objects}.rs` | `doc.get(ObjRef)`, `doc.resolve(&obj)`, `doc.dict(&obj)`, `stream.decoded()`; `doc.repair_log()` records every repair |
| Filters | `filters`; `hayro-syntax/src/filter/*` | `decode(chain, data, max_output)`, `decode_tolerant(…)` (returns partial output + `partial` flag); `Filter::{Flate, Lzw, AsciiHex, Ascii85, RunLength, Dct, Jpx, Jbig2, CcittFax, Crypt}`; `Params{predictor, colors, bits_per_component, columns, early_change}` |
| Decrypt | `crypt`; `hayro-syntax/src/crypto/*` | `SecurityHandler::open(EncryptDict, id0, password)`, `decrypt_string/decrypt_stream(num, gen, data, StreamKind)`, `Method`, `Auth`, `Permissions` (RC4 40/128, AESV2, AESV3, SASLprep for R5/R6) |
| Pages | `model`; `hayro-syntax/src/page.rs` | `model::pages(doc)` (inherited attributes resolved, repeated children skipped, 1 GiB inherited-copy budget); `Page::crop`, `rotation`, `user_unit`, `view_matrix`; hayro `Page::base_dimensions` |
| Interpret | `hayro-interpret` | `interpret_page`, `InterpreterSettings{font_resolver, cmap_resolver, warning_sink, render_annotations, hide_comments, ocg_overrides, cancelled, …}`; `Device` trait |
| Fonts | `hayro-interpret/src/font/*`, `hayro-cmap` | `Glyph::{Outline, Type3}`, `Glyph::as_unicode()`; Type 1, TrueType, CFF, CID (Type 0), Type 3, the 14 standard fonts |
| Raster | `hayro`, `vendor/vello_cpu` | `render_into`, `render_size`, `RenderCache`; tiles through the PdfCraft patch `x_offset/y_offset` |
| Text | `render/src/text.rs`, `text/{device,order,search}.rs` | `PageText`, `TextGlyph{text, rect, quad, direction}`, `fold_case`, `PageText::text_of(range)` |
| Navigation | `render/src/inspect/{model,navigation,annotations}.rs` | `OutlineItem{title, page, view: DestView, children, open, color, italic, bold}`, `LinkTarget::{Page(usize, DestView), Uri, SetLayers, RemoteGoTo, Other}`, `DestView::{Top, Xyz, Fit, FitH, FitV, FitR, …}` |

## 2. Crate map: keep, trim, drop

Lines include tests (`wc -l` over each crate's `*.rs`; `render` is 26,065, of which 13,700 are test files).

| Crate | Lines | Verdict | Notes |
|---|---|---|---|
| `cos` | 12.9k | **keep (read side)** | tolerant parser, xref, object streams, repair, encryption on load. The writers (`writer.rs`, 1,062 lines), the copy-on-write overlay and `budget.rs` image budgets are editor/export concerns. Read `parser.rs` (723), `document/{open,reader,xref,objects}.rs`, `security.rs`, `bytes.rs` |
| `filters` | 5.1k | **keep (decode side)** | Flate, LZW, ASCII85, ASCIIHex, RunLength, predictors, CCITT, JBIG2 decode. The JBIG2 *encoder* (`jbig2/symbols.rs`, 1,329 lines) and `encode_g4` are optimiser code: drop |
| `crypt` | 2.1k | **keep (decrypt side)** | standard security handler R2–R6. Drop `create`, `encrypt_*`, `NewEncryption` |
| `model` | 0.4k | keep | page tree + display geometry (`/UserUnit` capped at 75,000, `/Rotate` only multiples of 90) |
| `fonts` | 6.2k | trim | encodings (`encodings.rs`, 275), standard-14 names and metrics (`std14.rs`, `std14_metrics.rs`); the embedding and shaping code is for *writing* text. Metrics are Adobe data (their AGENTS §1.1 lists it as an approved exception): do not copy, use the substitute font's own advances |
| `render` | 26.1k | **keep 4 pieces** | `text.rs`+`text/*` (extraction, order, search), `inspect/{model,navigation,annotations}` (outline, links, destinations). `raster.rs`/`raster/pool.rs` is a threaded render pool around hayro (drop; the engine host owns workers). `system_font.rs`, `reading.rs`, `transition.rs` are UI features |
| `content` | 1.3k | drop | operator parser **with source spans and a serializer** for editing; the viewer uses the lexer in `hayro-syntax/src/content` |
| `engine`, `edit`, `organize`, `redact`, `annot`, `forms`, `xfa`, `js`, `sign`, `create`, `export`, `optimize`, `preflight`, `a11y`, `compare`, `measure`, `ocr`, `print`, `xfdf`, `audit`, `automation`, `oracle`, `testkit`, `platform`, `prc`, `prc-render`, `ui-egui`, `geom` | ≈ 380k | **drop** | editor session and history, annotation builders, AcroForm model and JavaScript (boa), XFA, signing, OCR, redaction, 3-D (PRC), the 147k-line egui UI. Read `annot` only for the appearance-stream rules, `ui-egui` only for page-display behaviour (`docs/page-display.md`) |

Vendored reference crates (`vendor/`, each keeps its upstream licence, Apache-2.0 OR MIT):

| Crate | Lines | Role | Verdict |
|---|---|---|---|
| `hayro-syntax` | 18.3k | PDF reader: `xref.rs` (2,051), `content/mod.rs` (1,505, the operator lexer), `filter/lzw_flate.rs` (1,493), `object/dict.rs` (1,398), `page.rs` (1,091), `crypto/*` (MD5, RC4, AES, SHA-256/384/512) | **the primary syntax reference** |
| `hayro-interpret` | 15.9k at the top two levels of `src/` (29.7k with everything below, mostly generated glyph tables) | content-stream interpreter: `color.rs` (1,556), `x_object.rs` (1,464, images and forms), `interpret/mod.rs` (1,118), `shading.rs` (1,103), `function/{type0,2,3,4}.rs`, `font/{cid,standard_font,true_type,type1,type3,blob}.rs`, `pattern.rs`, `soft_mask.rs`, `ocg.rs`, `gradient.rs` | **the primary rendering reference** |
| `hayro` | 4.0k | `render_into`, `RenderSettings`, device → `vello_cpu` glue | reference for tiles and settings |
| `hayro-cmap` | 3.0k + 392 KB data | CMap parser and the 61 predefined CMaps as compressed binaries (`bcmap/*`) | parser: port; data: **not shipped** (§12) |
| `hayro-jbig2` | 9.6k | JBIG2 decoder | not ported (§12) |
| `vello_cpu`, `vello_common` | 11.1k + 14.9k | SIMD, multi-threaded CPU rasteriser | not ported: the engine has its own rasteriser (§3) |
| `lopdf` | 22.0k | PDF library used by PdfCraft's inspector | drop |

External crates behind the vendored ones (from their `Cargo.toml.orig`): `skrifa` (font outlines: TrueType, CFF, Type 1), `kurbo` (paths), `moxcms` (ICC colour), `flate2`/`miniz_oxide`, `zune-jpeg`, `hayro-ccitt`, `hayro-jpeg2000`, `phf` (generated glyph tables).

Source worth reading for a viewer: about 38k lines of hayro (`hayro-syntax`, `hayro-interpret`, `hayro`) plus about 25k of PdfCraft (`cos`, `filters`, `crypt`, `render/text`, `inspect`), out of about 436k lines in `crates/` and another 100k+ vendored.

## 3. The decision: where pixels are made

PdfCraft draws a page by interpreting the content stream into a `Device` and letting `vello_cpu` paint. The `Device` trait is the seam
(`set_soft_mask`, `set_blend_mode`, `draw_path(path, transform, paint, PathDrawMode)`, `push_clip_path`/`pop_clip_path`,
`push_transparency_group(opacity, mask, blend)`/`pop_transparency_group`, `draw_glyph(glyph, transform, glyph_transform, paint,
GlyphDrawMode)`, `draw_image(image, transform)`, marked-content and annotation brackets). Three ways to get the same seam into
this stack:

| Option | What you build | Verdict |
|---|---|---|
| **A. Interpreter → display list → the engine's own rasteriser (recommended, and chosen)** | A TS content interpreter that records paths, glyph outlines, images and clips in page points; `raster/canvas.ts` (signed-area AA fill, strokes, images) paints them at any scale or tile | Same architecture as Word and Slides (scene → bitmap), same cancellation and tile model, no new runtime dependency, runs on Hermes |
| B. Port `vello_cpu` | A tiling, SIMD rasteriser | 26k lines of Rust that depend on SIMD and threads; the engine already rasterises Word and Slides in TS. Not recommended |
| C. Embed pdf.js or PDFium-WASM | A third-party renderer | pdf.js needs DOM canvas and workers, PDFium is C++/WASM; both break ADR 0018 (one language, pure ESM, Hermes) and need an engine-dependency ADR. Not recommended |

Because the interpreter output is a display list (not pixels), the same data gives **text runs, links and hit boxes** for free: record
glyph placements during the same pass, as `render::text::device` does in PdfCraft. A page is interpreted once and cached; each
`render`/`renderArea` call re-rasterises it (PdfCraft re-interprets per tile; caching the list is the cheaper design).

## 4. Where it goes in the monorepo

No new top-level folder (convention §3). `pdf` is a **document-kind folder** of `@viewdocs/engine-ts`, importing only foundation folders
(`package`, `crypto`, `image`, `fonts`, `raster`); dependency-cruiser gets `pdf` added to its kind-folder rules.

```
packages/core/src/            domain/models (kind "pdf"), interfaces/document-engine (PdfHandle), formats/{detect-kind,support},
                              services/* (3-way branches), testing/* (fake + contract), engineApiVersion 2 (ADR 0021)
packages/engine-ts/src/pdf/   objects, lexer, parser, xref+document, filters, ccitt, crypt, functions, colour,
                              font/{encodings,cff,type1,cmap,font}, path, image, interp, shading, raster, text, page, outline, handle, open
packages/ui-dom, react        PdfScreen (a PagedViewer screen), kind icon/label, More-menu items
apps/desktop                  open-dialog extension list, E2E fixtures and spec
```

## 5. What the viewer engine must contain

| Port | From (reference) | Notes |
|---|---|---|
| Lexer, object parser, indirect objects, streams | `hayro-syntax object/*`, `reader.rs`; `cos parser.rs` | `Length` may be indirect or wrong: fall back to scanning for `endstream`. Nesting capped (`MAX_CONTAINER_DEPTH` 128) |
| Xref: tables (quirky subsections), streams (`/W`, `/Index`), `/Prev` chain (capped at `MAX_XREF_CHAIN_DEPTH` 256), hybrid `/XRefStm`, object streams, header offset, **repair by scanning** | `hayro-syntax xref.rs` (`root_xref`, `fallback`, `fallback_xref_map`), `cos document/{xref,reader}.rs` | Reference hops capped (`MAX_REFERENCE_HOPS` 32). A repair is a `repaired` warning, never a failure |
| Filters | `filters/*`, `hayro-syntax filter/*` | Flate (tolerant: keep partial output), LZW with `EarlyChange`, ASCII85/Hex, RunLength, PNG and TIFF predictors, CCITT G3/G4 (own port of the algorithm); DCT through the engine's JPEG decoder; JPX and JBIG2 reported, not decoded |
| Decryption | `crypt`, `hayro-syntax crypto/*`, `cos security.rs` | R2–R6. Exempt from decryption (spec, as `security.rs` encodes it): the `/Encrypt` dictionary, xref streams, the trailer `/ID`, objects inside an object stream (the stream itself is encrypted). Empty user password is tried first; password only in memory |
| Page tree, inherited attributes, boxes, `/Rotate`, `/UserUnit` | `model`, `hayro-syntax page.rs` | Depth cap `MAX_PAGE_TREE_DEPTH` 256; cycle guard by object number; leaf cap = `maxPages` |
| Content-stream lexer, inline images | `hayro-syntax content/mod.rs` | `MAX_OPERANDS` 256; `EI` found by lookahead (`MAX_EI_CANDIDATES` 256, `MAX_EI_LOOKAHEAD_STEPS` 256) |
| Graphics state, paths, clipping, stroking, dashes | `hayro-interpret interpret/{mod,state,path}.rs`, `context.rs` | `q` depth `MAX_SAVED_STATES` 4,096; nested forms/patterns `MAX_NESTED_INTERPRETATION_DEPTH` 50; page content `MAX_PAGE_CONTENT` 512 MiB |
| Colour spaces: Device*, CalGray, CalRGB, Lab, ICCBased, Indexed, Separation, DeviceN, Pattern | `hayro-interpret color.rs` | Depth cap `MAX_COLOR_SPACE_DEPTH` 32. ICC: the reference converts with `moxcms`; the port uses the profile's component count plus its Device alternate |
| Functions types 0, 2, 3, 4 | `hayro-interpret function/*` | Caps: `MAX_FUNCTION_DEPTH` 64, `MAX_FUNCTION_NODES` 10,000, `MAX_CALCULATOR_OPS` 10,000, `MAX_SAMPLE_VALUES` 2^23 |
| Shadings 1–7, tiling and shading patterns | `shading.rs`, `pattern.rs`, `gradient.rs` | Mesh caps `MAX_MESH_TRIANGLES` 2^20, `MAX_MESH_PATCHES` 2^16 |
| Images: `/Decode`, `/ImageMask`, `/Mask` (colour key and stencil), `/SMask`, bpc 1–16, inline | `x_object.rs` | `MAX_DECODED_IMAGE_BYTES` 64 MiB per image; the engine's `MAX_IMAGE_PIXELS` (40 M) applies too |
| Fonts: simple (Type 1, TrueType, CFF), Type 0 / CID, Type 3, standard 14, `/Encoding` + `/Differences`, `/ToUnicode` | `font/*` | TrueType code → glyph rules: see below. `MAX_CID` 65,535 |
| Soft masks, blend modes, transparency groups, optional content | `soft_mask.rs`, `ocg.rs` (`MAX_VISIBILITY_EXPRESSION_DEPTH` 32) | Knockout and CMYK-isolated groups (PdfCraft patches 39, 67, 70) are fidelity extras: skip |
| Annotations: normal appearance streams (`/AP /N`, state by `/AS`), flags Hidden and NoView, `/Rect` ↔ `/BBox`·`/Matrix` fit | `interpret/mod.rs` (`render_annotations`), `inspect/annotations.rs` | Popups have no appearance; a Highlight without one is drawn from its `/QuadPoints` |
| Outline, destinations, named destinations, links, page labels | `inspect/{model,navigation}.rs`, `cos page_labels.rs` | Remote actions are *not followed* (convention §11.4) |
| Text extraction: glyphs → lines → words, search | `render/src/text/*` | Fold case so `İ ı I i` match (`fold_case`); reuse core's `findInText` |

**TrueType code → glyph rules** (`hayro-interpret font/true_type.rs`, `TrueTypeFont::map_code`; ISO 32000 §9.6.5.4): for a font flagged
non-symbolic with an encoding, take the glyph *name* from `/Encoding` and look it up as Unicode in the (3,1) cmap, then through
the (1,0) cmap with the MacRoman inverse, then through the `post` names; for a symbolic font use the (3,0) cmap trying `code`,
`0xF000+code`, `0xF100+code`, `0xF200+code`, and the (1,0) cmap only for codes the (3,0) table does not map (PdfCraft patch #4156 fixed
this order). A CFF-flavoured font maps names through its charset.

**Fonts not embedded.** The 14 standard fonts and unknown families use `InterpreterSettings.font_resolver`; the reference's defaults are
Foxit CFF `.pfb` files in `hayro-interpret/assets/` (licence not verified: do not copy). The repo's rule (convention §11.7) is
the metric-compatible OFL pack: Helvetica/Arial → Liberation Sans, Times → Liberation Serif, Courier → Liberation Mono; Symbol and
ZapfDingbats → the bundled symbol faces by Unicode. This is exactly `fonts/font-db.ts` (`SUBSTITUTES`, `glyphFallback`).

## 6. The TypeScript contract

A new handle, shaped like `WordHandle` without layout modes:

```ts
export interface PdfHandle extends HandleBase {            // HandleBase: info, warnings, missingFonts, dispose()
  readonly kind: "pdf";
  readonly pageCount: number;
  pageSize(index: number): SizePt;                          // points, after /Rotate, cropped to CropBox, × /UserUnit
  setView(view: PdfView): void;                             // PdfView = { paper }: light | dark | sepia
  render(req: PageRenderRequest, signal?: AbortSignal): Promise<Bitmap>;
  renderArea(req: AreaRenderRequest, signal?: AbortSignal): Promise<Bitmap>;   // tile for high zoom
  hitTest(page: number, pt: PointPt): Hit | undefined;
  selectionRects(from: Pos, to: Pos): readonly { page: number; rect: RectPt }[];
  textRuns(page: number): readonly TextRun[];
  text(range?: { from: Pos; to: Pos }): string;
  find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]>;
  outline(): readonly OutlineItem[];                        // bookmarks → { kind: "page", index }
  links(page: number): readonly LinkRegion[];               // url | page
}
```

| Contract | Reference |
|---|---|
| `open` (+ `NeedsPasswordError` / `WrongPasswordError`) | `cos::Document::open_with_password`; `CosError::{NeedsPassword, WrongPassword}` |
| `info` (title, author) | the trailer `/Info` dictionary (`hayro-syntax metadata`): text strings are PDFDocEncoding or UTF-16BE |
| `pageSize` | `model::Page::{crop, rotation, user_unit, view_matrix}` |
| `render`, `renderArea` | `interpret_page` + `render_into` (`x_offset`, `y_offset`, `width`, `height`) |
| `textRuns`, `text`, `find`, `hitTest`, `selectionRects` | `render::text::{PageText, TextGlyph}`; `fold_case` |
| `outline`, `links` | `inspect::{OutlineItem, Link, LinkTarget, DestView}` |
| `warnings`, `missingFonts` | `doc.repair_log()`, `InterpreterSettings.warning_sink`, `FontQuery::Fallback` |

Adding the kind is a contract change: [ADR 0021](../adr/0021-pdf-document-kind.md), `engineApiVersion` 1 → 2, the fake and the contract suite (convention §11.1).

## 7. Painting

What the rasteriser must reproduce (each item is a `Device` call or an interpreter rule in the reference):

- **Paths** `m l c v y h re`; fill rules non-zero and even-odd (`f f* B B* b b*`); `W`/`W*` clips that intersect (`push_clip_path`). The reference draws
  axis-aligned rectangles through `draw_rect`: a rectangle clip is just a box in the port.
- **Strokes**: width, caps, joins, miter limit, dash array and phase; a zero width is the thinnest line the device draws.
- **Text** as glyph outlines at the text matrix: render modes 0–7 (fill, stroke, both, invisible, and the four that also clip), character, word (only for the single-byte code 32), and horizontal spacing, rise, `TJ` adjustments, vertical writing (`/WMode 1`, `/W2`, `/DW2`).
  `d0`/`d1` Type 3 glyphs run their content stream; `d1` means "uncoloured" (use the fill colour).
- **Images**: any affine placement of the unit square (rotation and skew included), sampling that does not alias on large downscales, stencil masks painted with the fill colour, `/Decode`, colour-key masks, `/SMask`.
- **Shadings** (`sh` fills the clip; pattern type 2 fills a path): axial, radial (with extend), function-based; meshes (types 4–7) last.
- **Tiling patterns** (coloured and uncoloured): render one cell, repeat it.
- **Transparency**: constant alpha `ca`/`CA`, the separable blend modes (Multiply, Screen, Overlay, Darken, Lighten, …), luminosity and alpha soft masks, group alpha.
- **Page background**: white paper (PDF has none); paper themes (dark, sepia) remap *document* colours as Word does with `mapColor`. Images are left alone.
- **Annotations** after the page content, in the order stored, with the matrix of §8.4.1 of the spec (`/Rect` ↔ transformed `/BBox`).
- **Geometry**: `base matrix = [scale 0 0 -scale …]` from the crop box, `/Rotate` and `/UserUnit`; the display list is stored in points with the origin at the top left, y down, like every other scene in the engine.

The painter has no PDF logic of its own beyond that: clips, paints and sampling are decided in the interpreter and the display list.

## 8. Editing, forms, scripts and signatures: do you need them?

No (view-only, convention §0 rule 3). What *is* shown:

| Feature | In the reference | In the viewer |
|---|---|---|
| Form fields (`/Widget`) | AcroForm model, calculation, JavaScript | **Drawn from their stored `/AP /N` appearance** (with `/AS` selecting a state). Not interactive, not recalculated; `/NeedAppearances` fields without a stream show nothing |
| JavaScript, XFA | boa interpreter, FormCalc, XFA layout | **Never executed or rendered** (convention §11.4). Dynamic XFA documents show their "please use Reader" fallback page, as the file stores it |
| Signatures | PAdES, validation | Appearance stream only; no validation, no trust claims |
| Comments and markup | create and edit | Drawn from appearance streams; popups not drawn |
| Layers (`/OC`) | toggle UI, `ocg_overrides` | Default configuration (`/OCProperties /D`: `/BaseState`, `/OFF`) respected; no toggle UI |
| Attachments, 3-D, rich media, sound, video | listed, extracted, `prc-render` | Ignored |
| Links | resolved, remote files opened in a tab | `http`/`https`/`mailto` through core's link policy; in-document destinations navigate; `GoToR`, `Launch`, `JavaScript` and all other actions are **dropped** |
| Redaction annotations | apply and verify | Drawn as stored (the file may or may not already have removed the content) |

## 9. Step-by-step: build the engine

**P0, spec and ADR.** Write ADR 0021; add `pdf` to the plan with feature ids `F-PDF-01…` (convention §15). Record the reference revision in `UPSTREAM.md`.

**P1, syntax** (`pdf/objects, lexer, parser, document, filters, ccitt`). Milestone: open a classic-xref file, an xref-stream + object-stream file, a hybrid file, and a file with a broken xref; decode Flate/LZW/A85/AHx/RL with predictors; hostile tests (xref loop, `/Prev` cycle, deep nesting, decompression bomb, huge `/Length`).

**P2, security** (`pdf/crypt`). Milestone: RC4-40, RC4-128, AESV2 (R4), AESV3 (R5 and R6) files open with the empty user password, with a given password, and fail with `NeedsPasswordError`/`WrongPasswordError`.

**P3, pages and fonts** (`pdf/page`, `pdf/font/*`, `fonts/truetype` extension for raw cmap access). Milestone: glyph outlines for embedded TrueType, CFF (Type1C and OpenType), Type 1 (`eexec`), Type 3 and the 14 standard fonts through the font pack.

**P4, interpreter and rasteriser** (`pdf/interp`, `pdf/colorspace`, `pdf/functions`, `pdf/image`, `pdf/shading`, `pdf/raster`; `raster/canvas` gains even-odd fill, clip masks and blend functions). Milestone: a generated page with every operator family renders to known pixels.

**P5, text, links, outline, handle** (`pdf/text, outline, handle, open`). Milestone: the contract suite passes for a PDF; find, selection and copy return the page text.

**P6, core and UI**: kind plumbing in core services, protocol, React hooks, `PdfScreen`; desktop open dialog; E2E.

**P7, hardening**: hostile corpus, a bounded work budget per page (operators, bytes, glyphs), time budget through the host's deadline.

## 10. Path map: Rust to TypeScript

| Rust piece | Rust dependency | TS choice |
|---|---|---|
| Flate | `flate2` + `miniz_oxide` | `fflate` (already approved), driven through its streaming `Inflate` so a corrupt tail keeps the bytes decoded so far |
| LZW, ASCII85, ASCIIHex, RunLength, predictors | in-house | in-house ports (≈ 400 lines) |
| JPEG (DCT) | `zune-jpeg` | `image/jpeg.ts` (baseline + progressive), extended where PDF needs it (CMYK/YCCK, Adobe transform marker) |
| JPEG 2000, JBIG2 | `hayro-jpeg2000`, `hayro-jbig2` | **not ported**: a warning and an empty image (gaps §12) |
| CCITT G3/G4 | `hayro-ccitt` | in-house port of T.4/T.6 |
| Crypto | in-house `md5`, `rc4`, `aes`, `sha*` | `crypto/{rc4,aes,hash}.ts` already hold MD5, RC4, AES-CBC decrypt and SHA-1/256/384/512; AES-CBC *encrypt* is added (R6 key hashing needs it) |
| Font outlines | `skrifa`, `read-fonts` | `fonts/truetype.ts` (glyf) + new `pdf/font/cff.ts` (Type 2 charstrings) and `pdf/font/type1.ts` (eexec, Type 1 charstrings) |
| Paths | `kurbo` | `pdf/path.ts` (move/line/cubic command arrays, flattening under a transform) |
| CMaps | `hayro-cmap` + embedded `bcmap` | in-house parser for embedded CMaps and `ToUnicode`; Identity-H/V built in; the 61 predefined CMaps are **not shipped** |
| ICC colour | `moxcms` | not ported; component count + Device alternate |
| Glyph names → Unicode | `phf` tables generated from the Adobe Glyph List | compact in-house table (Latin, punctuation, Greek, ligatures) plus `uniXXXX` / `uXXXX` forms |
| CPU raster | `vello_cpu` | `raster/canvas.ts` |

## 11. Risks and checks

1. **Hostile input first.** A PDF is the most attacked format. Every count from the file is capped before allocation: xref entry counts and `/Size`, object-stream `/N`, `/Length`, image dimensions (`width × height × components` against the engine's pixel cap), decoded stream bytes (`MAX_PAGE_DECODED` 256 MiB in the reference; the port uses the open limits), operator count per page, form-XObject depth, `q` depth, function nesting, mesh sizes, glyph count. Cyclic structures (page tree, xref `/Prev`, form → form, pattern → pattern, `/Parent` chains, outline `/Next`, name trees) are cut by seen-sets and depth caps.
2. **Fidelity is unmeasured even in the reference** (gap 2). Expect differences from Acrobat in anti-aliasing, hinting, CMYK conversion and overprint; the port has no ICC engine. Treat the port's own renders as the golden oracle, not Acrobat.
3. **Fonts**: non-embedded fonts are substituted (metrics from `/Widths`, glyphs from Liberation), so layout is exact and letter shapes differ. CJK documents that do not embed their fonts have no glyph source in the bundled pack (the reference needs `system_font.rs` or craft-fonts); they show blanks plus a `fonts-substituted` warning.
4. **Codecs not ported**: JPEG 2000 and JBIG2 images draw as empty (warning `image-skipped`). CCITT is ported. Scanned documents using JBIG2 or JPX will look blank.
5. **Predefined CJK CMaps** (`UniJIS-UCS2-H`, `GBK-EUC-H`, `90ms-RKSJ-H`, …) are 392 KB of data that the project would have to review and attribute; only Identity-H/V and embedded CMaps work. Text in such fonts is drawn only when the font embeds a CMap or uses Identity.
6. **Performance**: a page with 100 k path segments or large images must stay cancellable. The interpreter is synchronous; budgets (operators, bytes) bound it and the host's deadline recycles the worker. Large images are decoded once per page list and shrunk by area averaging before sampling.
7. **Transparency groups** are approximated: group alpha is applied per object, isolated/knockout semantics are not reproduced (PdfCraft's own patches 39, 67 and 70 exist because hayro got these wrong).
8. **Licensing**: PdfCraft and hayro are MIT OR Apache-2.0 (verified in their manifests); ported code keeps the notices. Do **not** copy: the Foxit `.pfb` fonts in `hayro-interpret/assets/`, the `CGATS001Compat-v2-micro.icc` profile, the standard-14 metrics (Adobe data), ArtCraft/PdfCraft branding (`docs/brand/`, a trademark licence). The repo's clean-room rules (their AGENTS §2) apply to anything Acrobat-specific; this port reads only public specifications and the permissive sources above.
9. **Encrypted files**: the empty user password opens most "owner-locked" PDFs; permissions flags (print, copy) are read but **not enforced** by this viewer (it never writes; copy-restriction is a policy question for the owner). Document this in the UI copy if it is ever surfaced.
10. **Mobile**: memory for a 40 M-pixel image is 160 MB RGBA; the port decodes images lazily at draw time and caps pixels per image by platform limits.

## 12. What the first port deliberately leaves out

JPEG 2000 and JBIG2 decoding; predefined (non-Identity) CMaps; ICC colour management; mesh shading types 6–7 when time-boxed (approximated); knockout and CMYK-isolated transparency groups; overprint; halftones and transfer functions; Type 1 hints (ignored: the rasteriser does not grid-fit); layer toggling UI; form interaction, JavaScript and XFA; digital-signature validation; page transitions (`/Trans`), thumbnails (`/Thumb`) and articles; linearised-file fast paths (a linearised file simply opens like any other).

## 13. Suggested order and estimates

My estimates, one developer familiar with PDF and TS. Not measured.

| Phase | Outcome | Estimate |
|---|---|---|
| P0 | ADR, plan ids, reference revision, this study | 0.5 day |
| P1 syntax + filters | objects, xref (all forms + repair), filters, hostile tests | 3–4 days |
| P2 security | R2–R6 | 1–1.5 days |
| P3 fonts | TrueType/CFF/Type 1/Type 3/std-14, encodings, CMap | 4–6 days |
| P4 interpreter + raster | colour, functions, images, shadings, patterns, clips, blend | 6–9 days |
| P5 text, links, outline, handle | contract suite green | 2–3 days |
| P6 core + UI + E2E | kind plumbing, `PdfScreen`, desktop, tests | 3–4 days |
| P7 hardening | hostile corpus, budgets, goldens | 2–3 days |

## 14. Where to look in the source

`docs/architecture.md` · `docs/pdf-spec-parity.md` (clause-by-clause status) · `docs/gaps.md` (gap 2: rendering) · `docs/page-display.md` ·
`crates/cos/src/{parser,security,bytes,page_labels}.rs`, `crates/cos/src/document/{open,reader,xref,objects}.rs` · `crates/filters/src/{lib,flate,lzw,predictor,ascii85,asciihex,runlength,ccitt}.rs` ·
`crates/crypt/src/lib.rs` · `crates/model/src/lib.rs` · `crates/render/src/{raster,text}.rs`, `crates/render/src/text/{device,order,search}.rs`, `crates/render/src/inspect/{model,navigation,annotations}.rs` ·
`vendor/hayro-syntax/src/{xref,page,pdf}.rs`, `…/content/mod.rs`, `…/filter/*.rs`, `…/crypto/*.rs`, `…/object/{dict,stream,string}.rs` ·
`vendor/hayro-interpret/src/{interpret/mod,context,color,x_object,shading,pattern,gradient,soft_mask,ocg,device}.rs`, `…/function/*.rs`, `…/font/{mod,cid,standard_font,true_type,type1,type3,blob}.rs` ·
`vendor/hayro/src/lib.rs` (`RenderSettings`) · `vendor/hayro-cmap/src` · `vendor/README.md` (the list of PdfCraft patches to hayro, each one a bug the upstream renderer had).

## 15. Status of the port (what was built and what the tests show)

Built in the first round: `packages/engine-ts/src/pdf/` (about 7,100 lines of TypeScript: syntax and repair, filters, security
handler R2–R6, interpreter, fonts, colour, images, shadings, patterns, text, outline, `PdfHandle`), small additive changes to
`crypto/aes.ts` (CBC encryption, needed by the R6 password hash only), `fonts/truetype.ts` (raw cmap lookups, lenient parse) and
`raster/canvas.ts` (coverage-mask clips, blend functions, Gouraud triangles), the `pdf` kind through core (ADR 0021,
`ENGINE_API_VERSION` 2), and `PdfScreen` in `ui-dom` on the shared paged viewer. Feature ids and their status are in
[`plan/pdf-view-plan.md`](../plan/pdf-view-plan.md).

**Checked**

- Engine: 112 PDF tests (syntax 39, rendering 32, fonts 19, text 12, hostile input 10) plus the shared contract suite run against a
  PDF with and without a password. Core: 8. `ui-dom`: 6. Whole workspace: 52 files, 618 tests pass, and `pnpm check`
  (typecheck, lint, boundaries, comment rule, trace, assets) passes.
- The engine's output for every existing Word, Excel and PowerPoint fixture is byte-identical with and without the changes to
  `engine.ts`, `fonts/truetype.ts` and `raster/canvas.ts` (reverted to `HEAD` for the comparison; `apps/desktop/e2e/digest-engine.mjs`,
  20 of 20 digests equal). `crypto/aes.ts` only gains an encrypt function and was kept.
- Desktop end-to-end, against the built Electron app: 16 PDF scenarios plus the console-error check pass (open and pixels, a
  landscape page, navigation, search and match case, copy, outline with an explicit and a named destination, links and blocked
  schemes, tiles at very high zoom, paper colours, layouts, More menu and properties, password, repair notice, damaged file, a
  PDF saved as `.docx`, recents). The full suite ran 143 of 148; the five failures are visual baselines of the Word report (below).

**Not shown by these tests**

1. **No outside corpus.** Every PDF in the tests comes from the in-repo writer (`test/fixtures/pdf.ts`). It was written from the
   specification by the same hand as the reader, so a misreading would be on both sides. Real files from other producers (Word,
   LaTeX, Chrome, scanners, old Acrobat) are the next check.
2. **Encryption is self-consistent only.** The writer derives keys with the engine's own hash, RC4 and AES code, so the tests prove
   the two halves agree, not that they match files made by Acrobat or qpdf. Independent vectors are still needed.
3. **CCITT fax.** The make-up and terminating code tables were typed from the standard and are checked against hand-built
   streams and prefixes only, not against real fax images.
4. **Fidelity is unmeasured** (as in the reference): no comparison with another renderer; the tests assert pixels of simple known
   content (colours, positions, coverage), not agreement with Acrobat or pdf.js on real pages.
5. **Speed is unmeasured** on large real documents; the interpreter is synchronous and bounded by budgets only.

**Still out (see §12)**: JPEG 2000 and JBIG2 images (drawn as empty with an `image-skipped` warning), predefined CJK CMaps,
ICC profiles (read by component count), overprint, isolated and knockout transparency groups, forms, scripts, signatures.

**Visual baselines of the Word report.** `08-visual` fails five scenarios (F-DESK-143, 144, 145, 150, 151); 144 and 145 are knock-on
failures of 143 (it stops before it closes the report), and 151 of 150. They are not caused by the PDF work: the engine output is identical with and without it, and
the baselines were captured at `889715d`, before three later Word-rendering commits (`1b86c31`, `dc6878d`, `f1d7adb`). The
fixture's table declares only a top border, which the current renderer draws; the stored images show a full box. Review the new
images and refresh with `node e2e/run.mjs --spec=08-visual --update-baselines` from `apps/desktop`. Adding PDF to the home
screen changes no baseline beyond tolerance.

