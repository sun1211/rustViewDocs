// A small writer of Figma `.fig` files for tests: a kiwi schema with the definitions the viewer reads (a reduced copy of Figma's own), a message encoder for it, and
// the container (header, deflate or zstd chunks, zip with `meta.json` and images). The files are written from the format description in the study
// (`research/figcraft-study-and-port.md` §11 and ADR 0024), not exported by Figma.
import { deflateSync, strToU8, zipSync } from "fflate";

/** A plain object value of a message. */
export type V = Record<string, unknown>;

type Ty = "bool" | "byte" | "int" | "uint" | "float" | "string" | (string & {});
export interface FField { readonly name: string; readonly type?: Ty; readonly array?: boolean }
export interface FDef { readonly name: string; readonly kind: "enum" | "struct" | "message"; readonly fields: readonly FField[] }

const f = (name: string, type: Ty, array = false): FField => ({ name, type, array });
const names = (...n: string[]): FField[] => n.map((name) => ({ name }));

/** The definitions: enums, structs and messages, in the order they are written. */
const DEFS: readonly FDef[] = [
  { name: "MessageType", kind: "enum", fields: names("JOIN_START", "NODE_CHANGES") },
  { name: "NodeType", kind: "enum", fields: names("NONE", "DOCUMENT", "CANVAS", "FRAME", "ROUNDED_RECTANGLE", "TEXT", "INSTANCE", "SYMBOL", "VECTOR", "BOOLEAN_OPERATION", "SECTION", "VARIABLE") },
  { name: "Phase", kind: "enum", fields: names("CREATED", "REMOVED") },
  { name: "BlendMode", kind: "enum", fields: names("PASS_THROUGH", "NORMAL", "MULTIPLY", "HUE") },
  { name: "PaintType", kind: "enum", fields: names("SOLID", "GRADIENT_LINEAR", "GRADIENT_RADIAL", "IMAGE") },
  { name: "EffectType", kind: "enum", fields: names("DROP_SHADOW", "INNER_SHADOW", "FOREGROUND_BLUR", "BACKGROUND_BLUR", "GRAIN") },
  { name: "Winding", kind: "enum", fields: names("NONZERO", "ODD") },
  { name: "PropField", kind: "enum", fields: names("VISIBLE", "TEXT_DATA", "OVERRIDDEN_SYMBOL_ID") },
  { name: "PropType", kind: "enum", fields: names("BOOL", "TEXT", "INSTANCE_SWAP", "VARIANT") },
  { name: "GUID", kind: "struct", fields: [f("sessionID", "uint"), f("localID", "uint")] },
  { name: "Vector", kind: "struct", fields: [f("x", "float"), f("y", "float")] },
  { name: "Matrix", kind: "struct", fields: ["m00", "m01", "m02", "m10", "m11", "m12"].map((n) => f(n, "float")) },
  { name: "Color", kind: "struct", fields: ["r", "g", "b", "a"].map((n) => f(n, "float")) },
  { name: "ParentIndex", kind: "message", fields: [f("guid", "GUID"), f("position", "string")] },
  { name: "Stop", kind: "struct", fields: [f("color", "Color"), f("position", "float")] },
  { name: "ImageRef", kind: "message", fields: [f("hash", "byte", true), f("dataBlob", "uint")] },
  { name: "Paint", kind: "message", fields: [f("type", "PaintType"), f("color", "Color"), f("opacity", "float"), f("visible", "bool"), f("blendMode", "BlendMode"), f("stops", "Stop", true), f("transform", "Matrix"), f("image", "ImageRef"), f("imageScaleMode", "string")] },
  { name: "Effect", kind: "message", fields: [f("type", "EffectType"), f("color", "Color"), f("offset", "Vector"), f("radius", "float"), f("spread", "float"), f("visible", "bool")] },
  { name: "Path", kind: "message", fields: [f("windingRule", "Winding"), f("commandsBlob", "uint")] },
  { name: "Blob", kind: "message", fields: [f("bytes", "byte", true)] },
  { name: "GUIDPath", kind: "message", fields: [f("guids", "GUID", true)] },
  { name: "TextData", kind: "message", fields: [f("characters", "string"), f("characterStyleIDs", "uint", true)] },
  { name: "Glyph", kind: "message", fields: [f("commandsBlob", "uint"), f("position", "Vector"), f("fontSize", "float"), f("firstCharacter", "uint")] },
  { name: "Baseline", kind: "message", fields: [f("position", "Vector"), f("width", "float"), f("lineY", "float"), f("lineHeight", "float"), f("firstCharacter", "uint"), f("endCharacter", "uint")] },
  { name: "DerivedTextData", kind: "message", fields: [f("glyphs", "Glyph", true), f("baselines", "Baseline", true), f("logicalIndexToCharacterOffsetMap", "float", true)] },
  { name: "FontName", kind: "message", fields: [f("family", "string"), f("style", "string")] },
  { name: "PropRef", kind: "message", fields: [f("defID", "GUID"), f("componentPropNodeField", "PropField")] },
  { name: "PropValue", kind: "message", fields: [f("boolValue", "bool"), f("textValue", "TextData"), f("guidValue", "GUID")] },
  { name: "PropAssignment", kind: "message", fields: [f("defID", "GUID"), f("value", "PropValue")] },
  { name: "PropDef", kind: "message", fields: [f("id", "GUID"), f("name", "string"), f("type", "PropType")] },
  { name: "SymbolData", kind: "message", fields: [f("symbolID", "GUID"), f("symbolOverrides", "NodeChange", true)] },
  {
    name: "NodeChange", kind: "message", fields: [
      f("guid", "GUID"), f("phase", "Phase"), f("parentIndex", "ParentIndex"), f("type", "NodeType"), f("name", "string"), f("visible", "bool"), f("opacity", "float"),
      f("blendMode", "BlendMode"), f("mask", "bool"), f("size", "Vector"), f("transform", "Matrix"), f("fillPaints", "Paint", true), f("strokePaints", "Paint", true),
      f("strokeWeight", "float"), f("effects", "Effect", true), f("cornerRadius", "float"), f("fillGeometry", "Path", true), f("strokeGeometry", "Path", true),
      f("symbolData", "SymbolData"), f("derivedSymbolData", "NodeChange", true), f("overrideKey", "GUID"), f("guidPath", "GUIDPath"), f("overrideLevel", "int"),
      f("textData", "TextData"), f("derivedTextData", "DerivedTextData"), f("fontSize", "float"), f("fontName", "FontName"), f("componentPropRefs", "PropRef", true),
      f("componentPropAssignments", "PropAssignment", true), f("componentPropDefs", "PropDef", true), f("frameMaskDisabled", "bool"), f("resizeToFit", "bool"),
      f("internalOnly", "bool"), f("backgroundColor", "Color"), f("prototypeInteractions", "string", true), f("booleanOperation", "string"), f("textAlignVertical", "string"),
    ],
  },
  { name: "Message", kind: "message", fields: [f("type", "MessageType"), f("nodeChanges", "NodeChange", true), f("blobs", "Blob", true)] },
];

const BUILTIN = ["bool", "byte", "int", "uint", "float", "string"];

// ---- the kiwi writer ------------------------------------------------------------------------------------------

/** A growing byte buffer. */
class W {
  readonly out: number[] = [];
  byte(b: number): void { this.out.push(b & 255); }
  uint(v: number): void { let x = v; while (x >= 128) { this.out.push((x % 128) | 128); x = Math.floor(x / 128); } this.out.push(x); }
  int(v: number): void { this.uint(v < 0 ? -2 * v - 1 : 2 * v); }
  float(v: number): void {
    // Zero is one byte; otherwise the float's bits rotated right by 23 (the exponent first), little-endian
    const dv = new DataView(new ArrayBuffer(4));
    dv.setFloat32(0, v, true);
    // The float's bits, rotated so that the exponent comes first
    const bits = dv.getUint32(0, true);
    const rot = ((bits >>> 23) | (bits << 9)) >>> 0;
    if ((rot & 255) === 0) { this.byte(0); return; }
    dv.setUint32(0, rot, true);
    for (let i = 0; i < 4; i++) this.byte(dv.getUint8(i));
  }
  str(s: string): void { for (const b of strToU8(s)) this.byte(b); this.byte(0); }
}

/** The binary schema of DEFS. */
export function schemaBytes(defs: readonly FDef[] = DEFS): Uint8Array {
  // The definition count, then each definition
  const w = new W();
  w.uint(defs.length);
  for (const d of defs) {
    w.str(d.name);
    w.byte(d.kind === "enum" ? 0 : d.kind === "struct" ? 1 : 2);
    w.uint(d.fields.length);
    // Each field: name, type (a built-in is `!index`, a definition its index), array flag, id or value
    d.fields.forEach((fl, i) => {
      // The field's name comes first
      w.str(fl.name);
      const t = fl.type;
      w.int(d.kind === "enum" || t === undefined ? 0 : BUILTIN.includes(t) ? -BUILTIN.indexOf(t) - 1 : defs.findIndex((x) => x.name === t));
      w.byte(fl.array ? 1 : 0);
      w.uint(i + (d.kind === "enum" ? 0 : 1));
    });
  }
  return Uint8Array.from(w.out);
}

/** Writes one value of a type. */
function put(w: W, ty: Ty, v: unknown, array: boolean): void {
  if (array) {
    // A byte array is its bytes; any other array its count then its elements
    const list = v as unknown[];
    w.uint(list.length);
    if (ty === "byte") { for (const b of list as ArrayLike<number>) w.byte(b); return; }
    for (const e of list) put(w, ty, e, false);
    return;
  }
  // Scalars write their own encoding
  switch (ty) {
    case "bool": w.byte(v ? 1 : 0); return;
    case "byte": w.byte(v as number); return;
    case "int": w.int(v as number); return;
    case "uint": w.uint(v as number); return;
    case "float": w.float(v as number); return;
    case "string": w.str(v as string); return;
    default: {
      // A definition: an enum by name, a struct by its fields in order, a message by tagged fields and a zero tag
      const def = DEFS.find((d) => d.name === ty)!;
      if (def.kind === "enum") { w.uint(def.fields.findIndex((x) => x.name === v)); return; }
      const o = v as V;
      if (def.kind === "struct") { for (const fl of def.fields) put(w, fl.type!, o[fl.name], fl.array ?? false); return; }
      def.fields.forEach((fl, i) => { if (o[fl.name] !== undefined) { w.uint(i + 1); put(w, fl.type!, o[fl.name], fl.array ?? false); } });
      w.uint(0);
    }
  }
}

/** The bytes of a message. */
export function messageBytes(msg: V): Uint8Array {
  const w = new W();
  put(w, "Message", msg, false);
  return Uint8Array.from(w.out);
}

// ---- compression and the container ------------------------------------------------------------------------------

/** A zstd frame holding the data in raw blocks (valid zstd; the decoder under test does the rest). */
export function zstdRaw(data: Uint8Array): Uint8Array {
  const out: number[] = [0x28, 0xb5, 0x2f, 0xfd];
  // Frame header: single segment with a 2-byte content size (the size less 256), or a 1-byte one below 256
  if (data.length < 256) out.push(0x20, data.length); else out.push(0x60, (data.length - 256) & 255, (data.length - 256) >> 8);
  // Blocks of at most 128 KiB: last flag, raw type, size
  for (let p = 0; p < data.length || p === 0; p += 131072) {
    const n = Math.min(131072, data.length - p), last = p + n >= data.length ? 1 : 0, h = (n << 3) | last;
    out.push(h & 255, (h >> 8) & 255, (h >> 16) & 255);
    for (let i = 0; i < n; i++) out.push(data[p + i]!);
    if (n === 0) break;
  }
  return Uint8Array.from(out);
}

/** The canvas: `fig-kiwi`, the version and the schema and message chunks. */
export function canvasBytes(msg: V, o: { readonly zstd?: boolean; readonly magic?: string; readonly schema?: Uint8Array; readonly raw?: Uint8Array } = {}): Uint8Array {
  const pack = (b: Uint8Array): Uint8Array => (o.zstd ? zstdRaw(b) : deflateSync(b));
  const chunks = [pack(o.schema ?? schemaBytes()), pack(o.raw ?? messageBytes(msg))];
  // Magic and version, then each chunk behind its little-endian length
  const out: number[] = [...strToU8(o.magic ?? "fig-kiwi"), 106, 0, 0, 0];
  for (const c of chunks) out.push(c.length & 255, (c.length >> 8) & 255, (c.length >> 16) & 255, (c.length >>> 24) & 255, ...c);
  return Uint8Array.from(out);
}

/** A `.fig` archive: `canvas.fig`, `meta.json`, a thumbnail and the images. */
export function figZip(msg: V, o: { readonly name?: string; readonly zstd?: boolean; readonly images?: Readonly<Record<string, Uint8Array>> } = {}): Uint8Array {
  const files: Record<string, Uint8Array> = { "canvas.fig": canvasBytes(msg, o.zstd ? { zstd: true } : {}), "meta.json": strToU8(JSON.stringify({ file_name: o.name ?? "Test file" })), "thumbnail.png": new Uint8Array([137, 80, 78, 71]) };
  for (const [hash, data] of Object.entries(o.images ?? {})) files[`images/${hash}`] = data;
  return zipSync(files);
}

// ---- nodes ----------------------------------------------------------------------------------------------------

/** A guid in session 1. */
export const g = (id: number): V => ({ sessionID: 1, localID: id });
/** A transform that moves a node to (x, y). */
export const mat = (x: number, y: number): V => ({ m00: 1, m01: 0, m02: x, m10: 0, m11: 1, m12: y });
/** A colour from 0..255 bytes. */
export const col = (r: number, gr: number, b: number, a = 1): V => ({ r: r / 255, g: gr / 255, b: b / 255, a });
/** A solid paint. */
export const solid = (r: number, gr: number, b: number, a = 1): V => ({ type: "SOLID", color: col(r, gr, b, a), opacity: 1, visible: true, blendMode: "NORMAL" });

/** A node change: its id, parent (with the position among siblings), type and fields. */
export function node(id: number, parent: number | undefined, type: string, fields: V = {}, position = "!"): V {
  return { guid: g(id), phase: "CREATED", ...(parent !== undefined ? { parentIndex: { guid: g(parent), position } } : {}), type, name: `n${id}`, visible: true, opacity: 1, transform: mat(0, 0), ...fields };
}

/** A box node at (x, y). */
export const boxed = (id: number, parent: number, type: string, x: number, y: number, w: number, h: number, fields: V = {}, position = "!"): V =>
  node(id, parent, type, { transform: mat(x, y), size: { x: w, y: h }, ...fields }, position);

/** A geometry blob of path commands: `[command, ...points]` with 0 close, 1 move, 2 line, 3 quadratic, 4 cubic. */
export function pathBlob(cmds: readonly (readonly number[])[]): Uint8Array {
  // Command bytes, each followed by its little-endian f32 points
  const out: number[] = [];
  const dv = new DataView(new ArrayBuffer(4));
  for (const c of cmds) {
    out.push(c[0]!);
    // Points are little-endian f32 pairs
    for (const v of c.slice(1)) { dv.setFloat32(0, v, true); for (let i = 0; i < 4; i++) out.push(dv.getUint8(i)); }
  }
  return Uint8Array.from(out);
}
/** The blob of a rectangle path. */
export const rectPath = (w: number, h: number): Uint8Array => pathBlob([[1, 0, 0], [2, w, 0], [2, w, h], [2, 0, h], [0]]);

/** A message with node changes and blobs. */
export const msg = (nodes: readonly V[], blobs: readonly Uint8Array[] = []): V => ({ type: "NODE_CHANGES", nodeChanges: nodes, blobs: blobs.map((bytes) => ({ bytes })) });

/** A document with one canvas ("Page 1", white) and the given nodes under it; node ids start at 10. */
export function oneCanvas(children: readonly V[], blobs: readonly Uint8Array[] = []): V {
  return msg([node(0, undefined, "DOCUMENT", { name: "Document" }), node(1, 0, "CANVAS", { name: "Page 1", backgroundColor: col(255, 255, 255) }), ...children], blobs);
}
