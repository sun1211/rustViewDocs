// Interaction probe (performance round 3, phase 3): what the host does while the reader scrolls and zooms, and how much search indexing
// gets in the way. Run it against any build of the app:  pnpm bench:interact [--app=<path to apps/desktop>] [--dpr=2] [--runs=3]
//   1. fast scroll: scrolls a long document page by page at 12 ms steps and counts the renders the host ran to the end, the ones it
//      was told to cancel, and the renders that finished for pages that are no longer on screen (wasted work);
//   2. zoom while indexing: opens a 300-page PDF, starts content search (which indexes every open document), zooms at once, and times
//      the sharp bitmap of the page being read; then waits until indexing is done and times the same zoom again.
// Not part of the pass/fail suite. The same fixtures are used whatever build runs, so two builds can be compared.
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..", "..", "..");
const flag = (name, fallback) => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? fallback;
const appRoot = flag("app", join(repo, "apps/desktop"));
const dpr = flag("dpr", "2");
const RUNS = Number(flag("runs", 3));
/** Median of a list of numbers. */
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const work = mkdtempSync(join(tmpdir(), "viewdocs-interact-"));

// 1. Fixtures through vite-node from this repository, so every build under test opens the same files
const make = (script, ...args) => JSON.parse(execFileSync("npx", ["vite-node", join(here, script), work, ...args], { cwd: repo, encoding: "utf8", maxBuffer: 1 << 26 }).split("\n").filter((l) => l.startsWith("{")).pop());
const files = { ...make("make-perf-fixtures.mjs"), ...make("make-indexing-fixture.mjs") };

/** Runs in the page before the app's own code: records every request frame and its answer, with times. */
function instrument() {
  // 1. Requests by id (method, arguments, time sent) and answers by id (ok or the error kind, time received)
  window.__req = new Map();
  window.__res = new Map();
  // 2. Every request frame leaving the page is noted, then sent on unchanged
  const post = MessagePort.prototype.postMessage;
  MessagePort.prototype.postMessage = function logged(message, ...rest) {
    if (message && message.t === "req") window.__req.set(message.id, { method: message.method, args: message.args, at: performance.now() });
    return post.call(this, message, ...rest);
  };
  const original = Object.getOwnPropertyDescriptor(MessagePort.prototype, "onmessage");
  Object.defineProperty(MessagePort.prototype, "onmessage", {
    configurable: true, get: original.get,
    set(handler) {
      original.set.call(this, (event) => {
        // Answers carry the id of their request; the app's own handler runs after ours
        const d = event.data;
        if (d && d.t === "res") window.__res.set(d.id, { ok: d.ok, kind: d.ok ? "" : d.error.kind, at: performance.now() });
        return handler(event);
      });
    },
  });
}

/** Starts the app (a fresh settings folder) with the recording installed. */
async function launch() {
  // 1. A fresh settings folder, so nothing is remembered from the previous run
  const data = mkdtempSync(join(work, "data-"));
  mkdirSync(data, { recursive: true });
  // 2. The built app of the chosen folder at the chosen device scale, with the recording installed before its own code runs
  const app = await electron.launch({ args: [join(appRoot, "dist/main/main.cjs"), "--e2e", `--force-device-scale-factor=${dpr}`], env: { ...process.env, VIEWDOCS_DATA_DIR: data, VIEWDOCS_E2E_PICK: "" } });
  const page = await app.firstWindow();
  await page.addInitScript(instrument);
  await page.reload();
  await page.waitForSelector('[data-testid="empty-state"]');
  return { app, page };
}

/** Opens a file through the scripted dialog and waits for its first page. */
async function open(app, page, path) {
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, path);
  await page.locator('[data-testid="open-file-button"]').click();
  await page.waitForSelector('[data-testid="page-canvas"]', { timeout: 60000 });
  // Notices about substituted fonts cover the page: close them
  for (let i = 0; i < 4 && (await page.locator('[data-testid="warnings-modal"]').count()) > 0; i++) { await page.locator('[data-testid="warnings-ok"]').click(); await sleep(100); }
  await sleep(1500);
}

/** The requests sent since `since` (a time in the page's clock) joined with their answers. */
const requestsSince = (page, since) => page.evaluate((t) => [...window.__req.entries()].filter(([, r]) => r.at >= t).map(([id, r]) => ({ id, method: r.method, args: r.args, at: r.at, answer: window.__res.get(id) ?? undefined })), since);

const scrollRuns = [];
const zoomBusy = [], zoomIdle = [], indexMs = [];
for (let run = 0; run < RUNS; run++) {
  // ---- 1. fast scroll through the 177-page report ------------------------------------------------------------------
  {
    const { app, page } = await launch();
    await open(app, page, files.long);
    const start = await page.evaluate(() => performance.now());
    // One page height every 30 ms down to page 60: pages mount for a moment and unmount again
    const pageHeight = await page.evaluate(() => document.querySelector('[data-testid="page-frame"]').getBoundingClientRect().height + 16);
    for (let i = 1; i <= 60; i++) { await page.evaluate((y) => { document.querySelector('[data-testid="paged-viewport"]').scrollTop = y; }, i * pageHeight); await sleep(12); }
    await sleep(1500);
    const reqs = await requestsSince(page, start);
    const renders = reqs.filter((r) => r.method === "renderPage" || r.method === "renderTile");
    const done = renders.filter((r) => r.answer?.ok);
    const cancelled = renders.filter((r) => r.answer && !r.answer.ok && r.answer.kind === "cancelled");
    // Pages on screen at the end: those within two pages of the last scroll position (what the reader can still see)
    const last = await page.evaluate(() => { const c = document.querySelector('[data-testid="pager-input"]'); return Number(c.value) - 1; });
    const wasted = done.filter((r) => Math.abs(r.args[1] - last) > 3);
    scrollRuns.push({ sent: renders.length, done: done.length, cancelled: cancelled.length, wasted: wasted.length });
    await app.close();
  }
  // ---- 2. zoom while indexing -----------------------------------------------------------------------------------------
  {
    const { app, page } = await launch();
    await open(app, page, files.book);
    // Content search over every open document starts indexing the 300 pages (Ctrl/Cmd+Shift+F opens it)
    const t0 = Date.now();
    await page.keyboard.press("ControlOrMeta+Shift+f");
    await page.waitForSelector('[data-testid="palette"]');
    await page.locator('[data-testid="palette-input"]').fill("apples");
    await sleep(150);
    await page.keyboard.press("Escape");
    // 2a. Zoom at once, while indexing runs: how long until the sharp bitmap of the page being read arrives
    const zoom = async () => {
      // The time is taken in the page's own clock, the same one the recording uses
      const at = await page.evaluate(() => performance.now());
      await page.keyboard.press("ControlOrMeta+=");
      // The zoom settles for a moment, then the page is asked for at the new scale: wait for that request's answer
      for (let i = 0; i < 200; i++) {
        const asked = (await requestsSince(page, at)).filter((r) => r.method === "renderPage" && r.args[1] === 0 && r.answer?.ok);
        if (asked.length > 0) return Math.round(Math.min(...asked.map((r) => r.answer.at)) - at);
        await sleep(25);
      }
      return NaN;
    };
    zoomBusy.push(await zoom());
    // 2b. Wait until indexing has finished (the palette's status line stops saying it is still reading), then zoom again
    await page.keyboard.press("ControlOrMeta+Shift+f");
    await page.waitForSelector('[data-testid="palette"]');
    await page.locator('[data-testid="palette-input"]').fill("apples");
    for (let i = 0; i < 600; i++) {
      // A short timeout: the line disappears once everything is read, and a missing element must not stall the loop
      const status = await page.locator('[data-testid="palette-status"]').first().textContent({ timeout: 300 }).catch(() => "");
      if (!/reading/i.test(status ?? "") && i > 2) break;
      await sleep(250);
    }
    indexMs.push(Date.now() - t0);
    await page.keyboard.press("Escape");
    await sleep(500);
    zoomIdle.push(await zoom());
    await app.close();
  }
}
const col = (xs, key) => median(xs.map((x) => x[key]));
console.log(`fast scroll through the long report (60 pages at 12 ms, DPR ${dpr}, median of ${RUNS}):`);
console.log(`  render requests sent ${col(scrollRuns, "sent")}   ran to the end ${col(scrollRuns, "done")}   cancelled ${col(scrollRuns, "cancelled")}   finished for pages no longer on screen ${col(scrollRuns, "wasted")}`);
console.log(`zoom of page 1 of a 300-page PDF to its sharp bitmap (median of ${RUNS}):  while indexing ${median(zoomBusy)} ms (runs ${zoomBusy.join(", ")})   after indexing ${median(zoomIdle)} ms (runs ${zoomIdle.join(", ")})   search ready after ${Math.round(median(indexMs) / 1000)} s`);
