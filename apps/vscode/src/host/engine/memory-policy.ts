// When the host asks the worker to give memory back (plan VS1-03 step 6, ADR 0027): the VS Code window has lost focus for a while
// ("background": drop the bitmap cache and decoded pictures), or no ViewDocs editor is visible ("suspend": also the sheet bands).
// Both are only hints: what is needed again is made again, and open documents are kept.

/** The window stays unfocused this long before "background" is sent (ms). */
export const BLUR_RELEASE_MS = 60_000;
/** No ViewDocs editor stays visible this long before "suspend" is sent (ms): a short tab switch costs nothing. */
export const HIDDEN_SUSPEND_MS = 30_000;

/** What the policy needs from its owner. */
export interface MemoryPolicyDeps {
  /** Asks the worker to release memory (a no-op while no worker runs). */
  readonly release: (level: "background" | "suspend") => void;
  readonly setTimeout: (run: () => void, ms: number) => unknown;
  readonly clearTimeout: (handle: unknown) => void;
}

/** Turns window focus and editor visibility into release requests. */
export class MemoryPolicy {
  private blurTimer: unknown;
  private hiddenTimer: unknown;
  private visible = 0;

  constructor(private readonly deps: MemoryPolicyDeps) {}

  /** The VS Code window gained or lost focus. */
  windowFocus(focused: boolean): void {
    // 1. Focus back: a pending release is cancelled (the user only looked away briefly)
    if (focused) { this.cancel("blur"); return; }
    // 2. Focus lost: release once, after the delay, and not again until focus returns
    if (this.blurTimer !== undefined) return;
    this.blurTimer = this.deps.setTimeout(() => { this.blurTimer = undefined; this.deps.release("background"); }, BLUR_RELEASE_MS);
  }

  /** The number of visible ViewDocs editors changed. */
  visibleEditors(count: number): void {
    this.visible = count;
    // 1. Some editor is visible: nothing to suspend
    if (count > 0) { this.cancel("hidden"); return; }
    // 2. None visible: suspend after the delay (once per hidden period)
    if (this.hiddenTimer !== undefined) return;
    this.hiddenTimer = this.deps.setTimeout(() => { this.hiddenTimer = undefined; if (this.visible === 0) this.deps.release("suspend"); }, HIDDEN_SUSPEND_MS);
  }

  /** Cancels both timers (the extension is deactivating). */
  dispose(): void {
    this.cancel("blur");
    this.cancel("hidden");
  }

  /** Cancels one pending timer. */
  private cancel(which: "blur" | "hidden"): void {
    if (which === "blur" && this.blurTimer !== undefined) { this.deps.clearTimeout(this.blurTimer); this.blurTimer = undefined; }
    if (which === "hidden" && this.hiddenTimer !== undefined) { this.deps.clearTimeout(this.hiddenTimer); this.hiddenTimer = undefined; }
  }
}
