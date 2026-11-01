// ODT (OpenDocument Text) → Word model (WordCraft `formats` ODT import): paragraphs, headings, spans with automatic
// styles, lists, tables, links, tabs, line breaks, spaces, pictures stored in the package, page layout.

import { CorruptDocumentError } from "@viewdocs/core";
import { mimeForPart, type OpcPackage } from "../package/opc.js";
import { attr, kid, kids, textOf, type XNode } from "../package/xml.js";
import { hex6 } from "../color.js";
import { DEFAULT_PARA, DEFAULT_RUN, DEFAULT_SECTION, type Block, type Inline, type ParaProps, type RunStyle, type SectionProps, type Table, type WordModel } from "../word/model.js";
import { odfLength } from "./odf-units.js";

interface OdfStyle { readonly run: Partial<RunStyle>; readonly para: Partial<ParaProps>; readonly parent?: string }

/** Reads style:style definitions (automatic and common) into run/paragraph patches. */
function readStyles(roots: readonly (XNode | undefined)[]): Map<string, OdfStyle> {
  const out = new Map<string, OdfStyle>();
  // Each named style: text properties become the run style, paragraph properties the paragraph props
  for (const root of roots) for (const s of kids(root, "style")) {
    const name = attr(s, "name");
    if (!name) continue;
    const tp = kid(s, "text-properties"), pp = kid(s, "paragraph-properties");
    const run: { -readonly [K in keyof RunStyle]?: RunStyle[K] } = {};
    // Text properties: weight, style, size, colour, underline, strike-through, font, background
    if (attr(tp, "font-weight") === "bold" || Number(attr(tp, "font-weight")) >= 600) run.bold = true;
    if (attr(tp, "font-style") === "italic") run.italic = true;
    const size = odfLength(attr(tp, "font-size")); if (size) run.size = size;
    const color = hex6(attr(tp, "color")?.slice(1)); if (color) run.color = color;
    if ((attr(tp, "text-underline-style") ?? "none") !== "none") run.underline = true;
    if ((attr(tp, "text-line-through-style") ?? "none") !== "none") run.strike = true;
    const font = attr(tp, "font-name") ?? attr(tp, "font-family"); if (font) run.font = font.replace(/'/g, "");
    const bg = hex6(attr(tp, "background-color")?.slice(1)); if (bg) run.highlight = bg;
    const pos = attr(tp, "text-position"); if (pos?.startsWith("super")) run.vert = "sup"; else if (pos?.startsWith("sub")) run.vert = "sub";
    // Paragraph properties: alignment, margins, indent
    const para: { -readonly [K in keyof ParaProps]?: ParaProps[K] } = {};
    const al = attr(pp, "text-align"); if (al === "center") para.align = "center"; else if (al === "end" || al === "right") para.align = "right"; else if (al === "justify") para.align = "justify";
    const ml = odfLength(attr(pp, "margin-left")); if (ml !== undefined) para.left = ml;
    const mr = odfLength(attr(pp, "margin-right")); if (mr !== undefined) para.right = mr;
    const mt = odfLength(attr(pp, "margin-top")); if (mt !== undefined) para.before = mt;
    const mb = odfLength(attr(pp, "margin-bottom")); if (mb !== undefined) para.after = mb;
    const ti = odfLength(attr(pp, "text-indent")); if (ti !== undefined) para.firstLine = ti;
    // Remember the parent so resolve() can cascade
    const parent = attr(s, "parent-style-name");
    out.set(name, { run, para, ...(parent ? { parent } : {}) });
  }
  return out;
}

/** Resolves a style with its parents (root first), with a cycle guard. */
function resolve(styles: ReadonlyMap<string, OdfStyle>, name: string | undefined): OdfStyle {
  // Walk the parent chain (loop-safe), then merge root-first so children win
  const chain: OdfStyle[] = [];
  const seen = new Set<string>();
  for (let n = name; n && !seen.has(n); n = styles.get(n)?.parent) { seen.add(n); const s = styles.get(n); if (s) chain.unshift(s); }
  return chain.reduce<OdfStyle>((a, s) => ({ run: { ...a.run, ...s.run }, para: { ...a.para, ...s.para } }), { run: {}, para: {} });
}

/** Reads an .odt package. */
export function readOdt(pkg: OpcPackage): WordModel {
  const content = pkg.xml("content.xml");
  const text = kid(kid(content, "body"), "text");
  if (!content || !text) throw new CorruptDocumentError("missing content.xml");
  const stylesXml = pkg.xml("styles.xml");
  const styles = readStyles([kid(stylesXml, "styles"), kid(stylesXml, "automatic-styles"), kid(content, "automatic-styles")]);
  const fonts = new Set<string>();
  const warnings = new Map<string, number>();
  const base: RunStyle = { ...DEFAULT_RUN, font: "Liberation Serif", size: 12 };

  // Inline content of a paragraph or span
  const inlines = (n: XNode, run: RunStyle, link: string | undefined, out: Inline[]): void => {
    // Text nodes become runs; elements map to spans, links, tabs, breaks, spaces and frames
    for (const c of n.children) {
      if (typeof c === "string") { if (c) out.push(link ? { t: "text", text: c, style: run, link } : { t: "text", text: c, style: run }); continue; }
      switch (c.name) {
        case "span": { const st = { ...run, ...resolve(styles, attr(c, "style-name")).run }; fonts.add(st.font); inlines(c, st, link, out); break; }
        case "a": inlines(c, { ...run, color: "#0563c1", underline: true }, attr(c, "href") ?? link, out); break;
        case "tab": out.push({ t: "tab", style: run }); break;
        case "line-break": out.push({ t: "br", kind: "line", style: run }); break;
        // <text:s text:c="3"/> is a run of spaces
        case "s": out.push({ t: "text", text: " ".repeat(Math.min(64, Number(attr(c, "c") ?? 1))), style: run }); break;
        case "frame": { const img = frameImage(c); if (img) out.push(img); break; }
        case "note": case "annotation": break;
        default: inlines(c, run, link, out);
      }
    }
  };
  // A picture inside draw:frame, from the package (external images are never fetched)
  const frameImage = (frame: XNode): Inline | undefined => {
    // Only embedded package images with a size are shown; external hrefs are never fetched
    const href = attr(kid(frame, "image"), "href");
    const w = odfLength(attr(frame, "width")), h = odfLength(attr(frame, "height"));
    if (!href || !w || !h || /^[a-z]+:/i.test(href)) { warnings.set("image-skipped", (warnings.get("image-skipped") ?? 0) + 1); return undefined; }
    const mime = mimeForPart(href), bytes = mime ? pkg.bytes(href.replace(/^\.\//, "")) : undefined;
    if (!mime || !bytes) { warnings.set("image-skipped", (warnings.get("image-skipped") ?? 0) + 1); return undefined; }
    return { t: "image", w, h, mime, bytes };
  };
  const paragraph = (n: XNode, extra: Partial<ParaProps> = {}): Block => {
    // The paragraph style cascade supplies run defaults and paragraph props
    const st = resolve(styles, attr(n, "style-name"));
    const run = { ...base, ...st.run };
    fonts.add(run.font);
    const out: Inline[] = [];
    inlines(n, run, undefined, out);
    // Headings: text:h with an outline level
    const lvl = n.name === "h" ? Number(attr(n, "outline-level") ?? 1) : undefined;
    const heading = lvl ? { heading: lvl, keepNext: true } : {};
    return { t: "p", props: { ...DEFAULT_PARA, after: 4, ...st.para, ...heading, ...extra }, inlines: out.length ? out : [{ t: "text", text: "", style: run }], bookmarks: [] };
  };
  const blocks = (n: XNode, depth: number, out: Block[]): void => {
    // Paragraphs and headings, lists, tables and section wrappers
    for (const c of kids(n)) {
      if (c.name === "p" || c.name === "h") out.push(paragraph(c));
      else if (c.name === "list") list(c, depth, out);
      else if (c.name === "table") out.push(table(c, depth));
      else if (c.name === "section") blocks(c, depth, out);
    }
  };
  // Lists: bullets with hanging indents per nesting level (numbered lists get counters per level)
  const list = (n: XNode, depth: number, out: Block[]): void => {
    let k = 0;
    // List style names containing "num" are numbered, otherwise bulleted
    const numbered = /num/i.test(attr(n, "style-name") ?? "");
    for (const item of kids(n, "list-item")) {
      k++;
      let first = true;
      // Nested lists go one level deeper; the label goes only on the item's first paragraph
      for (const c of kids(item)) {
        if (c.name === "list") { list(c, depth + 1, out); continue; }
        if (c.name !== "p" && c.name !== "h") continue;
        out.push(paragraph(c, { left: 36 + depth * 18, firstLine: -18, ...(first ? { label: numbered ? `${k}.` : depth % 2 ? "◦" : "•" } : {}) }));
        first = false;
      }
    }
  };
  const table = (n: XNode, depth: number): Table => {
    const rows = kids(n, "table-row").concat(...kids(n, "table-header-rows").map((h) => kids(h, "table-row"))).concat(...kids(n, "table-rows").map((h) => kids(h, "table-row")));
    // Covered cells belong to a span and are not cells of their own
    // Each row's cells; the column count is the widest row including spans
    const cellRows = rows.map((r) => kids(r).filter((c) => c.name === "table-cell"));
    const cols = Math.max(1, ...cellRows.map((cs) => cs.reduce((a, c) => a + Number(attr(c, "number-columns-spanned") ?? 1), 0)));
    return {
      t: "tbl", grid: Array(cols).fill(468 / cols), borders: true, indent: 0,
      rows: cellRows.map((cs) => ({ header: false, cantSplit: false, cells: cs.map((c) => { const b: Block[] = []; if (depth < 6) blocks(c, depth + 1, b); return { span: Math.max(1, Math.min(64, Number(attr(c, "number-columns-spanned") ?? 1))), blocks: b, borders: true }; }) })),
    };
  };
  const out: Block[] = [];
  blocks(text, 0, out);
  // Page size and margins from the first page layout
  const pl = kid(kids(kid(stylesXml, "automatic-styles"), "page-layout")[0], "page-layout-properties");
  const sec: SectionProps = { ...DEFAULT_SECTION, w: odfLength(attr(pl, "page-width")) ?? 612, h: odfLength(attr(pl, "page-height")) ?? 792, top: odfLength(attr(pl, "margin-top")) ?? 72, bottom: odfLength(attr(pl, "margin-bottom")) ?? 72, left: odfLength(attr(pl, "margin-left")) ?? 72, right: odfLength(attr(pl, "margin-right")) ?? 72 };
  const meta = kid(pkg.xml("meta.xml"), "meta");
  const title = textOf(kid(meta, "title")), author = textOf(kid(meta, "initial-creator")) || textOf(kid(meta, "creator"));
  return { blocks: out, finalSection: sec, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings, fonts, sourceFormat: "odt", ...(title ? { title } : {}), ...(author ? { author } : {}) };
}
