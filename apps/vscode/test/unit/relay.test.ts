import { describe, expect, it } from "vitest";
import { MAX_HELD_FRAMES, SessionRelay, type SessionPort, type WebviewEndpoint } from "../../src/host/engine/relay.js";
import type { FromWebview } from "../../src/shared/messages.js";

/** A webview that records what it was sent and lets the test post messages as the page. */
function fakeWebview() {
  // What the page posts to the host goes through these listeners, like onDidReceiveMessage
  const listeners = new Set<(m: unknown) => unknown>();
  const posted: unknown[] = [];
  // The webview records what the host posts to it
  const endpoint: WebviewEndpoint = {
    postMessage: (m) => { posted.push(m); return true; },
    onDidReceiveMessage: (l) => { listeners.add(l); return { dispose: () => { listeners.delete(l); } }; },
  };
  return { endpoint, posted, fromPage: (m: unknown) => { for (const l of [...listeners]) l(m); }, subscribers: () => listeners.size };
}

/** A worker port that records what is sent to it and lets the test post as the worker. */
function fakePort() {
  const listeners = new Set<(m: unknown) => void>();
  // The worker's port records what is posted to it and whether it was closed
  const sent: unknown[] = [];
  let closed = false;
  // `on` and `off` keep the relay's listener so the test can play the worker
  const port: SessionPort = {
    postMessage: (m) => { sent.push(m); },
    on: (_event, l) => { listeners.add(l); return port; },
    off: (_event, l) => { listeners.delete(l); return port; },
    close: () => { closed = true; },
  };
  return { port, sent, fromWorker: (m: unknown) => { for (const l of [...listeners]) l(m); }, isClosed: () => closed };
}

describe("session relay", () => {
  it("[F-VSC-01] frames pass through untouched in both directions, and anything else on the channel is ignored", () => {
    // Scenario: the page sends a request frame, a control message and a stranger; the worker answers
    const web = fakeWebview();
    const worker = fakePort();
    const controls: FromWebview[] = [];
    const relay = new SessionRelay(web.endpoint, (m) => controls.push(m));
    relay.connect(worker.port);
    web.fromPage({ control: "ready" });
    const request = { t: "req", id: 1, method: "snapshot", args: [] };
    web.fromPage(request);
    web.fromPage({ control: "kind", kind: "word" });
    web.fromPage({ whatever: true });
    web.fromPage({ control: "fullscreen", on: "no" });
    // The frame reached the worker as the same object (not decoded or rebuilt); the control reached the handler; the rest went nowhere
    // Expect: frames pass through untouched in both directions
    expect(worker.sent).toEqual([request]);
    expect(worker.sent[0]).toBe(request);
    expect(controls).toEqual([{ control: "kind", kind: "word" }]);
    const answer = { t: "res", id: 1, ok: true, value: { big: true } };
    worker.fromWorker(answer);
    worker.fromWorker({ control: "ready" });
    expect(web.posted).toEqual([answer]);
    expect(web.posted[0]).toBe(answer);
  });

  it("[F-VSC-01] frames wait for the page's ready message, then arrive in order; a page that says ready again loses nothing", () => {
    // Scenario: the worker pushes snapshots while the page's script is still loading
    const web = fakeWebview();
    const worker = fakePort();
    const relay = new SessionRelay(web.endpoint, () => undefined);
    relay.connect(worker.port);
    const frames = [1, 2, 3].map((revision) => ({ t: "evt", name: "snapshot", data: { revision } }));
    for (const f of frames) worker.fromWorker(f);
    relay.notify({ control: "theme", pin: "dark" });
    // Nothing is posted to a page that is not listening yet
    expect(web.posted).toEqual([]);
    web.fromPage({ control: "ready" });
    expect(web.posted).toEqual([...frames, { control: "theme", pin: "dark" }]);
    // A reloaded page says ready again: nothing is held, nothing repeats
    web.fromPage({ control: "ready" });
    expect(web.posted).toHaveLength(4);
  });

  it("[F-VSC-01] the held queue is bounded: the oldest go first", () => {
    // Scenario: a page that never becomes ready cannot make the host hold frames without end
    const web = fakeWebview();
    const worker = fakePort();
    new SessionRelay(web.endpoint, () => undefined).connect(worker.port);
    for (let i = 0; i < MAX_HELD_FRAMES + 10; i++) worker.fromWorker({ t: "evt", name: "snapshot", data: { i } });
    web.fromPage({ control: "ready" });
    // Expect: the held queue is bounded: the oldest go first
    expect(web.posted).toHaveLength(MAX_HELD_FRAMES);
    expect((web.posted[0] as { data: { i: number } }).data.i).toBe(10);
  });

  it("[F-VSC-06] counts requests in flight, clears them when the worker is gone, and reconnects to a new port", () => {
    // Scenario: two requests, one answered; the worker dies; a new worker serves the session
    const web = fakeWebview();
    const first = fakePort();
    const relay = new SessionRelay(web.endpoint, () => undefined);
    relay.connect(first.port);
    web.fromPage({ control: "ready" });
    web.fromPage({ t: "req", id: 1, method: "a", args: [] });
    web.fromPage({ t: "req", id: 2, method: "b", args: [] });
    // Expect: counts requests in flight
    expect(relay.inFlight).toBe(2);
    first.fromWorker({ t: "res", id: 1, ok: true, value: 1 });
    expect(relay.inFlight).toBe(1);
    relay.disconnect();
    expect(relay.inFlight).toBe(0);
    expect(first.isClosed()).toBe(true);
    // A frame from the page while no worker serves it goes nowhere (and does not throw)
    web.fromPage({ t: "req", id: 3, method: "c", args: [] });
    const second = fakePort();
    relay.connect(second.port);
    web.fromPage({ t: "req", id: 4, method: "d", args: [] });
    expect(second.sent).toHaveLength(1);
  });

  it("dispose stops listening to the page and closes the port", () => {
    // Scenario: the tab closed
    const web = fakeWebview();
    const worker = fakePort();
    const relay = new SessionRelay(web.endpoint, () => undefined);
    relay.connect(worker.port);
    relay.dispose();
    // Expect: dispose stops listening to the page
    expect(web.subscribers()).toBe(0);
    expect(worker.isClosed()).toBe(true);
  });
});
