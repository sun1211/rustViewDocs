# ViewDocs packages

| Package | Purpose |
|---|---|
| `@viewdocs/core` | Domain models, the `DocumentEngine` contract, detection, limits, view maths (paged view, grid view, selection, search, outline, slide-show timing), services, zustand stores, test fakes and the contract suites |
| `@viewdocs/engine-ts` | The document engine (ADR 0018), pure TypeScript: `.docx/.doc/.rtf/.odt/.html/.md/.txt`, `.xlsx/.xlsb/.xls/.ods/.csv/.tsv` with optional recalculation, `.pptx`; Agile/Standard decryption; software rasteriser with TrueType glyphs |
| `@viewdocs/node` | Node adapters for core interfaces: read-only `NodeFileSource`, `NodeKeyValueStore`, `NodeFontProvider`, `readFontPack`, `StderrLogSink` |
| `@viewdocs/fonts` | OFL metric-compatible font pack (Carlito, Caladea, Liberation) with `manifest.json` hashes |
| `@viewdocs/tokens` | Design tokens (data) |
| `@viewdocs/i18n` | Message catalogs for error, warning and viewer keys |

```bash
pnpm install
pnpm check        # typecheck, lint, boundaries, comments, trace, assets
pnpm test         # vitest over all packages
pnpm build
# Developer CLI (ADR 0017), after `pnpm build`:
node tools/viewdocs-dev/cli.mjs info report.docx
node tools/viewdocs-dev/cli.mjs png deck.pptx 0 slide1.png 1.5
node tools/viewdocs-dev/cli.mjs sheet book.xlsx 0 100
node tools/viewdocs-dev/cli.mjs find report.docx "quarterly"
```

Using the engine from code:

```ts
import { DocumentService } from "@viewdocs/core/services";
import { createTsEngine } from "@viewdocs/engine-ts";
import { NodeFileSource } from "@viewdocs/node";

const files = new NodeFileSource();
const docs = new DocumentService({ files, engine: createTsEngine(), interaction, clock: { now: Date.now }, limits });
const doc = await docs.open(await files.describe("report.docx"));
if (doc.handle.kind === "word") {
  const bitmap = await doc.handle.render({ page: 0, scale: 1 });
}
```

Plan and status: `docs/plan/full-implementation-study.md` (§7).
