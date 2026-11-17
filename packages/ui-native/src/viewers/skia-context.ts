// A small Canvas2D-shaped drawing context over a Skia canvas. The sheet painter was written against the subset of Canvas2D below, and
// "the two UI packages must produce the same result for the same state" (convention §5.4): drawing the same instructions on both
// keeps the sheet looking alike. Only what the painter uses is implemented.
import { ClipOp, PaintStyle, Skia, matchFont, type SkCanvas, type SkFont, type SkImage, type SkPaint, type SkPathBuilder } from "@shopify/react-native-skia";

/** The drawing context the sheet painter draws on. */
export interface Ctx2D {
  fillStyle: string;
  strokeStyle: string;
  lineWidth: number;
  globalAlpha: number;
  font: string;
  textAlign: "left" | "right" | "center";
  textBaseline: "alphabetic" | "middle";
  imageSmoothingEnabled: boolean;
  imageSmoothingQuality: "low" | "medium" | "high";
  save(): void;
  restore(): void;
  beginPath(): void;
  rect(x: number, y: number, w: number, h: number): void;
  clip(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  stroke(): void;
  fillRect(x: number, y: number, w: number, h: number): void;
  strokeRect(x: number, y: number, w: number, h: number): void;
  fillText(text: string, x: number, y: number): void;
  measureText(text: string): { readonly width: number };
  drawImage(image: SkImage, x: number, y: number, w: number, h: number): void;
}

/** Fonts are cached by their CSS string: matching a font per cell would dominate a repaint. */
const FONTS = new Map<string, SkFont>();
const MAX_FONTS = 200;

/** Matches `[italic] [bold|NNN] SIZEpx "Family", fallback` into what Skia needs. */
function parseFont(css: string): { readonly family: string; readonly size: number; readonly bold: boolean; readonly italic: boolean } {
  // 1. Style and weight words come first, then the pixel size, then the family list
  const m = /^\s*(italic\s+)?(?:(bold|\d{3})\s+)?(\d+(?:\.\d+)?)px\s+(.*)$/.exec(css);
  if (!m) return { family: "System", size: 14, bold: false, italic: false };
  // 2. The first family wins; a quoted name loses its quotes
  const first = (m[4] ?? "").split(",")[0] ?? "";
  const family = first.trim().replace(/^["']|["']$/g, "");
  const weight = m[2] ?? "";
  return { family: family === "" ? "System" : family, size: Number(m[3]), bold: weight === "bold" || Number(weight) >= 600, italic: m[1] !== undefined };
}

/** The family both platforms resolve to a sans-serif system font (Roboto on Android) when the requested one is missing. */
const GENERIC_FAMILY = "sans-serif";

/** The Skia font for a CSS font string, matched once per distinct string. */
function fontFor(css: string): SkFont {
  // The cache is bounded and simply cleared when full: it refills within one repaint
  const known = FONTS.get(css);
  if (known) return known;
  const f = parseFont(css);
  // On iOS `matchFont` falls back to the system font when the family is not installed (the document's fonts come from the engine's pack)
  const style = { fontSize: f.size, fontStyle: f.italic ? "italic" as const : "normal" as const, fontWeight: f.bold ? "bold" as const : "normal" as const };
  let font = matchFont({ fontFamily: f.family, ...style });
  // iOS does fall back, but Android's font manager answers an unknown family ("System", or a document's "Calibri") with an empty typeface:
  // not null, but without glyphs, so every string measures 0 wide and nothing is drawn (every cell and header of a sheet came out blank).
  // Such a font is told apart by its width, then replaced by the generic sans family
  if (font.measureText("M").width <= 0) font = matchFont({ fontFamily: GENERIC_FAMILY, ...style });
  if (FONTS.size >= MAX_FONTS) FONTS.clear();
  FONTS.set(css, font);
  return font;
}

/** A Canvas2D-shaped context over `canvas`. */
export class SkiaContext2D implements Ctx2D {
  fillStyle = "#000000";
  strokeStyle = "#000000";
  lineWidth = 1;
  globalAlpha = 1;
  font = "14px System";
  textAlign: "left" | "right" | "center" = "left";
  textBaseline: "alphabetic" | "middle" = "alphabetic";
  imageSmoothingEnabled = true;
  imageSmoothingQuality: "low" | "medium" | "high" = "high";
  private path: SkPathBuilder = Skia.PathBuilder.Make();
  private rects: { x: number; y: number; w: number; h: number }[] = [];
  private readonly paint: SkPaint = Skia.Paint();

  /** Draws on `canvas`; the caller owns it. */
  constructor(private readonly canvas: SkCanvas) {
    this.paint.setAntiAlias(true);
  }

  /** Sets the paint to a colour and the current global alpha. */
  private ink(color: string, style: PaintStyle): SkPaint {
    // One shared paint object keeps allocation out of the per-cell loop
    this.paint.setStyle(style);
    this.paint.setColor(Skia.Color(color));
    this.paint.setAlphaf(this.globalAlpha * this.paint.getAlphaf());
    return this.paint;
  }

  save(): void { this.canvas.save(); }
  restore(): void { this.canvas.restore(); }
  beginPath(): void { this.path = Skia.PathBuilder.Make(); this.rects = []; }
  rect(x: number, y: number, w: number, h: number): void { this.rects.push({ x, y, w, h }); }
  clip(): void {
    // The painter only clips rectangles: each one the path was given is intersected into the clip
    for (const r of this.rects) this.canvas.clipRect(Skia.XYWHRect(r.x, r.y, r.w, r.h), ClipOp.Intersect, true);
  }
  moveTo(x: number, y: number): void { this.path.moveTo(x, y); }
  lineTo(x: number, y: number): void { this.path.lineTo(x, y); }
  stroke(): void {
    const paint = this.ink(this.strokeStyle, PaintStyle.Stroke);
    paint.setStrokeWidth(this.lineWidth);
    // The builder is finished into an immutable path for drawing
    this.canvas.drawPath(this.path.build(), paint);
  }
  fillRect(x: number, y: number, w: number, h: number): void {
    // Anti-aliasing off for rectangles: the painter already moved their edges onto whole device pixels
    const paint = this.ink(this.fillStyle, PaintStyle.Fill);
    paint.setAntiAlias(false);
    this.canvas.drawRect(Skia.XYWHRect(x, y, w, h), paint);
    paint.setAntiAlias(true);
  }
  strokeRect(x: number, y: number, w: number, h: number): void {
    const paint = this.ink(this.strokeStyle, PaintStyle.Stroke);
    paint.setStrokeWidth(this.lineWidth);
    this.canvas.drawRect(Skia.XYWHRect(x, y, w, h), paint);
  }
  measureText(text: string): { readonly width: number } {
    return { width: fontFor(this.font).measureText(text).width };
  }
  fillText(text: string, x: number, y: number): void {
    // 1. Horizontal alignment from the measured width
    const font = fontFor(this.font);
    const width = font.measureText(text).width;
    let tx = x;
    if (this.textAlign === "right") tx = x - width;
    else if (this.textAlign === "center") tx = x - width / 2;
    // 2. "middle" puts the centre of the font's ascent and descent on y; Skia draws from the baseline
    let ty = y;
    if (this.textBaseline === "middle") {
      const m = font.getMetrics();
      ty = y - (m.ascent + m.descent) / 2;
    }
    this.canvas.drawText(text, tx, ty, this.ink(this.fillStyle, PaintStyle.Fill), font);
  }
  drawImage(image: SkImage, x: number, y: number, w: number, h: number): void {
    const src = Skia.XYWHRect(0, 0, image.width(), image.height());
    this.canvas.drawImageRect(image, src, Skia.XYWHRect(x, y, w, h), this.ink("#ffffff", PaintStyle.Fill));
  }
}
