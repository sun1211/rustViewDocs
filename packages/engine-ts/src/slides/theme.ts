// Theme colours/fonts, colour resolution, fills and lines for DrawingML.

import { attr, kid, kids, numAttr, path, type XNode } from "../package/xml.js";
import { applyLum, hex6, mix } from "../color.js";
import type { Gradient } from "../scene/scene.js";

export interface Theme { colors: Record<string, string>; major: string; minor: string; clrMap: Record<string, string> }

const SCHEME = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
const FALLBACK = ["000000", "ffffff", "44546a", "e7e6e6", "4472c4", "ed7d31", "a5a5a5", "ffc000", "5b9bd5", "70ad47", "0563c1", "954f72"];
const PRESET: Record<string, string> = { black: "#000000", white: "#ffffff", red: "#ff0000", green: "#008000", blue: "#0000ff", yellow: "#ffff00", gray: "#808080", grey: "#808080", orange: "#ffa500", purple: "#800080" };

export function parseTheme(x: XNode | undefined, clrMapNode: XNode | undefined): Theme {
  // Theme colours by scheme name (dk1, lt1, accent1 ...), with Office defaults for missing entries
  const colors: Record<string, string> = {};
  const scheme = path(x, "themeElements", "clrScheme");
  SCHEME.forEach((n, i) => {
    const el = kids(kid(scheme, n))[0];
    colors[n] = hex6(attr(el, "val") ?? attr(el, "lastClr")) ?? `#${FALLBACK[i]}`;
  });
  const fonts = path(x, "themeElements", "fontScheme");
  // The slide master maps logical names (bg1, tx1) to scheme colours; overridable per layout
  const clrMap: Record<string, string> = { bg1: "lt1", tx1: "dk1", bg2: "lt2", tx2: "dk2" };
  if (clrMapNode) for (const [k, v] of Object.entries(clrMapNode.attrs)) clrMap[k] = v;
  return {
    colors, clrMap,
    major: attr(path(fonts, "majorFont", "latin"), "typeface") || "Calibri Light",
    minor: attr(path(fonts, "minorFont", "latin"), "typeface") || "Calibri",
  };
}

export function schemeColor(t: Theme, name: string): string | undefined {
  const mapped = t.clrMap[name] ?? name;
  return t.colors[mapped];
}

/** Resolves an element that contains a colour child (srgbClr, schemeClr, ...) with its modifiers. */
export function colorOf(holder: XNode | undefined, t: Theme, phClr?: string): string | undefined {
  // The colour is the first colour-typed child (srgbClr, schemeClr, sysClr, ...)
  const c = kids(holder).find((k) => ["srgbClr", "schemeClr", "sysClr", "prstClr", "scrgbClr", "hslClr"].includes(k.name));
  if (!c) return undefined;
  let base: string | undefined;
  switch (c.name) {
    // Explicit hex colour
    case "srgbClr": base = hex6(attr(c, "val")); break;
    case "sysClr": base = hex6(attr(c, "lastClr")) ?? (attr(c, "val") === "window" ? "#ffffff" : "#000000"); break;
    case "prstClr": base = PRESET[attr(c, "val") ?? ""] ?? "#000000"; break;
    // Theme reference; "phClr" means the colour supplied by the context (e.g. a style reference)
    case "schemeClr": { const v = attr(c, "val") ?? ""; base = v === "phClr" ? phClr : schemeColor(t, v); break; }
    default: base = undefined;
  }
  if (!base) return undefined;
  let alpha: number | undefined;
  // Colour transforms in order: lumMod/lumOff (lightness), tint (towards white), shade (towards black), alpha
  for (const m of kids(c)) {
    const v = (numAttr(m, "val") ?? 100000) / 100000;
    if (m.name === "lumMod") base = applyLum(base, v, 0);
    else if (m.name === "lumOff") base = applyLum(base, 1, v);
    else if (m.name === "tint") base = mix(base, "#ffffff", 1 - v);
    else if (m.name === "shade") base = mix(base, "#000000", 1 - v);
    else if (m.name === "alpha") alpha = v;
  }
  // Alpha is appended as an 8-digit hex colour
  if (alpha !== undefined && alpha < 1) base += Math.round(alpha * 255).toString(16).padStart(2, "0");
  return base;
}

/** A shape fill: solid, linear gradient, picture (by relationship id), or explicitly none; undefined = not specified. */
export type Fill =
  | { readonly kind: "solid"; readonly color: string }
  | { readonly kind: "gradient"; readonly gradient: Gradient }
  | { readonly kind: "picture"; readonly rid: string; readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number } }
  | { readonly kind: "none" }
  | undefined;

/** Fill from a spPr-like node. The first fill element decides. */
export function fillOf(sp: XNode | undefined, t: Theme, phClr?: string): Fill {
  if (!sp) return undefined;
  for (const k of kids(sp)) {
    if (k.name === "noFill") return { kind: "none" };
    // Solid colour (with theme/transform resolution)
    if (k.name === "solidFill") { const c = colorOf(k, t, phClr); return c ? { kind: "solid", color: c } : undefined; }
    if (k.name === "gradFill") {
      // Linear gradient: angle in 60000ths of a degree, stop positions in 1/1000 of a percent
      const stops = kids(kid(k, "gsLst"), "gs").flatMap((g) => { const c = colorOf(g, t, phClr); return c ? [{ pos: (numAttr(g, "pos") ?? 0) / 100000, color: c }] : []; });
      if (stops.length === 0) return undefined;
      if (stops.length === 1) return { kind: "solid", color: stops[0]!.color };
      return { kind: "gradient", gradient: { angle: (numAttr(kid(k, "lin"), "ang") ?? 0) / 60000, stops } };
    }
    if (k.name === "blipFill") {
      // Picture fill: the image comes from the part's relationships
      const rid = attr(kid(k, "blip"), "embed");
      const sr = kid(k, "srcRect");
      if (rid) return { kind: "picture", rid, ...(sr ? { crop: { l: (numAttr(sr, "l") ?? 0) / 100000, t: (numAttr(sr, "t") ?? 0) / 100000, r: (numAttr(sr, "r") ?? 0) / 100000, b: (numAttr(sr, "b") ?? 0) / 100000 } } : {}) };
    }
    // Pattern fills are approximated by their foreground colour
    if (k.name === "pattFill") { const c = colorOf(kid(k, "fgClr"), t, phClr); return c ? { kind: "solid", color: c } : undefined; }
  }
  return undefined;
}

/** Line (outline) properties, including arrowheads at either end. */
export interface LineSpec { color?: string | undefined; width: number; dash: boolean; none: boolean; head?: string | undefined; tail?: string | undefined }

export function lineOf(spPr: XNode | undefined, t: Theme, styleColor?: string): LineSpec | undefined {
  const ln = kid(spPr, "ln");
  if (!ln) return undefined;
  // Explicit "no line"
  if (kid(ln, "noFill")) return { width: 0, dash: false, none: true };
  const fill = kid(ln, "solidFill");
  // Arrowheads at the start (head) and end (tail) of lines and connectors
  const head = attr(kid(ln, "headEnd"), "type"), tail = attr(kid(ln, "tailEnd"), "type");
  return {
    color: fill ? colorOf(fill, t, styleColor) : styleColor,
    // Width in EMU (12700 per point)
    width: (numAttr(ln, "w") ?? 12700) / 12700,
    // Any dash preset other than solid is drawn dashed
    dash: !!kid(ln, "prstDash") && attr(kid(ln, "prstDash"), "val") !== "solid",
    none: false,
    ...(head && head !== "none" ? { head } : {}), ...(tail && tail !== "none" ? { tail } : {}),
  };
}
