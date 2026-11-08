# Plan: view VectorCraft files (fifth document kind)

Inputs: [`research/vectorcraft-study-and-port.md`](../research/vectorcraft-study-and-port.md) (what to port and from where),
[ADR 0022](../adr/0022-vector-document-kind.md) (the contract change), `convention.md` (§11.6 engine rules, §15 coverage contract).

Scope: **view only**. Open a `.vectorcraft` (or old `.drawcraft`) document, draw each artboard as a page, zoom, scroll, thumbnails, search and
copy text, the artboard outline, paper themes. No editing, no saving, no export, no linked-file reads, no scripts. SVG, `.ai`, EPS and the other
formats VectorCraft imports are **out** of this round (study §12).

Status values: **done**, **partial** (what is missing is named), **todo**, **out** (with the reason in the study §12).

## 1. Feature inventory (ids are referenced by tests: `[F-VEC-nn]` in the test name)

| id | Feature | Reference | Status |
|---|---|---|---|
| F-VEC-01 | Open `.vectorcraft` / `.drawcraft`: plain JSON, gzip, versions 1–4, header `format` check, typed errors for a newer version and for non-VectorCraft data | `format::load_file`, `FormatError` | done |
| F-VEC-02 | Kind detection by content (`"format": "vectorcraft"` or `"drawcraft"` near the start, or gzip + extension), format matrix row, file dialog filter | `format::sniff`, `is_native_name` | done |
| F-VEC-03 | Artboards as pages: size from `rect`, names, several artboards, artboard fill colour, art outside the artboard clipped | `doc::Artboard`, export clip | done |
| F-VEC-04 | Geometry: anchors with handles to cubic paths, closed and open subpaths, version-1 `{x,y}` points, fill rule, compound paths | `geom::path`, `Node::stroke_path` | done |
| F-VEC-05 | Colour: RGB, CMYK, Gray (ink), Lab to sRGB; solid fills and strokes; object, item and stack opacity | `color::Color::to_rgb_uncalibrated` | done |
| F-VEC-06 | Appearance stack: fills and strokes in paint order, hidden items skipped, caps, joins, miter limit, dashes, Inside/Outside alignment | `render::renderer::paint::draw_shape`, `draw_stroke` | partial: arrowheads, width profiles and brushes draw as a plain stroke |
| F-VEC-07 | Gradients: linear, radial (aspect, focal point), stops with opacity and midpoints, fit-to-bounds at an angle and placed geometry, on fills and strokes; gradient meshes | `render::paint::set_paint`, `color::gradient` | partial: freeform gradients are drawn along their stops |
| F-VEC-08 | Layers and groups: visibility, template layers skipped, guides skipped, clip groups and clipping paths, nested clips | `renderer::nodes::draw_content` | done |
| F-VEC-09 | Transparency: group opacity as a composited group (not per-object), isolate, the separable blend modes, opacity masks; knockout and non-separable modes degrade with a warning | `render::group`, `Composite` | partial: knockout groups and the four non-separable blend modes are drawn as ordinary groups and Normal |
| F-VEC-10 | Effects: `blur.gaussian`, `stylize.dropShadow`, `stylize.outerGlow`, `stylize.innerGlow`, `stylize.feather`; every other effect id skipped with one warning per id | `effects::raster_effects`, `render::fx` | partial: 5 of about 120 effects (3-D revolve and the others are reported, not drawn) |
| F-VEC-11 | Live blends: steps, distance and smooth-colour spacing, straight and explicit spine, appearance interpolation, align to page and to path, ease | `doc::blend::blend_expand` | partial: key anchors and starts are ignored; Align to Path is approximate |
| F-VEC-12 | Live repeats (radial, grid, mirror) and symbol instances | `doc::pattern::RepeatSpec::expand`, `SymbolInstance` | partial: brick and hex tile types of a repeat grid draw as a plain grid |
| F-VEC-13 | Live envelope warps (`flag`, `arc`, `bulge`, `wave`, `fish`, `rise`, `squeeze`, `twist`, …); mesh and top-object envelopes degrade with a warning | `doc::live::{envelope, warp}` | partial: warp styles only; mesh and top-object envelopes keep the content undistorted |
| F-VEC-14 | Images: embedded base64 and v4 binary-tail images, PNG/JPEG/GIF/BMP, affine placement; linked images never read; WebP skipped with a warning | `doc::ImageObject`, `render::images` | done |
| F-VEC-15 | Patterns (tiling fills from pattern art) | `doc::PatternDef`, `render::pattern` | partial: tile spacing, overlap and tile types are ignored |
| F-VEC-16 | Text: runs with family, size, fill, left-to-right layout of point and area text from the font pack, text runs for search and copy; shaping and path text degrade with a warning | `doc::text`, `render::renderer::text` | partial: point and area text from the font pack; no shaping, bidi, vertical or path text |
| F-VEC-17 | Text runs, hit test, selection rectangles, copy, find | `render::text_geom` | done |
| F-VEC-18 | Outline: artboards with their layers as children; document properties (title, units, colour mode, generator, artboard count) | `doc::Document` | done |
| F-VEC-19 | View: paper themes, zoom, tiles, thumbnails through the paged viewer | shared | done |
| F-VEC-20 | Hostile input: named limits (size, unpacked size, nesting, nodes, anchors, blend steps, repeat instances, images), typed errors, no execution, no external read | `MAX_*` in `format`, `doc` | done |
| F-VEC-21 | UI: vector screen (sidebar with thumbnails and artboards, search, go-to, status bar, More menu), file chip, recents, open flow | `ui-dom` | done |

## 2. Order of work

1. Docs and plumbing: this plan, ADR 0022, `UPSTREAM.md`, kind in core (models, interface, detect, support, fake, contract).
2. Engine foundation: display-list additions (`shader` paint, `group` op with filters), geometry and colour.
3. Engine reading and lowering: file reader, model, nodes → display ops, appearance, gradients, clips, masks.
4. Engine live objects and effects: blend, repeat, envelope, blur/shadow/glow.
5. Engine surface: handle, images, symbols, patterns, text, outline, open dispatch.
6. Core services and UI: services branches, React store, `VectorScreen`, More menu, desktop open dialog.
7. Tests: unit per feature id, contract suite, hostile corpus, UI tests, desktop E2E.

## 3. Status

First round complete: all 21 ids have unit tests; the user-visible ones (01, 03 to 21) also have scenarios in `apps/desktop/e2e/specs/11-vector.spec.mjs` (14 scenarios, all passing in the
real app). 12 ids are **done**, 9 are **partial** (the gap is named in the table), none is todo. `pnpm check` and `pnpm test` pass. Known gaps, not in the id list: fidelity against VectorCraft
itself was never measured; the binary-tail marker is inferred; SVG and the other import formats are out of scope (study §12).
