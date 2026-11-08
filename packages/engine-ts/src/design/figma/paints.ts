// Figma paints, strokes, effects and blend modes as the design model's: solid colours, the four gradient kinds through the paint transform (unit box to
// gradient space), image paints by hash, strokes with their per-side weights, shadows and blurs. What the viewer does not draw is noted.
// Engine: $FIGCRAFT format (fig/map/paint: paint, stroke, effect; gradient handles from the paint transform).

import type { BlendMode } from "../../pdf/display.js";
import { invertMatrix, applyMatrix } from "../../pdf/geometry.js";
import { arr, isRec, num, str } from "../../vector/model.js";
import type { DEffect, DPaint, DStroke } from "../model.js";
import { colorOf, matrixOf, vec, type K } from "./values.js";

/** Figma blend modes the display list has; the rest draw as Normal (and are noted). */
const BLENDS: Readonly<Record<string, BlendMode>> = {
  NORMAL: "Normal", MULTIPLY: "Multiply", SCREEN: "Screen", OVERLAY: "Overlay", DARKEN: "Darken", LIGHTEN: "Lighten", COLOR_DODGE: "ColorDodge",
  COLOR_BURN: "ColorBurn", HARD_LIGHT: "HardLight", SOFT_LIGHT: "SoftLight", DIFFERENCE: "Difference", EXCLUSION: "Exclusion",
};

/** A blend mode; pass-through and absent are Normal, unsupported ones are noted. */
export function blendOf(v: unknown, notes: Set<string>): BlendMode {
  // Absent, Normal and the pass-through of groups are plain
  const name = str(v, "NORMAL");
  const b = BLENDS[name];
  if (b) return b;
  if (name !== "PASS_THROUGH" && name !== "UNSET") notes.add(`blend-mode:${name.toLowerCase()}`);
  return "Normal";
}

/** The lowercase hex of an image hash (bytes); undefined when it is empty or longer than any a file names. */
export function hashHex(v: unknown): string | undefined {
  // A hash is raw bytes in the file; a name is its hex spelling
  if (!(v instanceof Uint8Array) || v.length === 0 || v.length > 64) return undefined;
  let s = "";
  for (const b of v) s += b.toString(16).padStart(2, "0");
  return s;
}

/** What paint mapping needs from the scene: the embedded image bytes by blob index (for pasted files), recorded by hash. */
export interface PaintEnv {
  readonly notes: Set<string>;
  /** Bytes of the blob at an index (a bare canvas carries its images inside the message). */
  readonly blobBytes: (index: number) => Uint8Array | undefined;
  /** Records the bytes of an image that travels inside the message. */
  readonly embed: (hash: string, bytes: Uint8Array) => void;
}

/** One paint; undefined when it is hidden or of a kind that does not paint. */
function paintOf(p: unknown, env: PaintEnv): DPaint | undefined {
  // 1. Hidden paints and common fields
  if (!isRec(p) || p["visible"] === false) return undefined;
  const opacity = Math.min(1, Math.max(0, num(p["opacity"], 1)));
  const blend = blendOf(p["blendMode"], env.notes);
  const type = str(p["type"], "");
  if (type === "SOLID") return { t: "solid", color: colorOf(p["color"]), opacity, blend };
  // 2. Gradients: stops, and the handles as the paint transform's inverse of three points of gradient space
  if (type.startsWith("GRADIENT_")) {
    const kind = type === "GRADIENT_RADIAL" ? "radial" : type === "GRADIENT_ANGULAR" ? "angular" : type === "GRADIENT_DIAMOND" ? "diamond" : "linear";
    const t = matrixOf(p["transform"]);
    const inv = (t && invertMatrix(t)) ?? [1, 0, 0, 1, 0, 0] as const;
    const pts: readonly (readonly [number, number])[] = kind === "linear" ? [[0, 0.5], [1, 0.5], [0, 1]] : [[0.5, 0.5], [1, 0.5], [0.5, 1]];
    const [from, to, width] = pts.map(([x, y]) => applyMatrix(inv, x, y) as readonly [number, number]) as [readonly [number, number], readonly [number, number], readonly [number, number]];
    const stops = arr(p["stops"]).slice(0, 512).filter(isRec).map((s) => ({ pos: num(s["position"], 0), color: colorOf(s["color"]) }));
    return { t: "gradient", kind, stops, from, to, width, opacity, blend };
  }
  // 3. Images by hash; the bytes come from the archive, or from the message for a pasted file
  if (type === "IMAGE") {
    const image = isRec(p["image"]) ? p["image"] : undefined;
    const hash = hashHex(image?.["hash"]);
    if (!hash) { env.notes.add("image-missing"); return undefined; }
    const blob = num(image?.["dataBlob"], -1);
    const embedded = blob >= 0 ? env.blobBytes(blob) : undefined;
    if (embedded && embedded.length > 0) env.embed(hash, embedded);
    const mode = str(p["imageScaleMode"], "FILL");
    return { t: "image", hash, mode: mode === "FIT" ? "fit" : mode === "TILE" ? "tile" : mode === "STRETCH" ? "stretch" : "fill", opacity, blend };
  }
  // Videos, emoji and the rest are not drawn
  env.notes.add(`paint:${type.toLowerCase() || "unknown"}`);
  return undefined;
}

/** A list of paints (the first is the bottom one); at most 64 per node. */
export function paintsOf(v: unknown, env: PaintEnv): readonly DPaint[] {
  const out: DPaint[] = [];
  for (const p of arr(v).slice(0, 64)) { const r = paintOf(p, env); if (r) out.push(r); }
  return out;
}

/** The stroke settings of a node. */
export function strokeOf(side: (k: string) => unknown, hasSides: boolean): DStroke {
  // The file's upper-case names become the model's
  const align = str(side("strokeAlign"), "INSIDE");
  const join = str(side("strokeJoin"), "MITER");
  const cap = str(side("strokeCap"), "NONE");
  // Per-side weights are never negative
  const w = (k: string): number => Math.max(0, num(side(k), 0));
  return {
    weight: Math.max(0, num(side("strokeWeight"), 1)),
    align: align === "CENTER" ? "center" : align === "OUTSIDE" ? "outside" : "inside",
    sides: hasSides ? [w("borderTopWeight"), w("borderRightWeight"), w("borderBottomWeight"), w("borderLeftWeight")] : undefined,
    capStart: cap.toLowerCase(), capEnd: cap.toLowerCase(),
    join: join === "ROUND" ? "round" : join === "BEVEL" ? "bevel" : "miter",
    miter: Math.max(1, num(side("miterLimit"), 4)),
    dashes: arr(side("dashPattern")).filter((d): d is number => typeof d === "number" && Number.isFinite(d) && d >= 0).slice(0, 12),
  };
}

/** The effects of a node: shadows, layer blur and background blur are drawn; grain, noise, texture and glass are noted. */
export function effectsOf(v: unknown, notes: Set<string>): readonly DEffect[] {
  // At most 32 effects; hidden ones are skipped
  const out: DEffect[] = [];
  for (const e of arr(v).slice(0, 32)) {
    if (!isRec(e) || e["visible"] === false) continue;
    const type = str(e["type"], "");
    // Shadows and blurs share the radius field
    const radius = Math.max(0, num(e["radius"], 0));
    const progressive = str(e["blurOpType"], "NORMAL") === "PROGRESSIVE";
    if (type === "DROP_SHADOW" || type === "INNER_SHADOW") {
      const off = vec(e["offset"]);
      out.push({ t: type === "DROP_SHADOW" ? "dropShadow" : "innerShadow", color: colorOf(e["color"]), dx: off[0], dy: off[1], radius, spread: num(e["spread"], 0), blend: blendOf(e["blendMode"], notes), showBehind: e["showShadowBehindNode"] === true });
    } else if (type === "FOREGROUND_BLUR" || type === "BACKGROUND_BLUR") {
      out.push({ t: type === "FOREGROUND_BLUR" ? "layerBlur" : "backgroundBlur", radius });
      if (progressive) notes.add("progressive-blur");
    } else {
      // Grain, noise, texture and glass are reported, not drawn
      out.push({ t: "other", type });
      notes.add(`effect:${type.toLowerCase()}`);
    }
  }
  return out;
}

/** Re-exported so callers read a record without importing the helper module. */
export type { K };
