// Internal vector display list for Word pages and slides (points). Rasterised by `render-scene.ts`; never exposed
// through the DocumentEngine contract (which returns bitmaps, ADR 0008).

export type { FontFile } from "@viewdocs/core";

/** Font request for a text item. */
export interface FontSpec { readonly family: string; readonly size: number; readonly bold: boolean; readonly italic: boolean }

/** A linear gradient (angle in degrees, 0 = left→right) with colour stops at positions 0..1. */
export interface Gradient { readonly angle: number; readonly stops: readonly { readonly pos: number; readonly color: string }[] }

/** How an underline is drawn: Word's w:u kinds reduced to the shapes that look different. */
export type UnderlineStyle = "single" | "words" | "double" | "thick" | "dotted" | "dashed" | "wavy";

/** A paint: a hex colour or a gradient. */
export type Paint = string | Gradient;

/** An outer shadow: offset and blur radius in points, colour with optional alpha (#rrggbbaa). */
export interface Shadow { readonly dx: number; readonly dy: number; readonly blur: number; readonly color: string }

/** A glow: a soft halo of `radius` points around the item's silhouette, colour with optional alpha. */
export interface Glow { readonly radius: number; readonly color: string }

/**
 * A reflection: the item mirrored below itself, `dist` points away, scaled vertically by `scale`, fading from
 * opacity `startA` to `endA` over the fraction `endPos` of its height, blurred by `blur` points.
 */
export interface Reflection { readonly blur: number; readonly startA: number; readonly endA: number; readonly endPos: number; readonly dist: number; readonly scale: number }

/** One display-list item. `shape` groups items for per-shape animation state (slides). */
export type SceneItem = (
  | { readonly type: "rect"; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly fill?: Paint; readonly stroke?: string; readonly strokeWidth?: number; readonly radius?: number; readonly dash?: boolean }
  | { readonly type: "line"; readonly x1: number; readonly y1: number; readonly x2: number; readonly y2: number; readonly color: string; readonly width: number; readonly dash?: boolean }
  | { readonly type: "path"; readonly d: string; readonly fill?: Paint; readonly stroke?: string; readonly strokeWidth?: number; readonly dash?: boolean }
  | {
      readonly type: "text"; readonly x: number; readonly y: number; readonly text: string; readonly font: FontSpec; readonly color: string;
      readonly width: number; readonly underline?: boolean; readonly strike?: boolean; readonly anchor?: "start" | "middle" | "end";
      /** Horizontal stretch of the glyphs about the start point (watermarks fitted to a box). */
      readonly stretch?: number;
      /** Extra space after each glyph, in points before the stretch (character spacing). */
      readonly tracking?: number;
      /** Underline look when `underline` is set (default single) and its colour (default the text colour). */
      readonly underlineStyle?: UnderlineStyle; readonly underlineColor?: string;
      /** Rotation in degrees (clockwise) about `origin` (watermarks). */
      readonly rotate?: number; readonly origin?: { readonly x: number; readonly y: number };
    }
  | {
      readonly type: "image"; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly mime: string; readonly bytes: Uint8Array;
      /** Source crop as fractions of the image (0..1), default the whole image. */
      readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number };
      /** Mirrored left-right / top-bottom (a flipped picture). */
      readonly flipH?: boolean; readonly flipV?: boolean;
      /** Opacity 0..1 of the picture (washed-out watermarks); default opaque. */
      readonly alpha?: number;
      /** Already-decoded pixels (metafile bitmaps); used instead of decoding `bytes`. */
      readonly pixels?: { readonly width: number; readonly height: number; readonly rgba: Uint8Array };
    }
) & {
  readonly shape?: number; readonly shadow?: Shadow; readonly glow?: Glow;
  /** Drawn only inside this box (scene points): text clipped at its text box's edge. */
  readonly clip?: BoxPt;
  /** Soft edges: the item fades out over this many points inside its outline. */
  readonly softEdge?: number;
  readonly reflection?: Reflection;
};

/** A page or slide. */
export interface Scene { readonly width: number; readonly height: number; readonly background?: string; readonly items: readonly SceneItem[] }

/** A rectangle in scene points. */
export interface BoxPt { readonly x: number; readonly y: number; readonly w: number; readonly h: number }

/**
 * Patterned reveal used by entrance/exit effects, evaluated in the shape's own space (u, v ∈ 0..1).
 * `inward` closes from the outside towards the centre instead of opening from it.
 */
export interface ShapeMask {
  readonly kind: "box" | "circle" | "diamond" | "plus" | "split" | "wheel" | "wedge" | "blinds" | "checker" | "bars" | "dissolve";
  /** Revealed fraction 0..1. */
  readonly frac: number;
  readonly inward?: boolean;
  /** Bands or bars run vertically (split, blinds, bars) / squares advance downwards (checker). */
  readonly vertical?: boolean;
  /** Number of wheel spokes. */
  readonly spokes?: number;
}

/** Per-shape animation state applied while rasterising (DeckCraft `anim::AnimState`). */
export interface ShapeState {
  readonly visible: boolean;
  readonly opacity: number;
  /** Offset in points. */
  readonly dx: number;
  readonly dy: number;
  /** Scale about the box centre. */
  readonly sx: number;
  readonly sy: number;
  /** Rotation in degrees, clockwise, about the box centre (images keep their orientation). */
  readonly rotate: number;
  /** Visible part as fractions of the box: [left, top, right, bottom]. Moves with the shape. */
  readonly clip?: readonly [number, number, number, number];
  readonly mask?: ShapeMask;
  /** The whole shape's box (pivot and clip reference); default the item's own box. */
  readonly box?: BoxPt;
  /** Colour emphases applied in order (fill colour change, darken, colour pulse, …). */
  readonly tints?: readonly Tint[];
}

/**
 * A colour emphasis: the shape's colours of `parts` are mixed by `f` (0..1) towards `color` ("to"), towards their own
 * grey ("gray") or towards their complement ("invert").
 */
export interface Tint { readonly op: "to" | "gray" | "invert"; readonly color?: string; readonly f: number; readonly parts: "fill" | "line" | "text" | "all" }
