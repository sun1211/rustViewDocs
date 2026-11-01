// Slide geometry, fills, outlines and fonts (F-SLIDES-04, F-SLIDES-05, F-SLIDES-15).
import { describe, expect, it } from "vitest";
import type { SlidesHandle } from "@viewdocs/core";
import { POLY, polyPath } from "../src/slides/shapes.js";
import { fillOf, lineOf, parseTheme } from "../src/slides/theme.js";
import { parseXml } from "../src/package/xml.js";
import { pptx } from "./fixtures/ooxml.js";
import { openBytes } from "./helpers.js";

describe("slides geometry and paint", () => {
  it("[F-SLIDES-04] provides a broad set of preset shapes as closed polygons", () => {
    // At least 60 presets, each a closed polygon path
    expect(Object.keys(POLY).length).toBeGreaterThanOrEqual(60);
    expect(polyPath(POLY.triangle!, 0, 0, 10, 10, 90, false, false)).toMatch(/^M[\d. -]+L[\d. -]+L[\d. -]+ Z$/);
  });

  it("[F-SLIDES-05] reads linear gradients, picture fills and arrowheads", () => {
    // Default theme for scheme colour lookups
    const t = parseTheme(undefined, undefined);
    const grad = fillOf(parseXml('<spPr><gradFill><gsLst><gs pos="0"><srgbClr val="FF0000"/></gs><gs pos="100000"><schemeClr val="accent1"/></gs></gsLst><lin ang="5400000"/></gradFill></spPr>'), t);
    expect(grad).toEqual({ kind: "gradient", gradient: { angle: 90, stops: [{ pos: 0, color: "#ff0000" }, { pos: 1, color: "#4472c4" }] } });
    // Picture fill with a crop, and a dashed line with an arrowhead
    expect(fillOf(parseXml('<spPr><blipFill><blip r:embed="rId3"/><srcRect l="10000"/></blipFill></spPr>'), t)).toEqual({ kind: "picture", rid: "rId3", crop: { l: 0.1, t: 0, r: 0, b: 0 } });
    expect(lineOf(parseXml('<spPr><ln w="25400"><solidFill><srgbClr val="000000"/></solidFill><prstDash val="dash"/><tailEnd type="triangle"/></ln></spPr>'), t)).toMatchObject({ width: 2, dash: true, tail: "triangle" });
  });

  it("[F-SLIDES-15] reports theme fonts that were substituted", async () => {
    // Georgia and Verdana from the theme are not in the font pack
    const h = (await openBytes("a.pptx", pptx())) as SlidesHandle;
    await h.render({ slide: 0, scale: 0.1 });
    expect(h.missingFonts).toEqual(expect.arrayContaining(["Georgia", "Verdana"]));
  });
});
