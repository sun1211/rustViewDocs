// Minimal PowerPoint packages for focused slide tests: one master, one layout, no theme, and the slides given.
import { zip } from "./ooxml.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
/** PresentationML namespaces used by every slide part. */
export const P_NS = 'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/** One slide: its shape tree (inner XML of p:spTree), optional timing/transition XML, relationships and parts. */
export interface SlideSpec {
  readonly tree: string;
  readonly timing?: string;
  readonly transition?: string;
  readonly rels?: readonly (readonly [string, string, string])[];
  readonly parts?: Readonly<Record<string, string | Uint8Array>>;
}

/** Relationship part; a type with a scheme is used as-is, otherwise it is an officeDocument relationship. */
const rels = (items: readonly (readonly [string, string, string])[]): string =>
  `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${items.map(([id, t, target]) => `<Relationship Id="${id}" Type="${t.includes(":") ? t : `${REL}/${t}`}" Target="${target}"/>`).join("")}</Relationships>`;

/** A filled rectangle shape (EMU geometry). */
export function rectShape(id: number, x: number, y: number, cx: number, cy: number, color: string): string {
  return `<p:sp><p:nvSpPr><p:cNvPr id="${id}" name="S${id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="${x}" y="${y}"/><a:ext cx="${cx}" cy="${cy}"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="${color}"/></a:solidFill></p:spPr></p:sp>`;
}

/** Main-sequence timing with one click group holding the given effect cTn XML. */
export function clickTiming(effect: string): string {
  return `<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par>${effect}</p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>`;
}

/** An effect cTn targeting a shape; `inner` holds extra behaviours (animEffect filter, animRot, animScale). */
export function effect(spid: number, cls: string, preset: number, subtype: number, dur: number, inner = ""): string {
  return `<p:cTn id="5" presetID="${preset}" presetClass="${cls}" presetSubtype="${subtype}" fill="hold" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>${inner}<p:set><p:cBhvr><p:cTn id="6" dur="${dur}"/><p:tgtEl><p:spTgt spid="${spid}"/></p:tgtEl></p:cBhvr></p:set></p:childTnLst></p:cTn>`;
}

/** A 4:3 deck (720 × 540 pt) with white slides built from the specs. */
export function pptxOf(slides: readonly SlideSpec[]): Uint8Array {
  // Master and layout carry no shapes so only the slide's own tree is drawn
  const master = `${X}<p:sldMaster ${P_NS}><p:cSld><p:spTree/></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:sldMaster>`;
  const layout = `${X}<p:sldLayout ${P_NS}><p:cSld><p:spTree/></p:cSld></p:sldLayout>`;
  // Package skeleton: content types, presentation with one id per slide, master and layout
  const files: Record<string, string | Uint8Array> = {
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": rels([["rId1", "officeDocument", "ppt/presentation.xml"]]),
    "ppt/presentation.xml": `${X}<p:presentation ${P_NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>${slides.map((_, i) => `<p:sldId id="${256 + i}" r:id="rId${i + 2}"/>`).join("")}</p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/></p:presentation>`,
    "ppt/_rels/presentation.xml.rels": rels([["rId1", "slideMaster", "slideMasters/slideMaster1.xml"], ...slides.map((_, i) => [`rId${i + 2}`, "slide", `slides/slide${i + 1}.xml`] as const)]),
    "ppt/slideMasters/slideMaster1.xml": master,
    "ppt/slideMasters/_rels/slideMaster1.xml.rels": rels([["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"]]),
    "ppt/slideLayouts/slideLayout1.xml": layout,
    "ppt/slideLayouts/_rels/slideLayout1.xml.rels": rels([["rId1", "slideMaster", "../slideMasters/slideMaster1.xml"]]),
  };
  // Each slide: background white, the given tree, timing and transition; its own relationships and extra parts
  slides.forEach((s, i) => {
    files[`ppt/slides/slide${i + 1}.xml`] = `${X}<p:sld ${P_NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></p:bgPr></p:bg><p:spTree>${s.tree}</p:spTree></p:cSld>${s.timing ?? ""}${s.transition ?? ""}</p:sld>`;
    files[`ppt/slides/_rels/slide${i + 1}.xml.rels`] = rels([["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"], ...(s.rels ?? [])]);
    for (const [k, v] of Object.entries(s.parts ?? {})) files[k] = v;
  });
  return zip(files);
}
