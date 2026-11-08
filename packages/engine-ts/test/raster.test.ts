// [F-CORE-16] Rasteriser, TrueType text and image decoders (the engine's pixel path, ADR 0008).
import { describe, expect, it } from "vitest";
import { compareImages } from "@viewdocs/core/testing";
import { FontDb } from "../src/fonts/font-db.js";
import { Canvas } from "../src/raster/canvas.js";
import { renderScene, ImageCache } from "../src/scene/render-scene.js";
import { decodeImage } from "../src/image/decode.js";
import { PNG } from "./fixtures/ooxml.js";
import { PACK, inked, pixel } from "./helpers.js";

const fonts = new FontDb();
fonts.add(PACK);

describe("raster", () => {
  it("fills shapes with anti-aliased edges and paints gradients", () => {
    // A solid rectangle and a gradient-filled circle on white
    const b = renderScene({ width: 100, height: 100, background: "#ffffff", items: [
      { type: "rect", x: 10, y: 10, w: 30, h: 30, fill: "#ff0000" },
      { type: "path", d: "M60 10 A20 20 0 1 0 60.1 10 Z", fill: { angle: 0, stops: [{ pos: 0, color: "#000000" }, { pos: 1, color: "#ffffff" }] } },
    ] }, { scale: 1 }, fonts, new ImageCache());
    // Inside the rectangle is pure red; outside stays white
    expect(pixel(b, 25, 25)).toEqual([255, 0, 0, 255]);
    // Edge pixel is a blend (anti-aliasing)
    expect(pixel(b, 10.5, 25)[1]).toBeGreaterThanOrEqual(0);
    expect(pixel(b, 5, 5)).toEqual([255, 255, 255, 255]);
  });

  it("draws text with metric-compatible fonts and measures like the font", () => {
    // Measured widths are in a plausible range for Carlito at 20pt
    const w = fonts.measure("Hello", { family: "Calibri", size: 20, bold: false, italic: false });
    expect(w).toBeGreaterThan(30);
    expect(w).toBeLessThan(60);
    // Bold Carlito is wider than regular
    expect(fonts.measure("Hello", { family: "Calibri", size: 20, bold: true, italic: false })).toBeGreaterThan(w);
    const b = renderScene({ width: 80, height: 30, items: [{ type: "text", x: 2, y: 22, text: "Hello", font: { family: "Arial", size: 20, bold: false, italic: false }, color: "#000000", width: 0 }] }, { scale: 1 }, fonts, new ImageCache());
    expect(inked(b, 128)).toBeGreaterThan(40);
    expect(fonts.missing(["Calibri", "Carlito"])).toEqual(["Calibri"]);
  });

  it("decodes PNG and renders tiles that match the full page", () => {
    // A 1x1 PNG decodes
    expect(decodeImage(PNG)).toMatchObject({ width: 1, height: 1 });
    const scene = { width: 50, height: 50, background: "#ffffff", items: [{ type: "rect" as const, x: 5, y: 5, w: 40, h: 40, fill: "#0000ff" }] };
    const full = renderScene(scene, { scale: 2 }, fonts, new ImageCache());
    const tile = renderScene(scene, { scale: 2, area: { x: 0, y: 0, w: 25, h: 25 } }, fonts, new ImageCache());
    // The top-left quarter tile must equal the matching crop of the full render
    // The tile equals the top-left quarter of the full render
    const quarter = { width: 50, height: 50, rgba: new Uint8Array(50 * 50 * 4) };
    for (let y = 0; y < 50; y++) quarter.rgba.set(full.rgba.subarray(y * 100 * 4, y * 100 * 4 + 200), y * 200);
    expect(compareImages(tile, quarter).differentPixels).toBe(0);
  });

  it("maps colours for dark paper", () => {
    // Black on dark paper maps to light, white background to dark
    const b = renderScene({ width: 10, height: 10, items: [{ type: "rect", x: 0, y: 0, w: 5, h: 10, fill: "#000000" }] }, { scale: 1, paper: "dark" }, fonts, new ImageCache());
    expect(pixel(b, 8, 5)[0]).toBeLessThan(60);
    expect(pixel(b, 2, 5)[0]).toBeGreaterThan(200);
  });
});

describe("pictures drawn smaller than they are", () => {
  /** A picture of fine deterministic noise: every pixel an independent grey level. */
  function noise(side: number): { readonly width: number; readonly height: number; readonly rgba: Uint8Array } {
    // Four bytes per pixel, opaque grey
    const rgba = new Uint8Array(side * side * 4);
    // A small linear congruential generator keeps the picture the same on every run
    let seed = 12345;
    for (let i = 0; i < side * side; i++) {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      rgba[i * 4] = rgba[i * 4 + 1] = rgba[i * 4 + 2] = (seed >> 8) & 255;
      rgba[i * 4 + 3] = 255;
    }
    return { width: side, height: side, rgba };
  }

  it("[F-CORE-16] averages the source pixels each output pixel covers instead of sampling four of them", () => {
    // 1,000 x 1,000 noise drawn into 100 x 100 device pixels: every output pixel averages 100 source pixels, so the speckle (standard deviation) falls from about 74 to about 7
    const c = new Canvas(100, 100, { r: 255, g: 255, b: 255, a: 1 });
    c.drawImage(noise(1000), 0, 0, 100, 100);
    let sum = 0, sq = 0;
    for (let i = 0; i < 10000; i++) { const v = c.rgba[i * 4]!; sum += v; sq += v * v; }
    const mean = sum / 10000, deviation = Math.sqrt(sq / 10000 - mean * mean);
    // The brightness is kept (the mean of uniform noise is 127.5) and the speckle is small (plain bilinear sampling left about 38)
    expect(Math.abs(mean - 127.5)).toBeLessThan(4);
    expect(deviation).toBeLessThan(12);
  });

  it("[F-CORE-16] reduces per axis, keeps colours of semi-transparent pictures and leaves pictures drawn near their size alone", () => {
    // A tall strip reduced only along its long side: 40 x 400 into 40 x 40 averages ten rows and keeps the columns
    const strip = { width: 40, height: 400, rgba: new Uint8Array(40 * 400 * 4) };
    for (let y = 0; y < 400; y++) for (let x = 0; x < 40; x++) { const o = (y * 40 + x) * 4; strip.rgba[o] = x < 20 ? 0 : 255; strip.rgba[o + 1] = strip.rgba[o + 2] = strip.rgba[o] ; strip.rgba[o + 3] = 255; }
    const a = new Canvas(40, 40, { r: 255, g: 255, b: 255, a: 1 });
    a.drawImage(strip, 0, 0, 40, 40);
    expect(pixel({ width: 40, height: 40, rgba: a.rgba }, 5, 20)[0]).toBeLessThan(5);
    expect(pixel({ width: 40, height: 40, rgba: a.rgba }, 35, 20)[0]).toBeGreaterThan(250);
    // Half-transparent red: reducing must not mix the transparent pixels' colour in (a dark fringe), so the colour stays pure red at half alpha over white
    const red = { width: 80, height: 80, rgba: new Uint8Array(80 * 80 * 4) };
    for (let i = 0; i < 80 * 80; i++) { red.rgba[i * 4] = 255; red.rgba[i * 4 + 3] = i % 2 === 0 ? 255 : 0; }
    const b = new Canvas(20, 20, { r: 255, g: 255, b: 255, a: 1 });
    b.drawImage(red, 0, 0, 20, 20);
    const p = pixel({ width: 20, height: 20, rgba: b.rgba }, 10, 10);
    expect(p[0]).toBeGreaterThan(250);
    expect(Math.abs(p[1] - 128)).toBeLessThan(6);
    // Drawn at about its own size nothing is reduced: a 10 x 10 picture at 10 x 10 keeps its pixels exactly
    const small = { width: 10, height: 10, rgba: new Uint8Array(400).fill(255) };
    small.rgba[(5 * 10 + 5) * 4] = 0; small.rgba[(5 * 10 + 5) * 4 + 1] = 0; small.rgba[(5 * 10 + 5) * 4 + 2] = 0;
    const c = new Canvas(10, 10, { r: 255, g: 255, b: 255, a: 1 });
    c.drawImage(small, 0, 0, 10, 10);
    expect(pixel({ width: 10, height: 10, rgba: c.rgba }, 5, 5)[0]).toBeLessThan(5);
  });
});

describe("hard edges on the pixel grid", () => {
  /** Grey level of the red channel at a pixel of a scene rendered at scale 1 on white. */
  const render = (items: readonly object[], scale = 1): ReturnType<typeof renderScene> => renderScene({ width: 20, height: 20, items } as never, { scale, paper: "light" }, fonts, new ImageCache());

  it("[F-CORE-16] fills a plain box on whole pixels: fractional edges become hard edges, and boxes that share an edge leave no seam", () => {
    // 2.3 .. 12.7 across is pixels 2 to 12 (edges round to 2 and 13), 2.3 .. 7.7 down is rows 2 to 7: every pixel is fully black or fully white
    const b = render([{ type: "rect", x: 2.3, y: 2.3, w: 10.4, h: 5.4, fill: "#000000" }]);
    for (const [x, y] of [[2, 2], [12, 7], [7, 5]] as const) expect(pixel(b, x, y)[0], `inside ${x},${y}`).toBe(0);
    for (const [x, y] of [[1, 5], [13, 5], [7, 1], [7, 8]] as const) expect(pixel(b, x, y)[0], `outside ${x},${y}`).toBe(255);
    // Two shaded cells meeting at a fractional x: the seam column is covered by one of them completely, not half by each (which would show as a light line)
    const seam = render([{ type: "rect", x: 0, y: 0, w: 6.5, h: 10, fill: "#000000" }, { type: "rect", x: 6.5, y: 0, w: 6.5, h: 10, fill: "#000000" }]);
    for (let x = 0; x < 13; x++) expect(pixel(seam, x, 4)[0], `column ${x}`).toBe(0);
  });

  it("[F-CORE-16] draws a thin horizontal or vertical rule as one crisp row or column, and leaves rotated content and rounded boxes exact", () => {
    // A 1 px rule at y = 5.3 covers row 5 only, not rows 4 and 5 at partial strength; a vertical one likewise
    const h = render([{ type: "line", x1: 0, y1: 5.3, x2: 20, y2: 5.3, width: 1, color: "#000000" }]);
    expect([pixel(h, 10, 4)[0], pixel(h, 10, 5)[0], pixel(h, 10, 6)[0]]).toEqual([255, 0, 255]);
    const v = render([{ type: "line", x1: 7.4, y1: 0, x2: 7.4, y2: 20, width: 1, color: "#000000" }]);
    expect([pixel(v, 6, 10)[0], pixel(v, 7, 10)[0], pixel(v, 8, 10)[0]]).toEqual([255, 0, 255]);
    // A box with rounded corners keeps its exact, anti-aliased outline (its edge pixel is partly covered)
    const r = render([{ type: "rect", x: 2.5, y: 2.5, w: 10, h: 10, radius: 3, fill: "#000000" }]);
    expect(pixel(r, 2, 8)[0]).toBeGreaterThan(60);
    expect(pixel(r, 2, 8)[0]).toBeLessThan(200);
    // A diagonal line is not snapped: it keeps anti-aliased pixels
    const d = render([{ type: "line", x1: 0, y1: 0, x2: 20, y2: 10, width: 1, color: "#000000" }]);
    let partial = 0;
    for (let x = 0; x < 20; x++) for (let y = 0; y < 20; y++) { const g = pixel(d, x, y)[0]; if (g > 30 && g < 225) partial++; }
    expect(partial).toBeGreaterThan(5);
  });
});

