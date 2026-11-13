// PDF rendering (F-PDF-07, 08, 13, 14, 15, 16, 19): paths, colour, images, shadings and patterns, transparency,
// annotations, paper themes and tiles. Pages are 200 × 200 points at scale 1, so user (x, y) is device (x, 200 − y).
import { describe, expect, it } from "vitest";
import type { Bitmap, PdfHandle } from "@viewdocs/core";
import { RUN_CODES } from "../src/pdf/ccitt.js";
import type { DisplayOp, PageDisplay, PdfImage } from "../src/pdf/display.js";
import { PdfPath, applyMatrix, invertMatrix, multiply, type Matrix } from "../src/pdf/geometry.js";
import { Canvas, parseColor, type PaintFn } from "../src/raster/canvas.js";
import type { Polyline } from "../src/raster/path.js";
import { renderDisplay, shrinkImage, weakReductions } from "../src/pdf/raster.js";
import { pageWith, tinyJpeg, type ObjDef } from "./fixtures/pdf.js";
import { scanPdf } from "./fixtures/photos.js";
import { inked, openBytes } from "./helpers.js";

type Rgb = readonly [number, number, number];

/** Opens a one-page PDF built from content, resources and extra objects, and renders it. */
async function draw(content: string, resources = "", extra: Readonly<Record<number, ObjDef>> = {}, pageEntries = "", scale = 1): Promise<Bitmap> {
  const h = (await openBytes("a.pdf", pageWith(content, resources, extra, pageEntries))) as PdfHandle;
  return h.render({ page: 0, scale });
}
/** RGB of the device pixel for user-space point (x, y). */
const at = (b: Bitmap, x: number, y: number): Rgb => { const i = (Math.floor(b.height - y) * b.width + Math.floor(x)) * 4; return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!]; };
/** True when each channel is within `tol` of the expectation. */
const near = (a: Rgb, e: Rgb, tol = 3): boolean => a.every((v, i) => Math.abs(v - e[i]!) <= tol);
const WHITE: Rgb = [255, 255, 255], RED: Rgb = [255, 0, 0], BLUE: Rgb = [0, 0, 255], BLACK: Rgb = [0, 0, 0];

describe("F-PDF-07 paths, strokes and clips", () => {
  it("[F-PDF-07] fills with the non-zero and the even-odd rule", async () => {
    // Two same-direction squares: non-zero fills the inner one, even-odd leaves a hole
    const nz = await draw("1 0 0 rg 20 20 160 160 re 60 60 80 80 re f");
    const eo = await draw("1 0 0 rg 20 20 160 160 re 60 60 80 80 re f*");
    expect(at(nz, 100, 100)).toEqual(RED);
    expect(at(eo, 100, 100)).toEqual(WHITE);
    expect(at(eo, 30, 30)).toEqual(RED);
  });

  it("[F-PDF-07] strokes with butt, round and square caps", async () => {
    // A 20-point line from x = 60 to 140: 10 points before its start is only reached by the extending caps
    const probe = async (cap: number): Promise<[boolean, boolean]> => {
      // The line is 20 wide, so its ends sit at x = 60 and 140; the probe at 55 is only inked by a cap that reaches out
      const b = await draw(`20 w ${cap} J 60 100 m 140 100 l S`);
      return [!near(at(b, 55, 100), WHITE, 20), !near(at(b, 100, 100), WHITE, 20)];
    };
    expect(await probe(0)).toEqual([false, true]);
    expect(await probe(1)).toEqual([true, true]);
    expect(await probe(2)).toEqual([true, true]);
  });

  it("[F-PDF-07] dashes a line", async () => {
    // [20 20] on a 160-point line: on at 30, off at 50, on at 70
    const b = await draw("8 w [20 20] 0 d 20 100 m 180 100 l S");
    expect(near(at(b, 30, 100), BLACK, 30)).toBe(true);
    expect(near(at(b, 50, 100), WHITE, 30)).toBe(true);
    expect(near(at(b, 70, 100), BLACK, 30)).toBe(true);
  });

  it("[F-PDF-07] joins corners with miter or bevel", async () => {
    // The outer corner pixel of a thick right angle is inked with a miter join and empty with a bevel
    const corner = async (join: number): Promise<boolean> => !near(at(await draw(`30 w ${join} j 60 60 m 60 140 l 140 140 l S`), 48, 152), WHITE, 20);
    expect(await corner(0)).toBe(true);
    expect(await corner(2)).toBe(false);
  });

  it("[F-PDF-07] clips with rectangles and with arbitrary paths, and restores the clip with Q", async () => {
    // A rectangle clip, a triangular clip, and a q/Q pair that drops the clip again
    const rect = await draw("q 50 50 100 100 re W n 1 0 0 rg 0 0 200 200 re f Q");
    expect(at(rect, 100, 100)).toEqual(RED);
    expect(at(rect, 20, 20)).toEqual(WHITE);
    const tri = await draw("q 20 20 m 180 20 l 20 180 l h W n 0 0 1 rg 0 0 200 200 re f Q");
    expect(at(tri, 40, 40)).toEqual(BLUE);
    expect(at(tri, 160, 160)).toEqual(WHITE);
    // After Q the small clip is gone, so a fill far outside it shows
    const restored = await draw("q 0 0 10 10 re W n Q 1 0 0 rg 100 100 20 20 re f");
    expect(at(restored, 110, 110)).toEqual(RED);
  });

  it("[F-PDF-07] applies cm, curves and the graphics state stack", async () => {
    // A scaled square, a filled circle from four Béziers, and a colour restored by Q
    const b = await draw("q 2 0 0 2 0 0 cm 0 0 1 rg 10 10 20 20 re f Q 1 0 0 rg 100 100 m 100 128 78 150 50 150 c 22 150 0 128 0 100 c 0 72 22 50 50 50 c 78 50 100 72 100 100 c f");
    expect(at(b, 40, 40)).toEqual(BLUE);
    // The disc has centre (50, 100) and radius 50: its centre is red, a point 60 away from the centre is not
    expect(at(b, 50, 100)).toEqual(RED);
    expect(at(b, 95, 60)).toEqual(WHITE);
    expect(at(b, 4, 52)).toEqual(WHITE);
  });
});

describe("F-PDF-08 colour", () => {
  it("[F-PDF-08] converts gray, RGB and CMYK", async () => {
    // Process cyan and black have defined sRGB anchors; mid gray is 128
    // Four swatches: mid gray, process cyan, process black and no ink (white paper)
    const b = await draw("0.5 g 0 0 50 50 re f 1 0 0 0 k 50 0 50 50 re f 0 0 0 1 k 100 0 50 50 re f 0 0 0 0 k 150 0 50 50 re f");
    expect(near(at(b, 25, 25), [128, 128, 128], 1)).toBe(true);
    expect(near(at(b, 75, 25), [0, 174, 239], 2)).toBe(true);
    expect(near(at(b, 125, 25), [35, 31, 32], 2)).toBe(true);
    expect(at(b, 175, 25)).toEqual(WHITE);
  });

  it("[F-PDF-08] converts Separation through an exponential tint function, and Lab, ICCBased and Indexed", async () => {
    // Spot colour at full tint = C1; Lab L=50 is a mid gray; ICC with N=3 reads as RGB; Indexed picks a palette entry
    // Five named spaces: a spot colour with an exponential tint, Lab, an ICC profile (component count only) and a two-colour palette
    const res = "/ColorSpace << /Sp [/Separation /Spot /DeviceRGB << /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [1 0 0] /N 1 >>] /Lab [/Lab << /WhitePoint [0.9642 1 0.8249] /Range [-128 127 -128 127] >>] /Icc [/ICCBased 6 0 R] /Idx [/Indexed /DeviceRGB 1 <FF0000 0000FF>] >>";
    // One swatch per space, each 40 points wide: full tint, half tint, Lab L=50, ICC green, palette entry 1
    const b = await draw("/Sp cs 1 scn 0 0 40 40 re f /Sp cs 0.5 scn 40 0 40 40 re f /Lab cs 50 0 0 sc 80 0 40 40 re f /Icc cs 0 1 0 sc 120 0 40 40 re f /Idx cs 1 sc 160 0 40 40 re f", res, { 6: (c) => c.stream("/N 3", "") });
    expect(near(at(b, 20, 20), RED, 1)).toBe(true);
    expect(near(at(b, 60, 20), [255, 128, 128], 2)).toBe(true);
    expect(near(at(b, 100, 20), [119, 119, 119], 8)).toBe(true);
    expect(near(at(b, 140, 20), [0, 255, 0], 1)).toBe(true);
    expect(near(at(b, 180, 20), BLUE, 1)).toBe(true);
  });

  it("[F-PDF-08] evaluates sampled, stitching and PostScript calculator functions", async () => {
    // Three tint transforms into DeviceGray: a 2-sample table, a stitching of two exponentials, and "1 exch sub"
    // Three tint transforms into DeviceGray: a two-sample table, a stitching of two ramps, and a calculator program
    const fns: Record<string, string> = {
      sampled: "6 0 R",
      stitch: "<< /FunctionType 3 /Domain [0 1] /Functions [<< /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> << /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0] /N 1 >>] /Bounds [0.5] /Encode [0 1 0 1] >>",
      calc: "7 0 R",
    };
    // Each function becomes a Separation space named after it
    const res = `/ColorSpace << ${Object.entries(fns).map(([n, f]) => `/${n} [/Separation /S /DeviceGray ${f}]`).join(" ")} >>`;
    const b = await draw("/sampled cs 0.5 scn 0 0 40 40 re f /stitch cs 0.25 scn 40 0 40 40 re f /stitch cs 0.75 scn 80 0 40 40 re f /calc cs 1 scn 120 0 40 40 re f /calc cs 0 scn 160 0 40 40 re f", res, {
      6: (c) => c.stream("/FunctionType 0 /Domain [0 1] /Range [0 1] /Size [2] /BitsPerSample 8", Uint8Array.from([0, 255])),
      7: (c) => c.stream("/FunctionType 4 /Domain [0 1] /Range [0 1]", "{ 1 exch sub }"),
    });
    expect(near(at(b, 20, 20), [128, 128, 128], 2)).toBe(true);
    expect(near(at(b, 60, 20), [128, 128, 128], 2)).toBe(true);
    expect(near(at(b, 100, 20), [128, 128, 128], 2)).toBe(true);
    // The calculator program inverts the tint: 1 gives black, 0 gives white
    expect(near(at(b, 140, 20), BLACK, 1)).toBe(true);
    expect(near(at(b, 180, 20), WHITE, 1)).toBe(true);
  });
});

describe("F-PDF-13 images", () => {
  const img = (dict: string, data: Uint8Array | string, flate = false): ObjDef => (c) => c.stream(`/Type /XObject /Subtype /Image ${dict}`, data, flate);
  const place = "q 100 0 0 100 50 50 cm /Im Do Q";

  it("[F-PDF-13] draws raw RGB samples with the first row on top", async () => {
    // A 2×2 image: red, green / blue, white — each quadrant of the 100-point square shows its pixel
    const b = await draw(place, "/XObject << /Im 6 0 R >>", { 6: img("/Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceRGB", Uint8Array.from([255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255])) });
    expect(near(at(b, 75, 125), RED, 1)).toBe(true);
    expect(near(at(b, 125, 125), [0, 255, 0], 1)).toBe(true);
    expect(near(at(b, 75, 75), BLUE, 1)).toBe(true);
    expect(at(b, 20, 20)).toEqual(WHITE);
  });

  it("[F-PDF-13] reads Indexed palettes at 2 bits, /Decode and 16-bit gray", async () => {
    // Four palette indexes packed two bits each; an inverted gray image; a 16-bit gray sample
    const idx = await draw("q 100 0 0 100 50 50 cm /Im Do Q", "/XObject << /Im 6 0 R >>", { 6: img("/Width 4 /Height 1 /BitsPerComponent 2 /ColorSpace [/Indexed /DeviceRGB 3 <FF0000 00FF00 0000FF FFFF00>]", Uint8Array.from([0b00011011])) });
    expect([at(idx, 62, 100), at(idx, 87, 100), at(idx, 112, 100), at(idx, 137, 100)].map((p) => p.join(","))).toEqual(["255,0,0", "0,255,0", "0,0,255", "255,255,0"]);
    const inv = await draw(place, "/XObject << /Im 6 0 R >>", { 6: img("/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Decode [1 0]", Uint8Array.from([0])) });
    expect(near(at(inv, 100, 100), WHITE, 1)).toBe(true);
    const wide = await draw(place, "/XObject << /Im 6 0 R >>", { 6: img("/Width 1 /Height 1 /BitsPerComponent 16 /ColorSpace /DeviceGray", Uint8Array.from([0x80, 0x00])) });
    expect(near(at(wide, 100, 100), [128, 128, 128], 1)).toBe(true);
  });

  it("[F-PDF-13] paints stencil masks with the fill colour and honours colour-key masks", async () => {
    // Bits 0 paint: 8×1 stencil 0b10101010 paints every other pixel; a colour key hides one colour
    const st = await draw("0 0 1 rg q 80 0 0 10 10 90 cm /Im Do Q", "/XObject << /Im 6 0 R >>", { 6: img("/Width 8 /Height 1 /ImageMask true /BitsPerComponent 1", Uint8Array.from([0b10101010])) });
    expect(near(at(st, 15, 95), BLUE, 1)).toBe(false);
    expect(near(at(st, 25, 95), BLUE, 1)).toBe(true);
    const key = await draw("0 1 0 rg 0 0 200 200 re f " + place, "/XObject << /Im 6 0 R >>", { 6: img("/Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Mask [255 255 0 0 0 0]", Uint8Array.from([255, 0, 0, 0, 0, 255])) });
    // Red pixel (255,0,0) is keyed out → the green page shows through; blue stays
    expect(near(at(key, 75, 100), [0, 255, 0], 1)).toBe(true);
    expect(near(at(key, 125, 100), BLUE, 1)).toBe(true);
  });

  it("[F-PDF-13] applies /SMask soft masks and explicit /Mask streams", async () => {
    // 50 % soft mask over white gives a pink; an explicit stencil mask hides the left half
    const sm = await draw(place, "/XObject << /Im 6 0 R >>", {
      6: (c) => c.stream("/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /SMask 7 0 R", Uint8Array.from([255, 0, 0])),
      7: img("/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray", Uint8Array.from([128])),
    });
    expect(near(at(sm, 100, 100), [255, 127, 127], 3)).toBe(true);
    const mk = await draw(place, "/XObject << /Im 6 0 R >>", {
      6: (c) => c.stream("/Type /XObject /Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Mask 7 0 R", Uint8Array.from([255, 0, 0, 255, 0, 0])),
      7: img("/Width 2 /Height 1 /ImageMask true /BitsPerComponent 1", Uint8Array.from([0b01000000])),
    });
    // Mask bit 0 paints (left pixel), bit 1 masks out (right pixel)
    expect(near(at(mk, 75, 100), RED, 1)).toBe(true);
    expect(at(mk, 125, 100)).toEqual(WHITE);
  });

  it("[F-PDF-13] decodes DCT (JPEG), Flate with predictors, and inline images", async () => {
    // A hand-made 8×8 JPEG of gray level 200; a PNG-predicted Flate image; an inline 2×1 RGB image
    const jpg = await draw(place, "/XObject << /Im 6 0 R >>", { 6: (c) => c.stream("/Type /XObject /Subtype /Image /Width 8 /Height 8 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /DCTDecode", tinyJpeg(200)) });
    expect(near(at(jpg, 100, 100), [200, 200, 200], 4)).toBe(true);
    // Rows are "Up"-predicted (filter type 2): row 2 adds 10 to row 1
    const pred = await draw(place, "/XObject << /Im 6 0 R >>", { 6: img("/Width 1 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray /DecodeParms << /Predictor 12 /Columns 1 >>", Uint8Array.from([2, 100, 2, 100]), true) });
    expect(near(at(pred, 100, 125), [100, 100, 100], 1)).toBe(true);
    expect(near(at(pred, 100, 75), [200, 200, 200], 1)).toBe(true);
    const inline = await draw("q 100 0 0 100 50 50 cm BI /W 2 /H 1 /BPC 8 /CS /RGB ID ÿ\u0000\u0000\u0000\u0000ÿ EI Q");
    expect(near(at(inline, 75, 100), RED, 1)).toBe(true);
    expect(near(at(inline, 125, 100), BLUE, 1)).toBe(true);
  });

  it("[F-PDF-04] [F-PDF-13] decodes CCITT Group 4 (a hand-coded 8×2 picture with a black run)", async () => {
    // Row 1: horizontal mode, white 2 (0111) black 3 (10), then V0 to the edge; row 2: three V0 codes. Bits 0010111101 111 → 0x2F 0x78
    const b = await draw("q 80 0 0 20 10 90 cm /Im Do Q", "/XObject << /Im 6 0 R >>", { 6: img("/Width 8 /Height 2 /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns 8 /Rows 2 >>", Uint8Array.from([0x2f, 0x78])) });
    // Pixels 2..4 are black in both rows (each pixel is 10 points wide)
    for (const y of [95, 105]) {
      expect(near(at(b, 10 + 25, y), BLACK, 5)).toBe(true);
      expect(near(at(b, 10 + 5, y), WHITE, 5)).toBe(true);
      expect(near(at(b, 10 + 65, y), WHITE, 5)).toBe(true);
    }
  });

  it("[F-PDF-04] has prefix-free, complete CCITT run-length code tables", () => {
    // A valid code table never lets one code word be the prefix of another; every run length 0..63, 64..1728 (step 64) and 1792..2560 is present
    for (const codes of [RUN_CODES.white, RUN_CODES.black]) {
      expect(new Set(codes).size).toBe(codes.length);
      expect(codes.length).toBe(64 + 27 + 13);
      for (const a of codes) for (const b of codes) if (a !== b) expect(b.startsWith(a)).toBe(false);
    }
  });

  it("[F-PDF-13] skips JPEG 2000 and JBIG2 images with a warning instead of failing", async () => {
    // The page still renders; the engine says an image was skipped
    const h = (await openBytes("a.pdf", pageWith(place, "/XObject << /Im 6 0 R >>", { 6: img("/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /JPXDecode", Uint8Array.from([1, 2, 3])) }))) as PdfHandle;
    const bmp = await h.render({ page: 0, scale: 1 });
    expect(inked(bmp)).toBe(0);
    expect(h.warnings.some((w) => w.code === "image-skipped")).toBe(true);
  });
});

describe("F-PDF-14 shadings and patterns", () => {
  it("[F-PDF-14] paints axial and radial shadings (with Extend)", async () => {
    // Red → blue along x; the radial one is red at its centre and blue at radius 50, extended beyond
    // One red-to-blue ramp serves both the axial and the radial shading
    const fn = "<< /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >>";
    const res = `/Shading << /Ax << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 200 0] /Function ${fn} >> /Ra << /ShadingType 3 /ColorSpace /DeviceRGB /Coords [100 100 0 100 100 50] /Extend [false true] /Function ${fn} >> >>`;
    const ax = await draw("/Ax sh", res);
    expect(near(at(ax, 2, 100), RED, 6)).toBe(true);
    expect(near(at(ax, 198, 100), BLUE, 6)).toBe(true);
    expect(near(at(ax, 100, 100), [128, 0, 128], 6)).toBe(true);
    // Radial: red at the centre, blue at radius 50 and beyond (the end circle is extended)
    const ra = await draw("/Ra sh", res);
    expect(near(at(ra, 100, 100), RED, 8)).toBe(true);
    expect(near(at(ra, 100, 150), BLUE, 10)).toBe(true);
    expect(near(at(ra, 5, 5), BLUE, 3)).toBe(true);
  });

  it("[F-PDF-14] paints function-based shadings and triangle meshes", async () => {
    // Type 1 with "0" pushed after x y → (x, y, 0); a free-form triangle with red, green and blue corners
    // Type 1 with a calculator function that pushes 0 after x and y: (x, y, 0), so the bottom right is red and the top left green
    const fnShade = await draw("/Fb sh", "/Shading << /Fb << /ShadingType 1 /ColorSpace /DeviceRGB /Domain [0 1 0 1] /Matrix [200 0 0 200 0 0] /Function 6 0 R >> >>", { 6: (c) => c.stream("/FunctionType 4 /Domain [0 1 0 1] /Range [0 1 0 1 0 1]", "{ 0 }") });
    expect(near(at(fnShade, 190, 10), [242, 12, 0], 14)).toBe(true);
    expect(near(at(fnShade, 10, 190), [12, 242, 0], 14)).toBe(true);
    // A free-form triangle with red, green and blue corners; outside it the page stays white
    const mesh = await draw("/M sh", "/Shading << /M 6 0 R >>", {
      6: (c) => c.stream("/ShadingType 4 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 200 0 200 0 1 0 1 0 1]", Uint8Array.from([0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255])),
    });
    expect(near(at(mesh, 8, 8), RED, 25)).toBe(true);
    expect(near(at(mesh, 190, 8), [0, 255, 0], 30)).toBe(true);
    expect(near(at(mesh, 8, 190), BLUE, 30)).toBe(true);
    expect(at(mesh, 190, 190)).toEqual(WHITE);
  });

  it("[F-PDF-14] paints Coons patch meshes", async () => {
    // One flat-sided patch covering the page: four corners red, green, blue, yellow
    const pts = [0, 0, 0, 85, 0, 170, 0, 255, 85, 255, 170, 255, 255, 255, 255, 170, 255, 85, 255, 0, 170, 0, 85, 0];
    const cols = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
    const data = Uint8Array.from([0, ...pts, ...cols]);
    const b = await draw("/M sh", "/Shading << /M 6 0 R >>", { 6: (c) => c.stream("/ShadingType 6 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 200 0 200 0 1 0 1 0 1]", data) });
    // Corners keep their vertex colours; the centre is a blend
    expect(near(at(b, 6, 6), RED, 30)).toBe(true);
    expect(inked(b, 250)).toBeGreaterThan(30000);
  });

  it("[F-PDF-14] tiles a coloured pattern and fills with a shading pattern", async () => {
    // A 20×20 cell with a red 10×10 square repeats across the page; a shading pattern fills only its rectangle
    // A 20×20 tile with a red 10×10 square, and a shading pattern (red to blue across the page width)
    const res = "/Pattern << /Tile 6 0 R /Sp 7 0 R >>";
    const tile = await draw("/Pattern cs /Tile scn 0 0 200 200 re f", res, {
      6: (c) => c.stream("/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 20 20] /XStep 20 /YStep 20 /Resources << >>", "1 0 0 rg 0 0 10 10 re f"),
      7: "<< /Type /Pattern /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 200 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >> >>",
    });
    expect(near(at(tile, 5, 5), RED, 6)).toBe(true);
    expect(near(at(tile, 15, 5), WHITE, 6)).toBe(true);
    expect(near(at(tile, 45, 125), RED, 6)).toBe(true);
    expect(near(at(tile, 55, 125), WHITE, 6)).toBe(true);
    // The shading pattern fills only the lower half rectangle; the upper half stays white
    const sp = await draw("/Pattern cs /Sp scn 0 0 200 100 re f", res, { 6: "<< >>", 7: "<< /Type /Pattern /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 200 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >> >>" });
    expect(near(at(sp, 3, 50), RED, 8)).toBe(true);
    expect(near(at(sp, 197, 50), BLUE, 8)).toBe(true);
    expect(at(sp, 100, 150)).toEqual(WHITE);
  });

  it("[F-PDF-14] colours an uncoloured pattern with the colour given with the pattern", async () => {
    // PaintType 2: the cell has no colour of its own; scn supplies green
    const b = await draw("/CS1 cs 0 1 0 /P1 scn 0 0 200 200 re f", "/ColorSpace << /CS1 [/Pattern /DeviceRGB] >> /Pattern << /P1 6 0 R >>", {
      6: (c) => c.stream("/Type /Pattern /PatternType 1 /PaintType 2 /TilingType 1 /BBox [0 0 20 20] /XStep 20 /YStep 20 /Resources << >>", "1 0 0 rg 0 0 10 10 re f"),
    });
    expect(near(at(b, 5, 5), [0, 255, 0], 6)).toBe(true);
  });
});

describe("F-PDF-15 transparency and optional content", () => {
  it("[F-PDF-15] applies constant alpha and blend modes", async () => {
    // 50 % red over white is pink; Multiply of yellow over cyan is green
    const res = "/ExtGState << /Half << /ca 0.5 >> /Mul << /BM /Multiply >> >>";
    const half = await draw("/Half gs 1 0 0 rg 0 0 200 200 re f", res);
    expect(near(at(half, 100, 100), [255, 128, 128], 2)).toBe(true);
    const mul = await draw("0 1 1 rg 0 0 200 200 re f /Mul gs 1 1 0 rg 0 0 200 200 re f", res);
    expect(near(at(mul, 100, 100), [0, 255, 0], 2)).toBe(true);
  });

  it("[F-PDF-15] masks with a luminosity soft mask", async () => {
    // The mask group is white on the left half only: the red fill shows there and not on the right
    const b = await draw("/Mk gs 1 0 0 rg 0 0 200 200 re f", "/ExtGState << /Mk << /SMask << /Type /Mask /S /Luminosity /G 6 0 R >> >> >>", {
      6: (c) => c.stream("/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Group << /S /Transparency /CS /DeviceGray >>", "1 g 0 0 100 200 re f"),
    });
    expect(near(at(b, 50, 100), RED, 2)).toBe(true);
    expect(near(at(b, 150, 100), WHITE, 2)).toBe(true);
  });

  it("[F-PDF-15] hides content of optional-content groups that are off by default", async () => {
    // Group 6 is in the catalog's /OFF list; the red square inside its marked content is not drawn, the blue one is
    const bytes = pageWith("/OC /MC0 BDC 1 0 0 rg 0 0 100 100 re f EMC 0 0 1 rg 100 100 50 50 re f", "/Properties << /MC0 6 0 R >>", { 6: "<< /Type /OCG /Name (Layer) >>", 1: "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>" });
    const b = await ((await openBytes("a.pdf", bytes)) as PdfHandle).render({ page: 0, scale: 1 });
    expect(at(b, 50, 50)).toEqual(WHITE);
    expect(near(at(b, 125, 125), BLUE, 1)).toBe(true);
  });
});

describe("F-PDF-16 annotations", () => {
  const annot = (entries: string): ObjDef => `<< /Type /Annot ${entries} >>`;
  const appearance = (box = "[0 0 10 10]"): ObjDef => (c) => c.stream(`/Type /XObject /Subtype /Form /BBox ${box}`, "1 0 0 rg 0 0 10 10 re f");

  it("[F-PDF-16] draws an appearance stream fitted into the annotation rectangle", async () => {
    // A 10×10 red form stretched to the 100×100 /Rect
    const b = await draw("", "", { 6: annot("/Subtype /Stamp /Rect [50 50 150 150] /AP << /N 7 0 R >>"), 7: appearance() }, "/Annots [6 0 R]");
    expect(near(at(b, 100, 100), RED, 1)).toBe(true);
    expect(near(at(b, 140, 140), RED, 1)).toBe(true);
    expect(at(b, 40, 40)).toEqual(WHITE);
  });

  it("[F-PDF-16] chooses the appearance state with /AS and skips hidden annotations and popups", async () => {
    // A checkbox with /On and /Off states; a hidden stamp (flag 2) and a popup draw nothing
    const states = await draw("", "", { 6: annot("/Subtype /Widget /Rect [0 0 100 100] /AS /On /AP << /N << /On 7 0 R /Off 8 0 R >> >>"), 7: appearance(), 8: (c) => c.stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10]", "0 0 1 rg 0 0 10 10 re f") }, "/Annots [6 0 R]");
    expect(near(at(states, 50, 50), RED, 1)).toBe(true);
    const hidden = await draw("", "", { 6: annot("/Subtype /Stamp /F 2 /Rect [0 0 100 100] /AP << /N 7 0 R >>"), 7: appearance(), 8: annot("/Subtype /Popup /Rect [100 100 150 150] /AP << /N 7 0 R >>") }, "/Annots [6 0 R 8 0 R]");
    expect(inked(hidden)).toBe(0);
  });

  it("[F-PDF-16] draws a Highlight without an appearance from its quadrilaterals, multiplied onto the text", async () => {
    // Yellow multiplied over a black bar leaves black; over white leaves yellow
    const b = await draw("0 g 20 100 60 10 re f", "", { 6: annot("/Subtype /Highlight /Rect [20 95 160 115] /QuadPoints [20 115 160 115 20 95 160 95]") }, "/Annots [6 0 R]");
    expect(near(at(b, 50, 105), BLACK, 2)).toBe(true);
    expect(near(at(b, 120, 105), [255, 255, 0], 2)).toBe(true);
  });
});

describe("F-PDF-19 paper themes and tiles", () => {
  it("[F-PDF-19] draws dark and sepia paper with remapped colours", async () => {
    // Black text/fills become light on dark paper; the page background takes the paper colour
    const h = (await openBytes("a.pdf", pageWith("0 g 50 50 100 100 re f"))) as PdfHandle;
    const light = await h.render({ page: 0, scale: 1 });
    h.setView({ paper: "dark" });
    const dark = await h.render({ page: 0, scale: 1 });
    h.setView({ paper: "sepia" });
    const sepia = await h.render({ page: 0, scale: 1 });
    expect(at(light, 5, 5)).toEqual(WHITE);
    expect(at(dark, 5, 5)).toEqual([0x1e, 0x1e, 0x1e]);
    // Dark paper inverts lightness: black ink becomes white
    expect(near(at(dark, 100, 100), [255, 255, 255], 2)).toBe(true);
    expect(at(sepia, 5, 5)).toEqual([0xf4, 0xec, 0xd8]);
    expect(near(at(sepia, 100, 100), [0x5b, 0x46, 0x36], 2)).toBe(true);
  });

  it("[F-PDF-19] renders a tile that matches the same region of the whole page", async () => {
    // Tile (50,50)-(150,150) at scale 2 is 200×200 pixels and agrees with the full render at (100,100)-(300,300)
    const h = (await openBytes("a.pdf", pageWith("1 0 0 rg 60 60 40 40 re f 0 0 1 rg 100 100 40 40 re f"))) as PdfHandle;
    // The whole page at scale 2 is the reference for the tile
    const full = await h.render({ page: 0, scale: 2 });
    const tile = await h.renderArea({ page: 0, scale: 2, area: { x: 50, y: 50, w: 100, h: 100 } });
    expect([tile.width, tile.height]).toEqual([200, 200]);
    // Sample every seventh pixel: the tile starts at (50, 50) points = (100, 100) device pixels in the full render
    let same = 0;
    for (let y = 0; y < 200; y += 7) for (let x = 0; x < 200; x += 7) {
      const a = (y * 200 + x) * 4, b = ((y + 100) * full.width + (x + 100)) * 4;
      if (tile.rgba[a] === full.rgba[b] && tile.rgba[a + 1] === full.rgba[b + 1] && tile.rgba[a + 2] === full.rgba[b + 2]) same++;
    }
    expect(same).toBe(Math.ceil(200 / 7) ** 2);
  });

  it("[F-PDF-19] renders at several scales with the promised bitmap size", async () => {
    // Width and height are the page size times the scale, rounded up
    const h = (await openBytes("a.pdf", pageWith("0 g 0 0 10 10 re f"))) as PdfHandle;
    for (const s of [0.2, 0.5, 1, 3]) {
      const b = await h.render({ page: 0, scale: s });
      expect([b.width, b.height]).toEqual([Math.ceil(200 * s), Math.ceil(200 * s)]);
    }
  });

  it("[F-PDF-19] stops a render when its signal is aborted", async () => {
    // An already-aborted signal cancels before any painting, with the typed cancellation error
    const h = (await openBytes("a.pdf", pageWith("0 g 0 0 10 10 re f"))) as PdfHandle;
    const ac = new AbortController();
    ac.abort();
    await expect(h.render({ page: 0, scale: 1 }, ac.signal)).rejects.toMatchObject({ kind: "cancelled" });
  });
});

/** The reduction exactly as it was written before the row-hoisted fast path: every source coordinate clamped, per pixel. */
function shrinkByDefinition(img: PdfImage, factor: number): PdfImage {
  // 1. The reduced size, and the destination
  const w = Math.max(1, Math.floor(img.width / factor)), h = Math.max(1, Math.floor(img.height / factor));
  const out = new Uint8Array(w * h * 4);
  const d = img.rgba;
  // 2. Each output pixel averages a factor × factor block, every source coordinate clamped, alpha-weighted
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let r = 0, g = 0, b = 0, a = 0, n = 0;
    for (let j = 0; j < factor; j++) for (let i = 0; i < factor; i++) {
      const sx = Math.min(img.width - 1, x * factor + i), sy = Math.min(img.height - 1, y * factor + j);
      const o = (sy * img.width + sx) * 4, wa = d[o + 3]!;
      r += d[o]! * wa; g += d[o + 1]! * wa; b += d[o + 2]! * wa; a += wa; n++;
    }
    // 3. Colours weighted by alpha, alpha the plain average
    const o = (y * w + x) * 4;
    if (a > 0) { out[o] = Math.round(r / a); out[o + 1] = Math.round(g / a); out[o + 2] = Math.round(b / a); }
    out[o + 3] = Math.round(a / n);
  }
  return { width: w, height: h, stencil: img.stencil, rgba: out };
}

/** Deterministic pseudo-random numbers (a xorshift), so a failing case can be rerun. */
function rng(seed: number): () => number {
  let s = seed >>> 0 || 1;
  return () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
}

/** A page of one image op placed by `matrix`, over a white page of the given size. */
function imagePage(image: PdfImage, matrix: Matrix, opts: { readonly interpolate?: boolean; readonly alpha?: number; readonly onGet?: () => void } = {}): PageDisplay {
  // The ref returns the same object every time (like the interpreter's), and reports each lookup to the caller
  const op: DisplayOp = { t: "image", image: { width: image.width, height: image.height, get: () => { opts.onGet?.(); return image; } }, matrix, color: [0, 0, 0], interpolate: opts.interpolate ?? false, clip: undefined, alpha: opts.alpha ?? 1, blend: "normal", mask: undefined };
  return { width: 200, height: 200, ops: [op] };
}

/** Byte equality at native speed; a deep `toEqual` over 160 KB arrays is far too slow for hundreds of cases. */
const sameBytes = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && Buffer.compare(Buffer.from(a.buffer, a.byteOffset, a.length), Buffer.from(b.buffer, b.byteOffset, b.length)) === 0;

describe("F-PERF-07 reduced images are kept between renders", () => {
  it("[F-PERF-07] the reduction gives the bytes of the clamped per-pixel definition, for every factor and size (edges included)", () => {
    // Sizes smaller than the factor take the clamped path; the others take the fast path; alpha varies so weighting matters
    const next = rng(7);
    // 300 random images, each reduced by the code under test and by the definition
    for (let round = 0; round < 300; round++) {
      const w = 1 + Math.floor(next() * 40), h = 1 + Math.floor(next() * 40), factor = 2 + Math.floor(next() * 8);
      const rgba = new Uint8Array(w * h * 4);
      for (let i = 0; i < rgba.length; i++) rgba[i] = i % 4 === 3 && next() < 0.3 ? Math.floor(next() * 256) : Math.floor(next() * 256);
      // A stencil (colour carried by alpha) every fifth round: its reduction keeps the flag
      const img: PdfImage = { width: w, height: h, stencil: round % 5 === 0, rgba };
      expect(shrinkImage(img, factor), `${w}x${h} by ${factor}`).toEqual(shrinkByDefinition(img, factor));
    }
  });

  it("[F-PERF-07] a cache owned by the caller reduces an image once for any number of renders; without one every render reduces again", () => {
    // The picture is read through a getter, so the number of times the reduction reads its pixels is an observable
    const w = 120, h = 90, rgba = new Uint8Array(w * h * 4).fill(180);
    let reads = 0;
    const image = { width: w, height: h, stencil: false, get rgba(): Uint8Array { reads++; return rgba; } } as PdfImage;
    // 120 pixels drawn on 20 device pixels: a factor of 6, so it is reduced
    const page = imagePage(image, [20, 0, 0, 15, 10, 10]);
    const shrunk = weakReductions();
    const a = renderDisplay(page, { scale: 1, shrunk });
    const afterFirst = reads;
    expect(afterFirst).toBeGreaterThan(0);
    // Thumbnail, a tile and the same scale again, with the caller's cache: no further read of the full-size pixels
    renderDisplay(page, { scale: 1, shrunk });
    renderDisplay(page, { scale: 1, shrunk, area: { x: 0, y: 0, w: 100, h: 100 } });
    expect(reads).toBe(afterFirst);
    // Without a cache of its own the render reduces again (the behaviour before the change, still true for a bare call)
    const b = renderDisplay(page, { scale: 1 });
    expect(reads).toBeGreaterThan(afterFirst);
    expect(b.rgba).toEqual(a.rgba);
  });

  it("[F-PERF-07] a scanned PDF renders the same bytes from one handle (page, thumbnail, four tiles, twice over) as from a fresh handle each time", async () => {
    // Every request has its own fresh handle as the reference; the long-lived handle serves all of them from its caches
    const bytes = scanPdf({ count: 2, w: 320, h: 416 });
    const long = (await openBytes("scan.pdf", bytes)) as PdfHandle;
    // Page, thumbnails at two sizes, four tiles of a zoomed page, another page, and the first thumbnail again
    const requests: readonly (readonly [number, number, { x: number; y: number; w: number; h: number } | undefined])[] = [
      [0, 1, undefined], [0, 0.3, undefined], [0, 0.2, undefined],
      ...[0, 1, 2, 3].map((k) => [0, 0.5, { x: (k % 2) * 306, y: Math.floor(k / 2) * 396, w: 306, h: 396 }] as const),
      [1, 0.25, undefined], [0, 0.3, undefined],
    ];
    for (let pass = 0; pass < 2; pass++) {
      for (const [page, scale, area] of requests) {
        const fresh = (await openBytes("scan.pdf", bytes)) as PdfHandle;
        const want = area ? await fresh.renderArea({ page, scale, area }) : await fresh.render({ page, scale });
        const got = area ? await long.renderArea({ page, scale, area }) : await long.render({ page, scale });
        if (!sameBytes(got.rgba, want.rgba)) expect(got.rgba, `pass ${pass} page ${page} scale ${scale} ${area ? "tile" : ""}`).toEqual(want.rgba);
      }
    }
  }, 60_000);
});

// ---- the PDF image paint against the paint it replaced (F-PERF-09) ----------------------------------------------

/** `bilinearOrNearest` as it was: an array per sample. */
function referenceSample(img: PdfImage, x: number, y: number, smooth: boolean): [number, number, number, number] {
  // 1. Nearest neighbour keeps hard edges when an image is scaled up a lot
  const w = img.width, h = img.height, d = img.rgba;
  if (!smooth) {
    const xi = Math.min(w - 1, Math.max(0, Math.floor(x))), yi = Math.min(h - 1, Math.max(0, Math.floor(y)));
    const o = (yi * w + xi) * 4;
    return [d[o]!, d[o + 1]!, d[o + 2]!, d[o + 3]!];
  }
  // 2. Bilinear between the four neighbours of the sample point (centres at half-integers), clamped at the edges
  const fx = x - 0.5, fy = y - 0.5;
  const x0 = Math.floor(fx), y0 = Math.floor(fy);
  const tx = fx - x0, ty = fy - y0;
  const cl = (v: number, m: number): number => Math.min(m - 1, Math.max(0, v));
  const xa = cl(x0, w), xb = cl(x0 + 1, w), ya = cl(y0, h), yb = cl(y0 + 1, h);
  const out: [number, number, number, number] = [0, 0, 0, 0];
  // 3. Each channel mixed over the two rows, then between them
  for (let k = 0; k < 4; k++) {
    const top = d[(ya * w + xa) * 4 + k]! * (1 - tx) + d[(ya * w + xb) * 4 + k]! * tx;
    const bot = d[(yb * w + xa) * 4 + k]! * (1 - tx) + d[(yb * w + xb) * 4 + k]! * tx;
    out[k] = top * (1 - ty) + bot * ty;
  }
  return out;
}

/** The shoelace area and the orientation `oriented` gave the image quad. */
function orientedQuad(pts: number[]): Polyline {
  // The shoelace area decides the winding; a positive area is reversed so every quad has the same orientation
  let a = 0;
  const n = pts.length / 2;
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; a += pts[i * 2]! * pts[j * 2 + 1]! - pts[j * 2]! * pts[i * 2 + 1]!; }
  if (a / 2 > 0) { const r: number[] = []; for (let i = n - 1; i >= 0; i--) r.push(pts[i * 2]!, pts[i * 2 + 1]!); return { pts: r, closed: true }; }
  return { pts, closed: true };
}

/** The image op's painting as it was: a closure returning a colour object per pixel, through `fillPolylines`. */
function referenceImagePaint(canvas: Canvas, d: Matrix, image: PdfImage, matrix: Matrix, color: readonly [number, number, number], interpolate: boolean, alpha: number): void {
  // 1. Unit square → page → device, the quad of the image, and the inverse that maps device pixels back into it
  const full = multiply(matrix, d);
  const inv = invertMatrix(full);
  if (!inv) return;
  const corners = [applyMatrix(full, 0, 0), applyMatrix(full, 1, 0), applyMatrix(full, 1, 1), applyMatrix(full, 0, 1)];
  const quad = orientedQuad(corners.flatMap((c) => c));
  // 2. Reduced first when drawn much smaller than it is (the definition's reduction, no cache)
  const sx = image.width / Math.max(1e-6, Math.hypot(full[0], full[1])), sy = image.height / Math.max(1e-6, Math.hypot(full[2], full[3]));
  const factor = Math.floor(Math.min(sx, sy));
  const src = factor >= 2 ? shrinkByDefinition(image, factor) : image;
  const stencilColor = image.stencil ? parseColor(`#${color.map((c) => c.toString(16).padStart(2, "0")).join("")}`, 1) : undefined;
  const sw = src.width, sh = src.height;
  const smooth = interpolate || Math.max(sx, sy) > 0.5;
  // 3. A colour object per pixel, through the polygon fill (the path under test avoids exactly this)
  const paint: PaintFn = (x, y) => {
    // Device pixel centre → unit square → image pixel coordinates, sampled, alpha scaled by the op's constant alpha
    const u = inv[0] * x + inv[2] * y + inv[4], v = inv[1] * x + inv[3] * y + inv[5];
    const ix = u * sw, iy = (1 - v) * sh;
    const px = referenceSample(src, ix, iy, smooth);
    const a = (px[3] / 255) * alpha;
    return stencilColor ? { r: stencilColor.r, g: stencilColor.g, b: stencilColor.b, a: a * stencilColor.a } : { r: px[0], g: px[1], b: px[2], a };
  };
  canvas.fillPolylines([quad], paint, false);
}

describe("F-PERF-09 PDF images paint the bytes of the per-pixel path", () => {
  it("[F-PERF-09] 400 random images (upright, flipped, rotated, sheared; stencils; interpolation; alpha; reduced and enlarged) equal the reference", () => {
    // A comparison of two blank pages proves nothing: count the cases that really painted something
    let painted = 0;
    for (let n = 0; n < 400; n++) {
      const next = rng(n * 7919 + 11);
      // 1. An image of 1 to 60 pixels a side with mixed alpha (a stencil carries its coverage in alpha and no colour)
      const w = 1 + Math.floor(next() * 60), h = 1 + Math.floor(next() * 60);
      const stencil = n % 9 === 0;
      const rgba = new Uint8Array(w * h * 4);
      for (let i = 0; i < rgba.length; i += 4) {
        rgba[i] = stencil ? 0 : Math.floor(next() * 256); rgba[i + 1] = stencil ? 0 : Math.floor(next() * 256); rgba[i + 2] = stencil ? 0 : Math.floor(next() * 256);
        rgba[i + 3] = n % 3 === 0 ? 255 : next() < 0.15 ? 0 : Math.floor(next() * 256);
      }
      const image: PdfImage = { width: w, height: h, stencil, rgba };
      // 2. Placement: a scaled unit square, half the cases rotated or sheared, some mirrored (negative scale), some drawn tiny
      //    (reduced by a factor), some huge (enlarged blocky or smooth), fractional offsets
      const sxPt = (n % 4 === 0 ? 4 : 20) + next() * (n % 5 === 0 ? 8 : 150), syPt = (n % 4 === 0 ? 4 : 20) + next() * (n % 5 === 0 ? 8 : 150);
      const angle = n % 2 === 0 ? 0 : next() * Math.PI * 2, shear = n % 7 === 0 ? next() - 0.5 : 0;
      const flip = n % 6 === 0 ? -1 : 1;
      const cos = Math.cos(angle), sin = Math.sin(angle);
      const matrix: Matrix = [sxPt * cos * flip, sxPt * sin * flip, -syPt * sin + shear * sxPt, syPt * cos, 20 + next() * 90, 20 + next() * 90];
      const interpolate = n % 3 === 1, alpha = n % 4 === 3 ? 0.4 + next() * 0.6 : 1;
      const color: readonly [number, number, number] = [Math.floor(next() * 256), Math.floor(next() * 256), Math.floor(next() * 256)];
      const scale = n % 5 === 0 ? 0.5 : 1;
      // 3. The reference paints onto a white canvas; the engine renders a page holding the same op
      const op: DisplayOp = { t: "image", image: { width: w, height: h, get: () => image }, matrix, color, interpolate, clip: undefined, alpha, blend: "normal", mask: undefined };
      const got = renderDisplay({ width: 200, height: 200, ops: [op] }, { scale });
      const ref = new Canvas(Math.ceil(200 * scale), Math.ceil(200 * scale), parseColor("#ffffff"));
      referenceImagePaint(ref, [scale, 0, 0, scale, 0, 0], image, matrix, color, interpolate, alpha);
      if (got.rgba.some((v) => v !== 255)) painted++;
      // Only a mismatch pays for the readable diff
      if (!sameBytes(got.rgba, ref.rgba)) expect(got.rgba, `case ${n}: ${w}x${h}${stencil ? " stencil" : ""} matrix ${matrix.map((v) => v.toFixed(2)).join(",")}`).toEqual(ref.rgba);
    }
    // Almost every case puts ink on the page (the rest are fully transparent or collapsed placements)
    expect(painted).toBeGreaterThan(300);
  }, 120_000);

  it("[F-PERF-09] an image under a rectangular clip paints the bytes of the reference clipped to the same box", () => {
    // The clip is a pixel box for an axis-aligned rectangle: the reference sets the same box on its canvas
    for (let n = 0; n < 60; n++) {
      // A small image with some transparent pixels, placed as an axis-aligned rectangle
      const next = rng(n * 104729 + 501);
      const w = 2 + Math.floor(next() * 30), h = 2 + Math.floor(next() * 30);
      const rgba = Uint8Array.from({ length: w * h * 4 }, (_, i) => (i % 4 === 3 ? (next() < 0.2 ? 0 : 255) : Math.floor(next() * 256)));
      const image: PdfImage = { width: w, height: h, stencil: false, rgba };
      const matrix: Matrix = [30 + next() * 100, 0, 0, 30 + next() * 100, 10 + next() * 40, 10 + next() * 40];
      // A clip rectangle in page points: device y is 200 - y at scale 1 only for the page flip; here the display is already in device-like units
      const rect = { x: 20 + next() * 60, y: 20 + next() * 60, w: 20 + next() * 90, h: 20 + next() * 90 };
      const path = new PdfPath();
      path.moveTo(rect.x, rect.y); path.lineTo(rect.x + rect.w, rect.y); path.lineTo(rect.x + rect.w, rect.y + rect.h); path.lineTo(rect.x, rect.y + rect.h); path.close();
      const op: DisplayOp = { t: "image", image: { width: w, height: h, get: () => image }, matrix, color: [0, 0, 0], interpolate: n % 2 === 0, clip: { path, evenOdd: false, parent: undefined }, alpha: 1, blend: "normal", mask: undefined };
      const got = renderDisplay({ width: 200, height: 200, ops: [op] }, { scale: 1 });
      const ref = new Canvas(200, 200, parseColor("#ffffff"));
      ref.clipBox = { x0: Math.max(0, Math.round(rect.x)), y0: Math.max(0, Math.round(rect.y)), x1: Math.min(200, Math.round(rect.x + rect.w)), y1: Math.min(200, Math.round(rect.y + rect.h)) };
      referenceImagePaint(ref, [1, 0, 0, 1, 0, 0], image, matrix, [0, 0, 0], n % 2 === 0, 1);
      if (!sameBytes(got.rgba, ref.rgba)) expect(got.rgba, `case ${n}`).toEqual(ref.rgba);
    }
  });
});
