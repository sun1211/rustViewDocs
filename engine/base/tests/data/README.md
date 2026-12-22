# Test data of `vd-engine-base`

Made from `$SRC` (`viewDocs` v1.0 at `7ee47e8`), run from its checkout with `pnpm exec vite-node <script> -- <args>`.

| File | Script | Arguments |
|---|---|---|
| `xml-cases.jsonl` | `generate-xml.ts` (generator of `xml-differential.test.ts`, verbatim) | this file, and a path for all 32,003 cases |
| `containers.jsonl` | `generate-containers.ts` | `fixtures/corpus`, this file |
| `zip64.zip` | hand-built; `$SRC` reads `a.xml` as `<a>zip64</a>` | |

All cases: `VD_XML_CASES=<full file> cargo nextest run -p vd-engine-base --run-ignored all`.
