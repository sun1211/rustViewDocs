// A prioritised queue for requests to the host (architect §7.2: visible pages first, then neighbours, then thumbnails).
// Tasks that are cancelled before they start never reach the host, so fast scrolling does not flood it.

import { CancelledError } from "@viewdocs/core/errors";

/** One queued task. Lower `priority` runs first; equal priorities run in arrival order. */
interface Task {
  readonly priority: number;
  readonly signal: AbortSignal;
  readonly run: () => Promise<void>;
  readonly order: number;
}

/** Runs at most `maxConcurrent` tasks at a time, most urgent first. */
export class LoadQueue {
  private readonly waiting: Task[] = [];
  private running = 0;
  private counter = 0;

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
      this.waiting.push({ priority, signal, run, order: this.counter++ });
      this.pump();
    });
  }

  /** Number of tasks waiting or running (tests and diagnostics). */
  get size(): number { return this.waiting.length + this.running; }

  /** Starts waiting tasks while there is capacity. */
  private pump(): void {
    // Capacity is the only limit: urgency decides the order within it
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
      const [task] = this.waiting.splice(best, 1);
      if (!task) return;
      this.running += 1;
      void task.run().finally(() => {
        this.running -= 1;
        this.pump();
      });
    }
  }
}
