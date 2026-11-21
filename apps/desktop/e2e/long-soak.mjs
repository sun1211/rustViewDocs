// Long-run resource soak of the built app (docs/issue/desktop-resource-use-long-run.md): CPU, memory (macOS footprint per process),
// threads, open files and disk over hours, in the situations a reader meets:
//   start    START_RUNS cold launches: spawn → home screen, CPU used and footprint 15 s after the spawn
//   idle     the home screen, nothing open, IDLE_MIN minutes
//   wake     simulated suspend → resume and lock → unlock; then the first document opened after the idle (cold) and again (warm)
//   running  RUN_MIN minutes, one round every ROUND_SEC: open the next fixture (Word with photos, scanned PDF, photo deck, PNG report,
//            177-page report, 200,000-row sheet), scroll it and its thumbnails; at most two stay open, the oldest is closed
//   load     LOAD_MIN minutes of the same, back to back, with every document's thumbnails scrolled through
//   recover  every document closed, RECOVER_MIN minutes idle on the home screen (the window visible); then one document opened
//            again, to price what a release costs the next open
// Every SAMPLE_SEC a sampler reads the process tree (ps: CPU, resident size), the process types (getAppMetrics: Browser, Tab,
// GPU, Utility = the engine) and the app's own cache statistics (the e2e stats hook); every HEAVY_EVERY-th sample the macOS
// footprint of each process, threads and open files. Lines go to <out>/samples.jsonl as they are taken; report.md at the end.
// Not part of the pass/fail suite:  pnpm bench:build && node apps/desktop/e2e/long-soak.mjs [--label=x] [--app=<dist folder>]
// (SMOKE=1: a ~6-minute run; phase lengths: IDLE_MIN, RUN_MIN, LOAD_MIN, RECOVER_MIN, ROUND_SEC, SAMPLE_SEC environment variables)
import { execFile, execFileSync } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { clearTimeout, setTimeout } from "node:timers";
import { setTimeout as sleep } from "node:timers/promises";
import { _electron as electron } from "playwright-core";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const flag = (name, fallback) => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? fallback;
const smoke = process.env.SMOKE === "1";
/** A phase length or cadence from the environment; a smoke run shrinks them all. */
const num = (name, full, small) => Number(process.env[name] ?? (smoke ? small : full));
const START_RUNS = num("START_RUNS", 5, 2);
const IDLE_MIN = num("IDLE_MIN", 30, 1);
const WAKE_CYCLES = num("WAKE_CYCLES", 3, 1);
const RUN_MIN = num("RUN_MIN", 30, 1.5);
const ROUND_SEC = num("ROUND_SEC", 20, 8);
const LOAD_MIN = num("LOAD_MIN", 10, 1);
const RECOVER_MIN = num("RECOVER_MIN", 20, 1.5);
const SAMPLE_SEC = num("SAMPLE_SEC", 15, 5);
const HEAVY_EVERY = num("HEAVY_EVERY", 4, 2);
// The build to run: this app's dist by default, a frozen copy for the "before" side of an A/B
const distDir = flag("app", join(root, "dist"));
const label = flag("label", "");
const runDir = join(root, "perf-results", "soak", `${new Date().toISOString().replace(/[:.]/g, "-")}${label === "" ? "" : `-${label}`}`);
mkdirSync(runDir, { recursive: true });
const samplesFile = join(runDir, "samples.jsonl");
const work = mkdtempSync(join(tmpdir(), "viewdocs-long-soak-"));
let phase = "start";

/** Appends one line (a crash loses nothing) and echoes it short. */
function write(line) {
  appendFileSync(samplesFile, `${JSON.stringify(line)}\n`);
  // Events in full, samples as one compact line
  if (line.kind === "event") console.log(`[soak] ${line.phase} ${line.metric} ${line.value.toFixed(1)} ${line.unit}${line.note ? ` (${line.note})` : ""}`);
  else console.log(`[soak] ${line.phase} cpu ${line.cpuAll.toFixed(1)}% rss ${line.rssAllMb.toFixed(0)}${line.footprintAllMb === undefined ? "" : ` fp ${line.footprintAllMb.toFixed(0)}`} MB`);
}
const event = (metric, value, unit, note) => write({ kind: "event", at: Date.now(), phase, metric, value, unit, ...(note ? { note } : {}) });

/** Runs `step` with a limit, so a hung window fails with a name instead of stalling a run of hours. */
function limited(name, step, ms = 120_000) {
  return new Promise((resolve, reject) => {
    // The limit fires first when the step never settles
    const timer = setTimeout(() => reject(new Error(`step "${name}" did not finish in ${ms} ms`)), ms);
    step().then((v) => { clearTimeout(timer); resolve(v); }, (e) => { clearTimeout(timer); reject(e); });
  });
}

/** Records a failed step and goes on: one flaky click must not end a run of hours. */
async function attempt(name, step) {
  try { await step(); } catch (error) {
    // Only the first line of the message: it names the step, never a document's content
    event("step-error", 1, "count", `${name}: ${String(error?.message ?? error).split("\n")[0]}`);
  }
}

/** Reads `ps` into rows: pid, parent, resident MB, CPU seconds, command. */
function parsePs(text) {
  const rows = [];
  // One process per line: `pid ppid rss time command`
  for (const line of text.split("\n")) {
    // Matches four columns and the rest of the line as the command
    const m = /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(\S+)\s+(.+?)\s*$/.exec(line);
    // Blank or malformed lines are skipped
    if (!m) continue;
    // Formula: [D-]H:MM:SS.ss read as seconds (Horner over base 60, plus days)
    const [, d, rest] = /^(?:(\d+)-)?(.*)$/.exec(m[4]);
    const seconds = rest.split(":").map(Number).reduce((a, f) => a * 60 + f, 0) + (d ? Number(d) * 86400 : 0);
    rows.push({ pid: Number(m[1]), ppid: Number(m[2]), rssMb: Number(m[3]) / 1024, cpu: seconds, command: m[5] });
  }
  return rows;
}
/** The process `rootPid` and everything below it. */
function treeOf(rows, rootPid) {
  const inTree = new Set([rootPid]);
  // Walk down until no new child joins
  for (let grew = true; grew;) {
    grew = false;
    // A child of a process in the tree joins it
    for (const r of rows) if (!inTree.has(r.pid) && inTree.has(r.ppid)) { inTree.add(r.pid); grew = true; }
  }
  return rows.filter((r) => inTree.has(r.pid));
}
/** macOS footprint of one process in MB (undefined elsewhere or when it is gone). */
function footprintMb(pid) {
  // Only macOS has the tool
  if (process.platform !== "darwin") return undefined;
  try {
    // Matches "Footprint: 163 MB" (KB, MB or GB)
    const m = /Footprint:\s+([\d.]+)\s+([KMG])B/.exec(execFileSync("footprint", [String(pid)], { encoding: "utf8", timeout: 10_000 }));
    // The unit scales the number to MB
    return m ? Number(m[1]) * (m[2] === "K" ? 1 / 1024 : m[2] === "G" ? 1024 : 1) : undefined;
  } catch { return undefined; } // the process ended in between
}
const psNow = async () => parsePs((await run("ps", ["-axo", "pid=,ppid=,rss=,time=,comm="], { maxBuffer: 1 << 24 })).stdout);

// ── The app ─────────────────────────────────────────────────────────────────────────────────────────────────────────────────

// 1. Fixtures through vite-node (the builders are TypeScript): the photo documents, the long report and the tall sheet
const made = execFileSync("npx", ["vite-node", join(here, "make-perf-fixtures.mjs"), work, "--photos"], { cwd: join(root, "..", ".."), encoding: "utf8", maxBuffer: 1 << 24 });
const files = JSON.parse(made.split("\n").filter((l) => l.startsWith("{")).pop());
const ORDER = ["photoReport", "scan", "photoDeck", "photoPng", "long", "tall"];

/** Launches the built app on its own data folder; resolves when the home screen is there. */
async function launch() {
  // A fresh data folder per launch, so no run inherits another's recents or settings; the clock runs from before the spawn
  const dataDir = mkdtempSync(join(work, "data-"));
  const t0 = performance.now();
  const app = await electron.launch({ args: [join(distDir, "main", "main.cjs"), "--e2e"], env: { ...process.env, VIEWDOCS_DATA_DIR: dataDir, VIEWDOCS_E2E_PICK: "" } });
  const page = await app.firstWindow();
  await page.waitForSelector('[data-testid="empty-state"]', { timeout: 60_000 });
  return { app, page, ms: performance.now() - t0 };
}

writeFileSync(join(runDir, "config.json"), JSON.stringify({ START_RUNS, IDLE_MIN, WAKE_CYCLES, RUN_MIN, ROUND_SEC, LOAD_MIN, RECOVER_MIN, SAMPLE_SEC, HEAVY_EVERY, distDir, smoke }, undefined, 2));

// ── start: cold launches, each measured alone ──
for (let i = 0; i < START_RUNS; i++) {
  const { app, ms } = await launch();
  event("spawn → home screen", ms, "ms");
  await sleep(Math.max(0, 15_000 - ms));
  const tree = treeOf(await psNow(), app.process().pid);
  event("CPU s used in the first 15 s (all processes)", tree.reduce((a, p) => a + p.cpu, 0), "s");
  event("footprint MB at +15 s (all processes)", tree.reduce((a, p) => a + (footprintMb(p.pid) ?? 0), 0), "MB");
  await app.close();
}

const { app, page } = await launch();
const byId = (id) => page.locator(`[data-testid="${id}"]`);
const rootPid = app.process().pid;

/** Closes the notices that open documents queue (fonts substituted). */
async function dismissNotices() {
  // At most a few notices are queued at once
  for (let i = 0; i < 6 && (await byId("warnings-modal").count()) > 0; i++) { await byId("warnings-ok").click(); await sleep(120); }
}
/** Opens a fixture through the scripted dialog; returns the time to its first page (or the sheet's grid). */
async function open(key) {
  await dismissNotices();
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, files[key]);
  const t0 = performance.now();
  await limited(`open ${key}`, async () => {
    // The home screen has its button; with a document open the shortcut does the same
    if ((await byId("open-file-button").count()) > 0) await byId("open-file-button").click(); else await page.keyboard.press("ControlOrMeta+o");
    // The new document is the one showing: the file chip names it (another document's canvas may still be on screen until then)
    await page.waitForFunction((name) => document.querySelector('[data-testid="file-chip"]')?.getAttribute("title") === name, basename(files[key]), { timeout: 90_000 });
    await page.locator(key === "tall" ? '[data-testid="sheet-canvas"]' : '[data-testid="page-canvas"]').first().waitFor({ timeout: 90_000 });
  });
  const ms = performance.now() - t0;
  await sleep(800);
  await dismissNotices();
  return ms;
}
/** Scrolls an element through in steps, waiting at each so the pages it reaches are drawn. */
async function scrollThrough(testId, steps, waitMs) {
  // A viewer without that element (a sheet has no thumbnail list) is skipped
  if ((await byId(testId).count()) === 0) return;
  // From top to bottom in `steps` stops
  for (let i = 1; i <= steps; i++) {
    await page.evaluate(([id, k, n]) => { const el = document.querySelector(`[data-testid="${id}"]`); if (el) el.scrollTop = ((el.scrollHeight - el.clientHeight) * k) / n; }, [testId, i, steps]);
    await sleep(waitMs);
  }
}
/** Closes the document that is showing (the close button of the active tab); resolves once its tab is gone. */
async function closeCurrent() {
  await dismissNotices();
  await limited("close", async () => {
    // The active tab's own close button (the file chip's panel may be covered by a late notice)
    const before = await byId("doc-tab").count();
    await page.locator('[data-testid="doc-tab"][data-active="true"] [data-testid="doc-tab-close"]').click();
    // One tab fewer (the last one leaves the home screen)
    await page.waitForFunction((n) => document.querySelectorAll('[data-testid="doc-tab"]').length < n, before, { timeout: 20_000 });
  }, 30_000);
  await sleep(400);
}
/** Closes every open document, until the home screen shows. */
async function closeAll() {
  // One at a time; the home screen means nothing is left
  for (let i = 0; i < 10 && (await byId("empty-state").count()) === 0; i++) await attempt("close all", closeCurrent);
}

/** The app's own cache statistics (engine through main, renderer bitmaps through the page). */
async function stats() {
  const engine = await app.evaluate(() => (globalThis.__viewdocsEngineStats ? globalThis.__viewdocsEngineStats() : undefined)).catch(() => undefined);
  const ui = await page.evaluate(() => (window.__viewdocsUiStats ? window.__viewdocsUiStats() : undefined)).catch(() => undefined);
  return { ...(engine ?? {}), ...(ui ? { uiBitmapBytes: ui.bitmapBytes } : {}) };
}

// ── Sampler ──
let stopped = false;
const sampler = (async () => {
  let previous;
  let tick = 0;
  // One reading every SAMPLE_SEC until stopped; a failed reading is recorded, not fatal
  while (!stopped) {
    const t0 = Date.now();
    try {
      const tree = treeOf(await psNow(), rootPid);
      // The app is gone: nothing to read
      if (tree.length <= 1) throw new Error("app process tree is empty");
      const list = await limited("metrics", () => app.evaluate(({ app: a }) => a.getAppMetrics().map((m) => ({ pid: m.pid, type: m.type }))), 10_000).catch(() => []);
      const byType = new Map(previous?.byType ?? []);
      // Electron's own processes carry their type (the engine is the Utility one)
      for (const m of list) byType.set(m.pid, m.type === "Utility" ? "Utility:engine" : m.type);
      const typeOf = (p) => byType.get(p.pid) ?? `child:${basename(p.command)}`;
      const wall = previous ? (t0 - previous.at) / 1000 : 0;
      const cpuByType = {};
      const rssByType = {};
      let cpuAll = 0;
      // Per process: its share of the interval's CPU (Δcpu / Δwall × 100) and its resident size, summed by type
      for (const p of tree) {
        const share = wall > 0 ? (Math.max(0, p.cpu - (previous.cpu.get(p.pid) ?? 0)) / wall) * 100 : 0;
        cpuByType[typeOf(p)] = (cpuByType[typeOf(p)] ?? 0) + share;
        rssByType[typeOf(p)] = (rssByType[typeOf(p)] ?? 0) + p.rssMb;
        cpuAll += share;
      }
      let heavy = {};
      // Every HEAVY_EVERY-th reading: footprints, threads, open files and the app's own statistics
      if (tick % HEAVY_EVERY === 0) {
        const footprintByType = {};
        let footprintAllMb = 0;
        // One `footprint` per process; a process gone in between is skipped
        for (const p of tree) {
          const mb = footprintMb(p.pid);
          // Not measurable
          if (mb === undefined) continue;
          footprintByType[typeOf(p)] = (footprintByType[typeOf(p)] ?? 0) + mb;
          footprintAllMb += mb;
        }
        const pids = tree.map((p) => p.pid).join(",");
        const threads = (await run("ps", ["-M", "-p", pids], { maxBuffer: 1 << 24 }).catch(() => ({ stdout: "" }))).stdout.split("\n").filter((l) => l.trim() !== "").length - 1;
        const openFiles = (await run("lsof", ["-n", "-P", "-p", pids], { maxBuffer: 1 << 26 }).catch(() => ({ stdout: "" }))).stdout.split("\n").filter((l) => l.trim() !== "").length - 1;
        heavy = { footprintAllMb, footprintByType, threads, openFiles, cache: await limited("stats", stats, 10_000).catch(() => ({})) };
      }
      write({ kind: "sample", at: t0, phase, wallSeconds: wall, cpuAll, cpuByType, rssAllMb: tree.reduce((a, p) => a + p.rssMb, 0), rssByType, processes: tree.length, ...heavy });
      previous = { at: t0, cpu: new Map(tree.map((p) => [p.pid, p.cpu])), byType };
      tick += 1;
    } catch (error) {
      event("sampler-error", 1, "count", String(error?.message ?? error).split("\n")[0]);
    }
    await sleep(Math.max(1000, SAMPLE_SEC * 1000 - (Date.now() - t0)));
  }
})();

/** Runs `body` until `minutes` have passed (at least once). */
async function forMinutes(minutes, body) {
  const end = Date.now() + minutes * 60_000;
  let i = 0;
  // Each round runs whole
  do { await body(i); i += 1; } while (Date.now() < end);
}

// ── idle ──
phase = "idle";
await sleep(IDLE_MIN * 60_000);

// ── wake ──
phase = "wake";
// Simulated power events: Electron's powerMonitor emits what macOS would (the app releases memory on suspend and lock)
for (let cycle = 0; cycle < WAKE_CYCLES; cycle++) {
  await app.evaluate(({ powerMonitor }) => { powerMonitor.emit("suspend"); powerMonitor.emit("lock-screen"); });
  await sleep(5000);
  const before = new Map(treeOf(await psNow(), rootPid).map((p) => [p.pid, p.cpu]));
  const t0 = Date.now();
  await app.evaluate(({ powerMonitor }) => { powerMonitor.emit("resume"); powerMonitor.emit("unlock-screen"); });
  await sleep(10_000);
  const after = treeOf(await psNow(), rootPid);
  event("CPU % in the 10 s after resume + unlock", (after.reduce((a, p) => a + Math.max(0, p.cpu - (before.get(p.pid) ?? 0)), 0) / ((Date.now() - t0) / 1000)) * 100, "%");
}
// The same document cold (after the idle) and warm (right after)
for (const kind of ["after idle", "warm"]) {
  await attempt(`${kind} open`, async () => { event(`${kind}: open Word with photos → first page`, await open("photoReport"), "ms"); await closeAll(); });
}

// ── running: at most two documents open, one round every ROUND_SEC ──
phase = "running";
let next = 0;
let openCount = 0;
await forMinutes(RUN_MIN, async () => {
  // The next fixture in turn; the round lasts ROUND_SEC whatever the open took
  const t0 = Date.now();
  const key = ORDER[next % ORDER.length];
  next += 1;
  await attempt(`open ${key}`, async () => {
    event(`open ${key} → first page`, await open(key), "ms");
    openCount += 1;
    // The reader goes through a third of the document and glances at the thumbnails
    await scrollThrough(key === "tall" ? "sheet-scroll" : "paged-viewport", 12, 120);
    await scrollThrough("thumbnail-list", 8, 100);
  });
  // A third document closes the one showing (the newest): two stay open
  if (openCount > 2) { await attempt("close", closeCurrent); openCount -= 1; }
  await sleep(Math.max(0, ROUND_SEC * 1000 - (Date.now() - t0)));
});

// ── load: back to back, every document scrolled through with its thumbnails ──
phase = "load";
await forMinutes(LOAD_MIN, async () => {
  // The next fixture in turn, no pause between rounds
  const key = ORDER[next % ORDER.length];
  next += 1;
  await attempt(`open ${key}`, async () => {
    event(`open ${key} → first page`, await open(key), "ms");
    openCount += 1;
    // The whole document, then every thumbnail, faster than a reader would
    await scrollThrough(key === "tall" ? "sheet-scroll" : "paged-viewport", 30, 60);
    await scrollThrough("thumbnail-list", 20, 60);
  });
  // Four open at most under load
  if (openCount > 4) { await attempt("close", closeCurrent); openCount -= 1; }
});

// ── recover: everything closed, idle on the home screen ──
phase = "recover";
await closeAll();
openCount = 0;
await sleep(RECOVER_MIN * 60_000);
// What the app still holds with nothing open, read just before the next open (the sampler's last reading may come after it)
await attempt("snapshot", async () => {
  const tree = treeOf(await psNow(), rootPid);
  const types = new Map((await app.evaluate(({ app: a }) => a.getAppMetrics().map((m) => [m.pid, m.type]))));
  // One event per process type: its footprint now
  for (const type of ["Browser", "Tab", "GPU", "Utility"]) event(`recovered footprint: ${type}`, tree.filter((p) => types.get(p.pid) === type).reduce((a, p) => a + (footprintMb(p.pid) ?? 0), 0), "MB");
  const cache = await stats();
  // The app's own counters, in MiB
  for (const [key, value] of Object.entries(cache)) event(`recovered cache: ${key}`, value / 1048576, "MiB");
});
await attempt("open after recovery", async () => { event("open Word with photos after recovery → first page", await open("photoReport"), "ms"); });
await sleep(SAMPLE_SEC * 2000);
stopped = true;
await sampler;
await app.close();
rmSync(work, { recursive: true, force: true });

// ── report.md ──
const lines = readFileSync(samplesFile, "utf8").trim().split("\n").map((l) => JSON.parse(l));
const samples = lines.filter((l) => l.kind === "sample" && l.wallSeconds > 0);
const events = lines.filter((l) => l.kind === "event");
const f = (v, d = 0) => (v === undefined || !Number.isFinite(v) ? "-" : v.toFixed(d));
const phases = [...new Set(samples.map((s) => s.phase))];
const types = [...new Set(samples.flatMap((s) => Object.keys(s.footprintByType ?? {})))].sort();
const out = [`# ViewDocs desktop long soak ${basename(runDir)}`, "", "| phase | min | CPU % mean | CPU % max | footprint MB first → last (max) | threads first → last | open files first → last |", "|---|---|---|---|---|---|---|"];
// One row per phase in the order they ran
for (const name of phases) {
  const own = samples.filter((s) => s.phase === name);
  const heavy = own.filter((s) => s.footprintAllMb !== undefined);
  const fp = heavy.map((s) => s.footprintAllMb);
  out.push(`| ${name} | ${f((own[own.length - 1].at - own[0].at) / 60_000)} | ${f(own.reduce((a, s) => a + s.cpuAll, 0) / own.length, 2)} | ${f(Math.max(...own.map((s) => s.cpuAll)), 1)} | ${f(fp[0])} → ${f(fp[fp.length - 1])} (${f(Math.max(...fp))}) | ${f(heavy[0]?.threads)} → ${f(heavy[heavy.length - 1]?.threads)} | ${f(heavy[0]?.openFiles)} → ${f(heavy[heavy.length - 1]?.openFiles)} |`);
}
out.push("", "## By process type (mean CPU % / last footprint MB)", "", `| phase | ${types.join(" | ")} |`, `|---|${types.map(() => "---").join("|")}|`);
// Each phase again, one cell per process type
for (const name of phases) {
  const own = samples.filter((s) => s.phase === name);
  const lastHeavy = own.filter((s) => s.footprintByType).pop();
  out.push(`| ${name} | ${types.map((t) => `${f(own.reduce((a, s) => a + (s.cpuByType[t] ?? 0), 0) / own.length, 2)} / ${f(lastHeavy?.footprintByType?.[t])}`).join(" | ")} |`);
}
const cacheKeys = [...new Set(samples.flatMap((s) => Object.keys(s.cache ?? {})))].sort();
// Only when the e2e stats hook answered
if (cacheKeys.length > 0) {
  out.push("", "## The app's own caches, last reading per phase (MiB)", "", `| phase | ${cacheKeys.join(" | ")} |`, `|---|${cacheKeys.map(() => "---").join("|")}|`);
  // Each phase's last reading
  for (const name of phases) {
    const last = samples.filter((s) => s.phase === name && s.cache).pop();
    out.push(`| ${name} | ${cacheKeys.map((k) => f((last?.cache?.[k] ?? NaN) / 1048576, 1)).join(" | ")} |`);
  }
}
out.push("", "## Measurements", "", "| phase | metric | unit | n | median | p95 | max |", "|---|---|---|---|---|---|---|");
// One row per (phase, metric)
for (const key of [...new Set(events.map((e) => `${e.phase}\u0000${e.metric}\u0000${e.unit}`))]) {
  const [name, metric, unit] = key.split("\u0000");
  const values = events.filter((e) => e.phase === name && e.metric === metric).map((e) => e.value).sort((a, b) => a - b);
  // Nearest-rank quantile
  const q = (p) => values[Math.min(values.length - 1, Math.ceil(p * values.length) - 1)];
  out.push(`| ${name} | ${metric} | ${unit} | ${values.length} | ${f(q(0.5), 1)} | ${f(q(0.95), 1)} | ${f(values[values.length - 1], 1)} |`);
}
const notes = events.filter((e) => e.note);
// Failures and one-off notes
if (notes.length > 0) out.push("", "## Notes", "", ...notes.map((e) => `- ${new Date(e.at).toISOString()} ${e.phase} ${e.metric}: ${e.note}`));
writeFileSync(join(runDir, "report.md"), `${out.join("\n")}\n`);
console.log(`report: ${join(runDir, "report.md")}`);
if (existsSync(work)) rmSync(work, { recursive: true, force: true });
