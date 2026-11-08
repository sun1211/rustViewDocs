# ADR 0023: Interface designs (FigCraft) as a sixth document kind

- **Status:** Accepted (2026-11-08)
- **Deciders:** project (owner request: view FigCraft files in the same app, as was done for PDF and VectorCraft)
- **Supersedes:** nothing. Extends [ADR 0018](0018-typescript-is-the-engine.md) and follows [ADR 0021](0021-pdf-document-kind.md) and [ADR 0022](0022-vector-document-kind.md).

## Context

ViewDocs views Word, Slides, Sheets, PDF and VectorCraft documents. The owner wants FigCraft documents (`.figcraft`) viewed too. The study
[`research/figcraft-study-and-port.md`](../research/figcraft-study-and-port.md) shows that a FigCraft file stores the **result** of its editor: node transforms and sizes after auto layout,
instance children materialised, paints resolved for the variable modes. A viewer draws the stored scene; it needs no layout engine and no variable system. A screen (a top-level frame) is a
fixed-size page, so the shape of `PdfHandle` fits again. The contract change is real: `DocumentKind`, `EngineDocument`, `EngineCapabilities` and `engineApiVersion` change.

## Decision

1. **`DocumentKind` gains `"design"`.** `EngineDocument` gains `DesignHandle` (`kind: "design"`), with the methods of `PdfHandle` (`pageCount` = screens, `pageSize`, `setView({ paper })`,
   `render`, `renderArea`, `hitTest`, `selectionRects`, `textRuns`, `text`, `find`, `outline`, `links`). `ENGINE_API_VERSION` becomes **4**.
2. **`EngineCapabilities.design` = `{ formats: ["figcraft"], password: false, legacy: [], recalc: false }`.** The format matrix gets `figcraft`. `formats/detect-kind` recognises a zip that holds
   `document.json`, or JSON with `"format": "figcraft"` in the first 4,096 bytes; content wins over the extension.
3. **The engine is TypeScript** (`packages/engine-ts/src/design/`), a port of the behaviour of FigCraft's `format`, `doc`, `render`, `text` and `geom` crates (each module names its reference,
   convention §11.6.8). No new runtime dependency: the archive goes through `OpcPackage` (`fflate`), images through the engine's decoders, pixels through the engine's `Canvas`.
4. **Rendering reuses the display list and rasteriser** of the PDF and vector kinds, with two further additive features: a `backdropBlur` group filter (blur what is already drawn under a node's
   shape) and a `boolean` op (operands combined as coverage planes). Existing output stays byte-identical (checked by hashing renders of the other kinds).
5. **Safety rules** (convention §11.2, §11.4): nothing is executed or fetched: prototype actions, plug-ins, links and external images do not exist for the viewer. Every count, size and nesting level
   read from the file is capped before allocation; the node graph (`parent`, `children`) is walked with a depth bound and a visited set so cycles and shared children cannot loop.
6. **The UI reuses the paged viewer**: `DesignScreen` composes the same pieces as `PdfScreen` and `VectorScreen`.
7. **Deliberately not in this decision:** image-paint filters, crop and tile, noise, texture and the glass shader, corner smoothing, variable-width strokes, arrowheads, text shaping, prototypes,
   comments, Dev Mode, boards, history and branches, and the other import formats (study §11). Each is reported through a warning and never blocks viewing.

## Consequences

- `PagedHandle` and `TextPagedHandle` gain `DesignHandle`; the snapshot's `pdf` field carries the paper view for PDF, vector and design documents.
- The fake engine and the contract suite gain a design case; `settings.json` recents may carry `kind: "design"`.
- Fidelity is unmeasured against FigCraft itself (no Rust toolchain here). Goldens come from this engine (convention §14.2).
- "Inter" and other design fonts are not shipped; text falls back to the bundled sans face and wraps inside the stored box.

## Compliance

- `pnpm check:trace`: ids `F-FIG-01…` (plan `plan/design-view-plan.md`) each have a unit test, and every user-visible one an E2E scenario, tagged `[F-FIG-nn]`.
- `document-engine.contract.ts` runs a design file; `packages/engine-ts/test/design-hostile.test.ts` covers archive bombs, deep nesting, cycles, huge counts and damaged files.
- dependency-cruiser: `design/` is a kind folder; foundation folders must not import it.
