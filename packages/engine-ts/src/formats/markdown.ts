// Markdown → Word model (CommonMark subset: headings, paragraphs, lists, quotes, code, rules, tables, emphasis, links).
// Engine: $WORDCRAFT formats (MD import).

import { DEFAULT_RUN, DEFAULT_SECTION, para, type Block, type Inline, type Para, type Table, type WordModel } from "../word/model.js";
import { decodeText } from "./decode-text.js";
import { InlineBuilder } from "./inline-builder.js";

const HEADING_SIZES = [20, 16, 14, 13, 12, 11];

/** Inline Markdown: strong (double asterisks), emphasis (single asterisk or underscore), code spans, links, images (not fetched). */
export function mdInlines(text: string, base = DEFAULT_RUN): Inline[] {
  // Inline builder starting from the base run style
  const b = new InlineBuilder();
  b.push(base);
  // Tokens: code spans, links, images, emphasis markers, or plain runs
  const re = /(`+)([^`]+?)\1|!\[([^\]]*)\]\([^)]*\)|\[([^\]]+)\]\(([^)\s]+)[^)]*\)|(\*\*|__)|(\*|_)|([^`![*_]+|[![*_])/g;
  let bold = false, italic = false;
  const set = (): void => { b.pop(); b.push({ ...base, bold: base.bold || bold, italic: base.italic || italic }); };
  for (let m = re.exec(text); m; m = re.exec(text)) {
    // Code spans, images (alt text only), links, bold and italic toggles, plain text
    if (m[2] !== undefined) { b.push({ font: "Courier New" }); b.text(m[2]); b.pop(); }
    else if (m[3] !== undefined) b.text(m[3] ? `[${m[3]}]` : "");
    else if (m[4] !== undefined) { b.push({ color: "#0563c1", underline: true }, m[5]); b.text(m[4]); b.pop(); }
    else if (m[6]) { bold = !bold; set(); }
    else if (m[7]) { italic = !italic; set(); }
    else b.text(m[8] ?? "");
  }
  return b.out;
}

/** Reads a .md file. */
export function readMarkdown(bytes: Uint8Array): WordModel {
  const lines = decodeText(bytes).replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let paraLines: string[] = [];
  let ordered = 0;
  const flush = (): void => { if (paraLines.length) { blocks.push(para(mdInlines(paraLines.join(" ")), { after: 8 })); paraLines = []; } };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    // Fenced code block: copied verbatim in a monospace font
    if (/^\s*(```|~~~)/.test(line)) {
      flush();
      const fence = line.trim().slice(0, 3);
      for (i++; i < lines.length && !lines[i]!.trim().startsWith(fence); i++) blocks.push(para([{ t: "text", text: lines[i]!, style: { ...DEFAULT_RUN, font: "Courier New", size: 10 } }], { shade: "#f3f3f3", after: 0 }));
      continue;
    }
    // Headings, horizontal rules
    const h = /^(#{1,6})\s+(.*?)\s*#*$/.exec(line);
    if (h) { flush(); const lvl = h[1]!.length; blocks.push(para(mdInlines(h[2]!, { ...DEFAULT_RUN, bold: true, size: HEADING_SIZES[lvl - 1]! }), { heading: lvl, before: 12, after: 6, keepNext: true })); continue; }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) { flush(); blocks.push(para([{ t: "text", text: "", style: DEFAULT_RUN }], { borders: { bottom: { color: "#999999", width: 0.75 } } })); continue; }
    // Lists: bullets and numbers with hanging indents (nesting by leading spaces)
    const ul = /^(\s*)[-*+]\s+(.*)$/.exec(line), ol = /^(\s*)(\d+)[.)]\s+(.*)$/.exec(line);
    if (ul || ol) {
      flush();
      const depth = Math.floor(((ul ?? ol)![1]!.length) / 2);
      if (ol) ordered = ordered && i > 0 && /^\s*\d+[.)]/.test(lines[i - 1] ?? "") ? ordered + 1 : Number(ol[2]);
      blocks.push(para(mdInlines(ul ? ul[2]! : ol![3]!), { left: 36 + depth * 18, firstLine: -18, label: ul ? "•" : `${ordered}.`, after: 2 }));
      continue;
    }
    // Block quotes are italic with a left rule
    const q = /^\s*>\s?(.*)$/.exec(line);
    if (q) { flush(); blocks.push(para(mdInlines(q[1]!, { ...DEFAULT_RUN, italic: true, color: "#555555" }), { left: 18, borders: { left: { color: "#cccccc", width: 2 } } })); continue; }
    // Pipe tables: header row, separator row, body rows
    if (/^\s*\|.*\|\s*$/.test(line) && /^\s*\|?\s*:?-{3,}/.test(lines[i + 1] ?? "")) {
      flush();
      const rows: string[][] = [];
      for (; i < lines.length && /^\s*\|.*\|\s*$/.test(lines[i]!); i++) if (!/^\s*\|?\s*:?-{3,}/.test(lines[i]!)) rows.push(lines[i]!.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim()));
      i--;
      blocks.push(tableOf(rows));
      continue;
    }
    // Blank lines end paragraphs; other lines join the current paragraph
    if (!line.trim()) { flush(); continue; }
    paraLines.push(line.trim());
  }
  flush();
  return { blocks, finalSection: { ...DEFAULT_SECTION }, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings: new Map(), fonts: new Set(["Calibri", "Courier New"]), sourceFormat: "md" };
}

/** A bordered table whose first row is a bold header. */
function tableOf(rows: string[][]): Table {
  const cols = Math.max(1, ...rows.map((r) => r.length));
  const cell = (t: string, bold: boolean): { span: number; blocks: Para[]; borders: boolean } => ({ span: 1, blocks: [para(mdInlines(t, { ...DEFAULT_RUN, bold }), { after: 0 })], borders: true });
  return { t: "tbl", grid: Array(cols).fill(468 / cols), indent: 0, borders: true, rows: rows.map((r, ri) => ({ header: ri === 0, cantSplit: false, cells: Array.from({ length: cols }, (_, c) => cell(r[c] ?? "", ri === 0)) })) };
}
