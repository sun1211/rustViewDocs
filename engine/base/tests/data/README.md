# Test data of `vd-engine-base`

Made from `$SRC` (`viewDocs` v1.0 at `7ee47e8`), run from its checkout with `pnpm exec vite-node <script> -- <args>`.

| File | Script | Arguments |
|---|---|---|
| `xml-cases.jsonl` | `generate-xml.ts` (generator of `xml-differential.test.ts`, verbatim) | this file, and a path for all 32,003 cases |
| `containers.jsonl` | `generate-containers.ts` | `fixtures/corpus`, this file |
| `images.jsonl` | `generate-images.ts` (656 of 30,792 cases; `gif.ts` with its one-line LZW fix) | this file, and a path for all cases |
| `zip64.zip` | hand-built; `$SRC` reads `a.xml` as `<a>zip64</a>` | |

All cases: `VD_XML_CASES=<full file> cargo nextest run -p vd-engine-base --run-ignored all`.
All image cases: `VD_IMAGE_CASES=<full file> cargo nextest run -p vd-engine-base --run-ignored all -E 'test(image)'`.
