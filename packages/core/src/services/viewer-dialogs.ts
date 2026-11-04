// Dialog queue: turns core's `ViewInteraction` requests (password, link, large file, warnings) into data a UI can show.
// The UI answers with `answer(id, value)`; no UI code runs inside core (architect §4.4, convention §0.1).
import type { Warning } from "../domain/models.js";
import type { LargeFileRequest, LinkConfirmRequest, PasswordRequest, Unsubscribe, ViewInteraction, WarningsRequest } from "../interfaces/platform.js";
import { Emitter } from "./events.js";

/** A dialog the UI must show. `id` is unique per request and echoed back in the answer. */
export type ViewerDialog =
  | { readonly kind: "password"; readonly id: string; readonly fileName: string; readonly retry: boolean; readonly attempt: number }
  | { readonly kind: "external-link"; readonly id: string; readonly url: string }
  | { readonly kind: "large-file"; readonly id: string; readonly fileName: string; readonly bytes: number; readonly softLimit: number }
  | { readonly kind: "warnings"; readonly id: string; readonly fileName: string; readonly warnings: readonly Warning[]; readonly missingFonts: readonly string[] };

/** What a dialog answers with: a password, a yes/no, or nothing (cancel, dismiss). */
export type DialogAnswer = string | boolean | undefined;

/** A queued dialog plus the function that resolves the request waiting for it. */
interface Pending {
  readonly dialog: ViewerDialog;
  readonly resolve: (answer: DialogAnswer) => void;
}

/** Implements `ViewInteraction` with a first-in-first-out queue of dialogs; the UI shows `current()`. */
export class DialogQueue implements ViewInteraction {
  private readonly queue: Pending[] = [];
  private readonly events = new Emitter<void>();
  private seq = 0;

  /** Subscribes to queue changes (a dialog was added or answered). */
  onChange(listener: () => void): Unsubscribe { return this.events.on(listener); }

  /** The dialog to show now: the oldest unanswered one. */
  current(): ViewerDialog | undefined { return this.queue[0]?.dialog; }

  /** Answers a dialog; unknown ids (already answered, stale) are ignored. */
  answer(id: string, answer: DialogAnswer): void {
    // 1. Find the pending request; a stale or repeated answer finds nothing
    const index = this.queue.findIndex((p) => p.dialog.id === id);
    const pending = this.queue[index];
    if (!pending) return;
    // 2. Remove it before resolving so listeners see the next dialog
    this.queue.splice(index, 1);
    pending.resolve(answer);
    // 3. Tell the UI to show the next one (or none)
    this.events.emit();
  }

  /** Cancels everything (window closing): every waiting request gets "no". */
  cancelAll(): void {
    // Drain the queue first so a resolver cannot enqueue into a half-cleared list
    const drained = this.queue.splice(0, this.queue.length);
    for (const p of drained) p.resolve(undefined);
    this.events.emit();
  }

  /** Asks for a password; `undefined` means the user cancelled. */
  async requestPassword(req: PasswordRequest): Promise<string | undefined> {
    const answer = await this.ask((id) => ({ kind: "password", id, fileName: req.fileName, retry: req.retry, attempt: req.attempt }));
    // Only a string is a password; anything else is a cancel
    return typeof answer === "string" ? answer : undefined;
  }

  /** Asks whether to open an external link; the URL is shown to the user and never logged. */
  async confirmExternalLink(req: LinkConfirmRequest): Promise<boolean> {
    const answer = await this.ask((id) => ({ kind: "external-link", id, url: req.url }));
    return answer === true;
  }

  /** Asks whether to open a file above the soft size limit. */
  async confirmLargeFile(req: LargeFileRequest): Promise<boolean> {
    const answer = await this.ask((id) => ({ kind: "large-file", id, fileName: req.fileName, bytes: req.bytes, softLimit: req.softLimit }));
    return answer === true;
  }

  /** Shows reader warnings once per document. It never blocks opening: the request resolves at once. */
  showWarnings(req: WarningsRequest): Promise<void> {
    // Warnings are informational (convention §11.4): enqueue the notice but do not wait for the user
    void this.ask((id) => ({ kind: "warnings", id, fileName: req.fileName, warnings: req.warnings, missingFonts: req.missingFonts }));
    return Promise.resolve();
  }

  /** Enqueues a dialog and returns the promise of its answer. */
  private ask(make: (id: string) => ViewerDialog): Promise<DialogAnswer> {
    return new Promise<DialogAnswer>((resolve) => {
      // Ids are sequential per queue; they only need to be unique within the session
      this.seq += 1;
      this.queue.push({ dialog: make(`dialog-${this.seq}`), resolve });
      this.events.emit();
    });
  }
}
