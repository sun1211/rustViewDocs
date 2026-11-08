# ADR 0021: PDF as a fourth document kind

- **Status:** Accepted (2026-11-08)
- **Deciders:** project (owner request: view PDF files in the current UI)
- **Supersedes:** nothing. Extends [ADR 0018](0018-typescript-is-the-engine.md) (TypeScript is the engine) to a fourth kind.

## Context

ViewDocs views Word, Slides and Sheets. The owner wants PDF files viewed in the same app. The study
[`research/pdfcraft-study-and-port.md`](../research/pdfcraft-study-and-port.md) (PdfCraft v0.18.1 and the vendored `hayro-*`
crates it renders with) shows that a PDF page is a **paged raster**: a page has a size in points, is drawn to a bitmap,
and has text runs, links and an outline. That is the shape of `WordHandle`. The contract change is real, though:
`DocumentKind`, `EngineDocument`, `EngineCapabilities` and `engineApiVersion` all change (convention §11.1, §17).

## Decision

1. **`DocumentKind` gains `"pdf"`.** `EngineDocument` gains `PdfHandle` (`kind: "pdf"`), with the methods of `WordHandle`
   except layout: `pageCount`, `pageSize`, `setView({ paper })`, `render`, `renderArea`, `hitTest`, `selectionRects`,
   `textRuns`, `text`, `find`, `outline`, `links`. `ENGINE_API_VERSION` becomes **2**.
2. **`EngineCapabilities.pdf` = `{ formats: ["pdf"], password: true, legacy: [], recalc: false }`.** The format matrix
   (`formats/support`) gets `pdf` (openable, not legacy, password: true). `formats/detect-kind` recognises `%PDF-` in
   the first 1,024 bytes (content wins over the extension).
3. **The engine is TypeScript** (`packages/engine-ts/src/pdf/`), a port of the behaviour of PdfCraft's `cos`, `filters`,
   `crypt`, `render::text`, `inspect` and the vendored `hayro-syntax`/`hayro-interpret` (each module names its reference,
   convention §11.6.8). No new runtime dependency: Flate uses the already approved `fflate`; everything else is in-house.
4. **Rendering reuses the engine's rasteriser** (`raster/canvas.ts`), extended with even-odd fill, per-pixel clip
   masks and separable blend functions. A page is interpreted once into a display list (cached, bounded) and rasterised
   per `render`/`renderArea` call, like Word and Slides scenes.
5. **Safety rules for PDF** (convention §11.2, §11.4): nothing in a PDF is executed or fetched: JavaScript, XFA,
   launch and remote-go-to actions, embedded files, external streams (`/F` file specifications) and URI actions are
   ignored except `http`, `https` and `mailto` links, which go through core's link policy. Every count, length, size
   and nesting level read from the file is capped before allocation (the caps are named in the engine and tested with
   crafted files). Passwords stay in memory; permissions flags are read, not enforced (the viewer cannot write).
6. **The UI reuses the paged viewer**: a `PdfScreen` composes the same `PagedViewer`, sidebar (thumbnails, bookmarks),
   search bar, go-to popover and status bar as `WordScreen`. The More menu for PDF offers the paper theme and the shared
   items; Word-only items (markup, field codes) are not shown.
7. **Deliberately not in this decision:** JPEG 2000 and JBIG2 decoding, predefined non-Identity CMaps, ICC colour
   management, knockout groups, form interaction, signatures validation (study §12). Each is reported through a warning
   (`image-skipped`, `feature-not-supported`, `fonts-substituted`) and never blocks viewing.

## Consequences

- Core services that branch on kind gain a third case; `PagedHandle` becomes `WordHandle | PdfHandle | SlidesHandle`.
  Helpers (`pageCountOf`, `pageSizeOf`, `isTextPaged`) keep the branching in one place.
- The engine contract suite and the fake gain a PDF case; the fake's `capabilities` gains `pdf`.
- `settings.json` recents may now carry `kind: "pdf"`; the zod schema accepts it (old files still decode).
- Fidelity is unmeasured against Acrobat (as in the reference). Goldens come from this engine (convention §14.2).
- Scanned PDFs that use JBIG2 or JPEG 2000 show blank pages with a warning until those codecs are ported by a later ADR.

## Compliance

- `pnpm check:trace`: feature ids `F-PDF-01…` (plan `plan/pdf-view-plan.md`) each have a unit test, and every user-visible
  one an E2E scenario, tagged `[F-PDF-nn]`.
- `document-engine.contract.ts` runs a PDF in the shared corpus; hostile PDF tests (`packages/engine-ts/test/pdf-hostile.test.ts`)
  cover xref loops, deep nesting, decompression bombs, huge counts and truncated files.
- dependency-cruiser: `pdf/` is a kind folder; foundation folders must not import it.
