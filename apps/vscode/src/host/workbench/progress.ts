// Progress for a slow open (plan VS3-08): while a document opens for longer than the delay, VS Code's window progress shows
// "Opening…". The message has no file name (the name is in the tab; nothing about the file is written anywhere else).

/** An open must last this long before progress shows (ms): quick opens stay quiet. */
export const PROGRESS_DELAY_MS = 500;

/** What the controller needs from VS Code and the clock. */
export interface ProgressDeps {
  /** Shows progress until the returned task settles (`window.withProgress({ location: Window })`). */
  readonly show: (task: Promise<void>) => void;
  readonly setTimeout: (run: () => void, ms: number) => unknown;
  readonly clearTimeout: (handle: unknown) => void;
  readonly delayMs?: number;
}

/** One entry per tab that is opening. */
interface Entry {
  timer: unknown;
  finish: (() => void) | undefined;
}

/** Starts and ends progress for tabs that are opening a document. */
export class OpenProgress {
  private readonly entries = new Map<string, Entry>();

  constructor(private readonly deps: ProgressDeps) {}

  /** A tab began (`true`) or finished (`false`) opening a document. */
  opening(sessionId: string, on: boolean): void {
    if (!on) { this.end(sessionId); return; }
    // 1. Already counting for this tab: nothing new
    if (this.entries.has(sessionId)) return;
    // 2. Progress shows only if the open is still going after the delay
    const entry: Entry = { timer: undefined, finish: undefined };
    entry.timer = this.deps.setTimeout(() => {
      entry.timer = undefined;
      this.deps.show(new Promise<void>((resolve) => { entry.finish = resolve; }));
    }, this.deps.delayMs ?? PROGRESS_DELAY_MS);
    this.entries.set(sessionId, entry);
  }

  /** The tab finished or closed: cancel the timer, or end the progress that showed. */
  end(sessionId: string): void {
    const entry = this.entries.get(sessionId);
    // Nothing was counting for this tab
    if (!entry) return;
    this.entries.delete(sessionId);
    if (entry.timer !== undefined) this.deps.clearTimeout(entry.timer);
    entry.finish?.();
  }

  /** True while progress is showing or counting for any tab. */
  get pending(): number {
    return this.entries.size;
  }
}
