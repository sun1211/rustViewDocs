// Probe: deep nesting in the text-based Word inputs (RTF groups, HTML elements, Markdown indentation): what happens at open and at first layout?
import { performance } from "node:perf_hooks";

// The repo root: run the probe from there
const REPO = process.cwd();
const { createTsEngine } = await import(`${REPO}/packages/engine-ts/dist/index.js`);
const core = await import(`${REPO}/packages/core/dist/index.js`);
const LIMITS = core.limitsFor("desktop");
const enc = (s: string): Uint8Array => new TextEncoder().encode(s);

const cases: [string, string, () => string][] = [
  ["rtf 100k nested groups", "n.rtf", () => `{\\rtf1${"{".repeat(100_000)}x${"}".repeat(100_000)}}`],
  ["rtf 2M nested groups", "n.rtf", () => `{\\rtf1${"{".repeat(2_000_000)}x${"}".repeat(2_000_000)}}`],
  ["html 50k nested div", "n.html", () => `<html><body>${"<div>".repeat(50_000)}x${"</div>".repeat(50_000)}</body></html>`],
  ["html 500k nested div", "n.html", () => `<html><body>${"<div>".repeat(500_000)}x${"</div>".repeat(500_000)}</body></html>`],
  ["html 20k nested table", "n.html", () => `<html><body>${"<table><tr><td>".repeat(20_000)}x${"</td></tr></table>".repeat(20_000)}</body></html>`],
  ["html 50k nested ul", "n.html", () => `<html><body>${"<ul><li>".repeat(50_000)}x${"</li></ul>".repeat(50_000)}</body></html>`],
  ["markdown list indented 200k spaces", "n.md", () => `${" ".repeat(200_000)}- deep\n`],
  ["markdown 300k nested quotes", "n.md", () => `${">".repeat(300_000)} quoted\n`],
];
for (const [label, name, make] of cases) {
  const bytes = enc(make());
  const t0 = performance.now();
  let result = "";
  try {
    const h: any = await createTsEngine().open({ name, bytes, limits: LIMITS });
    const tOpen = Math.round(performance.now() - t0);
    try { const t1 = performance.now(); const pages = h.pageCount; result = `opened in ${tOpen} ms; first layout ${Math.round(performance.now() - t1)} ms, ${pages} page(s)`; }
    catch (e) { const err = e as Error; result = `opened in ${tOpen} ms; LAYOUT threw ${err.constructor.name}(${err.message.slice(0, 60)}) [typed: ${err instanceof core.ViewDocsError}]`; }
  } catch (e) { const err = e as Error; result = `open threw ${err.constructor.name}(${err.message.slice(0, 60)}) after ${Math.round(performance.now() - t0)} ms [typed: ${err instanceof core.ViewDocsError}]`; }
  console.log(`${label.padEnd(36)} (${Math.round(bytes.length / 1024)} KiB): ${result}`);
}
