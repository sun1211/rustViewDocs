import { describe, expect, it } from "vitest";
import { silentLog } from "@viewdocs/core/log";
import { EngineSupervisor, type ChannelLike, type ConnectReason, type EngineConfig, type SessionBinding, type WorkerLike } from "../../src/host/engine/engine-supervisor.js";
import type { SessionPort } from "../../src/host/engine/relay.js";
import { FileGateway } from "../../src/host/files/file-gateway.js";
import type { FromWorker, ToWorker } from "../../src/shared/messages.js";
import { Uri } from "vscode";

/** A worker the tests drive: it records what the host sends and lets the test emit messages, errors and an exit. */
class FakeWorker implements WorkerLike {
  readonly posted: { message: ToWorker; transfer: readonly unknown[] | undefined }[] = [];
  terminated = 0;
  private readonly handlers: { message: ((v: unknown) => void)[]; error: ((e: unknown) => void)[]; exit: ((c: number) => void)[] } = { message: [], error: [], exit: [] };
  postMessage(value: unknown, transfer?: readonly unknown[]): void { this.posted.push({ message: value as ToWorker, transfer }); }
  on(event: "message" | "error" | "exit", listener: never): unknown {
    (this.handlers[event] as unknown[]).push(listener);
    return this;
  }
  async terminate(): Promise<number> { this.terminated++; return 1; }
  /** Test control: the worker sends a message. */
  emit(message: FromWorker): void { for (const h of this.handlers.message) h(message); }
  /** Test control: the thread ends by itself. */
  crash(code = 1): void { for (const h of this.handlers.error) h({ code: "ERR_WORKER_OUT_OF_MEMORY" }); for (const h of this.handlers.exit) h(code); }
  sent<T extends ToWorker["type"]>(type: T): Extract<ToWorker, { type: T }>[] { return this.posted.map((p) => p.message).filter((m): m is Extract<ToWorker, { type: T }> => m.type === type); }
}

/** A manual clock with timers, shared by the supervisor and the watchdog. */
class Clock {
  now = 1_000_000;
  private id = 1;
  private readonly timers = new Map<number, { at: number; run: () => void; every?: number }>();
  setTimeout = (run: () => void, ms: number): unknown => { const id = this.id++; this.timers.set(id, { at: this.now + ms, run }); return id; };
  clearTimeout = (h: unknown): void => { this.timers.delete(h as number); };
  setInterval = (run: () => void, ms: number): unknown => { const id = this.id++; this.timers.set(id, { at: this.now + ms, run, every: ms }); return id; };
  clearInterval = (h: unknown): void => { this.timers.delete(h as number); };
  advance(ms: number): void {
    const end = this.now + ms;
    // Run everything that is due, oldest first, moving the clock to each timer's moment
    for (;;) {
      const due = [...this.timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      const [id, t] = due;
      this.now = t.at;
      // An interval fires again later; a timeout is gone once it fired
      if (t.every !== undefined) t.at += t.every; else this.timers.delete(id);
      t.run();
    }
    this.now = end;
  }
}

/** A supervisor over fake workers, channels and a clock, plus bindings that record how they were told about the worker. */
function setup(config: Partial<EngineConfig> = {}, inFlight: () => number = () => 0) {
  const clock = new Clock();
  // Every worker the supervisor starts is kept, with the heap cap it was started with
  const workers: FakeWorker[] = [];
  const launches: number[] = [];
  // A gateway over a tiny file system: any token of a registered session reads three bytes
  const gateway = new FileGateway({ fs: { stat: async () => ({ size: 3, type: 1 }), readFile: async () => new Uint8Array([1, 2, 3]) }, createWatch: () => ({ dispose: () => undefined }), hardLimitBytes: 1000, newToken: () => "t" });
  const clipboard: string[] = [];
  const urls: string[] = [];
  const logged: unknown[] = [];
  // The supervisor over fake workers, channels and clock; its outputs are recorded
  const supervisor = new EngineSupervisor({
    createWorker: (launch) => { launches.push(launch.resourceLimitsMb); const w = new FakeWorker(); workers.push(w); return w; },
    createChannel: (): ChannelLike => ({ port1: { postMessage: () => undefined, on: () => undefined, off: () => undefined, close: () => undefined } as SessionPort, port2: { port: 2 } }),
    config: () => ({ memoryLimitMb: 3072, idleStopSeconds: 300, hangTimeoutSeconds: 30, ...config }),
    files: gateway, log: silentLog, writeLog: (e) => logged.push(e),
    onClipboard: (_s, text) => clipboard.push(text), onOpenUrl: (_s, url) => urls.push(url),
    inFlight, now: () => clock.now, setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout, setInterval: clock.setInterval, clearInterval: clock.clearInterval,
  });
  /** A binding that records every connect and every "gone" notice. */
  const binding = (id: string): SessionBinding & { readonly events: string[] } => {
    const events: string[] = [];
    return { sessionId: id, file: { id: `tok-${id}`, name: `${id}.docx`, size: 3 }, events, onConnect: (_p: SessionPort, reason: ConnectReason) => { events.push(`connect:${reason}`); }, onEngineGone: (status) => { events.push(`gone:${status}`); } };
  };
  gateway.register("a", Uri.file("/x/a.docx"));
  return { supervisor, clock, workers, launches, binding, clipboard, urls, logged, gateway };
}

describe("engine supervisor", () => {
  it("[F-VSC-04] starts no worker until the first session, starts it with the heap cap, and opens the session with a transferred port", () => {
    // Scenario: construct (nothing runs), then attach a tab
    const t = setup({ memoryLimitMb: 2048 });
    expect(t.workers).toHaveLength(0);
    expect(t.supervisor.status).toBe("idle");
    const a = t.binding("a");
    t.supervisor.attach(a);
    expect(t.workers).toHaveLength(1);
    expect(t.launches).toEqual([2048]);
    expect(t.supervisor.status).toBe("running");
    const open = t.workers[0]?.posted[0];
    expect(open?.message).toMatchObject({ type: "session-open", sessionId: "a", file: { id: "tok-a", name: "a.docx", size: 3 } });
    // The port travels in the transfer list (a copy would be a different port)
    expect(open?.transfer).toEqual([{ port: 2 }]);
    expect(a.events).toEqual(["connect:start"]);
    // A second tab reuses the worker
    t.supervisor.attach(t.binding("b"));
    expect(t.workers).toHaveLength(1);
  });

  it("[F-VSC-04] stops the worker after the idle time with no session, and a new open starts a fresh one", () => {
    // Scenario: the last tab closes; five minutes pass; another tab opens
    const t = setup({ idleStopSeconds: 300 });
    t.supervisor.attach(t.binding("a"));
    t.supervisor.detach("a");
    t.clock.advance(299_000);
    expect(t.workers[0]?.terminated).toBe(0);
    t.clock.advance(2_000);
    expect(t.workers[0]?.terminated).toBe(1);
    expect(t.supervisor.status).toBe("idle");
    // An idle stop is not a crash: no restart follows
    t.clock.advance(60_000);
    expect(t.workers).toHaveLength(1);
    t.supervisor.attach(t.binding("b"));
    expect(t.workers).toHaveLength(2);
  });

  it("[F-VSC-04] a session that opens before the idle time ends keeps the worker, and 0 means never stop", () => {
    // Scenario: close, reopen at once; and the 'never' setting
    const t = setup({ idleStopSeconds: 60 });
    t.supervisor.attach(t.binding("a"));
    t.supervisor.detach("a");
    t.clock.advance(30_000);
    t.supervisor.attach(t.binding("b"));
    t.clock.advance(120_000);
    // Expect: a session that opens before the idle time ends keeps the worker
    expect(t.workers[0]?.terminated).toBe(0);
    const never = setup({ idleStopSeconds: 0 });
    never.supervisor.attach(never.binding("a"));
    never.supervisor.detach("a");
    never.clock.advance(10_000_000);
    expect(never.workers[0]?.terminated).toBe(0);
  });

  it("[F-VSC-05] a crash restarts the worker after the back-off and reopens every open tab, which are told in between", () => {
    // Scenario: two tabs; the worker dies once
    const t = setup();
    const a = t.binding("a");
    const b = t.binding("b");
    t.supervisor.attach(a);
    t.supervisor.attach(b);
    t.workers[0]?.crash();
    // The tabs hear it at once, and nothing is running until the restart timer fires
    expect(a.events).toEqual(["connect:start", "gone:restarting"]);
    expect(t.supervisor.status).toBe("idle");
    t.clock.advance(1);
    expect(t.workers).toHaveLength(2);
    expect(a.events).toEqual(["connect:start", "gone:restarting", "connect:restart"]);
    expect(b.events).toEqual(["connect:start", "gone:restarting", "connect:restart"]);
    const reopened = t.workers[1]?.sent("session-open").map((m) => m.sessionId);
    expect(reopened).toEqual(["a", "b"]);
    expect(t.supervisor.status).toBe("running");
  });

  it("[F-VSC-05] a crash loop stops with a Restart: the fourth exit within a minute gives up, and Restart starts again", () => {
    // Scenario: four crashes in a row, then the user presses Restart
    const t = setup();
    const a = t.binding("a");
    t.supervisor.attach(a);
    for (let i = 0; i < 3; i++) { t.workers[i]?.crash(); t.clock.advance(3_000); }
    expect(t.workers).toHaveLength(4);
    t.workers[3]?.crash();
    expect(t.supervisor.status).toBe("stopped");
    expect(a.events.at(-1)).toBe("gone:stopped");
    t.clock.advance(60_000);
    expect(t.workers).toHaveLength(4);
    // A tab that opens now is told at once
    const late = t.binding("late");
    t.supervisor.attach(late);
    expect(late.events).toEqual(["gone:stopped"]);
    // "Restart engine": a clean slate and a new worker serving every attached tab
    t.supervisor.restart();
    expect(t.supervisor.status).toBe("running");
    expect(t.workers).toHaveLength(5);
    expect(a.events.at(-1)).toBe("connect:restart");
  });

  it("[F-VSC-05] a crash with no tab open starts nothing; the next open starts a worker", () => {
    // Scenario: the last tab closed and the idle timer was pending when the worker died
    const t = setup();
    t.supervisor.attach(t.binding("a"));
    t.supervisor.detach("a");
    t.workers[0]?.crash();
    t.clock.advance(10_000);
    // Expect: a crash with no tab open starts nothing; the next open starts a worker
    expect(t.workers).toHaveLength(1);
    expect(t.supervisor.status).toBe("idle");
    t.supervisor.attach(t.binding("b"));
    expect(t.workers).toHaveLength(2);
  });

  it("[F-VSC-06] a hung worker is terminated by the watchdog and handled as a crash, so the tab recovers and VS Code stays responsive", () => {
    // Scenario: a request in flight and the worker never answers a ping
    let waiting = 0;
    const t = setup({ hangTimeoutSeconds: 30 }, () => waiting);
    const a = t.binding("a");
    t.supervisor.attach(a);
    waiting = 1;
    t.clock.advance(5_000);
    expect(t.workers[0]?.sent("ping").length).toBeGreaterThan(0);
    t.clock.advance(40_000);
    expect(t.workers[0]?.terminated).toBe(1);
    expect(a.events).toContain("gone:restarting");
    t.clock.advance(1);
    expect(t.workers).toHaveLength(2);
    expect(a.events.at(-1)).toBe("connect:restart");
    // A late exit event of the terminated worker is noise
    t.workers[0]?.crash();
    expect(t.workers).toHaveLength(2);
  });

  it("[F-VSC-06] a worker that answers its pings is left alone", () => {
    // Scenario: the same request, but every ping is answered
    let waiting = 1;
    const t = setup({ hangTimeoutSeconds: 30 }, () => waiting);
    t.supervisor.attach(t.binding("a"));
    for (let i = 0; i < 20; i++) {
      t.clock.advance(5_000);
      for (const ping of t.workers[0]?.sent("ping") ?? []) t.workers[0]?.emit({ type: "pong", seq: ping.seq });
    }
    waiting = 0;
    // Expect: a worker that answers its pings is left alone
    expect(t.workers[0]?.terminated).toBe(0);
  });

  it("[F-VSC-07] answers the worker's read, describe and watch requests through the gateway, only for the session that asked", async () => {
    // Scenario: the worker asks for bytes by token; the host answers with the bytes in the transfer list, for the right worker
    const t = setup();
    t.supervisor.attach(t.binding("a"));
    const worker = t.workers[0];
    worker?.emit({ type: "read", requestId: 5, sessionId: "a", token: "t" });
    worker?.emit({ type: "describe", requestId: 6, sessionId: "a", token: "t" });
    // A token of another session gets a typed failure, never bytes
    worker?.emit({ type: "read", requestId: 7, sessionId: "other", token: "t" });
    await new Promise((r) => setTimeout(r, 10));
    const results = worker?.sent("read-result") ?? [];
    expect(results.find((r) => r.requestId === 5)?.result).toMatchObject({ ok: true });
    expect(results.find((r) => r.requestId === 7)?.result).toEqual({ ok: false, error: "not-found" });
    expect(worker?.sent("describe-result")[0]?.result).toMatchObject({ ok: true, value: { size: 3 } });
    // The bytes were moved, not copied
    expect(worker?.posted.find((p) => p.message.type === "read-result" && (p.message as { requestId: number }).requestId === 5)?.transfer).toHaveLength(1);
  });

  it("[F-VSC-18] clipboard text and links the worker sends are handed to the host's handlers, and logs to the sink", () => {
    // Scenario: a copy, a link and a log line
    const t = setup();
    t.supervisor.attach(t.binding("a"));
    t.workers[0]?.emit({ type: "clipboard", sessionId: "a", text: "copied words" });
    t.workers[0]?.emit({ type: "open-url", sessionId: "a", url: "https://example.com/" });
    t.workers[0]?.emit({ type: "log", entry: { level: "info", scope: "engine", message: "hello", context: {}, time: 1 } });
    // Expect: clipboard text
    expect(t.clipboard).toEqual(["copied words"]);
    expect(t.urls).toEqual(["https://example.com/"]);
    expect(t.logged).toHaveLength(1);
  });

  it("[F-VSC-19] a setting change stops an unused worker so the next start uses it, and leaves a worker with tabs running", () => {
    // Scenario: configuration changed with a tab open, then with none
    const t = setup();
    t.supervisor.attach(t.binding("a"));
    t.supervisor.applyConfiguration();
    // Expect: a setting change stops an unused worker so the next start uses it
    expect(t.workers[0]?.terminated).toBe(0);
    t.supervisor.detach("a");
    t.supervisor.applyConfiguration();
    expect(t.workers[0]?.terminated).toBe(1);
  });

  it("releases memory on request, answers searches, and ends everything on dispose without a restart", async () => {
    // Scenario: the housekeeping calls, then dispose
    const t = setup();
    t.supervisor.releaseMemory("background");
    t.supervisor.attach(t.binding("a"));
    t.supervisor.releaseMemory("suspend");
    // Expect: releases memory on request
    expect(t.workers[0]?.sent("release-memory")).toEqual([{ type: "release-memory", level: "suspend" }]);
    const searching = t.supervisor.search("torque", 5);
    const asked = t.workers[0]?.sent("search")[0];
    expect(asked).toMatchObject({ query: "torque", limit: 5 });
    t.workers[0]?.emit({ type: "search-result", requestId: asked?.requestId ?? -1, hits: [], pending: 1, total: 0 });
    await expect(searching).resolves.toEqual({ hits: [], pending: 1, total: 0 });
    t.supervisor.dispose();
    expect(t.workers[0]?.terminated).toBe(1);
    t.clock.advance(100_000);
    expect(t.workers).toHaveLength(1);
  });
});
