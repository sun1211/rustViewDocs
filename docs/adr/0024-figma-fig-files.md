# ADR 0024: Figma `.fig` files open as designs, and `fzstd` joins the engine

- **Status:** Accepted (2026-11-08)
- **Deciders:** project (owner request: "need to read and support `*.fig`", after seven real Figma files in `~/Downloads` failed to open with `unsupported format: zip`)
- **Supersedes:** nothing. Extends [ADR 0023](0023-design-document-kind.md) and relaxes the dependency rule of [ADR 0018](0018-typescript-is-the-engine.md) by one library.

## Context

ADR 0023 added the `design` kind for FigCraft (`.figcraft`) files and left the other import formats out. The owner's files are **Figma** documents: a zip holding `canvas.fig`, `meta.json`, a
thumbnail and `images/<hash>`. `canvas.fig` is `fig-kiwi`, a little-endian version and length-prefixed chunks: a binary schema in the open *kiwi* format, then a message written with it, each
chunk compressed with **zstd** or raw deflate. The reference importer (`docs/research/figcraft/crates/format/src/fig*`, about 5,700 lines of Rust) shows what the message holds. Real files (measured on
seven, 0.4 to 172 MB) store, for nearly every layer, the **resolved** outline (`fillGeometry`, `strokeGeometry`), and for text the glyph outlines and their places (`derivedTextData`). Component
instances store only their overrides plus the layout the editor derived for them.

## Decision

1. **Figma files are a second input of the `design` kind**, not a seventh kind: same `DesignHandle`, same screens, same UI. `EngineCapabilities.design.formats` gains `"fig"`; the format matrix gets
   the `fig` extension; `formats/detect-kind` recognises a zip that holds `canvas.fig` (and no `document.json`). `ENGINE_API_VERSION` is unchanged: no handle shape changes.
2. **A new reader, `packages/engine-ts/src/design/figma/`,** turns the message into the existing design model: `container` (zip or bare canvas, chunks, capped inflation), `kiwi` (schema and
   message decoder), `scene` (a lazy node source with section flattening and instance expansion), `paints`, `text`, `geometry`. Nodes are made the first time the lowering asks for them, so a file
   with hundreds of screens costs only the screens that are drawn.
3. **Stored outlines are the shape.** `DNode` gains `fillPaths` and `strokePaths`; a stored stroke outline is filled with the stroke paints instead of being stroked, and a boolean node draws its
   stored result. Text uses `derivedTextData` glyph outlines when they are current, and the design engine's own layout with the substitute font otherwise (older files store none).
4. **One new runtime dependency: `fzstd`** (MIT, pure JavaScript, no native code, no network; by the author of `fflate`) for the zstd chunks. It is imported only by the engine
   (`fzstd-only-in-engine` in `.dependency-cruiser.cjs`) and listed in `packages/engine-ts/DEPENDENCIES.md`. Alternatives rejected: Node's `zlib.zstdDecompressSync` (the engine must also run in a
   browser and on Hermes); writing a zstd decoder (about 600 lines of security-sensitive code for no gain).
5. **Safety rules** (convention §11.2, §11.4): the file is data. Inflation is streamed and refused past the part limit; the schema and the message are decoded with bounded depth, definition and field
   counts and a value budget that follows the compressed size; array counts cannot exceed the bytes left; field names live on null-prototype objects; blobs are decoded with a command cap; node
   counts, override rows and instance recursion are capped; nothing is fetched or executed (prototypes, plug-ins, links, videos).
6. **FigJam whiteboards** (`fig-jam.`) are refused with `UnsupportedFormatError("FigJam whiteboard")`.
7. **Deliberately not in this decision:** shared styles and variable modes (the paints stored on a layer are drawn), constraint fitting of resized instances without stored layout, text on a path,
   image crop, tile and filters, noise, texture and glass, progressive blur, non-separable blend modes, slots, tables, connectors and stickers, and writing `.fig`.

## Consequences

- One more dependency to track for licences and advisories; its use is confined to one function (`inflateWithin`).
- A message can inflate to hundreds of megabytes: memory is bounded by the part limit and the value budget, and the `keep` filter in `read.ts` skips every node field the viewer does not use while
  decoding. Measured: the 172 MB file opens in 1.4 s and its first screen renders in 1.0 s.
- Fidelity is judged against the thumbnail each file embeds and the editor's documented behaviour; the reference was never run here (no Rust toolchain).
- Instance expansion follows the reference's override rules (outer rows win, derived layout applied unless stale, rows addressed by guid path or `overrideKey`), so wrong behaviour there would show as
  misplaced or missing layers inside component instances.

## Compliance

- `pnpm check:trace`: ids `F-FIG-18…21` (plan `plan/design-view-plan.md`) each have a unit test, and the user-visible ones an E2E scenario.
- `packages/engine-ts/test/figma-*.test.ts` cover the container, the decoder (including hostile schemas and messages), the scene and the instance rules, built from synthetic `.fig` files.
