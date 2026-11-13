// State the end-to-end seam keeps outside React: the picker answers a test queued, and what the app handed to the browser and the
// clipboard (a test cannot watch Safari or read the pasteboard, so it asks what the app tried). RN-free and unit-tested.
import type { OpenLimits } from "@viewdocs/core/domain";

/** Mutable test state with small, explicit operations. */
export class E2EController {
  private readonly pickAnswers: (readonly string[])[] = [];
  private readonly urls: string[] = [];
  private readonly copies: string[] = [];
  private limitOverrides: Partial<OpenLimits> | undefined;

  /** Queues the answer of the next picker call (sandbox paths). */
  queuePick(paths: readonly string[]): void {
    this.pickAnswers.push(paths);
  }

  /** The answer for a picker call: the next queued one, or `undefined` (cancelled) when none is queued (system UI cannot be driven). */
  nextPick(): readonly string[] | undefined {
    return this.pickAnswers.shift();
  }

  /** Remembers a URL the app asked the system to open. */
  recordUrl(url: string): void {
    this.urls.push(url);
  }

  /** Remembers a text the app put on the clipboard. */
  recordCopy(text: string): void {
    this.copies.push(text);
  }

  /** The last URL opened, or `none`. */
  lastUrl(): string {
    return this.urls[this.urls.length - 1] ?? "none";
  }

  /** How many URLs were opened. */
  urlCount(): number {
    return this.urls.length;
  }

  /** The last text copied, or `none`. */
  lastCopy(): string {
    return this.copies[this.copies.length - 1] ?? "none";
  }

  /** Sets the open limits used the next time the engine starts. */
  setLimits(limits: Partial<OpenLimits> | undefined): void {
    this.limitOverrides = limits;
  }

  /** The open limits in force (overrides only). */
  limits(): Partial<OpenLimits> | undefined {
    return this.limitOverrides;
  }

  /** Forgets everything (a fresh test). */
  reset(): void {
    // Clearing the arrays in place keeps any reference the overlay holds valid
    this.pickAnswers.length = 0;
    this.urls.length = 0;
    this.copies.length = 0;
    this.limitOverrides = undefined;
  }
}
