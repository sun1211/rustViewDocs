// The end-to-end harness: starts the built Electron app, runs named tests against it, collects console errors, and offers
// the helpers every spec uses (open a file through the scripted dialog, close documents, resize the window, visual checks).
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";
import { compareToBaseline } from "./visual.mjs";

const here = dirname(fileURLToPath(import.meta.url));
export const root = join(here, "..", "..");
const repo = join(root, "..", "..");
export const shotsDir = join(here, "..", "screenshots");

/** Command line: --grep=<text> runs only matching tests, --update-baselines rewrites visual baselines. */
export const flags = {
  grep: process.argv.find((a) => a.startsWith("--grep="))?.slice(7).toLowerCase(),
  updateBaselines: process.argv.includes("--update-baselines"),
};

/** Shared state of the run. */
const state = { app: undefined, page: undefined, work: undefined, fixtures: undefined, problems: [], results: [], dataDir: undefined, suite: "" };

/** The current window's page (changes when a suite relaunches the app). */
export const page = () => state.page;
/** The Electron application handle (main-process access). */
export const app = () => state.app;
/** The settings folder of the running app. */
export const dataDir = () => state.dataDir;
/** Fixture paths by name (see lib/fixtures.mjs). */
export const fixtures = () => state.fixtures;
/** Locator by `data-testid`. */
export const byId = (id) => state.page.locator(`[data-testid="${id}"]`);
/** Number of elements with a test id. */
export const count = (id) => byId(id).count();
/** Text of the first element with a test id. */
export const textOf = async (id) => (await byId(id).first().textContent()) ?? "";

/** Fails the test unless the condition holds. */
export function check(condition, message) {
  if (!condition) throw new Error(message);
}

/** Prepares the work folder and the fixtures once per run (through vite-node: the engine fixtures are TypeScript). */
export function prepare() {
  // 1. A clean folder for screenshots and a work folder for fixtures and settings
  rmSync(shotsDir, { recursive: true, force: true });
  mkdirSync(shotsDir, { recursive: true });
  state.work = mkdtempSync(join(tmpdir(), "viewdocs-e2e-"));
  // 2. The fixtures are TypeScript builders, so a vite-node child writes them and prints their paths as JSON
  const out = execFileSync("npx", ["vite-node", join(here, "..", "make-fixtures.mjs"), state.work], { cwd: repo, encoding: "utf8" });
  state.fixtures = JSON.parse(out.split("\n").filter((l) => l.startsWith("{")).pop());
  return state.work;
}

/**
 * Starts the app. `env` adds test hooks, `argv` are launch arguments (documents), `keepData` reuses the previous settings folder.
 * `scheme` is what the operating system says ("light" or "dark") from the first page load: a new install saves that theme once,
 * so a run must not depend on how the machine it runs on happens to be set.
 */
export async function launch({ env = {}, argv = [], keepData = false, scheme = "light" } = {}) {
  if (!keepData || !state.dataDir) state.dataDir = mkdtempSync(join(state.work, "data-"));
  state.app = await electron.launch({ colorScheme: scheme, args: [join(root, "dist/main/main.cjs"), "--e2e", ...argv], env: { ...process.env, VIEWDOCS_DATA_DIR: state.dataDir, VIEWDOCS_E2E_PICK: "", ...env } });
  state.page = await state.app.firstWindow();
  // Diagnostics: remember the requests the host answered with an error, so a page error can name the call behind it.
  // The script runs before the app's own code on the reload below (the window was already loaded when Playwright got it)
  await state.page.addInitScript(() => {
    // 1. Remember what each request was, by id, so a failed response can be named
    const sent = new Map();
    const post = MessagePort.prototype.postMessage;
    MessagePort.prototype.postMessage = function (message, ...rest) {
      if (message && message.t === "req") sent.set(message.id, `${message.method}(${JSON.stringify(message.args).slice(0, 70)})`);
      return post.call(this, message, ...rest);
    };
    // 2. Wrap the message handler of every port: errors that come back are collected in `__failedCalls`
    window.__failedCalls = [];
    const original = Object.getOwnPropertyDescriptor(MessagePort.prototype, "onmessage");
    Object.defineProperty(MessagePort.prototype, "onmessage", {
      configurable: true, get: original.get,
      set(handler) { original.set.call(this, (event) => { const d = event.data; if (d && d.t === "res" && !d.ok) window.__failedCalls.push(`${sent.get(d.id)} -> ${d.error.kind}`); return handler(event); }); },
    });
  });
  // Anything the page logs as an error (CSP violation, React error) is reported at the end of the suite
  state.page.on("console", (m) => { if (m.type() === "error") state.problems.push(`console: ${m.text()}${m.location().url ? ` (${m.location().url})` : ""}`); });
  state.page.on("pageerror", async (e) => {
    const calls = await state.page.evaluate(() => (window.__failedCalls ?? []).slice(-4)).catch(() => []);
    state.problems.push(`pageerror: ${e.message} (failed calls: ${calls.join("; ") || "none"})`);
  });
  // An engine that dies at boot makes the app reload its own window, which can abort this reload; that load is the one waited for next
  await state.page.reload().catch((error) => { if (!String(error.message).includes("ERR_ABORTED")) throw error; });
  await state.page.waitForSelector('[data-testid="app"]', { timeout: 20000 });
  // The default window is 1280 x 860, but a smaller display clamps it, and the layout under test changes with the width
  // (the sidebar is a drawer below 1200 px): pin the size so a run means the same on every screen
  // (a window frame is clamped to the screen, the content area is not; 828 is the content height of a 860 px window)
  await state.app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].setContentSize(1280, 828); });
  await state.page.waitForFunction(() => window.innerWidth === 1280, undefined, { timeout: 8000 });
}

/** Closes the app (if running). */
export async function quit() {
  await state.app?.close().catch(() => undefined);
  state.app = undefined;
  state.page = undefined;
}

/** Closes and starts again with the same settings folder: what a user does by quitting and reopening. */
export async function relaunch(options = {}) {
  await quit();
  await launch({ keepData: true, ...options });
}

/** A group of tests that share one app instance (fresh settings, optional hooks). */
export async function suite(name, options, body) {
  // 1. Announce the suite and start with a fresh problem list
  state.suite = name;
  console.log(`\n${name}`);
  state.problems.length = 0;
  await launch(options);
  // 2. Run the tests; whatever happens the app is closed afterwards
  try {
    await body();
  } finally {
    // A suite must end without page errors (CSP violations, React errors, failed requests)
    const issues = [...state.problems];
    await test(`${name}: no console errors or page errors`, async () => { check(issues.length === 0, issues.join("\n")); }, { quiet: issues.length === 0 });
    await quit();
  }
}

/** Runs one test: records pass or fail and keeps going. The name carries the plan id `[F-DESK-nn]`. */
export async function test(name, fn, { quiet = false, setup = false } = {}) {
  // --grep filters by name; a `setup` test (it opens the document the following tests use) always runs
  if (flags.grep && !setup && !name.toLowerCase().includes(flags.grep)) return;
  const started = Date.now();
  try {
    await fn();
    state.results.push({ name, ok: true });
    if (!quiet) console.log(`  ok   ${name} (${Date.now() - started} ms)`);
  } catch (err) {
    // Keep what the user would have seen at the point of failure
    await state.page?.screenshot({ path: join(shotsDir, `FAIL-${state.results.length}.png`) }).catch(() => undefined);
    state.results.push({ name, ok: false, error: String(err.message ?? err) });
    console.log(`  FAIL ${name}\n       ${String(err.message ?? err).split("\n").slice(0, 3).join("\n       ")}`);
  }
}

/** Prints the summary and returns the process exit code. */
export function report() {
  // 1. Count and list what failed
  const failed = state.results.filter((r) => !r.ok);
  console.log(`\n${state.results.length - failed.length}/${state.results.length} passed`);
  for (const f of failed) console.log(`  - ${f.name}`);
  // 2. The exit code tells CI whether anything failed
  return failed.length === 0 ? 0 : 1;
}

// ---- helpers used by the specs ---------------------------------------------------------------------------------

/** Saves a screenshot for a human to look at. */
export const shot = (name) => state.page.screenshot({ path: join(shotsDir, `${name}.png`) });

/** Compares the window (or one element) with its pixel baseline; the mouse and focus are parked so no hover or caret shows. */
export async function visual(name, target) {
  await state.page.mouse.move(1, 1);
  const shoot = () => (target ?? state.page).screenshot({ animations: "disabled", caret: "hide" });
  // 1. Wait until two shots in a row are identical: pages, thumbnails and fonts arrive in the background, and a baseline
  //    must never capture a half-drawn frame (the loop gives up after about five seconds and compares what it has)
  await state.page.waitForTimeout(250);
  let buffer = await shoot();
  for (let i = 0; i < 25; i++) {
    await state.page.waitForTimeout(200);
    const next = await shoot();
    const same = next.equals(buffer);
    buffer = next;
    if (same) break;
  }
  // 2. Compare with (or write) the baseline of this platform
  const result = compareToBaseline(name, buffer, flags.updateBaselines);
  check(result.ok, result.message);
}

/** Opens a file through the scripted dialog: the next dialog answer is this path (Ctrl/Cmd+O or the home button). */
export async function openFile(path) {
  await state.app.evaluate((_electron, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, path);
  if ((await count("open-file-button")) > 0) await byId("open-file-button").click();
  else await state.page.keyboard.press("ControlOrMeta+o");
}

/** Waits until the top bar names this document. */
export async function expectDocument(name) {
  await state.page.waitForFunction((n) => document.querySelector('[data-testid="file-chip"]')?.textContent?.includes(n), name, { timeout: 25000 });
}

/** Opens a file and waits until its first page, grid or slide has pixels. */
export async function openAndWait(path, name, selector = "page-canvas") {
  // 1. Start the open through the scripted dialog and wait until the top bar names the document
  await openFile(path);
  await expectDocument(name);
  await byId(selector).first().waitFor({ timeout: 25000 });
  // 2. The font notice would cover the page, so close it
  await dismissWarnings();
}

/** Closes the font/repair notice if the reader reported something. */
export async function dismissWarnings() {
  // 1. The notice appears shortly after the document; wait for it briefly, and carry on when there is none
  const ok = byId("warnings-ok");
  await ok.waitFor({ state: "visible", timeout: 2500 }).then(() => ok.click(), () => undefined);
  await state.page.waitForTimeout(100);
  // 2. Close any further notices that queued behind it
  await dismissIfOpen();
}

/** Closes the font/repair notice only if it is showing right now (no waiting). */
export async function dismissIfOpen() {
  // The notice sits on a scrim and blocks every click, so helpers that click must clear it first; each open document
  // queues its own notice, so several may follow one another
  for (let i = 0; i < 8 && (await count("warnings-modal")) > 0; i++) {
    await byId("warnings-ok").click();
    await state.page.waitForTimeout(120);
  }
}

/** Closes every open document so the home screen shows. */
export async function goHome() {
  // 1. Close documents one by one until none is left
  while ((await count("file-chip")) > 0) {
    // A pending notice (font substitution) would cover the file chip
    await dismissIfOpen();
    await byId("file-chip").click();
    await byId("info-close-file").click();
    await state.page.waitForTimeout(120);
  }
  // 2. The home screen shows once the last document closed
  await byId("empty-state").waitFor({ timeout: 8000 }).catch(() => undefined);
}

/** Types a query into the search bar and waits for the count of THIS query. */
export async function search(text, expected = "^\\d+ of \\d+") {
  await state.page.keyboard.press("ControlOrMeta+f");
  await byId("search-input").fill(text);
  await state.page.waitForFunction((re) => new RegExp(re).test(document.querySelector('[data-testid="search-count"]')?.textContent ?? ""), expected, { timeout: 12000 });
}

/** Waits until the search count text matches (the host answers steps asynchronously). */
export async function expectCount(pattern) {
  await state.page.waitForFunction((re) => new RegExp(re).test(document.querySelector('[data-testid="search-count"]')?.textContent ?? ""), pattern, { timeout: 8000 });
}

/** Chooses a More menu item and waits until the reopened menu shows its new value (so the next click sees fresh state). */
export async function cycleMore(item, label) {
  // 1. Choose the item, which cycles its value
  await byId("more-button").click();
  await byId(`more-${item}`).click();
  await byId("more-button").click();
  // 2. Reopen the menu and wait for the new value, so the next click sees fresh state
  await state.page.waitForFunction(([i, l]) => document.querySelector(`[data-testid="more-${i}"]`)?.textContent.includes(l), [item, label], { timeout: 6000 });
  await state.page.keyboard.press("Escape");
}

/** Resizes the window's content area through Electron (what dragging the edge does) and waits until the page has that width. */
export async function resize(width, height) {
  await state.app.evaluate(({ BrowserWindow }, [w, h]) => { BrowserWindow.getAllWindows()[0].setContentSize(w, h); }, [width, height]);
  await state.page.waitForFunction((w) => window.innerWidth === w, width, { timeout: 8000 });
  await state.page.waitForTimeout(350);
}

/**
 * Replaces the window's full-screen switch with a recorder (requests are kept in `window.__requests`, the flag in `isFullScreen`).
 * Real full screen on a test machine injects Escape key presses while the window animates, which would end a slide show by
 * itself; the app's own logic (what it asks for, and when) is what the tests check.
 */
export async function stubFullscreen() {
  // 1. In the main process, replace the window's full-screen methods with a recorder
  await state.app.evaluate(({ BrowserWindow }) => {
    // 1. The window under test
    const w = BrowserWindow.getAllWindows()[0];
    let on = false;
    w.__requests = [];
    w.isFullScreen = () => on;
    // 2. The flag follows what the app asks for, and every request is kept
    w.setFullScreen = (value) => { on = value; w.__requests.push(value); };
  });
}

/** The full-screen requests the app made since `stubFullscreen`. */
export const fullscreenRequests = () => state.app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].__requests ?? []);

/** The page box value of the top bar. */
export const pagerValue = () => byId("pager-input").inputValue();

/** Waits for the pager to show a page number. */
export async function expectPage(n) {
  await state.page.waitForFunction((v) => document.querySelector('[data-testid="pager-input"]')?.value === String(v), n, { timeout: 8000 });
}

/** Text currently on the system clipboard (read in the main process). */
export const clipboardText = () => state.app.evaluate(({ clipboard }) => clipboard.readText());
/** Empties the clipboard. */
export const clearClipboard = () => state.app.evaluate(({ clipboard }) => clipboard.clear());

/** Presses a key on the page. */
export const press = (key) => state.page.keyboard.press(key);

/** Reads the theme attribute set on the root element. */
export const theme = () => state.page.evaluate(() => document.documentElement.dataset.theme);

/** Saves the app theme (as choosing it in the More menu does, without a menu over the screen) and waits until the document wears it. */
export async function setTheme(mode) {
  // The renderer hook exists only in --e2e runs; it resolves when the engine has saved the choice
  await state.page.evaluate((m) => window.__viewdocsSetTheme(m), mode);
  await state.page.waitForFunction((m) => document.documentElement.dataset.theme === m, mode, { timeout: 5000 });
}

/** Computed CSS custom property of the root element. */
export const cssVar = (name) => state.page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name);

/** The colour of one pixel of a canvas, given in CSS pixels from its top-left corner (the device pixel ratio is applied). */
export function pixelAt(testId, x, y) {
  // 1. Read the pixel inside the page, where the canvas lives
  return state.page.evaluate(([id, px, py]) => {
    // 1. Find the canvas and the ratio between its pixels and CSS pixels
    const canvas = document.querySelector(`[data-testid="${id}"]`);
    const ratio = canvas.width / canvas.getBoundingClientRect().width;
    const d = canvas.getContext("2d").getImageData(Math.round(px * ratio), Math.round(py * ratio), 1, 1).data;
    return [d[0], d[1], d[2]];
  }, [testId, x, y]);
}

/** True when two rgb triples are within `tolerance` on every channel. */
export const near = (a, b, tolerance = 12) => a.every((v, i) => Math.abs(v - b[i]) <= tolerance);

/** Mean colour of a canvas (rgb), to tell white, dark and sepia paper apart. */
export async function canvasColour(testId) {
  // 1. Average a block of pixels inside the page
  return state.page.evaluate((id) => {
    // 1. Find the canvas and its 2D context
    const canvas = document.querySelector(`[data-testid="${id}"]`);
    const ctx = canvas.getContext("2d");
    // Sample a 20 x 20 block in the page margin (top-left, away from any text)
    const data = ctx.getImageData(4, 4, 20, 20).data;
    let r = 0, g = 0, b = 0;
    for (let i = 0; i < data.length; i += 4) { r += data[i]; g += data[i + 1]; b += data[i + 2]; }
    // 2. The mean of each channel
    const n = data.length / 4;
    return [Math.round(r / n), Math.round(g / n), Math.round(b / n)];
  }, testId);
}
