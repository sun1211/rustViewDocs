// The probes end-to-end and integration runs may read from the running extension. A file of its own (types only) so that the composition root and the
// control channel, which read it, do not import each other.
import type { EngineStats } from "../shared/messages.js";
import type { EngineState } from "./engine/engine-supervisor.js";

/** What end-to-end and integration runs may read from the running extension (returned from `activate` only when `DOCVIEWER_E2E=1`). */
export interface DocViewerTestApi {
  /** The worker's cache and memory sizes; `undefined` when no worker runs. */
  stats(): Promise<EngineStats | undefined>;
  /** `idle` (no worker), `running` or `stopped` (given up on). */
  engineState(): EngineState;
  /** The open tabs: name, kind, whether active and visible. */
  sessions(): readonly { readonly id: string; readonly name: string; readonly kind: string | undefined; readonly active: boolean; readonly visible: boolean }[];
  /** The most recent lines of the output channel. */
  logLines(): readonly string[];
  /** The engine settings as the extension reads them now. */
  engineConfig(): { readonly memoryLimitMb: number; readonly idleStopSeconds: number; readonly hangTimeoutSeconds: number };
  /** The links the extension was asked to open (in a test run they are recorded, not opened, so a run never starts a browser). */
  openedUrls(): readonly string[];
  /** Breaks the worker on purpose: `exit`, `hang` or `oom`. */
  breakWorker(action: "exit" | "hang" | "oom"): void;
  /** How many workers the extension has started. */
  readonly workerStartCount: () => number;
  /** Milliseconds from the bundle starting to load until `activate` returned. */
  activationMs(): number;
  /** Milliseconds the current worker took from spawn to `ready`; `undefined` while it boots or when none runs. */
  workerBootMs(): number | undefined;
}
