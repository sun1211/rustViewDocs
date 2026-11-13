# ViewDocs packages

| Package | Purpose |
|---|---|
| `@viewdocs/core` | Domain models, the `DocumentEngine` contract, detection, limits, view maths (paged view, grid view, selection, search, outline, slide-show timing), services, zustand stores, test fakes and the contract suites |
| `@viewdocs/engine-ts` | The document engine (ADR 0018), pure TypeScript: `.docx/.doc/.rtf/.odt/.html/.md/.txt`, `.xlsx/.xlsb/.xls/.ods/.csv/.tsv` with optional recalculation, `.pptx`; Agile/Standard decryption; software rasteriser with TrueType glyphs |
| `@viewdocs/node` | Node adapters for core interfaces: read-only `NodeFileSource`, `NodeKeyValueStore`, `NodeFontProvider`, `readFontPack`, `StderrLogSink` |
| `@viewdocs/protocol` | Service RPC between a UI and the host that owns the engine: frames, a zod-validated method table, `serveViewer`, `createRemoteViewer`, transports |
| `@viewdocs/react` | Hooks over the viewer API: provider, snapshot store, cached and cancellable page/tile/thumbnail loading, sheet controller, search, outline, slide show |
| `@viewdocs/ui-native` | The mobile UI (React Native, bare, no Expo): theme, dialogs, the paged viewer, the Skia sheet painter, the slide show and the app root. Draws with Skia; Jest for components (`pnpm --filter @viewdocs/ui-native test`) |
| `@viewdocs/ui-dom` | The design system as React components and screens (Word, Excel, PowerPoint, home, dialogs), the paged viewer, the canvas sheet painter and the slide show |
| `@viewdocs/fonts` | OFL metric-compatible font pack (Carlito, Caladea, Liberation) with `manifest.json` hashes |
| `@viewdocs/tokens` | Design tokens (data), equal to the design system's token export |
| `@viewdocs/i18n` | Message catalogs for error, warning, viewer and UI keys |

The desktop app is `apps/desktop` (Electron); see `docs/desktop/convention.md`.

```bash
pnpm install
pnpm check        # typecheck, lint, boundaries, comments, trace, assets
pnpm test         # vitest over all packages and apps (unit, component, integration)
pnpm desktop      # build and start the desktop viewer
pnpm e2e          # build, then drive the desktop app with Playwright (9 spec files: every format, dialog, layout, shortcut, pixel baselines, budgets)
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
