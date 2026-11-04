// Performance probe (architect §11 budgets): opens large documents in the built app and prints timings.
// Not part of the pass/fail suite; run it after changes to the viewer to see whether a budget moved.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const work = mkdtempSync(join(tmpdir(), "viewdocs-perf-"));
mkdirSync(join(work, "data"));

// 1. Fixtures through vite-node
const out = execFileSync("npx", ["vite-node", join(here, "make-perf-fixtures.mjs"), work], { cwd: join(root, "..", ".."), encoding: "utf8" });
const files = JSON.parse(out.split("\n").filter((l) => l.startsWith("{")).pop());
for (const [name, path] of Object.entries(files)) console.log(`${name}: ${(statSync(path).size / 1024 / 1024).toFixed(1)} MB`);

// 2. Launch
const app = await electron.launch({ args: [join(root, "dist/main/main.cjs"), "--e2e"], env: { ...process.env, VIEWDOCS_DATA_DIR: join(work, "data"), VIEWDOCS_E2E_PICK: "" } });
const page = await app.firstWindow();
await page.waitForSelector('[data-testid="empty-state"]');
const byId = (id) => page.locator(`[data-testid="${id}"]`);

/** Opens a file and returns the milliseconds until `selector` is visible. */
async function timeOpen(path, selector) {
  // The scripted dialog answers with this path; the open starts from the home button or from the keyboard
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, path);
  const start = Date.now();
  if ((await byId("open-file-button").count()) > 0) await byId("open-file-button").click(); else await page.keyboard.press("ControlOrMeta+o");
  await page.waitForSelector(selector, { timeout: 180000 });
  return Date.now() - start;
}

// 3. A long Word document: time to the first page, then scroll through the whole thing
let ms = await timeOpen(files.long, '[data-testid="page-canvas"]');
console.log(`word 3000 paragraphs: first page after ${ms} ms`);
await page.locator('[data-testid="warnings-ok"]').click({ timeout: 2000 }).catch(() => undefined);
const pages = await byId("status-left").textContent();
console.log(`  ${pages}`);
const frames = await page.evaluate(async () => {
  // The scrolling viewport of the pages
  const v = document.querySelector('[data-testid="paged-viewport"]');
  // Scroll in 40 steps from the top to the bottom, counting animation frames and the slowest frame
  let slowest = 0, frames = 0, last = performance.now();
  const total = v.scrollHeight - v.clientHeight;
  await new Promise((resolve) => {
    // One step per animation frame, so the frame times measure what scrolling costs
    let step = 0;
    const tick = () => {
      // Time since the previous frame, keeping the slowest
      const now = performance.now();
      slowest = Math.max(slowest, now - last); last = now; frames++;
      v.scrollTop = (total * ++step) / 40;
      if (step < 40) requestAnimationFrame(tick); else resolve();
    };
    requestAnimationFrame(tick);
  });
  return { frames, slowest: Math.round(slowest), mounted: document.querySelectorAll('[data-testid="page-frame"]').length };
});
console.log(`  scroll through all pages: ${frames.frames} frames, slowest ${frames.slowest} ms, ${frames.mounted} page frames mounted at the end`);
await page.waitForSelector('[data-testid="page-canvas"]');

// 4. A 200,000-row sheet: time to the first paint, then jump to the end
ms = await timeOpen(files.tall, '[data-testid="sheet-canvas"]');
console.log(`sheet 200,000 rows: grid after ${ms} ms`);
await page.waitForFunction(() => document.querySelector('[data-testid="status-left"]')?.textContent.includes("rows"), undefined, { timeout: 60000 });
console.log(`  ${await byId("status-left").textContent()}`);
const t0 = Date.now();
await page.keyboard.press("ControlOrMeta+g");
await byId("goto-input").fill("A199990");
await byId("goto-input").press("Enter");
await page.waitForFunction(() => document.querySelector('[data-testid="cell-formula"]')?.textContent === "Item 199990", undefined, { timeout: 60000 });
console.log(`  jump to row 199,990 and show its value: ${Date.now() - t0} ms`);
await app.close();
