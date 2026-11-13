// The supervisor keeps the engine alive: bounded probes, restart with back-off, and giving up after three deaths in a minute.
import { describe, expect, it } from "vitest";
import type { RemoteViewer } from "@viewdocs/protocol";
import type { EngineRuntime } from "../src/runtime/start-runtime.js";
import { createSupervisor } from "../src/runtime/supervisor.js";

/** A fake runtime whose snapshot answers, hangs or fails, and that records disposal. */
function fakeRuntime(mode: "ok" | "hang" | "fail" = "ok"): EngineRuntime & { disposed: boolean } {
  const out = { disposed: false } as EngineRuntime & { disposed: boolean };
  // The viewer only needs the call the probe makes
  const snapshot = (): Promise<unknown> => (mode === "ok" ? Promise.resolve({}) : mode === "fail" ? Promise.reject(new Error("dead")) : new Promise(() => undefined));
  Object.assign(out, { viewer: { snapshot } as unknown as RemoteViewer, host: {} as EngineRuntime["host"], dispose: () => { out.disposed = true; } });
  return out;
}

/** A clock and a wait that never really wait: time advances by what is waited for. */
function fakeTime(): { now: () => number; wait: (ms: number) => Promise<void>; waits: number[] } {
  let t = 1_000_000;
  const waits: number[] = [];
  return { now: () => t, wait: async (ms) => { waits.push(ms); t += ms; }, waits };
}

describe("engine supervisor", () => {
  it("[F-MOB-05] boots the engine and reports ready with the runtime and the first epoch", async () => {
    // The epoch counts starts, so the UI can remount on a new engine
    // A healthy start goes starting → ready
    const time = fakeTime();
    const sup = createSupervisor({ start: async () => fakeRuntime(), ...time });
    await sup.begin();
    const s = sup.getState();
    expect(s.status).toBe("ready");
    expect(s.runtime).toBeDefined();
    expect(s.restarted).toBe(false);
    expect(s.epoch).toBe(1);
  });

  it("[F-MOB-05] a probe that gets no answer in time counts as a death and restarts the engine after the first delay (none)", async () => {
    // The first restart has no delay, so the second engine is running when the probe returns
    // The first runtime hangs; the second is healthy
    // The probe limit is short so the test is fast
    const time = fakeTime();
    const runtimes = [fakeRuntime("hang"), fakeRuntime("ok")];
    const sup = createSupervisor({ start: async () => runtimes.shift() ?? fakeRuntime(), probeTimeoutMs: 50, ...time });
    await sup.begin();
    const first = sup.getState().runtime as EngineRuntime & { disposed: boolean };
    const alive = await sup.probe();
    expect(alive).toBe(false);
    // The dead runtime was freed and a new one is running, flagged as restarted
    expect(first.disposed).toBe(true);
    expect(sup.getState().status).toBe("ready");
    expect(sup.getState().restarted).toBe(true);
    expect(sup.getState().epoch).toBe(2);
  });

  it("[F-MOB-05] gives up after three restarts within a minute and shows the stopped state; Restart starts again with a clean history", async () => {
    // Every runtime fails its probe, so each probe is a death
    const time = fakeTime();
    const sup = createSupervisor({ start: async () => fakeRuntime("fail"), probeTimeoutMs: 20, ...time });
    await sup.begin();
    for (let i = 0; i < 3; i++) await sup.probe();
    // Three deaths restarted it (0, 500, 2000 ms); the fourth within the minute stops it
    expect(sup.getState().status).toBe("ready");
    await sup.probe();
    expect(sup.getState().status).toBe("stopped");
    expect(sup.getState().runtime).toBeUndefined();
    expect(time.waits.filter((w) => w >= 500)).toEqual([500, 2000]);
    // The user's Restart forgets the history
    await sup.restartNow();
    expect(sup.getState().status).toBe("ready");
  });

  it("[F-MOB-05] a boot that throws is a death too, and the loop ends at the cap instead of spinning", async () => {
    // The engine can never boot: three restarts, then stopped
    // Four starts in all: the first and the three restarts the policy allows
    const time = fakeTime();
    let starts = 0;
    const sup = createSupervisor({ start: async () => { starts += 1; throw new Error("no engine"); }, ...time });
    await sup.begin();
    expect(sup.getState().status).toBe("stopped");
    expect(starts).toBe(4);
  });

  it("[F-MOB-05] dispose stops the running engine and later deaths are ignored", async () => {
    // After the app goes away nothing restarts
    // The running engine is freed first, then a late death report changes nothing
    const time = fakeTime();
    const rt = fakeRuntime();
    const sup = createSupervisor({ start: async () => rt, ...time });
    await sup.begin();
    sup.dispose();
    expect(rt.disposed).toBe(true);
    await sup.died();
    expect(sup.getState().status).toBe("ready");
  });
});
