// What lowering shares between its parts: the environment of one artboard, the walk's state, the op fields every op carries, page boxes
// and the conversion of a paint to the display list's paint. Split from `lower.ts` so that text drawing can use it without a cycle.

import type { PictureKeeper } from "../image/picture-cache.js";
import type { Rgb } from "../pdf/colorspace.js";
import type { BlendMode, Clip, DisplayOp, ImageRef, OpBase, Paint, SoftMask } from "../pdf/display.js";
import { applyMatrix, type Matrix } from "../pdf/geometry.js";
import type { FontDb } from "../fonts/font-db.js";
import { fitGeom, gradientShading } from "./gradient.js";
import type { Rgb01, VDocument, VGradient, VNode, VPaint } from "./model.js";

/** A box [x0, y0, x1, y1]. */
export type Box = readonly [number, number, number, number];

/** What lowering shares across one artboard: the document, the notes, budgets and caches. */
export interface Env {
  readonly doc: VDocument;
  /** Records an approximation or a skipped feature (the handle counts the distinct ones). */
  readonly note: (what: string) => void;
  /** Ops produced so far. */
  ops: number;
  /** Repeat instances drawn so far. */
  repeats: number;
  /** Symbol nesting. */
  symbolDepth: number;
  readonly boxes: WeakMap<VNode, Box | undefined>;
  readonly images: Map<string, ImageRef | undefined>;
  /** The engine's picture budget: a decoded image is kept there, once for the whole document, not once per lowered artboard. */
  readonly pictures?: PictureKeeper | undefined;
  /** Tiling paints already made, by pattern name and placement (one object per pattern so the rasteriser renders its cell once). */
  readonly patterns: Map<string, Paint | undefined>;
  /** The fonts text is drawn from. */
  readonly fonts: FontDb;
  /** Artboard size in points, for culling. */
  readonly width: number;
  readonly height: number;
}

/** The walk's state: the document-to-page matrix, the clip in force and the list being appended to. */
export interface State { readonly m: Matrix; readonly clip: Clip | undefined; readonly out: DisplayOp[] }

/** Display colour 0..1 to bytes. */
export function bytes(c: Rgb01): Rgb {
  return [Math.round(c[0] * 255), Math.round(c[1] * 255), Math.round(c[2] * 255)];
}

/** The fields every op carries, for the clip in force. */
export function base(s: State, alpha = 1, blend: BlendMode = "Normal", mask?: SoftMask): OpBase {
  return { clip: s.clip, alpha, blend, mask };
}

/** A document-space box as a page-space box under `m`. */
export function pageBox(b: Box, m: Matrix): Box {
  const pts = [applyMatrix(m, b[0], b[1]), applyMatrix(m, b[2], b[1]), applyMatrix(m, b[2], b[3]), applyMatrix(m, b[0], b[3])];
  return [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))];
}

// ---- paints ---------------------------------------------------------------------------------------------------

/** The paint of a fill or stroke over an object whose document-space box is `box`; undefined when nothing is painted. */
export function paintOf(env: Env, p: VPaint, box: Box | undefined, s: State): Paint | undefined {
  switch (p.t) {
    case "none": return undefined;
    case "solid": return { kind: "rgb", color: bytes(p.rgb) };
    case "gradient": {
      // An unplaced gradient is fitted to the object's box at its angle; a placed one keeps its own geometry. The shading is in
      // document space, so its matrix to the page is the walk's matrix
      const g: VGradient = p.gradient;
      if (g.stops.length === 0) return undefined;
      const geom = p.geom ?? fitGeom(g.kind, box ?? [0, 0, 1, 1], p.angle);
      return { kind: "shader", shading: gradientShading(g, geom), matrix: s.m };
    }
    case "pattern": env.note("pattern-fill"); return undefined;
  }
}

