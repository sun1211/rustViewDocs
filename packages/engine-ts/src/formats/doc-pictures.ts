// Inline pictures of Word 97-2003 files: sprmCPicLocation → a PICF in the Data stream → either the image bytes
// directly, or an OfficeArt inline shape whose BLIP store entry holds the picture (PNG, JPEG, DIB, EMF/WMF).
// Engine: $WORDCRAFT docbin::media (locate, inline_shape, sniff) and docbin::officeart (record, children, Props::apply,
// fbse_record, blip). Specifications: [MS-DOC] 2.9.190 PICF, [MS-ODRAW] 2.2.23-2.2.31 BLIPs.

import { unzlibSync } from "fflate";

/** A picture found for one inline anchor: size in points, MIME type, bytes and crop fractions. */
export interface DocPicture {
  readonly w: number; readonly h: number; readonly mime: string; readonly bytes: Uint8Array;
  readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number };
}

/** Largest picture and largest inflated metafile kept (bytes). */
const MAX_PICTURE_BYTES = 64 * 1024 * 1024, MAX_METAFILE = 64 * 1024 * 1024;
/** OfficeArt record types used here. */
const SP_CONTAINER = 0xf004, FBSE = 0xf007, FOPT = 0xf00b, FOPT2 = 0xf121, FOPT3 = 0xf122;
const BLIP_EMF = 0xf01a, BLIP_WMF = 0xf01b, BLIP_JPEG = 0xf01d, BLIP_PNG = 0xf01e, BLIP_DIB = 0xf01f, BLIP_JPEG_CMYK = 0xf02a;

const u16 = (b: Uint8Array, o: number): number | undefined => (o >= 0 && o + 2 <= b.length ? b[o]! | (b[o + 1]! << 8) : undefined);
const u32 = (b: Uint8Array, o: number): number | undefined => (o >= 0 && o + 4 <= b.length ? (b[o]! | (b[o + 1]! << 8) | (b[o + 2]! << 16) | (b[o + 3]! << 24)) >>> 0 : undefined);
const i16 = (b: Uint8Array, o: number): number => { const v = u16(b, o) ?? 0; return v & 0x8000 ? v - 0x10000 : v; };

/** One OfficeArt record: instance, type and body (cut to what the buffer holds). */
interface Rec { readonly inst: number; readonly typ: number; readonly body: Uint8Array }

/** The record at the start of a buffer and the bytes it spans. */
function record(buf: Uint8Array): { rec: Rec; used: number } | undefined {
  // Header: version/instance word, record type, body length; the body is cut to the buffer
  const verInst = u16(buf, 0), typ = u16(buf, 2), len = u32(buf, 4);
  if (verInst === undefined || typ === undefined || len === undefined) return undefined;
  const body = buf.subarray(8, Math.min(buf.length, 8 + len));
  return { rec: { inst: verInst >> 4, typ, body }, used: 8 + body.length };
}

/** Sibling records of a container body, within a shared record budget. */
function children(body: Uint8Array, budget: { n: number }): Rec[] {
  const out: Rec[] = [];
  // Records follow each other until the body or the budget ends (a truncated header stops the walk)
  for (let at = 0; budget.n > 0 && at + 8 <= body.length;) {
    const r = record(body.subarray(at));
    if (!r) break;
    // Each record counts against the budget so a deep or wide tree cannot multiply the work
    budget.n--;
    out.push(r.rec);
    at += r.used;
  }
  return out;
}

/** The shape properties a picture needs: the BLIP index (pib) and the crop fractions. */
function shapeProps(sp: Rec, budget: { n: number }): { pib?: number; crop: [number, number, number, number] } {
  const crop: [number, number, number, number] = [0, 0, 0, 0];
  let pib: number | undefined;
  for (const r of children(sp.body, budget)) {
    if (r.typ !== FOPT && r.typ !== FOPT2 && r.typ !== FOPT3) continue;
    // Property table: inst = count of 6-byte entries (opid, operand); complex data follows and is skipped
    const n = Math.min(r.inst, Math.floor(r.body.length / 6));
    for (let i = 0; i < n; i++) {
      const opid = u16(r.body, i * 6) ?? 0, op = u32(r.body, i * 6 + 2) ?? 0, pid = opid & 0x3fff;
      if (opid & 0x8000) continue;
      // cropFromTop/Bottom/Left/Right in 16.16 fixed point; pib is the 1-based BLIP index
      if (pid >= 0x100 && pid <= 0x103) { const v = (op | 0) / 65536; crop[[1, 3, 0, 2][pid - 0x100]!] = Number.isFinite(v) ? Math.min(0.99, Math.max(0, v)) : 0; }
      else if (pid === 0x104) pib = op;
    }
  }
  return pib !== undefined ? { pib, crop } : { crop };
}

/** The BLIP record of a BLIP store entry: embedded after the FBSE header, or in the delay stream at foDelay. */
function fbseBlip(fbse: Uint8Array, delay: Uint8Array): Rec | undefined {
  const foDelay = u32(fbse, 28), cbName = fbse[33];
  if (foDelay === undefined || cbName === undefined) return undefined;
  // Embedded first; otherwise the record sits in the delay stream (the Data stream)
  return record(fbse.subarray(36 + cbName))?.rec ?? record(delay.subarray(foDelay))?.rec;
}

/** Decodes a BLIP: bitmaps after their UID(s) and tag byte; metafiles after a 34-byte header, inflated if compressed. */
function blip(rec: Rec): { mime: string; bytes: Uint8Array } | undefined {
  // The odd instance of each type carries a second 16-byte UID
  const uids = rec.inst & 1 ? 32 : 16;
  if (rec.typ === BLIP_PNG || rec.typ === BLIP_JPEG || rec.typ === BLIP_JPEG_CMYK || rec.typ === BLIP_DIB) {
    const data = rec.body.subarray(uids + 1);
    if (!data.length || data.length > MAX_PICTURE_BYTES) return undefined;
    if (rec.typ === BLIP_PNG) return { mime: "image/png", bytes: data };
    if (rec.typ !== BLIP_DIB) return { mime: "image/jpeg", bytes: data };
    // DIB: add the 14-byte BMP file header it lacks (pixel offset after the header and palette)
    const hdr = u32(data, 0) ?? 0, bpp = u16(data, 14) ?? 24, used = u32(data, 32) ?? 0;
    if (hdr < 12 || hdr > 124) return undefined;
    const pal = (bpp <= 8 ? (used || 1 << bpp) : used) * 4, off = 14 + hdr + pal;
    const bmp = new Uint8Array(14 + data.length);
    bmp.set([0x42, 0x4d], 0);
    new DataView(bmp.buffer).setUint32(2, bmp.length, true);
    new DataView(bmp.buffer).setUint32(10, off, true);
    bmp.set(data, 14);
    return { mime: "image/bmp", bytes: bmp };
  }
  if (rec.typ === BLIP_EMF || rec.typ === BLIP_WMF) {
    // OfficeArtMetafileHeader: cbSize, rcBounds, ptSize, cbSave, compression (0 = deflate), filter
    const cbSize = u32(rec.body, uids) ?? 0, cbSave = u32(rec.body, uids + 28) ?? 0, compression = rec.body[uids + 32];
    const raw = rec.body.subarray(uids + 34, uids + 34 + cbSave);
    if (!raw.length || compression === undefined) return undefined;
    let bytes: Uint8Array;
    try {
      // The inflated size is capped: the declared size (bounded) or the metafile cap
      bytes = compression === 0 ? unzlibSync(raw, { out: new Uint8Array(Math.min(MAX_METAFILE, cbSize || MAX_METAFILE)) }) : raw;
    } catch {
      return undefined;
    }
    return bytes.length ? { mime: rec.typ === BLIP_EMF ? "image/x-emf" : "image/x-wmf", bytes } : undefined;
  }
  return undefined;
}

/** Offset of an image signature near the start of a PICF body (PNG, JPEG, GIF, BMP). */
function sniff(body: Uint8Array): { at: number; mime: string } | undefined {
  // Images may follow a short header of a few known sizes
  for (const at of [0, 8, 12, 16, 20, 22, 24, 32]) {
    // PNG, JPEG, GIF and BMP signatures
    const b = body.subarray(at);
    if (b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47) return { at, mime: "image/png" };
    if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return { at, mime: "image/jpeg" };
    if (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x38) return { at, mime: "image/gif" };
    if (b[0] === 0x42 && b[1] === 0x4d) return { at, mime: "image/bmp" };
  }
  return undefined;
}

/**
 * The picture whose PICF starts at `fcPic` in the Data stream. Sizes come from PICMID (goal size in twips scaled by
 * mx/my in thousandths); OfficeArt pictures also lose their cropped share. Undefined when nothing decodable is there.
 */
export function docPicture(data: Uint8Array, fcPic: number): DocPicture | undefined {
  const pic = data.subarray(fcPic);
  const lcb = u32(pic, 0), cb0 = u16(pic, 4), mm = u16(pic, 6);
  if (lcb === undefined || cb0 === undefined || mm === undefined || pic.length < 36) return undefined;
  const cbHeader = cb0 >= 0x20 && cb0 <= 0x100 ? cb0 : 0x44, end = Math.min(lcb, pic.length);
  // PICMID: goal width/height in twips and the scale factors in thousandths
  const dxa = i16(pic, 28), dya = i16(pic, 30), mx = u16(pic, 32) ?? 0, my = u16(pic, 34) ?? 0;
  const scale = (m: number): number => (m > 0 ? Math.min(100, Math.max(0.01, m / 1000)) : 1);
  const size = (goal: number, k: number, cut: number): number => Math.min(1584, Math.max(1, (goal / 20) * Math.max(0.01, 1 - cut) * k));
  // MM_SHAPE (0x64) and MM_SHAPEFILE (0x66): an OfficeArt inline shape follows the header (after a name for SHAPEFILE)
  if (mm === 0x64 || mm === 0x66) {
    const at = mm === 0x66 ? cbHeader + 1 + (pic[cbHeader] ?? 0) : cbHeader;
    const budget = { n: 10_000 };
    const recs = children(pic.subarray(at, end), budget);
    const sp = recs.find((r) => r.typ === SP_CONTAINER);
    const props = sp ? shapeProps(sp, budget) : { crop: [0, 0, 0, 0] as [number, number, number, number] };
    const fbses = recs.filter((r) => r.typ === FBSE);
    const fbse = (props.pib !== undefined ? fbses[props.pib - 1] : undefined) ?? fbses[0];
    const rec = fbse ? fbseBlip(fbse.body, data) : undefined;
    const b = rec ? blip(rec) : undefined;
    if (!b) return undefined;
    const [l, t, r, bt] = props.crop;
    return { w: size(dxa, scale(mx), l + r), h: size(dya, scale(my), t + bt), ...b, ...(l || t || r || bt ? { crop: { l, t, r, b: bt } } : {}) };
  }
  // Otherwise the image bytes follow the header directly
  const body = pic.subarray(cbHeader, end), hit = sniff(body);
  if (!hit || body.length - hit.at > MAX_PICTURE_BYTES) return undefined;
  return { w: size(dxa, scale(mx), 0), h: size(dya, scale(my), 0), mime: hit.mime, bytes: body.subarray(hit.at) };
}
