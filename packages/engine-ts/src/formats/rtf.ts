// RTF → Word model (WordCraft `formats` RTF import): groups, character/paragraph formatting, fonts, colours,
// Unicode escapes, tables (\cell/\row) and metadata. Pictures and objects are skipped (reported).

import { DEFAULT_PARA, DEFAULT_RUN, DEFAULT_SECTION, type Block, type Inline, type Para, type ParaProps, type RunStyle, type TableRow, type WordModel } from "../word/model.js";
import { decodeCp1252 } from "./decode-text.js";

/** Destinations whose content is not document text. */
const SKIP = new Set(["fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "headerl", "headerr", "headerf", "footerl", "footerr", "footerf", "listtable", "listoverridetable", "rsidtbl", "generator", "themedata", "colorschememapping", "datastore", "latentstyles", "xmlnstbl", "fldinst", "pgdsctbl", "filetbl", "revtbl", "mmathPr", "nonshppict"]);
/** Control symbols that produce text. */
const SYMBOLS: Readonly<Record<string, string>> = { emdash: "—", endash: "–", bullet: "•", lquote: "‘", rquote: "’", ldblquote: "“", rdblquote: "”", tab: "\t", emspace: " ", enspace: " ", qmspace: " ", "~": " ", "-": "", _: "‑" };

type MRun = { -readonly [K in keyof RunStyle]: RunStyle[K] };
type MPara = { -readonly [K in keyof ParaProps]: ParaProps[K] };
interface State { run: MRun; skip: boolean; uc: number; dest?: string }

/** Reads an .rtf file. */
export function readRtf(bytes: Uint8Array): WordModel {
  // RTF is 7-bit text with cp1252 escapes; state lives in a group stack
  const src = decodeCp1252(bytes);
  const fonts = new Map<number, string>(), colors: string[] = [];
  const meta: Record<string, string> = {};
  const blocks: Block[] = [];
  const warnings = new Map<string, number>();
  let inlines: Inline[] = [];
  let pp: MPara = { ...DEFAULT_PARA, after: 0 };
  let inTable = false;
  let rowCells: Block[][] = [], cellBlocks: Block[] = [], rows: TableRow[] = [];
  const stack: State[] = [];
  let st: State = { run: { ...DEFAULT_RUN, font: "Times New Roman", size: 12 }, skip: false, uc: 1 };
  let fontEntry = "", colorEntry = { r: 0, g: 0, b: 0, set: false };
  let skipChars = 0;
  // Text appended in the current state (or to a destination we parse: font table, colour table, info)
  const text = (t: string): void => {
    // Characters swallowed after a \u escape (the \uc fallback) are dropped
    if (skipChars > 0) { const n = Math.min(skipChars, t.length); skipChars -= n; t = t.slice(n); if (!t) return; }
    if (st.dest === "fonttbl") { fontEntry += t; return; }
    if (st.dest && ["title", "author", "subject"].includes(st.dest)) { meta[st.dest] = (meta[st.dest] ?? "") + t; return; }
    if (st.skip) return;
    // Font and colour tables and the info group are destinations, not body text
    const last = inlines[inlines.length - 1];
    // Extend the previous text inline when the style object is the same
    if (last && last.t === "text" && last.style === st.run) inlines[inlines.length - 1] = { ...last, text: last.text + t };
    else inlines.push({ t: "text", text: t, style: st.run });
  };
  const endPara = (): void => {
    // Close the current paragraph into the body or into the open table cell
    const p: Para = { t: "p", props: { ...pp }, inlines: inlines.length ? inlines : [{ t: "text", text: "", style: st.run }], bookmarks: [] };
    (inTable ? cellBlocks : blocks).push(p);
    inlines = [];
  };
  const word = (name: string, arg: number | undefined): void => {
    // Formatting changes create a new style object so text runs split at the change
    const r = (patch: Partial<RunStyle>): void => { st.run = { ...st.run, ...patch } as MRun; };
    // A control word without an argument (or with a non-zero one) turns a toggle on
    const on = arg === undefined || arg !== 0;
    switch (name) {
      // Paragraph, line and page breaks, and tabs
      case "par": endPara(); break;
      case "line": inlines.push({ t: "br", kind: "line", style: st.run }); break;
      case "page": inlines.push({ t: "br", kind: "page", style: st.run }); break;
      case "tab": inlines.push({ t: "tab", style: st.run }); break;
      // Character formatting
      case "b": r({ bold: on }); break;
      case "i": r({ italic: on }); break;
      case "ul": r({ underline: on }); break;
      case "ulnone": r({ underline: false }); break;
      case "strike": r({ strike: on }); break;
      case "caps": r({ caps: on }); break;
      case "super": r({ vert: "sup" }); break;
      case "sub": r({ vert: "sub" }); break;
      case "nosupersub": { const { vert: _v, ...rest } = st.run; st.run = rest as MRun; break; }
      case "fs": if (arg !== undefined && arg > 0 && arg < 4000) r({ size: arg / 2 }); break;
      case "f": if (arg !== undefined) { if (st.dest === "fonttbl") fontEntry = `${arg}:`; else r({ font: fonts.get(arg) ?? st.run.font }); } break;
      case "cf": if (arg !== undefined) { const c = colors[arg]; if (c && arg > 0) r({ color: c }); else { const { color: _c, ...rest } = st.run; st.run = rest as MRun; } } break;
      case "highlight": case "cb": if (arg !== undefined && colors[arg] && arg > 0) r({ highlight: colors[arg]! }); break;
      // Paragraph formatting resets and alignment
      case "plain": st.run = { ...DEFAULT_RUN, font: fonts.get(0) ?? "Times New Roman", size: 12 }; break;
      case "pard": pp = { ...DEFAULT_PARA, after: 0 }; inTable = inTable && false; break;
      case "ql": pp.align = "left"; break;
      case "qc": pp.align = "center"; break;
      case "qr": pp.align = "right"; break;
      case "qj": pp.align = "justify"; break;
      // Indents and spacing are in twips
      case "li": pp.left = (arg ?? 0) / 20; break;
      case "ri": pp.right = (arg ?? 0) / 20; break;
      case "fi": pp.firstLine = (arg ?? 0) / 20; break;
      case "sb": pp.before = (arg ?? 0) / 20; break;
      case "sa": pp.after = (arg ?? 0) / 20; break;
      case "sl": if (arg && arg > 0) pp.lineAtLeast = arg / 20; break;
      case "outlinelevel": if (arg !== undefined && arg < 9) pp.heading = arg + 1; break;
      // Table structure: cells collect paragraphs, rows collect cells
      case "intbl": inTable = true; break;
      case "cell": endParaIfAny(); rowCells.push(cellBlocks); cellBlocks = []; break;
      case "row": rows.push({ header: false, cantSplit: false, cells: rowCells.map((b) => ({ span: 1, blocks: b.length ? b : [{ t: "p", props: DEFAULT_PARA, inlines: [{ t: "text", text: "", style: DEFAULT_RUN }], bookmarks: [] }], borders: true })) }); rowCells = []; inTable = false; break;
      // Colour table entries and Unicode escapes
      case "red": colorEntry.r = arg ?? 0; colorEntry.set = true; break;
      case "green": colorEntry.g = arg ?? 0; colorEntry.set = true; break;
      case "blue": colorEntry.b = arg ?? 0; colorEntry.set = true; break;
      case "uc": st.uc = Math.max(0, arg ?? 1); break;
      case "u": if (arg !== undefined) { text(String.fromCharCode(arg < 0 ? arg + 65536 : arg)); skipChars = st.uc; } break;
      default:
        if (SYMBOLS[name] !== undefined) text(SYMBOLS[name]!);
        else if (SKIP.has(name) || ["title", "author", "subject"].includes(name)) {
          st.dest = name;
          // Pictures and objects are counted so the user is told something was not shown
          if (name === "pict" || name === "object") warnings.set("image-skipped", (warnings.get("image-skipped") ?? 0) + 1);
          st.skip = name !== "fonttbl" && name !== "colortbl" && !["title", "author", "subject"].includes(name);
          if (name === "fonttbl" || name === "colortbl") st.skip = true;
        }
    }
  };
  const endParaIfAny = (): void => { if (inlines.length) endPara(); };
  // Flushes a finished table when text continues outside it
  const flushTable = (): void => {
    // Emit the collected rows as a table once the table ends
    if (rows.length && !inTable) {
      const cols = Math.max(1, ...rows.map((r) => r.cells.length));
      blocks.push({ t: "tbl", grid: Array(cols).fill(468 / cols), rows, borders: true, indent: 0 });
      rows = [];
    }
  };
  // Tokenizer: groups, control words with optional numeric argument, control symbols, hex escapes, text
  const re = /\\([a-zA-Z]+)(-?\d+)? ?|\\'([0-9a-fA-F]{2})|\\([^a-zA-Z'])|([{}])|([^\\{}\r\n]+)|[\r\n]+/g;
  let destStar = false;
  // Tokens: groups, control words, hex escapes, control symbols and plain text
  for (let m = re.exec(src); m; m = re.exec(src)) {
    if (m[5] === "{") { stack.push(st); st = { ...st }; destStar = false; continue; }
    if (m[5] === "}") {
      // Leaving a font/colour table entry records it
      if (st.dest === "fonttbl" && fontEntry.includes(":")) { const [id, name] = fontEntry.split(":") as [string, string]; fonts.set(Number(id), name.replace(/;$/, "").trim()); fontEntry = ""; }
      st = stack.pop() ?? st;
      if (stack.length > 4096) break;
      continue;
    }
    if (m[1] !== undefined) {
      // "\*\dest": an ignorable destination is skipped when unknown
      if (destStar && !["title", "author", "subject"].includes(m[1])) { st.skip = true; st.dest = m[1]; destStar = false; continue; }
      if (rows.length && !inTable && m[1] === "par") flushTable();
      word(m[1], m[2] === undefined ? undefined : Number(m[2]));
      continue;
    }
    if (m[3] !== undefined) { text(decodeCp1252(Uint8Array.of(parseInt(m[3], 16)))); continue; }
    if (m[4] !== undefined) {
      if (m[4] === "*") { destStar = true; continue; }
      if (m[4] === ";" && st.dest === "colortbl") { colors.push(colorEntry.set ? `#${[colorEntry.r, colorEntry.g, colorEntry.b].map((v) => Math.min(255, v).toString(16).padStart(2, "0")).join("")}` : ""); colorEntry = { r: 0, g: 0, b: 0, set: false }; continue; }
      if (m[4] === "\\" || m[4] === "{" || m[4] === "}") { text(m[4]); continue; }
      if (SYMBOLS[m[4]] !== undefined) text(SYMBOLS[m[4]]!);
      continue;
    }
    if (m[6] !== undefined) {
      // Colour table entries are separated by ";" inside the colortbl group
      if (st.dest === "colortbl") { for (const ch of m[6]) if (ch === ";") { colors.push(colorEntry.set ? `#${[colorEntry.r, colorEntry.g, colorEntry.b].map((v) => Math.min(255, v).toString(16).padStart(2, "0")).join("")}` : ""); colorEntry = { r: 0, g: 0, b: 0, set: false }; } continue; }
      if (rows.length && !inTable) flushTable();
      text(m[6]);
    }
  }
  if (inlines.length) endPara();
  inTable = false;
  flushTable();
  return {
    blocks: blocks.length ? blocks : [{ t: "p", props: DEFAULT_PARA, inlines: [{ t: "text", text: "", style: DEFAULT_RUN }], bookmarks: [] }],
    finalSection: { ...DEFAULT_SECTION }, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings, fonts: new Set(fonts.values()), sourceFormat: "rtf",
    ...(meta.title ? { title: meta.title.trim() } : {}), ...(meta.author ? { author: meta.author.trim() } : {}),
  };
}
