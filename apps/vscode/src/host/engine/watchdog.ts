// The watchdog of the engine worker (plan D2, F-VSC-06): while requests are waiting for the worker it pings it, and a worker that does
// not answer for the hang timeout is terminated by the supervisor. A worker stuck in a loop cannot answer a ping; one that is only
// busy with a long call between yields still can, so legitimate long work is not mistaken for a hang.

/** How often a ping goes out while requests are in flight (ms). */
export const PING_INTERVAL_MS = 5000;

/** What the watchdog needs from its owner. */
export interface WatchdogDeps {
  /** Requests waiting for the worker, all sessions together. */
  readonly inFlight: () => number;
  /** Sends a ping carrying `seq`; the owner calls `pong(seq)` when the worker answers. */
  readonly ping: (seq: number) => void;
  /** No answer for the hang timeout: the owner terminates the worker. */
  readonly onHang: () => void;
  /** The hang timeout in milliseconds (read on each tick, so a setting change applies). */
  readonly hangTimeoutMs: () => number;
  readonly now: () => number;
  readonly setInterval: (run: () => void, ms: number) => unknown;
  readonly clearInterval: (handle: unknown) => void;
  readonly pingIntervalMs?: number;
}

/** Pings the worker while requests are in flight and reports a worker that stays silent. */
export class Watchdog {
  private timer: unknown;
  private seq = 0;
  /** When the oldest unanswered ping was sent; `undefined` while the worker is answering or nothing is waiting. */
  private waitingSince: number | undefined;

  constructor(private readonly deps: WatchdogDeps) {}

  /** Starts watching (one timer, no matter how often it is called). */
  start(): void {
    if (this.timer !== undefined) return;
    this.timer = this.deps.setInterval(() => { this.tick(); }, this.deps.pingIntervalMs ?? PING_INTERVAL_MS);
  }

  /** Stops watching (the worker ended). */
  stop(): void {
    if (this.timer !== undefined) this.deps.clearInterval(this.timer);
    this.timer = undefined;
    this.waitingSince = undefined;
  }

  /** The worker answered a ping: it is alive. */
  pong(): void {
    this.waitingSince = undefined;
  }

  /** One check: ping if something waits, and report a hang once the silence has lasted long enough. */
  private tick(): void {
    // 1. Nothing waiting for the worker: nothing to watch (an idle worker is allowed to be quiet)
    if (this.deps.inFlight() === 0) { this.waitingSince = undefined; return; }
    // 2. The silence is counted from the first unanswered ping
    const now = this.deps.now();
    if (this.waitingSince === undefined) this.waitingSince = now;
    // 3. Silent for the whole timeout: a hang. Otherwise ask again
    if (now - this.waitingSince >= this.deps.hangTimeoutMs()) {
      this.waitingSince = undefined;
      this.deps.onHang();
      return;
    }
    this.deps.ping(++this.seq);
  }
}
