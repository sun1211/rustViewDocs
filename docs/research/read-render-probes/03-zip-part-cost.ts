// Probe: cost of one OpcPackage.bytes() call as the number of ZIP entries grows (the reader inflates one part with `unzipSync` + a filter).
import { performance } from "node:perf_hooks";

// The repo root: run the probe from there
const REPO = process.cwd();
const core = await import(`${REPO}/packages/core/dist/index.js`);
const { OpcPackage } = await import(`${REPO}/packages/engine-ts/dist/package/opc.js`);
const { zipSync, strToU8 } = await import(`${REPO}/node_modules/fflate/esm/index.mjs`);

for (const entries of [600, 3000, 12000, 40000]) {
  // A package of many tiny parts; each read asks for one of them by name
  const files: Record<string, Uint8Array> = {};
  for (let i = 0; i < entries; i++) files[`ppt/slides/slide${i}.xml`] = strToU8(`<s n="${i}"/>`);
  const pkg = new OpcPackage(zipSync(files), core.limitsFor("desktop"));
  const reads = 1000;
  const t0 = performance.now();
  for (let i = 0; i < reads; i++) pkg.bytes(`ppt/slides/slide${(i * 7) % entries}.xml`);
  const per = (performance.now() - t0) / reads;
  console.log(`${String(entries).padStart(6)} entries: ${per.toFixed(3)} ms per part read (${reads} reads)`);
}
