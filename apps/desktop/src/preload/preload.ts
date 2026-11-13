// The only bridge between the sandboxed page and Electron (architect §6.1). It exposes three small functions and relays the
// engine's message port to the page. It reads dropped file paths (the page cannot) and hands them to main on request.
import { contextBridge, ipcRenderer, webUtils } from "electron";
import { CHANNELS, type EngineStatus, type ViewdocsBridge } from "../shared/messages.js";
import type { OpenedFile } from "@viewdocs/core/interfaces";

/** Paths of the files in the most recent drop, read in the capture phase before the page's own handler runs. */
let lastDropPaths: string[] = [];
document.addEventListener("drop", (event) => {
  // webUtils is the only supported way to get a File's path; the list is replaced on every drop
  const files = Array.from(event.dataTransfer?.files ?? []);
  lastDropPaths = files.map((f) => webUtils.getPathForFile(f)).filter((p) => p !== "");
}, true);

// The port arrives from main as an IPC message; the page cannot receive ports through the context bridge, so it is
// re-posted as a window message with the port transferred
ipcRenderer.on(CHANNELS.port, (event) => {
  window.postMessage(CHANNELS.port, "*", event.ports);
});

const bridge: ViewdocsBridge = {
  connect: () => { ipcRenderer.send(CHANNELS.connect); },
  setFullscreen: (on) => { ipcRenderer.send(CHANNELS.fullscreen, on); },
  toggleFullscreen: () => { ipcRenderer.send(CHANNELS.toggleFullscreen); },
  describeDropped: () => ipcRenderer.invoke(CHANNELS.describeDropped, lastDropPaths) as Promise<readonly OpenedFile[]>,
  onEngineStatus: (listener) => {
    // Only the known status values reach the page; the listener is removed by the function this returns
    const handler = (_event: unknown, status: unknown): void => { if (status === "stopped") listener(status satisfies EngineStatus); };
    ipcRenderer.on(CHANNELS.engineStatus, handler);
    return () => { ipcRenderer.off(CHANNELS.engineStatus, handler); };
  },
  relaunch: () => { ipcRenderer.send(CHANNELS.relaunch); },
};
contextBridge.exposeInMainWorld("viewdocsBridge", bridge);
