// The sessions of the engine worker (plan G4, D3): one `ViewerService` per editor tab, all sharing one engine, one font pack and one
// settings store. Each session serves its own protocol port, reads its own file through the host and answers only its own tab, so
// documents, dialogs and failures cannot leak from one tab to another (F-VSC-02). Nothing here imports `vscode`.
import type { FontFile, OpenLimits } from "@viewdocs/core/domain";
import type { DocumentEngine } from "@viewdocs/core/interfaces";
import type { Clock, KeyValueStore, OpenedFile, SafeUrl, Unsubscribe } from "@viewdocs/core/interfaces";
import { mergeSearchResponses } from "@viewdocs/core/features";
import { renderBudgetFor } from "@viewdocs/core/formats";
import type { Log } from "@viewdocs/core/log";
import { createViewer, type ViewerApi, type ViewerService } from "@viewdocs/core/services";
import { METHODS, serveViewer, type Transport } from "@viewdocs/protocol";
import type { EngineStats, FromWorker, HostFileResult, SessionHit, ToWorker } from "../shared/messages.js";
import { HostFileSource, type HostRequester } from "./host-file-source.js";
import { maskViewer } from "./masked-viewer.js";
import { VSCODE_PLATFORM } from "./platform.js";
import { createYield } from "./yield-policy.js";

/** The channel to the extension host (a worker's `parentPort`; a plain function in tests). */
export interface WorkerHost {
  /** Sends a message to the host. */
  send(message: FromWorker): void;
}

/** What the session manager needs from the worker's composition root. */
export interface SessionsDeps {
  readonly engine: DocumentEngine;
  readonly fontPack: readonly FontFile[];
  readonly store: KeyValueStore;
  readonly limits: OpenLimits;
  readonly clock: Clock;
  readonly host: WorkerHost;
  readonly log: Log;
  /** Turns the port the host transferred with `session-open` into a protocol transport. */
  readonly transportFor: (port: unknown) => Transport;
  /** Waits for `ms` milliseconds (indexing yields through it); tests pass a no-op. */
  readonly wait: (ms: number) => Promise<void>;
  /** The engine's own cache and process memory, for the E2E stats message. */
  readonly memory: () => { readonly pictureBytes: number; readonly rss: number; readonly heapUsed: number; readonly arrayBuffers: number };
  /** Ids of sessions' documents (tests make them predictable). */
  readonly newId?: () => string;
}

/** The session manager: feed it every message the host sends. */
export interface SessionManager {
  /** Handles one message from the host. */
  handle(message: ToWorker): void;
  /** Number of open sessions. */
  readonly size: number;
  /** Closes every session (the worker is about to end). */
  dispose(): void;
}

/** One open session. */
interface Session {
  readonly viewer: ViewerService;
  /** Stops serving the port (set once the port is served). */
  stop: Unsubscribe;
  readonly transport: Transport;
  /** Foreground requests of this tab's webview (a page being asked for), for the yield policy. */
  foreground: number;
}

/** The host's answers to requests the worker made, by request id. */
interface Pending<T> { resolve(value: T): void }

/** Creates the session manager. */
export function createSessions(deps: SessionsDeps): SessionManager {
  const sessions = new Map<string, Session>();
  // Sessions being created: a close that arrives first must win (the tab was closed while its viewer booted)
  const opening = new Set<string>();
  const closedWhileOpening = new Set<string>();
  const reads = new Map<number, Pending<HostFileResult<Uint8Array>>>();
  const describes = new Map<number, Pending<HostFileResult<OpenedFile>>>();
  const watchers = new Map<number, () => void>();
  let nextRequest = 1;
  let nextWatch = 1;

  // Foreground load of the whole worker: indexing in one tab gives way to a page being rendered in another (plan VS1-02 step 6)
  const foregroundTotal = (): number => { let sum = 0; for (const s of sessions.values()) sum += s.foreground; return sum; };
  const yieldToHost = createYield(foregroundTotal, deps.wait);

  /** Requests the host answers: bytes, a description and a watch, each by token and for one session. */
  const requester: HostRequester = {
    read: (sessionId, token) => new Promise((resolve) => {
      // The id pairs the host's answer with this call; the answer carries bytes or a typed failure
      const requestId = nextRequest++;
      reads.set(requestId, { resolve });
      deps.host.send({ type: "read", requestId, sessionId, token });
    }),
    describe: (sessionId, token) => new Promise((resolve) => {
      const requestId = nextRequest++;
      describes.set(requestId, { resolve });
      deps.host.send({ type: "describe", requestId, sessionId, token });
    }),
    watch: (sessionId, token, listener) => {
      // The host reports changes by watch id until told to stop
      const watchId = nextWatch++;
      watchers.set(watchId, listener);
      deps.host.send({ type: "watch", watchId, sessionId, token });
      // Stopping removes the listener and tells the host to drop its watcher
      return () => {
        watchers.delete(watchId);
        deps.host.send({ type: "unwatch", watchId });
      };
    },
  };

  /** Opens a session: viewer, masked, served on the port, then the file is opened (its read goes through the host). */
  const openSession = async (sessionId: string, file: OpenedFile, port: unknown): Promise<void> => {
    // 1. A second open with the same id would leak the first viewer: refuse it
    if (sessions.has(sessionId) || opening.has(sessionId)) return;
    opening.add(sessionId);
    try {
      // 2. A viewer of its own over the shared engine, fonts and settings; clipboard and links go to the host
      const viewer = await createViewer({
        engine: deps.engine,
        files: new HostFileSource(sessionId, requester),
        store: deps.store,
        clock: deps.clock,
        clipboard: { writeText: async (text) => { deps.host.send({ type: "clipboard", sessionId, text }); } },
        launcher: { open: async (url: SafeUrl) => { deps.host.send({ type: "open-url", sessionId, url }); } },
        limits: deps.limits,
        // The host's bitmap cache is small: the UI keeps the pages on screen in its own cache (performance round 3, N-9)
        profile: "desktop",
        renderBudgetBytes: renderBudgetFor("desktop"),
        yieldToHost,
        platform: VSCODE_PLATFORM,
        fontPack: deps.fontPack,
        log: deps.log,
        ...(deps.newId ? { newId: deps.newId } : {}),
      });
      // 3. The tab may have been closed while the viewer booted: drop what was built
      if (closedWhileOpening.delete(sessionId)) { viewer.dispose(); return; }
      // 4. View preferences are shared: a change in one tab reaches every other tab's viewer (each keeps its own copy in memory)
      const shared = broadcastPreferences(viewer, () => [...sessions.values()].map((s) => s.viewer));
      // 5. The webview only ever sees tokens, never the host's ids
      const masked = maskViewer(shared);
      const transport = deps.transportFor(port);
      const session: Session = { viewer, transport, foreground: 0, stop: () => undefined };
      // The load callback keeps this one object's foreground count current, so the worker-wide sum sees it
      session.stop = serveViewer(masked.viewer, transport, { onLoad: (n) => { session.foreground = n; } });
      sessions.set(sessionId, session);
      // 6. Open the tab's file: a read or parse failure becomes core's failed-open state, shown by the webview
      void viewer.openFiles([file]).catch(() => undefined);
    } finally {
      opening.delete(sessionId);
    }
  };

  /** Closes a session: stop serving, close the transport, free the document and cancel pending dialogs. */
  const closeSession = (sessionId: string): void => {
    // A close that arrives while the viewer is still booting is remembered, so the open undoes itself
    if (opening.has(sessionId)) { closedWhileOpening.add(sessionId); return; }
    const session = sessions.get(sessionId);
    if (!session) return;
    sessions.delete(sessionId);
    session.stop();
    session.transport.close();
    // Closing documents also stops their watchers (which tells the host to unwatch)
    session.viewer.dispose();
  };

  /** "Search Open Documents": every session's viewer answers the query, and the answers are merged by core's fusion rule. */
  const searchAcross = async (query: string, limit: number): Promise<{ readonly hits: readonly SessionHit[]; readonly pending: number; readonly total: number }> => {
    // 1. Each tab's index is started (idempotent) and asked; a tab that fails to answer is left out, not fatal
    const answers = await Promise.all([...sessions.entries()].map(async ([sessionId, s]) => {
      await s.viewer.prepareSearch().catch(() => undefined);
      const response = await s.viewer.searchAll({ query, scope: { kind: "all" }, limit }).catch(() => undefined);
      return response ? { sessionId, response } : undefined;
    }));
    const ok = answers.filter((a): a is NonNullable<typeof a> => a !== undefined);
    // 2. The merge is core's; the tab of each hit is found from the response it came from
    const merged = mergeSearchResponses(ok.map((a) => a.response), limit);
    const owner = new Map<string, string>();
    for (const a of ok) for (const hit of a.response.hits) owner.set(`${hit.docId}\u0000${hit.id}`, a.sessionId);
    const hits: SessionHit[] = [];
    for (const hit of merged.hits) {
      const sessionId = owner.get(`${hit.docId}\u0000${hit.id}`);
      if (sessionId !== undefined) hits.push({ sessionId, hit });
    }
    return { hits, pending: merged.pending, total: merged.total };
  };

  return {
    handle(message) {
      switch (message.type) {
        case "session-open":
          // The open runs on its own; failures are the session's (a failed open is a state, not an exception here)
          void openSession(message.sessionId, message.file, message.port).catch((error: unknown) => {
            // The error's class name is loggable; its message might name a file, so it stays out of the log
            deps.log.error("session failed to start", { step: "session-open", errorKind: error instanceof Error ? error.name : "unknown" });
          });
          return;
        case "session-close":
          closeSession(message.sessionId);
          return;
        case "read-result":
          reads.get(message.requestId)?.resolve(message.result);
          reads.delete(message.requestId);
          return;
        case "describe-result":
          describes.get(message.requestId)?.resolve(message.result);
          describes.delete(message.requestId);
          return;
        case "watch-event":
          // A change and a deletion both raise core's notice; reloading a deleted file then fails with "not found"
          watchers.get(message.watchId)?.();
          return;
        case "release-memory":
          // Give back what can be rebuilt in every tab (a failure changes nothing visible)
          for (const s of sessions.values()) s.viewer.releaseMemory(message.level).catch(() => undefined);
          return;
        case "ping":
          deps.host.send({ type: "pong", seq: message.seq });
          return;
        case "search":
          // The answer carries the text of passages (document content): it goes to the host's picker only, never to a log
          void searchAcross(message.query, message.limit).then(
            (result) => { deps.host.send({ type: "search-result", requestId: message.requestId, ...result }); },
            () => { deps.host.send({ type: "search-result", requestId: message.requestId, hits: [], pending: 0, total: 0 }); },
          );
          return;
        case "e2e":
          // Only the worker's own entry point acts on this (and only in a test run); here it is ignored
          return;
        case "stats":
          deps.host.send({ type: "stats-result", requestId: message.requestId, stats: collectStats(deps, sessions) });
          return;
      }
    },
    get size() { return sessions.size; },
    dispose() {
      // Every tab's viewer is closed; answers still pending are dropped with the worker
      for (const id of [...sessions.keys()]) closeSession(id);
    },
  };
}

/** The sizes of the worker's caches and memory (end-to-end probes). */
function collectStats(deps: SessionsDeps, sessions: ReadonlyMap<string, Session>): EngineStats {
  // Render caches of every tab add up; picture bytes belong to the shared engine
  let renderBytes = 0;
  for (const s of sessions.values()) renderBytes += s.viewer.cacheStats().renderBytes;
  const m = deps.memory();
  return { renderBytes, pictureBytes: m.pictureBytes, rss: m.rss, heapUsed: m.heapUsed, arrayBuffers: m.arrayBuffers, sessions: sessions.size };
}

/**
 * Wraps a viewer so `updateView` also reaches the other sessions' viewers. Each `ViewerService` keeps its own copy of the settings
 * and writes the whole file, so without this a later write from one tab would undo a change made in another.
 */
export function broadcastPreferences(viewer: ViewerService, others: () => readonly ViewerApi[]): ViewerApi {
  // Every method delegates to the viewer, like the masked viewer does; only `updateView` fans out
  const wrapped: Record<string, unknown> = {};
  for (const name of Object.keys(METHODS)) {
    wrapped[name] = (...args: unknown[]): unknown => (viewer as unknown as Record<string, (...a: unknown[]) => unknown>)[name]?.(...args);
  }
  // The state stream and the snapshot are not in the method table (they are not calls over the wire): pass them straight through
  wrapped.snapshot = (): Promise<unknown> => viewer.snapshot();
  wrapped.onChange = (listener: Parameters<ViewerApi["onChange"]>[0]): Unsubscribe => viewer.onChange(listener);
  wrapped.updateView = async (patch: Parameters<ViewerApi["updateView"]>[0]): Promise<void> => {
    // 1. This tab first, then the others (a failure in one does not stop the rest)
    await viewer.updateView(patch);
    for (const other of others()) {
      if (other === (viewer as ViewerApi)) continue;
      await other.updateView(patch).catch(() => undefined);
    }
  };
  // Boundary cast: the table above has one function per ViewerApi method (the method table is `satisfies`-checked)
  return wrapped as unknown as ViewerApi;
}
