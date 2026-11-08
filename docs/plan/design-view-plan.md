# Plan: view FigCraft files (sixth document kind)

Inputs: [`research/figcraft-study-and-port.md`](../research/figcraft-study-and-port.md) (what to port and from where),
[ADR 0023](../adr/0023-design-document-kind.md) (the contract change), `convention.md` (§11.6 engine rules, §15 coverage contract).

Scope: **view only**. Open a `.figcraft` archive (or its `document.json`), draw each top-level frame of every document page as a screen, zoom, scroll, thumbnails, search and copy
text, the outline (document pages and their screens), paper themes. No editing, no saving, no export, no prototype playback, no history, no external reads. Figma `.fig` files are the second input of this kind
([ADR 0024](../adr/0024-figma-fig-files.md), ids F-FIG-18 to 21). The other formats FigCraft imports (SVG, REST JSON, Sketch, Penpot) are **out** (study §11).

Status values: **done**, **partial** (what is missing is named), **todo**, **out** (with the reason in the study §11).

## 1. Feature inventory (ids are referenced by tests: `[F-FIG-nn]` in the test name)

| id | Feature | Reference | Status |
|---|---|---|---|
| F-FIG-01 | Open `.figcraft` (zip of `document.json`) and plain `document.json`; header check, typed errors for a newer version, a missing document and non-FigCraft data; archive limits | `format::read`, `Unpacked` limits | done |
| F-FIG-02 | Kind detection by content (zip with `document.json`, JSON with `"format": "figcraft"`), format matrix row, file dialog filter | `format::EXTENSION`, `FORMAT` | done |
| F-FIG-03 | Screens as pages: every top-level node of every document page, sized to its box, over its page's canvas colour; skipped slices and hidden nodes | `doc::Document::pages` | done |
| F-FIG-04 | Shapes: rectangles with per-corner radii, ellipses with arcs and donuts, polygons and stars, lines, vector networks with regions and tangents | `geom`, `doc::geometry::shape_path` | partial: corner smoothing and per-vertex radii are not honoured |
| F-FIG-05 | The scene walk: node transforms (translate, rotate, scale, flip), nesting, frame clipping, hidden and zero-opacity nodes | `render::draw::draw_layer` | done |
| F-FIG-06 | Paints: solid, linear, radial, angular and diamond gradients through the handle frame, paint opacity and visibility, image paints (fill and fit) | `render::paint::prepare` | partial: image crop, tile and filters, and pattern paints are not drawn (fill, fit and stretch are) |
| F-FIG-07 | Strokes: weight, inside, center and outside alignment, per-side weights, caps, joins, miter limit, dashes | `render::draw::stroke_area` | partial: arrowheads and variable-width strokes draw as plain strokes |
| F-FIG-08 | Opacity and blend modes as isolated layers; mask nodes mask the layers above them | `render::draw::{draw_layer, draw_masked}` | partial: the non-separable blend modes draw as Normal; pass-through groups are ordinary groups |
| F-FIG-09 | Effects: drop shadow (offset, blur, spread, colour, blend), inner shadow, layer blur, background blur; glass approximated; noise and texture reported | `render::{shadow, blur, backdrop}` | partial: glass is a background blur only; noise, texture and progressive blur are reported, not drawn |
| F-FIG-10 | Boolean operations (union, subtract, intersect, exclude) | `render::boolean` | partial: operands combine as coverage, so strokes of a boolean node are not drawn |
| F-FIG-11 | Text: single-style text nodes with wrapping inside the stored box, alignment, line height, letter spacing, case, decoration, fills | `text::layout`, `render::draw_content` | partial: one style per node, no shaping, bidi, variable fonts, lists or text on a path |
| F-FIG-12 | Components, component sets and instances as stored (materialised children) | `doc::NodeKind::Instance` | done |
| F-FIG-13 | Text runs, hit test, selection, copy and find | `text` | done |
| F-FIG-14 | Outline: document pages with their screens; document properties (name, pages, screens) | `doc::Document` | done |
| F-FIG-15 | View: paper themes, zoom, tiles, thumbnails through the paged viewer | shared | done |
| F-FIG-16 | Hostile input: named limits (archive size, nodes, depth, vertices, paints, effects), cycles in the node graph, typed errors, no execution, no external read | `format` limits | done |
| F-FIG-17 | UI: design screen (sidebar with thumbnails and outline, search, go-to, status bar, More menu), file chip, recents, open flow | `ui-dom` | done |
| F-FIG-18 | Open Figma `.fig` files: a zip holding `canvas.fig` or a bare canvas; deflate and zstd chunks inflated within a cap; the kiwi schema and message decoded with bounded depth, counts and values; FigJam refused; typed errors for damaged and hostile data; detection by content, `fig` format row | `format::fig` (`import`, `kiwi`), ADR 0024 | done |
| F-FIG-19 | Figma scene: document pages without the internal canvas, sections looked through, top-level frames as screens; transforms, clipping, solid, gradient and image paints, effects and blend modes from the stored layers; stored fill and stroke outlines drawn as the editor resolved them, stored boolean results | `format::fig::map` (`layer`, `paint`) | partial: shared styles and variable modes are not applied (stored paints are drawn); image crop and tile; non-separable blend modes |
| F-FIG-20 | Figma text: the glyph outlines and line layout the file stores (with per-run fills and decorations), runs for search, copy and selection; the design engine's own layout when none is stored or it is stale | `format::fig::map::text` | partial: no shaping or mixed fonts in the fallback layout; text on a path is not drawn |
| F-FIG-21 | Component instances: layers expanded from the main component; override rows and derived-layout rows matched by id path (current ids and old override keys, outer instances win, stale layout of resized nested instances ignored); component property values for visibility, text and instance swaps; recursion and missing mains handled | `format::fig::map::component` | partial: slots, and constraint fitting of resized instances that store no layout |

## 2. Order of work

1. Docs and plumbing: this plan, ADR 0023, `UPSTREAM.md`, kind in core (models, interface, detect, support, fake, contract).
2. Engine foundation: display-list additions (backdrop blur filter, boolean op).
3. Engine reading and lowering: archive and model, shapes, paints, strokes, clips, layers, effects, masks, booleans, text.
4. Engine surface: handle, outline, runs, open dispatch.
5. Core services and UI: services branches, React store, `DesignScreen`, More menu.
6. Tests: unit per feature id, contract suite, hostile corpus, UI tests, desktop E2E.

## 3. Status

First round complete: ids 01 to 17 (FigCraft files). Ids 18 to 21 (Figma `.fig`, ADR 0024) are covered by `packages/engine-ts/test/figma-read.test.ts`, `figma-scene.test.ts`, `packages/core/test/formats/detect-kind.test.ts` and one E2E scenario in `12-design.spec.mjs`. All 17 first-round ids have unit tests; the user-visible ones (01, 03 to 17) also have scenarios in `apps/desktop/e2e/specs/12-design.spec.mjs` (14 scenarios, all passing in
the real app). 10 ids are **done**, 7 are **partial** (the gap is named in the table), none is todo. `pnpm check` and `pnpm test` pass. Known gaps, not in the id list: fidelity against FigCraft
itself was never measured; no file from the real editor other than the five examples was tried; SVG and the other import formats are out of scope (study §11).
