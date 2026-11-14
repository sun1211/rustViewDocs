// The supervisor of the engine worker (plan VS1-03, D2): starts it on the first open, keeps one worker per window, answers its file
// requests through the gateway, restarts it after a crash (with the ported back-off policy), terminates it when the watchdog sees a
// hang, and stops it after an idle time. It holds sessions by binding; the editor provider owns the webviews and relays.
import type { LogEntry, OpenedFile } from "@viewdocs/core/interfaces";
import type { Log } from "@viewdocs/core/log";
import type { FromWorker, EngineStats, SessionHit, ToWorker } from "../../shared/messages.js";
import type { FileGateway } from "../files/file-gateway.js";
import { nextRestart } from "./restart-policy.js";
import type { SessionPort } from "./relay.js";
import { Watchdog } from "./watchdog.js";

/** The part of a `worker_threads` Worker the supervisor uses. */
export interface WorkerLike {
  postMessage(value: unknown, transfer?: readonly unknown[]): void;
  on(event: "message", listener: (value: unknown) => void): unknown;
  on(event: "error", listener: (error: unknown) => void): unknown;
  on(event: "exit", listener: (code: number) => void): unknown;
  /** Ends the thread at once (a hung thread cannot end itself). */
  terminate(): PromiseLike<unknown>;
}

/** The two ends of a message channel: the host keeps `port1`, the worker gets `port2` (transferred). */
export interface ChannelLike {
  readonly port1: SessionPort;
  readonly port2: unknown;
}

/** The settings the supervisor reads (live: each use reads the current value). */
export interface EngineConfig {
  /** Heap cap of the worker (MB). */
  readonly memoryLimitMb: number;
  /** Seconds without a session before the worker stops (0: never). */
  readonly idleStopSeconds: number;
  /** Seconds of silence from a worker with requests in flight before it is terminated. */
  readonly hangTimeoutSeconds: number;
}

/** What the worker is given at start. */
export interface WorkerLaunch {
  readonly resourceLimitsMb: number;
}

/** Everything the supervisor needs from its surroundings. */
export interface SupervisorDeps {
  readonly createWorker: (launch: WorkerLaunch) => WorkerLike;
  readonly createChannel: () => ChannelLike;
  readonly config: () => EngineConfig;
  readonly files: FileGateway;
  readonly log: Log;
  /** Where the worker's log entries go. */
  readonly writeLog: (entry: LogEntry) => void;
  readonly onClipboard: (sessionId: string, text: string) => void;
  readonly onOpenUrl: (sessionId: string, url: string) => void;
  /** Requests waiting for the worker, over all sessions (the relays count them). */
  readonly inFlight: () => number;
  readonly now: () => number;
  readonly setTimeout: (run: () => void, ms: number) => unknown;
  readonly clearTimeout: (handle: unknown) => void;
  readonly setInterval: (run: () => void, ms: number) => unknown;
  readonly clearInterval: (handle: unknown) => void;
  readonly pingIntervalMs?: number;
}

/** Why a session's port is (re)connected. */
export type ConnectReason = "start" | "restart";

/** One editor tab's side of a session: the file, and how it hears about the worker. */
export interface SessionBinding {
  readonly sessionId: string;
  /** The file as the worker sees it: a token, the file name and the size at open time. */
  readonly file: OpenedFile;
  /** The worker serves this session on `port` (host end). `restart` means an earlier worker died. */
  onConnect(port: SessionPort, reason: ConnectReason): void;
  /** The worker is gone (`restarting`: a new one follows; `stopped`: the supervisor gave up until the user restarts it). */
  onEngineGone(status: "restarting" | "stopped"): void;
}

/** The state of the supervisor: no worker, a worker, or given up. */
export type EngineState = "idle" | "running" | "stopped";

/** The bytes a message may transfer without detaching a larger shared buffer (a pooled buffer is copied first). */
function transferableBytes(bytes: Uint8Array): { readonly bytes: Uint8Array; readonly transfer: readonly unknown[] } {
  // A view on part of a bigger buffer would detach the rest for other users: copy it, then move the copy
  if (bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength) return { bytes, transfer: [bytes.buffer] };
  const copy = bytes.slice();
  return { bytes: copy, transfer: [copy.buffer] };
}

/** The merged answer of a cross-tab search. */
export interface SearchOutcome {
  readonly hits: readonly SessionHit[];
  /** Documents whose index is not finished yet (the picker says so). */
  readonly pending: number;
  readonly total: number;
}

/** Keeps the engine worker alive for as long as there are sessions. */
export class EngineSupervisor {
  private worker: WorkerLike | undefined;
  private state: EngineState = "idle";
  private readonly sessions = new Map<string, SessionBinding>();
  private readonly expectedExit = new WeakSet<WorkerLike>();
  private readonly exits: number[] = [];
  private restartTimer: unknown;
  private idleTimer: unknown;
  private disposed = false;
  private nextStats = 1;
  private readonly statsWaiters = new Map<number, (stats: EngineStats) => void>();
  private readonly searchWaiters = new Map<number, (result: SearchOutcome) => void>();
  private readonly listeners = new Set<(state: EngineState) => void>();
  private readonly watchdog: Watchdog;
  /** When the current worker was spawned, and how long it took to report `ready` (undefined until it does). */
  private spawnedAt = 0;
  private bootMs: number | undefined;

  constructor(private readonly deps: SupervisorDeps) {
    // The watchdog reads the live setting on each tick and ends the worker the way a crash does (so the restart policy decides)
    this.watchdog = new Watchdog({
      inFlight: deps.inFlight,
      ping: (seq) => { this.worker?.postMessage({ type: "ping", seq } satisfies ToWorker); },
      onHang: () => { this.terminateHungWorker(); },
      hangTimeoutMs: () => deps.config().hangTimeoutSeconds * 1000,
      now: deps.now, setInterval: deps.setInterval, clearInterval: deps.clearInterval,
      // The ping interval is passed only when a test sets it; the default is five seconds
      ...(deps.pingIntervalMs !== undefined ? { pingIntervalMs: deps.pingIntervalMs } : {}),
    });
  }

  /** The current state. */
  get status(): EngineState {
    return this.state;
  }

  /** Milliseconds the current worker took from spawn to `ready` (engine, fonts and session manager built); `undefined` while it boots or when none runs. */
  get lastBootMs(): number | undefined {
    return this.bootMs;
  }

  /** Number of sessions attached. */
  get sessionCount(): number {
    return this.sessions.size;
  }

  /** Subscribes to state changes; returns how to stop. */
  onDidChangeStatus(listener: (state: EngineState) => void): { dispose(): void } {
    this.listeners.add(listener);
    return { dispose: () => { this.listeners.delete(listener); } };
  }

  /** Attaches a session: the worker starts now if it is not running, and opens the session. */
  attach(binding: SessionBinding): void {
    // 1. A new session cancels the idle stop
    this.cancelIdle();
    this.sessions.set(binding.sessionId, binding);
    // 2. Given up on: the tab is told at once and shows the Restart button
    if (this.state === "stopped") { binding.onEngineGone("stopped"); return; }
    // 3. A restart is pending: this session joins it
    if (this.restartTimer !== undefined) { binding.onEngineGone("restarting"); return; }
    // 4. Lazy start on the first session, then open this one
    const worker = this.worker ?? this.startWorker();
    this.openOn(worker, binding, "start");
  }

  /** Detaches a session: the worker closes it, the gateway forgets its tokens, and an unused worker stops after the idle time. */
  detach(sessionId: string): void {
    if (!this.sessions.delete(sessionId)) return;
    this.worker?.postMessage({ type: "session-close", sessionId } satisfies ToWorker);
    // The gateway forgets this tab's tokens and stops its watchers
    this.deps.files.release(sessionId);
    // With no tab left, a pending restart is pointless and the idle stop starts counting
    if (this.sessions.size === 0) {
      this.cancelRestart();
      this.scheduleIdle();
    }
  }

  /** The user's "Restart engine": forget the crash history and start again for the sessions that are open. */
  restart(): void {
    // 1. A clean slate: the user decided to try again
    this.exits.length = 0;
    this.cancelRestart();
    if (this.state === "stopped") this.setState("idle");
    if (this.sessions.size === 0) return;
    // 2. Replace a running worker (the user may press it for a stuck one), then reopen every session
    if (this.worker) this.endWorker("expected");
    const worker = this.startWorker();
    for (const binding of this.sessions.values()) this.openOn(worker, binding, "restart");
  }

  /** A setting that is applied at the next start changed: with no session open a running worker is stopped so the next open uses it. */
  applyConfiguration(): void {
    // With sessions open the worker keeps running (its limit applies at its next start); idle, it can simply stop now
    if (this.sessions.size === 0 && this.worker) this.endWorker("expected");
  }

  /** End-to-end runs only: breaks the worker on purpose (the worker ignores it unless it was started for a test). */
  breakWorker(action: "exit" | "hang" | "oom"): void {
    this.worker?.postMessage({ type: "e2e", action } satisfies ToWorker);
  }

  /** Asks the worker to give back memory (nothing to do while it is not running). */
  releaseMemory(level: "background" | "suspend"): void {
    this.worker?.postMessage({ type: "release-memory", level } satisfies ToWorker);
  }

  /** "Search Open Documents": asks every session in the worker and returns the merged hits (empty without a worker). */
  search(query: string, limit: number): Promise<SearchOutcome> {
    // No worker means no sessions to search: the answer is empty at once
    const worker = this.worker;
    if (!worker) return Promise.resolve({ hits: [], pending: 0, total: 0 });
    // The answer arrives as a `search-result` message, matched by its request id
    return new Promise((resolve) => {
      const requestId = this.nextStats++;
      this.searchWaiters.set(requestId, resolve);
      worker.postMessage({ type: "search", requestId, query, limit } satisfies ToWorker);
    });
  }

  /** End-to-end probes: the worker's cache and memory sizes (`undefined` when no worker runs). */
  stats(): Promise<EngineStats | undefined> {
    // No worker, no statistics
    const worker = this.worker;
    if (!worker) return Promise.resolve(undefined);
    // The answer arrives as a `stats-result` message, matched by its request id
    return new Promise((resolve) => {
      const requestId = this.nextStats++;
      this.statsWaiters.set(requestId, resolve);
      worker.postMessage({ type: "stats", requestId } satisfies ToWorker);
    });
  }

  /** Ends everything: the worker is terminated and no restart follows. */
  dispose(): void {
    this.disposed = true;
    // Timers first, so nothing fires into a supervisor that is going away
    this.cancelIdle();
    this.cancelRestart();
    this.watchdog.stop();
    // The worker is ended on purpose: the disposed flag keeps this from being counted as a crash
    if (this.worker) this.endWorker("expected");
    this.sessions.clear();
    this.listeners.clear();
  }

  /** Starts a worker with the current settings and wires its events. */
  private startWorker(): WorkerLike {
    // 1. Heap cap from the setting: a runaway document ends this worker with ERR_WORKER_OUT_OF_MEMORY, not VS Code
    this.spawnedAt = this.deps.now();
    this.bootMs = undefined;
    const worker = this.deps.createWorker({ resourceLimitsMb: this.deps.config().memoryLimitMb });
    this.worker = worker;
    // 2. Messages, errors and the end; every handler ignores a worker that has been replaced
    worker.on("message", (value) => { if (this.worker === worker) this.fromWorker(worker, value as FromWorker); });
    worker.on("error", (error) => {
      // The error code is loggable (ERR_WORKER_OUT_OF_MEMORY); the message may name a path, so it is not
      const code = typeof error === "object" && Boolean(error) ? String((error as { code?: unknown }).code ?? "unknown") : "unknown";
      this.deps.log.warn("engine worker error", { errorKind: code });
    });
    worker.on("exit", () => { this.workerEnded(worker); });
    this.watchdog.start();
    this.setState("running");
    return worker;
  }

  /** Opens a session on a worker: a fresh channel, one end transferred, the other given to the tab's relay. */
  private openOn(worker: WorkerLike, binding: SessionBinding, reason: ConnectReason): void {
    const { port1, port2 } = this.deps.createChannel();
    worker.postMessage({ type: "session-open", sessionId: binding.sessionId, file: binding.file, port: port2 } satisfies ToWorker, [port2]);
    binding.onConnect(port1, reason);
  }

  /** A message from the worker. */
  private fromWorker(worker: WorkerLike, message: FromWorker): void {
    switch (message.type) {
      // Messages queue until the worker listens, so readiness changes nothing for the host; the boot time is kept for the performance probe
      case "ready":
        this.bootMs = this.deps.now() - this.spawnedAt;
        return;
      case "read": {
        // The gateway reads through VS Code's file system; the answer goes to the worker that asked, if it is still the current one
        void this.deps.files.read(message.sessionId, message.token).then((result) => {
          // A restart replaced the worker meanwhile: its answer has nowhere to go
          if (this.worker !== worker) return;
          if (!result.ok) { worker.postMessage({ type: "read-result", requestId: message.requestId, result } satisfies ToWorker); return; }
          const { bytes, transfer } = transferableBytes(result.value);
          worker.postMessage({ type: "read-result", requestId: message.requestId, result: { ok: true, value: bytes } } satisfies ToWorker, transfer);
        });
        return;
      }
      case "describe": {
        const name = this.sessions.get(message.sessionId)?.file.name ?? "";
        void this.deps.files.describe(message.sessionId, message.token, name).then((result) => {
          if (this.worker !== worker) return;
          worker.postMessage({ type: "describe-result", requestId: message.requestId, result } satisfies ToWorker);
        });
        return;
      }
      case "watch":
        // Events from the workspace watcher go back to this worker (if it is still the current one)
        this.deps.files.watch(message.sessionId, message.token, message.watchId, (watchId, kind) => {
          if (this.worker === worker) worker.postMessage({ type: "watch-event", watchId, kind } satisfies ToWorker);
        });
        return;
      case "unwatch":
        this.deps.files.unwatch(message.watchId);
        return;
      case "clipboard":
        // The selection the user copied; the host's handler puts it on the clipboard
        this.deps.onClipboard(message.sessionId, message.text);
        return;
      case "open-url":
        this.deps.onOpenUrl(message.sessionId, message.url);
        return;
      case "log":
        this.deps.writeLog(message.entry);
        return;
      case "pong":
        // An answer to a ping: the worker is alive, however long its request takes
        this.watchdog.pong();
        return;
      case "stats-result":
        this.statsWaiters.get(message.requestId)?.(message.stats);
        this.statsWaiters.delete(message.requestId);
        return;
      case "search-result":
        this.searchWaiters.get(message.requestId)?.({ hits: message.hits, pending: message.pending, total: message.total });
        this.searchWaiters.delete(message.requestId);
        return;
    }
  }

  /** The watchdog saw no answer: end the worker as a crash, so the restart policy decides what follows. */
  private terminateHungWorker(): void {
    const worker = this.worker;
    if (!worker) return;
    // Logged without any file name: the output channel is shared with the user
    this.deps.log.warn("engine worker did not answer; terminating it", { step: "watchdog" });
    this.endWorker("hang");
  }

  /** Ends the current worker on purpose: `expected` (idle stop, restart, dispose) or `hang` (handled as a crash). */
  private endWorker(why: "expected" | "hang"): void {
    const worker = this.worker;
    if (!worker) return;
    if (why === "expected") this.expectedExit.add(worker);
    void worker.terminate();
    // The exit event may come late; the state is settled now so nothing is sent to a dying worker
    this.workerEnded(worker);
  }

  /** The worker's thread ended (an exit event, or `endWorker`). */
  private workerEnded(worker: WorkerLike): void {
    // 1. Only the current worker counts; a replaced one's exit event is noise
    if (this.worker !== worker) return;
    this.worker = undefined;
    this.watchdog.stop();
    for (const resolve of this.statsWaiters.values()) resolve({ renderBytes: 0, pictureBytes: 0, rss: 0, heapUsed: 0, arrayBuffers: 0, sessions: 0 });
    this.statsWaiters.clear();
    for (const resolve of this.searchWaiters.values()) resolve({ hits: [], pending: 0, total: 0 });
    this.searchWaiters.clear();
    // 2. On purpose (idle stop, restart, dispose): back to idle, no restart decision
    if (this.expectedExit.has(worker) || this.disposed) { this.setState("idle"); return; }
    // 3. Unexpected: the restart policy decides; every tab is told so its webview can show the state
    this.handleCrash();
  }

  /** An unexpected end: restart with back-off for the open sessions, or give up after a crash loop. */
  private handleCrash(): void {
    const now = this.deps.now();
    const decision = nextRestart(this.exits, now);
    this.exits.push(now);
    this.deps.log.warn("engine worker ended unexpectedly", { count: this.exits.length, step: decision.restart ? "restart" : "give-up" });
    // 1. Tabs stop sending frames to the dead worker at once
    for (const binding of this.sessions.values()) binding.onEngineGone(decision.restart ? "restarting" : "stopped");
    // 2. A crash loop: stay down until the user restarts it
    if (!decision.restart) { this.setState("stopped"); return; }
    // 3. No tab to serve: nothing to restart now, the next open starts a worker
    this.setState("idle");
    if (this.sessions.size === 0) return;
    // 4. Restart after the back-off; the sessions that are still attached reopen their documents
    this.restartTimer = this.deps.setTimeout(() => {
      this.restartTimer = undefined;
      // Every tab may have closed during the back-off: then there is nothing to restart
      if (this.disposed || this.sessions.size === 0) return;
      const worker = this.startWorker();
      for (const binding of this.sessions.values()) this.openOn(worker, binding, "restart");
    }, decision.delayMs);
  }

  /** Starts the idle countdown after the last session closed. */
  private scheduleIdle(): void {
    const seconds = this.deps.config().idleStopSeconds;
    // 0 means never stop; no worker means nothing to stop
    if (seconds <= 0 || !this.worker) return;
    this.cancelIdle();
    this.idleTimer = this.deps.setTimeout(() => {
      this.idleTimer = undefined;
      // A session may have opened in the meantime (attach cancels this timer, this is only a guard)
      if (this.sessions.size === 0 && this.worker) this.endWorker("expected");
    }, seconds * 1000);
  }

  private cancelIdle(): void {
    if (this.idleTimer !== undefined) this.deps.clearTimeout(this.idleTimer);
    this.idleTimer = undefined;
  }

  private cancelRestart(): void {
    if (this.restartTimer !== undefined) this.deps.clearTimeout(this.restartTimer);
    this.restartTimer = undefined;
  }

  private setState(state: EngineState): void {
    if (this.state === state) return;
    this.state = state;
    for (const listener of [...this.listeners]) listener(state);
  }
}
