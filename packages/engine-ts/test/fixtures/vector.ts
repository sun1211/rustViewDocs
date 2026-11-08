// A small writer of VectorCraft documents for tests: builds the JSON the reference's `serde` model writes (ids, appearance items, the
// `type`-tagged node kinds, anchors as `{p, in, out}`) and packs it as plain JSON, gzip, or version 4 with a binary tail. The documents are
// written from the schema in the study (`research/vectorcraft-study-and-port.md` §5.1), not exported by VectorCraft.
import { gzipSync, zlibSync } from "fflate";

/** A JSON object. */
export type J = Record<string, unknown>;

let nextId = 1;

/** A display colour `{model: "rgb"}` from 0..255 bytes. */
export const rgb = (r: number, g: number, b: number): J => ({ model: "rgb", r: r / 255, g: g / 255, b: b / 255 });
/** A solid paint. */
export const solid = (color: J): J => ({ type: "solid", color });
/** No paint. */
export const none: J = { type: "none" };
/** A fill item. */
export const fill = (paint: J, extra: J = {}): J => ({ kind: "fill", paint, ...extra });
/** A stroke item. */
export const stroke = (paint: J, width: number, extra: J = {}): J => ({ kind: "stroke", paint, width, ...extra });
/** Shorthand: a fill of an RGB colour. */
export const red = fill(solid(rgb(255, 0, 0))), green = fill(solid(rgb(0, 255, 0))), blue = fill(solid(rgb(0, 0, 255))), black = fill(solid(rgb(0, 0, 0)));

/** Anchors without handles from points. */
export function poly(points: readonly (readonly [number, number])[], closed = true): J {
  return { subpaths: [{ anchors: points.map((p) => ({ p: [p[0], p[1]] })), closed }] };
}
/** A rectangle path. */
export const rect = (x0: number, y0: number, x1: number, y1: number): J => poly([[x0, y0], [x1, 0 + y0], [x1, y1], [x0, y1]]);
/** A circle approximated by four Bézier segments (anchors with handles). */
export function circle(cx: number, cy: number, r: number): J {
  const k = 0.5522847498 * r;
  // The result of the steps above
  return { subpaths: [{ closed: true, anchors: [
    { p: [cx + r, cy], in: [cx + r, cy - k], out: [cx + r, cy + k] }, { p: [cx, cy + r], in: [cx + k, cy + r], out: [cx - k, cy + r] },
    { p: [cx - r, cy], in: [cx - r, cy + k], out: [cx - r, cy - k] }, { p: [cx, cy - r], in: [cx - k, cy - r], out: [cx + k, cy - r] },
  ] }] };
}

/** A node with the given kind object and appearance items. */
export function node(kind: J, items: readonly J[] = [], extra: J = {}): J {
  return { id: nextId++, appearance: { items }, kind, ...extra };
}
/** A path node. */
export const path = (p: J, items: readonly J[], extra: J = {}, kind: J = {}): J => node({ type: "path", path: p, ...kind }, items, extra);
/** A rectangle node. */
export const box = (x0: number, y0: number, x1: number, y1: number, items: readonly J[], extra: J = {}): J => path(rect(x0, y0, x1, y1), items, extra);
/** A group. */
export const group = (children: readonly J[], extra: J = {}, kind: J = {}): J => node({ type: "group", children, clip: false, ...kind }, [], extra);
/** A clip group: the first child is the clipping path. */
export const clipGroup = (clip: J, children: readonly J[], extra: J = {}): J => group([clip, ...children], extra, { clip: true });
/** A layer. */
export const layer = (children: readonly J[], extra: J = {}, kind: J = {}): J => node({ type: "layer", color: { Preset: 0 }, template: false, printable: true, children, ...kind }, [], extra);
/** A text node (point text, one run). */
export function text(x: number, y: number, str: string, size: number, color: J = rgb(0, 0, 0), extra: J = {}, style: J = {}): J {
  return node({ type: "text", kind: { kind: "point" }, xf: [1, 0, 0, 1, x, y], runs: [{ text: str, style: { font_family: "Liberation Sans", font_style: "Regular", size, tracking: 0, baseline_shift: 0, h_scale: 100, v_scale: 100, rotation: 0, fill: solid(color), stroke: none, stroke_width: 0, underline: false, strikethrough: false, all_caps: false, ...style } }], para: { justify: "Left" } }, [], extra);
}
/** A gradient paint over `stops` ([offset, colour, opacity?]). */
export function gradient(kind: "Linear" | "Radial", stops: readonly (readonly [number, J, number?])[], angle = 0, extra: J = {}): J {
  return { type: "gradient", gradient: { kind, stops: stops.map(([offset, color, opacity]) => ({ offset, color, opacity: opacity ?? 1, midpoint: 0.5 })) }, angle, ...extra };
}
/** An artboard record. */
export const artboard = (x0: number, y0: number, x1: number, y1: number, name = "Artboard 1", extra: J = {}): J => ({ id: nextId++, name, rect: { x0, y0, x1, y1 }, ...extra });
/** An effect record. */
export const effect = (id: string, params: J = {}): J => ({ id, params, visible: true });

/** Options of a document. */
export interface DocOptions {
  readonly artboards?: readonly J[];
  readonly layers: readonly J[];
  readonly format?: string;
  readonly version?: number;
  readonly symbols?: readonly J[];
  readonly patterns?: readonly J[];
  readonly images?: J;
  readonly title?: string;
  readonly extra?: J;
}

/** The JSON object of a document. A 200 × 200 artboard at the origin unless given. */
export function vectorDoc(o: DocOptions): J {
  // The header, then the document with its lists defaulted
  return {
    format: o.format ?? "vectorcraft", version: o.version ?? 4, generator: "VectorCraft test writer",
    document: { version: 1, title: o.title ?? "", units: "Points", color_mode: "Rgb", artboards: o.artboards ?? [artboard(0, 0, 200, 200)], layers: o.layers, symbols: o.symbols ?? [], patterns: o.patterns ?? [], ...(o.extra ?? {}) },
    images: o.images ?? {},
  };
}

/** A document as bytes: plain JSON, or gzip of it, with an optional binary tail (marker then data, offsets relative to the end of the marker). */
export function vectorBytes(doc: J, o: { readonly gzip?: boolean; readonly tail?: Uint8Array; readonly marker?: Uint8Array } = {}): Uint8Array {
  const json = new TextEncoder().encode(JSON.stringify(doc));
  // Prepare bytes
  let bytes = json;
  if (o.tail) {
    // JSON, the marker (its first byte is NUL), then the data
    const marker = o.marker ?? new Uint8Array([0, 0x56, 0x43, 0x42, 0x4c, 0x4f, 0x42, 0x0a]);
    bytes = new Uint8Array(json.length + marker.length + o.tail.length);
    bytes.set(json); bytes.set(marker, json.length); bytes.set(o.tail, json.length + marker.length);
  }
  return o.gzip ? gzipSync(bytes) : bytes;
}

/** CRC-32 of a byte range (PNG chunks). */
function crc32(b: Uint8Array): number {
  let c = 0xffffffff;
  for (const x of b) { c ^= x; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; }
  return (c ^ 0xffffffff) >>> 0;
}

/** A PNG (8-bit RGBA, unfiltered) of `w` × `h` pixels coloured by `at`, for image tests. */
export function png(w: number, h: number, at: (x: number, y: number) => readonly [number, number, number, number]): Uint8Array {
  // Scanlines each start with filter byte 0
  const raw = new Uint8Array(h * (w * 4 + 1));
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) raw.set(at(x, y), y * (w * 4 + 1) + 1 + x * 4);
  const chunk = (type: string, data: Uint8Array): Uint8Array => {
    // Length, type, data, CRC over type and data
    const out = new Uint8Array(12 + data.length), dv = new DataView(out.buffer);
    dv.setUint32(0, data.length); out.set(new TextEncoder().encode(type), 4); out.set(data, 8);
    dv.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
    return out;
  };
  const ihdr = new Uint8Array(13), dv = new DataView(ihdr.buffer);
  dv.setUint32(0, w); dv.setUint32(4, h); ihdr[8] = 8; ihdr[9] = 6;
  const parts = [Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10), chunk("IHDR", ihdr), chunk("IDAT", zlibSync(raw)), chunk("IEND", new Uint8Array())];
  const out = new Uint8Array(parts.reduce((a, p) => a + p.length, 0));
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}

/** The standard base64 of bytes (for inline images). */
export function b64(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s);
}
