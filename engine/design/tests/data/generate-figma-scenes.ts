// Writes figma-scenes.json: one small Figma `.fig` file per option of the format, and what v1.0 answers for it (every
// screen as PNG, sizes, text runs, warnings and outline).
// Run in a v1.0 checkout: npx vite-node <this file> <where to write figma-scenes.json>
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { deflateSync } from "node:zlib";

const v1 = process.cwd();
const { createTsEngine } = await import(v1 + "/packages/engine-ts/src/index.ts");
const { readFontPack } = await import(v1 + "/packages/node/src/fonts.ts");
const { limitsFor } = await import(v1 + "/packages/core/src/index.ts");
const { zipSync, strToU8, deflateSync: rawDeflate } = createRequire(v1 + "/packages/engine-ts/package.json")("fflate");

// ---- the schema ------------------------------------------------------------------------------------------------
type Field = { name: string; type?: string; array: boolean };
type Def = { name: string; kind: "enum" | "struct" | "message"; fields: Field[] };
/** `name:type` or `name:type[]`; enum members are bare names. */
const def = (name: string, kind: Def["kind"], spec: string): Def => ({
  name, kind,
  fields: spec.trim().split(/\s+/).map((s) => {
    const [n, t] = s.split(":");
    return { name: n!, type: t?.replace("[]", ""), array: t?.endsWith("[]") ?? false };
  }),
});
const NUMBERS = (names: string) => names.split(" ").map((n) => `${n}:float`).join(" ");
const DEFS: Def[] = [
  def("MessageType", "enum", "JOIN_START NODE_CHANGES"),
  def("NodeType", "enum", "NONE DOCUMENT CANVAS FRAME ROUNDED_RECTANGLE TEXT INSTANCE SYMBOL VECTOR BOOLEAN_OPERATION SECTION VARIABLE RECTANGLE ELLIPSE LINE STAR REGULAR_POLYGON SLICE GROUP CONNECTOR STICKY VARIABLE_SET VARIABLE_COLLECTION"),
  def("Phase", "enum", "CREATED REMOVED"),
  def("BlendMode", "enum", "PASS_THROUGH NORMAL MULTIPLY HUE SCREEN OVERLAY DARKEN LIGHTEN COLOR_DODGE COLOR_BURN HARD_LIGHT SOFT_LIGHT DIFFERENCE EXCLUSION UNSET LUMINOSITY"),
  def("PaintType", "enum", "SOLID GRADIENT_LINEAR GRADIENT_RADIAL IMAGE GRADIENT_ANGULAR GRADIENT_DIAMOND VIDEO EMOJI"),
  def("EffectType", "enum", "DROP_SHADOW INNER_SHADOW FOREGROUND_BLUR BACKGROUND_BLUR GRAIN NOISE GLASS"),
  def("Winding", "enum", "NONZERO ODD"),
  def("PropField", "enum", "VISIBLE TEXT_DATA OVERRIDDEN_SYMBOL_ID TOOLTIP"),
  def("GUID", "struct", "sessionID:uint localID:uint"),
  def("Vector", "struct", NUMBERS("x y")),
  def("Matrix", "struct", NUMBERS("m00 m01 m02 m10 m11 m12")),
  def("Color", "struct", NUMBERS("r g b a")),
  def("Area", "message", NUMBERS("x y w h")),
  def("ParentIndex", "message", "guid:GUID position:string"),
  def("Stop", "message", "color:Color position:float"),
  def("ImageRef", "message", "hash:byte[] dataBlob:uint"),
  def("Paint", "message", "type:PaintType color:Color opacity:float visible:bool blendMode:BlendMode stops:Stop[] transform:Matrix image:ImageRef imageScaleMode:string"),
  def("Effect", "message", "type:EffectType color:Color offset:Vector radius:float spread:float visible:bool blendMode:BlendMode blurOpType:string showShadowBehindNode:bool"),
  def("Path", "message", "windingRule:Winding commandsBlob:uint"),
  def("Blob", "message", "bytes:byte[]"),
  def("GUIDPath", "message", "guids:GUID[]"),
  def("TextStyle", "message", "styleID:uint fillPaints:Paint[]"),
  def("TextData", "message", "characters:string characterStyleIDs:uint[] styleOverrideTable:TextStyle[]"),
  def("Glyph", "message", "commandsBlob:uint position:Vector fontSize:float firstCharacter:uint rotation:float"),
  def("Baseline", "message", "position:Vector width:float lineY:float lineHeight:float firstCharacter:uint endCharacter:uint lineAscent:float"),
  def("Decoration", "message", "rects:Area[] styleID:uint"),
  def("DerivedTextData", "message", "glyphs:Glyph[] baselines:Baseline[] logicalIndexToCharacterOffsetMap:float[] decorations:Decoration[]"),
  def("FontName", "message", "family:string style:string"),
  def("Num", "message", "value:float units:string"),
  def("ArcData", "message", "startingAngle:float endingAngle:float innerRadius:float"),
  def("PropRef", "message", "defID:GUID componentPropNodeField:PropField"),
  def("SymbolId", "message", "guid:GUID"),
  def("PropValue", "message", "boolValue:bool textValue:TextData guidValue:GUID textDataValue:TextData symbolIdValue:SymbolId"),
  def("VarValue", "message", "value:PropValue"),
  def("PropAssignment", "message", "defID:GUID value:PropValue varValue:VarValue"),
  def("PropDef", "message", "id:GUID name:string parentPropDefId:GUID"),
  def("SymbolData", "message", "symbolID:GUID symbolOverrides:NodeChange[]"),
  def("NodeChange", "message", "guid:GUID phase:Phase parentIndex:ParentIndex type:NodeType name:string visible:bool opacity:float blendMode:BlendMode mask:bool size:Vector transform:Matrix " +
    "fillPaints:Paint[] strokePaints:Paint[] strokeWeight:float effects:Effect[] cornerRadius:float fillGeometry:Path[] strokeGeometry:Path[] symbolData:SymbolData derivedSymbolData:NodeChange[] " +
    "overrideKey:GUID guidPath:GUIDPath overrideLevel:int textData:TextData derivedTextData:DerivedTextData fontSize:float fontName:FontName componentPropRefs:PropRef[] " +
    "componentPropAssignments:PropAssignment[] componentPropDefs:PropDef[] frameMaskDisabled:bool resizeToFit:bool internalOnly:bool backgroundColor:Color booleanOperation:string " +
    "textAlignVertical:string textAlignHorizontal:string textAutoResize:string textCase:string textDecoration:string lineHeight:Num letterSpacing:Num strokeAlign:string strokeCap:string " +
    "strokeJoin:string dashPattern:float[] miterLimit:float borderStrokeWeightsIndependent:bool borderTopWeight:float borderRightWeight:float borderBottomWeight:float " +
    "borderLeftWeight:float rectangleTopLeftCornerRadius:float rectangleTopRightCornerRadius:float rectangleBottomRightCornerRadius:float rectangleBottomLeftCornerRadius:float " +
    "rectangleCornerRadiiIndependent:bool cornerSmoothing:float arcData:ArcData count:uint starInnerScale:float overriddenSymbolID:GUID backgroundOpacity:float backgroundEnabled:bool styleID:uint " +
    "prototypeInteractions:string[]"),
  def("Message", "message", "type:MessageType nodeChanges:NodeChange[] blobs:Blob[]"),
];
const BUILTIN = ["bool", "byte", "int", "uint", "float", "string"];

// ---- the kiwi writer -------------------------------------------------------------------------------------------
class W {
  out: number[] = [];
  uint(v: number): void { let x = v; while (x >= 128) { this.out.push((x % 128) | 128); x = Math.floor(x / 128); } this.out.push(x); }
  int(v: number): void { this.uint(v < 0 ? -2 * v - 1 : 2 * v); }
  float(v: number): void {
    const dv = new DataView(new ArrayBuffer(4));
    dv.setFloat32(0, v, true);
    const bits = dv.getUint32(0, true), rot = ((bits >>> 23) | (bits << 9)) >>> 0;
    if ((rot & 255) === 0) { this.out.push(0); return; }
    dv.setUint32(0, rot, true);
    for (let i = 0; i < 4; i++) this.out.push(dv.getUint8(i));
  }
  str(s: string): void { for (const b of strToU8(s)) this.out.push(b); this.out.push(0); }
}
const schemaBytes = (): Uint8Array => {
  const w = new W();
  w.uint(DEFS.length);
  for (const d of DEFS) {
    w.str(d.name);
    w.out.push(d.kind === "enum" ? 0 : d.kind === "struct" ? 1 : 2);
    w.uint(d.fields.length);
    d.fields.forEach((f, i) => {
      w.str(f.name);
      const at = f.type === undefined ? 0 : BUILTIN.includes(f.type) ? -BUILTIN.indexOf(f.type) - 1 : DEFS.findIndex((x) => x.name === f.type);
      if (f.type !== undefined && !BUILTIN.includes(f.type) && at < 0) throw new Error("type " + f.type);
      w.int(at);
      w.out.push(f.array ? 1 : 0);
      w.uint(i + (d.kind === "enum" ? 0 : 1));
    });
  }
  return Uint8Array.from(w.out);
};
const put = (w: W, ty: string, v: any, array: boolean): void => {
  if (array) {
    w.uint(v.length);
    for (const e of v) if (ty === "byte") w.out.push(e); else put(w, ty, e, false);
    return;
  }
  if (ty === "bool" || ty === "byte") { w.out.push(Number(v)); return; }
  if (ty === "int") { w.int(v); return; }
  if (ty === "uint") { w.uint(v); return; }
  if (ty === "float") { w.float(v); return; }
  if (ty === "string") { w.str(v); return; }
  const d = DEFS.find((x) => x.name === ty)!;
  if (d.kind === "enum") {
    const at = d.fields.findIndex((x) => x.name === v);
    if (at < 0) throw new Error(`${ty} ${v}`);
    w.uint(at); return;
  }
  if (d.kind === "struct") { for (const f of d.fields) put(w, f.type!, v[f.name], f.array); return; }
  for (const k of Object.keys(v)) if (!d.fields.some((f) => f.name === k)) throw new Error(`${ty} has no ${k}`);
  d.fields.forEach((f, i) => { if (v[f.name] !== undefined) { w.uint(i + 1); put(w, f.type!, v[f.name], f.array); } });
  w.uint(0);
};
const messageBytes = (m: any): Uint8Array => { const w = new W(); put(w, "Message", m, false); return Uint8Array.from(w.out); };
const canvasBytes = (m: any, table: string): Uint8Array => {
  // Figma's own schema types the style table as node changes: one scene writes it so
  DEFS.find((d) => d.name === "TextData")!.fields.find((f) => f.name === "styleOverrideTable")!.type = table;
  const out: number[] = [...strToU8("fig-kiwi"), 106, 0, 0, 0];
  for (const c of [rawDeflate(schemaBytes()), rawDeflate(messageBytes(m))]) out.push(c.length & 255, (c.length >> 8) & 255, (c.length >> 16) & 255, (c.length >>> 24) & 255, ...c);
  return Uint8Array.from(out);
};

// ---- pictures --------------------------------------------------------------------------------------------------
const crc = (b: Uint8Array): number => {
  let c = 0xffffffff;
  for (const v of b) { c ^= v; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; }
  return (c ^ 0xffffffff) >>> 0;
};
const png = (w: number, h: number, rgbaBytes: Uint8Array): Buffer => {
  const raw = Buffer.alloc(h * (w * 4 + 1));
  for (let y = 0; y < h; y++) Buffer.from(rgbaBytes.buffer, rgbaBytes.byteOffset + y * w * 4, w * 4).copy(raw, y * (w * 4 + 1) + 1);
  const chunk = (kind: string, data: Buffer): Buffer => {
    const out = Buffer.alloc(12 + data.length);
    out.writeUInt32BE(data.length, 0); out.write(kind, 4); data.copy(out, 8);
    out.writeUInt32BE(crc(out.subarray(4, 8 + data.length)), 8 + data.length);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
};
/** Six by three: a different colour in each cell, so scaling and placement show. */
const picture = png(6, 3, new Uint8Array(Array.from({ length: 18 }, (_, i) => [(i % 6) * 45, Math.floor(i / 6) * 110, (i * 37) % 256, 255]).flat()));
const HASH = [0xab, 0x01, 0xf0];
const HEX = "ab01f0";

// ---- nodes -----------------------------------------------------------------------------------------------------
const g = (id: number) => ({ sessionID: 1, localID: id });
const mat = (x: number, y: number) => ({ m00: 1, m01: 0, m02: x, m10: 0, m11: 1, m12: y });
const col = (r: number, gr: number, b: number, a = 1) => ({ r: r / 255, g: gr / 255, b: b / 255, a });
const solid = (r: number, gr: number, b: number, more = {}) => ({ type: "SOLID", color: col(r, gr, b), ...more });
const [red, blue, black, green, yellow] = [solid(230, 40, 30), solid(20, 60, 220), solid(0, 0, 0), solid(30, 180, 60), solid(250, 220, 40)];
const node = (id: number, parent: number | undefined, type: string, fields: any = {}, position = "!") =>
  ({ guid: g(id), ...(parent !== undefined ? { parentIndex: { guid: g(parent), position } } : {}), type, name: `n${id}`, ...fields });
const boxed = (id: number, parent: number, type: string, x: number, y: number, w: number, h: number, fields: any = {}, position = "!") =>
  node(id, parent, type, { transform: mat(x, y), size: { x: w, y: h }, ...fields }, position);
const pathBlob = (cmds: number[][]): number[] => {
  const out: number[] = [], dv = new DataView(new ArrayBuffer(4));
  for (const c of cmds) {
    out.push(c[0]!);
    for (const v of c.slice(1)) { dv.setFloat32(0, v, true); for (let i = 0; i < 4; i++) out.push(dv.getUint8(i)); }
  }
  return out;
};
const rectPath = (w: number, h: number) => pathBlob([[1, 0, 0], [2, w, 0], [2, w, h], [2, 0, h], [0]]);
const BLOBS: number[][] = [
  rectPath(200, 200), rectPath(40, 40), rectPath(80, 40),
  pathBlob([[1, 0, 0], [2, 40, 0], [2, 40, 40], [2, 0, 40], [0], [1, 5, 5], [2, 5, 35], [2, 35, 35], [2, 35, 5], [0]]), // 3 ring
  pathBlob([[1, 0, 0], [2, 0.5, 0], [2, 0.5, 0.7], [2, 0, 0.7], [0]]), // 4 glyph
  pathBlob([[1, 0, 60], [3, 30, -20, 60, 60], [4, 70, 90, 10, 90, 0, 60], [0]]), // 5 curves
  [], // 6 empty
  [1, 0, 0, 0, 0, 0, 0, 0, 0, 9], // 7 unknown command
  [1, 0, 0, 0, 0], // 8 cut short
  pathBlob([[2, 40, 40], [2, 0, 40]]), // 9 no move first
  pathBlob([[0]]), // 10 close alone
  pathBlob([[1, 5, 5]]), // 11 a move alone
  pathBlob([[1, 0, 0], [2, NaN, 0], [2, 40, 40]]), // 12 not a number
  pathBlob([[1, 0, 0], [2, 40, 0], [2, 0, 40], [0], [2, 40, 40]]), // 13 draws after a close
  pathBlob([[1, 0, 0], [2, 40, 0], [2, 40, 40], [2, 0, 40], [0], [1, 5, 5], [2, 35, 5], [2, 35, 35], [2, 5, 35], [0]]), // 14 both squares one way
];
const geom = (blob: number, rule?: string) => [{ commandsBlob: blob, ...(rule ? { windingRule: rule } : {}) }];
const message = (nodes: any[], blobs = BLOBS) => ({ type: "NODE_CHANGES", nodeChanges: nodes, blobs: blobs.map((bytes) => ({ bytes })) });
const root = [node(0, undefined, "DOCUMENT", { name: "Document" }), node(1, 0, "CANVAS", { name: "Page 1", backgroundColor: col(255, 255, 255) })];
/** The screen: a white 200 × 200 frame (id 10) holding `children`; `extra` nodes (components) come after it. */
const screen = (children: any[], extra: any[] = [], frame: any = {}) =>
  message([...root, boxed(10, 1, "FRAME", 0, 0, 200, 200, { fillPaints: [solid(255, 255, 255)], fillGeometry: geom(0), ...frame }), ...children, ...extra]);
/** A 140 × 120 box of a type in the screen, at (30, 30). */
const one = (type: string, fields: any = {}) => [boxed(20, 10, type, 30, 30, 140, 120, fields)];
const rect = (fields: any = {}) => one("ROUNDED_RECTANGLE", fields);
const sq = (id: number, parent: number, x: number, y: number, fill: any, fields: any = {}, position = "!") =>
  boxed(id, parent, "ROUNDED_RECTANGLE", x, y, 40, 40, { fillPaints: [fill], fillGeometry: geom(1), ...fields }, position);

// ---- paints, strokes, effects ----------------------------------------------------------------------------------
const stops = [{ color: col(255, 0, 0), position: 0 }, { color: col(0, 200, 0), position: 0.6 }, { color: col(0, 0, 255), position: 1 }];
const grad = (type: string, more: any = {}) => ({ type, stops, transform: { m00: 0.8, m01: 0.3, m02: 0.05, m10: -0.2, m11: 1.1, m12: 0.1 }, ...more });
const image = (mode?: string, more: any = {}) => ({ type: "IMAGE", image: { hash: HASH }, ...(mode ? { imageScaleMode: mode } : {}), ...more });
const stroked = (fields: any, type = "ROUNDED_RECTANGLE") => [boxed(20, 10, type, 40, 40, 120, 110, { fillPaints: [yellow], strokePaints: [black], strokeWeight: 16, ...fields })];
const shadow = (type: string, more: any = {}) => ({ type, color: col(0, 0, 0, 0.8), offset: { x: 10, y: 14 }, radius: 8, ...more });
const effected = (...effects: any[]) => [boxed(20, 10, "ROUNDED_RECTANGLE", 50, 50, 90, 80, { fillPaints: [yellow], effects })];
const behind = [sq(19, 10, 30, 30, blue)];

// ---- text --------------------------------------------------------------------------------------------------------
const text = (fields: any = {}, chars = "Hello wide world of text") =>
  boxed(20, 10, "TEXT", 20, 20, 150, 120, { fillPaints: [black], fontSize: 20, textData: { characters: chars }, ...fields });
const glyph = (x: number, first: number, more: any = {}) => ({ commandsBlob: 4, position: { x, y: 25 }, fontSize: 20, firstCharacter: first, ...more });
const baseline = (first: number, end: number, more: any = {}) => ({ position: { x: 0, y: 25 }, width: 60, lineY: 0, lineHeight: 30, firstCharacter: first, endCharacter: end, ...more });
const layout = (more: any = {}) => ({ glyphs: [glyph(0, 0), glyph(12, 1), glyph(24, 2)], baselines: [baseline(0, 3)], logicalIndexToCharacterOffsetMap: [0, 12, 24], ...more });
const stored = (derived: any = {}, fields: any = {}, chars = "Hiq") => text({ derivedTextData: layout(derived), ...fields }, chars);

// ---- instances -------------------------------------------------------------------------------------------------
/** A component (40) holding a red square (41); the screen holds an instance (30) of it at (10, 10). */
const inst = (instance: any = {}, symbol: any[] = [], square: any = {}, size = 40) =>
  screen([boxed(30, 10, "INSTANCE", 10, 10, size, size, { symbolData: { symbolID: g(40) }, ...instance })],
    [boxed(40, 1, "SYMBOL", 300, 0, 40, 40, {}, "\""), sq(41, 40, 0, 0, red, square), ...symbol]);
const rows = (...symbolOverrides: any[]) => ({ symbolData: { symbolID: g(40), symbolOverrides } });
const path = (...ids: number[]) => ({ guids: ids.map(g) });
/** Component 50 holds an instance (51) of component 40. */
const nested = (instance: any = {}, inner: any = {}, innerSize = 40) =>
  screen([boxed(30, 10, "INSTANCE", 10, 10, 100, 100, { symbolData: { symbolID: g(50) }, frameMaskDisabled: true, ...instance })], [
    boxed(40, 1, "SYMBOL", 300, 0, 40, 40, {}, "\""), sq(41, 40, 0, 0, red),
    boxed(50, 1, "SYMBOL", 400, 0, 100, 100, {}, "#"),
    boxed(51, 50, "INSTANCE", 20, 20, innerSize, innerSize, { symbolData: { symbolID: g(40) }, frameMaskDisabled: true, ...inner }),
  ]);
const ref = (id: number, field: string) => ({ componentPropRefs: [{ defID: g(id), componentPropNodeField: field }] });
const assign = (id: number, value: any, more: any = {}) => ({ componentPropAssignments: [{ defID: g(id), ...(value === undefined ? {} : { value }), ...more }] });
const label = (fields: any = {}) => boxed(42, 40, "TEXT", 0, 0, 80, 30, { fillPaints: [black], fontSize: 20, textData: { characters: "Hi" }, derivedTextData: layout(), ...ref(501, "TEXT_DATA"), ...fields }, "\"");

// ---- the scenes ------------------------------------------------------------------------------------------------
const scenes: Record<string, any> = {};
const add = (name: string, m: any) => { if (scenes[name]) throw new Error("twice " + name); scenes[name] = m; };
const on = (name: string, children: any[], extra: any[] = []) => add(name, screen(children, extra));

// Paints
on("paint-solid-default", rect({ fillPaints: [{ type: "SOLID" }] }));
on("paint-solid-opacity", rect({ fillPaints: [red, solid(20, 60, 220, { opacity: 0.4 })] }));
on("paint-solid-opacity-over", rect({ fillPaints: [solid(20, 60, 220, { opacity: 3 })] }));
on("paint-solid-opacity-under", rect({ fillPaints: [solid(20, 60, 220, { opacity: -1 })] }));
on("paint-hidden", rect({ fillPaints: [red, solid(20, 60, 220, { visible: false })] }));
on("paint-no-type", rect({ fillPaints: [{ color: col(1, 2, 3) }] }));
on("paint-video", rect({ fillPaints: [{ type: "VIDEO" }] }));
on("paint-emoji", rect({ fillPaints: [{ type: "EMOJI" }] }));
on("paint-64-of-65", rect({ fillPaints: [...Array.from({ length: 64 }, () => red), blue] }));
on("paint-fills-absent", rect({}));
for (const mode of ["MULTIPLY", "SCREEN", "OVERLAY", "DARKEN", "LIGHTEN", "COLOR_DODGE", "COLOR_BURN", "HARD_LIGHT", "SOFT_LIGHT", "DIFFERENCE", "EXCLUSION", "PASS_THROUGH", "UNSET", "HUE", "LUMINOSITY"])
  on(`paint-blend-${mode}`, rect({ fillPaints: [yellow, solid(120, 90, 200, { blendMode: mode })] }));
on("node-blend", [...behind, ...rect({ fillPaints: [solid(120, 90, 200)], blendMode: "MULTIPLY" })]);
on("node-blend-unknown", [...behind, ...rect({ fillPaints: [yellow], blendMode: "HUE" })]);
for (const type of ["GRADIENT_LINEAR", "GRADIENT_RADIAL", "GRADIENT_ANGULAR", "GRADIENT_DIAMOND"]) {
  on(`paint-${type}`, rect({ fillPaints: [grad(type)] }));
  on(`paint-${type}-no-transform`, rect({ fillPaints: [{ type, stops }] }));
}
on("paint-gradient-flat-transform", rect({ fillPaints: [grad("GRADIENT_LINEAR", { transform: { m00: 0, m01: 0, m02: 0, m10: 0, m11: 0, m12: 0 } })] }));
on("paint-gradient-no-stops", rect({ fillPaints: [red, { type: "GRADIENT_LINEAR" }] }));
on("paint-gradient-bare-stops", rect({ fillPaints: [{ type: "GRADIENT_LINEAR", stops: [{}, { position: 1, color: col(0, 0, 255) }] }] }));
on("paint-gradient-opacity", rect({ fillPaints: [grad("GRADIENT_RADIAL", { opacity: 0.5, blendMode: "MULTIPLY" })] }));
for (const mode of ["FILL", "FIT", "TILE", "STRETCH", "OTHER", undefined]) on(`paint-image-${mode ?? "default"}`, rect({ fillPaints: [image(mode)] }));
on("paint-image-opacity", rect({ fillPaints: [red, image("FILL", { opacity: 0.5, blendMode: "SCREEN" })] }));
on("paint-image-no-image", rect({ fillPaints: [red, { type: "IMAGE" }] }));
on("paint-image-empty-hash", rect({ fillPaints: [red, { type: "IMAGE", image: { hash: [] } }] }));
on("paint-image-long-hash", rect({ fillPaints: [red, { type: "IMAGE", image: { hash: Array.from({ length: 65 }, () => 1) } }] }));
on("paint-image-missing-file", rect({ fillPaints: [red, { type: "IMAGE", image: { hash: [9, 9] } }] }));
add("paint-image-embedded", message([...root, boxed(10, 1, "FRAME", 0, 0, 200, 200, {}), ...rect({ fillPaints: [{ type: "IMAGE", image: { hash: [7, 7], dataBlob: BLOBS.length } }] })], [...BLOBS, [...picture]]));
add("paint-image-embedded-empty-blob", message([...root, boxed(10, 1, "FRAME", 0, 0, 200, 200, {}), ...rect({ fillPaints: [{ type: "IMAGE", image: { hash: HASH, dataBlob: 6 } }] })]));

// Strokes
on("stroke-defaults", [boxed(20, 10, "ROUNDED_RECTANGLE", 40, 40, 120, 110, { strokePaints: [black] })]);
for (const align of ["INSIDE", "CENTER", "OUTSIDE", "DIAGONAL"]) on(`stroke-align-${align}`, stroked({ strokeAlign: align }));
for (const join of ["MITER", "ROUND", "BEVEL", "OTHER"]) on(`stroke-join-${join}`, stroked({ strokeAlign: "CENTER", strokeJoin: join }));
for (const cap of ["NONE", "ROUND", "SQUARE", "ARROW_LINES"]) on(`stroke-cap-${cap}`, [boxed(20, 10, "LINE", 40, 100, 100, 0, { strokePaints: [black], strokeWeight: 24, strokeCap: cap, strokeAlign: "CENTER" })]);
on("stroke-weight-zero", stroked({ strokeWeight: 0 }));
on("stroke-weight-negative", stroked({ strokeWeight: -4 }));
on("stroke-miter-low", [boxed(20, 10, "STAR", 30, 30, 140, 140, { strokePaints: [black], strokeWeight: 10, strokeAlign: "CENTER", miterLimit: 1.2 })]);
on("stroke-miter-under-one", [boxed(20, 10, "STAR", 30, 30, 140, 140, { strokePaints: [black], strokeWeight: 10, strokeAlign: "CENTER", miterLimit: 0.1 })]);
on("stroke-miter-high", [boxed(20, 10, "STAR", 30, 30, 140, 140, { strokePaints: [black], strokeWeight: 10, strokeAlign: "CENTER", miterLimit: 20 })]);
on("stroke-dashes", stroked({ strokeAlign: "CENTER", strokeWeight: 8, dashPattern: [20, 6, NaN, -3, 5] }));
on("stroke-dashes-13", stroked({ strokeAlign: "CENTER", strokeWeight: 8, dashPattern: [40, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 30] }));
on("stroke-sides", stroked({ borderStrokeWeightsIndependent: true, borderTopWeight: 4, borderRightWeight: 12, borderBottomWeight: 20, borderLeftWeight: -5 }));
on("stroke-sides-defaults", stroked({ borderStrokeWeightsIndependent: true, borderBottomWeight: 20 }));
on("stroke-sides-switched-off", stroked({ borderStrokeWeightsIndependent: false, borderBottomWeight: 40 }));
on("stroke-geometry", stroked({ strokeGeometry: geom(3, "ODD") }));
on("stroke-geometry-empty", stroked({ strokeGeometry: [] }));
on("stroke-geometry-two-paints", stroked({ strokeGeometry: geom(3), strokePaints: [red, solid(20, 60, 220, { opacity: 0.5 })] }));

// Stored outlines
on("fill-geometry", rect({ fillPaints: [red], fillGeometry: geom(5) }));
on("fill-geometry-empty", rect({ fillPaints: [red], fillGeometry: [] }));
on("fill-geometry-odd", rect({ fillPaints: [red], fillGeometry: geom(3, "ODD") }));
on("fill-geometry-nonzero", rect({ fillPaints: [red], fillGeometry: geom(3, "NONZERO") }));
on("fill-geometry-same-way-odd", rect({ fillPaints: [red], fillGeometry: geom(14, "ODD") }));
on("fill-geometry-same-way-nonzero", rect({ fillPaints: [red], fillGeometry: geom(14, "NONZERO") }));
on("fill-geometry-default-rule", rect({ fillPaints: [red], fillGeometry: geom(3) }));
for (const blob of [6, 7, 8, 9, 10, 11, 12, 13, 99]) on(`fill-geometry-blob-${blob}`, rect({ fillPaints: [red], fillGeometry: geom(blob) }));
on("fill-geometry-no-blob", rect({ fillPaints: [red], fillGeometry: [{ windingRule: "ODD" }] }));
on("fill-geometry-two", rect({ fillPaints: [red], fillGeometry: [...geom(1), ...geom(7), ...geom(2)] }));

// Effects
on("effect-drop", effected(shadow("DROP_SHADOW")));
on("effect-drop-defaults", effected({ type: "DROP_SHADOW" }));
on("effect-drop-spread", effected(shadow("DROP_SHADOW", { spread: 8 })));
on("effect-drop-spread-negative", effected(shadow("DROP_SHADOW", { spread: -6, radius: 0 })));
on("effect-drop-radius-negative", effected(shadow("DROP_SHADOW", { radius: -9 })));
on("effect-drop-blend", [...behind, ...effected(shadow("DROP_SHADOW", { color: col(200, 100, 0), blendMode: "MULTIPLY", radius: 0, offset: { x: -20, y: -20 } }))]);
on("effect-drop-blend-unknown", effected(shadow("DROP_SHADOW", { blendMode: "HUE" })));
on("effect-drop-behind", [boxed(20, 10, "ROUNDED_RECTANGLE", 50, 50, 90, 80, { fillPaints: [solid(250, 220, 40, { opacity: 0.3 })], effects: [shadow("DROP_SHADOW", { showShadowBehindNode: true })] })]);
on("effect-drop-hidden", effected(shadow("DROP_SHADOW", { visible: false })));
on("effect-inner", effected(shadow("INNER_SHADOW")));
on("effect-layer-blur", effected({ type: "FOREGROUND_BLUR", radius: 9 }));
on("effect-background-blur", [...behind, ...effected({ type: "BACKGROUND_BLUR", radius: 9 })]);
on("effect-progressive", effected({ type: "FOREGROUND_BLUR", radius: 9, blurOpType: "PROGRESSIVE" }));
for (const type of ["GRAIN", "NOISE", "GLASS"]) on(`effect-${type}`, effected({ type }));
on("effect-no-type", effected({ radius: 3 }));
on("effect-33", effected(...Array.from({ length: 32 }, () => ({ type: "GRAIN", visible: false })), shadow("DROP_SHADOW")));

// Node settings and shapes
on("node-hidden", rect({ fillPaints: [red], visible: false }));
on("node-visible", rect({ fillPaints: [red], visible: true }));
on("node-opacity", rect({ fillPaints: [red], opacity: 0.4 }));
on("node-opacity-over", rect({ fillPaints: [red], opacity: 7 }));
on("node-opacity-under", rect({ fillPaints: [red], opacity: -1 }));
on("node-mask", [boxed(20, 10, "ELLIPSE", 30, 30, 100, 100, { fillPaints: [black], mask: true }), boxed(21, 10, "ROUNDED_RECTANGLE", 60, 60, 100, 100, { fillPaints: [red] }, "\"")]);
on("node-no-size", [node(20, 10, "ROUNDED_RECTANGLE", { fillPaints: [red], transform: mat(30, 30) })]);
on("node-no-transform", [node(20, 10, "ROUNDED_RECTANGLE", { fillPaints: [red], size: { x: 50, y: 40 } })]);
on("node-negative-size", [boxed(20, 10, "ROUNDED_RECTANGLE", 30, 30, -50, 40, { fillPaints: [red] })]);
on("node-skew", [node(20, 10, "ROUNDED_RECTANGLE", { fillPaints: [red], strokePaints: [black], strokeWeight: 6, size: { x: 80, y: 60 }, transform: { m00: 1, m01: 0.5, m02: 30, m10: 0.2, m11: 1.4, m12: 20 } })]);
on("node-nan-transform", [node(20, 10, "ROUNDED_RECTANGLE", { fillPaints: [red], size: { x: 80, y: 60 }, transform: { m00: NaN, m01: 0, m02: 30, m10: 0, m11: 1, m12: 20 } })]);
on("radius-one", rect({ fillPaints: [red], cornerRadius: 30 }));
on("radius-negative", rect({ fillPaints: [red], cornerRadius: -30 }));
on("radius-smoothing", rect({ fillPaints: [red], cornerRadius: 40, cornerSmoothing: 0.8 }));
on("radius-each", rect({ fillPaints: [red], rectangleCornerRadiiIndependent: true, cornerRadius: 8, rectangleTopLeftCornerRadius: 40, rectangleTopRightCornerRadius: 0, rectangleBottomRightCornerRadius: 20, rectangleBottomLeftCornerRadius: -3 }));
on("radius-each-defaults", rect({ fillPaints: [red], rectangleCornerRadiiIndependent: true, cornerRadius: 24, rectangleTopRightCornerRadius: 4 }));
on("radius-each-off", rect({ fillPaints: [red], cornerRadius: 8, rectangleTopLeftCornerRadius: 40 }));
on("ellipse-default", one("ELLIPSE", { fillPaints: [red] }));
on("ellipse-arc", one("ELLIPSE", { fillPaints: [red], arcData: { startingAngle: 1, endingAngle: 4 } }));
on("ellipse-arc-donut", one("ELLIPSE", { fillPaints: [red], arcData: { startingAngle: 2, endingAngle: 6, innerRadius: 0.6 } }));
on("ellipse-ring", one("ELLIPSE", { fillPaints: [red], arcData: { innerRadius: 0.4 } }));
on("ellipse-inner-over", one("ELLIPSE", { fillPaints: [red], arcData: { startingAngle: 1, endingAngle: 3, innerRadius: 4 } }));
on("ellipse-arc-empty", one("ELLIPSE", { fillPaints: [red], arcData: {} }));
on("star-default", one("STAR", { fillPaints: [red] }));
on("star-seven", one("STAR", { fillPaints: [red], count: 7, starInnerScale: 0.7 }));
on("star-clamped-low", one("STAR", { fillPaints: [red], count: 1, starInnerScale: -3 }));
on("star-clamped-high", one("STAR", { fillPaints: [red], count: 1000, starInnerScale: 9 }));
on("polygon-default", one("REGULAR_POLYGON", { fillPaints: [red] }));
on("polygon-six", one("REGULAR_POLYGON", { fillPaints: [red], count: 6, starInnerScale: 0.2 }));
on("line", [boxed(20, 10, "LINE", 30, 100, 140, 0, { strokePaints: [black], strokeWeight: 4 })]);
on("shape-rectangle", one("RECTANGLE", { fillPaints: [red] }));
on("shape-vector", one("VECTOR", { fillPaints: [red], fillGeometry: geom(5) }));
on("shape-vector-bare", one("VECTOR", { fillPaints: [red] }));
on("shape-slice", one("SLICE", { fillPaints: [red] }));
for (const type of ["GROUP", "SECTION", "SYMBOL", "FRAME"]) on(`container-${type}`, [boxed(20, 10, type, 30, 30, 80, 80, { fillPaints: [blue] }), sq(21, 20, 60, 60, red)]);
on("container-frame-open", [boxed(20, 10, "FRAME", 30, 30, 80, 80, { fillPaints: [blue], frameMaskDisabled: true }), sq(21, 20, 60, 60, red)]);
on("container-resize-to-fit", [boxed(20, 10, "FRAME", 30, 30, 80, 80, { fillPaints: [blue], resizeToFit: true }), sq(21, 20, 60, 60, red)]);
on("unknown-with-outline", one("CONNECTOR", { fillPaints: [red], fillGeometry: geom(1) }));
on("unknown-with-stroke-outline", one("CONNECTOR", { strokePaints: [red], strokeGeometry: geom(1) }));
on("unknown-without-outline", [...one("STICKY", { fillPaints: [red] }), sq(21, 20, 0, 0, blue)]);
on("unknown-empty-outline", one("STICKY", { fillPaints: [red], fillGeometry: [] }));
on("no-type", [boxed(20, 10, undefined as any, 30, 30, 50, 50, { fillPaints: [red] })]);
on("variable-ignored", [sq(20, 10, 10, 10, red), node(21, 10, "VARIABLE"), node(22, 10, "VARIABLE_SET"), node(23, 10, "VARIABLE_COLLECTION")]);
on("removed-node", [sq(20, 10, 10, 10, red), sq(21, 10, 60, 10, blue), node(20, 10, "ROUNDED_RECTANGLE", { phase: "REMOVED" })]);
on("removed-then-back", [sq(20, 10, 10, 10, red), sq(21, 10, 20, 20, blue), node(20, 10, "ROUNDED_RECTANGLE", { phase: "REMOVED" }), sq(20, 10, 10, 10, green)]);
on("changed-twice", [sq(20, 10, 10, 10, red), sq(21, 10, 30, 30, blue), sq(20, 10, 10, 10, green)]);
on("order-by-position", [sq(20, 10, 10, 10, red, {}, "b"), sq(21, 10, 20, 20, blue, {}, "a"), sq(22, 10, 30, 30, green, {}, "a ")]);
on("order-same-position", [sq(22, 10, 30, 30, green), sq(20, 10, 10, 10, red), sq(21, 10, 20, 20, blue)]);
on("order-utf16", [sq(20, 10, 10, 10, red, {}, "\uffff"), sq(21, 10, 20, 20, blue, {}, "\u{1f600}")]);
for (const op of ["UNION", "SUBTRACT", "INTERSECT", "XOR", "OTHER", undefined])
  on(`boolean-${op ?? "default"}`, [boxed(20, 10, "BOOLEAN_OPERATION", 20, 20, 140, 140, { fillPaints: [red], ...(op ? { booleanOperation: op } : {}) }),
    boxed(21, 20, "ROUNDED_RECTANGLE", 0, 0, 90, 90), boxed(22, 20, "ELLIPSE", 40, 40, 90, 90, {}, "\"")]);
on("boolean-stored", [boxed(20, 10, "BOOLEAN_OPERATION", 20, 20, 140, 140, { fillPaints: [red], fillGeometry: geom(1) }), boxed(21, 20, "ROUNDED_RECTANGLE", 0, 0, 90, 90, { fillPaints: [blue] })]);
on("boolean-empty-geometry", [boxed(20, 10, "BOOLEAN_OPERATION", 20, 20, 140, 140, { fillPaints: [red], fillGeometry: [] }), boxed(21, 20, "ROUNDED_RECTANGLE", 0, 0, 90, 90)]);

// Pages and screens
const frame = (id: number, parent: number, x: number, y: number, w: number, h: number, more: any = {}, position = "!") =>
  boxed(id, parent, "FRAME", x, y, w, h, { fillPaints: [red], ...more }, position);
add("page-sections", message([...root, frame(10, 1, 0, 0, 100, 80, { name: "Home" }),
  boxed(11, 1, "SECTION", 500, 300, 400, 400, { name: "Flows" }, "\""), frame(12, 11, 10, 20, 50, 60, { name: "In A" }),
  boxed(13, 11, "SECTION", 100, 20, 70, 60, { name: "Deeper" }, "\""), frame(14, 13, 5, 5, 30, 20, { name: "In B" }),
  boxed(15, 1, "ROUNDED_RECTANGLE", 0, 500, 30, 30, { name: "loose" }, "#"),
  node(2, 0, "CANVAS", { name: "Internal", internalOnly: true }, "\""), frame(16, 2, 0, 0, 10, 10)]));
add("page-loose-only", message([...root, boxed(20, 1, "ROUNDED_RECTANGLE", 10, 10, 50, 40, { fillPaints: [red] }), boxed(21, 1, "ELLIPSE", 90, 90, 30, 30, { fillPaints: [blue] }, "\""),
  boxed(22, 1, "STICKY", 0, 0, 9, 9, {}, "#"), boxed(23, 1, "CONNECTOR", 0, 0, 40, 40, { fillGeometry: geom(1), fillPaints: [green] }, "$")]));
add("page-component-and-instance", message([...root, boxed(40, 1, "SYMBOL", 0, 0, 40, 40), sq(41, 40, 0, 0, red),
  boxed(30, 1, "INSTANCE", 100, 0, 40, 40, { symbolData: { symbolID: g(40) } }, "\""), sq(20, 1, 0, 0, blue, {}, "#")]));
add("page-two-canvases", message([...root, frame(10, 1, 0, 0, 40, 30), node(2, 0, "CANVAS", { name: "Second" }, "\""), frame(11, 2, 0, 0, 30, 40)]));
add("page-empty-canvas", message([...root, frame(10, 1, 0, 0, 40, 30), node(2, 0, "CANVAS", { name: "Empty" }, "\"")]));
add("page-only-empty", message([...root]));
add("page-no-document", message([node(1, undefined, "CANVAS", { name: "Alone" }), frame(10, 1, 0, 0, 40, 30)]));
add("page-document-not-parent", message([node(0, undefined, "DOCUMENT"), node(1, 99, "CANVAS", { name: "Stray" }), frame(10, 1, 0, 0, 40, 30)]));
add("page-no-canvas", message([node(0, undefined, "DOCUMENT"), frame(10, 77, 0, 0, 40, 30), sq(11, 78, 0, 0, blue, {}, "\"")]));
add("page-no-canvas-under-document", message([node(0, undefined, "DOCUMENT"), frame(10, 0, 0, 0, 40, 30)]));
add("page-no-canvas-changed-twice", message([frame(10, 77, 0, 0, 40, 30), frame(11, 77, 0, 0, 30, 40), frame(10, 77, 0, 0, 50, 20)]));
add("page-canvases-without-document", message([node(1, undefined, "CANVAS", { name: "A" }), frame(10, 1, 0, 0, 40, 30), node(2, undefined, "CANVAS", { name: "B" }), frame(11, 2, 0, 0, 30, 40), node(1, undefined, "CANVAS", { name: "A again" })]));
add("page-nothing", message([]));
add("page-internal-only-all", message([node(0, undefined, "DOCUMENT"), node(1, 0, "CANVAS", { internalOnly: true }), frame(10, 1, 0, 0, 40, 30)]));
const background = (more: any) => message([node(0, undefined, "DOCUMENT"), node(1, 0, "CANVAS", { name: "Page 1", ...more }), boxed(10, 1, "FRAME", 0, 0, 100, 80), sq(20, 10, 10, 10, red)]);
add("background-absent", background({}));
add("background-color", background({ backgroundColor: col(40, 80, 120) }));
add("background-alpha", background({ backgroundColor: col(40, 80, 120, 0.5) }));
add("background-opacity", background({ backgroundColor: col(40, 80, 120, 0.8), backgroundOpacity: 0.5 }));
add("background-disabled", background({ backgroundColor: col(40, 80, 120), backgroundEnabled: false }));
add("background-enabled", background({ backgroundColor: col(40, 80, 120), backgroundEnabled: true }));
add("canvas-no-name", message([node(0, undefined, "DOCUMENT"), { guid: g(1), type: "CANVAS", parentIndex: { guid: g(0) } }, { guid: g(10), type: "FRAME", parentIndex: { guid: g(1) }, size: { x: 30, y: 20 } }]));

// Text laid out by the engine
on("text-default", [text()]);
on("text-empty", [text({}, "")]);
on("text-no-data", [boxed(20, 10, "TEXT", 20, 20, 150, 120, { fillPaints: [black] })]);
on("text-no-size", [text({ fontSize: undefined })]);
on("text-size-huge", [text({ fontSize: 5000 }, "A")]);
on("text-size-zero", [text({ fontSize: 0 })]);
on("text-font", [text({ fontName: { family: "Liberation Serif", style: "Bold Italic" } })]);
on("text-font-empty", [text({ fontName: {} })]);
for (const [name, lineHeight] of [["pixels", { units: "PIXELS", value: 34 }], ["percent-100", { units: "PERCENT", value: 100 }], ["percent-150", { units: "PERCENT", value: 150 }],
  ["raw", { units: "RAW", value: 1.8 }], ["lower-pixels", { units: "pixels", value: 34 }], ["no-units", { value: 150 }], ["no-value", { units: "PIXELS" }], ["empty", {}]] as const)
  on(`text-line-height-${name}`, [text({ lineHeight })]);
on("text-spacing-pixels", [text({ letterSpacing: { units: "PIXELS", value: 4 } })]);
on("text-spacing-percent", [text({ letterSpacing: { units: "PERCENT", value: 25 } })]);
on("text-spacing-bare", [text({ letterSpacing: { value: 25 } })]);
on("text-spacing-empty", [text({ letterSpacing: {} })]);
for (const textAlignHorizontal of ["CENTER", "RIGHT", "JUSTIFIED", "OTHER"]) on(`text-align-${textAlignHorizontal}`, [text({ textAlignHorizontal })]);
for (const textAlignVertical of ["CENTER", "BOTTOM"]) on(`text-valign-${textAlignVertical}`, [text({ textAlignVertical })]);
for (const textAutoResize of ["WIDTH_AND_HEIGHT", "HEIGHT"]) on(`text-resize-${textAutoResize}`, [text({ textAutoResize, textAlignHorizontal: "CENTER" })]);
for (const textCase of ["UPPER", "LOWER", "TITLE", "ORIGINAL"]) on(`text-case-${textCase}`, [text({ textCase }, "heLLo WIDE world")]);
for (const textDecoration of ["UNDERLINE", "STRIKETHROUGH", "NONE"]) on(`text-decoration-${textDecoration}`, [text({ textDecoration })]);
on("text-stroke-ignored", [text({ strokePaints: [red], strokeWeight: 6, fillGeometry: geom(1), strokeGeometry: geom(1) })]);

// Stored layouts
on("stored", [stored()]);
on("stored-no-glyphs", [stored({ glyphs: [] })]);
on("stored-glyphs-absent", [text({ derivedTextData: { baselines: [baseline(0, 3)] } }, "Hiq")]);
on("stored-no-baselines", [stored({ baselines: [] })]);
on("stored-no-offsets", [stored({ logicalIndexToCharacterOffsetMap: undefined })]);
on("stored-short-offsets", [stored({ logicalIndexToCharacterOffsetMap: [5] })]);
on("stored-offsets-backwards", [stored({ logicalIndexToCharacterOffsetMap: [20, 4, 30] })]);
on("stored-narrow-line", [stored({ baselines: [baseline(0, 3, { width: 5 })] })]);
on("stored-baseline-defaults", [stored({ baselines: [{}] })]);
on("stored-baseline-no-line-y", [stored({ baselines: [{ position: { x: 3, y: 40 }, width: 30, lineAscent: 12, lineHeight: 18, firstCharacter: 0, endCharacter: 3 }] })]);
on("stored-baseline-range", [stored({ baselines: [baseline(1, 99), baseline(3, 1), baseline(2, 2)] })]);
on("stored-two-lines", [stored({ baselines: [baseline(0, 3), baseline(3, 6, { lineY: 30, position: { x: 0, y: 55 } })] }, {}, "ab \ncd ")]);
on("stored-blank-line", [stored({ baselines: [baseline(0, 3)] }, {}, "  \n")]);
on("stored-surrogates", [stored({ baselines: [baseline(0, 4)] }, {}, "a\u{1f600}b")]);
on("stored-glyph-size-zero", [stored({ glyphs: [glyph(0, 0, { fontSize: 0 }), glyph(12, 1)] })]);
on("stored-glyph-size-absent", [stored({ glyphs: [{ commandsBlob: 4, position: { x: 0, y: 25 } }, glyph(12, 1)] })]);
on("stored-glyph-empty-outline", [stored({ glyphs: [glyph(0, 0, { commandsBlob: 6 }), glyph(12, 1), glyph(24, 2, { commandsBlob: 99 })] })]);
on("stored-glyph-rotation", [stored({ glyphs: [glyph(0, 0, { rotation: 1 })] })]);
on("stored-glyph-no-position", [stored({ glyphs: [{ commandsBlob: 4, fontSize: 40 }] })]);
const table = [{ styleID: 7, fillPaints: [red] }, { styleID: 8 }, { styleID: 9, fillPaints: [] }];
on("stored-styles", [stored({ glyphs: [glyph(0, 0), glyph(12, 1), glyph(24, 2), glyph(36, 3)] }, { textData: { characters: "abcd", characterStyleIDs: [0, 7, 8, 9], styleOverrideTable: table } })]);
on("stored-styles-as-node-changes", [stored({}, { textData: { characters: "Hiq", characterStyleIDs: [7, 7, 7], styleOverrideTable: table } })]);
on("stored-style-missing", [stored({}, { textData: { characters: "Hiq", characterStyleIDs: [5, 5, 5], styleOverrideTable: table } })]);
on("stored-style-twice", [stored({}, { textData: { characters: "Hiq", characterStyleIDs: [7, 7, 7], styleOverrideTable: [{ styleID: 7, fillPaints: [red] }, { styleID: 7, fillPaints: [blue] }] } })]);
on("stored-decorations", [stored({ decorations: [{ rects: [{ x: 0, y: 28, w: 34, h: 3 }, { x: 0, y: 40, w: 0, h: 5 }, { x: 0, y: 40, w: 5, h: -1 }] }, { styleID: 7, rects: [{ x: 0, y: 50, w: 30, h: 4 }] }] }, { textData: { characters: "Hiq", styleOverrideTable: table } })]);
on("stored-gradient-fill", [stored({}, { fillPaints: [grad("GRADIENT_LINEAR")] })]);
on("stored-two-fills", [stored({}, { fillPaints: [red, solid(20, 60, 220, { opacity: 0.5 })] })]);
on("stored-no-fill", [stored({}, { fillPaints: undefined })]);

// Instances
add("instance", inst());
add("instance-override-by-id", inst(rows({ guidPath: path(41), fillPaints: [blue] })));
add("instance-override-by-key", inst(rows({ guidPath: path(900), fillPaints: [green] }), [], { overrideKey: g(900) }));
add("instance-override-key-twice", inst(rows({ guidPath: path(900), fillPaints: [green] }), [sq(43, 40, 0, 0, blue, { overrideKey: g(900) }, "\"")], { overrideKey: g(900) }, 80));
add("instance-override-id-beats-key", inst(rows({ guidPath: path(41), fillPaints: [green] }), [sq(43, 40, 0, 0, blue, { overrideKey: g(41) }, "\"")]));
add("instance-override-two", inst(rows({ guidPath: path(41), fillPaints: [blue] }, { guidPath: path(41), fillPaints: [green] })));
add("instance-override-level", inst(rows({ guidPath: path(41), fillPaints: [blue], overrideLevel: 3 }, { guidPath: path(41), fillPaints: [green] })));
add("instance-override-level-negative", inst(rows({ guidPath: path(41), fillPaints: [blue], overrideLevel: -3 }, { guidPath: path(41), fillPaints: [green] })));
add("instance-override-main", inst(rows({ guidPath: path(40), fillPaints: [blue] })));
add("instance-override-no-path", inst(rows({ fillPaints: [blue] }, { guidPath: {}, fillPaints: [blue] })));
add("instance-override-hides", inst(rows({ guidPath: path(41), visible: false })));
add("instance-derived", inst({ frameMaskDisabled: true, derivedSymbolData: [{ guidPath: path(41), transform: mat(20, 0), size: { x: 80, y: 40 }, fillGeometry: geom(2) }] }));
add("instance-derived-under-override", inst({ ...rows({ guidPath: path(41), fillPaints: [blue] }), derivedSymbolData: [{ guidPath: path(41), fillPaints: [green], transform: mat(5, 5) }] }));
add("instance-root-fields", inst({ fillPaints: [yellow], opacity: 0.6 }));
add("instance-main-fields", inst({}, [], {}, 60));
add("instance-no-symbol", screen([boxed(30, 10, "INSTANCE", 10, 10, 40, 40, { fillPaints: [yellow] })]));
add("instance-missing-main", inst({ symbolData: { symbolID: g(999) } }));
add("instance-overridden-symbol", inst({ overriddenSymbolID: g(44) }, [boxed(44, 1, "SYMBOL", 500, 0, 40, 40, {}, "$"), sq(45, 44, 0, 0, green)]));
add("instance-loop", inst({}, [boxed(42, 40, "INSTANCE", 0, 0, 10, 10, { symbolData: { symbolID: g(40) } })]));
add("instance-mutual-loop", inst({}, [boxed(42, 40, "INSTANCE", 0, 0, 30, 30, { symbolData: { symbolID: g(50) } }, "\""), boxed(50, 1, "SYMBOL", 400, 0, 30, 30, {}, "#"),
  sq(52, 50, 0, 0, blue), boxed(51, 50, "INSTANCE", 0, 0, 40, 40, { symbolData: { symbolID: g(40) } }, "\"")]));
add("nested", nested());
add("nested-outer-override", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51, 41), fillPaints: [green] }] } }, {}));
add("nested-outer-beats-inner", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51, 41), fillPaints: [green] }] } }, rows({ guidPath: path(41), fillPaints: [blue] })));
add("nested-inner-override", nested({}, rows({ guidPath: path(41), fillPaints: [blue] })));
add("nested-outer-on-instance", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51), transform: mat(50, 50) }] } }, {}));
const keyed = nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(800, 801), fillPaints: [green] }] } }, { overrideKey: g(800) });
keyed.nodeChanges.find((n: any) => n.guid.localID === 41).overrideKey = g(801);
add("nested-outer-by-key", keyed);
const derivedInner = { derivedSymbolData: [{ guidPath: path(41), transform: mat(30, 0), size: { x: 40, y: 40 }, fillPaints: [blue] }] };
add("nested-derived", nested({}, derivedInner));
add("nested-derived-stale-resized", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51), size: { x: 60, y: 60 } }] } }, derivedInner));
add("nested-derived-same-size", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51), size: { x: 40.000001, y: 40 } }] } }, derivedInner));
add("nested-derived-size-removed", nested({}, { ...derivedInner, size: undefined }));
add("nested-outer-derived-rows", nested({ derivedSymbolData: [{ guidPath: path(51, 41), fillPaints: [green] }] }, {}));
add("nested-outer-level", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51, 41), fillPaints: [green] }] } }, rows({ guidPath: path(41), fillPaints: [blue], overrideLevel: 5 })));
add("nested-level-tie", nested({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: path(51, 41), fillPaints: [green], overrideLevel: 1 }] } }, rows({ guidPath: path(41), fillPaints: [blue] })));
add("prop-hidden", inst(assign(500, { boolValue: false }), [], ref(500, "VISIBLE")));
add("prop-shown", inst(assign(500, { boolValue: true }), [], { ...ref(500, "VISIBLE"), visible: false }));
add("prop-bool-no-value", inst(assign(500, { textValue: { characters: "x" } }), [], ref(500, "VISIBLE")));
add("prop-unset", inst(assign(501, { boolValue: false }), [], ref(500, "VISIBLE")));
add("prop-empty-value", inst(assign(500, {}, { varValue: { value: { boolValue: false } } }), [], ref(500, "VISIBLE")));
add("prop-var-value", inst(assign(500, undefined, { varValue: { value: { boolValue: false } } }), [], ref(500, "VISIBLE")));
add("prop-value-beats-var", inst(assign(500, { boolValue: true }, { varValue: { value: { boolValue: false } } }), [], ref(500, "VISIBLE")));
add("prop-other-field", inst(assign(500, { boolValue: false }), [], ref(500, "TOOLTIP")));
add("prop-variant-copy", inst(assign(500, { boolValue: false }), [], { ...ref(502, "VISIBLE"), componentPropDefs: [{ id: g(502), parentPropDefId: g(500) }] }));
add("prop-named-copy", inst(assign(500, { boolValue: false }), [], { ...ref(502, "VISIBLE"), componentPropDefs: [{ id: g(502), name: "own", parentPropDefId: g(500) }] }));
add("prop-copy-cycle", inst(assign(500, { boolValue: false }), [], { ...ref(502, "VISIBLE"), componentPropDefs: [{ id: g(502), parentPropDefId: g(500) }, { id: g(500), parentPropDefId: g(502) }] }));
add("prop-over-row", inst({ ...assign(500, { boolValue: false }), ...rows({ guidPath: path(41), visible: true }) }, [], ref(500, "VISIBLE")));
add("prop-outer-wins", nested(assign(500, { boolValue: false }), { ...assign(500, { boolValue: true }) }));
const nestedProp = nested(assign(500, { boolValue: false }), assign(500, { boolValue: true }));
nestedProp.nodeChanges.find((n: any) => n.guid.localID === 41).componentPropRefs = [{ defID: g(500), componentPropNodeField: "VISIBLE" }];
add("prop-outer-wins-on-layer", nestedProp);
add("prop-text", inst({ frameMaskDisabled: true, ...assign(501, { textValue: { characters: "Yo there" } }) }, [label()]));
add("prop-text-data-value", inst({ frameMaskDisabled: true, ...assign(501, { textDataValue: { characters: "Else" } }) }, [label()]));
add("prop-text-unset", inst({ frameMaskDisabled: true }, [label()]));
add("prop-text-fresh-layout", inst({ frameMaskDisabled: true, ...assign(501, { textValue: { characters: "Yo" } }), derivedSymbolData: [{ guidPath: path(42), derivedTextData: layout({ glyphs: [glyph(0, 0, { fontSize: 40 })], baselines: [baseline(0, 2)] }) }] }, [label()]));
add("text-override-stale-layout", inst({ frameMaskDisabled: true, ...rows({ guidPath: path(42), textData: { characters: "New" } }) }, [label()]));
add("text-derived-without-text", inst({ frameMaskDisabled: true, derivedSymbolData: [{ guidPath: path(42), derivedTextData: layout({ glyphs: [glyph(30, 0, { fontSize: 40 })] }) }] }, [label()]));
const swap = [boxed(44, 1, "SYMBOL", 500, 0, 40, 40, {}, "$"), sq(45, 44, 0, 0, green)];
const swapping = (value: any) => screen([boxed(30, 10, "INSTANCE", 10, 10, 100, 100, { symbolData: { symbolID: g(50) }, ...assign(503, value) })], [
  boxed(40, 1, "SYMBOL", 300, 0, 40, 40, {}, "\""), sq(41, 40, 0, 0, red), boxed(50, 1, "SYMBOL", 400, 0, 100, 100, {}, "#"),
  boxed(51, 50, "INSTANCE", 20, 20, 40, 40, { symbolData: { symbolID: g(40) }, ...ref(503, "OVERRIDDEN_SYMBOL_ID") }), ...swap]);
add("prop-swap-guid", swapping({ guidValue: g(44) }));
add("prop-swap-symbol-id", swapping({ symbolIdValue: { guid: g(44) } }));
add("prop-swap-nothing", swapping({ boolValue: true }));
add("prop-swap-missing", swapping({ guidValue: g(999) }));
add("instance-in-section-screen", message([...root, boxed(11, 1, "SECTION", 500, 300, 400, 400), boxed(30, 11, "INSTANCE", 10, 20, 40, 40, { symbolData: { symbolID: g(40) } }),
  boxed(40, 1, "SYMBOL", 300, 0, 40, 40, {}, "\""), sq(41, 40, 0, 0, red)]));
add("instance-unknown-layer-inside", inst({}, [node(43, 40, "STICKY", {}, "\"")]));

// Two curves in a row: the second starts where the first ended
const curves = pathBlob([[1, 0, 60], [3, 20, 0, 40, 60], [3, 70, 130, 100, 20], [0]]);
add("fill-geometry-curves-in-a-row", message([...root, boxed(10, 1, "FRAME", 0, 0, 200, 200, { fillPaints: [blue], fillGeometry: geom(0) }), ...rect({ fillPaints: [red], fillGeometry: geom(BLOBS.length) })], [...BLOBS, curves]));
// Turned sections turn the box of the screens inside them, one section after the other
const turned = (angle: number, x: number, y: number) => ({ transform: { m00: Math.cos(angle), m01: -Math.sin(angle), m02: x, m10: Math.sin(angle), m11: Math.cos(angle), m12: y } });
add("page-sections-turned", message([...root, boxed(11, 1, "SECTION", 0, 0, 400, 400, turned(0.3, 500, 300)), frame(12, 11, 10, 20, 90, 40),
  boxed(13, 11, "SECTION", 0, 0, 200, 200, turned(0.5, 100, 20), "\""), frame(14, 13, 5, 5, 80, 30)]));
// The layers a file stores under a nested instance belong to another main: their keys do not count here
add("instance-key-under-nested-instance", inst(rows({ guidPath: path(900), fillPaints: [green] }), [boxed(43, 40, "INSTANCE", 0, 0, 10, 10, {}, "\""), sq(44, 43, 0, 0, blue, { overrideKey: g(900) })], { overrideKey: g(900) }));

// ---- run ----------------------------------------------------------------------------------------------------------
const engine = createTsEngine();
await engine.registerFonts(readFontPack(v1 + "/packages/fonts"));
const limits = limitsFor("desktop");
const out: Record<string, unknown> = {};
let i = 0;
for (const [name, m] of Object.entries(scenes)) {
  const files = { "canvas.fig": canvasBytes(m, name === "stored-styles-as-node-changes" ? "NodeChange" : "TextStyle"), "meta.json": strToU8(JSON.stringify({ file_name: "Test file" })), [`images/${HEX}`]: new Uint8Array(picture) };
  const bytes: Uint8Array = zipSync(files, { mtime: new Date(2026, 0, 1), level: 9 });
  let answer: any;
  try {
    const h: any = await engine.open({ name: "a.fig", bytes: new Uint8Array(bytes), limits });
    const sizes = [], pictures = [], runs = [];
    for (let p = 0; p < h.pageCount; p++) {
      sizes.push(h.pageSize(p));
      const b = await h.render({ page: p, scale: 1 });
      pictures.push(png(b.width, b.height, b.rgba).toString("base64"));
      runs.push(h.textRuns(p));
    }
    answer = { sizes, pictures, runs, warnings: h.warnings, outline: h.outline() };
    h.close?.();
  } catch (e: any) {
    answer = { error: e.constructor.name };
  }
  out[name] = { file: Buffer.from(bytes).toString("base64"), ...answer };
  i++;
}
writeFileSync(process.argv[process.argv.length - 1]!, JSON.stringify(out));
console.log(i, "scenes");
