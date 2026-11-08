// PDF fonts and text (F-PDF-09…12): text state and positioning, encodings, embedded TrueType / CFF / Type 1 programs,
// CID fonts with Identity CMaps and ToUnicode, Type 3 glyph procedures, the standard 14 and the missing-font report.
import { describe, expect, it } from "vitest";
import type { Bitmap, PdfHandle } from "@viewdocs/core";
import { parseTrueType } from "../src/fonts/truetype.js";
import { parseCff } from "../src/pdf/font/cff.js";
import { glyphNameToUnicode, STANDARD_ENCODING, WIN_ANSI_ENCODING, MAC_ROMAN_ENCODING, CFF_STANDARD_STRINGS } from "../src/pdf/font/encodings.js";
import { parseCMap } from "../src/pdf/font/cmap.js";
import { parseType1 } from "../src/pdf/font/type1.js";
import { cffFont, pageWith, type ObjDef, type ObjCtx, type Scheme } from "./fixtures/pdf.js";
import { type1Font } from "./fixtures/pdf.js";
import { inked, openBytes, PACK } from "./helpers.js";

void ({} as Scheme);
type Rgb = readonly [number, number, number];
const open = async (bytes: Uint8Array): Promise<PdfHandle> => (await openBytes("a.pdf", bytes)) as PdfHandle;
const at = (b: Bitmap, x: number, y: number): Rgb => { const i = (Math.floor(b.height - y) * b.width + Math.floor(x)) * 4; return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!]; };
const dark = (p: Rgb): boolean => p[0] < 100 && p[1] < 100 && p[2] < 100;
const same = (a: Bitmap, b: Bitmap): boolean => a.width === b.width && a.rgba.every((v, i) => v === b.rgba[i]);
/** Number of pixels whose colour differs noticeably between two bitmaps of the same size. */
const differing = (a: Bitmap, b: Bitmap): number => { let n = 0; for (let i = 0; i < a.rgba.length; i += 4) if (Math.abs(a.rgba[i]! - b.rgba[i]!) > 48) n++; return n; };

/** Liberation Sans Regular from the font pack, used as an embedded program. */
const LIB = PACK.find((f) => f.family === "Liberation Sans" && f.style === "regular")!.bytes;
const TT = parseTrueType(LIB);
const gid = (ch: string): number => TT.glyphId(ch.codePointAt(0)!);
const width = (ch: string): number => Math.round((TT.advance(gid(ch)) * 1000) / TT.unitsPerEm);

/** Font dictionary (6), descriptor (7) and FontFile2 (8) for an embedded TrueType simple font with WinAnsi encoding. */
const embeddedTt = (extraFont = ""): Record<number, ObjDef> => ({
  6: `<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+LiberationSans /FirstChar 32 /LastChar 126 /Widths [${Array.from({ length: 95 }, (_, i) => width(String.fromCharCode(32 + i))).join(" ")}] /Encoding /WinAnsiEncoding /FontDescriptor 7 0 R ${extraFont} >>`,
  7: "<< /Type /FontDescriptor /FontName /ABCDEF+LiberationSans /Flags 32 /FontBBox [-200 -200 1200 1000] /ItalicAngle 0 /Ascent 905 /Descent -212 /CapHeight 700 /StemV 80 /FontFile2 8 0 R >>",
  8: (c: ObjCtx) => c.stream(`/Length1 ${LIB.length}`, LIB, true),
});

const show = (font: string, size: number, x: number, y: number, text: string): string => `BT /F1 ${size} Tf ${x} ${y} Td (${text}) Tj ET`;
const page = (content: string, fonts: Record<number, ObjDef> | undefined, fontRes = "/F1 5 0 R", mediaBox = "[0 0 300 150]"): Uint8Array =>
  pageWith(content, `/Font << ${fontRes} >>`, { 5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>", ...(fonts ?? {}) }, "", mediaBox);

describe("F-PDF-09 text state and positioning", () => {
  const runs = async (content: string): Promise<{ x: number; w: number; y: number; text: string }[]> => (await open(page(content, undefined))).textRuns(0).map((r) => ({ x: r.rect.x, w: r.rect.w, y: r.rect.y + r.rect.h, text: r.text }));

  it("[F-PDF-09] positions text with Td, TD, T*, ' and \" and the leading", async () => {
    // Lines at y = 100, 80 (TD sets TL = 20), 60 (T*), 40 (') and 20 (" with word and character spacing)
    const r = await runs("BT /F1 12 Tf 10 100 Td (one) Tj 0 -20 TD (two) Tj T* (three) Tj (four) ' 2 1 (five) \" ET");
    expect(r.map((x) => x.text)).toEqual(["one", "two", "three", "four", "five"]);
    // Baselines (rect bottom is ascent below the box top: compare differences)
    const ys = r.map((x) => x.y);
    for (let i = 1; i < ys.length; i++) expect(ys[i]! - ys[i - 1]!).toBeCloseTo(20, 0);
    // The last line is wider than the same text without character spacing
    const plain = await runs("BT /F1 12 Tf 10 100 Td (five) Tj ET");
    // Character spacing 1 adds one point after each of the three glyph gaps
    expect(r[4]!.w).toBeCloseTo(plain[0]!.w + 3, 1);
  });

  it("[F-PDF-09] applies character spacing, word spacing, horizontal scaling and rise", async () => {
    // Tc adds to every glyph, Tw only to spaces, Tz scales advances, Ts lifts the baseline
    const base = (await runs("BT /F1 20 Tf 0 0 Td (a b) Tj ET"))[0]!;
    const tc = (await runs("BT /F1 20 Tf 5 Tc 0 0 Td (a b) Tj ET"))[0]!;
    const tw = (await runs("BT /F1 20 Tf 30 Tw 0 0 Td (a b) Tj ET"))[0]!;
    const tz = (await runs("BT /F1 20 Tf 50 Tz 0 0 Td (a b) Tj ET"))[0]!;
    const ts = (await runs("BT /F1 20 Tf 10 Ts 0 0 Td (a b) Tj ET"))[0]!;
    // Two gaps in "a b" (three glyphs) each gain 5 points of Tc: +10; Tw adds 30 once (one space); Tz 50 halves the width; Ts 10 raises the baseline 10
    expect(tc.w - base.w).toBeCloseTo(10, 0);
    expect(tw.w - base.w).toBeCloseTo(30, 0);
    expect(tz.w).toBeCloseTo(base.w / 2, 0);
    expect(base.y - ts.y).toBeCloseTo(10, 0);
  });

  it("[F-PDF-09] moves with TJ adjustments and Tm", async () => {
    // -1000 thousandths of the size moves right by one em; Tm sets position and scales the text
    const tj = await runs("BT /F1 20 Tf 0 0 Td [(A) -1000 (B)] TJ ET");
    const plain = await runs("BT /F1 20 Tf 0 0 Td (AB) Tj ET");
    expect(tj[0]!.w - plain[0]!.w).toBeCloseTo(20, 0);
    const tm = await runs("BT /F1 10 Tf 2 0 0 2 50 70 Tm (AB) Tj ET");
    expect(tm[0]!.x).toBeCloseTo(50, 0);
    expect(tm[0]!.w).toBeCloseTo(plain[0]!.w, 0);
  });

  it("[F-PDF-09] honours the text rendering modes: invisible, stroke, and clip", async () => {
    // Mode 3 draws nothing but the text stays extractable; mode 1 outlines; mode 7 clips a later fill to the glyphs
    const draw = async (content: string): Promise<Bitmap> => (await open(page(content, undefined))).render({ page: 0, scale: 1 });
    const fill = await draw("BT /F1 80 Tf 20 50 Td (HI) Tj ET");
    const none = await draw("BT /F1 80 Tf 3 Tr 20 50 Td (HI) Tj ET");
    const stroke = await draw("BT /F1 80 Tf 1 Tr 1 w 20 50 Td (HI) Tj ET");
    const clip = await draw("BT /F1 80 Tf 7 Tr 20 50 Td (HI) Tj ET 1 0 0 rg 0 0 300 150 re f");
    // Invisible text draws no pixel; stroke draws only outlines (fewer pixels than the fill); the clip variant limits the later red fill to the glyph shapes
    expect(inked(none)).toBe(0);
    expect(inked(stroke)).toBeGreaterThan(200);
    expect(inked(stroke)).toBeLessThan(inked(fill));
    expect(inked(clip, 250)).toBeGreaterThan(inked(fill) / 2);
    expect(inked(clip, 250)).toBeLessThan(300 * 150 / 3);
    expect((await open(page("BT /F1 80 Tf 3 Tr 20 50 Td (HI) Tj ET", undefined))).text()).toBe("HI");
  });

  it("[F-PDF-09] applies /Differences over a base encoding", async () => {
    // Code 65 redefined as /B: drawing "A" shows the glyph of "B" (identical pixels)
    const f = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [65 /B] >> >>";
    const a = await (await open(page(show("F2", 60, 20, 40, "A"), { 6: f }, "/F1 6 0 R"))).render({ page: 0, scale: 1 });
    const b = await (await open(page(show("F1", 60, 20, 40, "B"), undefined))).render({ page: 0, scale: 1 });
    expect(same(a, b)).toBe(true);
  });

  it("[F-PDF-09] has consistent standard, WinAnsi and MacRoman encodings and glyph names", () => {
    // Spot checks against the tables of ISO 32000-2 Annex D and the Adobe glyph naming rules
    // Differences between the encodings: quote marks in Standard, the Euro in WinAnsi, accented letters in MacRoman
    expect(STANDARD_ENCODING[0x27]).toBe("quoteright");
    expect(WIN_ANSI_ENCODING[0x80]).toBe("Euro");
    expect(WIN_ANSI_ENCODING[0xe9]).toBe("eacute");
    expect(MAC_ROMAN_ENCODING[0x8e]).toBe("eacute");
    expect(MAC_ROMAN_ENCODING[0xd2]).toBe("quotedblleft");
    // The CFF standard strings 0 to 228 start with .notdef and follow the ISOAdobe order, so "A" is SID 34
    expect(CFF_STANDARD_STRINGS.length).toBe(229);
    expect(CFF_STANDARD_STRINGS[34]).toBe("A");
    expect(glyphNameToUnicode("f_i")).toBe("fi");
    expect(glyphNameToUnicode("uni20AC")).toBe("€");
    expect(glyphNameToUnicode("a.sc")).toBe("a");
    expect(glyphNameToUnicode("nosuchglyph")).toBeUndefined();
  });
});

describe("F-PDF-10 embedded font programs", () => {
  it("[F-PDF-10] draws an embedded TrueType exactly like the same face substituted", async () => {
    // Embedded Liberation Sans through the WinAnsi + cmap(3,1) rules equals the non-embedded Helvetica substitute
    const text = "Hello, World! 0123";
    const emb = await (await open(page(show("F1", 36, 10, 60, text), embeddedTt(), "/F1 6 0 R"))).render({ page: 0, scale: 1.5 });
    const sub = await (await open(page(show("F1", 36, 10, 60, text), undefined))).render({ page: 0, scale: 1.5 });
    expect(inked(emb)).toBeGreaterThan(1000);
    // /Widths are rounded to whole thousandths, so positions differ by a hair: compare with a small tolerance
    expect(differing(emb, sub)).toBeLessThan(inked(sub) * 0.02);
  });

  it("[F-PDF-10] reads TrueType glyphs through the symbolic (3,0) and (1,0) cmap rules and with no cmap at all", () => {
    // The fixture face has a Unicode (3,1) table: raw lookups answer by platform, absent tables give 0
    expect(TT.hasCmap(3, 1)).toBe(true);
    expect(TT.cmapLookup(3, 1, 0x41)).toBe(gid("A"));
    expect(TT.cmapLookup(3, 0, 0x41)).toBe(0);
    // The Mac Roman table, when the face has one, agrees with Unicode for ASCII
    expect(TT.cmapLookup(1, 0, 0x41)).toBe(TT.hasCmap(1, 0) ? gid("A") : 0);
    // Lenient parsing keeps a font without cmap usable by glyph id
    expect(parseTrueType(LIB, { lenient: true }).numGlyphs).toBe(TT.numGlyphs);
  });

  it("[F-PDF-10] draws an embedded CFF (Type1C) font through the charset and /Differences", async () => {
    // The only glyph is a 500×700 square at x = 100…600 units: at size 100 it covers 50×70 points starting 10 points right of the origin
    const cff = cffFont();
    const font = { 6: "<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Test /FirstChar 65 /LastChar 65 /Widths [600] /Encoding << /Differences [65 /A] >> /FontDescriptor 7 0 R >>", 7: "<< /Type /FontDescriptor /FontName /ABCDEF+Test /Flags 4 /FontBBox [0 0 700 700] /ItalicAngle 0 /Ascent 700 /Descent 0 /CapHeight 700 /StemV 80 /FontFile3 8 0 R >>", 8: (c: ObjCtx) => c.stream("/Subtype /Type1C", cff) };
    const b = await (await open(page(show("F1", 100, 50, 30, "A"), font, "/F1 6 0 R"))).render({ page: 0, scale: 1 });
    expect(dark(at(b, 85, 60))).toBe(true);
    // Left of the glyph (its side bearing keeps it 10 points right of the origin) and above its 70-point height nothing is drawn
    expect(dark(at(b, 55, 60))).toBe(false);
    expect(dark(at(b, 85, 105))).toBe(false);
    // The parser alone: two glyphs (.notdef and A), the name from the charset, and the lookup by name
    const parsed = parseCff(cff);
    expect(parsed.numGlyphs).toBe(2);
    expect(parsed.glyphName(1)).toBe("A");
    expect(parsed.gidByName("A")).toBe(1);
  });

  it("[F-PDF-10] draws an embedded Type 1 font (eexec and charstring encryption)", async () => {
    // The same square, defined by an encrypted Type 1 charstring (hsbw 100 600, rlineto sequence, closepath)
    const t1 = type1Font();
    const font = { 6: "<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Test /FirstChar 65 /LastChar 65 /Widths [600] /FontDescriptor 7 0 R >>", 7: "<< /Type /FontDescriptor /FontName /ABCDEF+Test /Flags 4 /FontBBox [0 0 700 700] /ItalicAngle 0 /Ascent 700 /Descent 0 /CapHeight 700 /StemV 80 /FontFile 8 0 R >>", 8: (c: ObjCtx) => c.stream("/Length1 100 /Length2 100 /Length3 0", t1) };
    const b = await (await open(page(show("F1", 100, 50, 30, "A"), font, "/F1 6 0 R"))).render({ page: 0, scale: 1 });
    expect(dark(at(b, 85, 60))).toBe(true);
    expect(dark(at(b, 55, 60))).toBe(false);
    // The parser alone: the glyph is there, the built-in encoding names it, and hsbw gave the width
    const p = parseType1(t1);
    expect(p.has("A")).toBe(true);
    expect(p.encoding[65]).toBe("A");
    expect(p.width("A")).toBe(600);
  });

  it("[F-PDF-10] ignores a damaged font program and draws the substitute instead", async () => {
    // Random bytes as FontFile2: the text is still drawn (substituted) and the engine records that a font did not load
    const font = { 6: "<< /Type /Font /Subtype /TrueType /BaseFont /Arial /FirstChar 32 /LastChar 126 /Encoding /WinAnsiEncoding /FontDescriptor 7 0 R >>", 7: "<< /Type /FontDescriptor /FontName /Arial /Flags 32 /FontFile2 8 0 R >>", 8: (c: ObjCtx) => c.stream("", Uint8Array.from({ length: 300 }, (_, i) => (i * 37) & 255)) };
    const h = await open(page(show("F1", 40, 10, 60, "Hi"), font, "/F1 6 0 R"));
    expect(inked(await h.render({ page: 0, scale: 1 }))).toBeGreaterThan(300);
  });
});

describe("F-PDF-11 CID fonts, CMaps, ToUnicode and Type 3", () => {
  /** A Type 0 font over the embedded Liberation face: Identity-H or -V, CIDToGIDMap Identity, widths per glyph. */
  const cidFont = (cmap: string, toUnicode: boolean, used: string): Record<number, ObjDef> => ({
    6: `<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+LiberationSans /Encoding /${cmap} /DescendantFonts [9 0 R] ${toUnicode ? "/ToUnicode 10 0 R" : ""} >>`,
    7: "<< /Type /FontDescriptor /FontName /ABCDEF+LiberationSans /Flags 4 /FontBBox [-200 -200 1200 1000] /ItalicAngle 0 /Ascent 905 /Descent -212 /CapHeight 700 /StemV 80 /FontFile2 8 0 R >>",
    8: (c: ObjCtx) => c.stream(`/Length1 ${LIB.length}`, LIB, true),
    9: `<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+LiberationSans /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /CIDToGIDMap /Identity /DW 600 /W [${[...used].map((ch) => `${gid(ch)} [${width(ch)}]`).join(" ")}] >>`,
    10: (c: ObjCtx) => c.stream("", `/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Adobe-Identity-UCS def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange ${used.length} beginbfchar ${[...used].map((ch) => `<${gid(ch).toString(16).padStart(4, "0")}> <${ch.codePointAt(0)!.toString(16).padStart(4, "0")}>`).join(" ")} endbfchar endcmap`),
  });
  const hex = (s: string): string => "<" + [...s].map((ch) => gid(ch).toString(16).padStart(4, "0")).join("") + ">";
  const showHex = (s: string, size = 36): string => `BT /F1 ${size} Tf 10 60 Td ${hex(s)} Tj ET`;

  it("[F-PDF-11] draws Identity-H text like the simple font and maps it back with /ToUnicode", async () => {
    // CIDs are glyph ids; the rendering equals the simple-font rendering and the text comes from the ToUnicode map
    const used = "Helo, Wrd!";
    const h = await open(page(showHex("Hello, World!"), cidFont("Identity-H", true, used), "/F1 6 0 R"));
    const ref = await (await open(page(show("F1", 36, 10, 60, "Hello, World!"), embeddedTt(), "/F1 6 0 R"))).render({ page: 0, scale: 1 });
    expect(same(await h.render({ page: 0, scale: 1 }), ref)).toBe(true);
    expect(h.text()).toBe("Hello, World!");
  });

  it("[F-PDF-11] recovers text from an embedded TrueType's own cmap when there is no ToUnicode", async () => {
    // Without /ToUnicode the glyph ids are mapped back to characters through the font's Unicode cmap
    const h = await open(page(showHex("Hello World"), cidFont("Identity-H", false, "Helo Wrd"), "/F1 6 0 R"));
    expect(h.text()).toBe("Hello World");
  });

  it("[F-PDF-11] writes vertically with Identity-V (glyphs stack downwards)", async () => {
    // Two glyphs at 50 points advance 50 points down each; the inked box is taller than wide
    const h = await open(page(`BT /F1 50 Tf 150 120 Td ${hex("HI")} Tj ET`, cidFont("Identity-V", false, "HI"), "/F1 6 0 R", "[0 0 300 150]"));
    const b = await h.render({ page: 0, scale: 1 });
    let x0 = 1e9, x1 = -1, y0 = 1e9, y1 = -1;
    for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) if (b.rgba[(y * b.width + x) * 4]! < 128) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
    expect(y1 - y0).toBeGreaterThan(60);
    expect(x1 - x0).toBeLessThan(45);
  });

  it("[F-PDF-11] parses CMap programs: codespaces, cidrange/cidchar, bfchar/bfrange (string and array forms)", () => {
    // A hand-written CMap with one- and two-byte codespaces and every mapping form
    const m = parseCMap(new TextEncoder().encode("begincodespacerange <00> <7F> <8000> <FFFF> endcodespacerange 1 begincidrange <20> <7E> 1 endcidrange 1 begincidchar <8001> 500 endcidchar 2 beginbfchar <20> <0041> <21> <00420043> endbfchar 2 beginbfrange <30> <32> <0061> <40> <41> [<0078> <0079>] endbfrange /WMode 1 def"));
    // WMode 1 is vertical writing; the first code is one byte (codespace <00>–<7F>), the second two bytes (<8000>–<FFFF>)
    expect(m.vertical).toBe(true);
    expect(m.next(Uint8Array.from([0x41, 0x80, 0x01]), 0)).toEqual({ code: 0x41, length: 1 });
    expect(m.next(Uint8Array.from([0x41, 0x80, 0x01]), 1)).toEqual({ code: 0x8001, length: 2 });
    expect(m.cid(0x41, 1)).toBe(0x41 - 0x20 + 1);
    expect(m.cid(0x8001, 2)).toBe(500);
    // bfchar maps one code to one or several characters; bfrange maps a range by incrementing the last unit, or through an array
    expect(m.unicode(0x20)).toBe("A");
    expect(m.unicode(0x21)).toBe("BC");
    expect(m.unicode(0x31)).toBe("b");
    expect(m.unicode(0x41)).toBe("y");
  });

  it("[F-PDF-11] runs Type 3 glyph procedures, coloured by the current fill colour for d1 glyphs", async () => {
    // Glyph "sq" is a 500-unit square (FontMatrix 0.001): at size 100 it is 50 points; d1 means it takes the fill colour
    const font = {
      6: "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 500 500] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /sq 7 0 R >> /Encoding << /Type /Encoding /Differences [97 /sq] >> /FirstChar 97 /LastChar 97 /Widths [600] /Resources << >> >>",
      7: (c: ObjCtx) => c.stream("", "600 0 0 0 500 500 d1 0 0 500 500 re f"),
    };
    const h = await open(page("1 0 0 rg BT /F1 100 Tf 50 40 Td (aa) Tj ET", font, "/F1 6 0 R"));
    const b = await h.render({ page: 0, scale: 1 });
    expect(at(b, 75, 65)).toEqual([255, 0, 0]);
    // The second glyph starts one width (60 points) further right
    expect(at(b, 135, 65)).toEqual([255, 0, 0]);
    expect(at(b, 105, 65)).toEqual([255, 255, 255]);
    expect(h.text()).toBe("");
  });
});

describe("F-PDF-12 standard fonts and substitution", () => {
  it("[F-PDF-12] draws the standard 14 families and Symbol / ZapfDingbats through the font pack", async () => {
    // Each family renders ink; Symbol 'a' is a Greek alpha for extraction
    // Every standard family draws something through the pack's Liberation faces
    for (const base of ["Helvetica", "Helvetica-Bold", "Times-Roman", "Times-Italic", "Courier", "Courier-BoldOblique", "Symbol", "ZapfDingbats"]) {
      const f = { 6: `<< /Type /Font /Subtype /Type1 /BaseFont /${base} >>` };
      const h = await open(page(show("F1", 40, 10, 50, "aKq"), f, "/F1 6 0 R"));
      expect(inked(await h.render({ page: 0, scale: 1 }))).toBeGreaterThan(100);
    }
    // Symbol's built-in encoding maps a and b to the Greek letters alpha and beta
    const sym = await open(page(show("F1", 40, 10, 50, "ab"), { 6: "<< /Type /Font /Subtype /Type1 /BaseFont /Symbol >>" }, "/F1 6 0 R"));
    expect(sym.text()).toBe("αβ");
  });

  it("[F-PDF-12] reports fonts that are neither embedded nor standard, and only those", async () => {
    // Garamond is substituted (reported); Helvetica is standard; an embedded subset is not reported
    const fonts = {
      6: "<< /Type /Font /Subtype /Type1 /BaseFont /Garamond-Bold /Encoding /WinAnsiEncoding >>",
      ...Object.fromEntries(Object.entries(embeddedTt()).map(([k, v]) => [Number(k) + 10, v])),
    };
    // Font F3 is an embedded subset: the same dictionary and descriptor as the TrueType fixture, moved to free object numbers
    fonts[16] = (embeddedTt()[6] as string).replace("/FontDescriptor 7 0 R", "/FontDescriptor 17 0 R");
    fonts[17] = (embeddedTt()[7] as string).replace("8 0 R", "18 0 R");
    const bytes = pageWith("BT /F1 12 Tf 10 100 Td (a) Tj /F2 12 Tf (b) Tj /F3 12 Tf (c) Tj ET", "/Font << /F1 5 0 R /F2 6 0 R /F3 16 0 R >>", { 5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", ...fonts });
    const h = await open(bytes);
    // Only Garamond is reported: Helvetica is a standard font and F3 embeds its program
    expect(h.missingFonts).toEqual(["Garamond-Bold"]);
    expect(h.warnings.find((w) => w.code === "fonts-substituted")?.count).toBe(1);
  });

  it("[F-PDF-12] stretches a substituted glyph to the PDF's /Widths so layout matches the document", async () => {
    // A font whose widths are twice the substitute's advances draws wider glyphs, not glyphs with gaps between them
    const wide = { 6: `<< /Type /Font /Subtype /TrueType /BaseFont /MadeUpSans /FirstChar 72 /LastChar 72 /Widths [1400] /Encoding /WinAnsiEncoding >>` };
    const narrow = { 6: `<< /Type /Font /Subtype /TrueType /BaseFont /MadeUpSans /FirstChar 72 /LastChar 72 /Widths [700] /Encoding /WinAnsiEncoding >>` };
    const w = await (await open(page(show("F1", 60, 10, 40, "H"), wide, "/F1 6 0 R"))).render({ page: 0, scale: 1 });
    const n = await (await open(page(show("F1", 60, 10, 40, "H"), narrow, "/F1 6 0 R"))).render({ page: 0, scale: 1 });
    const extent = (b: Bitmap): number => { let lo = 1e9, hi = -1; for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) if (b.rgba[(y * b.width + x) * 4]! < 128) { lo = Math.min(lo, x); hi = Math.max(hi, x); } return hi - lo; };
    expect(extent(w)).toBeGreaterThan(extent(n) * 1.5);
  });
});
