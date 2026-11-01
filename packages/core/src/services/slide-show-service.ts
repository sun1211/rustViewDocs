// Slide show over the engine's show controller (architect §7.4): steps, auto-advance timers, presenter data.
// Engine: $DECKCRAFT anim::ShowState (navigation), anim::Timeline (frame(t)).

import type { Bitmap } from "../domain/models.js";
import type { ShowStartOptions, ShowStep } from "../domain/slides.js";
import { autoAdvanceDelayMs } from "../features/slide-show/timing.js";
import type { SlidesHandle } from "../interfaces/document-engine.js";
import type { Clock, Unsubscribe } from "../interfaces/platform.js";
import { systemScheduler, type Scheduler } from "./deadline.js";
import { Emitter } from "./events.js";

/** Show events: a new step (with its start time) or the end of the show. */
export type ShowEvent =
  | { readonly type: "step"; readonly docId: string; readonly step: ShowStep; readonly startedAt: number }
  | { readonly type: "ended"; readonly docId: string };

/** Presenter view data: notes of the current slide and the index of the next slide. */
export interface PresenterData { readonly notes?: string; readonly nextSlide?: number; readonly elapsedMs: number }

/** Drives one show per document. */
export class SlideShowService {
  private readonly shows = new Map<string, { readonly handle: SlidesHandle; readonly startedAt: number; stepAt: number; timer: unknown; readonly useTimings: boolean }>();
  private readonly events = new Emitter<ShowEvent>();

  constructor(private readonly clock: Clock, private readonly scheduler: Scheduler = systemScheduler) {}

  /** Subscribes to show events. */
  onEvent(listener: (e: ShowEvent) => void): Unsubscribe { return this.events.on(listener); }

  /** Starts a show (hidden slides skipped unless requested). */
  start(docId: string, handle: SlidesHandle, opts: ShowStartOptions & { readonly useTimings?: boolean } = {}): ShowStep {
    // One show per document: a new start ends the previous one
    this.stop(docId);
    const step = handle.show.start(opts);
    this.shows.set(docId, { handle, startedAt: this.clock.now(), stepAt: this.clock.now(), timer: undefined, useTimings: opts.useTimings ?? true });
    this.announce(docId, step);
    return step;
  }

  /** Next click or slide; ends the show after the last step. */
  next(docId: string): ShowStep | undefined { return this.move(docId, (h) => h.show.next()); }
  /** Previous click or slide. */
  previous(docId: string): ShowStep | undefined { return this.move(docId, (h) => h.show.previous()); }
  /** Jumps to a slide (hyperlink jump or slide number). */
  goto(docId: string, slide: number): ShowStep | undefined { return this.move(docId, (h) => h.show.goto(slide)); }

  /** Frame of the current step at the current time (transition and animation progress). */
  frame(docId: string, scale: number, signal?: AbortSignal): Promise<Bitmap> | undefined {
    const s = this.shows.get(docId);
    if (!s) return undefined;
    return s.handle.show.frame(this.clock.now() - s.stepAt, scale, signal);
  }

  /** Notes, next slide and elapsed time for the presenter view. */
  presenter(docId: string): PresenterData | undefined {
    // Presenter data: elapsed time, notes and the next visible slide
    const s = this.shows.get(docId);
    const cur = s?.handle.show.current;
    if (!s || !cur) return undefined;
    // The next slide is the next visible one after the current slide
    let next: number | undefined;
    for (let i = cur.slide + 1; i < s.handle.slideCount; i++) if (!s.handle.slideInfo(i).hidden) { next = i; break; }
    const notes = s.handle.slideInfo(cur.slide).notes;
    const base = { elapsedMs: this.clock.now() - s.startedAt };
    return { ...base, ...(notes !== undefined ? { notes } : {}), ...(next !== undefined ? { nextSlide: next } : {}) };
  }

  /** Ends the show (Esc). */
  stop(docId: string): void {
    // Cancel the pending auto-advance timer, then announce the end
    const s = this.shows.get(docId);
    if (!s) return;
    this.scheduler.clearTimeout(s.timer);
    this.shows.delete(docId);
    this.events.emit({ type: "ended", docId });
  }

  /** Moves the show and announces the new step, or ends it. */
  private move(docId: string, f: (h: SlidesHandle) => ShowStep | undefined): ShowStep | undefined {
    // Move only an active show; a pending auto-advance timer is replaced
    const s = this.shows.get(docId);
    if (!s) return undefined;
    // A manual move cancels the pending auto-advance
    this.scheduler.clearTimeout(s.timer);
    const step = f(s.handle);
    if (!step) { this.stop(docId); return undefined; }
    this.announce(docId, step);
    return step;
  }

  /** Records the step start, schedules auto-advance when the slide has timings, notifies listeners. */
  private announce(docId: string, step: ShowStep): void {
    const s = this.shows.get(docId);
    if (!s) return;
    s.stepAt = this.clock.now();
    const delay = autoAdvanceDelayMs(step, s.useTimings);
    // Auto-advance only when the file says so (rehearsed timings or "after" transitions)
    if (delay !== undefined) s.timer = this.scheduler.setTimeout(() => { this.next(docId); }, delay);
    this.events.emit({ type: "step", docId, step, startedAt: s.stepAt });
  }
}
