// Long-run resource soak of the extension in the real VS Code (docs/issue/vscode-resource-use-long-run.md): CPU and memory (macOS
// footprint) per process over hours. The engine worker is a thread of VS Code's extension host, which every extension shares, so what
// it keeps stays with the whole window: the soak watches the extension host above all.
//   idle     a window with the extension active and nothing open, IDLE_MIN minutes
//   wake     the window loses and regains focus (the memory policy's blur release); the first document after the idle (the worker
//            starts: cold) and again (warm)
//   running  RUN_MIN minutes, one round every ROUND_SEC: open the next fixture (Word with photos, scanned PDF, photo deck, PNG report,
//            177-page report, 200,000-row sheet), scroll it through, close it; every 6th round the document stays behind another tab
//            for 40 s first (the policy's hidden release)
//   load     LOAD_MIN minutes of the same, back to back
//   recover  every editor closed, RECOVER_MIN minutes (the worker's own idle stop, 5 minutes, happens in it); then one document again
// Every SAMPLE_SEC: the window's process tree (ps: CPU), the process kinds (getAppMetrics: the extension host, the renderers = the
// workbench and the webviews, GPU, the rest); every HEAVY_EVERY-th sample the footprint of each and the extension's own state
// (worker running or not, its starts, its cache statistics). Lines go to <out>/samples.jsonl; report.md at the end.
// Not part of the pass/fail suite:   node apps/vscode/scripts/long-soak.mjs [--label=x]   (needs the built dist: node apps/vscode/scripts/build.mjs)
// SMOKE=1: a ~8-minute run; phase lengths: IDLE_MIN, RUN_MIN, LOAD_MIN, RECOVER_MIN, ROUND_SEC, SAMPLE_SEC environment variables.
import { execFile, execFileSync } from "node:child_process";
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { promisify } from "node:util";
import { setTimeout as sleep } from "node:timers/promises";
import { app, byId, closeAllEditors, dismissNotices, extensionState, launch, onlyFrame, openFile, prepare, quit, root, runCommandId, wideLayout, workspace } from "../test/e2e/lib/harness.mjs";

const run = promisify(execFile);
const repo = join(root, "..", "..");
const smoke = process.env.SMOKE === "1";
/** A phase length or cadence from the environment; a smoke run shrinks them all. */
const num = (name, full, small) => Number(process.env[name] ?? (smoke ? small : full));
const IDLE_MIN = num("IDLE_MIN", 20, 1);
const RUN_MIN = num("RUN_MIN", 30, 2);
const ROUND_SEC = num("ROUND_SEC", 20, 10);
const LOAD_MIN = num("LOAD_MIN", 10, 1);
const RECOVER_MIN = num("RECOVER_MIN", 20, 2);
const SAMPLE_SEC = num("SAMPLE_SEC", 15, 5);
const HEAVY_EVERY = num("HEAVY_EVERY", 4, 2);
const label = process.argv.find((a) => a.startsWith("--label="))?.slice(8) ?? "";
const runDir = join(root, "perf-results", "soak", `${new Date().toISOString().replace(/[:.]/g, "-")}${label === "" ? "" : `-${label}`}`);
mkdirSync(runDir, { recursive: true });
const samplesFile = join(runDir, "samples.jsonl");
let phase = "start";

/** Appends one line (a crash loses nothing) and echoes it short. */
function write(line) {
  appendFileSync(samplesFile, `${JSON.stringify(line)}\n`);
  // Events in full, samples as one compact line
  if (line.kind === "event") console.log(`[vsoak] ${line.phase} ${line.metric} ${line.value.toFixed(1)} ${line.unit}${line.note ? ` (${line.note})` : ""}`);
  else console.log(`[vsoak] ${line.phase} cpu ${line.cpuAll.toFixed(1)}%${line.footprintByKind ? ` host ${line.footprintByKind.extensionHost} renderers ${line.footprintByKind.renderers} total ${line.footprintAllMb} MB` : ""}`);
}
const event = (metric, value, unit, note) => write({ kind: "event", at: Date.now(), phase, metric, value, unit, ...(note ? { note } : {}) });

/** Records a failed step and goes on: one flaky click must not end a run of hours. */
async function attempt(name, step) {
  try { await step(); } catch (error) {
    // Only the first line of the message: it names the step, never a document's content
    event("step-error", 1, "count", `${name}: ${String(error?.message ?? error).split("\n")[0]}`);
  }
}

/** `ps` rows: pid, parent, CPU seconds. */
async function psRows() {
  const { stdout } = await run("ps", ["-axo", "pid=,ppid=,time="], { maxBuffer: 1 << 24 });
  const rows = [];
  // One process per line: `pid ppid time`
  for (const line of stdout.split("\n")) {
    // Matches the three columns
    const m = /^\s*(\d+)\s+(\d+)\s+(\S+)\s*$/.exec(line);
    // Blank or malformed lines are skipped
    if (!m) continue;
    // Formula: [D-]H:MM:SS.ss read as seconds (Horner over base 60, plus days)
    const [, d, rest] = /^(?:(\d+)-)?(.*)$/.exec(m[3]);
    rows.push({ pid: Number(m[1]), ppid: Number(m[2]), cpu: rest.split(":").map(Number).reduce((a, f) => a * 60 + f, 0) + (d ? Number(d) * 86400 : 0) });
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
/** macOS footprint of one process in MB (0 elsewhere or when it is gone). */
function footprint(pid) {
  // Only macOS has the tool
  if (process.platform !== "darwin") return 0;
  try {
    // Matches "Footprint: 163 MB" (KB, MB or GB)
    const m = /Footprint:\s+([\d.]+)\s+([KMG])B/.exec(execFileSync("footprint", [String(pid)], { encoding: "utf8", timeout: 10_000 }));
    // The unit scales the number to MB
    return m ? Number(m[1]) * (m[2] === "K" ? 1 / 1024 : m[2] === "G" ? 1024 : 1) : 0;
  } catch { return 0; } // the process ended in between
}
/** The kind a process counts as: the extension host, a renderer (workbench or webview), GPU, VS Code's main, or other. */
const kindOf = (m) => (m.type === "Utility" && /extension ?host/i.test(m.name) ? "extensionHost" : m.type === "Tab" ? "renderers" : m.type === "GPU" ? "gpu" : m.type === "Browser" ? "main" : "other");

// 1. The work folder: committed fixtures plus the desktop probe's long report, tall sheet and photo documents (identical bytes)
prepare();
execFileSync(process.execPath, [join(repo, "node_modules/vite-node/vite-node.mjs"), join(repo, "apps/desktop/e2e/make-perf-fixtures.mjs"), workspace(), "--photos"], { cwd: repo, stdio: "ignore" });
const FIXTURES = [["photo-report.docx", "page-canvas"], ["scan.pdf", "page-canvas"], ["photo-deck.pptx", "page-canvas"], ["photo-png.docx", "page-canvas"], ["long.docx", "page-canvas"], ["tall.xlsx", "sheet-canvas"]];
writeFileSync(join(runDir, "config.json"), JSON.stringify({ IDLE_MIN, RUN_MIN, ROUND_SEC, LOAD_MIN, RECOVER_MIN, SAMPLE_SEC, HEAVY_EVERY, smoke }, undefined, 2));

// 2. The real VS Code with the extension from source, at its default settings (the worker stops 5 minutes after the last editor closes)
await launch({ size: [1700, 950] });
await wideLayout(1700, 950);
const rootPid = app().process().pid;

/** Opens a fixture, waits for its first page (or grid) and returns the time; scrolls it through in `steps`. */
async function openAndScroll(name, testId, steps) {
  // The clock runs from the command that opens the editor to the first page drawn
  const t0 = Date.now();
  await openFile(name);
  const frame = await onlyFrame(180_000);
  await byId(frame, testId).first().waitFor({ timeout: 180_000 });
  const ms = Date.now() - t0;
  await dismissNotices(frame);
  // Through the document, a little wait at each stop so the pages it reaches are drawn
  for (let i = 1; i <= steps; i++) {
    await frame.evaluate(([k, n]) => { const v = document.querySelector('[data-testid="paged-viewport"], [data-testid="sheet-scroll"]'); if (v) v.scrollTop = ((v.scrollHeight - v.clientHeight) * k) / n; }, [i, steps]);
    await sleep(80);
  }
  return ms;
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
      const tree = treeOf(await psRows(), rootPid);
      const metrics = await app().evaluate(({ app: a }) => a.getAppMetrics().map((m) => ({ pid: m.pid, type: m.type, name: m.name ?? m.serviceName ?? "" })));
      const kinds = new Map(metrics.map((m) => [m.pid, kindOf(m)]));
      const wall = previous ? (t0 - previous.at) / 1000 : 0;
      const cpuByKind = {};
      let cpuAll = 0;
      // Per process: its share of the interval's CPU (Δcpu / Δwall × 100), summed by kind (children of VS Code count as "other")
      for (const p of tree) {
        const share = wall > 0 ? (Math.max(0, p.cpu - (previous.cpu.get(p.pid) ?? 0)) / wall) * 100 : 0;
        const kind = kinds.get(p.pid) ?? "other";
        cpuByKind[kind] = (cpuByKind[kind] ?? 0) + share;
        cpuAll += share;
      }
      let heavy = {};
      // Every HEAVY_EVERY-th reading: the footprint of each process kind and the extension's own state
      if (tick % HEAVY_EVERY === 0) {
        const footprintByKind = {};
        const renderersEach = [];
        // Electron's own list (the processes `ps` sees under VS Code and the ones it starts elsewhere); each renderer is kept too, largest
        // first, so the workbench (the largest) is told apart from webview processes that should go when their editor closes
        for (const m of metrics) {
          const mb = footprint(m.pid);
          footprintByKind[kindOf(m)] = Math.round((footprintByKind[kindOf(m)] ?? 0) + mb);
          // Only renderers are listed one by one
          if (kindOf(m) === "renderers") renderersEach.push(Math.round(mb));
        }
        renderersEach.sort((a, b) => b - a);
        const state = await extensionState().catch(() => ({}));
        heavy = { footprintByKind, renderersEach, footprintAllMb: Object.values(footprintByKind).reduce((a, b) => a + b, 0), engine: state.engine, workerStarts: state.starts, stats: state.stats ?? undefined };
      }
      write({ kind: "sample", at: t0, phase, wallSeconds: wall, cpuAll, cpuByKind, ...heavy });
      previous = { at: t0, cpu: new Map(tree.map((p) => [p.pid, p.cpu])) };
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

// ── wake: focus lost for longer than the policy's minute, then back; the first document after the idle, then again ──
phase = "wake";
await app().evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0]?.blur(); });
await sleep(70_000);
await app().evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0]?.focus(); });
// The same document cold (the worker starts) and warm (it runs)
for (const kind of ["after idle", "warm"]) {
  await attempt(`${kind} open`, async () => { event(`${kind}: open Word with photos → first page`, await openAndScroll("photo-report.docx", "page-canvas", 4), "ms"); });
  await closeAllEditors();
  await sleep(1500);
}

// ── running: one document at a time (the harness reaches the first editor's frame only) ──
phase = "running";
let next = 0;
await forMinutes(RUN_MIN, async (i) => {
  // The next fixture in turn; the round lasts ROUND_SEC whatever the open took
  const t0 = Date.now();
  const [name, id] = FIXTURES[next % FIXTURES.length];
  next += 1;
  await attempt(`open ${name}`, async () => { event(`open ${basename(name)} → first page`, await openAndScroll(name, id, 12), "ms"); });
  // Every 6th round the document goes behind another tab for longer than the policy's 30 s, as when the reader turns to code
  if (i % 6 === 5) {
    await runCommandId("workbench.action.files.newUntitledFile");
    await sleep(40_000);
  }
  await closeAllEditors();
  await sleep(Math.max(1000, ROUND_SEC * 1000 - (Date.now() - t0)));
});

// ── load: back to back, every document scrolled through ──
phase = "load";
await forMinutes(LOAD_MIN, async () => {
  // The next fixture in turn, no pause between rounds
  const [name, id] = FIXTURES[next % FIXTURES.length];
  next += 1;
  await attempt(`open ${name}`, async () => { event(`open ${basename(name)} → first page`, await openAndScroll(name, id, 30), "ms"); });
  await closeAllEditors();
});

// ── recover: nothing open; the worker stops by itself after 5 minutes ──
phase = "recover";
await closeAllEditors();
await sleep(RECOVER_MIN * 60_000);
await attempt("open after recovery", async () => { event("open Word with photos after recovery → first page", await openAndScroll("photo-report.docx", "page-canvas", 4), "ms"); });
await sleep(SAMPLE_SEC * 2000);
stopped = true;
await sampler;
await quit();

// ── report.md ──
const lines = readFileSync(samplesFile, "utf8").trim().split("\n").map((l) => JSON.parse(l));
const samples = lines.filter((l) => l.kind === "sample" && l.wallSeconds > 0);
const events = lines.filter((l) => l.kind === "event");
const f = (v, d = 0) => (v === undefined || !Number.isFinite(v) ? "-" : v.toFixed(d));
const kinds = ["extensionHost", "renderers", "gpu", "main", "other"];
const out = [`# Doc View (VS Code) long soak ${basename(runDir)}`, "", "| phase | min | CPU % mean | CPU % max | footprint MB first → last (max) | extension host MB first → last (max) | renderers MB first → last | renderer processes last (largest MB) | worker last | worker starts |", "|---|---|---|---|---|---|---|---|---|---|"];
// One row per phase in the order they ran
for (const name of [...new Set(samples.map((s) => s.phase))]) {
  const own = samples.filter((s) => s.phase === name);
  const heavy = own.filter((s) => s.footprintByKind);
  const series = (read) => heavy.map(read);
  const total = series((s) => s.footprintAllMb);
  const host = series((s) => s.footprintByKind.extensionHost);
  const renderers = series((s) => s.footprintByKind.renderers);
  out.push(`| ${name} | ${f((own[own.length - 1].at - own[0].at) / 60_000)} | ${f(own.reduce((a, s) => a + s.cpuAll, 0) / own.length, 2)} | ${f(Math.max(...own.map((s) => s.cpuAll)), 1)} | ${f(total[0])} → ${f(total[total.length - 1])} (${f(Math.max(...total))}) | ${f(host[0])} → ${f(host[host.length - 1])} (${f(Math.max(...host))}) | ${f(renderers[0])} → ${f(renderers[renderers.length - 1])} | ${heavy[heavy.length - 1]?.renderersEach?.length ?? "-"} (${heavy[heavy.length - 1]?.renderersEach?.join(", ") ?? "-"}) | ${heavy[heavy.length - 1]?.engine ?? "-"} | ${heavy[heavy.length - 1]?.workerStarts ?? "-"} |`);
}
out.push("", "## Mean CPU % by process kind", "", `| phase | ${kinds.join(" | ")} |`, `|---|${kinds.map(() => "---").join("|")}|`);
// Each phase again, one cell per kind
for (const name of [...new Set(samples.map((s) => s.phase))]) {
  const own = samples.filter((s) => s.phase === name);
  out.push(`| ${name} | ${kinds.map((k) => f(own.reduce((a, s) => a + (s.cpuByKind[k] ?? 0), 0) / own.length, 2)).join(" | ")} |`);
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
