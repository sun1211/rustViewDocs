// Internal vector display list for Word pages and slides (points). Rasterised by `render-scene.ts`; never exposed
// through the DocumentEngine contract (which returns bitmaps, ADR 0008).

export type { FontFile } from "@viewdocs/core";

/** Font request for a text item. */
export interface FontSpec { readonly family: string; readonly size: number; readonly bold: boolean; readonly italic: boolean }

/** A linear gradient (angle in degrees, 0 = left→right) with colour stops at positions 0..1. */
export interface Gradient { readonly angle: number; readonly stops: readonly { readonly pos: number; readonly color: string }[] }

/** A paint: a hex colour or a gradient. */
export type Paint = string | Gradient;

/** One display-list item. `shape` groups items for per-shape animation state (slides). */
export type SceneItem = (
  | { readonly type: "rect"; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly fill?: Paint; readonly stroke?: string; readonly strokeWidth?: number; readonly radius?: number; readonly dash?: boolean }
  | { readonly type: "line"; readonly x1: number; readonly y1: number; readonly x2: number; readonly y2: number; readonly color: string; readonly width: number; readonly dash?: boolean }
  | { readonly type: "path"; readonly d: string; readonly fill?: Paint; readonly stroke?: string; readonly strokeWidth?: number; readonly dash?: boolean }
  | {
      readonly type: "text"; readonly x: number; readonly y: number; readonly text: string; readonly font: FontSpec; readonly color: string;
      readonly width: number; readonly underline?: boolean; readonly strike?: boolean; readonly anchor?: "start" | "middle" | "end";
    }
  | {
      readonly type: "image"; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly mime: string; readonly bytes: Uint8Array;
      /** Source crop as fractions of the image (0..1), default the whole image. */
      readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number };
    }
) & { readonly shape?: number };

/** A page or slide. */
export interface Scene { readonly width: number; readonly height: number; readonly background?: string; readonly items: readonly SceneItem[] }

/** Per-shape animation state applied while rasterising (DeckCraft `RenderOpts.state`). */
export interface ShapeState {
  readonly visible: boolean;
  readonly opacity: number;
  readonly dx: number;
  readonly dy: number;
  readonly scale: number;
  /** Visible fraction for wipe effects (0..1) and its direction. */
  readonly reveal?: { readonly frac: number; readonly from: "left" | "right" | "top" | "bottom" };
}
