// SlidesHandle (architect §4.4): bitmaps per click step, links, text layer, hit test, media, find, outline, and the
// show controller. Engine: $DECKCRAFT render::render_slide / place_slide, anim::ShowState / Timeline.

import {
  CancelledError, ValidationError, buildOutlineTree, findInText,
  type Bitmap, type DocumentInfo, type FindHit, type FindOptions, type Hit, type LinkRegion, type MediaItem, type OpenLimits,
  type OutlineItem, type PointPt, type ShowStartOptions, type ShowStep, type SlideInfo, type SlideShowController, type SlidesHandle, type TextRun, type Warning,
} from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import { renderScene, type ImageCache } from "../scene/render-scene.js";
import { toWarnings } from "../word/handle.js";
import { compositeTransition, shapeStates } from "./anim.js";
import { morphScene } from "./morph.js";
import type { Deck, Effect } from "./deck.js";
import { colorOf } from "./theme.js";
import { renderSlide, type SlideRender } from "./render.js";

/** Dependencies of the slides handle. */
export interface SlidesDeps { readonly fonts: FontDb; readonly images: ImageCache; readonly limits: OpenLimits; readonly encrypted: boolean }

/** Creates the slides handle. */
export function createSlidesHandle(deck: Deck, deps: SlidesDeps): SlidesHandle {
  // Rendered slide scenes are cached (up to 64): scenes, links, hit tests and text share one render
  const cache = new Map<number, SlideRender>();
  let disposed = false;
  // Embedded fonts are visible to this deck only
  const fonts = deck.embeddedFonts.length ? deps.fonts.withDocumentFonts(deck.embeddedFonts) : deps.fonts;
  const check = (i: number): void => { if (!Number.isInteger(i) || i < 0 || i >= deck.slides.length) throw new ValidationError("slide"); };
  const render = (i: number): SlideRender => {
    // Rendered slide scenes are cached; the oldest is dropped past 64 entries
    check(i);
    let r = cache.get(i);
    if (!r) {
      r = renderSlide(deck, i, fonts, deps.limits.maxMediaBytes);
      cache.set(i, r);
      // Evict the oldest render to bound memory
      if (cache.size > 64) cache.delete(cache.keys().next().value ?? 0);
    }
    return r;
  };
  // Click steps per slide: groups[1..] are clicks (group 0 plays automatically)
  const clickSteps = (i: number): number => Math.max(0, (deck.slides[i]?.groups.length ?? 1) - 1);
  /** Rasterises slide i at a click step and time within that step's group. */
  const raster = (i: number, scale: number, step: number | undefined, t: number, signal?: AbortSignal): Bitmap => {
    // Cancelled before work: stop
    if (signal?.aborted) throw new CancelledError();
    const r = render(i);
    const groups = deck.slides[i]!.groups;
    // Undefined step = the normal (fully built) view
    // Shape boxes are the animation pivots and the reference for clips and masks
    const boxes = new Map(r.shapes.map((sh) => [sh.shapeId, sh.rect] as const));
    // Colour emphases resolve their target colour against the slide's theme
    const colorTo = (e: Effect): string | undefined => (e.colorTo && r.theme ? colorOf(e.colorTo, r.theme) : undefined);
    const states = step === undefined ? undefined : shapeStates(groups, step, t, deck.size.w, deck.size.h, boxes, colorTo);
    try {
      return renderScene(r.scene, { scale, ...(states ? { state: (id: number) => states.get(id) } : {}), ...(signal ? { signal } : {}) }, fonts, deps.images);
    } catch (e) {
      if (signal?.aborted) throw new CancelledError();
      throw e;
    }
  };
  const info: DocumentInfo = { kind: "slides", sourceFormat: "pptx", encrypted: deps.encrypted, ...(deck.title ? { title: deck.title } : {}), ...(deck.author ? { author: deck.author } : {}) };

  // ---- show controller (navigation over the play order, frames over the timeline) ----
  let seq: number[] = [], pos = 0, click = 0, current: ShowStep | undefined, loop = false, prevSlide: number | undefined;
  // The two bitmaps of the transition in progress. They do not change with time (only the composite does), so a one-second fade
  // draws the two slides once instead of on every animation frame; any step change or other scale makes a new pair
  let pair: { readonly prev: number; readonly slide: number; readonly scale: number; readonly from: Bitmap; readonly to: Bitmap } | undefined;
  const transitionPair = (prev: number, slide: number, scale: number, signal?: AbortSignal): { readonly from: Bitmap; readonly to: Bitmap } => {
    // 1. The cached pair answers while the same two slides are drawn at the same size
    if (pair && pair.prev === prev && pair.slide === slide && pair.scale === scale) return pair;
    // 2. Otherwise draw both: the previous slide fully built, the new one at its first step; a cancelled draw keeps the old pair
    const from = raster(prev, scale, undefined, 0, signal);
    const to = raster(slide, scale, 0, 0, signal);
    pair = { prev, slide, scale, from, to };
    return pair;
  };
  const stepOf = (): ShowStep => {
    // Map the show position to a slide (hidden ones are already skipped) and its click step
    const slide = seq[pos] ?? 0, def = deck.slides[slide]!;
    const tr = click === 0 ? def.transition : undefined;
    const group = def.groups[click];
    const isLast = click >= clickSteps(slide);
    // Duration: transition (entering) plus the group's animations; auto-advance only after the last click
    return {
      slide, click, clicks: clickSteps(slide), durationMs: (tr?.durationMs ?? 0) + (group?.durationMs ?? 0),
      ...(tr ? { transition: tr } : {}), ...(isLast && def.transition?.advanceAfterMs !== undefined ? { autoAdvanceMs: def.transition.advanceAfterMs } : {}),
    };
  };
  const show: SlideShowController = {
    start(o: ShowStartOptions = {}): ShowStep {
      // Play order: a custom show, or all slides minus hidden ones (unless requested)
      const custom = o.customShow ? deck.customShows.get(o.customShow) : undefined;
      seq = (custom ?? deck.slides.map((_, i) => i)).filter((i) => o.showHidden || custom || !deck.slides[i]!.hidden);
      if (seq.length === 0) throw new ValidationError("slide");
      const from = seq.findIndex((s) => s >= (o.fromSlide ?? 0));
      pos = from >= 0 ? from : 0; click = 0; loop = o.loop ?? false; prevSlide = undefined; pair = undefined;
      return (current = stepOf());
    },
    get current() { return current; },
    next(): ShowStep | undefined {
      if (!current) return undefined;
      // Any step change ends the transition in progress: its bitmaps are not wanted again
      pair = undefined;
      // Remaining clicks on this slide first, then the next slide (or loop / end)
      if (click < clickSteps(seq[pos] ?? 0)) { click++; return (current = stepOf()); }
      if (pos + 1 >= seq.length) { if (!loop) return (current = undefined); prevSlide = seq[pos]; pos = 0; click = 0; return (current = stepOf()); }
      prevSlide = seq[pos]; pos++; click = 0;
      return (current = stepOf());
    },
    previous(): ShowStep | undefined {
      if (!current) return undefined;
      pair = undefined;
      // Going back undoes clicks first; arriving on the previous slide shows it fully built
      if (click > 0) { click--; prevSlide = undefined; return (current = stepOf()); }
      if (pos === 0) return current;
      pos--; click = clickSteps(seq[pos] ?? 0); prevSlide = undefined;
      return (current = stepOf());
    },
    goto(slide: number): ShowStep {
      const p = seq.indexOf(slide);
      // Jumps to slides outside the play order (hidden, not in the custom show) are refused
      if (p < 0) throw new ValidationError("slide");
      pair = undefined;
      prevSlide = seq[pos]; pos = p; click = 0;
      return (current = stepOf());
    },
    async frame(timeMs: number, scale: number, signal?: AbortSignal): Promise<Bitmap> {
      const st = current;
      if (!st) throw new ValidationError("show");
      const tr = st.transition;
      // 1. Transition into the slide: composite the previous slide (fully built) with this slide's first step
      if (tr && prevSlide !== undefined && timeMs < tr.durationMs) {
        // Morph builds one scene from both slides; other transitions composite two bitmaps
        if (tr.type === "morph") {
          const m = morphScene(render(prevSlide), render(st.slide), timeMs / Math.max(1, tr.durationMs));
          return renderScene(m.scene, { scale, state: m.state, ...(signal ? { signal } : {}) }, fonts, deps.images);
        }
        // Both bitmaps come from the one-entry cache; compositeTransition only reads them (it writes a new bitmap)
        const { from, to } = transitionPair(prevSlide, st.slide, scale, signal);
        return compositeTransition(tr.type, from, to, timeMs / Math.max(1, tr.durationMs), tr.option);
      }
      // 2. Animations of this step's group, timed after the transition (the transition is over, so its two bitmaps can go)
      pair = undefined;
      return raster(st.slide, scale, st.click, timeMs - (tr && prevSlide !== undefined ? tr.durationMs : 0), signal);
    },
    customShows: () => [...deck.customShows.keys()],
  };

  return {
    kind: "slides", info,
    get warnings(): readonly Warning[] {
      const missing = fonts.missing(deck.fonts);
      return [...toWarnings(deck.warnings), ...(missing.length ? [{ code: "fonts-substituted" as const, count: missing.length }] : [])];
    },
    get missingFonts(): readonly string[] { return fonts.missing(deck.fonts); },
    slideCount: deck.slides.length,
    slideSize: deck.size,
    slideInfo(i): SlideInfo {
      check(i);
      const d = deck.slides[i]!;
      return { hidden: d.hidden, clickSteps: clickSteps(i), comments: d.comments, ...(d.title ? { title: d.title } : {}), ...(d.notes ? { notes: d.notes } : {}), ...(d.section ? { section: d.section } : {}), ...(d.transition ? { transition: d.transition } : {}) };
    },
    async render(req, signal) { return raster(req.slide, req.scale, req.step, Infinity, signal); },
    links: (i): readonly LinkRegion[] => render(i).links,
    textRuns: (i): readonly TextRun[] => render(i).runs,
    hitTest(i: number, pt: PointPt): Hit | undefined {
      // Top-most shape first (reverse z-order)
      const shapes = render(i).shapes;
      for (let k = shapes.length - 1; k >= 0; k--) {
        const s = shapes[k]!;
        if (pt.x >= s.rect.x && pt.x <= s.rect.x + s.rect.w && pt.y >= s.rect.y && pt.y <= s.rect.y + s.rect.h) return { shapeId: s.shapeId, ...(s.link ? { link: s.link } : {}) };
      }
      return undefined;
    },
    media: (i): readonly MediaItem[] => render(i).media,
    async find(query: string, opts: FindOptions, signal?: AbortSignal): Promise<readonly FindHit[]> {
      // Slide-ordered hits, capped by the caller and the engine limit, with glyph-edge rectangles
      const hits: FindHit[] = [];
      const max = Math.min(opts.maxResults ?? Infinity, deps.limits.maxSearchResults);
      for (let index = 0; index < deck.slides.length && hits.length < max; index++) {
        if (signal?.aborted) throw new CancelledError();
        // Exact rectangles from the character edges of each line
        for (const run of render(index).runs) for (const at of findInText(run.text, query, opts)) {
          const q = query.trim().replace(/\s+/g, " ");
          const x0 = run.edgesPt[at] ?? run.rect.x, x1 = run.edgesPt[Math.min(at + q.length, run.text.length)] ?? run.rect.x + run.rect.w;
          if (hits.length < max) hits.push({ kind: "paged", index, rect: { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h }, text: run.text.slice(at, at + q.length) });
        }
      }
      return hits;
    },
    outline(): readonly OutlineItem[] {
      const item = (index: number, level: number): OutlineItem => ({ title: deck.slides[index]!.title ?? `Slide ${index + 1}`, level, target: { kind: "slide", index }, children: [] });
      // With sections, slides are grouped under their section names
      if (deck.sections.length) return deck.sections.map((s) => ({ title: s.name, level: 1, target: { kind: "slide", index: s.slides[0] ?? 0 }, children: s.slides.map((i) => item(i, 2)) }));
      return buildOutlineTree(deck.slides.map((s, index) => ({ title: s.title ?? `Slide ${index + 1}`, level: 1, target: { kind: "slide", index } })));
    },
    show,
    dispose() {
      // Idempotent: drop cached renders
      if (disposed) return;
      disposed = true;
      cache.clear();
      pair = undefined;
      // The decoded pictures of this deck go back to the shared budget at once
      deps.images.release();
    },
  };
}
