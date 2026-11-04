// Renderer entry (architect §6.1): asks main for a port to the engine, builds the remote viewer on it, and renders the UI.
// No Node, no Electron: only the bridge the preload exposed.
import { createRoot } from "react-dom/client";
import { createRemoteViewer } from "@viewdocs/protocol";
import { ViewerRoot, type HostBridge } from "@viewdocs/ui-dom";
import "@viewdocs/ui-dom/styles.css";
import type { ViewdocsBridge } from "../shared/messages.js";
import { createPortTransport } from "./port-transport.js";

declare global {
  interface Window {
    /** Set by the preload script through the context bridge. */
    readonly viewdocsBridge: ViewdocsBridge;
  }
}

/** The platform services the UI asks for, implemented over the bridge. */
const host: HostBridge = {
  canFullscreen: true,
  setFullscreen: (on) => { window.viewdocsBridge.setFullscreen(on); },
  toggleFullscreen: () => { window.viewdocsBridge.toggleFullscreen(); },
  resolveDroppedFiles: () => window.viewdocsBridge.describeDropped().then((files) => [...files]),
  setTitle: (title) => { document.title = title; },
};

/** Waits for main's port message, then starts the UI on it. */
function boot(): void {
  const container = document.getElementById("root");
  if (!container) return;
  // Listen first, then ask: the port message may arrive immediately
  window.addEventListener("message", (event) => {
    if (event.data !== "viewdocs:port" || event.ports.length === 0) return;
    const port = event.ports[0];
    if (!port) return;
    // The first port starts the app; a later one (engine restart) is ignored because the window reloads instead
    const viewer = createRemoteViewer(createPortTransport(port));
    createRoot(container).render(<ViewerRoot viewer={viewer} host={host} />);
  }, { once: true });
  window.viewdocsBridge.connect();
}

boot();
