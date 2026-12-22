// Records what `$SRC` reads from every ZIP and compound file of the corpus, and from damaged copies of the small ones.
// Run from the `$SRC` checkout: pnpm exec vite-node <this file> -- <fixtures/corpus> <containers.jsonl>
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
const SRC = process.cwd();
const { OpcPackage } = await import(`${SRC}/packages/engine-ts/src/package/opc.ts`);
const { parseCfb } = await import(`${SRC}/packages/engine-ts/src/package/cfb.ts`);
const { limitsFor } = await import(`${SRC}/packages/core/src/formats/limits.ts`);

const [corpus, out] = process.argv.slice(-2) as [string, string];
const sha = (b: Uint8Array | string) => createHash("sha256").update(b).digest("hex").slice(0, 16);
const error = (e: any) => `${e.constructor.name}${e.limit ? ":" + e.limit : ""}`;
const attempt = (f: () => unknown) => { try { return f(); } catch (e) { return error(e); } };
const tree = (n: any): any => typeof n === "string" ? n : { n: n.name, a: Object.entries(n.attrs), c: n.children.map(tree) };

function zip(bytes: Uint8Array, limits: any) {
  let pkg: any;
  try { pkg = new OpcPackage(bytes, limits); } catch (e) { return { open: error(e) }; }
  const parts: unknown[] = [];
  for (const name of pkg.names) {
    const data = attempt(() => { const b = pkg.bytes(name); return b === undefined ? "none" : `${b.length}:${sha(b)}`; });
    const row: unknown[] = [name, data];
    if (/\.(xml|rels)$/i.test(name)) row.push(attempt(() => { const x = pkg.xml(name); return x ? sha(JSON.stringify(tree(x))) : "none"; }));
    if (!/\.rels$/i.test(name)) row.push(attempt(() => sha(JSON.stringify(pkg.rels(name).map((r: any) => [r.id, r.type, r.target, r.external])))));
    parts.push(row);
  }
  return { open: "ok", parts };
}

function cfb(bytes: Uint8Array, limits: any) {
  let file: any;
  try { file = parseCfb(bytes, limits.maxPartBytes); } catch (e) { return { open: error(e) }; }
  return { open: "ok", parts: file.names.map((name: string) => [name, attempt(() => { const b = file.stream(name); return `${b.length}:${sha(b)}`; })]) };
}

const files: string[] = [];
const walk = (dir: string) => { for (const e of readdirSync(dir, { withFileTypes: true })) e.isDirectory() ? walk(join(dir, e.name)) : files.push(join(dir, e.name)); };
walk(corpus);
files.sort();

let seed = 1234567;
const random = (n: number) => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return Math.floor((seed / 4294967296) * n); };
const TIGHT = [{ maxZipEntries: 4 }, { maxPartBytes: 600 }, { maxTotalBytes: 2000 }, { maxXmlDepth: 3 }, { maxXmlNodes: 10 }, { maxCompressionRatio: 0.5 }];

const lines: string[] = [];
const run = (file: string, bytes: Uint8Array, change: any) => {
  const limits = { ...limitsFor("desktop"), ...change.limits };
  const kind = bytes[0] === 0x50 && bytes[1] === 0x4b ? "zip" : "cfb";
  lines.push(JSON.stringify({ file, ...change, kind, ...(kind === "zip" ? zip(bytes, limits) : cfb(bytes, limits)) }));
};
let damaged = 0;
for (const path of files) {
  const bytes = new Uint8Array(readFileSync(path));
  const isZip = bytes[0] === 0x50 && bytes[1] === 0x4b, isCfb = bytes[0] === 0xd0 && bytes[1] === 0xcf;
  if (!isZip && !isCfb) continue;
  const file = relative(corpus, path);
  run(file, bytes, {});
  if (bytes.length > 40_000 || damaged >= 60) continue;
  damaged++;
  TIGHT.forEach((limits) => run(file, bytes, { limits }));
  // Truncations and byte changes, the same in both languages because they are written down
  for (let k = 0; k < 3; k++) { const cut = random(bytes.length); run(file, bytes.subarray(0, cut), { cut }); }
  for (let k = 0; k < 8; k++) {
    const flips = Array.from({ length: 1 + random(4) }, () => [k < 4 ? random(bytes.length) : bytes.length - 1 - random(Math.min(400, bytes.length)), 1 + random(255)]);
    const copy = bytes.slice();
    for (const [at, x] of flips) copy[at!]! ^= x!;
    run(file, copy, { flips });
  }
}
writeFileSync(out, lines.join("\n") + "\n");
console.log(lines.length, "cases");
