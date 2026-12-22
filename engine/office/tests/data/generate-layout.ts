// Records how `$SRC` lays out random hand-built Word models. Run from the `$SRC` checkout:
//   ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file> -- <layout.jsonl> [<full.jsonl>]
// The first file gets a committed sample, the second every case. Each line is a model as JSON (styles by index, so
// both sides share them alike) and what v1.0 answered for it.
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";

const ENGINE = `${process.cwd()}/packages/engine-ts`;
const PACK = `${process.cwd()}/packages/fonts`;
const { FontDb } = await import(`${ENGINE}/src/fonts/font-db.ts`);
const { WordLayout, layoutTextBox, layoutLinkedBox, measureBlocks } = await import(`${ENGINE}/src/word/layout.ts`);
const { createWordHandle } = await import(`${ENGINE}/src/word/handle.ts`);

const manifest = JSON.parse(readFileSync(`${PACK}/manifest.json`, "utf8"));
const fonts = new FontDb();
fonts.add(manifest.fonts.map((f: any) => ({ id: f.file, family: f.family, style: f.style, bytes: new Uint8Array(readFileSync(`${PACK}/${f.file}`)) })));

let seed = 0x7a57;
const next = (): number => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return seed / 0x100000000;
};
const int = (n: number): number => Math.floor(next() * n);
const pick = <T>(list: readonly T[]): T => list[int(list.length)]!;
const chance = (p: number): boolean => next() < p;
const num = (from: number, to: number): number => Math.round((from + next() * (to - from)) * 100) / 100;
const many = <T>(n: number, make: (i: number) => T): T[] => Array.from({ length: n }, (_, i) => make(i));
/** An object without its undefined members. */
const clean = <T extends object>(o: T): T => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined)) as T;
const maybe = <T>(p: number, make: () => T): T | undefined => (chance(p) ? make() : undefined);

const WORDS = ["a", "the", "of", "view", "document", "information", "representation", "internationalization", "Donaudampfschifffahrt",
  "con\u00adver\u00adsion", "(hello),", "3.14", "12.5", "Plain", "TEXT", "MiXed", "fi", "office", "“quoted”", "naïve", "łódź", "città",
  "שלום", "עולם", "مرحبا", "123", "supercalifragilisticexpialidocioussupercalifragilisticexpialidocious", "\u00ad", "don’t", "x"];
const FAMILIES = ["Calibri", "Arial", "Times New Roman", "Courier New", "Nothing Sans", "Cambria"];
const COLOURS = ["#000000", "#ff0000", "#336699", "#00aa00"];

function style(): any {
  return clean({
    font: pick(FAMILIES), size: pick([8, 9, 10.5, 11, 12, 14, 18, 28]), bold: chance(0.2), italic: chance(0.2), underline: chance(0.15), strike: chance(0.08),
    caps: chance(0.08), color: maybe(0.25, () => pick(COLOURS)), highlight: maybe(0.08, () => "#ffff00"), vert: maybe(0.1, () => pick(["sup", "sub"])),
    revision: maybe(0.1, () => pick(["ins", "del"])), comment: maybe(0.1, () => int(3)), underlineStyle: maybe(0.05, () => pick(["double", "wavy", "words"])),
    underlineColor: maybe(0.05, () => pick(COLOURS)), lang: maybe(0.3, () => pick(["en-US", "de-DE", "it-IT", "pl-PL", "fr-FR"])),
    smallCaps: maybe(0.08, () => true), spacing: maybe(0.08, () => pick([-0.4, 0.5, 2])), scale: maybe(0.08, () => pick([0.8, 1.5])), raise: maybe(0.08, () => pick([-3, 4])),
  });
}

const STYLES = 14;
const line = (): any => clean({ color: pick(COLOURS), width: pick([0.5, 1.5, 3]), style: maybe(0.3, () => pick(["double", "dashed", "dotted"])) });
const float = (): any => clean({
  relH: pick(["page", "margin", "column", "paragraph", "character"]), relV: pick(["page", "margin", "paragraph", "line"]), x: num(-10, 150), y: num(-10, 80),
  alignH: maybe(0.3, () => pick(["left", "center", "right"])), alignV: maybe(0.2, () => pick(["top", "center", "bottom"])), behind: chance(0.15),
  wrap: maybe(0.6, () => ({ left: num(0, 9), right: num(0, 9), top: num(0, 4), bottom: num(0, 4) })),
});

function inline(deep: boolean): any {
  const s = int(STYLES), roll = next();
  if (roll < 0.62) {
    const words = many(1 + int(9), () => pick(WORDS)).join(pick([" ", " ", " ", "  ", "\u00a0"]));
    return clean({ t: "text", text: `${chance(0.3) ? " " : ""}${words}${chance(0.6) ? " " : ""}`, style: s, link: maybe(0.08, () => pick(["https://example.org/a", "#mark1", "#nowhere"])) });
  }
  if (roll < 0.70) return { t: "tab", style: s };
  if (roll < 0.74) return { t: "br", kind: pick(["line", "line", "page", "column"]), style: s };
  if (roll < 0.79) return clean({ t: "image", w: num(10, 300), h: num(8, 90), pic: `p${int(3)}`, link: maybe(0.2, () => "https://example.org/i"), float: maybe(deep ? 0.3 : 0.5, float), crop: maybe(0.1, () => ({ l: 0.1, t: 0, r: 0.2, b: 0.05 })), flipH: maybe(0.1, () => true), flipV: maybe(0.05, () => true) });
  if (roll < 0.83) return clean({ t: "vector", w: num(20, 400), h: num(10, 60), label: pick(WORDS), float: maybe(0.3, float), fit: maybe(0.3, () => ({ w: num(20, 200), h: num(10, 40), dx: num(-5, 5), descent: num(0, 6) })), display: maybe(0.3, () => pick(["left", "center", "right"])), link: maybe(0.1, () => "#mark1") });
  if (roll < 0.89) return clean({ t: "field-begin", instr: pick(["PAGE", "NUMPAGES", "DATE"]), live: maybe(0.7, () => pick(["page", "pages"])), style: s });
  if (roll < 0.93) return { t: "field-end" };
  if (roll < 0.97) return { t: "noteref", num: 1 + int(3), kind: pick(["foot", "foot", "end"]), style: chance(0.6) ? STYLES : s };
  return { t: "rule", pct: num(0.1, 1), h: num(0.5, 4), color: pick(COLOURS), align: pick(["left", "center", "right"]) };
}

function paragraph(depth: number, plain: boolean): any {
  const props = clean({
    align: pick(["left", "left", "center", "right", "justify", "justify"]), left: pick([0, 0, 18, 36]), right: pick([0, 0, 12]), firstLine: pick([0, 0, 18, -18]),
    before: pick([0, 0, 6]), after: pick([0, 8]), lineMul: pick([1, 1, 1.08, 2]), lineExact: maybe(0.05, () => pick([10, 24])), lineAtLeast: maybe(0.05, () => pick([10, 24])),
    keepNext: chance(0.1), keepLines: chance(0.1), pageBreakBefore: chance(plain ? 0 : 0.05), widowControl: chance(0.7), shade: maybe(0.1, () => "#eeeeee"),
    heading: maybe(0.15, () => 1 + int(4)), label: maybe(0.12, () => pick(["1.", "•", "a)"])), tabs: chance(0.4) ? many(1 + int(3), () => ({ pos: num(20, 250), align: pick(["left", "center", "right", "decimal"]), leader: pick(["none", "dot", "hyphen", "underscore", "middleDot"]) })).sort((a, b) => a.pos - b.pos) : [],
    borders: maybe(0.1, () => clean({ top: maybe(0.6, line), bottom: maybe(0.6, line), left: maybe(0.4, line), right: maybe(0.4, line) })),
    borderGroup: maybe(0.05, () => ({ first: chance(0.5), last: chance(0.5) })), labelStyle: maybe(0.05, () => int(STYLES)), labelSuffix: maybe(0.08, () => pick(["tab", "space", "nothing"])),
    suppressLineNumbers: maybe(0.05, () => true), snapToGrid: maybe(0.05, () => false), noHyphens: maybe(0.05, () => true), bidi: maybe(0.08, () => true),
  });
  return clean({ t: "p", props, inlines: many(int(depth ? 4 : 10), () => inline(depth > 0)), bookmarks: chance(0.15) ? [pick(["mark1", "mark2"])] : [] });
}

function table(depth: number): any {
  const cols = 1 + int(3), grid = many(cols, () => num(30, 220));
  const cell = (span: number): any => clean({
    span, vmerge: maybe(0.15, () => pick(["restart", "cont"])), shade: maybe(0.15, () => "#ddeeff"), blocks: many(int(depth > 1 ? 2 : 4), () => block(depth + 1, true)),
    borders: chance(0.6), edges: maybe(0.2, () => clean({ top: maybe(0.6, line), bottom: maybe(0.6, line), left: maybe(0.6, line), right: maybe(0.6, line) })),
    margins: maybe(0.3, () => ({ l: num(0, 8), t: num(0, 4), r: num(0, 8), b: num(0, 4) })), vAlign: maybe(0.25, () => pick(["center", "bottom"])),
  });
  const rows = many(1 + int(depth ? 3 : 9), (ri) => {
    const cells: any[] = [];
    for (let c = 0; c < cols;) { const span = Math.min(cols - c, chance(0.15) ? 2 : 1); cells.push(cell(span)); c += span; }
    return clean({ cells, header: ri < 2 && chance(0.35), cantSplit: chance(0.3), height: maybe(0.2, () => num(8, 90)), exact: maybe(0.1, () => true) });
  });
  return clean({ t: "tbl", grid, rows, borders: chance(0.6), indent: pick([0, 0, 14]), align: maybe(0.25, () => pick(["center", "right"])) });
}

const block = (depth: number, plain: boolean): any => (depth < 3 && chance(depth ? 0.07 : 0.12) ? table(depth) : paragraph(depth, plain));
const small = (n: number): any[] => many(1 + int(n), () => paragraph(1, true));

function section(): any {
  const w = pick([612, 420, 300, 240]), h = pick([792, 400, 260, 180]);
  return clean({
    w, h, top: pick([20, 36]), bottom: pick([20, 36]), left: pick([20, 36]), right: pick([20, 36, 90]), continuous: chance(0.25),
    columns: { count: chance(0.25) ? 2 + int(2) : 1, space: pick([12, 36]) },
    header: maybe(0.25, () => small(2)), footer: maybe(0.25, () => small(2)), firstHeader: maybe(0.1, () => small(1)), firstFooter: maybe(0.1, () => small(1)),
    evenHeader: maybe(0.1, () => small(1)), evenFooter: maybe(0.1, () => small(1)), titlePg: maybe(0.2, () => true), headerDist: maybe(0.2, () => num(4, 30)), footerDist: maybe(0.2, () => num(4, 30)),
    linePitch: maybe(0.1, () => pick([14, 18])), pageStart: maybe(0.15, () => int(20)), pageFormat: maybe(0.2, () => pick(["lowerRoman", "upperLetter", "decimalZero", "numberInDash", "none"])),
    pageBorders: maybe(0.1, () => clean({ offsetFrom: pick(["page", "text"]), top: maybe(0.7, () => ({ line: line(), space: num(0, 20) })), bottom: maybe(0.7, () => ({ line: line(), space: num(0, 20) })), left: maybe(0.5, () => ({ line: line(), space: num(0, 20) })), right: maybe(0.5, () => ({ line: line(), space: num(0, 20) })) })),
    lineNumbers: maybe(0.1, () => ({ start: int(3), countBy: 1 + int(3), distance: num(4, 18), restart: pick(["page", "section", "continuous"]) })),
  });
}

function spec(): any {
  const styles = [...many(STYLES, style), { font: "Calibri", size: 11, bold: false, italic: false, underline: false, strike: false, caps: false, vert: "sup" }];
  const blocks = many(1 + int(14), () => block(0, false));
  // Section breaks on some body paragraphs
  for (const b of blocks) if (b.t === "p" && chance(0.08)) b.sectionEnd = section();
  const note = (): any[] => [1, 2, 3].filter(() => chance(0.6)).map((n) => [n, small(2)]);
  const view = clean({ mode: chance(0.8) ? "print" : pick(["web", "read"]), markup: chance(0.6), fieldCodes: chance(0.1), paper: "light", webWidthPt: maybe(0.1, () => num(200, 700)) });
  return clean({
    styles, blocks, finalSection: section(), footnotes: chance(0.5) ? note() : [], endnotes: chance(0.2) ? note() : [],
    comments: [0, 1].filter(() => chance(0.6)).map((n) => [n, clean({ author: maybe(0.6, () => "Reader"), text: many(1 + int(60), () => pick(WORDS)).join(" ") })]),
    watermark: maybe(0.08, () => clean({ text: pick(["DRAFT", "Confidential copy"]), font: "Calibri", color: "#c0c0c0", diagonal: chance(0.5), opacity: pick([0.5, 1]), size: maybe(0.3, () => [num(100, 400), num(20, 90)]) })),
    evenAndOdd: maybe(0.3, () => true), bodyPageCount: maybe(0.2, () => true), hyphenation: maybe(0.5, () => ({ auto: chance(0.85), zone: pick([0, 0, 18]), caps: chance(0.5), limit: pick([0, 0, 1, 2]) })),
    background: maybe(0.05, () => "#fdf6e3"), view, maxPages: chance(0.1) ? 1 + int(3) : 60,
  });
}

/** The drawing of a test vector object: a box and its label, with one run and one link. */
const drawing = (w: number, h: number, label: string) => (_m: unknown, at?: { page: number; pageText?: string }) => ({
  items: [{ type: "rect", x: 0, y: 0, w, h, fill: "#abcdef" }, { type: "text", x: 2, y: h - 2, text: `${label}${at?.pageText ?? ""}`, font: { family: "Calibri", size: 9, bold: false, italic: false }, color: "#000000", width: 20 }],
  runs: [{ rect: { x: 2, y: 0, w: 20, h }, text: "ab", edgesPt: [2, 12, 22] }],
  links: [{ rect: { x: 0, y: 0, w, h }, target: { kind: "url", url: "https://example.org/v" } }],
});

const bytesOf = (name: string): Uint8Array => new TextEncoder().encode(name);

function model(s: any): any {
  const styles = s.styles.map((x: any) => ({ ...x }));
  const inl = (i: any): any => {
    if (i.t === "image") { const { pic, ...rest } = i; return { ...rest, mime: "image/png", bytes: bytesOf(pic) }; }
    if (i.t === "vector") {
      const { label, fit, ...rest } = i;
      return { ...rest, draw: drawing(fit?.w ?? i.w, fit?.h ?? i.h, label), ...(fit ? { fit: () => fit } : {}) };
    }
    return "style" in i ? { ...i, style: styles[i.style] } : { ...i };
  };
  const sec = (x: any): any => {
    const out = { ...x };
    for (const k of ["header", "footer", "firstHeader", "firstFooter", "evenHeader", "evenFooter"]) if (x[k]) out[k] = x[k].map(blk);
    return out;
  };
  const blk = (b: any): any => b.t === "tbl"
    ? { ...b, rows: b.rows.map((r: any) => ({ ...r, cells: r.cells.map((c: any) => ({ ...c, blocks: c.blocks.map(blk) })) })) }
    : { t: "p", props: { ...b.props, ...(b.props.labelStyle !== undefined ? { labelStyle: styles[b.props.labelStyle] } : {}) }, inlines: b.inlines.map(inl), bookmarks: b.bookmarks, ...(b.sectionEnd ? { sectionEnd: sec(b.sectionEnd) } : {}) };
  const notes = (list: any[]) => new Map(list.map(([n, blocks]) => [n, blocks.map(blk)]));
  return {
    ...s, blocks: s.blocks.map(blk), finalSection: sec(s.finalSection), footnotes: notes(s.footnotes), endnotes: notes(s.endnotes), comments: new Map(s.comments),
    warnings: new Map(), fonts: new Set(["Calibri", "Nothing Sans"]), sourceFormat: "docx",
  };
}

const json = (value: unknown): string => JSON.stringify(value, (_k, v) => (v instanceof Uint8Array ? new TextDecoder().decode(v) : v));
const images = { release() {} } as any;

async function paged(s: any): Promise<any> {
  const m = model(s);
  const layout = new WordLayout(m, fonts, { view: s.view, maxPages: s.maxPages }).layout();
  const handle = createWordHandle(m, { fonts, images, maxPages: s.maxPages, encrypted: false });
  handle.setView(s.view);
  const pos = () => {
    const page = int(handle.pageCount), runs = handle.textRuns(page);
    return runs.length ? { page, run: int(runs.length), offset: int(12) } : { page, run: 0, offset: 0 };
  };
  const points = many(12, () => {
    const page = int(handle.pageCount), runs = handle.textRuns(page), links = handle.links(page), size = handle.pageSize(page);
    const target: any = chance(0.6) && (runs.length || links.length) ? pick([...runs, ...links] as any[]) : undefined;
    const x = target ? Math.round((target.rect.x + next() * target.rect.w) * 100) / 100 : num(0, size.w);
    const y = target ? Math.round((target.rect.y + next() * target.rect.h) * 100) / 100 : num(0, Math.min(size.h, 900));
    return { page, x, y, hit: handle.hitTest(page, { x, y }) ?? null };
  });
  const from = pos(), to = pos();
  const query = pick(["the", "information", "a the", "  View  ", "3.1", "ו", "zzzz", "Text"]), matchCase = chance(0.3), wholeWord = chance(0.2);
  return {
    pages: layout.pages, headings: layout.headings, anchors: [...layout.anchors], truncated: layout.truncated,
    text: handle.text(), points, from, to, range: handle.text({ from, to }), rects: handle.selectionRects(from, to),
    query, matchCase, wholeWord, hits: await handle.find(query, { matchCase, wholeWord }), outline: handle.outline(),
  };
}

function boxed(): any {
  const s = spec();
  const m = model(s);
  const body = clean({
    inset: { l: num(0, 9), t: num(0, 6), r: num(0, 9), b: num(0, 6) }, anchor: pick(["t", "ctr", "b"]), wrap: chance(0.75),
    color: maybe(0.3, () => pick(COLOURS)), clip: maybe(0.3, () => true), shrink: maybe(0.3, () => ({ fontScale: pick([0.6, 0.9]), lineReduction: pick([0, 0.2]) })),
  });
  const size = () => ({ w: num(40, 300), h: num(20, 200) });
  const at = maybe(0.6, () => ({ page: int(4), pages: 4 + int(3), view: s.view, pageText: pick(["3", "iv"]), }));
  const boxes = many(1 + int(3), () => ({ ...size(), body }));
  const index = int(boxes.length), box = size(), auto = chance(0.6), width = num(10, 400);
  return {
    spec: s, body, box, at: at ?? null, boxes, index, width, auto,
    textBox: layoutTextBox(m.blocks, box, body, fonts, at),
    linked: layoutLinkedBox(m.blocks, boxes, index, fonts, at),
    measured: measureBlocks(m.blocks, width, fonts, auto),
  };
}

// Only names ending in .jsonl are outputs: vite-node drops the "--", and an argument taken by position would be the
// program itself
/** Models for what random ones rarely reach: decimal tabs, the hyphen limit, balloons that would overlap. */
function targeted(): any[] {
  const plain = { font: "Calibri", size: 11, bold: false, italic: false, underline: false, strike: false, caps: false };
  const props = (extra: object = {}): any => ({ align: "left", left: 0, right: 0, firstLine: 0, before: 0, after: 0, lineMul: 1, keepNext: false, keepLines: false, pageBreakBefore: false, widowControl: true, tabs: [], ...extra });
  const p = (inlines: any[], extra?: object): any => ({ t: "p", props: props(extra), inlines, bookmarks: [] });
  const text = (t: string, style = 0): any => ({ t: "text", text: t, style });
  const base = (styles: any[], blocks: any[], more: object = {}, page: object = {}): any => ({
    styles, blocks, finalSection: { w: 612, h: 792, top: 36, bottom: 36, left: 36, right: 36, continuous: false, columns: { count: 1, space: 36 }, ...page },
    footnotes: [], endnotes: [], comments: [], view: { mode: "print", markup: true, fieldCodes: false, paper: "light" }, maxPages: 60, ...more,
  });
  const decimal = { tabs: [{ pos: 200, align: "decimal", leader: "dot" }] };
  const figures = ["3.14", "1234.5", "no point", ".5", "12"].map((n) => p([{ t: "tab", style: 0 }, text(`${n} units`)], decimal));
  const long = "information representation internationalization information representation internationalization ".repeat(4);
  const hyphens = [1, 2, 0].map((limit) => base([{ ...plain, lang: "en-US" }], [p([text(long)], { align: "justify" })], { hyphenation: { auto: true, zone: 0, caps: true, limit } }, { w: 150 }));
  const comments = [0, 1, 2].map((n) => [n, { author: "Reader", text: "a remark long enough to wrap over several lines of the balloon ".repeat(3) }]);
  const balloons = base([{ ...plain, comment: 0 }, { ...plain, comment: 1 }, { ...plain, comment: 2 }], [p([text("first", 0)]), p([text("second", 1)]), p([text("third", 2)])], { comments }, { right: 150 });
  return [base([plain], figures), ...hyphens, balloons];
}

const [sample, full] = process.argv.filter((a) => a.endsWith(".jsonl"));
if (!sample) throw new Error("no output file (*.jsonl) given");
const all: string[] = [];
for (let i = 0; i < 4000; i++) {
  if (i % 8 === 7) { all.push(json({ i, boxed: boxed() })); continue; }
  const s = spec();
  all.push(json({ i, spec: s, paged: await paged(s) }));
}
// The committed sample: the first cases that stay small enough to keep in the repository
const kept = all.filter((l) => l.length < 20_000).slice(0, 160);
for (const [n, s] of targeted().entries()) kept.push(json({ i: 100_000 + n, spec: s, paged: await paged(s) }));
writeFileSync(sample!, `${kept.join("\n")}\n`);
// Line by line: the whole set is larger than a JavaScript string may be
if (full) {
  writeFileSync(full, "");
  for (const l of all) appendFileSync(full, `${l}\n`);
}
console.log(`${kept.length} of ${all.length} cases, ${kept.reduce((a, l) => a + l.length, 0)} bytes`);
