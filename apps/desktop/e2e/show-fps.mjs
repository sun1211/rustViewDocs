// Slide-show frame-rate probe (performance round 3, phase 0): starts a show on the photo deck at a retina device scale and
// counts how many frames are drawn during a one-second fade, and the median time between them. A transition draws two
// slides and composites them for every frame, which is where the review found a few frames per second (N-3).
// Not part of the pass/fail suite:  pnpm bench:show [runs]   (default 3; --dpr=2 is the default here)
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as sleep } from "node:timers/promises";
import { _electron as electron } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const RUNS = Number(process.argv.find((a, i) => i >= 2 && /^\d+$/.test(a)) ?? 3);
const dpr = process.argv.find((a) => a.startsWith("--dpr="))?.slice(6) ?? "2";
const work = mkdtempSync(join(tmpdir(), "viewdocs-show-"));
mkdirSync(join(work, "data"));
/** Median of a list of numbers. */
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

// 1. A deck of 12 slides with a 12 MP photo on the master and a one-second fade into every slide
const made = execFileSync("npx", ["vite-node", join(here, "make-show-fixture.mjs"), work], { cwd: join(root, "..", ".."), encoding: "utf8", maxBuffer: 1 << 24 });
const deck = JSON.parse(made.split("\n").filter((l) => l.startsWith("{")).pop()).deck;

const coldRuns = [], warmRuns = [];
for (let run = 0; run < RUNS; run++) {
  // 2. A fresh app per run, at the retina scale
  const app = await electron.launch({ args: [join(root, "dist/main/main.cjs"), "--e2e", `--force-device-scale-factor=${dpr}`], env: { ...process.env, VIEWDOCS_DATA_DIR: join(work, `data-${run}`), VIEWDOCS_E2E_PICK: "" } });
  const page = await app.firstWindow();
  await page.waitForSelector('[data-testid="empty-state"]');
  const byId = (id) => page.locator(`[data-testid="${id}"]`);
  // 3. Count every bitmap the show canvas receives: the wrapper records the time of each putImageData of show frame size
  await page.addInitScript(() => {
    window.__frames = [];
    const put = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function counted(img, ...rest) {
      // Only the show canvas draws a bitmap this large at once (thumbnails and tiles are smaller)
      if (this.canvas && this.canvas.closest && this.canvas.closest('[data-testid="show-root"]')) window.__frames.push(performance.now());
      return put.call(this, img, ...rest);
    };
  });
  await page.reload();
  await page.waitForSelector('[data-testid="empty-state"]');
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, deck);
  await byId("open-file-button").click();
  await byId("page-canvas").first().waitFor({ timeout: 60000 });
  // Dismiss the font notice that covers the toolbar
  for (let i = 0; i < 4 && (await byId("warnings-modal").count()) > 0; i++) { await byId("warnings-ok").click(); await sleep(150); }
  await sleep(1000);
  // 4. Start the show (full screen is stubbed so the test machine's window does not animate) and wait for the first slide
  await app.evaluate(({ BrowserWindow }) => { const w = BrowserWindow.getAllWindows()[0]; let on = false; w.isFullScreen = () => on; w.setFullScreen = (v) => { on = v; }; });
  await byId("present-button").click();
  await byId("show-canvas").waitFor({ timeout: 30000 });
  await sleep(1500);
  // 5. One fade, measured: advance one slide and keep the frames drawn in the next 1.4 seconds that fall inside the fade
  const fade = async () => {
    // Forget earlier frames and note the start time, press the key, give the fade time to run, then read the frame times
    await page.evaluate(() => { window.__frames.length = 0; window.__t0 = performance.now(); });
    await page.keyboard.press("ArrowRight");
    await sleep(1400);
    const times = (await page.evaluate(() => window.__frames.map((t) => t - window.__t0))).filter((t) => t <= 1100);
    const gaps = times.slice(1).map((t, i) => t - times[i]);
    return { count: times.length, first: times[0] ?? NaN, gap: gaps.length ? median(gaps) : NaN };
  };
  // The cold fade is the first time slide 2 is entered (its picture is decoded and its scene built on the way); then go back,
  // let the show settle, and enter it again: the warm fade pays only for drawing and compositing
  const cold = await fade();
  await page.keyboard.press("ArrowLeft");
  await sleep(3000);
  const warm = await fade();
  coldRuns.push(cold); warmRuns.push(warm);
  await app.close();
}
for (const [label, runs] of [["cold fade (first entry)", coldRuns], ["warm fade (entered again)", warmRuns]]) {
  console.log(`${label.padEnd(26)} frames in the 1 s fade: median ${median(runs.map((r) => r.count))} (runs ${runs.map((r) => r.count).join(", ")})   first frame ${Math.round(median(runs.map((r) => r.first)))} ms   between frames ${Math.round(median(runs.map((r) => r.gap)))} ms`);
}
