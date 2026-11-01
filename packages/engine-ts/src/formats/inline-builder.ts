// Shared helper for the HTML and Markdown readers: a stack of character styles producing inlines.

import { DEFAULT_RUN, type Inline, type RunStyle } from "../word/model.js";

/** Collects inlines while tracking nested formatting and links. */
export class InlineBuilder {
  readonly out: Inline[] = [];
  private readonly stack: { style: RunStyle; link?: string }[] = [{ style: DEFAULT_RUN }];
  /** Current style. */
  get style(): RunStyle { return this.stack[this.stack.length - 1]!.style; }
  /** Current link. */
  get link(): string | undefined { return this.stack[this.stack.length - 1]!.link; }
  /** Opens a nested style (and optionally a link). */
  push(patch: Partial<RunStyle>, link?: string): void {
    const top = this.stack[this.stack.length - 1]!;
    const l = link ?? top.link;
    this.stack.push({ style: { ...top.style, ...patch }, ...(l ? { link: l } : {}) });
  }
  /** Closes the innermost style (the base style is never popped). */
  pop(): void { if (this.stack.length > 1) this.stack.pop(); }
  /** Appends text in the current style. */
  text(t: string): void {
    if (!t) return;
    const link = this.link;
    this.out.push(link ? { t: "text", text: t, style: this.style, link } : { t: "text", text: t, style: this.style });
  }
  /** Appends a line break. */
  br(): void { this.out.push({ t: "br", kind: "line", style: this.style }); }
  /** Takes the collected inlines and starts over (styles stay open). */
  take(): Inline[] { return this.out.splice(0); }
}
