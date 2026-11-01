// Slide-show controller over a SlidesHandle (Deck §9, reduced: click counts, hidden slides, no build playback).

import { outOfRange } from "../errors/index.js";
import type { SlidesHandle } from "../interfaces/engine.js";

export interface ShowStep { slide: number; click: number; clicks: number }

export class SlideShow {
  private seq: number[] = [];
  private pos = 0;
  private click = 0;
  private started = false;

  constructor(private readonly deck: SlidesHandle, private readonly opts: { showHidden?: boolean } = {}) {}

  start(fromSlide = 0): ShowStep {
    this.seq = [];
    for (let i = 0; i < this.deck.slideCount; i++) {
      if (this.opts.showHidden || !this.deck.slideInfo(i).hidden) this.seq.push(i);
    }
    if (this.seq.length === 0) throw outOfRange("Slide", 0);
    const found = this.seq.findIndex((s) => s >= fromSlide);
    this.pos = found >= 0 ? found : this.seq.length - 1;
    this.click = 0;
    this.started = true;
    return this.step;
  }

  get step(): ShowStep {
    this.assertStarted();
    const slide = this.seq[this.pos]!;
    return { slide, click: this.click, clicks: this.deck.clickCount(slide) };
  }

  /** Advances one click or slide. Returns undefined when the show is finished. */
  next(): ShowStep | undefined {
    const s = this.step;
    if (this.click < s.clicks) { this.click++; return this.step; }
    if (this.pos + 1 >= this.seq.length) return undefined;
    this.pos++; this.click = 0;
    return this.step;
  }

  prev(): ShowStep | undefined {
    this.assertStarted();
    if (this.click > 0) { this.click--; return this.step; }
    if (this.pos === 0) return undefined;
    this.pos--;
    this.click = this.deck.clickCount(this.seq[this.pos]!);
    return this.step;
  }

  goto(slide: number): ShowStep {
    this.assertStarted();
    const p = this.seq.indexOf(slide);
    if (p < 0) throw outOfRange("Slide", slide);
    this.pos = p; this.click = 0;
    return this.step;
  }

  private assertStarted(): void {
    if (!this.started) throw new Error("SlideShow.start() must be called first");
  }
}
