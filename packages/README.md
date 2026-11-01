# ViewDocs packages

| Package | Purpose |
|---|---|
| `@viewdocs/core` | Domain models, `DocumentEngine` contract, detection, view maths, services, stores, test fakes and the engine contract suite |
| `@viewdocs/engine-ts` | Pure TypeScript engine (Path B) for `.docx`, `.xlsx`/`.csv`, `.pptx` |
| `@viewdocs/node` | Read-only `NodeFileSource` and the `viewdocs` CLI |

```bash
pnpm install
pnpm build        # tsc -b over all packages
pnpm test         # build + vitest
node packages/node/dist/cli-entry.js info report.docx
node packages/node/dist/cli-entry.js svg deck.pptx 0 slide1.svg
node packages/node/dist/cli-entry.js sheet book.xlsx 0 100
```

Using the engine from code:

```ts
import { DocumentService, sceneToSvg } from "@viewdocs/core";
import { createEngine } from "@viewdocs/engine-ts";
import { NodeFileSource } from "@viewdocs/node";

const docs = new DocumentService({ files: new NodeFileSource(), engine: createEngine(), clock: { now: Date.now } });
const doc = await docs.open("report.docx");
if (doc.handle.kind === "word") svg = sceneToSvg(await doc.handle.renderScene(0));
```

Plan and status: `docs/plan/core-implementation-plan.md`.
