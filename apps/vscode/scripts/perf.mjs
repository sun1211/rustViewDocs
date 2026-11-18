// Performance probe (plan VS5-03): measures the extension in the real VS Code and prints the numbers the budgets are about.
// Not part of the pass/fail suite; run it after changes to the extension or the viewer:   pnpm --filter DocView perf
//
// It builds the same two documents as the desktop probe (`apps/desktop/e2e/make-perf-fixtures.mjs`: a 3000-paragraph Word file of 177 pages and a
// 200,000-row sheet), opens them in VS Code and measures: activation, worker boot, the first page (cold: the first document of the window, which
// starts the worker; warm: the worker is already up), scrolling, the sheet, and the memory the window holds after every ViewDocs tab is hidden.
//
// Budgets (plan VS5-03): activation under 100 ms; first page within 1.5 x desktop; memory after hiding at or below desktop's.
// The desktop numbers come from `pnpm bench:perf` (first page, sheet) and from the same procedure run on the desktop app (memory):
//   --desktop-first-page=<ms of the desktop's first open>   --desktop-reopen=<ms of a second open>   --desktop-memory=<MiB held over an idle empty app after hiding>
// Without them the VS Code numbers are printed and only the budget that needs no reference is judged. Exit code 1 when a judged budget is missed.
import { execFileSync, spawnSync } from "node:child_process";
import { rmSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { MOD, app, byId, closeAllEditors, dismissNotices, extensionState, frameShowing, launch, onlyFrame, openFile, page, prepare, quit, root, runCommandId, wideLayout, workspace } from "../test/e2e/lib/harness.mjs";

const repo = join(root, "..", "..");
const flag = (name) => { const value = process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3); return value === undefined ? undefined : Number(value); };
/** The window size of the measurements: the wide layout with the sidebar docked, like the desktop window. */
const WIDTH = 1700, HEIGHT = 950;
/** How long the ViewDocs tabs stay hidden: the memory policy gives memory back after 30 s, so this leaves room for the release to finish. */
const HIDE_SECONDS = Number(process.argv.find((a) => a.startsWith("--hide="))?.slice(7) ?? 40);
const results = {};

/** Working set of every Electron process in MiB, grouped by type, and the total (the numbers `app.getAppMetrics()` gives, like the desktop soak probe). */
async function metrics() {
  // 1. Per process: the type and the working set in KiB (the extension host is a Utility process, a webview a Tab process)
  const all = await app().evaluate(({ app: a }) => a.getAppMetrics().map((m) => ({ type: m.type, ws: m.memory.workingSetSize })));
  // 2. Grouped by type and summed
  const mib = (kb) => Math.round(kb / 1024);
  const by = (type) => mib(all.filter((m) => m.type === type).reduce((sum, m) => sum + m.ws, 0));
  return { utility: by("Utility"), renderer: by("Tab"), gpu: by("GPU"), browser: by("Browser"), total: mib(all.reduce((sum, m) => sum + m.ws, 0)) };
}

/** Opens a fixture and returns the milliseconds until `testId` shows in its frame, with the frame. */
async function timeOpen(name, testId) {
  // The clock starts before the command that opens the editor and stops when the viewer has painted what the desktop probe waits for
  const started = Date.now();
  await openFile(name);
  // The webview is a new page with its own bundle for every tab: the time until the viewer's app is on screen is kept apart from the time until the page is
  const frame = await onlyFrame(180000);
  const webviewMs = Date.now() - started;
  await byId(frame, testId).first().waitFor({ timeout: 180000 });
  return { ms: Date.now() - started, webviewMs, frame };
}

/** Scrolls the pages viewport from the top in 40 animation-frame steps over `pagesToScroll` pages (all of them when undefined); returns frame statistics. */
function scrollPages(frame, pagesToScroll) {
  return frame.evaluate(async (pages) => {
    // 1. The scrolling viewport, and how far to go: the whole height, or the height of the first pages
    const v = document.querySelector('[data-testid="paged-viewport"]');
    const pageCount = Number(/of\s+([\d,]+)/.exec(document.querySelector('[data-testid="status-left"]')?.textContent ?? "")?.[1]?.replace(/,/g, "") ?? 1);
    const all = v.scrollHeight - v.clientHeight;
    const total = pages === undefined ? all : Math.min(all, (v.scrollHeight / Math.max(1, pageCount)) * pages);
    v.scrollTop = 0;
    // 2. One step per animation frame, so the frame times measure what scrolling costs; the slowest frame is the worst stall
    let slowest = 0, frames = 0, last = performance.now(), step = 0;
    await new Promise((resolve) => {
      // One step per animation frame, so the frame times measure what scrolling costs
      const tick = () => {
        // Time since the previous frame, keeping the slowest
        const now = performance.now();
        slowest = Math.max(slowest, now - last); last = now; frames++;
        v.scrollTop = (total * ++step) / 40;
        if (step < 40) requestAnimationFrame(tick); else resolve(undefined);
      };
      requestAnimationFrame(tick);
    });
    // 3. What the page shows at the end: the pages mounted (the viewer keeps only the ones near the view)
    return { frames, slowest: Math.round(slowest), mounted: document.querySelectorAll('[data-testid="page-frame"]').length, pageCount };
  }, pagesToScroll);
}

// 0. Measure what ships: the production bundles (minified webview, no source maps). The development bundles are put back when the script ends, so the
// other suites find `dist/` the way they expect it. `--no-build` measures whatever `dist/` holds.
if (!process.argv.includes("--no-build")) {
  execFileSync(process.execPath, [join(root, "scripts/build.mjs"), "--production"], { cwd: root, stdio: "ignore" });
  process.on("exit", () => { spawnSync(process.execPath, [join(root, "scripts/build.mjs")], { cwd: root, stdio: "ignore" }); });
}

// 1. A work folder with the committed fixtures, plus the two documents of the desktop probe (identical bytes, so the numbers compare)
const work = prepare();
// vite-node's own script run with this Node (spawning "npx" fails on Windows, where it is npx.cmd)
const viteNode = join(repo, "node_modules/vite-node/vite-node.mjs");
execFileSync(process.execPath, [viteNode, join(repo, "apps/desktop/e2e/make-perf-fixtures.mjs"), workspace()], { cwd: repo, stdio: "ignore" });

// 2. The real VS Code with the extension from source; launching runs "Doc View: About", which is the first activation of the window
await launch({ size: [WIDTH, HEIGHT] });
await wideLayout(WIDTH, HEIGHT);
const idle = await extensionState();
results.activationMs = Math.round(idle.activationMs);
const emptyFresh = await metrics();
console.log(`activation: ${results.activationMs} ms inside the extension (from the start of the bundle's own code to the end of activate; the whole-activation check, which includes reading and compiling the bundle, is the integration test [F-VSC-04]); engine ${idle.engine}, worker starts ${idle.starts}`);
console.log(`window with no document, just started: ${JSON.stringify(emptyFresh)} MiB`);
// VS Code's own processes are far larger in their first minute than later, so the baseline for "what the extension holds" is taken after the same idle
// time as the hide below: an empty window of the same age
await sleep(HIDE_SECONDS * 1000);
const empty = await metrics();
console.log(`window with no document, idle for ${HIDE_SECONDS} s: ${JSON.stringify(empty)} MiB`);

// 3. The long Word document, cold: the first document starts the worker, so this includes the worker boot
let opened = await timeOpen("long.docx", "page-canvas");
results.firstPageCold = opened.ms;
const booted = await extensionState();
results.workerBootMs = booted.bootMs;
results.webviewCold = opened.webviewMs;
console.log(`word 3000 paragraphs, first page, cold (worker starts): ${opened.ms} ms (viewer app on screen after ${opened.webviewMs} ms); worker boot ${booted.bootMs} ms`);
await dismissNotices(opened.frame);
console.log(`  ${await byId(opened.frame, "status-left").textContent()}`);

// 4. The same scrolling as the desktop probe: the whole document in 40 frames
const whole = await scrollPages(opened.frame, undefined);
results.scrollAll = whole;
console.log(`  scroll through all ${whole.pageCount} pages: ${whole.frames} frames, slowest ${whole.slowest} ms, ${whole.mounted} page frames mounted at the end`);

// 5. Warm: the worker is up and the document is closed and opened again, five times (one run is too noisy to judge a budget); then the plan's scroll through 50 pages
const reopens = [];
for (let i = 0; i < 5; i++) {
  await closeAllEditors();
  await sleep(1000);
  opened = await timeOpen("long.docx", "page-canvas");
  reopens.push({ ms: opened.ms, webviewMs: opened.webviewMs });
  await dismissNotices(opened.frame);
}
const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];
results.firstPageWarm = median(reopens.map((r) => r.ms));
results.webviewWarm = median(reopens.map((r) => r.webviewMs));
results.firstPageWarmAll = reopens.map((r) => r.ms);
console.log(`word 3000 paragraphs, first page, warm (worker running), median of 5: ${results.firstPageWarm} ms (viewer app on screen after ${results.webviewWarm} ms); all: ${results.firstPageWarmAll.join(", ")} ms`);
const fifty = await scrollPages(opened.frame, 50);
results.scroll50 = fifty;
console.log(`  scroll through 50 pages: ${fifty.frames} frames, slowest ${fifty.slowest} ms, ${fifty.mounted} page frames mounted at the end`);

// 6. The 200,000-row sheet: time to the grid, then the jump to row 199,990 (Ctrl/Cmd+G, the same steps as the desktop probe)
await closeAllEditors();
await sleep(1000);
const sheet = await timeOpen("tall.xlsx", "sheet-canvas");
results.sheetGrid = sheet.ms;
console.log(`sheet 200,000 rows: grid after ${sheet.ms} ms`);
await sheet.frame.waitForFunction(() => document.querySelector('[data-testid="status-left"]')?.textContent.includes("rows"), undefined, { timeout: 60000 });
console.log(`  ${await byId(sheet.frame, "status-left").textContent()}`);
// (a notice a document opens with is a modal that traps the keys, and opening through a command leaves the keyboard in the explorer:
// close the notice and give the keyboard to the editor, as a person opening a file has it)
await dismissNotices(sheet.frame);
await runCommandId("workbench.action.focusActiveEditorGroup");
await sleep(400);
const jumpStarted = Date.now();
await page().keyboard.press(`${MOD}+g`);
// The key should open Go to. If it does not, say what the window looked like (the finding matters more than the number), then use the command
// the key is bound to, so the rest of the run still completes
if (!(await byId(sheet.frame, "goto-input").waitFor({ timeout: 5000 }).then(() => true, () => false))) {
  const quick = await page().evaluate(() => { const w = document.querySelector(".quick-input-widget"); return w ? getComputedStyle(w).display : "none"; });
  const now = await extensionState();
  console.log(`  NOTE: ${MOD}+g did not open Go to in 5 s (quick input ${quick}, sessions ${JSON.stringify(now.sessions.map((x) => [x.name, x.kind, x.active, x.visible]))}, modals in the viewer ${await sheet.frame.locator('[role="dialog"]').count()}); using the command instead`);
  await page().screenshot({ path: join(root, "test/e2e/screenshots/perf-goto-missing.png") }).catch(() => undefined);
  await runCommandId("docViewer.goToPage");
}
await byId(sheet.frame, "goto-input").fill("A199990");
await byId(sheet.frame, "goto-input").press("Enter");
await sheet.frame.waitForFunction(() => document.querySelector('[data-testid="cell-formula"]')?.textContent === "Item 199990", undefined, { timeout: 60000 });
results.sheetJump = Date.now() - jumpStarted;
console.log(`  jump to row 199,990 and show its value: ${results.sheetJump} ms`);

// 7. Both documents open and used, then hidden: another editor takes the group, so every ViewDocs tab is hidden (not closed)
await openFile("long.docx");
const longFrame = await frameShowing("long.docx", 180000);
await byId(longFrame, "page-canvas").first().waitFor({ timeout: 180000 });
await dismissNotices(longFrame);
await scrollPages(longFrame, 50);
const before = { ...(await metrics()), stats: (await extensionState()).stats };
console.log(`two documents open: ${JSON.stringify({ ...before, stats: undefined })} MiB; worker rss ${Math.round(before.stats.rss / 1048576)} MiB, heap ${Math.round(before.stats.heapUsed / 1048576)} MiB, arrayBuffers ${Math.round(before.stats.arrayBuffers / 1048576)} MiB, render caches ${Math.round(before.stats.renderBytes / 1048576)} MiB, pictures ${Math.round(before.stats.pictureBytes / 1048576)} MiB`);
await openFile("memo.txt", "default");
await sleep(1000);
const hidden = await extensionState();
console.log(`  hidden: ${hidden.sessions.map((s) => `${s.name} visible=${s.visible}`).join(", ")}`);
await sleep(HIDE_SECONDS * 1000);
const after = { ...(await metrics()), stats: (await extensionState()).stats };
results.memoryHeld = after.total - empty.total;
console.log(`hidden for ${HIDE_SECONDS} s: ${JSON.stringify({ ...after, stats: undefined })} MiB; worker rss ${Math.round(after.stats.rss / 1048576)} MiB, heap ${Math.round(after.stats.heapUsed / 1048576)} MiB, arrayBuffers ${Math.round(after.stats.arrayBuffers / 1048576)} MiB, render caches ${Math.round(after.stats.renderBytes / 1048576)} MiB, pictures ${Math.round(after.stats.pictureBytes / 1048576)} MiB`);
console.log(`  held over an empty window of the same age: ${results.memoryHeld} MiB (before hiding: ${before.total - empty.total} MiB)`);
await quit();
rmSync(work, { recursive: true, force: true });

// 8. The budgets: activation needs no reference; the others compare with the desktop numbers given on the command line
const failures = [];
const judge = (name, value, limit, unit) => {
  // A budget without its reference is reported as not judged, so a missing flag never reads as a pass
  if (limit === undefined || Number.isNaN(limit)) { console.log(`budget ${name}: ${value} ${unit}, no desktop reference given`); return; }
  const ok = value <= limit;
  console.log(`budget ${name}: ${value} ${unit} against ${Math.round(limit)} ${unit}: ${ok ? "ok" : "MISSED"}`);
  if (!ok) failures.push(name);
};
judge("activation", results.activationMs, 100, "ms");
const desktopFirstPage = flag("desktop-first-page");
const desktopReopen = flag("desktop-reopen");
judge("first page, first open of the window, within 1.5 x desktop's first open", results.firstPageCold, desktopFirstPage === undefined ? undefined : desktopFirstPage * 1.5, "ms");
judge("first page, reopened with the worker running, within 1.5 x desktop's reopen", results.firstPageWarm, desktopReopen === undefined ? undefined : desktopReopen * 1.5, "ms");
judge("memory held after hiding at or below desktop", results.memoryHeld, flag("desktop-memory"), "MiB");
console.log(JSON.stringify(results));
process.exit(failures.length > 0 ? 1 : 0);
