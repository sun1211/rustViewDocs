// Long-session probe (performance round 3, phase 0): opens the photo documents and the 177-page report in the built app, scrolls
// each one through, closes two, hides the window for a while and shows it again. After every step it prints the working set of
// each Electron process (`app.getAppMetrics()`), so memory that is held for nothing shows up as a number, not a guess. With
// the e2e-only statistics hook (phase 2) it also prints the cache sizes the app reports about itself.
// Not part of the pass/fail suite:  pnpm bench:soak   (options: --hide=40 seconds hidden, --dpr=2 for a retina display,
// --pictures=<bytes> overrides the engine's picture budget, e.g. 107374182400 to see what an unbudgeted engine would hold)
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as sleep } from "node:timers/promises";
import { _electron as electron } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const flag = (name, fallback) => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? fallback;
const HIDE_SECONDS = Number(flag("hide", 40));
const dpr = flag("dpr", process.env.DPR ?? "");
const pictures = flag("pictures", "");
const work = mkdtempSync(join(tmpdir(), "viewdocs-soak-"));
mkdirSync(join(work, "data"));

// 1. Fixtures through vite-node (the builders are TypeScript): the four photo documents and the long report
const made = execFileSync("npx", ["vite-node", join(here, "make-perf-fixtures.mjs"), work, "--photos"], { cwd: join(root, "..", ".."), encoding: "utf8", maxBuffer: 1 << 24 });
const files = JSON.parse(made.split("\n").filter((l) => l.startsWith("{")).pop());

// 2. Launch the built app (an optional device scale factor makes it a retina display)
const app = await electron.launch({ args: [join(root, "dist/main/main.cjs"), "--e2e", ...(dpr ? [`--force-device-scale-factor=${dpr}`] : [])], env: { ...process.env, VIEWDOCS_DATA_DIR: join(work, "data"), VIEWDOCS_E2E_PICK: "", ...(pictures ? { VIEWDOCS_E2E_LIMITS: JSON.stringify({ maxDecodedImageBytes: Number(pictures) }) } : {}) } });
const page = await app.firstWindow();
await page.waitForSelector('[data-testid="empty-state"]');
const byId = (id) => page.locator(`[data-testid="${id}"]`);

/** Working set of every Electron process in MiB, grouped by type, and the total. */
async function metrics() {
  // The main process reports KiB per process; engine = Utility, renderer = Tab, plus GPU and the browser process
  const all = await app.evaluate(({ app: a }) => a.getAppMetrics().map((m) => ({ type: m.type, ws: m.memory.workingSetSize, priv: m.memory.privateBytes ?? 0 })));
  const mib = (kb) => Math.round(kb / 1024);
  const by = (type) => mib(all.filter((m) => m.type === type).reduce((a, m) => a + m.ws, 0));
  return { engine: by("Utility"), renderer: by("Tab"), gpu: by("GPU"), browser: by("Browser"), total: mib(all.reduce((a, m) => a + m.ws, 0)) };
}

/** The cache statistics the app reports about itself in e2e runs: the engine's (through main) and the renderer's. */
async function stats() {
  // The engine process answers through main's test hook; the renderer's own bitmap cache through the page's
  const engine = await app.evaluate(() => (globalThis.__viewdocsEngineStats ? globalThis.__viewdocsEngineStats() : undefined)).catch(() => undefined);
  const ui = await page.evaluate(() => (window.__viewdocsUiStats ? window.__viewdocsUiStats() : undefined)).catch(() => undefined);
  return engine && ui ? { ...engine, uiBitmapBytes: ui.bitmapBytes } : undefined;
}

/** Prints one step: the working sets and, when available, the cache sizes. */
async function report(label) {
  // The working sets from the OS view and, when the app offers them, its own cache statistics
  const m = await metrics(), s = await stats();
  const mib = (n) => String(Math.round(n / 1048576)).padStart(4);
  const caches = s ? `   | host bitmaps ${mib(s.renderBytes)}  pictures ${mib(s.pictureBytes)}  ui bitmaps ${mib(s.uiBitmapBytes)}  engine arrayBuffers ${mib(s.arrayBuffers)}  heap ${mib(s.heapUsed)}  rss ${mib(s.rss)} MiB` : "";
  console.log(`${label.padEnd(34)} engine ${String(m.engine).padStart(5)}  renderer ${String(m.renderer).padStart(5)}  gpu ${String(m.gpu).padStart(5)}  browser ${String(m.browser).padStart(4)}  total ${String(m.total).padStart(5)} MiB${caches}`);
  return m;
}

/** Closes the notices that open documents queue (fonts substituted). */
async function dismissNotices() {
  for (let i = 0; i < 6 && (await byId("warnings-modal").count()) > 0; i++) { await byId("warnings-ok").click(); await sleep(120); }
}

/** Opens a file through the scripted dialog and waits for its first page. */
async function open(path) {
  // The scripted dialog answers with this path; then wait for the first page and let thumbnails and notices settle
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, path);
  if ((await byId("open-file-button").count()) > 0) await byId("open-file-button").click(); else await page.keyboard.press("ControlOrMeta+o");
  await byId("page-canvas").first().waitFor({ timeout: 60000 });
  await sleep(1500);
  await dismissNotices();
}

/** Scrolls an element from top to bottom in steps, waiting a little at each so the pages it reaches are drawn. */
async function scrollThrough(testId, steps = 40, waitMs = 90) {
  // A viewer that is not on screen (a sheet has no thumbnail list) is skipped
  const present = await byId(testId).count();
  if (present === 0) return;
  for (let i = 1; i <= steps; i++) {
    await page.evaluate(([id, k, n]) => { const el = document.querySelector(`[data-testid="${id}"]`); el.scrollTop = ((el.scrollHeight - el.clientHeight) * k) / n; }, [testId, i, steps]);
    await sleep(waitMs);
  }
}

/** Closes the document that is showing (through its file chip). */
async function closeCurrent() {
  // The file chip opens the info panel, which has the close button; a pending notice would cover the chip
  await dismissNotices();
  await byId("file-chip").click();
  await byId("info-close-file").click();
  await sleep(500);
}

await report("start (home screen)");
const opened = [];
for (const [label, key] of [["photo report (6 x 12 MP JPEG)", "photoReport"], ["scanned PDF (12 pages)", "scan"], ["photo deck (70 slides)", "photoDeck"], ["photo report (2 x 12 MP PNG)", "photoPng"], ["long report (177 pages)", "long"]]) {
  await open(files[key]);
  // Main view first, then the thumbnail column, which decodes every picture of the document at a small size
  await scrollThrough("paged-viewport");
  await scrollThrough("thumbnail-list", 30, 90);
  await report(`after scroll: ${label}`);
  opened.push(label);
}
// 3. Close the last two documents; what the app still holds after that is memory nobody can see
await closeCurrent();
await closeCurrent();
await sleep(1500);
await report("after closing two documents");

/** The test runner keeps the page "visible" while it drives it, so the state a hidden window would have is delivered by hand. */
const setVisibility = (state) => page.evaluate((s) => {
  // The getter replaces the browser's own; the event is the one the app listens to
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => s });
  document.dispatchEvent(new window.Event("visibilitychange"));
}, state);

// 4. Hide the window for a while (what a user does when switching to another app for a long time)
await app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].hide(); });
await setVisibility("hidden");
await sleep(1000);
await report("hidden for 1 s");
// The app waits 30 s before giving memory back: the default hide of 40 s is long enough to see it
await sleep(HIDE_SECONDS * 1000);
await report(`hidden for ${HIDE_SECONDS} s`);

// 5. Show it again: how long until the page on screen is drawn, and the memory afterwards
await app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].show(); });
await setVisibility("visible");
const t0 = Date.now();
await page.waitForFunction(() => { const c = document.querySelector('[data-testid="page-canvas"], [data-testid="page-frame"] canvas'); return c !== null && c.width > 100; }, undefined, { timeout: 30000 });
console.log(`${"page on screen after show".padEnd(34)} ${Date.now() - t0} ms`);
await sleep(1000);
await report("shown again");
await app.close();
