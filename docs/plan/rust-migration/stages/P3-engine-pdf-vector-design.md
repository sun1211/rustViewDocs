# P3 · Engine: PDF, vector, design, and the whole engine

**Goal:** the last three kinds are ported, and `RustEngine` is proven as a whole by the `$SRC` contract suite, the full
oracle and the `$SRC` engine benchmarks.

**Paths:** `$SRC` paths are under `packages/engine-ts/` unless they start with `packages/`, `apps/` or `tools/`. Every
step follows recipe `R:engine`.

## Steps

### P3-01 · PDF syntax, repair, filters, CCITT, security

Port from: `src/pdf/{objects,parser,document,filters,ccitt,crypt,open,geometry}.ts` · Target: `engine/pdf/src/`

**Implement**
1. Lexer, objects, xref tables and streams, **repair** with a warning, object streams.
2. Filters: Flate, LZW, ASCII85, ASCIIHex, RunLength, CCITT.
3. Security handler: RC4, AES-128/256.
4. Page tree with limits; `PdfHandle` with info, page sizes and typed errors (render and text come in P3-03, P3-04).

**Test** · `cargo nextest run -p vd-engine-pdf -E 'test(syntax)'`
1. Port `pdf-syntax` cases 1, 2, 3, 10, 16–21, 33, 35–39 (**16**).
2. Write: strings and streams of every encryption scheme decrypt to the oracle's plain bytes; an xref loop; a page tree
   cycle; `/Length` past the end.

**Evaluate**
1. Test command → pass.

### P3-02 · PDF font programs

Port from: `src/pdf/font/*` · Target: `engine/pdf/src/font/`

**Implement**
1. CFF, Type 1 (eexec), CMap programs, encodings and glyph names.
2. Font resource → glyph lookup (Type 3 procedures run in P3-03).

**Test** · `cargo nextest run -p vd-engine-pdf -E 'test(font)'`
1. Port `pdf-fonts` cases 6, 8, 15 (**3**).
2. Write: a damaged CFF index; a CMap with a huge range; a Type 1 charstring loop.

**Evaluate**
1. Test command → pass.

### P3-03 · PDF render

Port from: `src/pdf/{interp,page,display,raster,colorspace,functions,image,shading}.ts` · Target: `engine/pdf/src/`

**Implement**
1. Content interpreter: state, paths, clips, text, forms with a depth limit, inline images, optional content,
   annotations.
2. Colour spaces, functions, images (JPX and JBIG2 skipped with a warning), shadings and patterns.
3. The **display list** (vector and design reuse it) and the rasteriser with transparency groups.

**Test** · `cargo nextest run -p vd-engine-pdf -E 'test(render) | test(font)'`
1. Port the 54 listed cases (`pdf-render` 37, `pdf-fonts` 11, `jpeg-reduced` 2, `pdf-hostile` 2, `pdf-syntax` 1,
   `picture-cache` 1).
2. Write: 10⁶ operators stop at the limit; a form that draws itself; an image over the pixel limit.
3. Write `oracle_pdf` pixels for every PDF.

**Evaluate**
1. Test command → pass; `oracle_pdf` pixels within the D5 bar.

### P3-04 · PDF text, find, outline, links, hostile files

Port from: `src/pdf/{text,outline,handle}.ts` · Target: `engine/pdf/src/`

**Implement**
1. Text runs with glyph edges, find, the bounded text cache.
2. Bookmarks and destinations; links (URI and GoTo only). Add the dispatch arm.

**Test** · `cargo nextest run -p vd-engine-pdf`
1. Port the 51 listed cases (`pdf-syntax` 22, `pdf-text` 16, `pdf-hostile` 8, `pdf-fonts` 5).
2. Write: `/JavaScript` and `/Launch` actions give no link.
3. Extend `oracle_pdf` to text, outline, links and find.

**Evaluate**
1. Test command → all pass; `oracle_pdf` complete.

### P3-05 · Vector (VectorCraft)

Port from: `src/vector/*` · Target: `engine/vector/src/`

**Implement**
1. Reader: gzip, JSON, images, the old `.drawcraft` name.
2. Lowering to the display list; gradients, meshes, effects, live blends, repeats, envelopes, text.
3. `VectorHandle`; dispatch arm.

**Test** · `cargo nextest run -p vd-engine-vector`
1. Port `vector-render` 27, `vector-live` 13, `vector-hostile` 7, `vector-text` 7, `vector-read` 5 (**59**).
2. Write `oracle_vector` for every vector file.

**Evaluate**
1. Test command → pass; `oracle_vector` passes.

### P3-06 · Design (FigCraft)

Port from: `src/design/*.ts` · Target: `engine/design/src/`

**Implement**
1. Reader: zip or bare `document.json`.
2. Shapes, vector networks, paints, strokes, effects, masks, booleans, text, lowering.
3. `DesignHandle`; dispatch arm.

**Test** · `cargo nextest run -p vd-engine-design -E 'not test(figma)'`
1. Port `design-render` 22, `design-hostile` 6, `design-read` 6 (**34**).
2. Write: an instance cycle.
3. Write `oracle_design` for every FigCraft file.

**Evaluate**
1. Test command → pass; `oracle_design` passes for FigCraft files.

### P3-07 · Figma `.fig`

Port from: `src/design/figma/*` · Target: `engine/design/src/figma/`

**Implement**
1. Container, kiwi schema, deflate and zstd chunks.
2. Scene, stored outlines and glyph layouts, instances expanded from their mains.

**Test** · `cargo nextest run -p vd-engine-design`
1. Port `figma-scene` 10, `figma-read` 8 (**18**).
2. Write: a kiwi length past the buffer; a zstd bomb.
3. Extend `oracle_design` to every `.fig` file.

**Evaluate**
1. Test command → pass; `oracle_design` passes for every `.fig` file.

### P3-08 · Whole engine: contract suite, full oracle, `vd-dev`

Port from: `src/{engine,index}.ts`; `packages/core/src/testing/`; `tools/viewdocs-dev/{cli,png}.mjs` · Target:
`engine/engine/`, `crates/test-support/src/contract.rs`, `tools/vd-dev/`, `xtask/src/oracle.rs`

**Implement**
1. Every dispatch arm (encrypted OLE, legacy OLE, text formats, ZIP, PDF, vector, design), `TS_CAPABILITIES`, font
   registration once per id.
2. The contract suite in `test-support` as a function over any `DocumentEngine`.
3. `cargo xtask oracle` over the whole corpus (report: files, worst %).
4. `tools/vd-dev`: `info`, `text`, `png`, `sheet`, `find`.

**Test** · `cargo nextest run -p vd-engine -p viewdocs`
1. Port `document-engine.contract` 78 and the 5 listed cases of `hostile`, `formats`, `photo-fixtures`,
   `picture-cache` (**83**); run the contract on `RustEngine` **and** on `RemoteEngine` through a real engine process.
2. Write: `vd-dev` equals `$SRC` `viewdocs-dev` for 5 files (text and info byte-equal, png within D5).

**Evaluate**
1. Test command → pass.
2. `cargo xtask oracle` → every corpus file within the bar.

### P3-09 · Engine performance vs `$SRC`

Port from: `apps/desktop/e2e/{bench-engine,digest-engine,bench-images}.mjs` · Target: `xtask/src/perf.rs`, engine crates

**Implement**
1. Port the engine bench (fonts, open, layout, render, thumbnail) and the digest (SHA-256 of pages, runs, windows) to
   `cargo xtask perf --engine`.
2. Profile and fix the slow phases without changing output.

**Test** · `cargo xtask perf --engine --repeat 5`
1. The bench and digest runs; the digest recorded before the first optimisation.

**Evaluate**
1. Every phase median ≤ `fixtures/perf/mac-primary.json`.
2. The digest is the same before and after each optimisation.
3. `cargo xtask oracle` still green.

## Phase gate

- [ ] `plan.py cases` of P1, P2 and P3 all ported: every `packages/engine-ts/test` case except the 2 that test the
  TypeScript fixture builder.
- [ ] `cargo xtask oracle` green for every corpus file; engine phases ≤ `$SRC`; `vd-dev` works.
- [ ] CI on 3 OSes (README Q2), including `cargo xtask oracle` (the maths source must not depend on the OS).
