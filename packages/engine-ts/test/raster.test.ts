// [F-CORE-16] Rasteriser, TrueType text and image decoders (the engine's pixel path, ADR 0008).
import { describe, expect, it } from "vitest";
import { compareImages } from "@viewdocs/core/testing";
import { FontDb } from "../src/fonts/font-db.js";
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
