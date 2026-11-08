# VectorCraft → view-only vector-art engine for a TypeScript stack

Source studied: `docs/research/vectorcraft` (VectorCraft 0.21.0, Rust 2024, MIT OR Apache-2.0, revision in [`UPSTREAM.md`](UPSTREAM.md); its example
files carry the older generator string `VectorCraft 0.11.0`). Target: a **view-only** viewer for VectorCraft documents (`.vectorcraft`, and its old
name `.drawcraft`) as a fifth document kind (`vector`) next to Word, Slides, Sheets and PDF. Core and engine in TypeScript
([ADR 0018](../adr/0018-typescript-is-the-engine.md)), Electron desktop, React (TS) web, React Native mobile.

Sibling docs: [`wordcraft-study-and-port.md`](wordcraft-study-and-port.md), [`deckcraft-study-and-port.md`](deckcraft-study-and-port.md),
[`gridcraft-study-and-port.md`](gridcraft-study-and-port.md), [`pdfcraft-study-and-port.md`](pdfcraft-study-and-port.md). Same team conventions
(strict layering, byte-slice APIs, never-panic rules). Three differences matter:

1. **VectorCraft is an Illustrator-class editor, and the file stores the *model*, not the picture.** A `.vectorcraft` file is the editable
   document as JSON: anchors with handles, an appearance stack per object (fills and strokes, each with its own opacity, blend mode and effects),
   *live* objects (blends, envelopes, repeats, gradient meshes, 3-D revolve) that are evaluated when drawn, and symbols and patterns that are
   instantiated when drawn. A viewer therefore has to **evaluate** part of the editor's engine (live objects, effects, gradients, stroking), not
   just replay drawing commands as for PDF. About 90 % of VectorCraft (tools, 710 commands, panels, importers and exporters for a dozen formats,
   the egui UI, MCP, plug-ins, 3-D, trace) is not a viewer.
2. **The file is JSON with a documented schema, and the reference is `serde` types.** There is no binary syntax to parse: the wire format *is*
   the `Deserialize` derive of `vectorcraft_doc::Document` (with a few hand-written readers). Reading it correctly means knowing each field's
   default and each enum's spelling, which the study records. Unknown fields exist and must be ignored (newer files, `document.unknown`).
3. **A VectorCraft document is a set of artboards, and an artboard is a page.** The viewer contract is the PDF/Word shape (page sizes, bitmaps,
   text runs, outline, find), so the existing `PagedViewer` serves it unchanged. The page is the artboard rectangle; art outside it is clipped
   away, as the reference's exports clip it.

**How reliable this is:** crate names, file names, line counts (`wc -l`, tests included), enum spellings, field names, defaults and example
files were read from the source and from the eight example documents in `examples/`. Nothing was compiled or run (there is no Rust toolchain
in this task). Statements about fidelity, performance and all estimates are my judgement; verify them with the tests this round adds. One
fact is **not** available locally: the marker `BLOB_MAGIC` that separates the JSON from the binary tail of a version-4 file is defined in the
external crate `craft-vectorcraft-format` (git dependency `storytold/craft-libs`), which is not vendored. §5.2 says how the port copes.

---

## 1. What VectorCraft is

A desktop vector illustration app in pure Rust: 25 library crates in `crates/` (its `docs/architecture.md`, dated 2026-10-10, says 23 and ~354 k
lines; the tree now holds about 886 k lines, tests included, 222 k of them the egui UI and 255 k the command engine), 3 apps (egui desktop,
CLI + MCP, WASM web) and `xtask`. Stage in its own words: **alpha** (README, 2026-10-10): about 88 % of Illustrator-class menu items exist,
feature depth ~75 %, "~65 % ready for real work". Its rule file (`AGENTS.md`) is strict: clean-room, no panics in shipped code, every parser
fuzzed, every asset licensed, fonts live in a separate repository (`storytold/craft-fonts`) and are an *optional* build input.

The pipeline a viewer needs:

```
bytes ─► format::load_file ─► (gzip? ─► JSON text) + optional binary tail (images, ICC profiles, an embedded PDF)
JSON ─► serde ─► Document { artboards[], layers[ Node tree ], swatches, symbols[], patterns[], images{key → blob}, … }
Node = { id, name, visible, opacity, blend, isolate, knockout, appearance{ items[fill|stroke…], effects[] }, mask?, kind }
kind = layer | group | path | compound | text | image | symbolinstance | blend | envelope | mesh | repeat | placeddocument | intertwine
render::Renderer::draw_arc ─► (culls) ─► draw_arc_body ─► draw_shape / draw_live / draw_object_fx / draw_text …
  every fill & stroke ─► set_paint (solid | linear | radial | freeform | pattern) ─► vello_cpu ─► RGBA
  opacity < 1 | blend ≠ normal | isolate | knockout | clip ─► a layer (group) composited on the way up
  object effects ─► geometry effects (offset, roughen, warp…) then raster effects (blur, shadow, glow, 57 filters)
```

| Stage | Where | Entry point (verified) |
|---|---|---|
| File | `format`, external `craft-vectorcraft-format` | `load_file(bytes) -> (Document, …)`, `sniff`, `is_compressed`, `json_part`; limits `MAX_JSON` (1 GiB native, 256 MiB wasm), `MAX_BLOB`, `MAX_BLOBS`; `FormatError::{NotVectorcraft, TooNew, TooBig, BadImage}` |
| Model | `doc` | `Document`, `Artboard`, `Node`/`NodeKind`, `Appearance`/`AppearanceItem`/`FillLayer`/`StrokeLayer`/`Effect`, `OpacityMask`, `Symbol`, `PatternDef`, `ImageBlob` |
| Geometry | `geom` | `PathData{subpaths[SubPath{anchors[Anchor{p,in,out,kind}],closed}]}`, `to_bezpath()`, `Affine` (kurbo, serialised as six numbers) |
| Colour | `color` | `Color::{Rgb, Cmyk, Gray, Lab}` (tagged by `model`), `Paint::{None, Solid, Gradient, Pattern}` (tagged by `type`), `Gradient`/`GradientStop`/`GradientGeom`, `BlendMode` (16) |
| Paint a node | `render/src/renderer/{nodes,paint}.rs`, `group.rs` | `draw_arc`, `draw_shape`, `draw_stroke`, `Composite{blend, opacity, isolated, clip, mask}` |
| Live objects | `doc/src/{blend,pattern,live/*}.rs`, `render/src/live.rs` | `blend_expand(keys, spec)`, `RepeatSpec::expand`, envelope, `GradientMesh` |
| Effects | `effects`, `render/src/fx/*` | `raster_effects(&[Effect]) -> Vec<RasterFx>` (`DropShadow`, `OuterGlow`, `InnerGlow`, `Feather`, `GaussianBlur`, `Pixel(..)`), geometry effects by id |
| Text | `text`, `doc/src/text/*`, `render/src/renderer/text.rs` | HarfRust shaping, skrifa outlines, bidi, area/path text; fonts from the system or `craft-fonts` |

### 1.1 What the examples contain (measured with a script over the JSON, node kinds counted by `kind.type`)

| File | Size | Objects | Paints (solid / gradient / none) | Effects | Live objects |
|---|---:|---|---|---|---|
| `dusk-poster` | 134 KB | 40 paths, 2 text | 89 / 7 / 43 | `stylize.outerGlow` ×1 | – |
| `neon-drive` | 364 KB | 85 paths, 1 compound, 1 group, 3 text | 127 / 9 / 79 | `stylize.outerGlow` ×5 | – |
| `ribbons` | 51 KB | 8 paths, 1 group, 2 text | 59 / 5 / 11 | – | **blend ×3** |
| `still-life` | 56 KB | 10 paths | 61 / 6 / 12 | `blur.gaussian` ×4, **`threeD.revolve` ×4** | – |
| `feature-sheet` | 184 KB | 21 paths, 1 group, 5 text | 67 / 11 / 23 | – | **mesh ×3, repeat ×2, envelope ×1** |
| `bracket-drawing` | 129 KB | 27 paths, 7 groups, 8 text | 95 / 4 / 28 | – | (dimension attachments, stored as plain paths and text) |
| `perspective-city` | 280 KB | 112 paths, 2 groups | 162 / 7 / 114 | – | (perspective attachment stored as plain paths) |

Observations that set the scope: (a first survey that looked for `id`, `children` or `path` keys in the `kind` object missed every text and
mesh object and was wrong; the table above counts `kind.type` and is the one to trust) **text is in five of the seven files** (point text, one
style run, family "Source Sans 3", which the repository does not ship), so the first port draws text; no example contains an image, a symbol or a
pattern; every example is plain JSON (version 4, no binary tail); paths, groups, solid and gradient paints dominate; the live objects that
appear are blend, repeat, envelope and gradient mesh, and the 3-D revolve effect; the only effects are outer glow and Gaussian blur. The
reference's own README images of these files are the visual oracle (§15).

---

## 2. Crate map: keep, trim, drop

Lines are `wc -l` of `*.rs` (tests included). "Port" means the *behaviour* is reproduced in TypeScript with the crate named in a comment.

| Crate | Lines | Verdict | What the viewer takes |
|---|---:|---|---|
| `geom` | 5.2 k | **port (trimmed)** | Anchor → cubic conversion, subpath closing, affine maths, bounding boxes. Shapes, snapping, hit tests, corner tools: dropped. |
| `color` | 9.1 k | **port (trimmed)** | `Color` models and their display conversion (`naive_cmyk_to_rgb`, `lab_to_srgb`), `Gradient` sampling (stops, midpoints, opacity, `expanded_stops`), the 16 blend modes. ICC/CMS (`cms/icc.rs`), libraries, harmony, palette import, recolour, freeform editing: dropped. |
| `doc` | 36.8 k | **port the read model only** | `Document`, `Artboard`, `Node`, `NodeKind`, appearance, paint, `OpacityMask`, symbols, patterns, `ImageBlob`, text object (subset). Selection, hit testing, ids index, edit operations, variables, graphs, dimensions *editing*, history: dropped. |
| `format` (+ external `craft-vectorcraft-format`) | 4.0 k | **port** | gzip detection, JSON, the version rules, the binary tail and its entry offsets, the caps. Writing, atomic save, compression: dropped. |
| `render` | 33.3 k | **port the semantics** | Group/clip/opacity/blend composition rules, paint conversion, stroke alignment, the shadow/glow/blur recipes. `vello_cpu` use, caches, culling, outline view, isolation mode, overprint/proof, dither, brush rendering: dropped. |
| `effects` | 25.3 k | **trim hard** | `raster_effects` parameter parsing (`blur.gaussian`, `stylize.dropShadow/outerGlow/innerGlow/feather`) and defaults. The other ~110 effects (57 pixel filters, distortions, pathfinder effects, 3-D): **skipped with a warning**. |
| `pathops` | 14.8 k | **drop** | Pathfinder results are already stored as paths; a live `pathfinder.*` effect is skipped with a warning (§12). |
| `text` | 28.9 k | **trim to a subset (later phase)** | Runs with family, size, tracking, fill; left-to-right layout with line breaking in area text; outlines from the engine's font pack. Shaping, bidi, vertical, path text, ruby, OpenType features: not ported. |
| `three-d` | 4.7 k | **drop** | `threeD.revolve` renders its plain silhouette with a warning. |
| `brush` | 5.0 k | **drop** | A brushed stroke draws as a plain stroke of its width. |
| `trace`, `plugins`, `scriptcheck`, `js`, `mcp`, `tools`, `engine`, `ui-egui`, `testkit` | – | **drop** | Editing, automation, scripting, UI. |
| `svg` | 20.1 k | **later (phase V8)** | Same scene model, different front end (§12). |
| `pdf`, `eps`, `cad`, `metafile`, `affinity` | 30.5 k / 68.7 k / 7.9 k / 4.8 k / 7.3 k | **drop** | Other formats' importers/exporters. (`.ai` and `.pdf` are PDF-compatible; a PDF kind exists already.) |

**Dependencies of the reference** (for the record; none is added here): `kurbo`, `vello_cpu`, `serde`/`serde_json`, `flate2`, `image`, HarfRust,
skrifa. The port needs no new package: gzip through the already approved `fflate`, images through the engine's own PNG/JPEG/GIF/BMP decoders,
rasterising through the engine's `Canvas`.

---

## 3. The decision: where pixels are made

The reference rasterises on the CPU with `vello_cpu` and composites layers for every group with opacity, blend, isolation, knockout or clip. The
port has two choices:

- **A. New rasteriser for vector art.** Rejected: strokes with caps/joins/dashes, even-odd/non-zero fills, clip masks, blend functions, images and
  shadings already exist and are tested in `pdf/raster.ts` (a display-list rasteriser built on `raster/canvas.ts`).
- **B. Lower the document to the display list the PDF engine already rasterises, and add the two things vector art needs that PDF content
  streams do not have.** **Chosen.** `vector/` builds a `PageDisplay` (geometry in artboard space, points, y down) and calls `renderDisplay`.
  The two additions to `pdf/display.ts` and `pdf/raster.ts` are small and additive (existing PDF output stays byte-identical, which the engine
  digest oracle proves):
  1. **A `shader` paint** (`{ kind: "shader", shading, matrix }`): a fill or stroke coloured by `colorAt(x, y)` in its own space. Gradients with
     opacity stops and radial/focal geometry become shaders. (PDF used `shade` ops clipped to a path; a stroke's outline is not a PDF path.)
  2. **A `group` op** (`{ t: "group", ops, filters }` with the usual `alpha`, `blend`, `clip`, `mask`): render the member ops onto a transparent
     layer, run the filters (blur, shadow, glow, feather) on the layer, composite the layer with alpha/blend/clip. This is what Illustrator-class
     transparency needs (group opacity is *not* per-object opacity) and what blur/glow/shadow effects need.

The kind folder `vector/` imports the PDF display list and rasteriser (kinds import each other already: word ↔ slides, sheet → word; the
dependency rules only keep foundation folders below the kinds). Foundation code is not moved.

**Colour:** the display list is sRGB 0..1. CMYK and Lab convert with the profile-free formulas of `Color::to_rgb_uncalibrated` (the reference's
default when no colour settings are active; documents tagged with an ICC profile are drawn as if untagged, a documented gap).

---

## 4. Where it goes in the monorepo

```
packages/core/src/domain/vector.ts          VectorHandle, VectorInfo, artboard outline entries (same shape as PdfHandle)
packages/core/src/formats/{support,detect-kind}.ts   "vector": .vectorcraft/.drawcraft, content sniff of "format": "vectorcraft"|"drawcraft"
packages/core/src/features/paged-view/handles.ts      PagedHandle gains VectorHandle
packages/engine-ts/src/vector/   model.ts  read.ts (JSON + tail)  color.ts  paths.ts  paint.ts  appearance.ts  lower.ts (node → display ops)
                                 blend.ts  repeat.ts  effects.ts  images.ts  text.ts  handle.ts  open.ts
packages/engine-ts/src/pdf/{display,raster}.ts        + shader paint, + group op (additive)
packages/ui-dom/src/screens/vector-screen.tsx         composes PagedViewer, sidebar (thumbnails, artboards), search, status bar
apps/desktop/e2e/specs/11-vector.spec.mjs             [F-VEC-…] scenarios
docs/plan/vector-view-plan.md  docs/adr/0022-vector-document-kind.md
```

`vector` is a kind folder: foundation folders (`package`, `crypto`, `image`, `raster`, `fonts`, `scene`) must not import it (the
dependency-cruiser rule `engine-foundation-below-kinds` gains `vector`).

---

## 5. What the viewer engine must contain

### 5.1 The model (`vector/model.ts`)

Typed, validated readers for exactly what is drawn. Every reader is **total**: wrong types fall back to the field default and add a warning,
never throw (a bad number in a stop must not blank the page); structural failures (not an object, no `document`) throw `CorruptDocumentError`.

- **Document:** `version`, `title`, `units` (`Points` default; also pixels/inches/mm/cm/picas), `color_mode`, `artboards[]`, `layers[]`, `symbols[]`,
  `patterns[]`, `images{}`, `raster_effects_ppi` (default 72). Everything else is ignored.
- **Artboard:** `id`, `name`, `rect {x0, y0, x1, y1}` in points (the page), optional `color` (artboard fill).
- **Node** (flat wire form): `id`, `name?`, `visible` (true), `opacity` (1), `blend` (`Normal`), `isolate` (false), `knockout`, `appearance`, `mask?`,
  `kind`. `kind` is tagged by `type`: `layer {children, clip?, template?, printable?}`, `group {children, clip}`,
  `path {path, rule, clipping?, guide?}`, `compound {children, rule}`, `text {…}`, `image {key, width, height, xf, link?}`,
  `symbolinstance {symbol, xf}`, `blend {children, spec}`, `envelope {content, kind, fidelity, frame}`, `mesh`, `repeat {kind, source}`,
  `placeddocument`, `intertwine {children}`. `live` on a path (rectangle/ellipse/star… with `xf`) is editing metadata: the `path` already holds
  the geometry.
- **Appearance:** `items[]` in paint order, each `{kind: "fill"|"stroke", paint, opacity?, blend?, visible?, effects?}`; stroke adds `width`, `cap`
  (`Butt|Round|Square`), `join` (`Miter|Round|Bevel`), `miter_limit` (10), `align` (`Center|Inside|Outside`), `dash {pattern[], offset}`,
  `start_arrow`/`end_arrow`, `profile` (variable width), `brush`, `gradient_mode`. `effects[]` on the appearance are object-level effects
  (`{id, params, visible}`). `contents_index` places a container's contents among its items (rarely used).
- **Paint:** `{type: "none"}`, `{type: "solid", color, swatch?, tint?}`, `{type: "gradient", gradient{kind: Linear|Radial|Freeform, stops[]}, geom?{start,
  end, aspect, focal?}, angle}`, `{type: "pattern", pattern, xf?}`.
- **Colour:** `{model: "rgb", r, g, b}`, `cmyk {c, m, y, k}`, `gray {k}` (**ink**: 0 white, 1 black), `lab {l, a, b}` (D50).
- **Path:** `{subpaths: [{anchors: [{p: [x, y], in?: [x, y], out?: [x, y], kind?}], closed}]}`. A missing handle means "equal to `p`". Version-1
  files wrote points as `{x, y}` maps, which the reader also accepts.
- **Affine:** six numbers `[a, b, c, d, e, f]` (kurbo order; `x' = a·x + c·y + e`).

### 5.2 Reading the file (`vector/read.ts`)

1. Bytes starting `1f 8b` are gzip: unpack with a **cap** (the reference's `MAX_JSON` is 1 GiB; the port caps the unpacked size at 256 MiB and
   the ratio, and refuses with `CorruptDocumentError` beyond). Otherwise the bytes are UTF-8 JSON.
2. The JSON text ends where the first NUL byte starts (serde never writes a raw NUL; the reference's marker begins with one). Parse the text before it.
3. Header: `format` must be `vectorcraft` or `drawcraft` (the old name still opens); `version` 1..4 loads, a larger `version` is refused with a typed
   error (the reference's `TooNew`); `document` must be an object.
4. **Images:** `images` (top level of the file) maps a key to `{mime, data}` (base64) or, in version 4, `{mime, blob: [offset, length]}` pointing
   into the binary tail. `BLOB_MAGIC` is not available locally; the port finds the tail by taking the bytes after the first NUL and trying marker
   lengths 1..64 until every `blob` entry points at a recognised image signature (PNG, JPEG, GIF, BMP, WebP) or a PDF/ICC header. If none fits the image
   is skipped with a warning. (The examples have no tail; the tail path is tested with files built to the layout the reference's own tests use:
   JSON, marker, data, offsets relative to the end of the marker.)
5. `preview` (a PNG of the first artboard) is **not used** to draw: the viewer draws the model so that zoom is sharp. It is the fallback thumbnail
   when drawing fails entirely.
6. Hostile input: node count cap (the reference's `MAX_READ_NODES` is 4 M, 512 K on wasm; the port caps at 200 000), nesting depth cap (64), string
   and array length caps, subpath/anchor caps (2 M anchors in total), image size caps, blend-step caps (`MAX_BLEND_STEPS` is 100 000 in the reference;
   the port caps at 2 000), repeat-instance caps (`MAX_REPEAT_INSTANCES` 250 000 in the reference; the port caps at 5 000).

### 5.3 Lowering a node to display ops (`vector/lower.ts`)

A recursive walk with an explicit context (matrix, clip, inherited visibility) that appends `DisplayOp`s. Rules, each traceable to the reference:

- **Skipped:** `visible: false`; layers with `template: true` (exports and thumbnails leave templates out); paths with `guide: true`; objects fully
  outside the artboard (bounds test).
- **Container (layer/group) with `opacity < 1`, `blend ≠ Normal`, `isolate`, a mask, or object effects** → one `group` op whose members are the
  children; the group's alpha/blend/mask/filters apply to the composite. Otherwise the children are lowered directly.
- **Clip group** (`clip: true`): the first child is the clipping path; the remaining children are drawn inside `Clip{path}`. The clipping path's own
  fill/stroke (the reference's `clip_paint`) is drawn when it has any. Nested clips chain through `Clip.parent`.
- **Path** (`draw_shape`): for each appearance item in order, skipping hidden items and `Paint::None`: a fill emits a `fill` op (`evenOdd` from the rule),
  a stroke emits a `stroke` op (cap, join, miter limit, dash). An item with its own opacity < 1 or blend ≠ Normal or effects is wrapped in its own `group`.
- **Stroke alignment:** `Inside` draws a stroke of twice the width inside a clip of the closed path; `Outside` draws twice the width clipped to the
  complement of the path (a clip made of the artboard rectangle plus the path, even-odd). `Center` is the default.
- **Compound:** all child paths merged into one path with the compound's rule and appearance. **Opacity mask:** `mask.art` is lowered into a luminosity
  `SoftMask` (`clip`, `invert`, `disabled` flags honoured).
- **Gradients** (§7): a `shader` paint whose `colorAt` samples the gradient in the gradient's own space, placed by `geom` or fitted to the object's
  bounds at `angle`.
- **Symbols** (`symbolinstance`): the symbol's art lowered under the instance's `xf`. **Patterns:** a tiling paint whose cell is the pattern art.
- **Images:** an `image` op with the image's `xf`; decoding is lazy (`ImageRef.get`).
- **Live objects:** `blend`, `repeat` are expanded to ordinary nodes first (§6); `envelope` warp styles are evaluated for the common ones; `mesh`, `placeddocument` and
  `intertwine` draw their plain contents with a warning (§12).

### 5.4 Output (`vector/handle.ts`)

`VectorHandle` has the `PdfHandle` shape: `pageCount` (artboards), `pageSize(i)`, `setView({paper})`, `render`, `renderArea` (tiles), `hitTest`,
`selectionRects`, `textRuns`, `text`, `find`, `outline` (artboards, and the layers under each as children), `links` (empty), plus `info`
(title, units, colour mode, artboard count, generator) and `warnings`. The display list of an artboard is built once (cached, bounded) and
rasterised per call, like Word and PDF pages.

---

## 6. Live objects: what to evaluate

| Object | Reference | Decision |
|---|---|---|
| **Blend** (`blend`, 1 913 lines in `doc/src/blend.rs`) | `blend_expand(keys, spec)`: for every pair of neighbouring key objects, `N` intermediate objects whose path anchors, appearance (colours, gradients, opacity, stroke width, dash) and transform are interpolated; `N` from `spacing` (`steps` n, `distance` d, or `smoothColor`, which derives it from the colour difference and the distance); `ease`, `colorShift`, `spine`, `orientation` | **Port** the common core: key objects that are paths (or compound paths), straight spine or an explicit `spine`, `steps` and `distance` spacing, `smoothColor` through the reference's `color_steps`/`spatial_steps` formulas, anchor matching (grow the shorter subpath, pick the start anchor with `best_rotation`), appearance interpolation (`lerp_appearance`), `alignToPage`. `alignToPath` rotates steps along the spine (ported), `ease` and `colorShift` ported. Keys that are not paths: drawn as keys only, with a warning. |
| **Repeat** (`repeat`, `RepeatKind::{Radial, Grid, Mirror}`) | `RepeatSpec::expand`: copies of the source art placed by rotation (radial: `instances`, `radius`, `center`, `startAngle`, `endAngle`, `reverseOverlap`), by row/column offsets (grid: `hSpacing`, `vSpacing`, `rows`, `cols`, `gridType`, flips), or by reflection (mirror) | **Port** (affine placement of the source nodes; instance cap). |
| **Envelope** (`envelope`, warp kinds `warp.*`: arc, bulge, flag, wave, fish, rise, fisheye, inflate, squeeze, twist, shell, arch; also mesh and top-object envelopes) | Content's anchors and handles are displaced by the warp function over the content bounds; `fidelity` sets how finely curves are subdivided | **Port warp styles** (the `flag` of the example and the others share one displacement formula family in `live/warp.rs`, 253 lines); mesh and top-object envelopes draw the undistorted content with a warning. |
| **Gradient mesh** (`mesh`, 1 041 lines) | Coons-style patches (edges are the cubics between neighbouring points, handles ordered right, left, down, up) with bilinear corner colours, drawn as shaded quads | **Port** the surface and colour (`vector/mesh.ts`): each patch in 10 × 10 quads drawn as Gouraud triangles by the display list's mesh shading; per-point opacity is averaged; mesh envelopes and mesh simplification are not ported. |
| **3-D revolve** (`threeD.revolve` effect on a path; `three-d` crate 4.7 k + `effects/revolve.rs`) | Rotates the profile path into a surface, projects and shades it | **Not ported**: the profile path draws as a plain shape with a warning. (The `still-life` example uses it; the plain silhouette is a visible approximation.) |
| **Perspective, dimension, live paint, objects on path, intertwine** | Editing attachments over ordinary geometry | Geometry already stored as paths where the examples show it; the attachment itself ignored. |
| **Placed documents** (a VectorCraft artboard or a PDF page linked inside the file) | Recursive render | **Not ported** (hostile-input risk: recursion and external reads); drawn as nothing with a warning. |

---

## 7. Painting

**Solid colour.** `rgb` as is; `gray {k}` → `1 − k` on every channel (ink, not light); `cmyk` → `(1−c)(1−k), (1−m)(1−k), (1−y)(1−k)`; `lab` → XYZ (D50) →
Bradford to D65 → sRGB with gamma. Tints of global/spot swatches arrive already resolved in `color` (the file stores "the colour shown"), so the
`swatch` link is ignored.

**Gradients.** Stops carry `offset`, `color`, `opacity`, `midpoint` (0.5: centre of the transition to the next stop; the reference's `between()`
maps the position through a piecewise-linear midpoint curve). Mixing is in display RGB (`Classic`); `Perceptual` mixes in OKLab (ported,
it is 20 lines). Placement: `geom {start, end, aspect, focal}` in the object's space if present; else *fit*: linear spans the bounding box through
its centre along `angle` degrees (`half = (w·|cos| + h·|sin|)/2`), radial is centred with radius half the larger side. `aspect` squashes a radial
gradient across its vector. A focal point makes a two-point radial from the focal to the extent ellipse. Spread is *pad* (colours beyond the ends
hold). Freeform gradients draw as their stops along the fitted linear gradient (documented approximation). A gradient on a stroke with
`gradient_mode: Within` is the same shader seen through the stroke (the other two modes, *along* and *across*, fall back to it with a warning).

**Strokes.** Width in points, caps, joins, miter limit, dashes (an invalid dash array draws solid, as in PDF/SVG), `Inside`/`Outside` alignment (§5.3).
Arrowheads (40 shapes) and variable-width profiles and brushes are **not ported**: the stroke draws as a plain stroke (warning once per document).

**Opacity and blend.** A node's `opacity`/`blend`/`isolate` produce a `group` op (§3); an item's own opacity/blend wrap just that item. The PDF
rasteriser draws the 12 separable blend modes; `Hue`, `Saturation`, `Color` and `Luminosity` fall back to `Normal` with a warning. Knockout groups are
drawn as ordinary groups (warning).

**Effects** (object-level `appearance.effects` and per-item `effects`; defaults from `effects::raster_effects`/`merged_params`):

| Effect | Parameters (defaults) | Recipe |
|---|---|---|
| `blur.gaussian` | `radius` (5) | Blur the content layer with σ = radius / 2 (document units → pixels by the render scale). |
| `stylize.dropShadow` | `x` 7, `y` 7, `blur` 5, `opacity` 75 (%), `color` black, `mode` `multiply`, `shade` `color`\|`darkness`, `darkness` 100 | Alpha of the content, offset by (x, y), blurred σ = blur / 2, painted with `color` at `opacity` in blend `mode`, **below** the content. |
| `stylize.outerGlow` | `blur` 5, `opacity` 75, `color` yellow, `mode` `screen` | The same without offset, below the content. |
| `stylize.innerGlow` | `blur` 5, `opacity` 75, `color` white, `mode` `screen`, `source` `edge`\|`center` | The inverse alpha blurred, painted over the content clipped to its alpha. |
| `stylize.feather` | `radius` 5 | The content's alpha eroded and blurred inside its outline (approximated as an inward blur of the alpha). |
| any other effect id | – | Skipped, **one warning per distinct id** (`feature-not-supported: effect <id>`); the object draws without it. |

Colour parameters are `#rrggbb` strings; `mode` is a lower-case blend-mode name; `opacity` is a percentage.

---

## 8. Editing, scripting and the rest: do you need them?

No. Nothing is written or executed. The viewer reads the JSON model and draws it. Hostile-input rules (convention §11): nothing in a document is executed or
fetched: **linked images** (`link`) are never read from disk (the embedded proxy bytes, when the file has them, are drawn; otherwise a warning), **placed
documents** are not opened, **plug-in effects** and **scripts** do not exist in the viewer, **URLs** on objects (`attrs`) become no links.

---

## 9. Step-by-step: build the engine

**V0, spec and ADR.** ADR 0022 (the fifth kind, `ENGINE_API_VERSION` 2 → 3, the two additive display-list features); plan ids `F-VEC-01…` (convention §15);
reference revision in `UPSTREAM.md`; `vector` in the dependency rule.

**V1, read** (`vector/read.ts`, `model.ts`). Milestone: the eight examples load; gzip, version 1 (`{x,y}` points), version 3, version 4 tail and the legacy
`drawcraft` name load; a newer version, non-JSON and a missing `document` give typed errors; caps hold.

**V2, geometry and colour** (`paths.ts`, `color.ts`). Anchors → cubic path in the PDF path type; bounds; colour conversion; blend-mode names.

**V3, display-list additions** (`pdf/display.ts`, `pdf/raster.ts`). `shader` paint and `group` op with filters (blur, shadow, glow). Milestone: digest oracle
unchanged for the PDF fixtures; unit tests of group opacity vs per-object alpha, blur, shadow, glow, shader paint.

**V4, lowering** (`lower.ts`, `appearance.ts`, `paint.ts`). Layers, groups, clip groups, paths, compounds, fills, strokes, alignment, gradients, opacity, blend,
masks. Milestone: `dusk-poster`, `bracket-drawing`, `perspective-city`, `neon-drive` render (golden hashes from this engine).

**V5, live objects and effects** (`blend.ts`, `repeat.ts`, `effects.ts`, envelope warps). Milestone: `ribbons`, `feature-sheet` render; effect warnings are exact.

**V6, handle, text, images, symbols, patterns** (`handle.ts`, `images.ts`, `text.ts`). Milestone: the contract suite passes for a vector document; find and copy work on
text runs.

**V7, core and UI**: kind plumbing in core, protocol, React store, `VectorScreen`, desktop dialog filters, E2E, i18n label.

**V8, later.** Gradient mesh, 3-D revolve, text shaping, SVG input (same model, §12).

---

## 10. Path map: Rust to TypeScript

| Rust piece | Rust dependency | TS choice |
|---|---|---|
| JSON model | `serde`, hand-written `Deserialize` for `NodeKind` (buffers fields before `type`) | `JSON.parse` once, then total readers over `unknown` (field defaults from the Rust attributes); `type` may be anywhere in the object |
| gzip | `flate2` | `fflate` (`gunzipSync` with a size check through the streaming `Gunzip`) |
| Beziers, affines | `kurbo` | `pdf/geometry.ts` path and matrix types (already used by the PDF engine) |
| Rasteriser | `vello_cpu` | `raster/canvas.ts` through `pdf/raster.ts` + the two additions |
| Gradients | `peniko::Gradient` | `shader` paint; stop/midpoint sampling in-house |
| Image decode | `image` | `image/{png,jpeg,gif,bmp}.ts` (existing); WebP **not decoded** (warning) |
| Blur | in-house box/Gaussian over `PremulRgba8` | separable Gaussian on the layer's RGBA (σ in device pixels), three box passes for large σ |
| Fonts | HarfRust, skrifa, `craft-fonts` | engine font pack and `fonts/truetype.ts` (phase V6, subset) |
| Time, UUID, plug-ins | `chrono`, `wasmi` | not needed |

---

## 11. Risks and checks

1. **Hostile input.** JSON is easy to make huge and deep. The port bounds file size, unpacked size, nesting, node count, anchors, blend steps, repeat
   instances, image sizes, layer count and group depth *before* work, and each has a crafted-file test. A **compression bomb** is checked by streaming unpack with
   a cap. `JSON.parse` of 256 MiB is itself heavy: the cap on the unpacked text is the first guard, and the work budget per page the second.
2. **Fidelity is unmeasured.** The reference's renderer is `vello_cpu`; the port's is the engine's own anti-aliased scanline rasteriser. Expect sub-pixel
   differences everywhere and visible differences where effects or live objects are approximated. The port's own renders are the golden oracle.
3. **Approximations that change the picture:** 3-D revolve (silhouette only), freeform gradient (linear), tile types and spacing of patterns (plain grid), non-separable blend modes
   (Normal), knockout groups (ordinary groups), brushes and arrowheads (plain strokes), ICC-tagged documents (untagged colour), text without shaping. Each is
   a warning with the object kind or effect id, shown once per document, never an error.
4. **Layer cost.** Every group with opacity, a blend, a mask or an effect is a full-tile layer. A deep stack of such groups is memory-heavy
   (a 4000 × 2500 RGBA layer is 40 MB). The port caps simultaneous layers at 8 and, beyond that, draws the group's members directly with per-object
   alpha (a warning), and crops each layer to the group's bounds expanded by its effect reach.
5. **Blend explosion.** `steps: 1000` between key objects with gradients is 1 000 objects with gradient shaders. The cap (2 000 total) and an estimated op
   budget bound it; a capped blend draws with the capped count (a warning).
6. **Clean-room and licensing.** VectorCraft is MIT OR Apache-2.0 (verified in the manifest) with a clean-room rule of its own: nothing of Adobe's is in it. Ported
   code keeps the notices. Its bundled fonts and icons are **not** used. The ArtCraft logos under `docs/brand/` are trademarks and are not used either.
7. **The blob marker** (§0, §5.2) is inferred, not read. A file whose tail the heuristic cannot place draws without its images.
8. **Text.** Five of the seven examples have text. The port draws point and area text left to right from the engine's font pack (family names the pack lacks, like
   "Source Sans 3", fall back to its sans face), so glyph shapes and advances differ from the reference's; shaping, bidi, vertical text, ruby, text on a path and OpenType
   features are not ported and are reported.
9. **Self-assessed reference.** The reference calls itself alpha; its parity scores are its own. Treat its behaviour as the specification where its code is
   explicit, and as unproven where only a doc claims it.

---

## 12. What the first port deliberately leaves out

- Formats other than `.vectorcraft`/`.drawcraft`: **SVG**, `.ai`, EPS, PDF-as-vector, DXF, EMF/WMF, PSD, Affinity. (SVG is the obvious next input: the scene model is
  the same and the reference's SVG importer is 20 k lines of behaviour to port; its own `examples/dusk-poster.svg` is a ready fixture. Not in this round.)
- 3-D revolve, brushes, arrowheads, width profiles, ICC colour, knockout groups, non-separable blend modes, Pathfinder effects, geometry effects
  (roughen, zig-zag, offset path…), 57 pixel filters, plug-in effects, live paint, graphs (charts), perspective *editing*, placed documents, variables.
- Text shaping, bidi, vertical text, ruby, path text, text wrap, area-text overflow threads, OpenType features, CJK composition.
- Linked images (never read from disk), WebP and TIFF images.
- Print features: bleed, trim, separations, overprint preview, proofs.

---

## 13. Suggested order and estimates

My estimates, one developer familiar with the format and TS. Not measured.

| Phase | Outcome | Estimate |
|---|---|---|
| V0 | ADR, plan ids, reference revision, this study | 0.5 day |
| V1 read | file, JSON model, caps, tail | 1.5 days |
| V2 geometry, colour | paths, colour, gradients sampling | 1 day |
| V3 display-list additions | shader paint, group op, blur/shadow/glow | 2 days |
| V4 lowering | layers, groups, clips, paths, strokes, gradients, masks | 3 days |
| V5 live objects, effects | blend, repeat, envelope warps | 3–4 days |
| V6 handle, text, images, symbols, patterns | contract suite green | 3 days |
| V7 core, UI, E2E | kind plumbing, `VectorScreen`, tests | 3 days |
| V8 later | mesh, revolve, shaping, SVG | 8–15 days |

---

## 14. Where to look in the source

`README.md` (formats, status) · `docs/architecture.md` · `docs/file-format-parity.md` · `docs/effects-parity.md` · `docs/gaps.md` ·
`crates/format/src/{lib,stream,unpack}.rs` (the file) · `crates/doc/src/{lib,artboard,appearance,node,pattern,blend,records}.rs`,
`crates/doc/src/appearance/{layers,stroke_style}.rs`, `crates/doc/src/node/{kind,wire,opacity,clip}.rs`, `crates/doc/src/live/*.rs` (the model and the live objects) ·
`crates/geom/src/path.rs` (anchors) · `crates/color/src/{lib,gradient,blend}.rs` · `crates/render/src/{paint,group}.rs`,
`crates/render/src/renderer/{nodes,paint}.rs`, `crates/render/src/fx/{renderer,pixels,entries}.rs`, `crates/render/src/live.rs` (drawing) ·
`crates/effects/src/{raster,catalog,stylize}.rs` (effect ids and parameters) · `examples/*.vectorcraft`, `examples/dusk-poster.svg` (fixtures).

## 15. Status of the port (what was built and what the tests show)

Built in the first round: `packages/engine-ts/src/vector/` (about 2,600 lines of TypeScript: `read` (gzip with a cap, JSON, the binary tail, images), `model` (total readers for
the document, nodes, appearance, paints, effects, live objects), `color`, `gradient`, `paths`, `lower` (layers, groups, clip chains, appearance items, stroke alignment, opacity
masks, groups, images, symbols, patterns), `effects`, `mesh`, `live` (blends, repeats, envelope warps), `text` (layout, outlines, runs), `handle`, `open`), two additive features of the
PDF display list and rasteriser (`shader` paint, `group` op with blur, shadow, inner-glow and feather filters, soft-mask invert) with `raster/blur.ts` and `Canvas.drawLayer`, the
`vector` kind through core (models, interface, detection, format matrix, services, fakes, contract suite), `VectorScreen`, the icon, label and More menu in the UI, ADR 0022 and
the plan `plan/vector-view-plan.md`.

What the checks show (all run in this round):

- **Rendering against the reference's own pictures.** The seven examples render in 0.1 to 0.7 s each at scale 1. `dusk-poster`, `neon-drive`, `ribbons` and `feature-sheet`
  (gradient sky, glows, 70-step blends, the gradient meshes, the radial repeat and the warped text) look the same as the images in the reference's README, apart from the letter shapes
  (the repository has no "Source Sans 3"; Carlito stands in). Compared by eye, not by pixel: the reference's renderer was not run.
- **Unit tests** (`packages/engine-ts/test/vector-*.test.ts`, 59 tests; `packages/core/test/services/vector-kind.test.ts`, 8; `packages/ui-dom/test/vector.test.tsx`, 5): read paths and typed
  errors, geometry, colour, appearance, gradients, clips, group opacity against per-object opacity, blend modes, masks, effects, images (inline and binary tail), patterns, symbols,
  blends, repeats, envelopes, meshes, text and runs, paper and tiles, a mutation fuzz of 150 documents, caps for size, unpacked size, nesting, objects, anchors, blend steps and repeat
  instances. The contract suite runs a vector file.
- **End-to-end** (`apps/desktop/e2e/specs/11-vector.spec.mjs`, 14 scenarios in the real Electron app, all passing): pixels of every feature in the poster fixture, artboard sizes and thumbnails,
  navigation, search and copy, outline, paper, properties, compressed and `.drawcraft` files, damaged and too-new files, a document under a `.docx` name, home and recents.
- **The shared display list did not change what other kinds draw:** Word, PDF and Slides renders hash identically with the old and the new `display.ts`, `raster.ts` and `canvas.ts`.

Not shown by the tests, and still out: fidelity against VectorCraft itself (no Rust toolchain here, so the reference was never run and its pixels were never compared); files from real users
(every test document comes from the writer in `packages/engine-ts/test/fixtures/vector.ts` or from the reference's examples); the binary-tail marker (inferred, §5.2, not exercised by a real
version-4 file with images); 3-D revolve, brushes, arrowheads, width profiles, freeform gradients, knockout groups, non-separable blend modes, the other ~110 effects, text shaping and
path text, SVG and the other import formats. Performance was measured only as the timings above.
