// Keeps the engine runtime alive (plan MOB-13): starts it, proves it is alive with a bounded probe, restarts it with back-off when it
// dies and gives up after three exits in a minute (core's `nextRestart`). A document can crash the engine; the app must not spin.
import { nextRestart } from "@viewdocs/core/features";
import type { EngineRuntime } from "./start-runtime.js";

/** Where the engine is in its life. */
export type SupervisorStatus = "starting" | "ready" | "stopped";

/** What the UI reads. */
export interface SupervisorState {
  readonly status: SupervisorStatus;
  /** The running engine; `undefined` unless `status` is "ready". */
  readonly runtime: EngineRuntime | undefined;
  /** True once the engine has been restarted after a death (the app says so once). */
  readonly restarted: boolean;
  /** Increases on every (re)start, so the UI can key a remount on it. */
  readonly epoch: number;
}

/** What the supervisor needs from its surroundings. */
export interface SupervisorDeps {
  /** Boots a fresh engine runtime. */
  readonly start: () => Promise<EngineRuntime>;
  /** Wall clock in milliseconds. */
  readonly now: () => number;
  /** Waits for a number of milliseconds. */
  readonly wait: (ms: number) => Promise<void>;
  /** How long a probe may take before the engine counts as dead (ms). */
  readonly probeTimeoutMs?: number;
}

/** The supervisor: a small store plus the controls that change it. */
export interface Supervisor {
  getState(): SupervisorState;
  subscribe(listener: () => void): () => void;
  /** Boots the engine for the first time. */
  begin(): Promise<void>;
  /** Proves the engine is alive: a bounded call; a failure counts as a death. Resolves true when it answered. */
  probe(): Promise<boolean>;
  /** The engine died (or was found dead): restart per policy, or stop. */
  died(): Promise<void>;
  /** The user asked to start again: the crash history is forgotten. */
  restartNow(): Promise<void>;
  /** Stops the engine and the supervisor (the app is going away). */
  dispose(): void;
}

/** Default probe time limit: a healthy engine answers a snapshot in milliseconds. */
const DEFAULT_PROBE_TIMEOUT_MS = 3000;

/** Creates a supervisor; nothing starts until `begin`. */
export function createSupervisor(deps: SupervisorDeps): Supervisor {
  let state: SupervisorState = { status: "starting", runtime: undefined, restarted: false, epoch: 0 };
  const listeners = new Set<() => void>();
  // Times of the deaths so far, for the restart policy
  let history: number[] = [];
  let disposed = false;
  // One transition at a time: a death during a restart must not start a second one
  let busy = false;

  /** Publishes a new state to every subscriber. */
  const set = (next: SupervisorState): void => {
    state = next;
    for (const l of [...listeners]) l();
  };

  /** Boots the engine; a boot that throws is a death like any other. */
  const boot = async (restarted: boolean): Promise<boolean> => {
    set({ ...state, status: "starting", runtime: undefined, restarted });
    try {
      const runtime = await deps.start();
      // The app may have gone away while the engine was starting
      if (disposed) { runtime.dispose(); return false; }
      set({ status: "ready", runtime, restarted, epoch: state.epoch + 1 });
      return true;
    } catch {
      // A boot failure is reported by the caller as a death; the half-started engine holds nothing to free
      return false;
    }
  };

  /** Stops the current runtime, if any. */
  const stopRuntime = (): void => { state.runtime?.dispose(); };

  const supervisor: Supervisor = {
    getState: () => state,
    subscribe: (listener) => { listeners.add(listener); return () => { listeners.delete(listener); }; },

    async begin() {
      if (!(await boot(false))) await supervisor.died();
    },

    async probe() {
      // 1. Nothing to probe unless an engine is running
      const runtime = state.runtime;
      if (!runtime) return false;
      // 2. A bounded wait: a hung engine fails the probe instead of hanging the app
      const limit = deps.probeTimeoutMs ?? DEFAULT_PROBE_TIMEOUT_MS;
      const alive = await Promise.race([
        runtime.viewer.snapshot().then(() => true, () => false),
        deps.wait(limit).then(() => false),
      ]);
      // 3. A failed probe means the engine is dead: restart it per policy
      if (!alive) await supervisor.died();
      return alive;
    },

    async died() {
      if (disposed || busy) return;
      busy = true;
      try {
        // 1. Free what is left of the dead engine
        stopRuntime();
        // 2. The policy decides: restart after a delay, or give up
        const decision = nextRestart(history, deps.now());
        history = [...history, deps.now()];
        if (!decision.restart) {
          set({ status: "stopped", runtime: undefined, restarted: true, epoch: state.epoch });
          return;
        }
        set({ status: "starting", runtime: undefined, restarted: true, epoch: state.epoch });
        if (decision.delayMs > 0) await deps.wait(decision.delayMs);
        // 3. A boot that fails again counts as another death (the history grows, so the loop ends at the cap)
        busy = false;
        if (!(await boot(true))) await supervisor.died();
      } finally {
        busy = false;
      }
    },

    async restartNow() {
      // The user chose to try again, so the crash history no longer applies
      history = [];
      stopRuntime();
      if (!(await boot(state.restarted))) await supervisor.died();
    },

    dispose() {
      disposed = true;
      stopRuntime();
      listeners.clear();
    },
  };
  return supervisor;
}
