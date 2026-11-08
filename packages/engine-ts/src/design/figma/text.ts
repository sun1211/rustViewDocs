// Figma text. A file written by a recent editor stores the layout of every text node (`derivedTextData`): one outline per glyph with its place on the
// baseline, the baselines, decoration rectangles and the offset of every character, so text is drawn exactly as designed with no font involved. Older files
// and text whose stored layout is stale carry only the style: that goes to the design engine's own layout with the substitute font.
// Engine: $FIGCRAFT format (fig/map/text: text_style, saved_line_starts; derivedTextData is read here, the reference re-lays out).

import { PdfPath } from "../../pdf/geometry.js";
import { appendPath } from "../../vector/text.js";
import { arr, isRec, num, str } from "../../vector/model.js";
import type { DPaint, DStoredLine, DStoredText, DText } from "../model.js";
import { paintsOf, type PaintEnv } from "./paints.js";
import { vec, type View } from "./values.js";

/** Most glyphs and lines read from one text node. */
const MAX_GLYPHS = 50_000;
const MAX_LINES = 5_000;

/** The text style of a node for the design engine's own layout (the fallback when no layout is stored). */
export function textStyleOf(view: View): DText {
  // The characters and the font of the node
  const td = view.rec("textData");
  const font = view.rec("fontName");
  // Line height: Figma writes PIXELS, PERCENT (of the font's own line height, 100 is automatic) and RAW (a multiple of the size)
  const lh = view.get("lineHeight");
  const units = isRec(lh) ? str(lh["units"], "").toUpperCase() : "";
  const value = isRec(lh) ? num(lh["value"], 100) : 100;
  const lineHeight = !isRec(lh) || (units === "PERCENT" && Math.abs(value - 100) < 1e-6) ? { unit: "auto", value: 0 } : units === "PIXELS" ? { unit: "pixels", value } : units === "RAW" ? { unit: "percent", value: value * 100 } : { unit: "percent", value: value * 1.21 };
  const ls = view.get("letterSpacing");
  // Alignment words arrive in capitals
  const h = view.str("textAlignHorizontal", "LEFT").toLowerCase(), v = view.str("textAlignVertical", "TOP").toLowerCase();
  const auto = view.str("textAutoResize", "NONE");
  return {
    characters: str(td?.["characters"], "").slice(0, 100_000),
    family: str(font?.["family"], "Inter"), weightName: str(font?.["style"], "Regular"),
    size: Math.min(1000, Math.max(0.1, view.num("fontSize", 12))),
    lineHeight,
    letterSpacing: isRec(ls) ? { unit: str(ls["units"], "PERCENT").toUpperCase() === "PIXELS" ? "pixels" : "percent", value: num(ls["value"], 0) } : { unit: "percent", value: 0 },
    decoration: view.str("textDecoration", "NONE").toLowerCase().replace("strikethrough", "strike"), textCase: view.str("textCase", "ORIGINAL").toLowerCase(),
    alignH: h === "center" ? "center" : h === "right" ? "right" : h.startsWith("just") ? "justified" : "left",
    alignV: v === "center" ? "center" : v === "bottom" ? "bottom" : "top",
    autoResize: auto === "WIDTH_AND_HEIGHT" ? "widthAndHeight" : auto === "HEIGHT" ? "height" : "none",
    stored: undefined,
  };
}

/** One style override entry of the text's table, by its id. */
function styleEntries(td: Readonly<Record<string, unknown>> | undefined): ReadonlyMap<number, Readonly<Record<string, unknown>>> {
  const m = new Map<number, Readonly<Record<string, unknown>>>();
  for (const e of arr(td?.["styleOverrideTable"]).slice(0, 4096)) if (isRec(e)) m.set(num(e["styleID"], -1), e);
  return m;
}

/** The layout stored with a text node, or undefined when there is none or it is stale (laid out for other characters than the node has now). */
export function storedTextOf(view: View, glyphPath: (blob: number) => PdfPath | undefined, env: PaintEnv): DStoredText | undefined {
  // 1. The stored layout must exist, and must not sit below the layer that set the characters (an override changed them since)
  const d = view.rec("derivedTextData");
  const glyphs = arr(d?.["glyphs"]);
  if (!d || glyphs.length === 0 || view.top("derivedTextData") < view.top("textData")) return undefined;
  const td = view.rec("textData");
  const chars = str(td?.["characters"], "");
  const ids = arr(td?.["characterStyleIDs"]);
  const entries = styleEntries(td);
  // 2. Glyph outlines under the matrix of the glyph (em units, y up, scaled by the size at the baseline position), grouped by character style
  const paths = new Map<number, PdfPath>();
  const part = (style: number): PdfPath => { let p = paths.get(style); if (!p) { p = new PdfPath(); paths.set(style, p); } return p; };
  for (const g of glyphs.slice(0, MAX_GLYPHS)) {
    if (!isRec(g)) continue;
    const outline = glyphPath(num(g["commandsBlob"], -1));
    if (!outline || outline.empty) continue;
    const at = vec(g["position"]), fs = num(g["fontSize"], 0);
    if (!(fs > 0)) continue;
    if (num(g["rotation"], 0) !== 0) env.notes.add("glyph-rotation");
    appendPath(part(num(ids[Math.floor(num(g["firstCharacter"], 0))], 0)), outline, [fs, 0, 0, -fs, at[0], at[1]]);
  }
  // 3. Decorations (underline, strike-through): rectangles in the paint of their style
  for (const dec of arr(d["decorations"]).slice(0, 256)) {
    if (!isRec(dec)) continue;
    const p = part(num(dec["styleID"], 0));
    for (const r of arr(dec["rects"]).slice(0, 512)) {
      if (!isRec(r)) continue;
      const x = num(r["x"], 0), y = num(r["y"], 0), w = num(r["w"], 0), h = num(r["h"], 0);
      if (w > 0 && h > 0) { p.moveTo(x, y); p.lineTo(x + w, y); p.lineTo(x + w, y + h); p.lineTo(x, y + h); p.close(); }
    }
  }
  // 4. Each part with the fills of its style (the node's own when the style sets none)
  const parts: { path: PdfPath; fills: readonly DPaint[] | undefined }[] = [];
  for (const [style, path] of paths) {
    const own = entries.get(style)?.["fillPaints"];
    parts.push({ path, fills: own !== undefined ? paintsOf(own, env) : undefined });
  }
  return { parts, lines: linesOf(chars, d) };
}

/** The lines of stored text: each baseline's characters and the x of each UTF-16 unit, from the stored offsets. */
function linesOf(chars: string, d: Readonly<Record<string, unknown>>): readonly DStoredLine[] {
  // The stored x of each character, by its UTF-16 index
  const offsets = arr(d["logicalIndexToCharacterOffsetMap"]);
  const out: DStoredLine[] = [];
  for (const b of arr(d["baselines"]).slice(0, MAX_LINES)) {
    if (!isRec(b)) continue;
    // 1. The line's characters, without its line break and trailing spaces
    const first = Math.max(0, Math.floor(num(b["firstCharacter"], 0))), end = Math.min(chars.length, Math.floor(num(b["endCharacter"], chars.length)));
    const text = chars.slice(first, end).replace(/[\r\n\u2028\u2029]+$/, "").replace(/\s+$/, "");
    if (text.length === 0 || end <= first) continue;
    // 2. Edges: the stored start of each character, then the end of the line; never moving backwards
    const at = vec(b["position"]), width = num(b["width"], 0), lineEnd = at[0] + width;
    const edges: number[] = [];
    for (let i = 0; i < text.length; i++) {
      const x = num(offsets[first + i], edges.length > 0 ? edges[edges.length - 1]! : at[0]);
      edges.push(Math.max(x, edges[edges.length - 1] ?? x));
    }
    edges.push(Math.max(lineEnd, edges[edges.length - 1] ?? lineEnd));
    out.push({ text, x: edges[0] ?? at[0], y: num(b["lineY"], at[1] - num(b["lineAscent"], 0)), w: Math.max(0, (edges[edges.length - 1] ?? 0) - (edges[0] ?? 0)), h: num(b["lineHeight"], 0), edges });
  }
  return out;
}
