// HTML → Word model (WordCraft `formats` HTML import): block structure, lists, tables, inline formatting, links.
// Nothing is fetched: images and stylesheets referenced by URL are ignored; scripts are skipped entirely.

import { hex6 } from "../color.js";
import { DEFAULT_RUN, DEFAULT_SECTION, para, type Block, type Para, type ParaProps, type RunStyle, type Table, type TableRow, type WordModel } from "../word/model.js";
import { decodeText } from "./decode-text.js";
import { InlineBuilder } from "./inline-builder.js";

/** Named entities beyond the XML five that documents commonly use. */
const ENT: Readonly<Record<string, string>> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", copy: "©", reg: "®", trade: "™", hellip: "…", mdash: "—", ndash: "–", lsquo: "‘", rsquo: "’", ldquo: "“", rdquo: "”", bull: "•", middot: "·", euro: "€", pound: "£", yen: "¥", deg: "°", times: "×", divide: "÷", laquo: "«", raquo: "»", para: "¶", sect: "§" };

/** Decodes HTML character references. */
export function decodeEntities(s: string): string {
  // Numeric (decimal or hex) and named entities; unknown names stay as written
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);?/gi, (m, e: string) => {
    if (e[0] === "#") { const cp = e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10); return cp > 0 && cp < 0x110000 ? String.fromCodePoint(cp) : ""; }
    return ENT[e.toLowerCase()] ?? m;
  });
}

const HEADING_SIZES = [20, 16, 14, 13, 12, 11];
const NAMED_COLORS: Readonly<Record<string, string>> = { red: "#ff0000", blue: "#0000ff", green: "#008000", black: "#000000", white: "#ffffff", gray: "#808080", grey: "#808080", orange: "#ffa500", purple: "#800080", navy: "#000080", maroon: "#800000" };

/** CSS colour → hex (hex, rgb(), or a basic name). */
function cssColor(v: string | undefined): string | undefined {
  // Hex (#rgb or #rrggbb), rgb() or a named colour
  if (!v) return undefined;
  const s = v.trim().toLowerCase();
  if (s.startsWith("#")) return s.length === 4 ? `#${s[1]}${s[1]}${s[2]}${s[2]}${s[3]}${s[3]}` : hex6(s.slice(1, 7));
  const m = /^rgb\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/.exec(s);
  if (m) return `#${[m[1], m[2], m[3]].map((x) => Math.min(255, Number(x)).toString(16).padStart(2, "0")).join("")}`;
  return NAMED_COLORS[s];
}

/** Inline style patch from a `style` attribute and the tag itself. */
function styleFor(tag: string, attrs: Readonly<Record<string, string>>): Partial<RunStyle> {
  // Tag-implied formatting first
  const out: { -readonly [K in keyof RunStyle]?: RunStyle[K] } = {};
  if (tag === "b" || tag === "strong" || tag === "th") out.bold = true;
  if (tag === "i" || tag === "em" || tag === "cite") out.italic = true;
  if (tag === "u" || tag === "ins") out.underline = true;
  if (tag === "s" || tag === "strike" || tag === "del") out.strike = true;
  if (tag === "sup") out.vert = "sup";
  if (tag === "sub") out.vert = "sub";
  if (tag === "code" || tag === "tt" || tag === "kbd" || tag === "pre") out.font = "Courier New";
  if (tag === "mark") out.highlight = "#ffff00";
  const fc = cssColor(attrs.color); if (fc) out.color = fc;
  // Then a few presentational attributes and inline style declarations
  // Inline CSS: the properties a viewer can honour
  for (const decl of (attrs.style ?? "").split(";")) {
    const [k, v] = decl.split(":").map((x) => x?.trim().toLowerCase() ?? "") as [string, string];
    if (k === "font-weight" && (v === "bold" || Number(v) >= 600)) out.bold = true;
    else if (k === "font-style" && v === "italic") out.italic = true;
    else if (k === "text-decoration" && v.includes("underline")) out.underline = true;
    else if (k === "text-decoration" && v.includes("line-through")) out.strike = true;
    else if (k === "color") { const c = cssColor(v); if (c) out.color = c; }
    else if (k === "background-color" || k === "background") { const c = cssColor(v); if (c) out.highlight = c; }
    else if (k === "font-size") { const n = parseFloat(v); if (n > 0 && n < 400) out.size = v.endsWith("px") ? n * 0.75 : v.endsWith("em") ? n * 11 : n; }
    else if (k === "font-family") { const f = v.split(",")[0]?.replace(/["']/g, "").trim(); if (f) out.font = f; }
  }
  return out;
}

/** Reads an .html file. */
export function readHtml(bytes: Uint8Array): WordModel {
  // A regex tokenizer (comments, tags, text) feeds an inline builder; nothing is fetched
  const src = decodeText(bytes);
  const blocks: Block[] = [];
  const ib = new InlineBuilder();
  let props: Partial<ParaProps> = {};
  // List stack: ordered flag and counter per level
  const lists: { ordered: boolean; n: number }[] = [];
  // Table stack: rows of cells (each cell collects its own blocks)
  const tables: { rows: { cells: Block[][]; header: boolean }[]; cell?: Block[] | undefined }[] = [];
  let skip = 0, pre = 0;
  let title = "";
  const target = (): Block[] => tables[tables.length - 1]?.cell ?? blocks;
  const flush = (): void => {
    const inl = ib.take();
    if (inl.some((i) => i.t !== "text" || i.text.trim() !== "")) target().push(para(inl, { after: 6, ...props }));
    props = {};
  };
  // Tokens: comments, tags, text
  const re = /<!--[\s\S]*?-->|<\/?([a-zA-Z][a-zA-Z0-9]*)((?:\s+[^\s=>/]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*\/?>|([^<]+|<)/g;
  // Text tokens; whitespace collapses outside <pre>
  for (let m = re.exec(src); m; m = re.exec(src)) {
    const whole = m[0];
    if (whole.startsWith("<!--")) continue;
    if (m[3] !== undefined) {
      // Text: whitespace collapses outside <pre>
      if (skip) { if (skip === -1) title += m[3]; continue; }
      const t = decodeEntities(m[3]);
      if (pre) { const parts = t.split("\n"); parts.forEach((p, k) => { if (k) ib.br(); ib.text(p); }); }
      else ib.text(t.replace(/\s+/g, " "));
      continue;
    }
    const tag = (m[1] ?? "").toLowerCase(), closing = whole.startsWith("</");
    const attrs: Record<string, string> = {};
    for (const a of (m[2] ?? "").matchAll(/([^\s=>/]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g)) attrs[a[1]!.toLowerCase()] = decodeEntities(a[2] ?? a[3] ?? a[4] ?? "");
    // Skipped containers: script, style, head, noscript; the title is captured
    // Content of script/style/head is never shown; <title> becomes metadata
    if (tag === "script" || tag === "style" || tag === "head" || tag === "noscript") { skip = closing ? 0 : 1; continue; }
    if (tag === "title") { skip = closing ? 0 : -1; continue; }
    if (skip) continue;
    // Block tags flush the current paragraph; inline tags push and pop run styles
    switch (tag) {
      case "p": case "div": case "section": case "article": case "header": case "footer": case "main": case "nav": case "aside": case "figure": case "figcaption":
        flush();
        if (!closing) { const al = (attrs.style ?? "").match(/text-align\s*:\s*(\w+)/)?.[1] ?? attrs.align; if (al === "center" || al === "right" || al === "justify") props = { align: al }; }
        break;
      case "h1": case "h2": case "h3": case "h4": case "h5": case "h6": {
        flush();
        const lvl = Number(tag[1]);
        if (!closing) { props = { heading: lvl, before: 12, after: 6, keepNext: true }; ib.push({ bold: true, size: HEADING_SIZES[lvl - 1]! }); } else ib.pop();
        break;
      }
      case "br": ib.br(); break;
      case "hr": flush(); target().push(para([{ t: "text", text: "", style: DEFAULT_RUN }], { borders: { bottom: { color: "#999999", width: 0.75 } } })); break;
      case "ul": case "ol": flush(); if (closing) lists.pop(); else lists.push({ ordered: tag === "ol", n: Number(attrs.start ?? 1) - 1 }); break;
      case "li": {
        flush();
        // A list item: hanging indent with a bullet or the next number
        if (!closing) { const l = lists[lists.length - 1]; const depth = Math.max(0, lists.length - 1); props = { left: 36 + depth * 18, firstLine: -18, label: l?.ordered ? `${++l.n}.` : "•", after: 2 }; }
        break;
      }
      case "blockquote": flush(); props = closing ? {} : { left: 36, right: 36 }; break;
      case "pre": flush(); pre += closing ? -1 : 1; if (!closing) { ib.push({ font: "Courier New", size: 10 }); props = { shade: "#f3f3f3" }; } else ib.pop(); break;
      case "a": if (closing) ib.pop(); else ib.push({ color: "#0563c1", underline: true }, attrs.href); break;
      case "table": flush(); if (!closing) tables.push({ rows: [] }); else { const t = tables.pop(); if (t) target().push(htmlTable(t.rows)); } break;
      case "tr": { const t = tables[tables.length - 1]; if (t && !closing) t.rows.push({ cells: [], header: false }); break; }
      case "td": case "th": {
        const t = tables[tables.length - 1];
        if (!t) break;
        flush();
        // Cells collect blocks; a th row is a header row
        if (!closing) { const row = t.rows[t.rows.length - 1] ?? (t.rows.push({ cells: [], header: false }), t.rows[t.rows.length - 1]!); const cell: Block[] = []; row.cells.push(cell); if (tag === "th") row.header = true; t.cell = cell; if (tag === "th") ib.push({ bold: true }); }
        else { if (tag === "th") ib.pop(); t.cell = undefined; }
        break;
      }
      case "img": ib.text(attrs.alt ? `[${attrs.alt}]` : ""); break;
      default: {
        // Inline formatting tags push/pop a style; unknown tags are transparent
        const st = styleFor(tag, attrs);
        if (Object.keys(st).length || ["b", "strong", "i", "em", "u", "s", "span", "font", "sup", "sub", "code", "mark", "small", "big"].includes(tag)) {
          if (closing) ib.pop(); else if (!whole.endsWith("/>")) ib.push(tag === "small" ? { ...st, size: ib.style.size * 0.85 } : tag === "big" ? { ...st, size: ib.style.size * 1.2 } : st);
        }
      }
    }
  }
  flush();
  const t = decodeEntities(title.trim());
  return { blocks, finalSection: { ...DEFAULT_SECTION }, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings: new Map(), fonts: new Set(["Calibri"]), sourceFormat: "html", ...(t ? { title: t } : {}) };
}

/** Table from collected cells: equal columns over the text width, borders on. */
function htmlTable(rows: readonly { cells: Block[][]; header: boolean }[]): Table {
  const cols = Math.max(1, ...rows.map((r) => r.cells.length));
  const out: TableRow[] = rows.map((r) => ({ header: r.header, cantSplit: false, cells: Array.from({ length: cols }, (_, c) => ({ span: 1, blocks: (r.cells[c]?.length ? r.cells[c]! : [para([{ t: "text", text: "", style: DEFAULT_RUN }])]) as Para[], borders: true })) }));
  return { t: "tbl", grid: Array(cols).fill(468 / cols), indent: 0, borders: true, rows: out };
}
