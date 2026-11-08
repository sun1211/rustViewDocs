# FigCraft → view-only interface-design engine for a TypeScript stack

Source studied: `docs/research/figcraft` (FigCraft 0.15.0, Rust 2024, MIT OR Apache-2.0, revision in [`UPSTREAM.md`](UPSTREAM.md)). Target: a **view-only**
viewer for FigCraft documents (`.figcraft`) as a sixth document kind (`design`) next to Word, Slides, Sheets, PDF and vector art. Core and engine in
TypeScript ([ADR 0018](../adr/0018-typescript-is-the-engine.md)), Electron desktop, React (TS) web, React Native mobile.

Sibling docs: [`pdfcraft-study-and-port.md`](pdfcraft-study-and-port.md), [`vectorcraft-study-and-port.md`](vectorcraft-study-and-port.md) and the Word, Slides and Sheet
studies. Same team conventions. Three differences matter:

1. **FigCraft is a Figma-class design editor, and its file stores the *result* of the editor's engine.** Auto layout, component instances and variable modes are
   computed by the editor and **written into the document**: every node carries its resolved `transform`, `width` and `height`; an instance's children are stored
   materialised under it; a paint bound to a colour variable stores the colour of the mode the node is in (`bound` only records the link). The reference renderer
   (`crates/render/src/draw.rs`) draws from those stored values and never reads `layout`, `child_layout`, `bound` or `var_modes`. A viewer therefore needs **no layout
   engine, no instance resolver and no variable system**: it draws the stored scene. (The examples confirm it: the same Ridgeline home screen is stored twice, once in
   Light and once in Dark, with different stored fills.) This is what makes the port feasible: `crates/layout` (3.4 k lines) and most of `crates/doc` are not needed.
2. **The scene is a tree of frames with per-node transforms, not a flat list of artboard objects.** Each node has a box `(0, 0, width, height)` in its own space, a
   `transform` into its parent, fills and strokes as lists of paints, effects (shadows, blurs, glass), a corner model and a clip flag. Drawing is a recursive walk with
   a transform stack and an isolated layer per node that has an effect, opacity or blend mode: the same model as the vector kind's `lower.ts`, so the engine reuses the
   PDF display list and rasteriser and the `shader` paint, `group` op, blur and text outline code that the vector kind added.
3. **A page is a top-level frame (a screen), not the Figma "page".** A document has pages (a canvas each) that hold many top-level nodes laid out on an infinite plane.
   The paged viewer shows one **screen per page**: every top-level node (frame, component, component set, section) of every document page is a viewer page, sized to
   its box, over its document page's canvas colour. The outline groups them by document page.

**How reliable this is:** crate names, file names, line counts (`wc -l`, tests included), enum spellings and field names were read from the source and from the five example
documents in `examples/` (unzipped and surveyed with a script). Nothing was compiled or run (there is no Rust toolchain in this task); fidelity statements are my judgement,
checked by eye against the reference's README images. The claim in point 1 (the renderer ignores layout and variables) was verified by reading `draw.rs`, `paint.rs` and
searching the render crate; it was **not** verified against files from the real editor with unusual layouts.

---

## 1. What FigCraft is

A desktop and web design tool in pure Rust: 17 crates in `crates/` (about 330 k lines with tests: `engine` 122 k, `ui-egui` 89 k, `format` 45 k, `doc` 15 k, `render` 13.6 k,
`collab` 10 k, `collab-net` 9.5 k, `text` 9 k, `svg` 6.5 k, `mcp` 4.5 k, `layout` 3.4 k, `plugin` 2.9 k, `pdf` 2.8 k, `pathops` 2.6 k, `color` 2.4 k, `vectordrawable` 2.4 k,
`geom` 1.2 k), apps (egui desktop, CLI, web, collaboration server) and `xtask`. Stage in its own words: **early alpha**. Its rules (`AGENTS.md`): clean-room, no panics in
shipped code, every asset recorded, fonts only through the optional `CRAFT_FONTS_DIR`.

The pipeline a viewer needs:

```
bytes ─► zip? ─► document.json (+ images/<sha256>, thumbnail.png, versions/*, branches/*, library)      plain JSON (document.json alone) also opens
JSON ─► { format: "figcraft", version: 1, name, pages: [ids], nodes: { "<id>": Node }, styles, variables, imageIndex, … }
Node = { id, name, type, parent?, children?, transform[6], width, height, fills[], strokes[], stroke{weight,align,sides,caps,join,dashes}, effects[], corners, clip,
         blend, opacity, visible, is_mask, … kind fields: characters/style (text), network (vector), op (booleanOp), start/sweep/inner (ellipse), count/inner_ratio (star) }
render::draw_node ─► per node: culls ─► isolated layer if effects / opacity / blend ─► draw_content: fills, children (clipped), strokes ─► layer effects ─► composite
```

| Stage | Where | Entry point (verified) |
|---|---|---|
| File | `format` | `read` (zip of `document.json`, `images/<sha256>`, optional `versions/`, `branches/`, library); plain JSON also opens; reading is lenient (`Document::repair`); limits `MAX_MEMBER` 512 MiB, `DOCUMENT_RATIO` 16, `MAX_UNPACKED` 6 GiB (2 GiB on wasm) |
| Model | `doc` | `Document { pages, nodes (persistent map), styles, variables, images }`, `Node`, `NodeKind`, `Paint`, `Effect`, `VectorNetwork`, `TextStyle` |
| Geometry | `geom`, `doc/geometry.rs` | shape outlines: rounded and smoothed rectangles, ellipse arcs and donuts, polygons and stars, `VectorNetwork` → paths and regions |
| Paint | `render/paint.rs`, `color` | `prepare`: solid; linear, radial, angular, diamond gradients through a unit-space handle frame (`from`, `to`, `width`); image paints; patterns |
| Layers and effects | `render/draw.rs`, `shadow.rs`, `blur.rs`, `backdrop.rs`, `glass.rs`, `fx.rs` | isolated layers, drop and inner shadows, layer blur, background blur, glass, noise, texture |
| Booleans | `render/boolean.rs`, `pathops` | union, subtract, intersect, exclude of the operands' outlines |
| Text | `text` | font database, shaping, line layout (`layout.rs`: baseline = line top + (line height − (ascent + descent)) / 2 + ascent), glyph outlines |

### 1.1 What the examples contain (measured with a script over the five `document.json` files)

| File | Size | Nodes by type | Paints | Effects |
|---|---:|---|---|---|
| `ridgeline-app` | 58 KB | 122 frames, 79 text, 78 vectors, 24 instances, 18 rectangles, 12 ellipses, 8 components, 3 component sets, 3 stars, 1 section | solid, linear, radial | drop shadow ×12 |
| `ridgeline-design-system` | 44 KB | 119 frames, 131 text, 45 components, 40 vectors, 18 rectangles, 5 ellipses, 3 component sets, 1 slice | solid, linear | drop shadow ×5 |
| `ridgeline-onboarding` | 45 KB | 79 frames, 24 text, 21 vectors, 13 rectangles, 5 ellipses | solid, linear | drop shadow ×6 |
| `ridgeline-studio-dashboard` | 60 KB | 109 frames, 94 text, 29 vectors, 16 rectangles, 11 ellipses, 5 lines, 4 stars | solid, linear | drop shadow ×9 |
| `glass-and-vectors` | 52 KB | 27 frames, 25 text, 24 ellipses (arcs and donuts), 10 vectors, 6 boolean ops, 3 rectangles, 1 line, 1 star | solid, linear, radial, angular | drop shadow, **background blur ×7, layer blur ×4, glass ×1** |

Totals over all examples: 813 solid paints, 75 linear, 23 radial, 1 angular gradients; no image paint, no mask, no pattern; effects: 48 drop shadows, 7 background blurs, 4 layer
blurs, 1 glass. Every example is a zip with `document.json` and `thumbnail.png` (no `images/`, no history). Text is everywhere (353 nodes, one style each, "Inter" Regular/Medium/
SemiBold/Bold, which the repository does not ship). The reference's README images of these files are the visual oracle (§15).

---

## 2. Crate map: keep, trim, drop

| Crate | Lines | Verdict | What the viewer takes |
|---|---:|---|---|
| `format` | 44.6 k | **port the reader only** | zip → `document.json`, image members, plain JSON, the version and size limits. Writers, library, versions, branches, REST/`.fig`/Sketch/Penpot importers and exporters: dropped. |
| `doc` | 15.2 k | **port the read model** | nodes, kinds, paints, strokes, effects, corners, text style, vector network and regions, boolean op, pages. Styles, variables, prototype, comments, boards, handoff, versions: dropped (their *effects* are already in the stored values). |
| `render` | 13.6 k | **port the semantics** | the layer rules, fills, strokes (alignment, sides, dashes), clip, shadows, blurs, backdrop blur, masks, booleans. Retained canvas, level-of-detail splatting, caches, outline mode, glass shader (approximated), noise and texture: not ported. |
| `text` | 9.2 k | **trim** | line box rules, case transforms, letter spacing, alignment, wrapping, decoration, outlines from the engine's font pack. Shaping, bidi, variable fonts, on-path text, lists: not ported. |
| `color` | 2.4 k | **port a few pieces** | blend mode names, gradient stop sampling. ICC/profile, LCH/OKLCH/HSL editing, named colours: dropped. |
| `layout` | 3.4 k | **drop** | the results are in the file (§0 point 1). |
| `geom` | 1.2 k | **port** | rounded corners, ellipse arcs, star and polygon builders. |
| `pathops` | 2.6 k | **trim** | outline stroke is done by the display list's stroker; booleans are done on pixels (§6). |
| `svg`, `pdf`, `vectordrawable` | 6.5 k / 2.8 k / 2.4 k | **drop** | exporters and the SVG importer. |
| `engine`, `ui-egui`, `mcp`, `collab`, `collab-net`, `plugin` | 245 k | **drop** | editing, commands, UI, sync, plug-ins. |

No new package is needed: zip through the engine's `OpcPackage` (`fflate`), images through the engine's decoders, rasterising through `Canvas`.

---

## 3. The decision: where pixels are made

Same as the vector kind (ADR 0022): lower the document to the display list that `pdf/raster.ts` rasterises. Features needed beyond what the vector kind already added
(`shader` paint, `group` op with blur, shadow, inner glow and feather filters, soft-mask `invert`, `Canvas.drawLayer`, `raster/blur.ts`):

1. **A `backdropBlur` group filter**: the pixels already on the target under the group's shape are copied, blurred, and drawn under the group's content (the reference's
   `backdrop.rs`). The group op reads the target canvas, which the rasteriser has at hand.
2. **A `boolean` display op**: operands are rendered to coverage planes and combined (union, subtract, intersect, exclude); the boolean node's paint is drawn through the
   combined plane. This does booleans on pixels rather than on outlines: exact at any zoom because the planes are made at the render scale; adjacent edges anti-alias slightly
   differently from a geometric union.
3. **Angular and diamond gradients** as shader functions (the `shader` paint takes any function), and a **drop shadow with spread** (spread grows or shrinks the cast shape by the
   spread distance: a morphological offset of the alpha plane at the render scale).

Colours are display sRGB (the reference converts through the document colour profile when one is set: not ported).

---

## 4. Where it goes in the monorepo

```
packages/core/src/domain/ …                     "design" kind (DocumentKind, DesignHandle = the PdfHandle shape), formats (figcraft), detection (zip with document.json; JSON header)
packages/engine-ts/src/design/   read.ts  model.ts  shapes.ts  paint.ts  lower.ts  effects.ts  text.ts  handle.ts  open.ts
packages/engine-ts/src/pdf/{display,raster}.ts  + backdropBlur filter, + boolean op            (additive)
packages/ui-dom/src/screens/design-screen.tsx    PagedViewer, thumbnails, outline (document pages → screens), search, status bar
apps/desktop/e2e/specs/12-design.spec.mjs        [F-FIG-…] scenarios
docs/plan/design-view-plan.md  docs/adr/0023-design-document-kind.md
```

---

## 5. What the viewer engine must contain

### 5.1 The model (`design/model.ts`)

Total readers over the parsed JSON (wrong types take defaults, never throw; structural failures are `CorruptDocumentError`):

- **Document:** `format` (`figcraft`), `version` (1), `name`, `pages` (ids), `nodes` (map id → node; ids are numbers written as keys), `imageIndex`.
- **Node:** `id`, `name`, `type`, `parent`, `children` (ids, bottom to top), `transform` (six numbers, node space → parent space, `x' = a·x + c·y + e`), `width`, `height`, `visible`
  (true), `opacity` (1), `blend` (`normal`, `multiply`, …), `is_mask`, `clip` (frames), `fills[]`, `strokes[]`, `stroke {weight, align (center|inside|outside), sides, cap_start,
  cap_end, join, miter_limit, dashes}`, `effects[]`, `corners {radii[4], smoothing}`.
- **Types:** `page` (`background`), `frame`, `group`, `section`, `component`, `componentSet`, `instance` (children materialised), `rectangle`, `ellipse` (`start`, `sweep`, `inner`),
  `star` (`count`, `inner_ratio`), `polygon`, `line`, `vector` (`network {vertices[{x,y,radius}], segments[{a,b,ta,tb}], regions[{loops, winding}]}`), `booleanOp` (`op`), `text`
  (`characters`, `style`, `align_h`, `align_v`, `auto_resize`), `slice` (an export region: not drawn).
- **Paint:** `{type: "solid", color{r,g,b,a}, opacity, visible, blend}`, `{type: "gradient", kind: linear|radial|angular|diamond, stops[{position, color}], from[2], to[2], width[2], …}`,
  `{type: "image", image: <hash>, scale_mode, …}`.
- **Effect:** `dropShadow {color, offset[2], radius, spread, blend, show_behind}`, `innerShadow` (same fields), `layerBlur {radius}`, `backgroundBlur {radius}`, `glass {…}`, noise, texture.

### 5.2 Reading the file (`design/read.ts`)

1. A zip (`PK` signature) is opened through `OpcPackage` (entry count, per-part and total size, compression ratio limits) and `document.json` is read; images are the `images/<hash>`
   members (lazy, by hash). Otherwise the bytes are UTF-8 JSON.
2. Header: `format` must be `figcraft`; `version` above 1 is refused with a typed error (the reference writes 1 and repairs structural problems when reading; the port tolerates the
   same and ignores what it does not draw).
3. Limits: node count (the reference opens 900 000-layer files; the port caps at 200 000), depth 64, vertices and segments per network, text length, effects and paints per node.

### 5.3 Lowering (`design/lower.ts`)

A recursive walk with the parent-to-page matrix; per node, in the reference's order (`draw_layer`): skip `visible: false`, `slice`, nodes with zero opacity; **mask** nodes (`is_mask`)
mask the siblings above them; an isolated **group** when the node has opacity < 1, a blend mode, a layer blur, a background blur, a glass effect, or drop/inner shadows; inside it:
inner background blur, **fills** (the node's shape: rounded rectangle, ellipse arc, star, polygon, vector regions), **inner shadows** over the fills, **children** (clipped to the shape
when `clip`), **strokes** (alignment, per-side weights, dashes, caps, joins). Drop shadows are cast from the layer's alpha and drawn under it. Every shape builds its outline in node space
and goes through the node's matrix.

---

## 6. Special cases

| Case | Reference | Decision |
|---|---|---|
| **Vector networks** | vertices with radius, segments with tangents (`ta`, `tb`, relative to the vertices), explicit `regions` (loops and a winding rule) | Port: each segment is a line or a cubic from the tangents; fills use the stored regions' loops; strokes draw the segments (open ones included). |
| **Boolean ops** | `pathops` outlines (linesweeper) | Raster coverage combination (§3): union, subtract, intersect, exclude. Operands keep their own transforms; the result takes the boolean node's fills and effects. |
| **Background blur** | blur the composited backdrop under the node's shape | The `backdropBlur` filter (§3), σ = radius / 2. Progressive blur (start/end handles) draws as uniform. |
| **Glass** | a refraction shader (`glass.rs`, 1.3 k lines) with frost, depth, dispersion | Approximated: the frost value as a background blur; refraction, dispersion and splay are not drawn (reported). |
| **Corner smoothing** | squircle corners | Radii are honoured; smoothing is not (reported when set). |
| **Image paints** | fill, fit, crop, tile with filters | Fill and fit (and stretch) through the image op; crop and tile as fill; filters ignored. No example has one. |
| **Gradients** | `from`, `to`, `width` handles in the node's unit box | Port the handle frame: linear along (0,0)→(1,0), radial as the unit circle, angular as the sweep from +x, diamond as `|x| + |y|`. |
| **Instances, components, variants** | materialised in the file | Nothing to evaluate; component sets draw their variants as stored. |
| **Prototype, flows, comments, dev annotations, grids, guides** | editor data | Ignored. |

---

## 7. Hostile input and what is never done

Nothing is executed or fetched: no plug-ins, no prototype actions, no links (text `link` fields become no link regions), no external images. Every count read from the file is capped
before use; a document is a graph (`parent`, `children`), so **cycles and shared children** are cut by a depth bound and a visited set; node ids that do not exist are skipped.

---

## 8. Step-by-step: build the engine

**G0** spec, ADR 0023, plan ids `F-FIG-01…`. **G1** read (zip, JSON, model). **G2** display-list additions (backdrop blur, boolean op, angular and diamond shaders, spread shadows).
**G3** lowering of shapes, paints, strokes, clips. **G4** effects, masks, booleans. **G5** text. **G6** handle, outline, runs. **G7** core, UI, E2E, docs.

---

## 9. Path map: Rust to TypeScript

| Rust piece | TS choice |
|---|---|
| zip + `serde_json` | `OpcPackage` (`fflate`) + `JSON.parse` with total readers |
| `kurbo` shapes, `tiny-skia` fills and strokes | `pdf/geometry.ts` paths, `raster/canvas.ts` through `pdf/raster.ts` |
| gradients (`tiny_skia` shaders) | `shader` paint functions (`design/paint.ts`) |
| shadows and blurs (`shadow.rs`, `blur.rs`, `backdrop.rs`) | group filters over `raster/blur.ts` |
| `text` crate | the engine's font pack, `design/text.ts` (single style per node, wrapping, alignment) |

---

## 10. Risks and checks

1. **The stored-result assumption.** If a real file has stale `transform` or `width` after an auto-layout edit the editor failed to propagate, the viewer shows what the file says, as the
   reference's renderer does. Files from other tools (REST import, `.fig` import) go through the reference's importer first, which this port does not have.
2. **Fonts.** "Inter" is not shipped; text falls back to the pack's sans face, so widths differ and fixed-width text boxes can wrap differently from the reference. Text is drawn from the
   stored box (wrapping inside the stored width), never resized.
3. **Fidelity is unmeasured**: no Rust toolchain; the reference's images are compared by eye.
4. **Large documents**: the reference opens 900 000-layer files; the port caps nodes and draws only the visible tiles' nodes (culled by bounds).
5. **Licence**: FigCraft is MIT OR Apache-2.0; its icons are drawn in code and its app icon is the owner's; none is used.

## 11. What the first port leaves out

Image paints with filters, crop and tile; noise, texture and the glass shader; progressive blur; corner smoothing; variable-width strokes; arrowheads (strokes with caps `arrow`); text
shaping, bidi, variable fonts, on-path text, lists, mixed styles inside one text node when stored as ranges; prototypes; comments; Dev Mode; boards (whiteboard files); version history and
branches; libraries; SVG, PDF and the other import formats.

## 12. Order and estimates

My estimates, not measured: G0 0.5 d, G1 1 d, G2 1.5 d, G3 2 d, G4 2 d, G5 1.5 d, G6 1 d, G7 3 d.

## 13. Where to look in the source

`README.md` · `docs/architecture.md` · `docs/file-format-parity.md` · `crates/format/src/lib.rs` (the archive) · `crates/doc/src/{lib,node,props,vector,text,geometry}.rs` ·
`crates/render/src/{draw,paint,shadow,blur,backdrop,boolean,glass}.rs` · `crates/text/src/layout.rs` · `examples/*.figcraft` (fixtures, with `thumbnail.png`).

## 14. Status of the port (what was built and what the tests show)

Built in the first round: `packages/engine-ts/src/design/` (about 1,900 lines of TypeScript: `read` (zip through `OpcPackage`, bare JSON, header checks), `model` (total readers for the node table, paints,
strokes, effects, vector networks and text), `shapes` (rounded rectangles, ellipse arcs and donuts, stars and polygons, lines, network fills and strokes), `paint` (gradient shaders through the handle
frame), `lower` (the scene walk: transforms, clips, groups, fills, strokes, effects, masks, booleans, images), `text` (layout inside the stored box, outlines, runs), `handle`, `open`), four additive
features of the shared display list and rasteriser (`backdropBlur` and `innerShadow` group filters, shadow spread and knockout, the `boolean` op) with `morph` in `raster/blur.ts`, the `design` kind
through core (models, interface, detection of zips and JSON, format matrix, services, fakes, contract suite), `DesignScreen`, the icon, label and More menu in the UI, ADR 0023 and the plan
`plan/design-view-plan.md`.

What the checks show (all run in this round):

- **Rendering against the reference's own pictures.** The five examples render in 0.2 to 0.7 s each at scale 1. The Ridgeline home screen, the dashboard and the glass weather card look like the images
  in the reference's README (layout, gradients, shadows, rounded cards, the illustration, charts made of vectors, the boolean cloud, blurred colour fields), apart from letter shapes (the repository
  has no "Inter"; Carlito stands in) and the frosted-glass look of the cards (the glass shader is approximated by a background blur). Compared by eye, not by pixel: the reference's renderer was not run.
- **Unit tests** (`packages/engine-ts/test/design-*.test.ts`, 34 tests; `packages/core/test/services/design-kind.test.ts`, 7; `packages/ui-dom/test/design.test.tsx`, 5): the archive and bare JSON, typed
  errors, detection, screens, every shape, transforms, clips, gradients of all four kinds, image paints, strokes (alignment, sides, dashes, caps), opacity and masks, shadows (offset, spread, knockout),
  inner shadows, blurs, background blur, booleans, text (wrapping, alignment, spacing, case, decoration, runs, find, selection), components, paper and tiles, a mutation fuzz of 120 documents, archive
  bombs, cycles, depth and node caps. The contract suite runs a design file.
- **End-to-end** (`apps/desktop/e2e/specs/12-design.spec.mjs`, 14 scenarios in the real Electron app, all passing): pixels of the gradient, card shadow, donut, inside stroke, boolean, background blur and
  text on the Home screen, screen sizes and thumbnails, navigation, search and copy across screens, the outline of document pages and screens, paper, properties, bare JSON, damaged and too-new files, a
  design under a `.docx` name, home and recents.
- **The shared display list did not change what other kinds draw** (the check is the same as for the vector kind: renders of Word, PDF, Slides hashed with the committed and the new engine).

Found while testing: the viewer scrolls to the top of a screen only when the document is long enough, so a short **last** screen cannot become the current page by a jump; the E2E fixture keeps the tall
screens last (an existing behaviour of the paged viewer, not changed here).

Not shown by the tests, and still out: fidelity against FigCraft itself (no Rust toolchain; the reference was never run); files from the real editor beyond the five examples (stale layouts, image paints,
masks, patterns); image paint filters, crop and tile; noise, texture and the glass shader; progressive blur; corner smoothing; arrowheads and variable-width strokes; text shaping and mixed styles;
prototypes and everything else the viewer ignores; SVG and the other import formats.

## 15. Figma `.fig` files (ADR 0024)

The first round left `.fig` out (§11). The owner then supplied seven real Figma files (0.4 to 172 MB, 2023 to 2026), which the viewer could not open. The reference importer
(`crates/format/src/fig*`) was read for the container, the kiwi decoder and the mapping rules; the port is `packages/engine-ts/src/design/figma/`.

What the real files showed (measured, not assumed):

- A `.fig` is a zip with `canvas.fig` (`fig-kiwi`, version 101 or 106, a deflate schema chunk, a **zstd** message chunk), `meta.json`, `thumbnail.png` and `images/<hash>`.
  Every file carries its own schema. The message decodes in 0.06 to 1.6 s; the 172 MB file needs about 1.4 GB of RSS while decoding, which the `keep` filter (skip node fields the viewer does
  not use) and lazy node making keep from growing with the screens drawn.
- Nearly every layer stores its **resolved outlines** (`fillGeometry`, `strokeGeometry`, blobs of move/line/quadratic/cubic commands), boolean nodes their result, and files from 2025 on
  store text as **glyph outlines with their places** (`derivedTextData`). So the viewer draws what the editor drew, with no fonts. Older files (2023) store glyphs on almost no text
  (`Mama.fig`: 1 of 2,261), so the first round's text layout with the substitute font stays as the fallback.
- Component instances store only overrides. **Override rows and derived-layout rows are node changes themselves** (they carry `guidPath` and `overrideLevel`); an early version of the
  reader dropped those two fields while decoding and so applied no override at all: screens looked plausible and were wrong (default labels, hidden icons shown). Found by comparing a
  rendered screen with the file's own thumbnail, fixed, and covered by `figma-scene.test.ts`.
- Component **properties** (`componentPropRefs` on layers, `componentPropAssignments` on instances) decide visibility, text and instance swaps; without them spinner icons and hint texts
  that the designer switched off were drawn.

Verified: all seven files open without errors (0.06 to 1.4 s) and render their first screens; the dashboard, the registration screen and the wallet screen were compared with the
thumbnails and the editor's look by eye. 38 unit tests (`figma-*.test.ts`, the detection test) build synthetic files with a small kiwi writer; one E2E scenario opens one in the real app.

Not shown, and still out: fidelity measured against Figma itself (no pixel comparison); shared styles and variable modes (the stored paint is drawn, so a library theme change after the
last save is not followed); constraint fitting of resized instances that store no derived layout; slots; image crop, tile and filters; noise, texture, glass and progressive blur; non-separable
blend modes; text on a path; FigJam, Slides and Sites documents; the `.fig` file association in the installers.

