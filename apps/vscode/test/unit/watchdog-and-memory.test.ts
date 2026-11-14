import { describe, expect, it } from "vitest";
import { BLUR_RELEASE_MS, HIDDEN_SUSPEND_MS, MemoryPolicy } from "../../src/host/engine/memory-policy.js";
import { PING_INTERVAL_MS, Watchdog } from "../../src/host/engine/watchdog.js";

/** A clock the tests move by hand: timers and intervals fire when `advance` passes them. */
class ManualClock {
  now = 0;
  private nextId = 1;
  private readonly timers = new Map<number, { at: number; run: () => void; every?: number }>();
  setTimeout = (run: () => void, ms: number): unknown => { const id = this.nextId++; this.timers.set(id, { at: this.now + ms, run }); return id; };
  clearTimeout = (id: unknown): void => { this.timers.delete(id as number); };
  setInterval = (run: () => void, ms: number): unknown => { const id = this.nextId++; this.timers.set(id, { at: this.now + ms, run, every: ms }); return id; };
  clearInterval = (id: unknown): void => { this.timers.delete(id as number); };
  /** Moves time forward, running everything due, in order. */
  advance(ms: number): void {
    // Everything due before `end` runs, in the order of its moment
    const end = this.now + ms;
    for (;;) {
      const due = [...this.timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      const [id, timer] = due;
      this.now = timer.at;
      // Intervals fire again later; timeouts are done once they fired
      if (timer.every !== undefined) timer.at += timer.every; else this.timers.delete(id);
      timer.run();
    }
    this.now = end;
  }
}

describe("watchdog", () => {
  /** A watchdog over a manual clock; `waiting` is the number of requests in flight. */
  function setup(timeoutMs = 30_000) {
    const clock = new ManualClock();
    // The watchdog is built over a manual clock; `state` records pings and hangs
    const state = { waiting: 0, pings: [] as number[], hangs: 0 };
    const dog = new Watchdog({ inFlight: () => state.waiting, ping: (s) => state.pings.push(s), onHang: () => { state.hangs++; }, hangTimeoutMs: () => timeoutMs, now: () => clock.now, setInterval: clock.setInterval, clearInterval: clock.clearInterval });
    return { clock, state, dog };
  }

  it("[F-VSC-06] sends no ping while nothing waits, and pings every interval while requests are in flight", () => {
    // Scenario: idle, then a request starts
    const { clock, state, dog } = setup();
    dog.start();
    clock.advance(PING_INTERVAL_MS * 3);
    // Expect: sends no ping while nothing waits
    expect(state.pings).toEqual([]);
    state.waiting = 1;
    clock.advance(PING_INTERVAL_MS * 2);
    expect(state.pings).toHaveLength(2);
  });

  it("[F-VSC-06] a worker that answers is never reported, however long its request takes", () => {
    // Scenario: a request in flight for two minutes; every ping is answered
    const { clock, state, dog } = setup();
    state.waiting = 1;
    dog.start();
    for (let i = 0; i < 24; i++) { clock.advance(PING_INTERVAL_MS); dog.pong(); }
    expect(state.hangs).toBe(0);
  });

  it("[F-VSC-06] a worker silent for the whole timeout is reported once, and the count restarts after it", () => {
    // Scenario: a request in flight and no pong at all
    const { clock, state, dog } = setup(30_000);
    state.waiting = 1;
    dog.start();
    clock.advance(25_000);
    expect(state.hangs).toBe(0);
    clock.advance(10_000);
    expect(state.hangs).toBe(1);
    // Stopping ends the timer: no more pings or reports
    dog.stop();
    const pings = state.pings.length;
    clock.advance(60_000);
    expect(state.pings).toHaveLength(pings);
    expect(state.hangs).toBe(1);
  });

  it("[F-VSC-06] the timeout is read on each tick, so a setting change applies", () => {
    // Scenario: the user lowers the timeout while a request waits
    const clock = new ManualClock();
    let timeout = 600_000;
    let hangs = 0;
    const dog = new Watchdog({ inFlight: () => 1, ping: () => undefined, onHang: () => { hangs++; }, hangTimeoutMs: () => timeout, now: () => clock.now, setInterval: clock.setInterval, clearInterval: clock.clearInterval });
    dog.start();
    clock.advance(20_000);
    // Expect: the timeout is read on each tick
    expect(hangs).toBe(0);
    timeout = 10_000;
    clock.advance(PING_INTERVAL_MS);
    expect(hangs).toBe(1);
  });
});

describe("memory policy", () => {
  /** A policy over a manual clock, recording the levels released. */
  function setup() {
    const clock = new ManualClock();
    // The policy over a manual clock; `released` records the levels asked for
    const released: string[] = [];
    const policy = new MemoryPolicy({ release: (level) => released.push(level), setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout });
    return { clock, released, policy };
  }

  it("[F-VSC-04] the window losing focus for a minute releases 'background' once, and regaining focus first cancels it", () => {
    // Scenario: a brief blur, then a long one
    const { clock, released, policy } = setup();
    policy.windowFocus(false);
    clock.advance(BLUR_RELEASE_MS - 1);
    policy.windowFocus(true);
    clock.advance(BLUR_RELEASE_MS * 2);
    // Expect: the window losing focus for a minute releases 'background' once
    expect(released).toEqual([]);
    policy.windowFocus(false);
    policy.windowFocus(false);
    clock.advance(BLUR_RELEASE_MS);
    expect(released).toEqual(["background"]);
  });

  it("[F-VSC-04] no visible ViewDocs editor for a while releases 'suspend'; a visible one cancels it", () => {
    // Scenario: the last editor is hidden, shown again, hidden for good
    const { clock, released, policy } = setup();
    policy.visibleEditors(0);
    clock.advance(HIDDEN_SUSPEND_MS - 1);
    policy.visibleEditors(1);
    clock.advance(HIDDEN_SUSPEND_MS * 2);
    expect(released).toEqual([]);
    policy.visibleEditors(0);
    clock.advance(HIDDEN_SUSPEND_MS);
    expect(released).toEqual(["suspend"]);
    // Disposing cancels what is pending
    policy.visibleEditors(1);
    policy.visibleEditors(0);
    policy.dispose();
    clock.advance(HIDDEN_SUSPEND_MS * 2);
    expect(released).toEqual(["suspend"]);
  });
});
