# `@viewdocs/engine-ts` dependencies

| Package | Why | Licence |
|---|---|---|
| `fflate` | Inflate ZIP parts (pure JS, no native code, runs on Hermes) | MIT |
| `fzstd` | Decompress the zstd chunks of a Figma `.fig` document, within a size cap (pure JS, no native code; ADR 0024) | MIT |

Every dependency must be pure JS, ESM, run on Node, browsers and Hermes, and have a compatible licence; adding one
needs an ADR (convention §18, ADR 0018).

XML parsing, number formats, layout and rendering are implemented in this package (see `src/package/xml.ts`, `src/sheet/numfmt.ts`)
so untrusted input is handled by code with explicit depth/size limits.
