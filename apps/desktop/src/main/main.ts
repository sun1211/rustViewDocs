// Electron main process (architect §6.1): windows, menu, file dialogs, OS integration, and the engine process.
// It holds no document logic. Documents are opened and rendered in the engine utility process; the renderer shows them.
import { join } from "node:path";
import { BrowserWindow, MessageChannelMain, app, clipboard, ipcMain, nativeTheme, powerMonitor, session, shell } from "electron";
import { classifyLink } from "@viewdocs/core/formats";
import { COLORS } from "@viewdocs/tokens";
import { CHANNELS, type EngineStats, type FromEngine } from "../shared/messages.js";
import { startEngine, type EngineProcess } from "./engine-process.js";
import { filterOpenablePaths, pickFiles } from "./file-gateway.js";
import { installMenu } from "./menu.js";

/** Test hooks (convention §15): read only here, and only when the app was started with --e2e. */
const e2e = process.argv.includes("--e2e");
const isDev = !app.isPackaged;
const isMac = process.platform === "darwin";

// The data folder can be redirected for tests (VIEWDOCS_DATA_DIR); it holds settings.json and nothing else
const dataDir = e2e && process.env.VIEWDOCS_DATA_DIR ? process.env.VIEWDOCS_DATA_DIR : app.getPath("userData");
app.setPath("userData", dataDir);

let engine: EngineProcess | undefined;
let window: BrowserWindow | undefined;
/** Paths received before the engine was ready (launch arguments, macOS open-file). */
const queuedPaths: string[] = [];
let engineReady = false;
/** True once the engine was given up on (it kept dying): a renderer that connects after that is told at once. */
let engineStopped = false;
/** Requests for describing dropped files, answered when the engine replies. */
const describeWaiters = new Map<number, (files: unknown) => void>();
let nextRequest = 1;
/** End-to-end runs only: requests for the engine's cache statistics, answered when the engine replies. */
const statsWaiters = new Map<number, (stats: EngineStats) => void>();

/** Engine restarts so far (end-to-end runs read it to see that a crash loop stopped). */
let restarts = 0;

/** Idle time (seconds) after which the app gives back memory (decision D-6: five minutes), and how often it checks. */
const IDLE_RELEASE_SECONDS = 300;
const IDLE_POLL_MS = 60_000;

/** Messages from the engine process. */
function onEngineMessage(message: FromEngine): void {
  switch (message.type) {
    case "ready":
      // The engine can take paths now: flush what arrived while it booted
      engineReady = true;
      if (queuedPaths.length > 0) engine?.post({ type: "open-paths", paths: queuedPaths.splice(0) });
      return;
    case "pick":
      // The dialog is main's job; E2E can script the answer through the environment
      void answerPick(message.requestId, message.multiple);
      return;
    case "describe-result":
      describeWaiters.get(message.requestId)?.(message.files);
      describeWaiters.delete(message.requestId);
      return;
    case "open-url": {
      // Core already ran the link policy; main still opens only http(s) and mailto (defence in depth)
      const link = classifyLink(message.url);
      if (link.type === "external") void shell.openExternal(link.url);
      return;
    }
    case "clipboard":
      clipboard.writeText(message.text);
      return;
    case "stats-result":
      // End-to-end runs asked for the engine's cache sizes; answer the waiting call
      statsWaiters.get(message.requestId)?.(message.stats);
      statsWaiters.delete(message.requestId);
      return;
  }
}

/** Asks the engine to give back memory (the engine may be restarting: then there is nothing to give back). */
function releaseMemory(level: "background" | "suspend"): void {
  if (engineReady) engine?.post({ type: "release-memory", level });
}

/**
 * Releases memory when the machine suspends, the screen locks, or the user has been idle for five minutes (a hidden window is
 * handled by the renderer, which knows which pages it is still showing). The idle check is one timer and fires once per idle period.
 */
function watchPower(): void {
  // 1. The system is going to sleep or the screen is locked: release at once, including the sheet bands
  powerMonitor.on("suspend", () => { releaseMemory("suspend"); });
  powerMonitor.on("lock-screen", () => { releaseMemory("suspend"); });
  // 2. Idle for five minutes with the window visible: release once, and again only after the user has been active
  let released = false;
  const timer = setInterval(() => {
    const idle = powerMonitor.getSystemIdleTime();
    // Activity (idle time went back down) arms the next release
    if (idle < 60) { released = false; return; }
    // A hidden window is the renderer's business; nothing to do twice in one idle period
    if (released || idle < IDLE_RELEASE_SECONDS || !window?.isVisible()) return;
    released = true;
    releaseMemory("background");
  }, IDLE_POLL_MS);
  timer.unref();
}

/** Answers a file-picker request from the engine. */
async function answerPick(requestId: number, multiple: boolean): Promise<void> {
  const scripted = e2e ? process.env.VIEWDOCS_E2E_PICK : undefined;
  // E2E: the scripted answer replaces the native dialog (it cannot be driven by the test runner)
  const paths = scripted !== undefined ? filterOpenablePaths(scripted.split(";").filter((p) => p !== "")) : await pickFiles(window, multiple);
  engine?.post({ type: "pick-result", requestId, paths });
}

/** Opens paths in the engine, or queues them until it is ready. */
function openPaths(paths: readonly unknown[]): void {
  // Paths are validated here, whoever sent them
  const safe = filterOpenablePaths(paths);
  if (safe.length === 0) return;
  if (engineReady) engine?.post({ type: "open-paths", paths: safe });
  else queuedPaths.push(...safe);
}

/**
 * The query the renderer page is loaded with. It is empty in a normal run; `restarted` says the page is loading because the engine
 * restarted (the window then says so), and end-to-end runs add the hooks that expose cache statistics and shorten the release delay.
 */
function windowQuery(restarted: boolean): Record<string, string> {
  // Both groups are empty in a normal start: the query only exists for a restart and for end-to-end runs
  return {
    ...(restarted ? { restarted: "1" } : {}),
    ...(e2e ? { e2e: "1", ...(process.env.VIEWDOCS_E2E_RELEASE_MS ? { release: process.env.VIEWDOCS_E2E_RELEASE_MS } : {}) } : {}),
  };
}

/** Creates the window with the hardened web preferences (architect §10.1: sandbox, isolation, no Node). */
function createWindow(): BrowserWindow {
  const win = new BrowserWindow({
    width: 1280, height: 860, minWidth: 480, minHeight: 360, show: false, title: "ViewDocs",
    // No white flash before the page paints: the canvas colour of the system theme (design token `canvas`)
    backgroundColor: nativeTheme.shouldUseDarkColors ? COLORS.dark.canvas : COLORS.light.canvas,
    webPreferences: { preload: join(__dirname, "..", "preload", "preload.cjs"), contextIsolation: true, sandbox: true, nodeIntegration: false, spellcheck: false },
  });
  win.once("ready-to-show", () => { win.show(); });
  // The page may never navigate away or open windows: documents' links go through core's policy and the OS browser
  win.webContents.on("will-navigate", (event) => { event.preventDefault(); });
  win.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
  void win.loadFile(join(__dirname, "..", "renderer", "index.html"), { query: windowQuery(false) });
  return win;
}

/** Connects a renderer to the engine: one message channel, one end for each side. */
function connectRenderer(target: Electron.WebContents): void {
  const { port1, port2 } = new MessageChannelMain();
  engine?.post({ type: "client" }, [port1]);
  target.postMessage(CHANNELS.port, undefined, [port2]);
}

/** Starts the app once Electron is ready. */
async function start(): Promise<void> {
  await app.whenReady();
  // Deny every permission request and every webview: a viewer needs neither
  session.defaultSession.setPermissionRequestHandler((_wc, _permission, callback) => { callback(false); });
  app.on("web-contents-created", (_event, contents) => { contents.on("will-attach-webview", (e) => { e.preventDefault(); }); });

  // Test hooks reach the engine process only in --e2e runs (it cannot see the argument itself)
  const engineEnv: Record<string, string> = {
    VIEWDOCS_DATA_DIR: dataDir,
    ...(e2e ? { VIEWDOCS_E2E: "1" } : {}),
    // End-to-end only: make the engine exit as it boots, to prove the app gives up instead of spinning
    ...(e2e && process.env.VIEWDOCS_E2E_ENGINE_CRASH ? { VIEWDOCS_E2E_ENGINE_CRASH: process.env.VIEWDOCS_E2E_ENGINE_CRASH } : {}),
  };
  engine = startEngine(join(__dirname, "..", "engine", "boot.cjs"), engineEnv, {
    onMessage: onEngineMessage,
    // 1. The engine died: it is not ready any more, and whoever was waiting for it (a drop being described) must not wait for ever
    onExit: () => {
      engineReady = false;
      for (const resolve of describeWaiters.values()) resolve([]);
      describeWaiters.clear();
    },
    // 2. A new engine is up: documents the old one held are gone, so the window reloads and reconnects, and says that it did
    onRestart: () => {
      restarts++;
      if (window) void window.loadFile(join(__dirname, "..", "renderer", "index.html"), { query: windowQuery(true) });
    },
    // 3. The engine keeps dying: stop trying, and tell the window so it shows a stopped screen instead of reloading in a loop
    onGiveUp: () => {
      engineStopped = true;
      window?.webContents.send(CHANNELS.engineStatus, "stopped");
    },
  });
  installMenu(isMac, isDev, { open: () => { engine?.post({ type: "command", command: "open" }); } });

  // IPC from the renderer, through the preload: a port, full screen, and the files of a drop
  ipcMain.on(CHANNELS.connect, (event) => {
    // A renderer that connects after the engine was given up on is told so at once (there is no port to give it)
    if (engineStopped) { event.sender.send(CHANNELS.engineStatus, "stopped"); return; }
    connectRenderer(event.sender);
  });
  // The stopped screen's button: start the whole app again
  ipcMain.on(CHANNELS.relaunch, () => { app.relaunch(); app.exit(0); });
  ipcMain.on(CHANNELS.fullscreen, (_event, on: unknown) => { window?.setFullScreen(on === true); });
  ipcMain.on(CHANNELS.toggleFullscreen, () => { window?.setFullScreen(!window.isFullScreen()); });
  ipcMain.handle(CHANNELS.describeDropped, (_event, paths: unknown) => describeDropped(paths));

  watchPower();
  // End-to-end runs read the engine's cache sizes from here (`app.evaluate` in the test runner); the hook does not exist otherwise
  if (e2e) {
    (globalThis as { __viewdocsEngineStats?: () => Promise<EngineStats> }).__viewdocsEngineStats = () => new Promise((resolve) => {
      const requestId = nextRequest++;
      statsWaiters.set(requestId, resolve);
      engine?.post({ type: "stats", requestId });
    });
    (globalThis as { __viewdocsEngineRestarts?: () => number }).__viewdocsEngineRestarts = () => restarts;
  }
  window = createWindow();
  window.on("closed", () => { window = undefined; });
  // Launch arguments: documents passed on the command line (the packaged app is started with file paths)
  openPaths(process.argv.slice(1));
}

/** Asks the engine to describe dropped files; the answer carries tokens, never paths. */
function describeDropped(paths: unknown): Promise<unknown> {
  // Nothing to describe means nothing to wait for
  // The answer comes back through the engine process, as tokens
  const safe = Array.isArray(paths) ? filterOpenablePaths(paths) : [];
  if (safe.length === 0) return Promise.resolve([]);
  const requestId = nextRequest++;
  return new Promise((resolve) => {
    describeWaiters.set(requestId, resolve);
    engine?.post({ type: "describe", requestId, paths: safe });
  });
}

// One instance: a second launch hands its documents to the first
if (!e2e && !app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on("second-instance", (_event, argv) => {
    // Bring the window to the front and open what the second launch was asked to open
    if (window) { if (window.isMinimized()) window.restore(); window.focus(); }
    openPaths(argv.slice(1));
  });
  // macOS delivers "open with" as an event, possibly before the app is ready
  app.on("open-file", (event, path) => { event.preventDefault(); openPaths([path]); });
  app.on("activate", () => { if (!window && app.isReady()) window = createWindow(); });
  app.on("window-all-closed", () => { if (!isMac) app.quit(); });
  app.on("before-quit", () => { engine?.stop(); });
  void start();
}
