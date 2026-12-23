// Writes stored.json: what v1.0 draws for nodes that carry stored outlines and stored text (only the Figma reader
// makes them), built here as a model by hand. The same model is built in ../stored.rs.
// Run in a v1.0 checkout: npx vite-node <this file> <where to write stored.json>
import { writeFileSync } from "node:fs";

const v1 = process.cwd();
const { readDocument } = await import(v1 + "/packages/engine-ts/src/design/model.ts");
const { createDesignHandle } = await import(v1 + "/packages/engine-ts/src/design/handle.ts");
const { PdfPath } = await import(v1 + "/packages/engine-ts/src/pdf/geometry.ts");
const { FontDb } = await import(v1 + "/packages/engine-ts/src/fonts/font-db.ts");
const d = await import(v1 + "/packages/engine-ts/test/fixtures/design.ts");
const { at, box, figDoc, frame, rect, rgba, solid } = d;

const ring = (p: any, x0: number, y0: number, x1: number, y1: number) => { p.moveTo(x0, y0); p.lineTo(x1, y0); p.lineTo(x1, y1); p.lineTo(x0, y1); p.close(); };
const path = (rings: number[][]) => { const p = new PdfPath(); for (const r of rings) ring(p, r[0]!, r[1]!, r[2]!, r[3]!); return p; };
const hole = [{ path: path([[0, 0, 60, 60], [15, 15, 45, 45]]), evenOdd: true }];
const [red, blue, black] = [solid(230, 40, 30), solid(20, 60, 220), solid(0, 0, 0)];

const doc = figDoc([{ background: rgba(255, 255, 255), children: [frame(0, 0, 200, 200, {}, [
  rect(10, 10, 60, 60, red, { name: "filled" }),
  rect(80, 10, 60, 60, red, { name: "stroked", strokes: [blue] }),
  box("booleanOp", 10, 80, 60, 60, { name: "boolean", fills: [blue] }),
  box("text", 80, 80, 100, 40, { name: "text", characters: "x", fills: [black] }),
  box("text", 80, 130, 100, 40, { name: "turned", characters: "x", transform: [0, 1, -1, 0, 180, 130], fills: [black] }),
  box("booleanOp", 10, 150, 60, 40, { name: "outer", fills: [red], op: "union" }, [rect(0, 0, 30, 30, black, { name: "inner" })]),
])] }]);
const model: any = readDocument(doc, async () => undefined);
const nodes = new Map<number, any>();
for (const id of Object.keys(doc.nodes)) nodes.set(Number(id), model.nodes.get(Number(id)));
const named = (name: string) => [...nodes.values()].find((n) => n.name === name);
const set = (name: string, more: any) => { const n = named(name); nodes.set(n.id, { ...n, ...more }); };
const lines = [
  { text: "abc", x: 0, y: 0, w: 30, h: 12, edges: [0, 10, 20, 30] },
  { text: "de", x: 5, y: 14, w: 20, h: 12, edges: [] },
];
const stored = { parts: [{ path: path([[0, 0, 40, 10]]), fills: undefined }, { path: path([[0, 15, 40, 25]]), fills: model.nodes.get(named("stroked").id).strokes }], lines };
set("filled", { fillPaths: hole });
set("stroked", { fillPaths: hole, strokePaths: [{ path: path([[-4, -4, 64, 4]]), evenOdd: false }, { path: path([[-4, 40, 30, 50]]), evenOdd: false }] });
set("boolean", { fillPaths: hole });
set("text", { text: { ...named("text").text, stored } });
set("turned", { text: { ...named("turned").text, stored } });
set("inner", { fillPaths: hole });

const handle: any = createDesignHandle({ ...model, nodes: { get: (id: number) => nodes.get(id) } }, { fonts: new FontDb(), maxPages: 10, maxBitmapSide: 4096 } as any);
const b = await handle.render({ page: 0, scale: 1 });
writeFileSync(process.argv[process.argv.length - 1]!, JSON.stringify({ doc, rgba: Buffer.from(b.rgba).toString("base64"), runs: handle.textRuns(0), warnings: handle.warnings }) + "\n");
