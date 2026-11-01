// Slides-kind types (DeckCraft `SlideInfo`, `anim::ShowState`, transitions, media).

import type { RectPt } from "./units.js";

/** A slide transition as stored in the file. */
export interface TransitionInfo {
  readonly type: string;
  readonly durationMs: number;
  readonly advanceOnClick: boolean;
  /** Variant as read from the file: orientation and direction (`vert-out`, `l`, `ru`), spokes, `throughBlack`. */
  readonly option?: string;
  readonly advanceAfterMs?: number;
}

/** Per-slide metadata. Notes and titles are document content (never logged). */
export interface SlideInfo {
  readonly title?: string;
  readonly hidden: boolean;
  readonly notes?: string;
  readonly section?: string;
  readonly transition?: TransitionInfo;
  /** Number of click steps (animation builds); 0 means the slide shows complete at once. */
  readonly clickSteps: number;
  readonly comments: readonly { readonly author?: string; readonly text: string }[];
}

/** Render a slide; `step` = how many click steps are applied (undefined = fully built, the normal view). */
export interface SlideRenderRequest { readonly slide: number; readonly scale: number; readonly step?: number }

/** Embedded audio or video; played by the UI, never by the engine (DeckCraft §7). */
export interface MediaItem {
  readonly id: string;
  readonly kind: "audio" | "video";
  readonly mime: string;
  readonly rect: RectPt;
  readonly bytes: Uint8Array;
}

/** Where a running slide show is. */
export interface ShowStep {
  readonly slide: number;
  /** Clicks already applied on this slide (0..clicks). */
  readonly click: number;
  readonly clicks: number;
  /** Transition into this slide (only on the step that enters it). */
  readonly transition?: TransitionInfo;
  /** Duration of the animations of this step in ms (0 when nothing animates). */
  readonly durationMs: number;
  /** Auto-advance after this many ms (rehearsed timing or "after" transition), if any. */
  readonly autoAdvanceMs?: number;
}

/** Options for starting a show. */
export interface ShowStartOptions { readonly fromSlide?: number; readonly customShow?: string; readonly showHidden?: boolean; readonly loop?: boolean }
