// Entry of the engine worker (plan §5.1, ADR 0029): core and the TypeScript engine run here, on a `worker_threads` Worker of the
// extension host, so a long parse or a runaway document never blocks the thread that runs every other extension. A crash or an
// out-of-memory ends this worker only; the host restarts it. This file is the worker's composition root: it may import the engine
// and the Node adapters, and never `vscode`.
import { MessagePort, parentPort, workerData } from "node:worker_threads";
import { limitsFor, resolveLimits } from "@viewdocs/core/formats";
import type { LogEntry, LogSink } from "@viewdocs/core/interfaces";
import { createLog } from "@viewdocs/core/log";
import { createTsEngine } from "@viewdocs/engine-ts";
import { NodeKeyValueStore } from "@viewdocs/node";
import type { Transport } from "@viewdocs/protocol";
import type { FromWorker, ToWorker } from "../shared/messages.js";
import { restoreUndefinedArguments } from "../shared/post-message-transport.js";
import { readCompressedFontPack } from "./font-pack.js";
import { createSessions } from "./sessions.js";

/** What the host gives the worker at start (`workerData`). */
export interface WorkerStart {
  /** Folder of the bundled font pack. */
  readonly fontsDir: string;
  /** The settings file in the extension's global storage (never the workspace). */
  readonly settingsFile: string;
  /** End-to-end runs only: limits override and a crash hook, inert otherwise. */
  readonly e2e: { readonly limits: string | undefined; readonly crash: string | undefined } | undefined;
}

/** The one MessagePort of this worker's channel to the host. */
const port = parentPort;
if (!port) throw new Error("engine worker must run in a worker thread");
const channel: MessagePort = port;

/** Sends a message to the host. */
const send = (message: FromWorker): void => { channel.postMessage(message); };

/** Adapts a transferred port to the protocol's transport (frames are posted whole; the port clones typed arrays itself). */
function portTransport(transferred: unknown): Transport {
  // The host transfers a MessagePort with `session-open`; anything else is a bug in the host
  if (!(transferred instanceof MessagePort)) throw new Error("session-open carried no port");
  const p = transferred;
  return {
    send: (frame) => { p.postMessage(frame); },
    onMessage: (handler) => {
      // Node delivers the value itself (not an event); the first listener starts the port
      // Frames came through VS Code's JSON message passing: `undefined` arguments arrive as `null` and are restored here
      const listener = (value: unknown): void => { handler(restoreUndefinedArguments(value)); };
      p.on("message", listener);
      return () => { p.off("message", listener); };
    },
    close: () => { p.close(); },
  };
}

/** The limits of a desktop-class engine; E2E runs may override them to test the size paths with tiny files. */
function limitsOf(start: WorkerStart): ReturnType<typeof limitsFor> {
  const base = limitsFor("desktop");
  // The hook is inert unless the host started the worker in an E2E run (it then passes the override)
  const override = start.e2e?.limits;
  if (override === undefined) return base;
  try {
    return resolveLimits(base, JSON.parse(override) as Partial<typeof base>);
  } catch {
    // An unreadable override is ignored: a bad test hook must not change the real limits
    return base;
  }
}

/** A log sink that sends every (already redacted) entry to the host's output channel. */
const hostSink: LogSink = { write: (entry: LogEntry) => { send({ type: "log", entry }); } };

/** End-to-end only: fails in one of the three ways the host must survive (plan VS0-02 step 5). */
function breakOnPurpose(action: "exit" | "hang" | "oom"): void {
  // 1. A thread that exits by itself, as a crashing native module or `process.exit` would
  if (action === "exit") process.exit(3);
  // 2. A thread stuck in a loop: only `terminate()` from the host can end it
  if (action === "hang") { for (;;) { /* spin: the host's watchdog must notice */ } }
  // 3. Heap exhaustion: the heap cap ends the worker with ERR_WORKER_OUT_OF_MEMORY
  const hoard: number[][] = [];
  for (;;) hoard.push(new Array<number>(1_000_000).fill(1));
}

/** Boots the engine once, then serves the host's messages. */
async function main(): Promise<void> {
  const start = workerData as WorkerStart;
  // 1. End-to-end only: die at boot, so a test can watch the extension give up on the engine
  if (start.e2e?.crash === "boot") process.exit(1);
  // 2. One engine and one font pack for every session of this window (D3). The pack is shipped compressed and decodes on the thread pool,
  // so it is started first and the engine is created while it decodes
  const limits = limitsOf(start);
  const fonts = readCompressedFontPack(start.fontsDir);
  const engine = createTsEngine({ decodedImageBytes: limits.maxDecodedImageBytes });
  const fontPack = await fonts;
  const sessions = createSessions({
    engine,
    fontPack,
    store: new NodeKeyValueStore(start.settingsFile),
    limits,
    clock: { now: () => Date.now() },
    host: { send },
    log: createLog([hostSink], "engine", Date.now),
    transportFor: portTransport,
    wait: (ms) => new Promise((resolve) => { setTimeout(resolve, ms); }),
    memory: () => { const m = process.memoryUsage(); return { pictureBytes: engine.pictureBytes, rss: m.rss, heapUsed: m.heapUsed, arrayBuffers: m.arrayBuffers }; },
  });
  // 3. Every message from the host goes to the session manager; the transferred port arrives inside `session-open`
  channel.on("message", (message: ToWorker) => {
    // The break-on-purpose message exists for tests only: a worker not started for a test ignores it
    if (message.type === "e2e") { if (start.e2e !== undefined) breakOnPurpose(message.action); return; }
    sessions.handle(message);
  });
  // 4. Tell the host the worker can take sessions
  send({ type: "ready" });
}

main().catch(() => {
  // Booting failed (fonts or engine): exit, so the host's supervisor sees an unexpected end and applies its restart policy
  process.exit(1);
});
