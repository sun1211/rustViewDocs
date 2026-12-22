// Records what `$SRC` reads from fonts (the bundled pack, small hand-built ones and damaged copies), how it measures
// text, and what its bidi and embedded-font functions give. Run from the `$SRC` checkout:
//   pnpm exec vite-node <this file> -- <fonts.jsonl> [<full.jsonl>]
// The first file gets a sample that is committed, the second every case.
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const ENGINE = `${process.cwd()}/packages/engine-ts`;
const PACK_DIR = `${process.cwd()}/packages/fonts`;
// v1.0 bounds how deep composite glyphs nest but not how many parts they have, so two changed bytes in a font can cost
// it more than 4 GB; so can contour end points that go backwards. The parser is recorded from a copy with the port's
// limits added.
let source = readFileSync(`${ENGINE}/src/fonts/truetype.ts`, "utf8");
const bound = (from: string, to: string): void => {
  if (!source.includes(from)) throw new Error(`truetype.ts no longer has: ${from}`);
  source = source.replace(from, to);
};
bound("const outlines = new Map", "let parts = 0, points = 0;\n  const outlines = new Map");
bound("if (nc >= 0) return decodeSimple(r, p, nc);", `if (nc >= 0) {
      const found = decodeSimple(r, p, nc);
      points -= found.contours.reduce((sum, c) => sum + c.length + 1, 0);
      if (points < 0) { bounded++; throw new FontFormatError("points"); }
      return found;
    }`);
bound("const sub = decode(comp, depth + 1);", 'if (--parts < 0) { bounded++; throw new FontFormatError("parts"); }\n      const sub = decode(comp, depth + 1);');
bound("try { outlines.set(gid, decode(gid, 0)); }", "parts = 4096; points = 200_000;\n      try { outlines.set(gid, decode(gid, 0)); }");
bound("let s = 0;\n", "let s = 0, total = 0;\n");
bound("contours.push(c);\n    s = e + 1;", 'total += c.length;\n    if (total > 20_000) { bounded++; throw new FontFormatError("points"); }\n    contours.push(c);\n    s = e + 1;');
source = `export let bounded = 0;\n${source}`;
const copy = join(mkdtempSync(join(tmpdir(), "vd-font-")), "truetype-bounded.ts");
writeFileSync(copy, source);
const limited = await import(copy);
const parseTrueType = limited.parseTrueType;
const { FontDb } = await import(`${ENGINE}/src/fonts/font-db.ts`);
const { bidiClass, bidiLevels, needsBidi, reverseRun, visualOrder } = await import(`${ENGINE}/src/fonts/bidi.ts`);
const { deobfuscateFont, embeddedSfnt, fontKey } = await import(`${ENGINE}/src/fonts/embedded.ts`);

let seed = 0x5eed;
const random = (n: number): number => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return Math.floor((seed / 0x100000000) * n);
};
const sha = (text: string): string => createHash("sha256").update(text).digest("hex").slice(0, 24);
const b64 = (bytes: Uint8Array): string => Buffer.from(bytes).toString("base64");

const manifest = JSON.parse(readFileSync(`${PACK_DIR}/manifest.json`, "utf8"));
const PACK = manifest.fonts.map((f: any) => ({
  id: f.file, family: f.family, style: f.style, bytes: new Uint8Array(readFileSync(`${PACK_DIR}/${f.file}`)),
}));
const packBytes = (file: string): Uint8Array => PACK.find((f: any) => f.id === `files/${file}`).bytes;

// ---- A small font builder ----

const u16 = (...v: number[]): number[] => v.flatMap((x) => [(x >> 8) & 255, x & 255]);
const u32 = (...v: number[]): number[] => v.flatMap((x) => [(x >>> 24) & 255, (x >>> 16) & 255, (x >>> 8) & 255, x & 255]);
const pad = (bytes: number[], n: number): number[] => [...bytes, ...new Array(Math.max(0, n - bytes.length)).fill(0)];

function sfnt(tables: [string, number[]][]): Uint8Array {
  let offset = 12 + tables.length * 16;
  const head = [...u32(0x00010000), ...u16(tables.length, 0, 0, 0)];
  const body: number[] = [];
  for (const [tag, data] of tables) {
    head.push(...[...tag].map((c) => c.charCodeAt(0)), ...u32(0, offset, data.length));
    body.push(...data);
    offset += data.length;
  }
  return new Uint8Array([...head, ...body]);
}

/** A triangle with short deltas, then a square with long deltas and a repeated flag. */
const simple = [...u16(2, 0, 0, 100, 100), ...u16(2, 6), ...u16(2), 0xaa, 0xbb, 0x37, 0x33, 0x27, 0x09, 3, 10, 50, 25, 20, 0, 0,
  ...u16(300, 40, 0xffd8, 0), ...u16(5, 0, 40, 0)];
const part = (flags: number, gid: number, args: number[]): number[] => [...u16(flags, gid), ...args];
/** Composites: byte and word offsets, one scale, two scales, a matrix, point matching and a part that is missing. */
const composite = [...u16(0xffff, 0, 0, 100, 100),
  ...part(0x22, 1, [10, 0xf6]), ...part(0x23, 1, u16(300, 0xff00)), ...part(0x2a, 1, [1, 1, ...u16(0x2000)]),
  ...part(0x62, 1, [2, 2, ...u16(0x4000, 0xc000)]), ...part(0xa2, 1, [3, 3, ...u16(0x4000, 0x1000, 0xf000, 0x2000)]),
  ...part(0x20, 1, [0, 0]), ...part(0x02, 40, [0, 0])];
/** A glyph made of itself, and one nested in another composite. */
const cycle = [...u16(0xffff, 0, 0, 9, 9), ...part(0x22, 3, [1, 1]), ...part(0x02, 1, [0, 0])];
const nested = [...u16(0xffff, 0, 0, 9, 9), ...part(0x02, 2, [5, 5])];

const format4 = (): number[] => {
  // Segments: A–C by delta, a–c through the glyph array, the closing 0xffff
  const ends = [67, 99, 0xffff], starts = [65, 97, 0xffff], deltas = [(1 - 65) & 0xffff, 1, 1], ranges = [0, 4, 0];
  const glyphs = [2, 0, 3];
  return [...u16(4, 16 + 8 * 3 + 6, 0, 6, 4, 1, 2), ...u16(...ends), 0, 0, ...u16(...starts, ...deltas, ...ranges, ...glyphs)];
};
const format12 = [...u16(12, 0), ...u32(16 + 36, 0, 3), ...u32(65, 66, 1), ...u32(0x4e00, 0x4e01, 3), ...u32(0x1f600, 0x1f601, 4)];
const format0 = [...u16(0, 262, 0), ...pad([0, 1, 2, 3, 4, 5, 99], 256)];
const format6 = [...u16(6, 16, 0, 0xf041, 3, 1, 2, 3)];

function cmapOf(list: [number, number, number[]][]): number[] {
  let offset = 4 + list.length * 8;
  const head = u16(0, list.length);
  const body: number[] = [];
  for (const [pid, eid, sub] of list) {
    head.push(...u16(pid, eid), ...u32(offset));
    body.push(...sub);
    offset += sub.length;
  }
  return [...head, ...body];
}

const nameOf = (entries: [number, number, string][]): number[] => {
  const strings: number[] = [];
  const records = entries.flatMap(([pid, id, text]) => {
    const data = pid === 1 ? [...text].map((c) => c.charCodeAt(0)) : [...text].flatMap((c) => u16(c.charCodeAt(0)));
    const record = u16(pid, 1, 0, id, data.length, strings.length);
    strings.push(...data);
    return record;
  });
  return [...u16(0, entries.length, 6 + records.length), ...records, ...strings];
};

interface Spec { cmap?: [number, number, number[]][]; long?: boolean; os2?: boolean; kern?: boolean; name?: [number, number, string][]; drop?: string[]; metrics?: number; upm?: number }

function build(spec: Spec = {}): Uint8Array {
  const glyphs = [[], simple, composite, cycle, nested];
  const offsets = [0];
  for (const g of glyphs) offsets.push(offsets[offsets.length - 1]! + g.length + (g.length & 1));
  const glyf = glyphs.flatMap((g) => pad(g, g.length + (g.length & 1)));
  const loca = spec.long ? u32(...offsets) : u16(...offsets.map((o) => o / 2));
  const head = pad([], 54);
  head.splice(18, 2, ...u16(spec.upm ?? 1000));
  head.splice(44, 2, ...u16(3));
  head.splice(50, 2, ...u16(spec.long ? 1 : 0));
  const hhea = pad([], 36);
  hhea.splice(4, 6, ...u16(800, 0xff38, 90));
  hhea.splice(34, 2, ...u16(spec.metrics ?? 3));
  const os2 = pad([], 64);
  os2.splice(4, 2, ...u16(700));
  const tables: [string, number[]][] = [
    ["head", head], ["hhea", hhea], ["maxp", [...u32(0x00005000), ...u16(glyphs.length)]],
    ["hmtx", u16(500, 0, 600, 10, 700, 20)],
    ["cmap", cmapOf(spec.cmap ?? [[1, 0, format0], [3, 0, format6], [3, 1, format4()], [3, 10, format12]])],
    ["loca", loca], ["glyf", glyf],
    ["name", nameOf(spec.name ?? [[1, 1, "Mac Name"], [3, 1, "Win Name"], [1, 16, "Mac Typo"]])],
  ];
  if (spec.os2 !== false) tables.push(["OS/2", os2]);
  if (spec.kern !== false) {
    const pairs = [...u16(1, 2), ...u16(0xffb0), ...u16(2, 3), ...u16(25)];
    tables.push(["kern", [...u16(0, 2), ...u16(0, 20, 0x0201), ...u16(0, 0, 0, 0, 0, 0, 0).slice(0, 14), ...u16(0, 26, 0x0001, 2, 0, 0, 0), ...pairs]]);
  }
  return sfnt(tables.filter(([tag]) => !spec.drop?.includes(tag)));
}

// ---- What is recorded of a font ----

const CODES = [0, 1, 32, 65, 66, 67, 68, 96, 97, 98, 99, 100, 255, 256, 0x2013, 0x4e00, 0x4e01, 0x4e02, 0xf041, 0xf043, 0xf044, 0xffff, 0x10000, 0x1f600, 0x1f601, 0x1f602];

function outlineText(font: any, gid: number): string {
  const o = font.outline(gid);
  if (!o) return "-";
  return o.contours.map((c: any) => c.map((p: any) => `${p.x},${p.y},${p.on ? 1 : 0}`).join(" ")).join("|");
}

function summary(bytes: Uint8Array, lenient: boolean, all: boolean): unknown {
  let font: any;
  try {
    font = parseTrueType(bytes, { lenient });
  } catch {
    return { error: true };
  }
  const n = font.numGlyphs;
  const codes: number[] = all ? Array.from({ length: 0x20000 }, (_, i) => i) : CODES;
  const glyphs = codes.map((c) => { try { return font.glyphId(c); } catch { return 0; } });
  const gids = all ? Array.from({ length: n }, (_, i) => i) : [...new Set([0, 1, 2, 3, 4, 5, ...glyphs])].filter((g) => g < n + 2);
  const cmaps: [number, number][] = [[0, 3], [1, 0], [3, 0], [3, 1], [3, 10], [9, 9]];
  const pairs: number[] = [];
  const sample = all ? glyphs.slice(32, 127).concat(glyphs.slice(0xc0, 0x100)) : gids;
  for (const a of sample) for (const b of sample) pairs.push(font.kerning(a, b));
  return {
    family: font.family, bold: font.bold, italic: font.italic, metrics: [font.unitsPerEm, font.ascender, font.descender, font.lineGap, n],
    kerned: font.hasKerning, glyphs: sha(glyphs.join()),
    advances: sha(gids.map((g) => { try { return font.advance(g); } catch { return 0; } }).join()),
    outlines: sha(gids.map((g) => outlineText(font, g)).join(";")),
    kerning: sha(pairs.join()),
    raw: cmaps.map(([p, e]) => (font.hasCmap(p, e) ? sha(CODES.map((c) => font.cmapLookup(p, e, c)).join()) : null)),
  };
}

const cases: string[] = [];
const kept: string[] = [];
const add = (value: unknown, keep = true): void => {
  const line = JSON.stringify(value);
  cases.push(line);
  if (keep) kept.push(line);
};

for (const f of PACK) add({ kind: "pack", file: f.id.slice(6), lenient: false, want: summary(f.bytes, false, true) });

const variants: [string, Spec][] = [
  ["plain", {}], ["long-loca", { long: true }], ["no-os2", { os2: false }], ["no-kern", { kern: false }],
  ["bmp-only", { cmap: [[3, 1, format4()]] }], ["no-unicode-cmap", { cmap: [[1, 0, format0]] }], ["no-cmap", { drop: ["cmap"] }],
  ["unicode-platform", { cmap: [[0, 3, format4()]] }], ["full-on-platform-0", { cmap: [[0, 4, format12]] }],
  ["mac-name", { name: [[1, 1, "Only Mac"]] }], ["no-name", { drop: ["name"] }], ["other-name", { name: [[3, 2, "Regular"]] }],
  ["no-glyf", { drop: ["glyf"] }], ["no-loca", { drop: ["loca"] }], ["no-head", { drop: ["head"] }], ["no-hmtx", { drop: ["hmtx"] }],
  ["no-metrics", { metrics: 0 }], ["one-metric", { metrics: 1 }], ["zero-upm", { upm: 0 }],
];
const synth = new Map(variants.map(([name, spec]) => [name, build(spec)]));
for (const [name, bytes] of synth) {
  add({ kind: "font", name, lenient: false, bytes: b64(bytes), want: summary(bytes, false, false) });
  add({ kind: "font", name, lenient: true, bytes: b64(bytes), want: summary(bytes, true, false) });
}

// Damaged copies, stored as the changes to a named font
const plain = synth.get("plain")!;
function damaged(name: string, base: Uint8Array, length: number, patch: [number, number][], keep: boolean): void {
  const bytes = base.slice(0, length);
  for (const [at, value] of patch) bytes[at] = value;
  add({ kind: "damaged", base: name, length, patch, want: summary(bytes, false, false) }, keep);
}
for (let length = 0; length < plain.length; length++) damaged("plain", plain, length, [], length % 9 === 0);
for (let i = 0; i < 12000; i++) {
  const patch: [number, number][] = Array.from({ length: 1 + random(3) }, () => [random(plain.length), random(256)]);
  damaged("plain", plain, plain.length, patch, i % 40 === 0);
}
const carlito = packBytes("Carlito-Regular.ttf");
const directory = 12 + ((carlito[4]! << 8) | carlito[5]!) * 16;
for (let i = 0; i < 400; i++) {
  const patch: [number, number][] = Array.from({ length: 1 + random(6) }, () => [random(i % 2 ? directory : carlito.length), random(256)]);
  damaged("Carlito-Regular.ttf", carlito, carlito.length, patch, i % 16 === 0);
}

// ---- Measurement ----

const sets: Record<string, any> = {};
const full = new FontDb(); full.add(PACK);
sets.pack = full;
const regular = new FontDb(); regular.add(PACK.filter((f: any) => f.family === "Carlito" && f.style === "regular"));
sets.regular = regular;
sets.none = new FontDb();
const text = new FontDb(); text.add(PACK.filter((f: any) => !f.family.startsWith("Noto")));
sets.text = text;
sets.child = full.withDocumentFonts([
  { id: "a", family: "Fancy Embedded", style: "italic", bytes: carlito },
  { id: "b", family: "Arial", style: "bold", bytes: packBytes("Caladea-Bold.ttf") },
]);
sets.synth = new FontDb(); sets.synth.add([{ id: "s", family: "Synth", style: "regular", bytes: plain }]);

const FAMILIES = ["Carlito", "CALIBRI", "Calibri Light", "Arial", "Times New Roman", "Cambria", "Consolas", "Liberation Serif", "Book Antiqua", "My Mono", "Some Serif", "Sans Serif", "Fancy Embedded", "Synth", "Unknown", "", "+mn-lt", "Noto Sans Math"];
const TEXTS = ["", "A", "Hello, World", "AVATAR Tomato To.", "Crème brûlée à la façon", "日本語 text", "Smile 😀 and 😀😀 done", "  \t ", "שלום עולם 123", "مرحبا", "☐☑☒✓✔✗➢➤⇨➔❖◆◇★☆❑❒⇒⇔∅", "∑∫√≤≥∞ ⊕", "ABCabc一丁😀"];
for (const [name, db] of Object.entries(sets)) {
  for (const [f, family] of FAMILIES.entries()) {
    for (let style = 0; style < 4; style++) {
      const bold = (style & 1) !== 0, italic = (style & 2) !== 0, size = [11, 9.5, 72, 13.25][random(4)]!;
      const spec = { family, size, bold, italic };
      const face = db.resolve(family, bold, italic);
      const texts = TEXTS.map((t) => [db.measure(t, spec), ...db.edges(t, spec)].join());
      const v = db.vertical(spec);
      add({
        kind: "db", set: name, family, size, bold, italic,
        face: face ? [face.font.family, face.font.bold, face.font.italic, face.syntheticBold, face.syntheticItalic] : null,
        texts: texts.map(sha), vertical: [v.ascent, v.descent, v.lineGap].join(),
      }, (f + style) % 3 === 0 || name === "child");
    }
  }
  add({ kind: "missing", set: name, asked: FAMILIES, want: db.missing(FAMILIES.concat(FAMILIES)) });
}
add({ kind: "texts", texts: TEXTS });

// ---- Bidi ----

const runs: [number, number, string][] = [];
for (let cp = 0; cp <= 0x10ffff; cp++) {
  if (cp >= 0xd800 && cp <= 0xdfff) continue;
  const c = bidiClass(cp);
  const last = runs[runs.length - 1];
  if (last && last[2] === c) last[1] = cp; else runs.push([cp, cp, c]);
}
add({ kind: "classes", hash: sha(runs.join(";")) });
const CLASSES = ["L", "R", "AL", "EN", "ES", "ET", "AN", "CS", "NSM", "B", "S", "WS", "ON"];
for (let i = 0; i < 20000; i++) {
  const classes = Array.from({ length: random(12) }, () => CLASSES[random(CLASSES.length)]!);
  const para = random(2) as 0 | 1;
  const levels = bidiLevels(classes, para);
  add({ kind: "levels", classes, para, levels, order: visualOrder(levels) }, i % 25 === 0);
}
const ALPHABET = [..."ab 12,.%$+-()[]{}<>«»‹›⟨⟩≤≥⁅⁆⌈⌉⌊⌋\t\nאבגְִابَّ١٢۱　‏‎𐤀𞸀हिंा⃝"];
for (let i = 0; i < 4000; i++) {
  const s = Array.from({ length: random(10) }, () => ALPHABET[random(ALPHABET.length)]!).join("");
  add({ kind: "reverse", text: s, out: reverseRun(s), needs: needsBidi(s) }, i % 10 === 0);
}

// ---- Embedded fonts ----

for (const guid of ["{0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0}", "0f1e2d3c4b5a69788796a5b4c3d2e1f0", "{not-a-guid}", "", "{0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1}", "0F1E2D3C4B5A69788796A5B4C3D2E1F0AA", " 0F1E2D3C4B5A69788796A5B4C3D2E1F0", "+F1E2D3C4B5A69788796A5B4C3D2E1F0", "０F1E2D3C4B5A69788796A5B4C3D2E1F0", "{{--}}0F1E2D3C4B5A69788796A5B4C3D2E1F0"]) {
  const key = fontKey(guid);
  const data = Uint8Array.from({ length: 40 }, (_, i) => i);
  add({ kind: "key", guid, out: key ? Buffer.from(key).toString("hex") : null, turned: key ? b64(deobfuscateFont(data, key)) : null });
}
function eot(font: number[], o: { size?: number; font?: number; version?: number; magic?: number; extra?: number } = {}): Uint8Array {
  const head = new Uint8Array(82), dv = new DataView(head.buffer);
  dv.setUint32(0, o.size ?? 82 + font.length, true);
  dv.setUint32(4, o.font ?? font.length, true);
  dv.setUint32(8, o.version ?? 0x00020001, true);
  dv.setUint16(34, o.magic ?? 0x504c, true);
  return new Uint8Array([...head, ...font, ...new Array(o.extra ?? 0).fill(7)]);
}
const tags = [[0, 1, 0, 0], [..."OTTO"], [..."true"], [..."typ1"], [..."ttcf"], [..."wOFF"], [0, 1, 0, 1]].map((t) => t.map((c) => (typeof c === "string" ? c.charCodeAt(0) : c)));
const parts: Uint8Array[] = [];
for (const tag of tags) for (const extra of [7, 8, 9]) parts.push(new Uint8Array([...tag, ...new Array(extra).fill(1)]));
const inner = [0, 1, 0, 0, ...new Array(20).fill(2)];
for (const o of [{}, { version: 0x00010000 }, { version: 0x00020002 }, { version: 3 }, { magic: 1 }, { font: 11 }, { font: 12 }, { font: 200 }, { size: 90 }, { size: 500 }, { size: 0xffffffff, font: 0xffffffff }, { extra: 5 }]) parts.push(eot(inner, o));
parts.push(eot(inner).slice(0, 81), eot([9, 9, 9, 9, ...inner.slice(4)]));
for (const p of parts) {
  const found = embeddedSfnt(p);
  add({ kind: "sfnt", bytes: b64(p), want: found ? [found.byteOffset - p.byteOffset, found.length] : null });
}

const out = process.argv.slice(process.argv.indexOf("--") + 1).filter((a) => a.endsWith(".jsonl"));
writeFileSync(out[0]!, `${kept.join("\n")}\n`);
if (out[1]) writeFileSync(out[1], `${cases.join("\n")}\n`);
console.log(`${kept.length} kept of ${cases.length}; limit reached ${limited.bounded} times`);
