// Live effects of an appearance as display-list group filters. Supported: Gaussian blur, drop shadow, outer and inner glow, feather.
// Every other effect id is skipped and reported once. Parameters and defaults follow the reference's effect catalogue; distances are
// document units, scaled to page units by the caller's matrix scale.
// Engine: $VECTORCRAFT effects::raster::raster_effects (RasterFx::{DropShadow, OuterGlow, InnerGlow, Feather, GaussianBlur}), catalog.rs (defaults),
// render::fx (σ = blur / 2; shadows and outer glows paint below the content, inner glows above it).

import type { BlendMode, GroupFilter } from "../pdf/display.js";
import type { Rgb } from "../pdf/colorspace.js";
import { parseHex } from "./color.js";
import { num, str, type VEffect } from "./model.js";

/** Blend modes by their lower-case effect parameter spelling. */
const MODES: Readonly<Record<string, BlendMode>> = {
  normal: "Normal", multiply: "Multiply", screen: "Screen", overlay: "Overlay", darken: "Darken", lighten: "Lighten", colordodge: "ColorDodge",
  colorburn: "ColorBurn", hardlight: "HardLight", softlight: "SoftLight", difference: "Difference", exclusion: "Exclusion",
};

/** A blend mode parameter: letters only, case-insensitive; unknown spellings use the fallback. */
function mode(v: unknown, fallback: BlendMode): BlendMode {
  // "color-dodge", "colorDodge" and "Color Dodge" all read as colordodge
  return MODES[str(v, "").toLowerCase().replace(/[^a-z]/g, "")] ?? fallback;
}

/** A `#rrggbb` colour parameter as bytes; the fallback when absent or malformed. */
function color(v: unknown, fallback: Rgb): Rgb {
  const c = parseHex(v);
  return c ? [Math.round(c[0] * 255), Math.round(c[1] * 255), Math.round(c[2] * 255)] : fallback;
}

/** A parameter clamped to a range (the reference clamps blur to 0..1000 and offsets to ±10 000). */
function param(p: Readonly<Record<string, unknown>>, key: string, d: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, num(p[key], d)));
}

/** The result of translating an effect list. */
export interface EffectFilters {
  /** Filters in stack order, distances in page units. */
  readonly filters: readonly GroupFilter[];
  /** Ids of visible effects that are not drawn. */
  readonly skipped: readonly string[];
  /** How far (page units) the filters paint beyond the content. */
  readonly reach: number;
}

/**
 * Translates effects into group filters. `scale` converts document units to page units (the matrix scale at the object).
 * Invisible effects are ignored.
 */
export function effectFilters(effects: readonly VEffect[], scale: number): EffectFilters {
  const filters: GroupFilter[] = [];
  const skipped: string[] = [];
  let reach = 0;
  for (const e of effects) {
    if (!e.visible) continue;
    const p = e.params;
    switch (e.id) {
      case "blur.gaussian": {
        // Blur of the whole object, σ = radius / 2
        const sigma = (param(p, "radius", 5, 0, 1000) / 2) * scale;
        filters.push({ kind: "blur", sigma });
        reach = Math.max(reach, 3 * sigma);
        break;
      }
      case "stylize.dropShadow": {
        // Offset copy of the alpha, blurred σ = blur / 2, below the content
        const sigma = (param(p, "blur", 5, 0, 1000) / 2) * scale;
        const dx = param(p, "x", 7, -1e4, 1e4) * scale, dy = param(p, "y", 7, -1e4, 1e4) * scale;
        filters.push({ kind: "shadow", dx, dy, sigma, color: color(p["color"], [0, 0, 0]), opacity: param(p, "opacity", 75, 0, 100) / 100, blend: mode(p["mode"], "Multiply") });
        reach = Math.max(reach, 3 * sigma + Math.max(Math.abs(dx), Math.abs(dy)));
        break;
      }
      case "stylize.outerGlow": {
        // The same without an offset (the glow's default colour is yellow and its mode screen)
        const sigma = (param(p, "blur", 5, 0, 1000) / 2) * scale;
        filters.push({ kind: "shadow", dx: 0, dy: 0, sigma, color: color(p["color"], [255, 255, 0]), opacity: param(p, "opacity", 75, 0, 100) / 100, blend: mode(p["mode"], "Screen") });
        reach = Math.max(reach, 3 * sigma);
        break;
      }
      case "stylize.innerGlow": {
        // Glow over the content, inside its outline, from the edge (default) or the centre
        const sigma = (param(p, "blur", 5, 0, 1000) / 2) * scale;
        filters.push({ kind: "innerGlow", sigma, color: color(p["color"], [255, 255, 255]), opacity: param(p, "opacity", 75, 0, 100) / 100, blend: mode(p["mode"], "Screen"), center: str(p["source"], "edge").toLowerCase() === "center" });
        break;
      }
      case "stylize.feather": {
        // The edge fades inward over about the radius
        filters.push({ kind: "feather", sigma: (param(p, "radius", 5, 0, 1000) / 2) * scale });
        break;
      }
      default: skipped.push(e.id);
    }
  }
  return { filters, skipped, reach };
}
