# `@viewdocs/engine-ts` dependencies

| Package | Why | Licence |
|---|---|---|
| `fflate` | Inflate ZIP parts (pure JS, no native code, runs on Hermes) | MIT |

XML parsing, number formats, layout and rendering are implemented in this package (see `src/xml.ts`, `src/sheet/numfmt.ts`)
so untrusted input is handled by code with explicit depth/size limits.
