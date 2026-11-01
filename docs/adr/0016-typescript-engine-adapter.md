# 0016: A TypeScript engine adapter (`@viewdocs/engine-ts`) until the Rust adapters exist

- Status: accepted (temporary; superseded when spikes S1–S3 deliver the Rust adapters)
- Date: 2026-11-01
- Deciders: owner

## Context

Convention §0.2, §11.1 and §18 say Office files are parsed, laid out and rasterised only in the Rust engine
(ADR 0007), reached through `DocumentEngine` (ADR 0005). The build machine has no Rust toolchain, so `engine-wasm`,
`engine-napi` and `engine-mobile` cannot be built or tested. The research documents describe a "Path B" TypeScript
engine as the fallback (WordCraft §10, DeckCraft §12, GridCraft §11).

## Decision

1. `@viewdocs/engine-ts` is an **engine adapter** in the sense of convention §5.5. It implements the full
   `DocumentEngine` contract of architect §4.4, including **bitmap** rendering for Word and Slides (ADR 0008) through
   its own software rasteriser and TrueType glyph renderer.
2. Office parsing in TypeScript is allowed **only inside `packages/engine-ts/src`**. Core keeps only the routing sniff
   in `formats/detect` (unchanged rule). No UI, app or other package parses Office internals.
3. It passes the same `document-engine.contract.ts` suite and hostile corpus as the Rust adapters will.
4. Fonts come from `@viewdocs/fonts` through `DocumentEngine.registerFonts` (ADR 0012); it bundles none itself.
5. Features listed as out of scope in `plan/full-implementation-study.md` §5 stay with the Rust engine.

## Consequences

- The whole stack runs and is testable today; the Rust adapters later replace it with no change to core.
- Fidelity is lower than the Rust engines (heuristic layout rules, no shaping for complex scripts, no effects).
- Two implementations of the contract must agree on the corpus once the Rust adapters exist (convention §14.2):
  differences are bugs in the TS adapter.

## Compliance

- dependency-cruiser: only `engine-ts` may depend on `fflate`; core may not import `@viewdocs/engine-*`.
- `document-engine.contract.ts` runs against `engine-ts` in CI.
