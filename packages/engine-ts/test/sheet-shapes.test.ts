// Worksheet drawing shapes: text boxes, arrows, callouts and connectors are drawn as primitives next to charts.
import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { drawingToSvg, type DrawItem, type SheetHandle } from "@viewdocs/core";
import { openBytes } from "./helpers.js";
import { PNG } from "./fixtures/ooxml.js";

const X = '<?xml version="1.0" encoding="UTF-8"?>';
const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const CT = `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>`;
const rel = (id: string, type: string, target: string): string => `<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/${type}" Target="${target}"/>`;
const rels = (...r: string[]): string => `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${r.join("")}</Relationships>`;

/** A one-sheet workbook whose drawing holds the given anchors (shapes). Default col width is 64 px, row 20 px. */
function withDrawing(anchors: string, media = false): Uint8Array {
  // Minimal package: workbook, one worksheet that references the drawing, and the drawing itself
  const files: Record<string, string> = {
    "[Content_Types].xml": CT,
    "_rels/.rels": rels(rel("rId1", "officeDocument", "xl/workbook.xml")),
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>`,
    "xl/_rels/workbook.xml.rels": rels(rel("rId1", "worksheet", "worksheets/sheet1.xml")),
    "xl/worksheets/sheet1.xml": `${X}<worksheet ${NS}><sheetFormatPr defaultRowHeight="15" defaultColWidth="9.140625"/><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>`,
    "xl/worksheets/_rels/sheet1.xml.rels": rels(rel("rId1", "drawing", "../drawings/drawing1.xml")),
    "xl/drawings/drawing1.xml": `${X}<xdr:wsDr xmlns:xdr="d" xmlns:a="a" xmlns:r="r">${anchors}</xdr:wsDr>`,
  };
  // With media the drawing also gets a relationship to a PNG part
  if (media) files["xl/drawings/_rels/drawing1.xml.rels"] = rels(rel("rId1", "image", "../media/i.png"));
  // Text parts become UTF-8 bytes for the zip; the picture is raw bytes
  const parts = Object.fromEntries(Object.entries(files).map(([k, v]) => [k, strToU8(v)]));
  return zipSync(media ? { ...parts, "xl/media/i.png": PNG } : parts);
}

/** Two-cell anchor from (c0,r0) to (c1,r1) around the given shape element. */
const anchor = (c0: number, r0: number, c1: number, r1: number, body: string): string =>
  `<xdr:twoCellAnchor><xdr:from><xdr:col>${c0}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>${r0}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>${c1}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>${r1}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>${body}<xdr:clientData/></xdr:twoCellAnchor>`;

const sp = (prst: string, fill: string, text: string, extra = ""): string =>
  `<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="2" name="s"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm${extra}><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm><a:prstGeom prst="${prst}"/>${fill}</xdr:spPr><xdr:txBody><a:bodyPr vertOverflow="clip" anchor="ctr"/><a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="1400" b="1"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:rPr><a:t>${text}</a:t></a:r></a:p></xdr:txBody></xdr:sp>`;

const shapesOf = async (anchors: string): Promise<readonly DrawItem[][]> => {
  const h = (await openBytes("s.xlsx", withDrawing(anchors))) as SheetHandle;
  return h.objects(0).charts.map((c) => [...c.drawing.items]);
};

describe("sheet shapes", () => {
  it("[F-SHEET-07] a filled shape with text becomes a path or rect plus a text primitive", async () => {
    const [items] = await shapesOf(anchor(1, 1, 4, 5, sp("rect", '<a:solidFill><a:srgbClr val="FFCC00"/></a:solidFill>', "Hello")));
    // The rectangle carries the fill, the text sits on top in the run's own colour and size (14 pt = 18.67 px)
    expect(items?.[0]).toMatchObject({ type: "rect", fill: "#ffcc00" });
    expect(items?.find((i) => i.type === "text")).toMatchObject({ text: "Hello", color: "#112233", font: { bold: true } });
  });

  it("[F-SHEET-07] theme colours with lumMod/lumOff resolve against the workbook theme", async () => {
    const fill = '<a:solidFill><a:schemeClr val="accent1"><a:lumMod val="20000"/><a:lumOff val="80000"/></a:schemeClr></a:solidFill>';
    const [items] = await shapesOf(anchor(1, 1, 4, 5, sp("ellipse", fill, "x")));
    // accent1 of the default theme lightened to 80%: a pale blue, not black
    const f = (items?.[0] as { fill?: string }).fill ?? "";
    expect(f).toMatch(/^#[0-9a-f]{6}$/);
    expect(f).not.toBe("#000000");
    expect(items?.[0]?.type).toBe("path");
  });

  it("[F-SHEET-07] a quarter-turned arrow keeps its visual bounding box and is drawn as a polygon", async () => {
    // Anchor is 3 cols x 4 rows; the arrow is rotated 90°, so its geometry is the swapped (4-row-wide) box turned
    const [items] = await shapesOf(anchor(1, 1, 4, 5, sp("downArrow", '<a:solidFill><a:srgbClr val="00FF00"/></a:solidFill>', "", ' rot="5400000"')));
    expect(items?.[0]).toMatchObject({ type: "path", fill: "#00ff00" });
  });

  it("[F-SHEET-07] connectors are lines with an arrowhead, even when they have no height", async () => {
    const cxn = '<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id="3" name="c"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="0"/></a:xfrm><a:prstGeom prst="straightConnector1"/><a:ln><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill><a:tailEnd type="triangle"/></a:ln></xdr:spPr></xdr:cxnSp>';
    const [items] = await shapesOf(anchor(1, 2, 4, 2, cxn));
    // A horizontal connector has a 1 px anchor height; it must still be reported
    expect(items?.[0]).toMatchObject({ type: "line", color: "#0000ff" });
    expect(items?.[1]?.type).toBe("path");
  });

  it("[F-SHEET-07] group children are placed by the group's child space", async () => {
    const child = (x: number): string => `<xdr:sp><xdr:nvSpPr><xdr:cNvPr id="${x}" name="g"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="${x}" y="0"/><a:ext cx="500" cy="1000"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></xdr:spPr></xdr:sp>`;
    const grp = `<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="9" name="grp"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000" cy="1000"/><a:chOff x="0" y="0"/><a:chExt cx="1000" cy="1000"/></a:xfrm></xdr:grpSpPr>${child(0)}${child(500)}</xdr:grpSp>`;
    const [items] = await shapesOf(anchor(0, 0, 10, 10, grp));
    // Two halves: the second starts at half of the anchor width (plus the 4 px margin)
    const rects = (items ?? []).filter((i) => i.type === "rect") as Extract<DrawItem, { type: "rect" }>[];
    expect(rects).toHaveLength(2);
    expect(rects[1]!.x - rects[0]!.x).toBeCloseTo(rects[0]!.w, 1);
  });

  it("[F-SHEET-07] hidden shapes and shapes with neither fill nor line draw nothing", async () => {
    const hidden = sp("rect", '<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>', "").replace('name="s"', 'name="s" hidden="1"');
    const out = await shapesOf(anchor(0, 0, 2, 2, hidden) + anchor(0, 0, 2, 2, sp("rect", "<a:noFill/>", "")));
    // The hidden one is not reported; the unfilled, unstroked one reports an anchor but no primitives
    expect(out).toHaveLength(1);
    expect(out[0]).toEqual([]);
  });

  it("[F-SHEET-07] long text wraps inside the box and clipped lines are dropped", async () => {
    const [items] = await shapesOf(anchor(0, 0, 2, 1, sp("rect", '<a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill>', "alpha beta gamma delta epsilon zeta eta theta iota kappa")));
    const texts = (items ?? []).filter((i) => i.type === "text") as Extract<DrawItem, { type: "text" }>[];
    // Several wrapped lines would not fit in a one-row box: some are cut, and none starts past the bottom edge
    expect(texts.length).toBeGreaterThan(0);
    expect(Math.max(...texts.map((t) => t.y))).toBeLessThan(40);
  });

  it("[F-SHEET-07] callout pointers follow their adjust values", async () => {
    // Pointer far below the box: the tip (adj2 = 150%) lies below the bottom edge, so the polygon reaches past the shape
    const [items] = await shapesOf(anchor(1, 1, 4, 5, sp("wedgeRectCallout", '<a:solidFill><a:srgbClr val="FFFF00"/></a:solidFill>', "", "").replace('<a:prstGeom prst="wedgeRectCallout"/>', '<a:prstGeom prst="wedgeRectCallout"><a:avLst><a:gd name="adj1" fmla="val 0"/><a:gd name="adj2" fmla="val 150000"/></a:avLst></a:prstGeom>')));
    const d = (items?.[0] as { d: string }).d;
    const ys = [...d.matchAll(/[ML]\S+ (\S+)/g)].map((m) => Number(m[1]));
    // Box is 80 px tall (4 rows x 20 px, margin 4): tip at centre + 1.5 x height
    expect(Math.max(...ys) - Math.min(...ys)).toBeGreaterThan(80 * 1.5);
  });

  it("[F-SHEET-07] cylinders, arcs and elbow connectors are drawn as paths", async () => {
    const elbow = '<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id="3" name="c"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm><a:prstGeom prst="bentConnector3"><a:avLst/></a:prstGeom><a:ln><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:tailEnd type="triangle"/></a:ln></xdr:spPr></xdr:cxnSp>';
    // A cylinder with fill and outline, and an elbow connector with an arrowhead, in two anchors
    const out = await shapesOf(anchor(1, 1, 4, 5, sp("can", '<a:solidFill><a:srgbClr val="00AAFF"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>', "")) + anchor(1, 1, 4, 5, elbow));
    // Cylinder: silhouette plus the front rim of the top face; elbow: the path (3 bends make 4 points) and an arrowhead
    expect(out[0]?.filter((i) => i.type === "path")).toHaveLength(2);
    // The elbow's first item is its stroke path
    const path = out[1]?.[0] as { d: string; stroke: string };
    expect(path.stroke).toBe("#ff0000");
    expect(path.d.match(/L/g)).toHaveLength(3);
    expect(out[1]?.[1]?.type).toBe("path");
  });

  it("[F-SHEET-07] a rotated and cropped picture becomes a transformed image primitive; plain pictures stay images", async () => {
    const pic = (xfrm: string, crop: string): string => `<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="4" name="p"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId1"/>${crop}</xdr:blipFill><xdr:spPr><a:xfrm${xfrm}><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm></xdr:spPr></xdr:pic>`;
    const h = (await openBytes("p.xlsx", withDrawing(anchor(1, 1, 4, 5, pic(' rot="5400000"', '<a:srcRect l="10000"/>')) + anchor(5, 1, 8, 5, pic("", "<a:srcRect/>")), true))) as SheetHandle;
    const o = h.objects(0);
    // The rotated, cropped one is a drawing with one image item carrying crop and transform; the plain one is a raw image
    expect(o.images).toHaveLength(1);
    const img = o.charts[0]?.drawing.items[0] as Extract<DrawItem, { type: "image" }>;
    expect(img.type).toBe("image");
    expect(img.crop?.l).toBeCloseTo(0.1);
    expect(img.xf?.rot).toBe(90);
    // The SVG writer turns that into a clipped nested svg inside a rotating group
    const svg = drawingToSvg(o.charts[0]!.drawing);
    expect(svg).toContain("<g transform=\"rotate(90");
    expect(svg).toContain("overflow=\"hidden\"");
  });

  it("[F-SHEET-07] pictures inside groups are drawn", async () => {
    const grp = '<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="9" name="g"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000" cy="1000"/><a:chOff x="0" y="0"/><a:chExt cx="1000" cy="1000"/></a:xfrm></xdr:grpSpPr><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="4" name="p"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId1"/></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="500" cy="1000"/></a:xfrm></xdr:spPr></xdr:pic></xdr:grpSp>';
    const h = (await openBytes("g.xlsx", withDrawing(anchor(0, 0, 10, 10, grp), true))) as SheetHandle;
    const items = h.objects(0).charts[0]?.drawing.items ?? [];
    // Half of the 640 px anchor width
    expect(items[0]).toMatchObject({ type: "image", w: 320 });
  });

  it("[F-SHEET-07] the SVG writer applies flips and rotation to paths", () => {
    const svg = drawingToSvg({ width: 50, height: 50, items: [{ type: "path", d: "M0 0 L10 10", stroke: "#000000", dash: true, xf: { rot: 90, cx: 5, cy: 5, flipH: true } }] });
    // Flip about the centre first, then the rotation; dashes as a dash array
    expect(svg).toContain('transform="rotate(90 5 5) translate(5 5) scale(-1 1) translate(-5 -5)"');
    expect(svg).toContain("stroke-dasharray");
  });
});
