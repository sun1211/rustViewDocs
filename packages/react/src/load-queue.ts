// A prioritised queue for requests to the host (architect §7.2: visible pages first, then neighbours, then thumbnails).
// Tasks that are cancelled before they start never reach the host, so fast scrolling does not flood it.
// Background work (thumbnails) yields: it starts only while nothing more urgent waits or runs, after a short quiet spell,
// and one at a time. The host renders on a single thread, so a thumbnail that got in first would otherwise hold up the
// page the reader is looking at.

import { CancelledError } from "@viewdocs/core/errors";

/** Priorities at or above this are background work (0 = visible, 1 = neighbour, 2 = thumbnail). */
export const BACKGROUND_PRIORITY = 2;
/** Milliseconds without foreground work before background work may start (a few frames of React commits, with room for a slow machine). */
export const BACKGROUND_QUIET_MS = 80;

/** One queued task. Lower `priority` runs first; equal priorities run in arrival order. */
interface Task {
  readonly priority: number;
  readonly signal: AbortSignal;
  readonly run: () => Promise<void>;
  readonly order: number;
  /** Leaves the queue without running: the caller's promise rejects as cancelled. */
  readonly cancel: () => void;
  /** Stops listening for the abort once the task starts (it settles through its own `run` from then on). */
  readonly detach: () => void;
}

/** Runs at most `maxConcurrent` tasks at a time, most urgent first. */
export class LoadQueue {
  private readonly waiting: Task[] = [];
  private running = 0;
  private runningForeground = 0;
  private runningBackground = 0;
  private counter = 0;
  /** True once the foreground has been idle for the quiet spell; any foreground activity clears it. */
  private quiet = false;
  private quietTimer: unknown;

  constructor(private readonly maxConcurrent: number) {}

  /** Queues `work`; the promise settles with its result, or rejects with the signal's abort if it is cancelled first. */
  enqueue<T>(priority: number, signal: AbortSignal, work: (signal: AbortSignal) => Promise<T>): Promise<T> {
    // The task checks its signal when its turn comes, not when it was queued
    return new Promise<T>((resolve, reject) => {
      // The task wraps the work so that a task cancelled while waiting is dropped without calling the host
      const run = async (): Promise<void> => {
        // A task cancelled while waiting is dropped without calling the host
        // Errors from the work propagate to the caller unchanged
        if (signal.aborted) {
          reject(new CancelledError());
          return;
        }
        try {
          resolve(await work(signal));
        } catch (err) {
          reject(err);
        }
      };
      // New foreground work restarts the quiet spell that background work has to wait for
      if (priority < BACKGROUND_PRIORITY) this.markForegroundActive();
      const task: Task = {
        priority, signal, run, order: this.counter++,
        cancel: () => { reject(new CancelledError()); },
        detach: () => { signal.removeEventListener("abort", onAbort); },
      };
      // A task cancelled while it waits leaves at once: during a long scroll background work may wait for a long time, and
      // the thumbnails that scrolled away must not pile up behind it
      const onAbort = (): void => {
        // Already started (or settled) tasks are not in the list: nothing to remove
        const at = this.waiting.indexOf(task);
        if (at < 0) return;
        // Remove it and reject the caller's promise as cancelled
        this.waiting.splice(at, 1);
        task.cancel();
      };
      signal.addEventListener("abort", onAbort, { once: true });
      this.waiting.push(task);
      this.pump();
    });
  }

  /** Number of tasks waiting or running (tests and diagnostics). */
  get size(): number { return this.waiting.length + this.running; }

  /** Foreground work arrived or finished: background work has to wait for a new quiet spell. */
  private markForegroundActive(): void {
    this.quiet = false;
    // An armed timer belongs to the old spell
    if (this.quietTimer !== undefined) {
      clearTimeout(this.quietTimer);
      this.quietTimer = undefined;
    }
  }

  /** Arms the quiet-spell timer (once); when it fires background work may start. */
  private armQuietTimer(): void {
    // One timer at a time, and none when the spell has already passed
    if (this.quiet || this.quietTimer !== undefined) return;
    this.quietTimer = setTimeout(() => {
      // The foreground stayed quiet: let the background work in
      this.quietTimer = undefined;
      this.quiet = true;
      this.pump();
    }, BACKGROUND_QUIET_MS);
  }

  /** Starts waiting tasks while there is capacity. */
  private pump(): void {
    // Capacity is the only limit for foreground work: urgency decides the order within it
    while (this.running < this.maxConcurrent) {
      // 1. Drop tasks whose signal fired while they waited (they settle through their own `run`)
      // 2. Pick the most urgent of the rest; ties go to the earliest
      let best = -1;
      for (let i = 0; i < this.waiting.length; i++) {
        const t = this.waiting[i];
        const b = this.waiting[best];
        if (t && (!b || t.priority < b.priority || (t.priority === b.priority && t.order < b.order))) best = i;
      }
      if (best < 0) return;
      const candidate = this.waiting[best];
      if (!candidate) return;
      // 3. Background work yields: nothing more urgent may be running, the quiet spell must have passed, and only one
      // background task runs at a time (the candidate is the most urgent waiting, so nothing urgent is waiting either)
      const background = candidate.priority >= BACKGROUND_PRIORITY;
      if (background && (this.runningForeground > 0 || this.runningBackground > 0 || !this.quiet)) {
        if (this.runningForeground === 0) this.armQuietTimer();
        return;
      }
      this.waiting.splice(best, 1);
      candidate.detach();
      this.running += 1;
      if (background) this.runningBackground += 1; else this.runningForeground += 1;
      void candidate.run().finally(() => {
        // Free the slot first, then account for what kind of task it was
        this.running -= 1;
        // A finished foreground task starts a new quiet spell; a finished background task does not disturb it
        if (background) this.runningBackground -= 1;
        else {
          this.runningForeground -= 1;
          this.markForegroundActive();
        }
        this.pump();
      });
    }
  }
}
