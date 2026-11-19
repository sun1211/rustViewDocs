// Renderer entry (architect §6.1): asks main for a port to the engine, builds the remote viewer on it, and renders the UI.
// No Node, no Electron: only the bridge the preload exposed.
import { createRoot } from "react-dom/client";
import { createRemoteViewer } from "@viewdocs/protocol";
import { EngineStoppedState, ViewerRoot, type HostBridge, type UiStats } from "@viewdocs/ui-dom";
import "@viewdocs/ui-dom/styles.css";
import type { ViewdocsBridge } from "../shared/messages.js";
import { createPortTransport } from "./port-transport.js";

declare global {
  interface Window {
    /** Set by the preload script through the context bridge. */
    readonly viewdocsBridge: ViewdocsBridge;
    /** End-to-end runs only (main adds `?e2e=1`): reads the size of the renderer's bitmap cache. */
    __viewdocsUiStats?: () => UiStats;
    /** End-to-end runs only: saves the app theme the way the More menu does, without opening a menu over the screen being checked. */
    __viewdocsSetTheme?: (theme: "light" | "dark") => Promise<void>;
  }
}

/** Test hooks come from the page's query, which only main sets, and only in --e2e runs. */
const query = new URLSearchParams(window.location.search);
const e2e = query.get("e2e") === "1";
const releaseMs = Number(query.get("release"));
/** True when main loaded this page because the engine restarted after a crash. */
const restarted = query.get("restarted") === "1";

/** The platform services the UI asks for, implemented over the bridge. */
const host: HostBridge = {
  canFullscreen: true,
  setFullscreen: (on) => { window.viewdocsBridge.setFullscreen(on); },
  toggleFullscreen: () => { window.viewdocsBridge.toggleFullscreen(); },
  resolveDroppedFiles: () => window.viewdocsBridge.describeDropped().then((files) => [...files]),
  setTitle: (title) => { document.title = title; },
  restarted,
  // The delay before hidden memory is given back (30 s unless an end-to-end run shortens it)
  ...(e2e && releaseMs > 0 ? { memoryReleaseDelayMs: releaseMs } : {}),
  ...(e2e ? { exposeStats: (read: () => UiStats) => { window.__viewdocsUiStats = read; } } : {}),
};

/** Waits for main's port message, then starts the UI on it. */
function boot(): void {
  const container = document.getElementById("root");
  if (!container) return;
  // The engine may be given up on (it kept dying): the page is then replaced by a screen that says so, with a Restart button
  const root = createRoot(container);
  window.viewdocsBridge.onEngineStatus((status) => {
    if (status === "stopped") root.render(<EngineStoppedState onRestart={() => { window.viewdocsBridge.relaunch(); }} />);
  });
  // Listen first, then ask: the port message may arrive immediately
  window.addEventListener("message", (event) => {
    if (event.data !== "viewdocs:port" || event.ports.length === 0) return;
    const port = event.ports[0];
    if (!port) return;
    // The first port starts the app; a later one (engine restart) is ignored because the window reloads instead
    const viewer = createRemoteViewer(createPortTransport(port));
    // End-to-end runs only: let a test change the saved theme (the picture specs switch between light and dark inside dialogs and menus)
    if (e2e) window.__viewdocsSetTheme = (theme) => viewer.updateView({ appTheme: theme });
    root.render(<ViewerRoot viewer={viewer} host={host} />);
  }, { once: true });
  window.viewdocsBridge.connect();
}

boot();
