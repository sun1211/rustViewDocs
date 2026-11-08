# Study: full core functionality from WordCraft, DeckCraft and GridCraft

Inputs: `research/wordcraft-study-and-port.md`, `research/deckcraft-study-and-port.md`,
`research/gridcraft-study-and-port.md` (feature lists in §3 of each, contracts in §6/§8, TS steps in §8/§11/§10),
`architect.md` (§4.4 interfaces, §4.5 capabilities, §4.6 services, §9.1 formats), `convention.md` (all rules).
Previous plan: `plan/core-implementation-plan.md` (Phase 1 of this work, done).

This study does three things: (1) lists every feature the three engines offer a viewer, with an id used by tests
(convention §15 coverage contract), (2) audits the current `packages/` against the convention and the architecture,
(3) fixes the order of work. Status values: **done**, **partial** (what is missing is named), **todo**, **out** (with the
reason and where it is decided).

---

## 1. Constraint that shapes everything

**Update 2026-11-01: [ADR 0018](../adr/0018-typescript-is-the-engine.md) makes TypeScript the engine.** The Rust
engines are the read-only behaviour reference (revisions in `research/UPSTREAM.md`); `@viewdocs/engine-ts` is the
product engine, not a temporary adapter. Items that §5 below left "for the Rust engine" are now porting work in
`engine-ts`, tracked in §8.

History: when this study was written the architecture said Office files are parsed only in the Rust engine, and the
machine had no Rust toolchain, so `engine-ts` was introduced as a stopgap by ADR 0016 (now superseded). It already
implemented the same `DocumentEngine` contract (architect §4.4), returned bitmaps through its own software
rasteriser and TrueType renderer (ADR 0008), and ran the same `document-engine.contract.ts` suite, which is why the
switch needed no change in core.

---

## 2. Feature inventory (ids are referenced by tests: `[F-…]` in the test name)

### 2.1 Word (WordCraft §3)

| Id | Feature | Engine reference | Status before | Target |
|---|---|---|---|---|
| F-WORD-01 | Open `.docx/.docm/.dotx/.dotm` | `docx` reader | done | keep |
| F-WORD-02 | Styles, themes, style inheritance (docDefaults → styles → direct) | `doc::resolve` | done | keep |
| F-WORD-03 | Paragraph: indents, spacing, alignment, keep-with-next, page-break-before, shading | `layout::para` | done | keep |
| F-WORD-04 | Tabs with leaders (dot, hyphen, underscore) and right/center/decimal tab alignment | `layout::para` tabs | partial (left stops only) | done |
| F-WORD-05 | Paragraph borders | `layout::para` borders | todo | done |
| F-WORD-06 | Widow/orphan control | `layout` pagination | todo | done |
| F-WORD-07 | Lists: decimal, letters, roman, bullets, multi-level, restarts | `doc::numbering` | done | keep |
| F-WORD-08 | Tables: grid, spans, vertical merge, shading, borders, header rows repeated on each page, rows split across pages | `layout::table` | partial (no repeat, no split) | done |
| F-WORD-09 | Sections: page size, margins, orientation, continuous/next-page | `layout::section` | done | keep |
| F-WORD-10 | Columns (multi-column sections) | `layout::columns` | todo | done |
| F-WORD-11 | Headers/footers (default, first page) with PAGE/NUMPAGES | `layout::hdrftr` | done | keep |
| F-WORD-12 | Footnotes at page bottom; endnotes at document end | `layout::notes` | partial (no endnotes) | done |
| F-WORD-13 | Inline pictures (PNG, JPEG, GIF, BMP) | `docx::drawing`, `image` | done (bytes only) | decode + draw |
| F-WORD-14 | Floating pictures and text boxes (anchored) | `layout::float` | partial (drawn inline) | position by anchor, no wrap |
| F-WORD-15 | Hyperlinks (external, bookmark), bookmarks | `doc` links | done | keep |
| F-WORD-16 | Table of contents (shown from cached field result) | fields | done (cached runs) | keep |
| F-WORD-17 | Tracked changes and comments: "Markup" vs "No Markup" display | `ViewMode`, review | partial (no markup view) | done |
| F-WORD-18 | Field codes toggle | `LayoutOptions.field_codes` | todo | done |
| F-WORD-19 | View modes Print / Web / Read; dark and sepia paper | `ViewMode`, `render` paper | todo | done |
| F-WORD-20 | Outline (headings tree) | `layout::outline` | done | keep |
| F-WORD-21 | Hit test, selection rectangles, text(range), find | `layout::hit` | partial (find only) | done |
| F-WORD-22 | Password-protected `.docx` (Agile and Standard encryption) | `docx::crypto` | todo | done |
| F-WORD-23 | Legacy `.doc` (Word 97-2003 binary: text, paragraphs, character formatting) | `docbin` | todo | done (text + basic formatting) |
| F-WORD-24 | `.rtf`, `.odt`, `.html`, `.md`, `.txt` import | `formats` | todo | done (structure + basic formatting) |
| F-WORD-25 | Missing-font report | `fonts` substitution | todo | done |
| F-WORD-26 | Equations (OMML), WordArt, hyphenation, bidi/vertical text | `layout`, `metafile`, OMML | todo | equations and bidi done (§8.1); complex-script shaping waits for ADR 0019; WordArt, hyphenation and vertical text **out** (§5) |
| F-WORD-27 | Charts and SmartArt in documents (inline and anchored), drawn from vector primitives | `layout` graphic frames, chart crate | todo | done (§8) |
| F-WORD-28 | Page borders (from the page edge or around the text) | `layout::page::page_border_rules` | todo | done (§8.1) |
| F-WORD-29 | Line numbers (start, count by, distance, restart per page/section/continuous, suppressed paragraphs) | `layout::flow::line_numbers` | todo | done (§8.1) |
| F-WORD-30 | Drop caps (dropped through n lines, or in the margin) | `layout` ParaLayout.drop_cap | todo | done (§8.1) |
| F-WORD-31 | Text watermarks (Word's VML watermark shape in a header) | `docx` vml_watermark, `render` draw_watermark | todo | done (§8.1) |
| F-WORD-32 | EMF and WMF pictures in documents | `metafile` crate | todo | done (§8.1) |
| F-WORD-33 | Text boxes, shapes and groups in documents (`wps` shapes, `wpg` groups, `wpc` canvases; text laid out inside the box; `mc:AlternateContent`) | `docx` read/story/drawing.rs, `layout` text-box stories | todo | done (§8.1) |
| F-WORD-34 | Contextual spacing (`w:contextualSpacing`: no space between neighbours of the same style) | `layout::boxes` paragraph_spacing, `layout::flow` merge_gap | todo | done (§8.1) |
| F-WORD-35 | Table styles and borders: per-edge borders (table, inside lines, cell), conditional formatting (header row, banding, first/last row and column), cell margins, vertical alignment, exact row heights, table alignment | `doc::table_style`, `layout::table` | todo | done (§8.1) |
| F-WORD-36 | VML drawings: pictures, text boxes, rectangles, ovals, lines, groups, horizontal rules, OLE previews, picture watermarks | `docx` read/story/vml.rs | todo | done (§8.1) |
| F-WORD-37 | Character formatting: small capitals, character spacing and scale, raised/lowered text, theme fonts, Symbol/Wingdings characters | `docx` rPr, `layout` runs | todo | done (§8.1) |
| F-WORD-38 | Nested fields; HYPERLINK and REF/PAGEREF `\h` fields as links (table-of-contents entries) | `docx` read/story/fields.rs | todo | done (§8.1) |
| F-WORD-39 | Odd/even headers and footers, page-number restart and format, page colour, floating objects in headers and footers | `layout::hdrftr`, `docx` settings | todo | done (§8.1) |
| F-WORD-40 | List label formatting and separator (w:suff); consecutive bordered paragraphs drawn as one box | `doc::numbering`, `layout::para` | todo | done (§8.1) |
| F-WORD-41 | Characters a font lacks drawn from another bundled font, dingbats as lookalikes | `fonts` fallback | todo | done (§8.1) |
| F-WORD-42 | Floating tables (w:tblpPr) and text frames (w:framePr): positioned, text wrapped around them | `layout::float` | todo | done (§8.1) |
| F-WORD-43 | Underline styles (double, thick, dotted, dashed, wavy, words only) and underline colour | `render` decorations | todo | done (§8.1) |
| F-WORD-44 | Automatic hyphenation (en, de, it, pl patterns; zone, limit, capitals), soft hyphens, automatic paragraph spacing, document grid lines, words never broken at a formatting change | `proof::hyphen`, `layout::boxes`, `layout::grid` | todo | done (§8.1) |
| F-WORD-45 | VML paths and shapetype formulas, VML flips, flipped pictures | `docx` read/story/vml.rs | todo | done (§8.1) |
| F-WORD-46 | Linked text boxes (story continues from box to box); text clipped at a text box's edge | `docx` link_text_boxes, `layout` text boxes | todo | done (§8.1) |
| F-WORD-47 | Turned text (rotated and vertical text boxes) in the text layer: selection, hit testing, copy | core `selection`, ui-dom text layer | todo | done (§8.1) |
| F-WORD-48 | Wingdings 2/3 and Webdings mapped; text set in symbol fonts; bundled symbol faces (Noto Sans Symbols 2, Noto Sans Math) | `doc::symbol_fonts`, fonts | todo | done (§8.1) |

### 2.2 Slides (DeckCraft §3)

| Id | Feature | Engine reference | Status before | Target |
|---|---|---|---|---|
| F-SLIDES-01 | Open `.pptx/.ppsx/.potx` | `pptx::import_checked` | done | keep |
| F-SLIDES-02 | Theme colours/fonts, colour map, master → layout → slide inheritance | `model::resolve` | done | keep |
| F-SLIDES-03 | Text: runs, bullets, numbering, alignment, insets, anchoring, autofit, fields, hyperlinks | `text` | done | keep |
| F-SLIDES-04 | Preset shapes, custom geometry, connectors, groups | `geom` | partial (~25 presets) | ~60 presets |
| F-SLIDES-05 | Fills: solid, gradient (linear), picture, pattern; outlines with dashes and arrowheads | `render` fills | partial (solid, mid-stop gradient) | linear gradient + picture fill + arrowheads |
| F-SLIDES-06 | Pictures with crop | `render` pictures | partial (no crop) | done |
| F-SLIDES-07 | Tables with styles | `render` tables | partial (approximate style) | keep |
| F-SLIDES-08 | Charts in slides | `render` charts | todo | done (shared chart primitives with sheets) |
| F-SLIDES-09 | Notes, sections, hidden slides, comments | `model` | partial (no comments) | done |
| F-SLIDES-10 | Slide show: hidden slides, click steps, custom shows, loop, auto-advance timings | `anim::ShowState` | partial (clicks counted only) | done |
| F-SLIDES-11 | Per-shape entrance/exit/emphasis animations driven by click steps, frame(t) | `anim::Timeline` | todo | done (appear, fade, fly-in, wipe, zoom; others fall back to appear) |
| F-SLIDES-12 | Transitions rendered at t ∈ [0,1] | `render_transition` | todo | done (2-D kinds §8; card-based 3-D kinds and Morph §8.1; particle 3-D kinds cross-fade) |
| F-SLIDES-13 | Media items (audio/video bytes + rectangle) | `Presentation.media` | todo | done |
| F-SLIDES-14 | Hit test, text runs, links (url, slide jump, actions), find, outline | `place_slide` | done | keep |
| F-SLIDES-15 | Missing-font report, embedded fonts | `fonts::missing_fonts` | todo | report only |
| F-SLIDES-16 | Effects (shadow, glow, soft edge, reflection, 3-D), Morph, WordArt warp | `render` effects | todo | outer shadow (§8), glow, soft edges, reflection (§8.1) done; 3-D, Morph and WordArt warp **out** (§5) |
| F-SLIDES-17 | SmartArt (from the drawing saved with the diagram) | pptx diagram fallback | todo | done (§8) |
| F-SLIDES-18 | EMF and WMF pictures on slides | `metafile` crate | todo | done (§8.1) |

### 2.3 Sheets (GridCraft §1, §7)

| Id | Feature | Engine reference | Status before | Target |
|---|---|---|---|---|
| F-SHEET-01 | Open `.xlsx/.xlsm/.xltx`, CSV/TSV | `xlsx::read_xlsx`, `read_csv` | done | keep |
| F-SHEET-02 | Number formats (sections, conditions, colours, dates, fractions, scientific) | `numfmt` | done | keep |
| F-SHEET-03 | Geometry: widths, heights, hidden lines, freeze panes, merges, gridlines, headings, RTL, zoom | `model` | done | keep |
| F-SHEET-04 | Styles: fonts, fills, borders, alignment | `model::Style` | done | keep |
| F-SHEET-05 | Conditional formatting: cell value, text, colour scales, data bars, icon sets, top/bottom, average, duplicates, expressions | `engine/cf.rs` | partial (no icon sets, no expressions) | done |
| F-SHEET-06 | Hyperlinks, comments | `engine/links.rs` | done | keep |
| F-SHEET-07 | Images, charts as primitives, sparklines | `chart::render`, `render_sparkline` | done | keep |
| F-SHEET-08 | Outline groups (row/column levels, collapsed state) | `engine/outline.rs` | todo | done |
| F-SHEET-09 | Tables and auto-filters (shown, not applied) | model tables | todo | done |
| F-SHEET-10 | Defined names | model names | todo | done (for recalc) |
| F-SHEET-11 | Optional recalculation (off by default) with a function library | `calc`, `functions` | todo | done (~120 common functions) |
| F-SHEET-12 | Password-protected workbooks (Agile, Standard) | `xlsx::decrypt` | todo | done |
| F-SHEET-13 | `.ods`, legacy `.xls` (BIFF8), `.xlsb` | `read_ods`, `read_xls`, `read_xlsb` | todo | done (values, strings, formats, merges, sizes, comments; conditional formats from ODS) |
| F-SHEET-14 | Find, cell info (formula, raw, formatted, note) | display | done | keep |
| F-SHEET-15 | Pivot rendering, slicers, form controls, data validation UI | engine | todo | **out** (§5) |

### 2.4 Cross-cutting (architect §4.3, §4.6; convention §11)

| Id | Feature | Status before | Target |
|---|---|---|---|
| F-CORE-01 | Detection (`formats/detect`) incl. OLE/encrypted, RTF, ODF, HTML, text | partial | done |
| F-CORE-02 | Supported-format matrix as data (`formats/support`) | partial | done (§9.1) |
| F-CORE-03 | Named limits (`maxFileBytes`, `maxOpenMillis`, `maxPages`, `maxBitmapSide`, `maxRenderScale`, `maxCellWindow`, `maxSearchResults`, `maxMediaBytes`) | partial (different names) | done |
| F-CORE-04 | Link policy | done | keep |
| F-CORE-05 | Paged view in whole device pixels (`planBitmap`, `layoutPages` with the pixel ratio), render plan, tiles, LRU bitmap cache by bytes | partial (no tiles) | done |
| F-CORE-06 | Grid view with branded units | partial | done |
| F-CORE-07 | Selection service (pointer → position, rectangles, copy) | todo | done |
| F-CORE-08 | Search, outline, slide-show services | partial | done |
| F-CORE-09 | View service (zoom, layout mode, theme, markup) | todo | done |
| F-CORE-10 | Font service (register pack, report missing) | todo | done |
| F-CORE-11 | Settings (zod-validated, unknown keys preserved), recents | partial | done |
| F-CORE-12 | Capabilities (`PlatformCapabilities`, `EngineCapabilities`) | todo | done |
| F-CORE-13 | Typed errors per convention §10 and `describeError → { key, params }` | partial | done |
| F-CORE-14 | Log facade with allow-listed context and `redact` | partial | done |
| F-CORE-15 | Stores (zustand/vanilla) + `connectStores` | partial | done |
| F-CORE-16 | Testing: fakes for every interface, `document-engine.contract.ts`, `compareImages` | partial | done |
| F-CORE-17 | Cancellation (`AbortSignal`) and deadlines on open/render/find/recalc | todo | done |
| F-CORE-30 | Tab order rules: successor on close, wrap-around stepping | todo | done |
| F-CORE-31 | Notification rules: levels, durations, folding repeats, visible cap | todo | done |

---

## 3. Audit of the current packages against the convention and the architecture

| Rule | Where it is broken now | Fix |
|---|---|---|
| §0.2, §11.1, §18: no Office parsing outside the engine | `@viewdocs/engine-ts` | ADR 0016, then ADR 0018 (TypeScript is the engine) |
| §0.5, §6 dependency table: `node → core` only | `@viewdocs/node` depends on `engine-ts` and ships a CLI | move the developer CLI to `tools/viewdocs-dev` (ADR 0017); `apps/cli` stays Phase 7 |
| §3 layout: `turbo.json`, `.nvmrc`, `.npmrc`, `.editorconfig`, `.gitattributes`, `eslint.config.js`, `.dependency-cruiser.cjs`, `CLAUDE.md`, `AGENTS.md`, `docs/README.md`, `docs/adr/` | missing | add |
| §2 TS flags: `exactOptionalPropertyTypes` | off | on |
| §5.1 core compile guard: `lib: ["ES2022"]`, `types: []`, `ambient.d.ts` | core uses `@types/node` and ES2023 | fix |
| §5.8 manifests: version `0.0.0`, `exports` with subpaths, `sideEffects: false` | single `.` export, `0.1.0` | fix |
| §7: no `null` | `hitTest` returns `null` | `undefined` |
| §7: `readonly` data, JSDoc on every export, `assertNever` | partial | fix |
| §7: units say their space (`…Pt`, `…Px`, `…Css`), conversions in `paged-view/coordinates.ts` and `grid-view/units.ts` | missing | add branded types and the two modules |
| §7: async open/render/search/recalc accept `AbortSignal` | missing | add |
| §9 naming: kebab files, `core/src/features/grid-view/` folders, `document-engine.contract.ts`, tests mirror paths | flat files | restructure |
| §10 error classes (`UnsupportedFormatError`, `NeedsPasswordError`, …), `describeError → { key, params }` | one `ViewDocsError` with codes; English strings | typed classes; keys in `@viewdocs/i18n` |
| §11.2 limit names and caps on window/search/media | different names, no caps | fix |
| §11.4 policies: `confirmLargeFile`, `requestPassword(req)`, `showWarnings` | partial | fix `ViewInteraction` |
| §12 fakes: `FakeClock`, `ScriptedViewInteraction`, contract suites per interface | partial | add |
| §13 log: `log.info(message, context)` allow-list, `redact` before sinks | partial | fix |
| §15 coverage contract `[F-…]` ids in test names, `pnpm check:trace` | missing | add ids + `tools/check-trace.mjs` |
| §16 tokens and i18n packages | missing | add `@viewdocs/tokens`, `@viewdocs/i18n` (data) |
| §17.1 commits: **no co-author or AI trailers** | earlier commits had a trailer | stop adding it |
| architect §4.4 contract: `engineApiVersion`, `detect`, `registerFonts`, bitmaps, `setView`, `renderArea`, `selectionRects`, `text(range)`, `media`, `show`, `objects`, `info/warnings/missingFonts` | different shape | realign (one breaking change, engineApiVersion 1) |

---

## 4. Order of work

| Step | Content | Exit check |
|---|---|---|
| 1 | Repo conformance (tooling files, ESLint §8 + no-console, dependency-cruiser, tsconfig flags, manifests, ADRs) | `pnpm check` runs typecheck, lint, boundaries, comments |
| 2 | Core realignment: domain units, errors, log, interfaces (§4.4), limits, capabilities, features folders, services (§4.6), zod settings, zustand stores, testing fakes and contract suites | core tests with fakes |
| 3 | `@viewdocs/fonts` OFL pack + `@viewdocs/tokens` + `@viewdocs/i18n` | manifest + attribution checks |
| 4 | engine-ts: rasteriser (paths, text via TrueType outlines, images via PNG/JPEG decoders), new contract surface, contract suite | `document-engine.contract.ts` green |
| 5 | Word completion (F-WORD-04…25) | tests per id |
| 6 | Slides completion (F-SLIDES-04…15) | tests per id |
| 7 | Sheets completion (F-SHEET-05…13) incl. recalc | tests per id |
| 8 | Encryption and other formats (F-WORD-22…24, F-SHEET-12…13) | tests per id + hostile cases |
| 9 | Update `architect.md` §13 migration map, plan status, README | docs match code |

`@viewdocs/protocol`, `@viewdocs/react` and `@viewdocs/ui-dom` are UI/transport layers, not core functionality; they are
the next plan after this one and are not started here (convention §1: apps are not created before their phase).

---

## 5. Out of scope for this round, with reasons

| Feature | Why not now | Where it is decided |
|---|---|---|
| Word charts/SmartArt/OMML/WordArt/EMF-WMF, drop caps, hyphenation, line numbers, bidi and vertical text, page borders, watermarks | each is a large engine subsystem (WordCraft `layout` 36k lines, `metafile` 3.6k); ported step by step in `engine-ts` (§8) | ADR 0018 |
| Slide effects (blur shadows, glow, 3-D), Morph, SmartArt, WordArt warp, EMF/WMF | DeckCraft `render` effects need a filter pipeline; ported step by step (§8) | ADR 0018 |
| Pivot rendering, slicers, form controls | GridCraft itself reads but does not fully draw them | research GridCraft §12.4 |
| Encrypted `.pptx`, legacy `.ppt`, `.odp` | not supported by the engines either | architect §14.2 |
| ~~Encrypted legacy `.doc`/`.xls` (RC4)~~ | done in §8.1; `.xls` XOR obfuscation still refused | §8.1 |
| Text shaping for complex scripts (Arabic, Indic), CJK line-break rules | needs a shaping engine (`harfbuzzjs` candidate) | ADR 0018 §6, own ADR |
| ~~Rust adapters (`engine-wasm`, `engine-napi`, `engine-mobile`)~~ | dropped: TypeScript is the engine | ADR 0018 |

---

## 6. Verification

- Each feature id above has at least one test named `[F-…] …` (`pnpm check:trace`).
- `document-engine.contract.ts` runs against `engine-ts` (and later every Rust adapter).
- Hostile cases (truncation, zip bombs, deep XML, out-of-grid cells, bad relationships, wrong passwords, broken CFB
  chains, oversized BIFF records) produce typed errors only.
- Golden images: the first page/slide of each generated fixture is rasterised and compared with `compareImages`
  (tolerance recorded); the goldens are generated by `tools/golden-generator` from the pinned engine.

---

## 7. Status after this round (2026-11-01)

The "Target" column of §2 is now the status. Every id below has at least one `[F-…]` test (`pnpm check:trace`). The
**out** id F-SHEET-15 is listed in `tools/trace-exemptions.json` with its §5 reason (F-WORD-26 and F-SLIDES-16 have
tests since §8.1).

| Group | Done | Reduced (what is missing) |
|---|---|---|
| Word | F-WORD-01…22, 25, 27 (§8) | F-WORD-14 (updated §8): tight and through wrapping behave like square. F-WORD-23 (`.doc`): text, paragraphs, tables, hyperlink fields, the style sheet, fonts and inline pictures; floating drawn objects are not drawn. F-WORD-24 (`.rtf/.odt/.html/.md/.txt`): structure and basic formatting |
| Slides | F-SLIDES-01…10, 13, 14, 17 (§8) | F-SLIDES-11 and F-SLIDES-12 (updated §8, §8.1): card-based 3-D transitions and Morph are drawn; the particle and
curl ones (ripple, vortex, honeycomb, shred, fracture, crush, peel off, page curl, airplane, origami) cross-fade. F-SLIDES-15: embedded fonts load (plain or uncompressed EOT); MicroType Express-compressed ones do not. F-SLIDES-16: outer shadows, glow, soft edges and reflections; no inner shadows, 3-D or WordArt warp |
| Sheets | F-SHEET-01…10, 12, 14 | F-SHEET-11: about 145 functions; array results spill (§8). F-SHEET-13 (`.ods/.xls/.xlsb`): values, strings, formulas (ODS), number formats (xlsb), merges, sizes, hidden lines, freeze (xls, xlsb), comments (all three), conditional formats (ODS only); no charts from these formats |
| Core | F-CORE-01…17 | — |

### 7.1 Verification on 2026-11-01

| Check | Result |
|---|---|
| `pnpm typecheck` (core, engine-ts, node, tokens) | clean |
| `pnpm lint` (ESLint flat config, §8 rules, no `console`, no `null`) | clean |
| `pnpm check:boundaries` (dependency-cruiser) | no violations, 195 modules |
| `pnpm check:comments` (§7.1, now also covers `tools/**/*.mjs`) | OK |
| `pnpm check:trace` | OK, 74 ids, 3 exempt |
| `pnpm check:assets` (font pack hashes, attribution) | OK |
| `pnpm test` | 23 files, 281 tests pass |

§6 says goldens come from `tools/golden-generator` and the pinned engine. That is not done: there is no Rust
oracle on this machine. Rendering is covered by pixel probes in the engine tests and by tile-versus-full-page
`compareImages` checks.

---

## 8. Porting round after ADR 0018 (2026-11-01)

With TypeScript as the engine, the reduced and out-of-scope items of §7 are porting work in `engine-ts`. This round:

| Id | What changed | Reference |
|---|---|---|
| F-SLIDES-11 | Animation state now has separate x/y scale, rotation, a clip box in the shape's own space and patterned masks; effects move relative to the shape's box. Added split, box, circle, diamond, plus, wheel, wedge, blinds, checkerboard, random bars, dissolve, strips, peek, float, rise, grow & turn, swivel, bounce, expand, stretch, spinner; emphases spin, grow/shrink and transparency keep their end state, teeter and wave play. | `$DECKCRAFT anim::effects`, `model::anim::ANIMATIONS`, `pptx::maps` subtypes |
| F-SLIDES-12 | Transitions read their option (`orient`, `dir`, `spokes`, `thruBlk`, p15 `prst`); push/pan, cover, uncover/pull/reveal and wipe follow the direction (diagonals included); split/doors/window in and out; circle, diamond, plus, wheel/clock (spokes, counter-clockwise), wedge, blinds, checker, comb, strips, random bars, dissolve, zoom in/out, flash and fades through black. 3-D transitions (cube, gallery, vortex, …) still cross-fade. | `$DECKCRAFT anim::transition`, `model::anim::TRANSITIONS` |
| F-SLIDES-16 | Outer shadows on shapes and pictures: offset, direction, blur (three box passes), colour with alpha. Glow, soft edges, reflection and 3-D are still reported, not drawn. | `$DECKCRAFT` render effects |
| F-SLIDES-17 | SmartArt is drawn from the `dsp:drawing` part saved with the diagram, inside its frame, as one hit area and one animation target. | pptx diagram fallback |
| F-WORD-27 | Charts (shared chart renderer) and SmartArt (the slide renderer's drawing code) inside `w:drawing`, inline or anchored; SmartArt text joins the page text layer. Path data is now translated command by command, which also fixes pie charts embedded in slides at an offset. | `$WORDCRAFT layout` graphic frames |
| F-WORD-14 | Square, tight and through wrapping keep text out of the object's box plus its wrap distances; lines beside the box get indents, and move below it when less than 48 pt would remain. Tight and through wrap like square (no contour wrap). | `$WORDCRAFT layout::float` |
| F-SHEET-11 | Array results spill into neighbouring cells on recalculation; occupied cells give `#SPILL!`; spills of the previous pass are cleared first. | `$GRIDCRAFT calc` dynamic arrays |

Verification after this round: `pnpm check` clean (typecheck, lint, boundaries with the new engine layering rule,
comments, trace with 76 ids and 2 exemptions, assets) and `pnpm test` 25 files, 296 tests.

### 8.1 Remaining backlog, in the order planned

| Item | Ids | Size | Notes |
|---|---|---|---|
| **Done:** RC4 and RC4 CryptoAPI for `.doc` and `.xls`, Word XOR obfuscation | F-WORD-22, F-SHEET-12 | S–M | `crypto/rc4.ts`; `.xls` XOR obfuscation refused; see `issue/porting-follow-ups.md` |
| **Done:** embedded fonts (`.odttf` in docx, `.fntdata` in pptx), per-document font database | F-WORD-25, F-SLIDES-15 | S–M | MicroType Express and CFF faces not loaded; see `issue/porting-follow-ups.md` |
| **Done:** text watermarks | F-WORD-31 | S | picture watermarks and other VML shapes are not drawn; see `issue/porting-follow-ups.md` |
| **Done:** drop caps | F-WORD-30 | S | the framed cap paragraph becomes a floating letter on the next paragraph; its size is the stored run size |
| **Done:** line numbers | F-WORD-29 | S | numbers body paragraph lines only (not table cells, headers or notes), like the reference |
| **Done:** page borders | F-WORD-28 | S | `drawPageBorders`; offset from the text by default (schema), the reference always uses the page edge |
| **Done:** EMF/WMF pictures in documents and slides | F-WORD-32, F-SLIDES-18 | M–L | `image/metafile.ts` (port of `$WORDCRAFT metafile`); gaps in `issue/porting-follow-ups.md` |
| **Done:** text boxes, shapes and groups; contextual spacing | F-WORD-33, F-WORD-34 | M | `word/shapes.ts` reads `wps`/`wpg`/`wpc` and `mc:AlternateContent`, the shared DrawingML drawer draws them, `layoutTextBox` lays the text out; VML shapes still open; see `issue/porting-follow-ups.md` §12 |
| **Done:** view-fidelity round: tables, VML, character formatting, fields, sections, lists, glyph fallback | F-WORD-35 … F-WORD-41 | L | see `issue/porting-follow-ups.md` §13 for what is still open |
| **Done:** view-fidelity round 2: floats, underlines, hyphenation, spacing, grid, VML paths, linked/clipped boxes, turned text, symbol fonts | F-WORD-42 … F-WORD-48 | L | see `issue/porting-follow-ups.md` §13 |
| **Done:** `.doc` style sheet, font table and inline pictures | F-WORD-23 | M | floating drawn objects still skipped; see `issue/porting-follow-ups.md` |
| **Done:** `.ods` annotations and calcext conditional formats; `.xls` notes; `.xlsb` comments | F-SHEET-13 | M | not in the reference; written from ODF 1.3, [MS-XLS] and [MS-XLSB]. `.xls`/`.xlsb` conditional formats need a binary formula decoder; see `issue/porting-follow-ups.md` |
| **Done:** colour emphases (fill/font/line/object colour, colour pulse, complementary, darken, lighten, desaturate, bold flash) and motion paths; effects on one shape compose | F-SLIDES-11 | M | `scene/tint.ts`, `slides/motion.ts`; gaps (paragraph builds, easing, path rotation) in `issue/porting-follow-ups.md` |
| **Done:** glow, soft edges, reflection on shapes and pictures | F-SLIDES-16 | M | `drawWithEffects` in `scene/render-scene.ts` (effect layer per item); gaps in `issue/porting-follow-ups.md` |
| **Done:** equations (OMML): fractions, scripts, radicals, n-ary operators, delimiters, functions, limits, accents, bars, boxes, group characters, equation arrays, matrices, phantoms; inline and display | F-WORD-26 | L | `word/math.ts` (reference layout without a math font); gaps in `issue/porting-follow-ups.md` |
| **Done:** bidi (UAX #9, reduced) and right-to-left Word paragraphs | F-WORD-26 | M | `fonts/bidi.ts`; shaping (Arabic joining, Indic) needs `harfbuzzjs`: ADR 0019 **proposed**, **Owner**; see `issue/porting-follow-ups.md` |
| **Done:** 3-D transitions from projected layers (flip, cube, box, rotate, orbit, gallery, conveyor, switch, doors, window, ferris, fly-through, fall over, drape, curtains, wind, prestige) and Morph (matched shapes move and resize) | F-SLIDES-12 | L | `slides/transition3d.ts`, `slides/morph.ts`; the other 3-D kinds and Morph's geometry/text morphing in `issue/porting-follow-ups.md` |

Verification after §8.1 (2026-11-02): every backlog row is done, with its remaining gaps in
`issue/porting-follow-ups.md`. `pnpm check` clean (trace: 82 ids, 1 exemption, F-SHEET-15) and `pnpm test`
32 files, 334 tests.
