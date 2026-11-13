// Photo-like test documents (performance round 3, phase 0). Nothing big is committed: every picture is made in code from a seed,
// so a "12 MP photo" is a function call. The pictures are a smooth gradient plus noise, so they neither compress to nothing
// nor decode trivially, like a photograph. The documents built from them put the picture where the review found the cost:
// one full-width photo per Word page, a photo on the slide master that every slide shows, and a scanned PDF page.
import { deflateSync, crc32 } from "node:zlib";
import { encodeJpeg, type JpegOptions } from "./jpeg-encoder.js";
import { zip } from "./ooxml.js";
import { P_NS } from "./slides.js";
import { buildPdf } from "./pdf.js";

const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/** Straight-alpha RGBA pixels: a smooth colour field plus per-pixel noise, deterministic for a seed. */
export function photoPixels(w: number, h: number, seed = 1): Uint8Array {
  // Four bytes per pixel, filled row by row from a seeded generator (the same seed gives the same picture on every machine)
  const out = new Uint8Array(w * h * 4);
  // xorshift32 noise: cheap, and the same on every machine
  let s = (seed * 2654435761) >>> 0 || 1;
  for (let y = 0; y < h; y++) {
    // Slow vertical drift per row, so neighbouring rows differ a little (a photo has no perfectly flat areas)
    const vy = (y * 255) / Math.max(1, h - 1);
    for (let x = 0; x < w; x++) {
      s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0;
      const noise = (s & 31) - 16;
      const vx = (x * 255) / Math.max(1, w - 1);
      const o = (y * w + x) * 4;
      out[o] = Math.max(0, Math.min(255, Math.round(vx * 0.8 + 30 + noise)));
      out[o + 1] = Math.max(0, Math.min(255, Math.round(vy * 0.7 + 40 + (noise >> 1) + 20 * Math.sin(x / 37 + seed))));
      out[o + 2] = Math.max(0, Math.min(255, Math.round(255 - (vx + vy) / 2 + noise)));
      out[o + 3] = 255;
    }
  }
  return out;
}

/** Adds one PNG chunk (length, type, data, CRC) to a list. */
function chunk(type: string, data: Uint8Array): Uint8Array {
  // Length, four type letters, data, then the CRC of type and data (all big-endian)
  const out = new Uint8Array(12 + data.length), dv = new DataView(out.buffer);
  dv.setUint32(0, data.length);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  out.set(data, 8);
  dv.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
  return out;
}

/** An 8-bit RGB (or RGBA) PNG of the given pixels. */
export function pngOf(w: number, h: number, rgba: Uint8Array, alpha = false): Uint8Array {
  // 1. Scanlines: filter byte 0 (none), then the pixel bytes; the zlib level is low so a 12 MP picture builds in about a second
  const ch = alpha ? 4 : 3, raw = new Uint8Array(h * (1 + w * ch));
  for (let y = 0; y < h; y++) {
    const row = y * (1 + w * ch);
    for (let x = 0; x < w; x++) for (let k = 0; k < ch; k++) raw[row + 1 + x * ch + k] = rgba[(y * w + x) * 4 + k]!;
  }
  // 2. The header chunk: size, 8 bits per channel, colour type 2 (RGB) or 6 (RGBA)
  const head = new Uint8Array(13), dv = new DataView(head.buffer);
  dv.setUint32(0, w); dv.setUint32(4, h); head[8] = 8; head[9] = alpha ? 6 : 2;
  // 3. Signature, header, one data chunk, end marker, joined into one array
  const parts = [Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(raw, { level: 1 })), chunk("IEND", new Uint8Array(0))];
  const out = new Uint8Array(parts.reduce((a, p) => a + p.length, 0));
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}

/** A photo-like PNG. */
export function photoPng(w: number, h: number, seed = 1): Uint8Array { return pngOf(w, h, photoPixels(w, h, seed)); }

/** A photo-like baseline JPEG (see `jpeg-encoder.ts` for the options). */
export function photoJpeg(w: number, h: number, seed = 1, o: JpegOptions = { layout: "420" }): Uint8Array { return encodeJpeg(w, h, photoPixels(w, h, seed), o); }

/** The picture format of a photo document. */
export type PhotoFormat = "jpeg" | "png";

/** The bytes of picture number `i` of a document: distinct seeds make distinct pictures, otherwise all pages share one. */
function pictures(count: number, w: number, h: number, format: PhotoFormat, distinct: boolean): Uint8Array[] {
  const make = (seed: number): Uint8Array => (format === "jpeg" ? photoJpeg(w, h, seed) : photoPng(w, h, seed));
  if (!distinct) { const one = make(1); return Array.from({ length: count }, () => one); }
  return Array.from({ length: count }, (_, i) => make(i + 1));
}

/** Options of the photo documents. */
export interface PhotoDocOptions {
  /** Pictures (Word: pages; Slides: slides; PDF: pages). */
  readonly count: number;
  /** Picture size in pixels. */
  readonly w: number;
  readonly h: number;
  /** Picture format (default jpeg). */
  readonly format?: PhotoFormat;
  /** One picture per page, all different (default) or all the same bytes. */
  readonly distinct?: boolean;
  /** Word only: every drawing refers to ONE media part (one picture shown many times) instead of one part per page. */
  readonly sharedPart?: boolean;
}

/** A Word document with one full-text-width picture per page (each figure after the first starts a page). */
export function photoDocx(o: PhotoDocOptions): Uint8Array {
  const format = o.format ?? "jpeg", pics = pictures(o.count, o.w, o.h, format, (o.distinct ?? true) && !o.sharedPart);
  // With a shared part every drawing uses relationship rId10 and only one media part is stored
  const rid = (i: number): number => (o.sharedPart ? 10 : 10 + i);
  const stored = o.sharedPart ? pics.slice(0, 1) : pics;
  // 1. A 468 pt wide picture (6.5 in: the text width of US Letter with one-inch margins), its height from the aspect ratio
  const cx = 468 * 12700, cy = Math.round((468 * o.h) / o.w) * 12700;
  const NS_W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"';
  // Every figure after the first starts a new page (a break after the last one would add an empty page)
  const body = pics.map((_, i) => `<w:p>${i > 0 ? "<w:pPr><w:pageBreakBefore/></w:pPr>" : ""}<w:r><w:t>Figure ${i + 1}</w:t></w:r></w:p><w:p><w:r><w:drawing><wp:inline><wp:extent cx="${cx}" cy="${cy}"/><a:graphic><a:graphicData><a:blip r:embed="rId${rid(i)}"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>`).join("");
  // 2. The package: one media part and one relationship per picture
  const files: Record<string, string | Uint8Array> = {
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="word/document.xml"/></Relationships>`,
    "word/_rels/document.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${stored.map((_, i) => `<Relationship Id="rId${10 + i}" Type="${REL}/image" Target="media/photo${i}.${format === "jpeg" ? "jpg" : "png"}"/>`).join("")}</Relationships>`,
    "word/document.xml": `${X}<w:document ${NS_W}><w:body>${body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>`,
  };
  stored.forEach((p, i) => { files[`word/media/photo${i}.${format === "jpeg" ? "jpg" : "png"}`] = p; });
  return zip(files);
}

/** Options of the photo deck. */
export interface PhotoDeckOptions extends PhotoDocOptions {
  /** A full-slide picture on the slide master, shown by every slide (default true). */
  readonly masterPhoto?: boolean;
  /** Transition into every slide after the first: `fade`, with this many milliseconds (default 1000). */
  readonly fadeMs?: number;
}

/** A deck of `count` slides with a title each, a photo on the slide master and a fade into every slide. */
export function photoDeck(o: PhotoDeckOptions): Uint8Array {
  const format = o.format ?? "jpeg", ext = format === "jpeg" ? "jpg" : "png";
  const master = (o.masterPhoto ?? true) ? (format === "jpeg" ? photoJpeg(o.w, o.h, 99) : photoPng(o.w, o.h, 99)) : undefined;
  // Slide pictures: none by default (the master photo is the case under test); `distinct` adds one small own picture per slide
  const files: Record<string, string | Uint8Array> = {
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="ppt/presentation.xml"/></Relationships>`,
    "ppt/presentation.xml": `${X}<p:presentation ${P_NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>${Array.from({ length: o.count }, (_, i) => `<p:sldId id="${256 + i}" r:id="rId${i + 2}"/>`).join("")}</p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/></p:presentation>`,
    "ppt/_rels/presentation.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/slideMaster" Target="slideMasters/slideMaster1.xml"/>${Array.from({ length: o.count }, (_, i) => `<Relationship Id="rId${i + 2}" Type="${REL}/slide" Target="slides/slide${i + 1}.xml"/>`).join("")}</Relationships>`,
    // The master holds the photo: a picture shape that covers the slide, so every slide shows it
    "ppt/slideMasters/slideMaster1.xml": `${X}<p:sldMaster ${P_NS}><p:cSld><p:spTree>${master ? '<p:pic><p:nvPicPr><p:cNvPr id="2" name="Master photo"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId5"/></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9144000" cy="6858000"/></a:xfrm></p:spPr></p:pic>' : ""}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:sldMaster>`,
    "ppt/slideMasters/_rels/slideMaster1.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>${master ? `<Relationship Id="rId5" Type="${REL}/image" Target="../media/master.${ext}"/>` : ""}</Relationships>`,
    "ppt/slideLayouts/slideLayout1.xml": `${X}<p:sldLayout ${P_NS}><p:cSld><p:spTree/></p:cSld></p:sldLayout>`,
    "ppt/slideLayouts/_rels/slideLayout1.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>`,
  };
  if (master) files[`ppt/media/master.${ext}`] = master;
  // Every slide: a coloured box with a number, so slides differ, and a fade transition into it
  const fade = o.fadeMs ?? 1000;
  for (let i = 0; i < o.count; i++) {
    const colour = ["C0392B", "2980B9", "27AE60", "8E44AD", "F39C12"][i % 5]!;
    files[`ppt/slides/slide${i + 1}.xml`] = `${X}<p:sld ${P_NS}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="3" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1000000" y="2000000"/><a:ext cx="4000000" cy="1500000"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="${colour}"/></a:solidFill></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="4000"/><a:t>Slide ${i + 1}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:transition dur="${fade}"><p:fade/></p:transition></p:sld>`;
    files[`ppt/slides/_rels/slide${i + 1}.xml.rels`] = `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>`;
  }
  return zip(files);
}

/** Options of the scanned PDF. */
export interface ScanPdfOptions extends PhotoDocOptions {
  /** `dct` stores each page's picture as a JPEG stream (default), `flate` as raw RGB compressed with Flate. */
  readonly filter?: "dct" | "flate";
}

/** A PDF of `count` Letter pages, each painted by one page-sized image (a scan). */
export function scanPdf(o: ScanPdfOptions): Uint8Array {
  const dct = (o.filter ?? "dct") === "dct";
  const defs: Record<number, import("./pdf.js").ObjDef> = { 1: "<< /Type /Catalog /Pages 2 0 R >>" };
  const kids: string[] = [];
  const rgb = (seed: number): Uint8Array => { const px = photoPixels(o.w, o.h, seed), out = new Uint8Array(o.w * o.h * 3); for (let i = 0, j = 0; i < px.length; i += 4) { out[j++] = px[i]!; out[j++] = px[i + 1]!; out[j++] = px[i + 2]!; } return out; };
  const shared = (o.distinct ?? true) ? undefined : (dct ? photoJpeg(o.w, o.h, 1) : rgb(1));
  for (let i = 0; i < o.count; i++) {
    // Object numbers per page: page, content, image
    const page = 3 + i * 3, content = page + 1, image = page + 2;
    kids.push(`${page} 0 R`);
    defs[page] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents ${content} 0 R /Resources << /XObject << /Im0 ${image} 0 R >> >> >>`;
    // The image fills the page: a 612 × 792 pt matrix, then paint
    defs[content] = (c) => c.stream("", "q 612 0 0 792 0 0 cm /Im0 Do Q\n", true);
    const data = shared ?? (dct ? photoJpeg(o.w, o.h, i + 1) : rgb(i + 1));
    defs[image] = (c) => c.stream(`/Type /XObject /Subtype /Image /Width ${o.w} /Height ${o.h} /ColorSpace /DeviceRGB /BitsPerComponent 8${dct ? " /Filter /DCTDecode" : ""}`, data, !dct);
  }
  defs[2] = `<< /Type /Pages /Kids [${kids.join(" ")}] /Count ${o.count} >>`;
  return buildPdf(defs, { root: 1 });
}
