// Per-call probe: opens documents in the built app and prints, for each viewer call, how long the renderer waited for the
// answer and how many bytes came back, plus what the page's main thread spent on pixels. The difference between a call's time
// and the engine's own time (bench-engine.mjs) is the cost of the wire and of the queue behind it.
// Not part of the pass/fail suite:  node e2e/calls.mjs      (--dpr=2, or DPR=2 in the environment, shows a retina display: 4x the pixels)
import { execFileSync } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const work = mkdtempSync(join(tmpdir(), "viewdocs-calls-"));
const out = execFileSync("npx", ["vite-node", join(here, "make-fixtures.mjs"), work], { cwd: join(root, "..", ".."), encoding: "utf8" });
const files = JSON.parse(out.split("\n").filter((l) => l.startsWith("{")).pop());

// The device scale factor comes from --dpr=N (works in every shell) or from the DPR variable
const dprValue = process.argv.find((a) => a.startsWith("--dpr="))?.slice(6) ?? process.env.DPR;
const dpr = dprValue ? [`--force-device-scale-factor=${dprValue}`] : [];
const app = await electron.launch({ args: [join(root, "dist/main/main.cjs"), "--e2e", ...dpr], env: { ...process.env, VIEWDOCS_DATA_DIR: join(work, "data"), VIEWDOCS_E2E_PICK: "" } });
const page = await app.firstWindow();

/** Runs in the page before the app's own code: wraps the message port and the canvas so every call and paint is timed. */
function instrument() {
  // 1. What the main thread spends on pixels: every putImageData with its size, and every long task the browser reports
  const sent = new Map();
  window.__calls = [];
  window.__paint = [];
  const put = CanvasRenderingContext2D.prototype.putImageData;
  CanvasRenderingContext2D.prototype.putImageData = function timedPut(img, ...rest) {
    // Time the real call and keep the pixel count it was given
    const t = performance.now();
    const r = put.call(this, img, ...rest);
    window.__paint.push({ what: `putImageData ${((img.width * img.height * 4) / 1048576).toFixed(1)} MiB`, at: Math.round(t), ms: Math.round((performance.now() - t) * 10) / 10 });
    return r;
  };
  new PerformanceObserver((list) => {
    // Long tasks (> 50 ms) are what the reader feels as a stall
    for (const e of list.getEntries()) window.__paint.push({ what: "long task", at: Math.round(e.startTime), ms: Math.round(e.duration) });
  }).observe({ entryTypes: ["longtask"] });
  // 2. Remember when each request left the page...
  const post = MessagePort.prototype.postMessage;
  MessagePort.prototype.postMessage = function timedPost(message, ...rest) {
    // Only request frames are tracked (cancel frames have no answer)
    if (message && message.t === "req") sent.set(message.id, { method: message.method, at: performance.now() });
    return post.call(this, message, ...rest);
  };
  // 3. ...and when its answer arrived, with the size of the bitmap if there was one
  const original = Object.getOwnPropertyDescriptor(MessagePort.prototype, "onmessage");
  Object.defineProperty(MessagePort.prototype, "onmessage", {
    configurable: true,
    get: original.get,
    set(handler) {
      // The app installs one handler per port; ours runs first, then the app's
      // (installing a wrapper instead of the handler keeps the app's own code untouched)
      original.set.call(this, (event) => {
        // Responses carry the id of their request; events (snapshots) have none and pass straight through
        const d = event.data;
        if (d && d.t === "res" && sent.has(d.id)) {
          // The answer to a tracked request: record the wait and the payload
          const s = sent.get(d.id);
          const bytes = d.value && d.value.rgba ? d.value.rgba.byteLength : 0;
          window.__calls.push({ method: s.method, ms: Math.round((performance.now() - s.at) * 10) / 10, bytes, at: Math.round(s.at) });
        }
        return handler(event);
      });
    },
  });
}
await page.addInitScript(instrument);
await page.reload();
await page.waitForSelector('[data-testid="empty-state"]');

// A person opens a file seconds after the app starts, not within 100 ms: let the engine's background work (its rasteriser threads
// start 200 ms after it is ready) settle first, so the probe sees the app as it is used (CALLS_SETTLE_MS=0 for the very first moments)
await page.waitForTimeout(Number(process.env.CALLS_SETTLE_MS ?? 1500));
for (const [label, key, selector] of [["word 4 pages", "report", "page-canvas"], ["pitch deck", "deck", "page-canvas"], ["budget sheet", "budget", "sheet-canvas"]]) {
  // 1. Open the file through the scripted dialog and wait for its first pixels
  await page.evaluate(() => { window.__calls.length = 0; });
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, files[key]);
  const t = Date.now();
  await page.locator('[data-testid="open-file-button"]').click();
  await page.waitForSelector(`[data-testid="${selector}"]`);
  const first = Date.now() - t;
  // 2. Let the background work (thumbnails, neighbours) finish, then print everything that happened
  await page.waitForTimeout(600);
  const calls = await page.evaluate(() => window.__calls);
  const paint = await page.evaluate(() => window.__paint.splice(0));
  console.log(`\n== ${label}: first pixels after ${first} ms (as Playwright sees it)`);
  for (const p of paint) console.log(`  +${String(p.at).padStart(6)} ms  [main thread] ${p.what.padEnd(26)} ${String(p.ms).padStart(7)} ms`);
  for (const c of calls) console.log(`  +${String(c.at).padStart(6)} ms  ${c.method.padEnd(14)} ${String(c.ms).padStart(7)} ms  ${c.bytes ? `${(c.bytes / 1048576).toFixed(1)} MiB` : ""}`);
  // 3. Back to the home screen for the next file (a notice about substituted fonts may cover the top bar)
  while ((await page.locator('[data-testid="warnings-modal"]').count()) > 0) { await page.locator('[data-testid="warnings-ok"]').click(); await page.waitForTimeout(100); }
  await page.locator('[data-testid="file-chip"]').click();
  await page.locator('[data-testid="info-close-file"]').click();
  await page.waitForSelector('[data-testid="empty-state"]');
}
await app.close();
