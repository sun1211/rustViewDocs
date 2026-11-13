// Startup and first-open probe (architect §11 budgets): launches the built app cold several times and prints how long it takes
// to reach the window, the first paint, the home screen, and then the first page of a small Word, Slides and Sheet file.
// Not part of the pass/fail suite; run it after changes to startup or the open path:  node e2e/startup.mjs [runs] [--cold]
// `--cold` runs `sudo -n purge` before each launch, so the OS file cache is empty like after a boot (review §3.3); it needs
// passwordless sudo for `purge` and is manual only. Without that permission it says so and stops instead of printing warm numbers.
import { execFileSync } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";

const RUNS = Number(process.argv.find((a, i) => i >= 2 && /^\d+$/.test(a)) ?? 5);
const COLD = process.argv.includes("--cold");
/** Empties the OS file cache; false when the machine does not allow it without a password. */
function purge() {
  // `-n` makes sudo fail at once instead of asking for a password
  try { execFileSync("sudo", ["-n", "purge"], { stdio: "ignore" }); return true; } catch { return false; }
}
// A cold probe that cannot purge would print warm numbers under a cold label, so it stops here
if (COLD && !purge()) { console.log("cold mode is unavailable: `sudo -n purge` is not allowed here (add a sudoers rule for purge, or run warm)"); process.exit(0); }
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const work = mkdtempSync(join(tmpdir(), "viewdocs-startup-"));

// 1. Fixtures through vite-node (the engine's builders are TypeScript)
const out = execFileSync("npx", ["vite-node", join(here, "make-fixtures.mjs"), work], { cwd: join(root, "..", ".."), encoding: "utf8" });
const files = JSON.parse(out.split("\n").filter((l) => l.startsWith("{")).pop());
const cases = [["word 4 pages", files.report, "page-canvas"], ["slides", files.deck, "page-canvas"], ["sheet", files.budget, "status:rows"], ["word 90 pages", files.long, "page-canvas"]];

/** Median of a list of numbers. */
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const samples = {};
const add = (name, ms) => { (samples[name] ??= []).push(ms); };

for (let run = 0; run < RUNS; run++) {
  // 2. A cold launch with its own settings folder (nothing remembered, no recents)
  const data = mkdtempSync(join(work, "data-"));
  // A cold run starts with an empty OS file cache (the launch then reads Electron, the bundle and the font pack from disk)
  if (COLD) purge();
  const t0 = Date.now();
  const app = await electron.launch({ args: [join(root, "dist/main/main.cjs"), "--e2e"], env: { ...process.env, VIEWDOCS_DATA_DIR: data, VIEWDOCS_E2E_PICK: "" } });
  add("launch (process up, debugger attached)", Date.now() - t0);
  const page = await app.firstWindow();
  add("first window object", Date.now() - t0);
  await page.waitForSelector('[data-testid="empty-state"]', { timeout: 30000 });
  add("home screen visible (time to interactive)", Date.now() - t0);
  // 3. Renderer timeline from the browser's own clock, converted to "ms since t0" through the shared epoch
  const timeline = await page.evaluate(() => {
    const nav = performance.getEntriesByType("navigation")[0];
    const fcp = performance.getEntriesByType("paint").find((p) => p.name === "first-contentful-paint");
    return { origin: performance.timeOrigin, dcl: nav.domContentLoadedEventEnd, load: nav.loadEventEnd, fcp: fcp ? fcp.startTime : 0 };
  });
  add("renderer: navigation start", timeline.origin - t0);
  add("renderer: DOMContentLoaded", timeline.origin + timeline.dcl - t0);
  add("renderer: first contentful paint", timeline.origin + timeline.fcp - t0);
  // 4. Open each small file from the home screen and wait for its first pixels
  for (const [kind, path, selector] of cases) {
    if (!path) continue;
    await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, path);
    // The clock runs inside the page, from the click on the home button to the moment the first canvas is in the DOM (React
    // draws its pixels in the same commit), so the time of Playwright's own polling is not part of the number
    const ms = await page.evaluate(({ selector }) => new Promise((resolve) => {
      // "status:rows" = the sheet's status bar has its dimensions (the geometry arrived, the first window is drawn with it);
      // anything else is the test id of an element that appears when the first bitmap does
      const ready = () => (selector === "status:rows" ? (document.querySelector('[data-testid="status-left"]')?.textContent ?? "").includes("rows") : document.querySelector(`[data-testid="${selector}"]`) !== null);
      const t0 = performance.now();
      const observer = new MutationObserver(() => { if (ready()) { observer.disconnect(); resolve(performance.now() - t0); } });
      observer.observe(document.body, { childList: true, subtree: true, characterData: true });
      document.querySelector('[data-testid="open-file-button"]').click();
    }), { selector });
    add(`open ${kind}: click to first pixels`, ms);
    // A notice (substituted fonts) can cover the top bar: dismiss it, then close the document through its file chip
    for (let i = 0; i < 4 && (await page.locator('[data-testid="warnings-modal"]').count()) > 0; i++) { await page.locator('[data-testid="warnings-ok"]').click(); await page.waitForTimeout(100); }
    await page.locator('[data-testid="file-chip"]').click();
    await page.locator('[data-testid="info-close-file"]').click();
    await page.waitForSelector('[data-testid="empty-state"]', { timeout: 10000 });
  }
  await app.close();
}
for (const [name, xs] of Object.entries(samples)) console.log(`${name.padEnd(48)} median ${String(Math.round(median(xs))).padStart(5)} ms   min ${String(Math.round(Math.min(...xs))).padStart(5)}   max ${String(Math.round(Math.max(...xs))).padStart(5)}`);
