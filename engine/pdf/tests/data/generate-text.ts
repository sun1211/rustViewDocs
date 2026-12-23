// Records `text.json`: what v1.0 answers for crafted glyph lists (line grouping), crafted files (bookmarks, links,
// destinations, find, selection, hit testing) and the damaged files of its hostile cases.
// Run under v1.0: cd <v1.0 worktree> && VIEWDOCS_SRC=$PWD npx vite-node <this file> <out.json>
import { writeFileSync } from "node:fs";
import { join } from "node:path";

const SRC = process.env.VIEWDOCS_SRC!;
const out = process.argv.find((a) => a.endsWith(".json"))!;
const src = (p: string) => import(/* @vite-ignore */ join(SRC, "packages/engine-ts", p));
const { buildRuns, pageText } = await src("src/pdf/text.ts");
const { buildPdf, simplePdf } = await src("test/fixtures/pdf.ts");
const { engine, LIMITS } = await src("test/helpers.ts");

// ---- glyph lists ---------------------------------------------------------------------------------------

const glyph = (unicode: string, x: number, y: number, more: Record<string, number> = {}) =>
  ({ unicode, x, y, dx: 5, dy: 0, ux: 0, uy: -1, size: 10, ascent: 0.8, descent: -0.2, ...more });
const turned = (deg: number) => ({ dx: 5 * Math.cos((deg * Math.PI) / 180), dy: 5 * Math.sin((deg * Math.PI) / 180) });
/** A first glyph ending at x = 15 on the baseline y = 100, then `second`. */
const pair = (second: unknown) => [glyph("a", 10, 100), second];
const lists: Record<string, unknown[]> = { empty: [], blank: [glyph(" ", 10, 100), glyph(" ", 15, 100)] };
for (const gap of [-6.001, -6, -5.999, 0, 1.999, 2, 2.001, 29.999, 30, 30.001]) lists[`gap ${gap}`] = pair(glyph("b", 15 + gap, 100));
for (const across of [-3.501, -3.499, 3.499, 3.501]) lists[`across ${across}`] = pair(glyph("b", 15, 100 + across));
for (const deg of [-3.1, -3, 3, 3.1]) lists[`direction ${deg}`] = pair(glyph("b", 15, 100, turned(deg)));
for (const deg of [-90, -0.51, -0.49, 0.49, 0.51, 90, 180]) lists[`upright ${deg}`] = [glyph("ab", 10, 100, turned(deg))];
lists["upright below"] = [glyph("ab", 10, 100, { uy: 1 })];
lists["zero advance joins"] = [glyph("e", 10, 100), glyph("\u0301", 15, 100, { dx: 0 }), glyph("f", 15, 100)];
lists["zero advance alone"] = [glyph("x", 10, 100, { dx: 0 })];
lists["zero advance in turned"] = [glyph("a", 10, 100, { dx: 0, dy: -5, ux: -1, uy: 0 }), glyph("b", 10, 95, { dx: 0, dy: 0, ux: -1, uy: 0 })];
lists["no text advances"] = [glyph("a", 10, 100), glyph("", 15, 100), glyph("b", 20, 100)];
lists["no text first"] = [glyph("", 10, 100), glyph("b", 15, 100)];
lists["no space before blank"] = pair(glyph(" b", 20, 100));
lists["no space after blank"] = [glyph("a ", 10, 100), glyph("b", 20, 100)];
lists["no break space"] = [glyph("a\u00a0", 10, 100), glyph("b", 20, 100)];
lists["several characters"] = [glyph("ffi", 10, 100), glyph("\u{1d54f}", 15, 100)];
lists["overlap"] = [glyph("a", 10, 100), glyph("b", 12, 100)];
lists["small gap absorbed"] = [glyph("a", 10, 100), glyph("b", 16.5, 100)];
lists["many"] = Array.from({ length: 40 }, (_, i) => glyph(String.fromCharCode(97 + (i % 26)), 10 + i * 5.3, 100 + (i % 7) * 0.11, { size: 9 + (i % 3) }));
const glyphCases = Object.entries(lists).map(([name, glyphs]) => ({ name, glyphs, runs: buildRuns(glyphs), text: pageText(buildRuns(glyphs)) }));

/** Pairs of runs for the line joining of the page text. */
const run = (x: number, y: number, more: Record<string, unknown> = {}) => ({ rect: { x, y, w: 20, h: 10 }, text: "t", edgesPt: [x, x + 20], ...more });
const turn = { deg: 90, cx: 0, cy: 0 };
const joins: Record<string, unknown[]> = {
  "below half": [run(0, 0), run(30, 4.999)], "at half": [run(0, 0), run(30, 5)], "above half": [run(0, 0), run(30, -5)],
  "one left": [run(0, 0), run(19, 0)], "further left": [run(0, 0), run(18.999, 0)],
  "second turned": [run(0, 0), run(30, 0, { turn })], "first turned": [run(0, 0, { turn }), run(30, 0)],
};
const textCases = Object.entries(joins).map(([name, runs]) => ({ name, runs, text: pageText(runs) }));

// ---- files ---------------------------------------------------------------------------------------------

const catalog = (extra: string) => `<< /Type /Catalog /Pages 2 0 R ${extra} >>`;
/** A file of pages (object 10 + i, content 100 + i) with extra objects, catalog and page entries. */
function pages(texts: readonly string[], extra: Record<number, unknown> = {}, root = "", entries: (i: number) => string = () => "") {
  const defs: Record<number, unknown> = {
    1: catalog(root),
    2: `<< /Type /Pages /Kids [${texts.map((_, i) => `${10 + i} 0 R`).join(" ")}] /Count ${texts.length} >>`,
    5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ...extra,
  };
  texts.forEach((t, i) => {
    defs[10 + i] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents ${100 + i} 0 R /Resources << /Font << /F1 5 0 R >> >> ${entries(i)} >>`;
    defs[100 + i] = (c: any) => c.stream("", t, true);
  });
  return buildPdf(defs, { root: 1 });
}
const line = (x: number, y: number, s: string, size = 20) => `BT /F1 ${size} Tf ${x} ${y} Td (${s}) Tj ET\n`;
const link = (body: string, rect = "[10 20 110 40]") => `<< /Type /Annot /Subtype /Link /Rect ${rect} ${body} >>`;
/** Links on page 0, one per body; extra objects from 200 and catalog entries. */
function links(bodies: string[], extra: Record<number, unknown> = {}, root = "", pageEntry = "") {
  const annots: Record<number, unknown> = {};
  bodies.forEach((b, i) => { annots[30 + i] = b; });
  const list = bodies.map((_, i) => `${30 + i} 0 R`).join(" ");
  return pages([line(10, 150, "one"), line(10, 150, "two"), ""], { ...annots, ...extra }, root, (i) => (i === 0 ? `/Annots [${list}] ${pageEntry}` : ""));
}
const goto = (d: string) => link(`/A << /S /GoTo /D ${d} >>`);
const dest = (d: string) => link(`/Dest ${d}`);
const uri = (u: string) => link(`/A << /S /URI /URI ${u} >>`);
const P2 = "[11 0 R /Fit]";

const files: Record<string, Uint8Array> = {};
files["actions"] = links([
  uri("(https://example.org/a)"), uri("(file:///etc/passwd)"), uri("(javascript:alert\\(1\\))"), uri("<FEFF0068003A00E4>"), uri("()"), uri("42"),
  link("/A << /S /JavaScript /JS (app.alert\\(1\\)) >>"), link("/A << /S /Launch /F (cmd.exe) >>"), link("/A << /S /GoToR /F (b.pdf) /D [0 /Fit] >>"),
  link("/A << /S /SubmitForm /F (http://e) >>"), link("/A << /S /Named /N /NextPage >>"), link(`/A << /S /Launch >> /Dest ${P2}`), link(`/A 7 /Dest ${P2}`),
  link("/A << >>"), link(""), goto(P2), dest(P2), dest("[0 /Fit]"), dest("[1 /Fit]"), dest("[99 0 R /Fit]"), dest("[]"), dest("7"),
  dest("<< /D [12 0 R /Fit] >>"), dest("<< >>"),
  link(`/Dest ${P2}`, "[110 40 10 20]"), link(`/Dest ${P2}`, "[10 20 110]"), `<< /Type /Annot /Subtype /Link /Dest ${P2} >>`,
  `<< /Type /Annot /Subtype /Text /Rect [0 0 5 5] /Dest ${P2} >>`, link(`/F 2 /Dest ${P2}`), link(`/F 32 /Dest ${P2}`),
]);
for (const rotate of [90, 180, 270]) files[`rotate ${rotate}`] = links([dest(P2)], {}, "", `/Rotate ${rotate} /CropBox [5 10 290 180] /UserUnit 2`);
// Named destinations: the old dictionary, the name tree with limits, chains and loops
files["names"] = links(
  [dest("/old"), dest("(old)"), dest("(leaf)"), dest("/leaf"), dest("(pruned)"), dest("(chain1)"), dest("(chain2)"), dest("(loop)"), dest("(absent)"), dest("(deep)"), dest("(\\351t\\351)"), dest("(nothing)")],
  {
    50: "<< /Kids [51 0 R 52 0 R 50 0 R] >>",
    51: "<< /Limits [(a) (m)] /Names [(chain1) (chain2) (chain2) /old (deep) 53 0 R (leaf) [12 0 R /Fit] (loop) (loop) (nothing) null] >>",
    52: "<< /Limits [(n) (\\377)] /Names [(pruned) [11 0 R /Fit] (\\351t\\351) [11 0 R /Fit]] >>",
    53: "<< /D 54 0 R >>", 54: "<< /D [10 0 R /Fit] >>",
  },
  "/Dests << /old [11 0 R /Fit] >> /Names << /Dests 50 0 R >>",
);
const tree = (kids: string) => links([dest("(k)")], { 50: "<< /Kids [51 0 R] >>", 51: kids }, "/Names << /Dests 50 0 R >>");
files["limits outside"] = tree("<< /Limits [(a) (b)] /Names [(k) [11 0 R /Fit]] >>");
files["limits low edge"] = tree("<< /Limits [(k) (z)] /Names [(k) [11 0 R /Fit]] >>");
files["limits high edge"] = tree("<< /Limits [(a) (k)] /Names [(k) [11 0 R /Fit]] >>");
files["limits not strings"] = tree("<< /Limits [1 2] /Names [(k) [11 0 R /Fit]] >>");
/** `n` dictionaries, each holding the next under /D, then the page. */
const chain = (n: number) => {
  const objects: Record<number, unknown> = {};
  for (let i = 0; i < n; i++) objects[60 + i] = `<< /D ${i + 1 < n ? `${61 + i} 0 R` : P2} >>`;
  return links([dest("60 0 R")], objects);
};
for (const n of [4, 5]) files[`chain ${n}`] = chain(n);
/** A name tree whose only leaf is `n` levels below the root. */
const deep = (n: number) => {
  const objects: Record<number, unknown> = {};
  for (let i = 0; i < n; i++) objects[60 + i] = `<< /Kids [${61 + i} 0 R] >>`;
  objects[60 + n] = `<< /Names [(k) ${P2}] >>`;
  return links([dest("(k)")], objects, "/Names << /Dests 60 0 R >>");
};
for (const n of [32, 33]) files[`tree depth ${n}`] = deep(n);
/** A root with `n` kids, the key in the last. */
const wide = (n: number) => links([dest("(k)")], { 50: `<< /Kids [${"51 0 R ".repeat(0)}${"<< >> ".repeat(n - 1)}51 0 R] >>`, 51: `<< /Names [(k) ${P2}] >>` }, "/Names << /Dests 50 0 R >>");
for (const n of [4096, 4097]) files[`tree width ${n}`] = wide(n);
// Bookmarks
const item = (title: string, rest: string) => `<< /Title ${title} ${rest} >>`;
files["outline"] = pages(["a", "b", "c"], {
  20: "<< /Type /Outlines /First 21 0 R >>",
  21: item("(  Two\\n\\t words \\240 )", "/First 22 0 R /Next 24 0 R /Dest (there)"),
  22: item("()", "/Next 23 0 R /A << /S /URI /URI (https://e) >>"),
  23: item("17", "/First 21 0 R /Dest [12 0 R /Fit] /A << /S /GoTo /D [11 0 R /Fit] >>"),
  24: item("<FEFF00A0FEFF0041>", "/Next 25 0 R /A << /S /GoTo /D (there) >>"),
  25: "<< /Next 26 0 R >>",
  26: item("25 0 R", "/Next << /Title (direct) /Dest [11 0 R /Fit] >>"),
}, "/Outlines 20 0 R /Dests << /there [11 0 R /Fit] >>");
/** `n` bookmarks, each the child of the one before. */
const nested = (n: number) => {
  const objects: Record<number, unknown> = { 20: "<< /First 200 0 R >>" };
  for (let i = 0; i < n; i++) objects[200 + i] = item(`(${i})`, i + 1 < n ? `/First ${201 + i} 0 R` : "");
  return pages(["a"], objects, "/Outlines 20 0 R");
};
for (const n of [32, 33]) files[`outline depth ${n}`] = nested(n);
files["outline not a dictionary"] = pages(["a"], {}, "/Outlines 7");
files["outline empty"] = pages(["a"], { 20: "<< >>" }, "/Outlines 20 0 R");
// Only a GoTo action names a page: the others keep their destination to themselves
files["outline other actions"] = pages(["a", "b"], {
  20: "<< /First 21 0 R >>",
  21: item("(remote)", "/Next 22 0 R /A << /S /GoToR /D [11 0 R /Fit] >>"),
  22: item("(script)", "/Next 23 0 R /A << /S /JavaScript /D [11 0 R /Fit] >>"),
  23: item("(go)", "/A << /S /GoTo /D [11 0 R /Fit] >>"),
}, "/Outlines 20 0 R");
// Text: find, selection and hit testing
files["words"] = pages([
  line(10, 150, "Cat and catalog cat_1 1cat cat.") + line(10, 120, "a  CAT   dog"),
  "",
  "BT /F1 20 Tf 0 1 -1 0 150 40 Tm (turned cat) Tj ET",
  line(10, 100, "aaaaaaaa"),
], {}, "", (i) => (i === 0 ? "/Annots [30 0 R]" : ""));
files["long"] = pages([line(0, 100, "x".repeat(600), 1)]);

const e = await engine();
const QUERIES = [
  ["cat", {}], ["cat", { matchCase: true }], ["cat", { wholeWord: true }], ["  and\t catalog ", {}], ["a CAT", {}], ["aa", {}],
  ["cat", { maxResults: 0 }], ["cat", { maxResults: 1 }], ["cat", { maxResults: 3 }], ["", {}], ["   ", {}], ["one", {}], ["x".repeat(300), {}], ["x".repeat(256) + "y", {}],
] as const;
const POINTS = [[0, 0], [10, 50], [12, 45], [60, 50], [300, 200], [290, 190], [150, 100], [145, 150], [60, 160], [10, 170], [110, 180]];
const records: unknown[] = [];
for (const [name, bytes] of Object.entries(files)) {
  const h = await e.open({ name: "a.pdf", bytes, limits: LIMITS });
  const count = h.pageCount;
  const all = Array.from({ length: count }, (_, i) => i);
  const record: any = {
    name, pdf: Buffer.from(bytes).toString("hex"),
    outline: h.outline(), links: all.map((i) => h.links(i)), runs: all.map((i) => h.textRuns(i)), text: h.text(), finds: [], hits: [], selections: [],
  };
  for (const [query, options] of QUERIES) record.finds.push({ query, options, hits: await h.find(query, options) });
  for (const [x, y] of POINTS) for (const page of [0, count - 1]) record.hits.push({ page, x, y, hit: h.hitTest(page, { x, y }) ?? null });
  const runs = all.map((i) => h.textRuns(i).length);
  const pos = (page: number, run: number, offset: number) => ({ page, run, offset });
  const ranges = [
    [pos(0, 0, 0), pos(0, 0, 5)], [pos(0, 0, 5), pos(0, 0, 0)], [pos(0, 0, 2), pos(0, 1, 3)], [pos(0, 0, 4), pos(count - 1, 0, 3)], [pos(0, 0, 3), pos(0, 0, 3)],
    [pos(0, 0, 0), pos(99, 0, 0)], [pos(0, 9, 0), pos(0, 9, 4)], [pos(0, 0, 0), pos(0, 0, 9999)], [pos(50, 0, 0), pos(60, 1, 1)],
  ];
  if (runs[0]! > 0) for (const [from, to] of ranges) record.selections.push({ from, to, text: h.text({ from, to }), rects: h.selectionRects(from, to) });
  records.push(record);
}

// ---- damaged files -------------------------------------------------------------------------------------

/** How v1.0 ends on a file, and the text it reads when it opens. */
async function outcome(bytes: Uint8Array): Promise<string> {
  try {
    const h = await e.open({ name: "a.pdf", bytes, limits: LIMITS });
    let text = "";
    for (let i = 0; i < Math.min(h.pageCount, 3); i++) { await h.render({ page: i, scale: 0.5 }); text += h.textRuns(i).map((r: { text: string }) => r.text).join("|"); h.links(i); }
    h.outline();
    await h.find("a", {});
    h.dispose();
    return `ok ${text}`;
  } catch (x: any) {
    return x.kind;
  }
}
const bases = [simplePdf(), simplePdf({ xref: "objstm" }), simplePdf({ encrypt: { kind: "aesv2", user: "", owner: "o" } })];
const truncations: string[] = [];
for (const bytes of bases) for (let k = 1; k <= 40; k++) truncations.push(await outcome(Uint8Array.from(bytes.subarray(0, Math.floor((bytes.length * k) / 41)))));
let seed = 12345;
const rnd = (): number => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const mutated = [simplePdf(), simplePdf({ xref: "objstm" }), simplePdf({ encrypt: { kind: "rc4", bits: 128, user: "", owner: "o" } })];
const mutations: string[] = [];
for (let i = 0; i < 300; i++) {
  let b: number[] = Array.from(mutated[i % mutated.length]!);
  for (let k = 0; k < 3; k++) {
    const at = Math.floor(rnd() * b.length);
    const kind = Math.floor(rnd() * 3);
    if (kind === 0) b[at] = Math.floor(rnd() * 256);
    else if (kind === 1) b = [...b.slice(0, at), ...b.slice(at + 1)];
    else b = [...b.slice(0, at), b[at]!, ...b.slice(at)];
  }
  const cut = rnd() < 0.2 ? Math.floor(rnd() * b.length) : b.length;
  mutations.push(await outcome(Uint8Array.from(b.slice(0, cut))));
}
// The crafted files of the hostile cases
const base = Buffer.from(simplePdf()).toString("latin1");
const locked = (dict: string) => base.replace("/Root 1 0 R", `/Root 1 0 R /Encrypt << ${dict} >> /ID [<00> <00>]`);
const crafted: Record<string, string> = {};
for (const [name, file] of Object.entries({
  "prev loop": base.replace(/trailer\n<< /, (m: string) => m + `/Prev ${base.lastIndexOf("xref\n0 ")} `),
  "huge count": base.replace("xref\n0 7", "xref\n0 2000000000"),
  "bad length": base.replace(/\/Length \d+/, "/Length 999999999999"),
  "public key": locked("/Filter /Adobe.PubSec /V 4 /SubFilter /adbe.pkcs7.s5"),
  "no keys": locked("/Filter /Standard /V 2 /R 3 /Length 128 /P -4"),
})) crafted[name] = await outcome(Uint8Array.from(Buffer.from(file as string, "latin1")));
crafted["deep object"] = await outcome(buildPdf({ 1: "<< /Type /Catalog /Pages 2 0 R /X " + "[".repeat(100_000) + " >>", 2: "<< /Type /Pages /Kids [] /Count 0 >>" }, { root: 1 }));
writeFileSync(out, `${JSON.stringify({ glyphCases, textCases, files: records, truncations, mutations, crafted })}\n`);
