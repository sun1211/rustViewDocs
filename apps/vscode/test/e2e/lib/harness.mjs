// The end-to-end harness (plan VS0-07, VS5-01): starts the real VS Code with the extension under development, drives it with Playwright
// (`_electron`), reaches the ViewDocs webview frames, and offers the helpers every spec uses. The extension exposes a file-based control
// channel in this mode (src/host/e2e-control.ts) for what Playwright cannot do from outside: state probes, breaking the worker on purpose.
import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _electron as electron } from "playwright-core";
import { resolveCliArgsFromVSCodeExecutablePath } from "@vscode/test-electron";
import { findVsCode } from "../../support/vscode-binary.mjs";
import { compareToBaseline } from "./visual.mjs";

const here = dirname(fileURLToPath(import.meta.url));
export const root = join(here, "..", "..", "..");
const repo = join(root, "..", "..");
export const shotsDir = join(here, "..", "screenshots");
/** The platform's modifier for "the command key" (VS Code binds Cmd on macOS, Ctrl elsewhere). */
export const MOD = process.platform === "darwin" ? "Meta" : "Control";

/** Command line: --grep=<text> runs only matching tests, --update-baselines rewrites visual baselines. */
export const flags = {
  grep: process.argv.find((a) => a.startsWith("--grep="))?.slice(7).toLowerCase(),
  updateBaselines: process.argv.includes("--update-baselines"),
};

/** Shared state of the run. */
const state = { app: undefined, page: undefined, work: undefined, workspace: undefined, ctrl: undefined, profile: undefined, results: [], problems: [], requestId: 0, suite: "" };

/** The workbench window's page. */
export const page = () => state.page;
/** The Electron application handle (main-process access). */
export const app = () => state.app;
/** The folder the VS Code window opened (a copy of the fixture workspace). */
export const workspace = () => state.workspace;
/** The path of a fixture in the workspace copy. */
export const fixturePath = (name) => join(state.workspace, name);

/** Fails the test unless the condition holds. */
export function check(condition, message) {
  if (!condition) throw new Error(message);
}

/** Waits for a condition (polled), failing with `what` after `timeout` ms. */
export async function until(condition, what, timeout = 25000) {
  // Short polls: the extension answers through promises, webview messages and animation frames
  const started = Date.now();
  for (;;) {
    const value = await condition();
    if (value) return value;
    // 2. Give up with a message that names what was awaited; otherwise look again shortly
    check(Date.now() - started < timeout, `timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

/** Prepares the work folder: a copy of the committed fixtures, and (on demand) the large ones. */
export function prepare() {
  // 1. A clean folder for screenshots and a work folder with its own copy of the workspace (tests change files)
  rmSync(shotsDir, { recursive: true, force: true });
  mkdirSync(shotsDir, { recursive: true });
  // (short names: VS Code puts a socket in the user data folder, and a socket path may not be longer than about 100 characters on macOS)
  state.work = mkdtempSync(join(tmpdir(), "dve-"));
  state.workspace = join(state.work, "workspace");
  cpSync(join(root, "test/fixtures/workspace"), state.workspace, { recursive: true });
  return state.work;
}

/** Writes the large fixtures (a long Word file and a 200,000-row sheet) into the workspace; the engine fixtures are TypeScript, so vite-node writes them. */
export function ensureBigFixtures() {
  if (existsSync(join(state.workspace, "tall.xlsx"))) return;
  execFileSync("npx", ["vite-node", join(root, "test/support/make-fixtures.mjs"), state.workspace, "--big"], { cwd: repo, stdio: "ignore" });
}

/** Writes the hostile documents into `<workspace>/hostile` (crafted files that probe the limits; vite-node writes them because the engine fixtures are TypeScript). */
export function ensureHostileFixtures() {
  if (existsSync(join(state.workspace, "hostile"))) return;
  execFileSync("npx", ["vite-node", join(root, "test/support/make-fixtures.mjs"), join(state.workspace, "hostile"), "--hostile"], { cwd: repo, stdio: "ignore" });
}

/** Writes the profile's settings.json (merged over the defaults that keep a test window quiet). */
function writeSettings(profile, extra) {
  // VS Code reads `<user-data-dir>/User/settings.json`, and the user data dir is `<profile>/data`
  const dir = join(profile, "data", "User");
  mkdirSync(dir, { recursive: true });
  // The defaults keep a test window quiet: no welcome page, tips, update checks, telemetry, chat or trust prompt
  const settings = {
    "workbench.startupEditor": "none", "workbench.tips.enabled": false, "workbench.welcomePage.walkthroughs.openOnInstall": false,
    "security.workspace.trust.enabled": false, "update.mode": "none", "telemetry.telemetryLevel": "off", "extensions.autoUpdate": false,
    "chat.disableAIFeatures": true, "window.commandCenter": false, "editor.minimap.enabled": false, "workbench.editor.enablePreview": false,
    "files.simpleDialog.enable": true, "workbench.secondarySideBar.defaultVisibility": "hidden", "workbench.auxiliaryBar.visible": false, "chat.commandCenter.enabled": false, ...extra,
  };
  writeFileSync(join(dir, "settings.json"), JSON.stringify(settings, undefined, 2));
}

/** Starts VS Code. `env` adds test hooks, `folder` is what opens (default: the workspace copy), `keepProfile` reuses the previous profile. */
export async function launch({ env = {}, folder = state.workspace, args = [], settings = {}, keepProfile = false, size = [1280, 800], trust = true, extraExtensions = [], vsix } = {}) {
  // 1. A profile (user data and extensions folders) per suite unless the suite continues the previous one
  if (!keepProfile || !state.profile) state.profile = mkdtempSync(join(state.work, "p-"));
  // Without `trust` the window starts with Workspace Trust switched on (no --disable-workspace-trust). VS Code still trusts a folder opened from the command
  // line in a fresh profile, so a genuinely untrusted window needs a person (see docs/review/vscode-checklist.md); this run proves the extension loads and works with trust on
  writeSettings(state.profile, trust ? settings : { "security.workspace.trust.enabled": true, "security.workspace.trust.banner": "never", ...settings });
  state.ctrl = mkdtempSync(join(state.work, "c-"));
  const executablePath = findVsCode();
  check(executablePath, "no VS Code found: set DOCVIEWER_VSCODE_PATH to its executable");
  // 2. The real VS Code: with this extension loaded from source (and every other extension off), or, for `vsix`, the packaged extension installed into the
  // profile and loaded the way a user's VS Code loads it (which is also the only way to get Restricted Mode: a development host is trusted)
  if (vsix) installVsix(executablePath, vsix);
  state.app = await electron.launch({
    executablePath,
    args: [...(folder ? [folder] : []), ...(vsix ? [] : [`--extensionDevelopmentPath=${root}`]), ...extraExtensions.map((e) => `--extensionDevelopmentPath=${e}`), `--user-data-dir=${join(state.profile, "data")}`, `--extensions-dir=${join(state.profile, "ext")}`,
      ...(vsix ? [] : ["--disable-extensions"]), "--skip-welcome", "--skip-release-notes", "--disable-telemetry", ...(trust ? ["--disable-workspace-trust"] : []), "--disable-gpu", "--no-sandbox", "--new-window", ...args],
    env: { ...process.env, DOCVIEWER_E2E: "1", DOCVIEWER_E2E_CONTROL: state.ctrl, ...env },
  });
  state.page = await state.app.firstWindow();
  // 3. Webview errors are collected and reported at the end of the suite (VS Code's own console noise is not ours to judge)
  state.page.on("console", (m) => {
    const url = m.location().url ?? "";
    if (m.type() === "error" && /vscode-webview|fake\.html/.test(url)) state.problems.push(`webview console: ${m.text()}`);
  });
  await state.page.waitForSelector(".monaco-workbench", { timeout: 60000 });
  // In Restricted Mode runs VS Code asks whether to trust the folder; Escape answers "no" and the window stays restricted
  if (!trust) { await state.page.waitForTimeout(2500); if (process.env.DOCVIEWER_E2E_SHOT_TRUST) await state.page.screenshot({ path: join(shotsDir, "trust-startup.png") }); await state.page.keyboard.press("Escape"); await state.page.waitForTimeout(500); }
  // 4. A fixed window size, so layouts mean the same on every screen
  await state.app.evaluate(({ BrowserWindow }, [w, h]) => { BrowserWindow.getAllWindows()[0].setContentSize(w, h); }, size).catch(() => undefined);
  await state.page.waitForTimeout(500);
  // 5. The extension activates when a command or an editor of its own is used; "About" does that, and the control channel starts with it
  await paletteCommand("Doc Viewer: About");
  await extensionState();
  await state.page.keyboard.press("Escape");
  // 6. A quiet window: no chat side bar, no notification toasts over the editor
  await runCommandId("workbench.action.closeAuxiliaryBar");
  await runCommandId("notifications.clearAll");
}

/** Installs a VSIX into the current profile with VS Code's own command line (once per profile). */
function installVsix(executablePath, vsix) {
  // 1. Install once per profile; the marker file says it was done
  const marker = join(state.profile, "vsix-installed");
  if (existsSync(marker)) return;
  // 2. VS Code's own command line installs it, the way `code --install-extension` does
  const [cli, ...cliArgs] = resolveCliArgsFromVSCodeExecutablePath(executablePath);
  const result = spawnSync(cli, [...cliArgs, "--install-extension", vsix, "--force", `--extensions-dir=${join(state.profile, "ext")}`, `--user-data-dir=${join(state.profile, "data")}`], { encoding: "utf8", env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" } });
  check(result.status === 0, `installing the VSIX failed: ${result.stdout}${result.stderr}`.slice(0, 600));
  writeFileSync(marker, "ok");
}

/** Packages the extension (a production build) into a VSIX once per run, then rebuilds the development bundles the other suites use. Returns the VSIX path. */
export function ensureVsix() {
  // 1. Package once per run: a production build, then the VSIX file
  if (state.vsix) return state.vsix;
  const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  execFileSync(process.execPath, [join(root, "scripts/package.mjs")], { cwd: root, stdio: "ignore" });
  // 2. Keep a copy in the work folder and remove the one `package.mjs` wrote into the app folder
  state.vsix = join(state.work, `${pkg.name}.vsix`);
  cpSync(join(root, `${pkg.name}-${pkg.version}.vsix`), state.vsix);
  rmSync(join(root, `${pkg.name}-${pkg.version}.vsix`), { force: true });
  // 3. The development bundles come back, because the other suites run them
  execFileSync(process.execPath, [join(root, "scripts/build.mjs")], { cwd: root, stdio: "ignore" });
  return state.vsix;
}

/** Closes VS Code (if running). */
export async function quit() {
  await state.app?.close().catch(() => undefined);
  state.app = undefined;
  state.page = undefined;
}

/** Closes and starts again with the same profile: what a user does by quitting and reopening VS Code. */
export async function relaunch(options = {}) {
  await quit();
  await launch({ keepProfile: true, ...options });
}

/** A group of tests that share one VS Code window (fresh profile, optional hooks). */
export async function suite(name, options, body) {
  // 1. Announce the suite and start with a fresh problem list
  state.suite = name;
  console.log(`\n${name}`);
  state.problems.length = 0;
  await launch(options);
  // 2. Run the tests; whatever happens VS Code is closed afterwards
  try {
    await body();
  } finally {
    // A suite must end without errors in its webviews (CSP violations, React errors)
    const issues = [...state.problems];
    await test(`${name}: no console errors in the webviews`, async () => { check(issues.length === 0, issues.slice(0, 5).join("\n")); }, { quiet: issues.length === 0 });
    await quit();
  }
}

/** Runs one test: records pass or fail and keeps going. The name carries the plan id `[F-VSC-nn]`. */
export async function test(name, fn, { quiet = false, setup = false } = {}) {
  // --grep filters by name; a `setup` test (it opens what the following tests use) always runs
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
    console.log(`  FAIL ${name}\n       ${String(err.message ?? err).split("\n").slice(0, 4).join("\n       ")}`);
  }
}

/** Prints the summary and returns the process exit code. */
export function report() {
  // 1. Count and list what failed
  const failed = state.results.filter((r) => !r.ok);
  console.log(`\n${state.results.length - failed.length}/${state.results.length} passed`);
  for (const f of failed) console.log(`  - ${f.name}`);
  // 2. A passing run leaves nothing behind (the work folder holds the fixture copy, the profiles and the logs, about 25 MB per run);
  // a failing run keeps it, because the profile's logs are what explains the failure
  if (failed.length === 0 && state.work) rmSync(state.work, { recursive: true, force: true });
  else if (state.work) console.log(`work folder kept for inspection: ${state.work}`);
  // 3. The exit code tells CI whether anything failed
  return failed.length === 0 ? 0 : 1;
}

// ---- the control channel ---------------------------------------------------------------------------------------

/** Sends a request to the extension through the control folder and waits for its answer. */
export async function control(action, args = {}) {
  // 1. Write the request atomically (a half-written file is never read), with an id that the answer must carry
  const id = ++state.requestId;
  const inFile = join(state.ctrl, "in.json");
  writeFileSync(`${inFile}.tmp`, JSON.stringify({ id, action, args }));
  renameSync(`${inFile}.tmp`, inFile);
  // 2. Wait for the answer with the same id
  const outFile = join(state.ctrl, "out.json");
  const answer = await until(() => { try { const a = JSON.parse(readFileSync(outFile, "utf8")); return a.id === id ? a : undefined; } catch { return undefined; } }, `the extension's answer to ${action}`, 30000);
  try { unlinkSync(outFile); } catch { /* the answer was already collected */ }
  check(!answer.error, `${action} failed: ${answer.error}`);
  return answer.result;
}

/** Sends a request and does not wait for the answer (for commands that end the extension host, such as reloading the window). */
export function fireControl(action, args = {}) {
  // The request is written the way `control` writes it (atomically), but nothing waits for the answer
  const id = ++state.requestId;
  const inFile = join(state.ctrl, "in.json");
  writeFileSync(`${inFile}.tmp`, JSON.stringify({ id, action, args }));
  renameSync(`${inFile}.tmp`, inFile);
}

/** The extension's state: engine, sessions, worker statistics, recent log lines. */
export const extensionState = () => control("state");

/** Runs a VS Code command by id. */
export const runCommandId = (id, ...args) => control("command", { id, args });

// ---- the workbench ---------------------------------------------------------------------------------------------

/** Opens a workspace file in the ViewDocs editor (or another editor type), as "Open With…" does. */
export const openFile = (name, viewType = "docViewer.document") => control("openWith", { path: fixturePath(name), viewType });
/** Opens a file by URI (a file of the test's virtual file system). */
export const openUri = (uri, viewType = "docViewer.document") => control("openWith", { uri, viewType });
/** The memfs test extension (a read-only virtual file system), for `launch({ extraExtensions })`. */
export const MEMFS_EXTENSION = join(root, "test/support/memfs-extension");

/** Quick Open: types the name of a file and opens it the way a user does (the default editor of its type decides). */
export async function quickOpen(name) {
  // Quick Open, the name, then Enter on the first match; the pause lets the list filter first
  await state.page.keyboard.press(`${MOD}+p`);
  await state.page.keyboard.type(name);
  await state.page.waitForTimeout(400);
  await state.page.keyboard.press("Enter");
}

/** The command palette: runs the command whose title contains `title` (looked for again a few times: a context key set a moment ago may not have reached the palette yet). */
export async function paletteCommand(title) {
  // The palette can lose the first keystrokes while VS Code is busy: type, check what it lists, and try again if the command is not there
  for (let attempt = 0; attempt < 6; attempt++) {
    await state.page.keyboard.press("F1");
    await state.page.keyboard.type(title);
    await state.page.waitForTimeout(500);
    const rows = await quickInputRows();
    if (rows.some((r) => r.toLowerCase().includes(title.toLowerCase()))) { await state.page.keyboard.press("Enter"); return; }
    // Not listed (yet): close the palette and start over
    await state.page.keyboard.press("Escape");
    await state.page.waitForTimeout(600);
  }
  throw new Error(`the command palette never listed "${title}"`);
}

/** True when the command palette lists a command whose title contains `title` (the palette is closed again afterwards). */
export async function paletteHas(title) {
  // Open the palette, filter it, read what it lists and close it: the question is only whether the title is offered in this state
  await state.page.keyboard.press("F1");
  await state.page.keyboard.type(title);
  await state.page.waitForTimeout(600);
  // Read the rows the palette lists for that filter
  const rows = await quickInputRows();
  await state.page.keyboard.press("Escape");
  await state.page.waitForTimeout(150);
  return rows.some((r) => r.toLowerCase().includes(title.toLowerCase()));
}

/** Every frame of the page that holds a ViewDocs app. */
async function appFrames() {
  // The ViewDocs frames are the webview frames that hold the app root
  const found = [];
  for (const frame of state.page.frames()) {
    if (await frame.$('[data-testid="app"]').catch(() => undefined)) found.push(frame);
  }
  return found;
}

/** The ViewDocs frame that shows `text` (a document's name in its top bar, or text of its error state); waits for it. */
export async function frameShowing(text, timeout = 30000) {
  // Poll until some ViewDocs frame has the text (a document name, or the text of an error state)
  return until(async () => {
    // Each webview is its own frame: read the app text of each
    for (const frame of await appFrames()) {
      const content = await frame.evaluate(() => document.querySelector('[data-testid="app"]')?.textContent ?? "").catch(() => "");
      if (content.includes(text)) return frame;
    }
    return undefined;
  }, `a ViewDocs editor showing "${text}"`, timeout);
}

/** Opens a fixture in ViewDocs and returns its frame once the document is on screen (its name is in the top bar). */
export async function openDocument(name, viewType) {
  await openFile(name, viewType);
  const frame = await frameShowing(name);
  // A user opening a file has the keyboard in the editor; opening through a command leaves it in the explorer, and VS Code's palette then
  // evaluates the "active editor" contexts differently (this puts the focus where a user's is)
  await runCommandId("workbench.action.focusActiveEditorGroup");
  return frame;
}

/** The first frame that holds a ViewDocs app (a single tab is open). */
export async function onlyFrame(timeout = 30000) {
  return until(async () => (await appFrames())[0], "a ViewDocs editor", timeout);
}

/** Locator by `data-testid` inside a frame. */
export const byId = (frame, id) => frame.locator(`[data-testid="${id}"]`);

/** Gives the editor the whole window (no side bars), so the viewer has the wide "desktop" layout: sidebar docked, full top bar. */
export async function wideLayout(width = 1700, height = 950) {
  // The window gets the requested size, then the side bars go: the viewer has the whole editor area and its wide layout
  await state.app.evaluate(({ BrowserWindow }, [w, h]) => { BrowserWindow.getAllWindows()[0].setContentSize(w, h); }, [width, height]);
  await runCommandId("workbench.action.closeSidebar");
  await runCommandId("workbench.action.closeAuxiliaryBar");
  await state.page.waitForTimeout(500);
}

/**
 * Clicks an element of a webview the way a hand does: the pointer arrives, rests for a moment, then presses. Playwright's own `click()` presses
 * at once, and a VS Code webview does not take such a click (its pointer overlay needs the move first).
 */
export async function click(locator, { timeout = 15000 } = {}) {
  // 1. Wait until the element is on screen, then find its centre in window coordinates
  await locator.waitFor({ state: "visible", timeout });
  const box = await locator.boundingBox();
  check(box, "the element to click has no box");
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  // 2. Move, rest, press and release
  await state.page.mouse.move(x, y);
  await state.page.waitForTimeout(120);
  await state.page.mouse.down();
  await state.page.mouse.up();
  await state.page.waitForTimeout(80);
}

/** Clicks until the result shows: a webview that just loaded may miss the first click, so it is repeated (at most three times). */
export async function clickUntil(locator, result, { timeout = 15000 } = {}) {
  // A webview that has just loaded may miss the first click: click, look for the result, and try again (at most three times)
  for (let attempt = 0; attempt < 3; attempt++) {
    await click(locator, { timeout });
    if (await result.waitFor({ state: "visible", timeout: 1500 }).then(() => true, () => false)) return;
  }
  throw new Error("the click had no effect");
}

/** Clicks the element with a test id inside a frame. */
export const clickId = (frame, id) => click(byId(frame, id));

/** Closes the font and repair notice a document may open with (it covers the page and blocks clicks); does nothing when there is none. */
export async function dismissNotices(frame) {
  const ok = byId(frame, "warnings-ok");
  // The notice appears shortly after the document; wait for it briefly, then close every one that queued behind it
  // (a notice that closes between the look and the click is a notice that is gone: nothing to do)
  await ok.waitFor({ state: "visible", timeout: 2500 }).then(() => click(ok, { timeout: 4000 }), () => undefined).catch(() => undefined);
  for (let i = 0; i < 6 && (await byId(frame, "warnings-modal").count()) > 0; i++) {
    await click(byId(frame, "warnings-ok"), { timeout: 4000 }).catch(() => undefined);
    await state.page.waitForTimeout(150);
  }
}

/** Opens a document, closes its notices, and returns the frame. */
export async function openReady(name, viewType) {
  const frame = await openDocument(name, viewType);
  await dismissNotices(frame);
  return frame;
}

/** Waits until the extension reports a session of `name` with this kind (the webview told the host what it shows). */
export async function expectKind(name, kind) {
  await until(async () => (await extensionState()).sessions.some((s) => s.name === name && s.kind === kind), `${name} to show as ${kind}`);
}

/** Merges settings into the running profile's settings.json; VS Code applies a changed settings file live. */
export function setUserSettings(extra) {
  // Read what the profile has now, so the new keys are merged in and nothing else changes
  const file = join(state.profile, "data", "User", "settings.json");
  let current = {};
  try { current = JSON.parse(readFileSync(file, "utf8")); } catch { /* a missing file starts empty */ }
  writeFileSync(file, JSON.stringify({ ...current, ...extra }, undefined, 2));
}

/** The text on the system clipboard (read in the main process). */
export const clipboardText = () => state.app.evaluate(({ clipboard }) => clipboard.readText());
/** Empties the clipboard. */
export const clearClipboard = () => state.app.evaluate(({ clipboard }) => clipboard.clear());

/** The labels of the rows VS Code's quick input lists now (the command palette, a quick pick). */
export const quickInputRows = () => state.page.evaluate(() => [...document.querySelectorAll(".quick-input-list .monaco-list-row")].map((r) => r.getAttribute("aria-label") ?? r.textContent ?? ""));

/** Closes every editor. */
export async function closeAllEditors() {
  await runCommandId("workbench.action.closeAllEditors");
  await state.page.waitForTimeout(300);
}

/** Saves a screenshot of the window for a human to look at. */
export const shot = (name) => state.page.screenshot({ path: join(shotsDir, `${name}.png`) });

/** Compares a ViewDocs frame (its iframe element) with its pixel baseline; the mouse is parked so no hover shows. */
export async function visual(name, frame) {
  // 0. VS Code's own toasts ("extensions are temporarily disabled" in a development window) cover the corner of the frame and time out by themselves
  await runCommandId("notifications.clearAll");
  await state.page.mouse.move(1, 1);
  const element = await frame.frameElement();
  const shoot = () => element.screenshot({ animations: "disabled", caret: "hide" });
  // 1a. Thumbnails load at low priority behind the page: a shot taken before they have their bitmap bakes a half-drawn screen into the baseline.
  // A thumbnail that never gets one is a real defect, so the wait fails the test instead of being swallowed.
  await frame.waitForFunction(() => [...document.querySelectorAll('[data-testid="thumbnail"]')].every((thumb) => Boolean(thumb.querySelector("canvas"))), undefined, { timeout: 20000 });
  // 1b. Then wait until two shots in a row are identical: pages arrive in the background too
  await state.page.waitForTimeout(300);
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
