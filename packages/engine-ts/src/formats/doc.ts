// Legacy Word 97-2003 binary (.doc) → Word model. Engine: $WORDCRAFT docbin (FIB, piece table, CHPX/PAPX FKPs).
// Reads text through the piece table, character formatting (bold, italic, underline, strike, size, colour),
// paragraph formatting (alignment, indents, spacing, headings), tables (cell/row marks), fields (result text,
// HYPERLINK targets). Pictures are reported as skipped. Password-protected files (XOR obfuscation, RC4, RC4
// CryptoAPI) are decrypted after the password is verified (Engine: $WORDCRAFT docbin::crypt, lib.rs read_encrypted).

import { CorruptDocumentError, NeedsPasswordError } from "@viewdocs/core";
import { decryptRanges, openRc4, openXor } from "../crypto/rc4.js";
import { metafileItems, parseMetafile } from "../image/metafile.js";
import { docPicture } from "./doc-pictures.js";
import type { CompoundFile } from "../package/cfb.js";
import { DEFAULT_PARA, DEFAULT_RUN, DEFAULT_SECTION, type Block, type Inline, type ParaProps, type RunStyle, type TableRow, type WordModel } from "../word/model.js";
import { decodeCp1252 } from "./decode-text.js";

/** Word's 16 legacy colour indexes (sprmCIco). */
const ICO = ["", "#000000", "#0000ff", "#00ffff", "#00ff00", "#ff00ff", "#ff0000", "#ffff00", "#ffffff", "#000080", "#008080", "#008000", "#800080", "#800000", "#808000", "#808080", "#c0c0c0"];

interface Range<T> { readonly from: number; readonly to: number; readonly v: T }
type Props = Readonly<Record<number, Uint8Array>>;

/** Parses a grpprl (list of SPRMs) into opcode → operand bytes. */
function sprms(b: Uint8Array, start: number, end: number): Record<number, Uint8Array> {
  // Property modifiers (SPRMs): opcode, then an operand whose size comes from the spra bits
  const out: Record<number, Uint8Array> = {};
  let p = start;
  while (p + 2 <= end) {
    const op = b[p]! | (b[p + 1]! << 8);
    // Operand size from the spra field (bits 13-15)
    const spra = op >> 13;
    let len = [1, 1, 2, 4, 2, 2, 0, 3][spra] ?? 0;
    p += 2;
    if (spra === 6) { len = b[p] ?? 0; p++; if (op === 0xd608) { len = (b[p] ?? 0) | ((b[p + 1] ?? 0) << 8); p += 1; } }
    if (p + len > end) break;
    out[op] = b.subarray(p, p + len);
    p += len;
  }
  return out;
}

/** Reads every formatted-property run from a PlcBte (bin table of FKP pages). */
function fkpRuns(word: Uint8Array, table: Uint8Array, fc: number, lcb: number, papx: boolean): Range<Props>[] {
  const out: Range<Props>[] = [];
  if (lcb < 8 || fc + lcb > table.length) return out;
  // PlcBte: n+1 FCs then n page numbers (4 bytes each)
  const n = (lcb - 4) / 8;
  const u32 = (o: number): number => ((table[o] ?? 0) | ((table[o + 1] ?? 0) << 8) | ((table[o + 2] ?? 0) << 16) | ((table[o + 3] ?? 0) << 24)) >>> 0;
  for (let i = 0; i < n && i < 100_000; i++) {
    const pn = u32(fc + (n + 1) * 4 + i * 4) & 0x3fffff;
    const page = pn * 512;
    if (page + 512 > word.length) continue;
    const fkp = word.subarray(page, page + 512);
    const crun = fkp[511] ?? 0;
    const fu32 = (o: number): number => ((fkp[o] ?? 0) | ((fkp[o + 1] ?? 0) << 8) | ((fkp[o + 2] ?? 0) << 16) | ((fkp[o + 3] ?? 0) << 24)) >>> 0;
    for (let k = 0; k < crun; k++) {
      const from = fu32(k * 4), to = fu32((k + 1) * 4);
      // CHPX: one offset byte per run; PAPX: 13-byte BX entries (offset byte + PHE)
      const off = (fkp[(crun + 1) * 4 + k * (papx ? 13 : 1)] ?? 0) * 2;
      if (off === 0) { out.push({ from, to, v: {} }); continue; }
      if (papx) {
        // PapxInFkp: cb ≠ 0 → 2·cb−1 bytes follow; cb = 0 → the next byte cb' gives 2·cb' bytes
        const cb = fkp[off] ?? 0;
        const start = cb ? off + 1 : off + 2, size = cb ? cb * 2 - 1 : (fkp[off + 1] ?? 0) * 2;
        // PAPX starts with the style index (istd), then the grpprl
        const v = sprms(fkp, start + 2, Math.min(511, start + size));
        v[-1] = fkp.subarray(start, start + 2);
        out.push({ from, to, v });
      } else {
        const cb = fkp[off] ?? 0;
        out.push({ from, to, v: sprms(fkp, off + 1, Math.min(511, off + 1 + cb)) });
      }
    }
  }
  return out;
}

/** The run containing a file character position. */
function findRun(runs: readonly Range<Props>[], fc: number): Props {
  // Binary search over runs sorted by start
  let lo = 0, hi = runs.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1, r = runs[mid]!;
    if (fc < r.from) hi = mid - 1; else if (fc >= r.to) lo = mid + 1; else return r.v;
  }
  return {};
}

/** Little-endian readers. */
const s16 = (b: Uint8Array | undefined): number => { const v = (b?.[0] ?? 0) | ((b?.[1] ?? 0) << 8); return v & 0x8000 ? v - 0x10000 : v; };
const u16 = (b: Uint8Array | undefined): number => (b?.[0] ?? 0) | ((b?.[1] ?? 0) << 8);

/** One style-sheet entry: kind (1 paragraph, 2 character), base style, name, and its paragraph/character sprms. */
interface RawStyle { readonly stk: number; readonly base: number; readonly name: string; readonly papx: Props; readonly chpx: Props }

/** Largest style sheet and the deepest base chain followed (a cycle or longer chain stops there). */
const MAX_STYLES = 4096, MAX_STYLE_DEPTH = 16;

/**
 * The style sheet (STSH): STSHI, then one STD per style with its base (istdBase), name and UPXs (paragraph
 * GrpPrlAndIstd, character grpprl). Empty slots keep the istd numbering aligned. Engine: $WORDCRAFT docbin::stsh::parse.
 */
function readStyleSheet(table: Uint8Array, fc: number, lcb: number): RawStyle[] {
  const stsh = fc + lcb <= table.length ? table.subarray(fc, fc + lcb) : undefined;
  if (!stsh || stsh.length < 4) return [];
  const cbStshi = u16(stsh.subarray(0, 2)), stshi = stsh.subarray(2, 2 + cbStshi);
  if (stshi.length < 4) return [];
  // Style count and the size of each STD's fixed part (Word 97 = 10 bytes, later = 18)
  const cstd = Math.min(MAX_STYLES, u16(stshi.subarray(0, 2))), cbBase = u16(stshi.subarray(2, 4)) === 0x12 ? 18 : 10;
  const out: RawStyle[] = [];
  let at = 2 + cbStshi;
  const empty: RawStyle = { stk: 0, base: 0xfff, name: "", papx: {}, chpx: {} };
  for (let i = 0; i < cstd && at + 2 <= stsh.length; i++) {
    const cbStd = u16(stsh.subarray(at, at + 2)), std = stsh.subarray(at + 2, Math.min(stsh.length, at + 2 + cbStd));
    at += 2 + cbStd;
    if (cbStd === 0 || std.length < cbBase) { out.push(empty); continue; }
    // Fixed part: sti/flags, kind + base, UPX count + next style
    const stk = Math.max(1, (std[2] ?? 1) & 0x0f), base = u16(std.subarray(2, 4)) >> 4, cupx = (std[4] ?? 0) & 0x0f;
    let p = cbBase;
    // Name: length-prefixed UTF-16 with a terminating NUL
    const cch = Math.min(256, u16(std.subarray(p, p + 2)));
    let name = "";
    for (let k = 0; k < cch; k++) name += String.fromCharCode(u16(std.subarray(p + 2 + k * 2, p + 4 + k * 2)));
    p += 2 + cch * 2 + 2;
    // UPXs: each a length, the bytes, and a pad to an even offset
    const upx: Uint8Array[] = [];
    for (let k = 0; k < Math.min(3, cupx) && p + 2 <= std.length; k++) {
      const cb = u16(std.subarray(p, p + 2));
      upx.push(std.subarray(p + 2, Math.min(std.length, p + 2 + cb)));
      p += 2 + cb + (cb & 1);
    }
    // Paragraph styles: the first UPX is the paragraph grpprl after its istd, the second the character grpprl
    const papx = stk === 1 && upx[0] ? sprms(upx[0], 2, upx[0].length) : {};
    const chpx = stk === 1 && upx[1] ? sprms(upx[1], 0, upx[1].length) : stk === 2 && upx[0] ? sprms(upx[0], 0, upx[0].length) : {};
    out.push({ stk, base, name, papx, chpx });
  }
  return out;
}

/** Sprms of a style and its ancestors merged root first (the style's own sprms win). */
function styleProps(styles: readonly RawStyle[], istd: number, kind: "papx" | "chpx"): Props {
  const chain: number[] = [];
  for (let i = istd; i < styles.length && chain.length < MAX_STYLE_DEPTH && !chain.includes(i); i = styles[i]!.base) chain.unshift(i);
  return Object.assign({}, ...chain.map((i) => styles[i]![kind])) as Props;
}

/**
 * Font names from the font table (SttbfFfn): extended (UTF-16) or legacy entries, each an FFN whose name follows a
 * 39-byte header. Engine: $WORDCRAFT docbin::stsh::fonts.
 */
function readFonts(table: Uint8Array, fc: number, lcb: number): string[] {
  // The table slice must lie inside the Table stream
  const t = fc + lcb <= table.length ? table.subarray(fc, fc + lcb) : undefined;
  if (!t || t.length < 4) return [];
  // Extended tables start with 0xFFFF and count UTF-16 names; legacy ones count bytes
  const extended = u16(t.subarray(0, 2)) === 0xffff;
  const count = Math.min(1024, extended ? u16(t.subarray(2, 4)) : u16(t.subarray(0, 2)));
  const cbExtra = extended ? u16(t.subarray(4, 6)) : u16(t.subarray(2, 4));
  const out: string[] = [];
  let at = extended ? 6 : 4;
  for (let i = 0; i < count && at < t.length; i++) {
    // Extended entries count UTF-16 units; legacy entries bytes
    const cb = extended ? u16(t.subarray(at, at + 2)) * 2 : t[at] ?? 0, start = at + (extended ? 2 : 1);
    const ffn = t.subarray(start, Math.min(t.length, start + cb));
    let name = "";
    for (let k = 39; k + 1 < ffn.length && name.length < 64; k += 2) { const u = ffn[k]! | (ffn[k + 1]! << 8); if (!u) break; name += String.fromCharCode(u); }
    out.push(name);
    at = start + cb + cbExtra;
  }
  return out;
}

/** Character style from CHPX sprms; the font index resolves through the font table. */
function runStyle(p: Props, fonts: readonly string[] = []): RunStyle {
  // Toggle operands: odd values or 0x81 turn the property on
  const toggle = (op: number): boolean | undefined => (p[op] ? (p[op]![0] ?? 0) % 2 === 1 || p[op]![0] === 0x81 : undefined);
  let s: RunStyle = { ...DEFAULT_RUN, font: "Times New Roman", size: 12 };
  const b = toggle(0x0835), i = toggle(0x0836), st = toggle(0x0837), caps = toggle(0x083b);
  if (b !== undefined) s = { ...s, bold: b };
  if (i !== undefined) s = { ...s, italic: i };
  if (st !== undefined) s = { ...s, strike: st };
  if (caps !== undefined) s = { ...s, caps };
  if (p[0x2a3e]) s = { ...s, underline: (p[0x2a3e]![0] ?? 0) !== 0 };
  // Size in half-points; colour by index or RGB
  if (p[0x4a43]) { const hp = u16(p[0x4a43]); if (hp > 0 && hp < 4000) s = { ...s, size: hp / 2 }; }
  if (p[0x2a42]) { const c = ICO[p[0x2a42]![0] ?? 0]; if (c) s = { ...s, color: c }; }
  if (p[0x6870] && (p[0x6870]![3] ?? 0) === 0) s = { ...s, color: `#${[0, 1, 2].map((k) => (p[0x6870]![k] ?? 0).toString(16).padStart(2, "0")).join("")}` };
  if (p[0x2a48]) { const v = p[0x2a48]![0]; if (v === 1) s = { ...s, vert: "sup" }; else if (v === 2) s = { ...s, vert: "sub" }; }
  if (p[0x2a0c]) { const c = ICO[p[0x2a0c]![0] ?? 0]; if (c) s = { ...s, highlight: c }; }
  // Font: index into the font table (sprmCRgFtc0)
  const face = p[0x4a4f] ? fonts[u16(p[0x4a4f])] : undefined;
  if (face) s = { ...s, font: face };
  return s;
}

/** Paragraph properties from PAPX sprms; headings by style name ("heading N"), else built-in istd 1-9. */
function paraProps(p: Props, styleName = ""): ParaProps & { inTable: boolean; rowEnd: boolean } {
  // Justification, indents and spacing in twips, outline level from the style
  const jc = p[0x2461]?.[0] ?? p[0x2403]?.[0];
  const named = /^heading ([1-9])$/i.exec(styleName.trim());
  const istd = named ? Number(named[1]) : styleName ? 0 : u16(p[-1]);
  // Table flags mark cell-end and row-end paragraphs
  return {
    ...DEFAULT_PARA,
    align: jc === 1 ? "center" : jc === 2 ? "right" : jc === 3 ? "justify" : "left",
    left: s16(p[0x845e] ?? p[0x840f]) / 20, right: s16(p[0x845d] ?? p[0x840e]) / 20, firstLine: s16(p[0x8460] ?? p[0x8411]) / 20,
    before: u16(p[0xa413]) / 20, after: u16(p[0xa414]) / 20,
    ...(istd >= 1 && istd <= 9 ? { heading: istd, keepNext: true } : {}),
    inTable: (p[0x2416]?.[0] ?? 0) === 1, rowEnd: (p[0x2417]?.[0] ?? 0) === 1,
  };
}

/** Reads a .doc compound file. */
export function readDoc(cf: CompoundFile, password?: string): WordModel {
  // The WordDocument stream carries the FIB and the text
  const word0 = cf.stream("WordDocument");
  if (!word0 || word0.length < 0x200) throw new CorruptDocumentError("WordDocument stream");
  let word: Uint8Array = word0;
  const u32 = (o: number): number => ((word[o] ?? 0) | ((word[o + 1] ?? 0) << 8) | ((word[o + 2] ?? 0) << 16) | ((word[o + 3] ?? 0) << 24)) >>> 0;
  // 1. FIB: signature, encryption flag, table stream choice, text length, CLX and bin-table locations
  if (u16(word.subarray(0, 2)) !== 0xa5ec) throw new CorruptDocumentError("FIB signature");
  const flags = u16(word.subarray(0x0a, 0x0c));
  // Formatting and the piece table live in the 0Table or 1Table stream
  const table0 = cf.stream(flags & 0x0200 ? "1Table" : "0Table");
  if (!table0) throw new CorruptDocumentError("table stream");
  let table: Uint8Array = table0;
  // Encrypted (fEncrypted): verify the password (XOR verifier in lKey, or the RC4 header at the start of the Table
  // stream), then decrypt WordDocument past its first 68 plain bytes and the Table stream past its header
  const encrypted = (flags & 0x0100) !== 0;
  // The Data stream holds inline pictures (PICF structures)
  let data = cf.stream("Data");
  if (encrypted) {
    if (password === undefined) throw new NeedsPasswordError();
    const cipher = flags & 0x8000 ? openXor(u32(0x0e), password) : openRc4(table, 0, password);
    word = Uint8Array.from(word);
    table = Uint8Array.from(table);
    decryptRanges(word, cipher, 512, [[68, word.length]]);
    decryptRanges(table, cipher, 512, [[cipher.kind === "rc4" ? cipher.headerEnd : 0, table.length]]);
    if (data) { data = Uint8Array.from(data); decryptRanges(data, cipher, 512, [[0, data.length]]); }
  }
  const ccpText = u32(0x4c);
  const fcClx = u32(0x1a2), lcbClx = u32(0x1a6);
  const fcChpx = u32(0xfa), lcbChpx = u32(0xfe), fcPapx = u32(0x102), lcbPapx = u32(0x106);
  if (fcClx + lcbClx > table.length) throw new CorruptDocumentError("CLX");
  // 2. CLX: skip property modifiers (Prc), then the piece table (Pcdt)
  let p = fcClx;
  while (p < fcClx + lcbClx && table[p] === 0x01) p += 3 + u16(table.subarray(p + 1, p + 3));
  if (table[p] !== 0x02) throw new CorruptDocumentError("piece table");
  const lcb = ((table[p + 1] ?? 0) | ((table[p + 2] ?? 0) << 8) | ((table[p + 3] ?? 0) << 16) | ((table[p + 4] ?? 0) << 24)) >>> 0;
  const plc = p + 5, n = Math.floor((lcb - 4) / 12);
  const tu32 = (o: number): number => ((table[o] ?? 0) | ((table[o + 1] ?? 0) << 8) | ((table[o + 2] ?? 0) << 16) | ((table[o + 3] ?? 0) << 24)) >>> 0;
  const chpx = fkpRuns(word, table, fcChpx, lcbChpx, false).sort((a, b) => a.from - b.from);
  // Style sheet (FIB pair 1: fcStshf at 0xA2) and font table (pair 15: fcSttbfFfn at 0x112)
  const styles = readStyleSheet(table, u32(0xa2), u32(0xa6));
  const fonts = readFonts(table, u32(0x112), u32(0x116));
  const papx = fkpRuns(word, table, fcPapx, lcbPapx, true).sort((a, b) => a.from - b.from);
  // 3. Walk pieces: compressed pieces are cp1252 at fc/2, others UTF-16LE at fc; keep each char's FC for formatting
  const chars: { ch: string; fc: number }[] = [];
  // Each piece maps a character range to file offsets, 8-bit (compressed) or UTF-16
  for (let i = 0; i < n && chars.length < ccpText; i++) {
    const cp0 = tu32(plc + i * 4), cp1 = tu32(plc + (i + 1) * 4);
    const fcRaw = tu32(plc + (n + 1) * 4 + i * 8 + 2);
    const compressed = (fcRaw & 0x40000000) !== 0;
    const fc = compressed ? (fcRaw & 0x3fffffff) / 2 : fcRaw;
    for (let k = 0; k < cp1 - cp0 && chars.length < ccpText && chars.length < 50_000_000; k++) {
      const at = compressed ? fc + k : fc + k * 2;
      if (at + (compressed ? 1 : 2) > word.length) break;
      const ch = compressed ? decodeCp1252(word.subarray(at, at + 1)) : String.fromCharCode(word[at]! | (word[at + 1]! << 8));
      chars.push({ ch, fc: at });
    }
  }
  // 4. Build paragraphs: \r ends a paragraph, \x07 ends a cell (or a row with the TTP flag)
  const blocks: Block[] = [];
  const warnings = new Map<string, number>();
  let inl: Inline[] = [], rowCells: Block[][] = [], cell: Block[] = [], rows: TableRow[] = [];
  const field: { stage: "instr" | "result"; instr: string; link?: string }[] = [];
  const flushTable = (): void => { if (rows.length) { const cols = Math.max(1, ...rows.map((r) => r.cells.length)); blocks.push({ t: "tbl", grid: Array(cols).fill(468 / cols), rows, borders: true, indent: 0 }); rows = []; } };
  let curStyle: RunStyle | undefined, curFc = -1, curIstd = -1;
  // Families the text actually uses (for the substituted-fonts report)
  const usedFonts = new Set<string>(["Times New Roman"]);
  // Walk characters: field marks, paragraph and cell marks, special characters, then text
  for (const { ch, fc } of chars) {
    const code = ch.charCodeAt(0);
    // Field characters: 0x13 begin, 0x14 separate, 0x15 end; instructions are hidden, HYPERLINK becomes a link
    if (code === 0x13) { field.push({ stage: "instr", instr: "" }); continue; }
    if (code === 0x14) { const f = field[field.length - 1]; if (f) { f.stage = "result"; const m = /HYPERLINK\s+"([^"]+)"/i.exec(f.instr); if (m) f.link = m[1]!; } continue; }
    if (code === 0x15) { field.pop(); continue; }
    const top = field[field.length - 1];
    if (top?.stage === "instr") { top.instr += ch; continue; }
    // Paragraph or cell mark: close the paragraph, inside a table when the paragraph says so
    if (code === 0x0d || code === 0x07) {
      // Paragraph style chain first, then the paragraph's own properties
      const own = findRun(papx, fc), istd = u16(own[-1]);
      const pp = paraProps({ ...styleProps(styles, istd, "papx"), ...own }, styles[istd]?.name ?? "");
      const props: ParaProps = { ...pp };
      const para: Block = { t: "p", props, inlines: inl.length ? inl : [{ t: "text", text: "", style: curStyle ?? DEFAULT_RUN }], bookmarks: [] };
      inl = [];
      if (pp.inTable && code === 0x07 && pp.rowEnd) { rows.push({ header: false, cantSplit: false, cells: rowCells.map((b) => ({ span: 1, blocks: b, borders: true })) }); rowCells = []; continue; }
      if (pp.inTable) { cell.push(para); if (code === 0x07) { rowCells.push(cell); cell = []; } continue; }
      flushTable();
      blocks.push(para);
      continue;
    }
    if (code === 0x01) {
      // Inline picture: sprmCPicLocation points at its PICF in the Data stream; metafiles become vector objects
      const loc = findRun(chpx, fc)[0x6a03], fcPic = loc ? ((loc[0] ?? 0) | ((loc[1] ?? 0) << 8) | ((loc[2] ?? 0) << 16) | ((loc[3] ?? 0) << 24)) >>> 0 : undefined;
      const pic = data && fcPic !== undefined ? docPicture(data, fcPic) : undefined;
      const meta = pic && (pic.mime === "image/x-emf" || pic.mime === "image/x-wmf") ? parseMetafile(pic.bytes) : undefined;
      if (pic && meta) { const { w, h } = pic; inl.push({ t: "vector", w, h, draw: () => ({ items: metafileItems(meta, { x: 0, y: 0, w, h }) }) }); }
      else if (pic && !meta && pic.mime !== "image/x-emf" && pic.mime !== "image/x-wmf") inl.push({ t: "image", w: pic.w, h: pic.h, mime: pic.mime, bytes: pic.bytes, ...(pic.crop ? { crop: pic.crop } : {}) });
      else warnings.set("image-skipped", (warnings.get("image-skipped") ?? 0) + 1);
      continue;
    }
    // Floating drawn objects (0x08) live in the OfficeArt drawing of the Table stream: not drawn yet
    if (code === 0x08) { warnings.set("image-skipped", (warnings.get("image-skipped") ?? 0) + 1); continue; }
    // Character formatting changes only at run boundaries: reuse the style object while the run is the same
    // Character formatting changes only at run boundaries
    // Character formatting: the paragraph style's, a character style's, then the run's own (recomputed per run)
    const paraIstd = u16(findRun(papx, fc)[-1]);
    if (!curStyle || fc < curFc || paraIstd !== curIstd || !sameRun(chpx, curFc, fc)) {
      const own = findRun(chpx, fc), cstd = own[0x4a30] ? u16(own[0x4a30]) : undefined;
      curStyle = runStyle({ ...styleProps(styles, paraIstd, "chpx"), ...(cstd !== undefined ? styleProps(styles, cstd, "chpx") : {}), ...own }, fonts);
      curIstd = paraIstd;
      usedFonts.add(curStyle.font);
    }
    curFc = fc;
    if (code === 0x0b) { inl.push({ t: "br", kind: "line", style: curStyle }); continue; }
    if (code === 0x0c) { inl.push({ t: "br", kind: "page", style: curStyle }); continue; }
    if (code === 0x09) { inl.push({ t: "tab", style: curStyle }); continue; }
    if (code < 0x20) continue;
    const link = field.find((f) => f.link)?.link;
    const last = inl[inl.length - 1];
    if (last && last.t === "text" && last.style === curStyle && last.link === link) inl[inl.length - 1] = { ...last, text: last.text + ch };
    else inl.push(link ? { t: "text", text: ch, style: curStyle, link } : { t: "text", text: ch, style: curStyle });
  }
  flushTable();
  // Text after the last paragraph mark still forms a paragraph (truncated or hand-made files)
  if (inl.length) blocks.push({ t: "p", props: { ...DEFAULT_PARA }, inlines: inl, bookmarks: [] });
  return { blocks: blocks.length ? blocks : [{ t: "p", props: DEFAULT_PARA, inlines: [{ t: "text", text: "", style: DEFAULT_RUN }], bookmarks: [] }], finalSection: { ...DEFAULT_SECTION }, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings, fonts: usedFonts, sourceFormat: "doc", ...(encrypted ? { encrypted } : {}) };
}

/** True when two file positions fall in the same CHPX run. */
function sameRun(runs: readonly Range<Props>[], a: number, b: number): boolean {
  return findRun(runs, a) === findRun(runs, b);
}
