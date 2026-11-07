// Electron main process (architect §6.1): windows, menu, file dialogs, OS integration, and the engine process.
// It holds no document logic. Documents are opened and rendered in the engine utility process; the renderer shows them.
import { join } from "node:path";
import { BrowserWindow, MessageChannelMain, app, clipboard, ipcMain, nativeTheme, session, shell } from "electron";
import { classifyLink } from "@viewdocs/core/formats";
import { CHANNELS, type FromEngine } from "../shared/messages.js";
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
/** Requests for describing dropped files, answered when the engine replies. */
const describeWaiters = new Map<number, (files: unknown) => void>();
let nextRequest = 1;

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
  }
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

/** Creates the window with the hardened web preferences (architect §10.1: sandbox, isolation, no Node). */
function createWindow(): BrowserWindow {
  const win = new BrowserWindow({
    width: 1280, height: 860, minWidth: 480, minHeight: 360, show: false, title: "ViewDocs",
    // No white flash before the page paints: match the system theme
    backgroundColor: nativeTheme.shouldUseDarkColors ? "#2B2B2B" : "#F1F3F4",
    webPreferences: { preload: join(__dirname, "..", "preload", "preload.cjs"), contextIsolation: true, sandbox: true, nodeIntegration: false, spellcheck: false },
  });
  win.once("ready-to-show", () => { win.show(); });
  // The page may never navigate away or open windows: documents' links go through core's policy and the OS browser
  win.webContents.on("will-navigate", (event) => { event.preventDefault(); });
  win.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
  void win.loadFile(join(__dirname, "..", "renderer", "index.html"));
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
  const engineEnv: Record<string, string> = { VIEWDOCS_DATA_DIR: dataDir, ...(e2e ? { VIEWDOCS_E2E: "1" } : {}) };
  engine = startEngine(join(__dirname, "..", "engine", "boot.cjs"), engineEnv, {
    onMessage: onEngineMessage,
    // The engine restarted after a crash: documents it held are gone; reload the window so the UI reconnects to the new one
    onRestart: () => { engineReady = false; window?.webContents.reload(); },
  });
  installMenu(isMac, isDev, { open: () => { engine?.post({ type: "command", command: "open" }); } });

  // IPC from the renderer, through the preload: a port, full screen, and the files of a drop
  ipcMain.on(CHANNELS.connect, (event) => { connectRenderer(event.sender); });
  ipcMain.on(CHANNELS.fullscreen, (_event, on: unknown) => { window?.setFullScreen(on === true); });
  ipcMain.on(CHANNELS.toggleFullscreen, () => { window?.setFullScreen(!window.isFullScreen()); });
  ipcMain.handle(CHANNELS.describeDropped, (_event, paths: unknown) => describeDropped(paths));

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
