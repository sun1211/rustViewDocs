// Entry of the engine utility process (architect §6.1, ADR 0020): core services and the TypeScript engine run here, away
// from the UI and from Electron's main process. A crash or a runaway document takes this process down, not the app.
import type { MessagePortMain } from "electron";
import { join } from "node:path";
import { limitsFor, renderBudgetFor, resolveLimits } from "@viewdocs/core/formats";
import type { OpenedFile, PickRequest, SafeUrl } from "@viewdocs/core/interfaces";
import { createViewer } from "@viewdocs/core/services";
import { createLog } from "@viewdocs/core/log";
import { createTsEngine } from "@viewdocs/engine-ts";
import { NodeFileSource, NodeKeyValueStore, StderrLogSink, readFontPack } from "@viewdocs/node";
import { serveViewer, type Transport } from "@viewdocs/protocol";
import type { FromEngine, ToEngine } from "../shared/messages.js";
import { DESKTOP_PLATFORM } from "./platform.js";
import { maskViewer } from "./masked-viewer.js";
import { createYield } from "./yield-policy.js";

/** The channel to the main process (Electron's utility-process parent port). */
const parent = process.parentPort;
const send = (message: FromEngine): void => { parent.postMessage(message); };

/** Foreground requests (a page, thumbnail or tile being asked for) pending on the renderer's connection; indexing gives way to them. */
let foregroundRequests = 0;

/** Requests main is expected to answer, by id (file picker and describe round trips). */
const pendingPick = new Map<number, (paths: readonly string[] | undefined) => void>();
let nextRequest = 1;

/** The file source reads local files read-only; the picker is a dialog that only main can show. */
const files = new NodeFileSource((req: PickRequest) => new Promise((resolve) => {
  const requestId = nextRequest++;
  pendingPick.set(requestId, resolve);
  send({ type: "pick", requestId, multiple: req.multiple });
}));

/** Adapts a message port (from Electron) to the protocol's transport. */
function portTransport(port: MessagePortMain): Transport {
  // Frames are posted whole; the port clones typed arrays itself
  // Electron's port delivers `{ data }` events; frames are posted as they are
  return {
    send: (frame) => { port.postMessage(frame); },
    onMessage: (handler) => {
      const listener = (event: { data: unknown }): void => { handler(event.data); };
      port.on("message", listener);
      return () => { port.off("message", listener); };
    },
    close: () => { port.close(); },
  };
}

/** Desktop limits; end-to-end runs may override them to test the size paths with tiny files (VIEWDOCS_E2E_LIMITS, JSON). */
function e2eLimits(): ReturnType<typeof limitsFor> {
  const base = limitsFor("desktop");
  // The hook is inert unless main started the app with --e2e (it then sets VIEWDOCS_E2E)
  if (process.env.VIEWDOCS_E2E !== "1" || !process.env.VIEWDOCS_E2E_LIMITS) return base;
  try {
    return resolveLimits(base, JSON.parse(process.env.VIEWDOCS_E2E_LIMITS) as Partial<typeof base>);
  } catch {
    // An unreadable override is ignored: a bad test hook must not change the real limits
    return base;
  }
}

/** Boots the services, then answers main's messages. */
async function main(): Promise<void> {
  // End-to-end only (main sets VIEWDOCS_E2E only in --e2e runs): die at boot, so a test can watch the app give up on the engine
  if (process.env.VIEWDOCS_E2E === "1" && process.env.VIEWDOCS_E2E_ENGINE_CRASH === "boot") process.exit(1);
  // The settings file lives in the data folder, never next to the documents
  // 1. Where things live: the data folder (settings) and the bundled font pack next to this file
  const dataDir = process.env.VIEWDOCS_DATA_DIR ?? ".";
  const fontsDir = join(__dirname, "..", "fonts");
  // 2. Core with the real engine and the Node adapters; the clipboard and the browser are main's business
  const limits = e2eLimits();
  // The engine's picture budget comes from the limits, so an end-to-end override of the limits reaches it too
  const engine = createTsEngine({ decodedImageBytes: limits.maxDecodedImageBytes });
  const viewer = await createViewer({
    engine,
    files,
    store: new NodeKeyValueStore(join(dataDir, "settings.json")),
    clock: { now: () => Date.now() },
    clipboard: { writeText: async (text) => { send({ type: "clipboard", text }); } },
    launcher: { open: async (url: SafeUrl) => { send({ type: "open-url", url }); } },
    limits,
    // The host's bitmap cache is small: the UI keeps the pages on screen in its own cache (performance round 3, N-9)
    profile: "desktop",
    renderBudgetBytes: renderBudgetFor("desktop"),
    // Search indexing gives way to the page being read, a few milliseconds at a time and never for long
    yieldToHost: createYield(() => foregroundRequests, (ms) => new Promise((resolve) => { setTimeout(resolve, ms); })),
    platform: DESKTOP_PLATFORM,
    fontPack: readFontPack(fontsDir),
    log: createLog([new StderrLogSink("warn")], "engine", Date.now),
  });
  // 3. The renderer only ever sees tokens, never paths
  const masked = maskViewer(viewer);

  parent.on("message", (event) => {
    // A "client" message carries the renderer's end of a message channel
    // Other messages answer requests the engine made earlier
    const message = event.data as ToEngine;
    switch (message.type) {
      case "client": {
        // A renderer connected: serve the viewer on its port until the port closes
        const port = event.ports[0];
        if (!port) return;
        port.start();
        const stop = serveViewer(masked.viewer, portTransport(port), { onLoad: (n) => { foregroundRequests = n; } });
        port.on("close", stop);
        return;
      }
      case "pick-result":
        pendingPick.get(message.requestId)?.(message.paths);
        pendingPick.delete(message.requestId);
        return;
      case "describe":
        void describePaths(message.paths).then((described) => { send({ type: "describe-result", requestId: message.requestId, files: described.map((f) => masked.mask(f)) }); });
        return;
      case "open-paths":
        void describePaths(message.paths).then((described) => viewer.openFiles(described));
        return;
      case "command":
        void viewer.pickAndOpen();
        return;
      case "release-memory":
        // Main saw the system suspend, the screen lock or a long idle: give back what can be rebuilt (a failure changes nothing visible)
        viewer.releaseMemory(message.level).catch(() => undefined);
        return;
      case "stats":
        // End-to-end probes read the caches' sizes; main only forwards this message in --e2e runs
        send({ type: "stats-result", requestId: message.requestId, stats: { renderBytes: viewer.cacheStats().renderBytes, pictureBytes: engine.pictureBytes, ...engineMemory() } });
        return;
    }
  });
  send({ type: "ready" });
}

/** The engine process's own memory accounting (bytes). */
function engineMemory(): { readonly rss: number; readonly heapUsed: number; readonly arrayBuffers: number } {
  const m = process.memoryUsage();
  return { rss: m.rss, heapUsed: m.heapUsed, arrayBuffers: m.arrayBuffers };
}

/** Describes paths for opening; files that cannot be read are left out (the open reports nothing for them). */
async function describePaths(paths: readonly string[]): Promise<readonly OpenedFile[]> {
  // Descriptions give the size up front so the hard limit applies before reading
  const out: OpenedFile[] = [];
  for (const path of paths) {
    try {
      out.push(await files.describe(path));
    } catch {
      // A missing or unreadable path is skipped: a drop of several files should still open the readable ones
    }
  }
  return out;
}

main().catch(() => {
  // Booting failed (fonts or engine): main shows the window anyway and every open fails with a typed error
  process.exit(1);
});
