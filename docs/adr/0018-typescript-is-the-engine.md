# 0018: TypeScript is the document engine

- Status: accepted
- Date: 2026-11-01
- Deciders: owner
- Supersedes: 0007 (engines are Rust), 0013 (Rust workspace and `unsafe` rules), 0014 (vendoring the Rust engines),
  0016 (TypeScript engine as a temporary adapter)
- Amends: 0002 (no Cargo workspace), 0008 (draw lists may replace engine bitmaps, see Decision 5), 0011 (no native
  engine module on mobile)

## Context

The first architecture wrapped the three Rust engines (WordCraft, DeckCraft, GridCraft) behind `DocumentEngine` and
shipped them as three binary adapters: `engine-wasm` (web), `engine-napi` (desktop, CLI) and `engine-mobile` (iOS,
Android). ADR 0016 added `@viewdocs/engine-ts` as a stopgap because no Rust toolchain was available.

Building it showed:

- **A viewer needs a small part of the Rust code.** The three engines are about 766,000 lines of Rust. Most of it is
  editing, undo, commands, MCP, the egui UI, PDF export, proofing and media codecs. The read, lay out and draw paths
  a viewer needs fit in a much smaller TypeScript port: `engine-ts` already passes the full contract suite in
  about 9,700 lines.
- **One language removes three toolchains.** The TypeScript engine runs unchanged on Node (Electron utility process,
  CLI), in browsers and Web Workers, and on Hermes (React Native). There are no `.wasm`, `.node` or per-ABI mobile
  binaries, no Cargo, no `unsafe` binding crates and no prebuild matrix.
- **The contract held.** Core never had to change for the TypeScript engine. Every guarantee (bytes not paths,
  typed errors, limits, cancellation, no write API) is enforced by the same `document-engine.contract.ts` suite.

The costs are known: JavaScript is slower than Rust for layout, rasterisation and recalculation; Hermes on iOS has
no JIT; complex-script shaping (Arabic, Indic) has no pure-TypeScript equivalent of HarfRust; and the port must
reach the Rust engines' fidelity feature by feature.

## Decision

1. **`@viewdocs/engine-ts` is the document engine.** It is the only package that parses, lays out or rasterises
   Office files. The package name stays (a rename would touch every import for no behavioural gain).
2. **The Rust engines are the reference, not a dependency.** `docs/research/<engine>/` stays a read-only copy at the
   revision recorded in `docs/research/UPSTREAM.md`. Ported code cites what it ports
   (`// Engine: $WORDCRAFT layout::para`). Nothing is vendored or built from it. `engine/`, `engine-wasm`,
   `engine-napi` and `engine-mobile` are not created.
3. **The engine is a pure TypeScript library** with core's compile guard (`lib: ["ES2022"]`, `types: []`, one
   `ambient.d.ts`): no DOM, Node, Electron or React Native APIs, no I/O, no network, no `eval`. Its only runtime
   dependencies are pure, ESM, Hermes-compatible libraries listed in `packages/engine-ts/DEPENDENCIES.md`.
4. **It runs off the UI thread on every platform:** Electron utility process (desktop), Web Worker (web), a
   background JavaScript runtime (mobile, **Proposed**, confirmed by spike T1), in-process in the CLI and tests. The
   host is a thin wrapper in the app's composition root, not a separate adapter package.
5. **Rendering (amends ADR 0008, Proposed).** The Contract stays as it is (`engineApiVersion` 1): Word and Slides
   return straight-alpha bitmaps from the engine's software rasteriser. Spike T3 decides whether `engineApiVersion`
   2 adds a **draw-list** output (the engine's scene in points) that platform painters (Canvas2D on desktop and web,
   Skia on mobile) draw instead. If it does, the software rasteriser stays as the reference painter for the CLI,
   thumbnails, tests and as the fallback.
6. **Shaping.** Simple scripts are shaped by the engine's own TrueType code. Complex-script shaping is added later
   through `harfbuzzjs` (WASM, MIT) behind a module boundary, by its own ADR. Until then complex scripts render
   unshaped and are listed in the plan's reduced features.
7. **Performance is a budget, not a hope.** Architect §11 budgets apply to the TypeScript engine. Spike T2 measures
   them on Node, a browser worker and Hermes with large files (200-page document, 50 MB deck, 1M-row CSV).
   Lazy layout, bounded windows and the `OpenLimits` are the levers; a budget that cannot be met is revised in the
   plan with the measurement, not silently relaxed.

## Consequences

- Easier: one build, one test runner, one language for contributors; every platform runs the same engine code, so
  cross-backend differences disappear; the contract suite and hostile corpus run on Node, browser and Hermes in CI.
- Harder: fidelity depends on porting effort (tracked by the `F-…` feature ids in `plan/`); speed on mobile is the
  largest risk (spike T1/T2); complex-script shaping needs an extra library.
- Golden images now come from `engine-ts` at a pinned commit (a regression oracle). Fidelity is checked against
  reference renders (Office or LibreOffice) with a recorded tolerance.
- Revisit if spike T2 shows a budget cannot be met on a target platform: a Rust or WASM implementation of that one
  hot path may be added behind the same module boundary by a new ADR, without changing `DocumentEngine`.

## Compliance

- dependency-cruiser: only `packages/engine-ts` may import `fflate` for Office packages; no package imports
  `@viewdocs/engine-ts` except apps' composition roots, tools and tests; inside the engine the foundation folders
  (`package`, `crypto`, `image`, `raster`, `fonts`, `scene`) never import the kind folders (`word`, `slides`,
  `sheet`, `chart`, `formats`).
- `packages/engine-ts/tsconfig.json` keeps `lib: ["ES2022"]` and `types: []`.
- `document-engine.contract.ts` and the hostile corpus run against `engine-ts` in CI.
- `pnpm check:trace` keeps every feature id tested; convention §11.6 lists the engine coding rules.
