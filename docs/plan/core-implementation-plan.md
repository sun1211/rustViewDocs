# Plan: core functionality in `packages/` (Word, Slides, Sheets)

Sources: `research/wordcraft-study-and-port.md` (§6 contract, §8 TS side, §11 Path B), `research/deckcraft-study-and-port.md`
(§8 contract, §9 show mode, §11 Path B), `research/gridcraft-study-and-port.md` (§6 contract, §7 painting, §10–§11).
Rules: `architect.md` §4 (packages, layers, interfaces, services), `convention.md` (layering, errors, comments, no inline JSX conditions).

## 1. Scope decision (read first)

The research docs describe **Path A**: wrap the Rust engines (WASM / napi / native) behind a TypeScript contract.
This machine has **no Rust toolchain** (`cargo` and `rustc` are absent), so nothing Rust can be built or verified here.
This plan therefore implements everything that is TypeScript, plus **Path B** (a reduced-scope pure-TypeScript engine,
`@viewdocs/engine-ts`) so the whole stack runs and is testable today. Both paths sit behind the **same** `DocumentEngine`
contract in `@viewdocs/core`; the Rust adapters (`engine-wasm`, `engine-napi`, `engine-mobile`) remain Phase R and need no
core change.

Deliberate deviations from the research docs:

| Research doc says | Implemented | Why |
|---|---|---|
| Word/Slides `render()` returns an RGBA `Bitmap` | Handles expose `renderScene()` (vector display list: rect, path, text, image, line); core ships `sceneToSvg()`. `render()` is an **optional** method for engines that rasterise (Rust). | Pure TS has no rasteriser; a display list is paintable by canvas, SVG and Skia. |
| Exact layout from the Rust `layout` crate | Greedy line breaking with an injectable `TextMeasurer` (default: heuristic metrics) | Real fonts are a platform concern; UI packages inject a canvas measurer. |
| Sheet `charts()`, `images()`, `sparklines()` | Not implemented in Phase 1 (listed in §4) | Largest long tail; contract slots exist and return `[]`. |
| Slide animations | Click count is read; build effects are not played; transitions are reported by name | Needs the timeline engine (Rust `anim`). |

## 2. Packages delivered

| Package | Layer | Contents |
|---|---|---|
| `@viewdocs/core` | domain · formats · features · services · stores · wiring · interfaces · errors · log · testing | Models, scene types, `DocumentEngine` contract, format detection, limits, link policy, paged-view, grid-view, render cache, search, outline, slide-show controller, services, vanilla stores, fakes and the engine contract test suite |
| `@viewdocs/engine-ts` | Adapter (pure TS, Path B) | OPC/ZIP reader with hostile-input limits, XML parser, DOCX → paged scenes, PPTX → slide scenes, XLSX → sheet data with number formats and conditional formatting |
| `@viewdocs/node` | Adapter (Node) | `NodeFileSource` (read-only), `viewdocs` CLI (`info`, `text`, `svg`) |

Not created here (need Rust, UI frameworks or native projects): `protocol`, `react`, `ui-dom`, `ui-native`, `engine-wasm`,
`engine-napi`, `engine-mobile`, `fonts`, `tokens`, `i18n`, and the apps. They consume only what `core` exports.

## 3. Phases, each with an acceptance check

| # | Phase | Work (research reference) | Acceptance |
|---|---|---|---|
| 0 | Workspace | pnpm workspace, strict TS (NodeNext, project references), Vitest | `pnpm install && pnpm build && pnpm test` green |
| 1 | Core domain | Models, `Scene`, errors, log, interfaces (Word §6, Deck §8, Grid §6) | typecheck; models used by all packages |
| 2 | Core formats | `detectKind` (ZIP part names, OLE, RTF), support matrix, `OpenLimits`, link classifier (architect §4.3) | unit tests incl. hostile names |
| 3 | Core features | `paged-view`, `grid-view` (prefix sums, windows, freeze, A1 labels, TSV), `render-plan` LRU, `search`, `outline`, `slide-show`, `scene-svg` (Word §8, Grid §7, Deck §9) | unit tests |
| 4 | Core services/stores | `DocumentService` open pipeline (architect §7.1), `RenderService`, `SheetService`, `SearchService`, `OutlineService`, `LinkService`, `SlideShowService`, recents, settings, stores, `connectStores` | tests against `FakeDocumentEngine` |
| 5 | Engine foundation | ZIP with entry/size/ratio limits, XML parser (depth/node caps, no entity expansion), OPC relationships (Word §11 table rows 1–2) | tests with zip bombs, deep nesting, DOCTYPE |
| 6 | Sheet engine | workbook, shared strings, styles, geometry, merges, freeze, hyperlinks, comments, number formats (`numfmt` port, Grid §11), conditional formatting (cellIs, colorScale, dataBar) | numfmt table tests; built-in xlsx fixtures |
| 7 | Word engine | styles inheritance, numbering, runs, hyperlinks, tables, images, sections, layout and pagination (Word §11) | multi-page fixture; outline, find, links |
| 8 | Slides engine | theme/colour map, master → layout → slide inheritance, shapes, groups, pictures, tables, text fit, notes, hidden slides, click counts (Deck §8–§9) | fixture with placeholders and inherited geometry |
| 9 | Node adapter + CLI | `NodeFileSource`, CLI | CLI run against generated files |
| 10 | Contract suite | One suite that any `DocumentEngine` must pass; run against `engine-ts` (and later Rust adapters) | green |

## 4. Known gaps after this plan (tracked, not hidden)

Sheets: charts, images, sparklines, pivot rendering, locale formats, formula recalculation (cached values are shown, per Grid §8).
Word: headers/footers, footnotes, floating (anchored) images laid out as inline, text boxes, comments/tracked-change markup (deleted text is hidden, inserted text shown).
Slides: animations, transitions playback, WordArt, SmartArt, charts, shape rotation, most preset geometries (rect, round rect, ellipse, triangle, diamond, line are drawn; others fall back to a rectangle).
All: password-protected (encrypted) and legacy binary files (`.doc/.xls/.ppt`) are detected and reported with typed errors, not opened.
Phase R: Rust adapters, fidelity oracle against the Rust engines, system and bundled fonts.

## 5. Status (implemented and verified)

All phases 0–10 are implemented. `pnpm build` (strict TypeScript, NodeNext) and `pnpm test` pass: **99 tests, 5 files**
(number formats 45, core 25, engine 17 incl. the contract suite, hostile input 9, CLI 3).

Verified beyond unit tests: the `viewdocs` CLI opened generated `.docx`/`.xlsx`/`.pptx` files; a 3,000-paragraph document
paginated to 172 pages in about 0.13 s; rendered SVG output was inspected visually for a slide and a Word page.

Honest limits of that verification:
- Fixtures are **generated by the tests**, not exported by Microsoft Office. Real-world files will hit cases these do not
  (field codes, floating images, unusual styles). Phase R's corpus comparison against the Rust engines is still needed.
- Text widths use a heuristic measurer unless the host injects a real one, so line breaks differ from Word/PowerPoint.
- ZIP inflation relies on declared sizes plus a ratio check, not a streaming hard cap (hardening item).
- Sheet parsing builds a DOM for each worksheet; very large sheets (millions of cells) need a streaming reader.

Next work (not started): `protocol`, `react`, `ui-dom` (canvas grid painter, scene viewer), then Phase R Rust adapters
behind the same contract, and a real-file corpus.
