# ADR 0022: Vector art as a fifth document kind

- **Status:** Accepted (2026-11-08)
- **Deciders:** project (owner request: view VectorCraft files in the same app, as was done for PDF)
- **Supersedes:** nothing. Extends [ADR 0018](0018-typescript-is-the-engine.md) and follows [ADR 0021](0021-pdf-document-kind.md).

## Context

ViewDocs views Word, Slides, Sheets and PDF. The owner wants VectorCraft documents (`.vectorcraft`, formerly `.drawcraft`) viewed too. The
study [`research/vectorcraft-study-and-port.md`](../research/vectorcraft-study-and-port.md) shows that a VectorCraft file is the *editable model* as
JSON (paths, appearance stacks, live objects, effects, symbols, patterns), and that its page unit is the **artboard**. An artboard is a paged raster
exactly as a PDF page is, so the shape of `PdfHandle` fits. The contract change is real: `DocumentKind`, `EngineDocument`, `EngineCapabilities` and
`engineApiVersion` all change (convention §11.1, §17).

## Decision

1. **`DocumentKind` gains `"vector"`.** `EngineDocument` gains `VectorHandle` (`kind: "vector"`), with the methods of `PdfHandle` (`pageCount` = artboards,
   `pageSize`, `setView({ paper })`, `render`, `renderArea`, `hitTest`, `selectionRects`, `textRuns`, `text`, `find`, `outline`, `links`).
   `ENGINE_API_VERSION` becomes **3**.
2. **`EngineCapabilities.vector` = `{ formats: ["vectorcraft", "drawcraft"], password: false, legacy: [], recalc: false }`.** The format matrix gets
   both extensions (openable, not legacy). `formats/detect-kind` recognises a VectorCraft document by `"format": "vectorcraft"` or `"drawcraft"` in the first
   4,096 bytes of JSON, or a gzip header together with the extension (content wins over the extension when it is JSON).
3. **The engine is TypeScript** (`packages/engine-ts/src/vector/`), a port of the behaviour of VectorCraft's `format`, `doc`, `geom`, `color`, `render`
   and `effects` crates (each module names its reference, convention §11.6.8). No new runtime dependency: gzip uses the approved `fflate`, images the
   engine's decoders, rasterising the engine's `Canvas`.
4. **Rendering reuses the PDF display list and rasteriser** (`pdf/display.ts`, `pdf/raster.ts`) with two additive features: a `shader` paint (colour from a
   function in its own space: gradients) and a `group` op (member ops rendered to a layer, filtered, composited with alpha, blend, clip and mask:
   transparency groups and effects). Existing PDF output stays byte-identical (checked by the digest oracle). Kind folders may import each other
   (word ↔ slides already do); foundation folders still must not import any kind, and the rule gains `vector`.
5. **Safety rules for vector documents** (convention §11.2, §11.4): nothing is executed or fetched: linked images are never read from disk, placed documents are
   not opened, plug-in effects and scripts do not exist. Every count, size and nesting level read from the file is capped before allocation (the caps are named in
   the engine and tested with crafted files): file size, gzip output size and ratio, JSON nesting, node count, anchors, blend steps, repeat instances, group layers,
   image pixels. Unknown fields are ignored; wrong-typed fields fall back to their defaults with a warning.
6. **The UI reuses the paged viewer**: a `VectorScreen` composes `PagedViewer`, the sidebar (thumbnails, artboards), the search bar, the go-to popover and the
   status bar as `PdfScreen` does. The More menu offers layout and paper like PDF.
7. **Deliberately not in this decision:** SVG and the other import formats, 3-D revolve, gradient mesh, brushes, arrowheads, width profiles, ICC colour, knockout
   groups, non-separable blend modes, geometry and pixel-filter effects other than blur, shadow and glow, text shaping (study §12). Each is reported through a warning
   (`feature-not-supported`) and never blocks viewing.

## Consequences

- Core services that branch on kind gain a case; `PagedHandle` becomes `WordHandle | PdfHandle | VectorHandle | SlidesHandle`. Helpers (`pageCountOf`, `pageSizeOf`,
  `isTextPaged`) keep the branching in one place.
- The engine contract suite and the fake gain a vector case; the fake's `capabilities` gains `vector`.
- `settings.json` recents may carry `kind: "vector"`; the zod schema accepts it (old files still decode).
- Fidelity is unmeasured against VectorCraft itself (no Rust toolchain here). Goldens come from this engine (convention §14.2).
- Documents that rely on 3-D revolve, meshes, brushes or live type draw approximately, with warnings, until those are ported by a later ADR.

## Compliance

- `pnpm check:trace`: feature ids `F-VEC-01…` (plan `plan/vector-view-plan.md`) each have a unit test, and every user-visible one an E2E scenario, tagged `[F-VEC-nn]`.
- `document-engine.contract.ts` runs a vector document in the shared corpus; hostile vector tests (`packages/engine-ts/test/vector-hostile.test.ts`) cover gzip bombs, deep
  nesting, huge counts, blend and repeat explosions, truncated and non-JSON files.
- dependency-cruiser: `vector/` is a kind folder; foundation folders must not import it.
