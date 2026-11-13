// The page display list: what the interpreter records and the rasteriser paints. Geometry is already in page space
// (points, origin top-left, y down), so one list serves every render scale and tile. Text is recorded separately as
// glyph placements (see text.ts) while the same pass draws glyph outlines as ordinary fills.
// Engine: $PDFCRAFT hayro-interpret device.rs (the Device trait: draw_path, draw_glyph, draw_image, push_clip_path,
// push_transparency_group, set_soft_mask, set_blend_mode); here the calls are recorded instead of painted at once.

import type { JpegScale } from "../image/jpeg.js";
import type { Rgb } from "./colorspace.js";
import type { PdfPath, Matrix } from "./geometry.js";

/** The separable blend modes drawn (others fall back to Normal). */
export type BlendMode = "Normal" | "Multiply" | "Screen" | "Overlay" | "Darken" | "Lighten" | "ColorDodge" | "ColorBurn" | "HardLight" | "SoftLight" | "Difference" | "Exclusion";

/** A clip: the current path intersected with the parent clip. */
export interface Clip {
  readonly path: PdfPath;
  readonly evenOdd: boolean;
  readonly parent: Clip | undefined;
}

/** A decoded image: straight-alpha RGBA. A stencil mask has zero colour and the coverage in alpha. */
export interface PdfImage { readonly width: number; readonly height: number; readonly stencil: boolean; readonly rgba: Uint8Array }

/** A lazily decoded image (decoding happens on the first paint, then it is kept for later renders). */
export interface ImageRef {
  readonly width: number;
  readonly height: number;
  /** Whether `get` can give the picture at a reduced size (a JPEG with no mask): the painter then asks for the reduction it needs. */
  readonly reducible?: boolean;
  /**
   * The decoded pixels, or undefined when the image cannot be decoded (then it is skipped). With `scaleDenom` above 1 and a
   * reducible image, the picture comes at 1/`scaleDenom` of its size in each direction (so the width and height of the result can be
   * smaller than `width` and `height`); any other image comes in full.
   */
  get(scaleDenom?: JpegScale): PdfImage | undefined;
}

/** A shading: colour at a point of its own space. Meshes carry triangles instead (see `MeshShading`). */
export interface FunctionShading {
  readonly kind: "function";
  /** Colour at a shading-space point (alpha 0 outside the shading). */
  colorAt(x: number, y: number): readonly [number, number, number, number];
  /** Shading-space bounding box from /BBox, if any. */
  readonly bbox: readonly [number, number, number, number] | undefined;
  /** Background colour painted where the shading has no value (pattern fills only). */
  readonly background: Rgb | undefined;
}

/** A triangle mesh shading (types 4–7 after patch subdivision): vertices x, y with RGB per vertex. */
export interface MeshShading {
  readonly kind: "mesh";
  /** Per triangle: x0 y0 r0 g0 b0 x1 y1 r1 g1 b1 x2 y2 r2 g2 b2. */
  readonly triangles: Float32Array;
  readonly bbox: readonly [number, number, number, number] | undefined;
  readonly background: Rgb | undefined;
}

/** Any shading. */
export type Shading = FunctionShading | MeshShading;

/** A tiling pattern: its cell content as ops in pattern space, repeated over the plane. */
export interface TilingPattern {
  readonly bbox: readonly [number, number, number, number];
  readonly xstep: number;
  readonly ystep: number;
  /** Pattern space → page space. */
  readonly matrix: Matrix;
  /** Cell content in pattern space. */
  readonly ops: readonly DisplayOp[];
  /** Uncoloured patterns (PaintType 2) take the colour of the fill that uses them. */
  readonly uncolored: boolean;
}

/** How a fill or stroke is coloured. A `shader` paint takes its colour from a function in its own space (gradients of vector art). */
export type Paint =
  | { readonly kind: "rgb"; readonly color: Rgb }
  | { readonly kind: "tiling"; readonly pattern: TilingPattern; readonly color: Rgb }
  | { readonly kind: "shader"; readonly shading: FunctionShading; readonly matrix: Matrix };

/** A soft mask from an ExtGState: a group of ops whose luminosity or alpha becomes the mask. */
export interface SoftMask {
  readonly luminosity: boolean;
  readonly ops: readonly DisplayOp[];
  /** Backdrop colour for luminosity masks (default black). */
  readonly backdrop: Rgb;
  /** The mask's value is reversed (vector art's Invert Mask); PDF soft masks leave it unset. */
  readonly invert?: boolean;
  /** Group bounding box in page space (fills outside it are masked out entirely). */
  readonly bounds: readonly [number, number, number, number] | undefined;
}

/** A filter run on a group's pixels. Distances are in page units (points); the rasteriser scales them to device pixels. */
export type GroupFilter =
  /** The content itself blurred with a Gaussian of `sigma` (Gaussian blur effect: sigma = radius / 2). */
  | { readonly kind: "blur"; readonly sigma: number }
  /**
   * A shadow under the content: its alpha moved by (dx, dy), grown by `spread` (shrunk when negative), blurred, painted in `color` at `opacity` with `blend`.
   * With `knockout` the shadow is removed where the content itself is opaque (a shadow that does not show behind its node).
   */
  | { readonly kind: "shadow"; readonly dx: number; readonly dy: number; readonly sigma: number; readonly color: Rgb; readonly opacity: number; readonly blend: BlendMode; readonly spread?: number; readonly knockout?: boolean }
  /** An inner shadow over the content, inside its outline: the outside moved by (dx, dy), grown by `spread`, blurred, kept inside the content's alpha. */
  | { readonly kind: "innerShadow"; readonly dx: number; readonly dy: number; readonly sigma: number; readonly spread: number; readonly color: Rgb; readonly opacity: number; readonly blend: BlendMode }
  /** A background blur: what is already drawn under `shape` (page space) is blurred with σ = `sigma` and drawn under the content, inside the shape. */
  | { readonly kind: "backdropBlur"; readonly sigma: number; readonly shape: PdfPath; readonly evenOdd: boolean }
  /** An inner glow over the content, inside its outline: the inverse alpha blurred (from the edge) or the alpha blurred (from the centre). */
  | { readonly kind: "innerGlow"; readonly sigma: number; readonly color: Rgb; readonly opacity: number; readonly blend: BlendMode; readonly center: boolean }
  /** The content's edge faded inward: its alpha multiplied by the alpha blurred inside the outline. */
  | { readonly kind: "feather"; readonly sigma: number };

/** Fields every op carries: the clip, constant alpha, blend mode and soft mask in force when it was recorded. */
export interface OpBase {
  readonly clip: Clip | undefined;
  readonly alpha: number;
  readonly blend: BlendMode;
  readonly mask: SoftMask | undefined;
}

/** A drawing operation. */
export type DisplayOp =
  | (OpBase & { readonly t: "fill"; readonly path: PdfPath; readonly evenOdd: boolean; readonly paint: Paint })
  | (OpBase & {
      readonly t: "stroke"; readonly path: PdfPath; readonly width: number; readonly cap: number; readonly join: number; readonly miter: number;
      readonly dash: readonly number[]; readonly phase: number; readonly paint: Paint;
    })
  | (OpBase & { readonly t: "image"; readonly image: ImageRef; readonly matrix: Matrix; readonly color: Rgb; readonly interpolate: boolean })
  | (OpBase & { readonly t: "shade"; readonly shading: Shading; readonly matrix: Matrix })
  /**
   * A transparency group: `ops` are drawn onto a transparent layer, the filters run on it, and the layer is composited with this
   * op's alpha, blend mode, clip and mask. `bounds` (page space) limits the layer when the caller knows the content's extent.
   */
  | (OpBase & { readonly t: "group"; readonly ops: readonly DisplayOp[]; readonly filters: readonly GroupFilter[]; readonly bounds: readonly [number, number, number, number] | undefined })
  /**
   * A boolean operation: the alpha of each operand (drawn from `operands`) is combined (`union`, `subtract`: the first minus the rest, `intersect`, `exclude`: odd coverage),
   * and `content` (the boolean node's own fills) is drawn through the combined alpha.
   */
  | (OpBase & { readonly t: "boolean"; readonly op: "union" | "subtract" | "intersect" | "exclude"; readonly operands: readonly (readonly DisplayOp[])[]; readonly content: readonly DisplayOp[]; readonly bounds: readonly [number, number, number, number] | undefined });

/** A fully interpreted page. */
export interface PageDisplay {
  /** Page size in points. */
  readonly width: number;
  readonly height: number;
  readonly ops: readonly DisplayOp[];
}
