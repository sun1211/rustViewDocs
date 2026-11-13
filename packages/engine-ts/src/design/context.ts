// What lowering shares between its parts: the environment of one screen, the walk's state, the op fields every op carries, page boxes and the
// conversion of a paint to the display list's paint.

import type { PictureKeeper } from "../image/picture-cache.js";
import type { TextRun } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import type { BlendMode, Clip, DisplayOp, ImageRef, OpBase, Paint, SoftMask } from "../pdf/display.js";
import { applyMatrix, type Matrix } from "../pdf/geometry.js";
import { gradientShading } from "./paint.js";
import type { DDocument, DPaint } from "./model.js";

/** A box [x0, y0, x1, y1]. */
export type Box = readonly [number, number, number, number];

/** What lowering shares across one screen. */
export interface Env {
  readonly doc: DDocument;
  readonly fonts: FontDb;
  /** Records an approximation or a skipped feature (the handle counts the distinct ones). */
  readonly note: (what: string) => void;
  /** Ops produced so far. */
  ops: number;
  readonly images: Map<string, ImageRef | undefined>;
  /** The engine's picture budget: a decoded image is kept there, once for the whole document, not once per lowered screen. */
  readonly pictures?: PictureKeeper | undefined;
  /** Text lines collected while lowering (for search and copy). */
  readonly runs: TextRun[];
  /** Screen size in points, for culling. */
  readonly width: number;
  readonly height: number;
}

/** The walk's state: the node-to-page matrix, the clip in force and the list being appended to. */
export interface State { readonly m: Matrix; readonly clip: Clip | undefined; readonly out: DisplayOp[] }

/** The fields every op carries, for the clip in force. */
export function base(s: State, alpha = 1, blend: BlendMode = "Normal", mask?: SoftMask): OpBase {
  return { clip: s.clip, alpha, blend, mask };
}

/** A box in node space as a page-space box under `m`. */
export function pageBox(b: Box, m: Matrix): Box {
  const pts = [applyMatrix(m, b[0], b[1]), applyMatrix(m, b[2], b[1]), applyMatrix(m, b[2], b[3]), applyMatrix(m, b[0], b[3])];
  return [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))];
}

/** Display colour 0..1 to bytes. */
export function bytes(c: { readonly r: number; readonly g: number; readonly b: number }): readonly [number, number, number] {
  return [Math.round(c.r * 255), Math.round(c.g * 255), Math.round(c.b * 255)];
}

/** A display-list paint for a fill or stroke paint on a `w` × `h` node under matrix `m`, with the alpha the op carries (images are made elsewhere). */
export function paintOf(p: DPaint, w: number, h: number, m: Matrix): { readonly paint: Paint; readonly alpha: number } | undefined {
  // Solid colours fold their alpha and opacity into the op's alpha; gradients carry theirs in the shader (node space → page by the node's matrix)
  if (p.t === "solid") return p.color.a * p.opacity > 0 ? { paint: { kind: "rgb", color: bytes(p.color) }, alpha: p.color.a * p.opacity } : undefined;
  if (p.t === "gradient") return p.stops.length > 0 && p.opacity > 0 ? { paint: { kind: "shader", shading: gradientShading(p, w, h), matrix: m }, alpha: 1 } : undefined;
  return undefined;
}
