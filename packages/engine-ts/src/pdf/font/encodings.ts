// Character encodings and glyph names (ISO 32000-2 Annex D, Adobe glyph naming): StandardEncoding, WinAnsi, MacRoman,
// the built-in encodings of Symbol and ZapfDingbats, glyph-name → Unicode, and the CFF standard strings.
// The tables are compact and cover Latin text, typographic punctuation, Greek and the common mathematical symbols;
// rarer names fall back to the `uniXXXX` / `uXXXX` forms. Engine: $PDFCRAFT fonts encodings.rs, hayro-interpret
// font/generated (glyph_names, standard, win_ansi, mac_roman: phf tables generated from the Adobe Glyph List).

/** ASCII glyph names for codes 0x20…0x7E, in order (code = Unicode). */
const ASCII_NAMES = ("space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash " +
  "zero one two three four five six seven eight nine colon semicolon less equal greater question at " +
  "A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore grave " +
  "a b c d e f g h i j k l m n o p q r s t u v w x y z braceleft bar braceright asciitilde").split(" ");

/** Latin-1 supplement glyph names for codes 0xA0…0xFF, in order (code = Unicode). */
const LATIN1_NAMES = ("space exclamdown cent sterling currency yen brokenbar section dieresis copyright ordfeminine guillemotleft logicalnot hyphen registered macron " +
  "degree plusminus twosuperior threesuperior acute mu paragraph periodcentered cedilla onesuperior ordmasculine guillemotright onequarter onehalf threequarters questiondown " +
  "Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute Ecircumflex Edieresis Igrave Iacute Icircumflex Idieresis " +
  "Eth Ntilde Ograve Oacute Ocircumflex Otilde Odieresis multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls " +
  "agrave aacute acircumflex atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex idieresis " +
  "eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash ugrave uacute ucircumflex udieresis yacute thorn ydieresis").split(" ");

/** Names outside ASCII and Latin-1 with their Unicode values. */
const EXTRA: readonly (readonly [string, number])[] = [
  ["bullet", 0x2022], ["endash", 0x2013], ["emdash", 0x2014], ["quotedblleft", 0x201c], ["quotedblright", 0x201d], ["quoteleft", 0x2018],
  ["quoteright", 0x2019], ["quotesinglbase", 0x201a], ["quotedblbase", 0x201e], ["dagger", 0x2020], ["daggerdbl", 0x2021], ["ellipsis", 0x2026],
  ["perthousand", 0x2030], ["guilsinglleft", 0x2039], ["guilsinglright", 0x203a], ["fi", 0xfb01], ["fl", 0xfb02], ["ff", 0xfb00], ["ffi", 0xfb03],
  ["ffl", 0xfb04], ["florin", 0x192], ["circumflex", 0x2c6], ["tilde", 0x2dc], ["Scaron", 0x160], ["scaron", 0x161], ["Zcaron", 0x17d],
  ["zcaron", 0x17e], ["OE", 0x152], ["oe", 0x153], ["Ydieresis", 0x178], ["trademark", 0x2122], ["Euro", 0x20ac], ["fraction", 0x2044],
  ["dotlessi", 0x131], ["Lslash", 0x141], ["lslash", 0x142], ["breve", 0x2d8], ["caron", 0x2c7], ["dotaccent", 0x2d9], ["hungarumlaut", 0x2dd],
  ["ogonek", 0x2db], ["ring", 0x2da], ["minus", 0x2212], ["nbspace", 0xa0], ["sfthyphen", 0xad], ["middot", 0xb7], ["Delta", 0x2206],
  ["Omega", 0x2126], ["pi", 0x3c0], ["alpha", 0x3b1], ["beta", 0x3b2], ["gamma", 0x3b3], ["delta", 0x3b4], ["epsilon", 0x3b5], ["theta", 0x3b8],
  ["lambda", 0x3bb], ["sigma", 0x3c3], ["omega", 0x3c9], ["summation", 0x2211], ["product", 0x220f], ["radical", 0x221a], ["infinity", 0x221e],
  ["integral", 0x222b], ["approxequal", 0x2248], ["notequal", 0x2260], ["lessequal", 0x2264], ["greaterequal", 0x2265], ["partialdiff", 0x2202],
  ["lozenge", 0x25ca], ["apple", 0xf8ff], ["arrowleft", 0x2190], ["arrowup", 0x2191], ["arrowright", 0x2192], ["arrowdown", 0x2193],
  ["checkmark", 0x2713], ["Lcaron", 0x13d], ["lcaron", 0x13e], ["Cacute", 0x106], ["cacute", 0x107], ["Ccaron", 0x10c], ["ccaron", 0x10d],
  ["Dcaron", 0x10e], ["dcaron", 0x10f], ["Ecaron", 0x11a], ["ecaron", 0x11b], ["Nacute", 0x143], ["nacute", 0x144], ["Ncaron", 0x147],
  ["ncaron", 0x148], ["Rcaron", 0x158], ["rcaron", 0x159], ["Sacute", 0x15a], ["sacute", 0x15b], ["Tcaron", 0x164], ["tcaron", 0x165],
  ["Uring", 0x16e], ["uring", 0x16f], ["Zacute", 0x179], ["zacute", 0x17a], ["Zdotaccent", 0x17b], ["zdotaccent", 0x17c], ["Aogonek", 0x104],
  ["aogonek", 0x105], ["Eogonek", 0x118], ["eogonek", 0x119], ["Gbreve", 0x11e], ["gbreve", 0x11f], ["Idotaccent", 0x130], ["Scedilla", 0x15e],
  ["scedilla", 0x15f], ["Amacron", 0x100], ["amacron", 0x101], ["Abreve", 0x102], ["abreve", 0x103],
];

/** Glyph name → Unicode code point. */
const NAME_TO_UNICODE: ReadonlyMap<string, number> = ((): Map<string, number> => {
  const m = new Map<string, number>();
  // ASCII names are their own code points; Latin-1 starts at 0xA0; the rest come from the explicit list
  // ASCII names are their own code points; Latin-1 starts at 0xA0; the explicit list covers the rest
  ASCII_NAMES.forEach((n, i) => m.set(n, 0x20 + i));
  LATIN1_NAMES.forEach((n, i) => { if (!m.has(n)) m.set(n, 0xa0 + i); });
  for (const [n, u] of EXTRA) if (!m.has(n)) m.set(n, u);
  return m;
})();

/** Unicode code point → the preferred glyph name (the first one registered, so ASCII wins). */
const UNICODE_TO_NAME: ReadonlyMap<number, string> = ((): Map<number, string> => {
  const m = new Map<number, string>();
  // Registered in priority order: ASCII, then Latin-1, then the extras
  // Registered in priority order: ASCII, then Latin-1, then the extras, so the first name for a code point wins
  ASCII_NAMES.forEach((n, i) => m.set(0x20 + i, n));
  LATIN1_NAMES.forEach((n, i) => { if (!m.has(0xa0 + i)) m.set(0xa0 + i, n); });
  for (const [n, u] of EXTRA) if (!m.has(u)) m.set(u, n);
  return m;
})();

/** Unicode text of a glyph name (Adobe glyph naming): table, `uniXXXX…`, `uXXXX…`, ligature parts `f_i`, suffixes `.alt`. */
export function glyphNameToUnicode(name: string): string | undefined {
  // Strip a variant suffix ("a.sc" → "a") and split ligature components ("f_i")
  const base = name.includes(".") && !name.startsWith(".") ? name.slice(0, name.indexOf(".")) : name;
  if (base.includes("_")) {
    const parts = base.split("_").map((p) => glyphNameToUnicode(p));
    return parts.every((p) => p !== undefined) ? parts.join("") : undefined;
  }
  // Table names first; then the uniXXXX and uXXXX forms of the Adobe glyph naming rules
  const known = NAME_TO_UNICODE.get(base);
  if (known !== undefined) return String.fromCodePoint(known);
  // uniXXXX (one or more groups of four hex digits) and uXXXX…uXXXXXX
  const uni = /^uni((?:[0-9A-F]{4})+)$/.exec(base);
  if (uni) {
    let out = "";
    for (let i = 0; i < uni[1]!.length; i += 4) out += String.fromCodePoint(parseInt(uni[1]!.slice(i, i + 4), 16));
    return out;
  }
  const u = /^u([0-9A-F]{4,6})$/.exec(base);
  if (u) { const cp = parseInt(u[1]!, 16); return cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff) ? String.fromCodePoint(cp) : undefined; }
  return undefined;
}

/** The glyph name for a Unicode code point (`uniXXXX` when the table has none). */
export function unicodeToGlyphName(cp: number): string {
  return UNICODE_TO_NAME.get(cp) ?? "uni" + cp.toString(16).toUpperCase().padStart(4, "0");
}

/** An encoding: character code (0..255) → glyph name, `undefined` for unmapped codes. */
export type Encoding = readonly (string | undefined)[];

/** StandardEncoding (Annex D.2): the Type 1 built-in default. */
export const STANDARD_ENCODING: Encoding = ((): Encoding => {
  const e: (string | undefined)[] = new Array<string | undefined>(256).fill(undefined);
  ASCII_NAMES.forEach((n, i) => { e[0x20 + i] = n; });
  // Quotes differ from ASCII: 0x27 is quoteright and 0x60 is quoteleft
  e[0x27] = "quoteright"; e[0x60] = "quoteleft";
  // Only the upper-half codes that StandardEncoding defines; every other code stays unmapped
  const sparse: Record<number, string> = {
    161: "exclamdown", 162: "cent", 163: "sterling", 164: "fraction", 165: "yen", 166: "florin", 167: "section", 168: "currency", 169: "quotesingle",
    170: "quotedblleft", 171: "guillemotleft", 172: "guilsinglleft", 173: "guilsinglright", 174: "fi", 175: "fl", 177: "endash", 178: "dagger",
    179: "daggerdbl", 180: "periodcentered", 182: "paragraph", 183: "bullet", 184: "quotesinglbase", 185: "quotedblbase", 186: "quotedblright",
    187: "guillemotright", 188: "ellipsis", 189: "perthousand", 191: "questiondown", 193: "grave", 194: "acute", 195: "circumflex", 196: "tilde",
    197: "macron", 198: "breve", 199: "dotaccent", 200: "dieresis", 202: "ring", 203: "cedilla", 205: "hungarumlaut", 206: "ogonek", 207: "caron",
    208: "emdash", 225: "AE", 227: "ordfeminine", 232: "Lslash", 233: "Oslash", 234: "OE", 235: "ordmasculine", 241: "ae", 245: "dotlessi",
    248: "lslash", 249: "oslash", 250: "oe", 251: "germandbls",
  };
  for (const [k, v] of Object.entries(sparse)) e[Number(k)] = v;
  return e;
})();

/** WinAnsiEncoding (Windows code page 1252 as PDF defines it). */
export const WIN_ANSI_ENCODING: Encoding = ((): Encoding => {
  const e: (string | undefined)[] = new Array<string | undefined>(256).fill(undefined);
  // ASCII codes carry the ASCII glyph names
  ASCII_NAMES.forEach((n, i) => { e[0x20 + i] = n; });
  // 0x80..0x9F: typographic punctuation; undefined slots show a bullet as Acrobat does
  // Codes 0x80 to 0x9F hold typographic punctuation; undefined slots show a bullet, as Acrobat does
  const high = ["Euro", "bullet", "quotesinglbase", "florin", "quotedblbase", "ellipsis", "dagger", "daggerdbl", "circumflex", "perthousand", "Scaron",
    "guilsinglleft", "OE", "bullet", "Zcaron", "bullet", "bullet", "quoteleft", "quoteright", "quotedblleft", "quotedblright", "bullet", "endash",
    "emdash", "tilde", "trademark", "scaron", "guilsinglright", "oe", "bullet", "zcaron", "Ydieresis"];
  high.forEach((n, i) => { e[0x80 + i] = n; });
  e[0x7f] = "bullet";
  LATIN1_NAMES.forEach((n, i) => { e[0xa0 + i] = n; });
  return e;
})();

/** Mac OS Roman, codes 0x80…0xFF as Unicode (0xF8FF is the Apple logo). */
const MAC_ROMAN_HIGH = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»… ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

/** MacRomanEncoding. */
export const MAC_ROMAN_ENCODING: Encoding = ((): Encoding => {
  const e: (string | undefined)[] = new Array<string | undefined>(256).fill(undefined);
  ASCII_NAMES.forEach((n, i) => { e[0x20 + i] = n; });
  // The high half is listed as Unicode; names come from the reverse table
  // The high half is listed as Unicode; glyph names come from the reverse table
  const chars = Array.from(MAC_ROMAN_HIGH);
  chars.forEach((ch, i) => { if (i < 128) e[0x80 + i] = unicodeToGlyphName(ch.codePointAt(0)!); });
  return e;
})();

/** The built-in Symbol encoding of the standard font (code → Unicode), used when Symbol is not embedded. */
const SYMBOL_UNICODE: Readonly<Record<number, number>> = ((): Record<number, number> => {
  const m: Record<number, number> = {};
  // 0x20..0x7E: Greek letters, mathematical operators and ASCII punctuation, as the Adobe Symbol font lays them out
  const low = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
  Array.from(low).forEach((ch, i) => { m[0x20 + i] = ch.codePointAt(0)!; });
  // 0xA0..0xF5: symbols, arrows, set theory, big operators
  const high = "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵" +
    "ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓" +
    "◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ 〉∫⌠⎮⌡";
  Array.from(high).forEach((ch, i) => { m[0xa0 + i] = ch.codePointAt(0)!; });
  return m;
})();

/** The built-in ZapfDingbats encoding (code → Unicode in the Dingbats block). */
const DINGBATS_UNICODE: Readonly<Record<number, number>> = ((): Record<number, number> => {
  const m: Record<number, number> = {};
  // Mostly sequential from U+2701 at 0x21, with a few codes pointing at the older block
  for (let c = 0x21; c <= 0x7e; c++) m[c] = 0x2701 + (c - 0x21);
  Object.assign(m, { 0x25: 0x260e, 0x2a: 0x261b, 0x2b: 0x261e, 0x6c: 0x25cf, 0x6e: 0x25a0, 0x73: 0x25b2, 0x74: 0x25bc, 0x75: 0x25c6, 0x77: 0x25d7 });
  // 0xA1..0xFE continue with the arrows and numbered circles
  for (let c = 0xa1; c <= 0xef; c++) m[c] = 0x2761 + (c - 0xa1);
  return m;
})();

/** Unicode for a code of a non-embedded Symbol font. */
export function symbolUnicode(code: number): number | undefined {
  return SYMBOL_UNICODE[code];
}

/** Unicode for a code of a non-embedded ZapfDingbats font. */
export function dingbatsUnicode(code: number): number | undefined {
  return DINGBATS_UNICODE[code];
}

/** The base encoding named by `/Encoding` (or `/BaseEncoding`): WinAnsi, MacRoman or Standard; undefined for other names. */
export function baseEncodingByName(name: string): Encoding | undefined {
  switch (name) {
    // Only the three named base encodings are carried; Mac Expert and others are not
    case "WinAnsiEncoding": return WIN_ANSI_ENCODING;
    case "MacRomanEncoding": return MAC_ROMAN_ENCODING;
    case "StandardEncoding": return STANDARD_ENCODING;
    default: return undefined;
  }
}

/** CFF standard strings 0…228 (the ISOAdobe character set); higher SIDs belong to Expert sets and are not listed. */
export const CFF_STANDARD_STRINGS: readonly string[] = ((): string[] => {
  const s: string[] = [".notdef"];
  // SIDs 1..95 are the ASCII names but with quoteright/quoteleft where ASCII has quotesingle/grave
  ASCII_NAMES.forEach((n) => s.push(n === "quotesingle" ? "quoteright" : n === "grave" ? "quoteleft" : n));
  // SIDs 96..228
  const rest = ("exclamdown cent sterling fraction yen florin section currency quotesingle quotedblleft guillemotleft guilsinglleft guilsinglright fi fl endash dagger " +
    "daggerdbl periodcentered paragraph bullet quotesinglbase quotedblbase quotedblright guillemotright ellipsis perthousand questiondown grave acute circumflex tilde " +
    "macron breve dotaccent dieresis ring cedilla hungarumlaut ogonek caron emdash AE ordfeminine Lslash Oslash OE ordmasculine ae dotlessi lslash oslash oe germandbls " +
    "onesuperior logicalnot mu trademark Eth onehalf plusminus Thorn onequarter divide brokenbar degree thorn threequarters twosuperior registered minus eth multiply " +
    "threesuperior copyright Aacute Acircumflex Adieresis Agrave Aring Atilde Ccedilla Eacute Ecircumflex Edieresis Egrave Iacute Icircumflex Idieresis Igrave Ntilde " +
    "Oacute Ocircumflex Odieresis Ograve Otilde Scaron Uacute Ucircumflex Udieresis Ugrave Yacute Ydieresis Zcaron aacute acircumflex adieresis agrave aring atilde " +
    "ccedilla eacute ecircumflex edieresis egrave iacute icircumflex idieresis igrave ntilde oacute ocircumflex odieresis ograve otilde scaron uacute ucircumflex " +
    "udieresis ugrave yacute ydieresis zcaron").split(" ");
  for (const n of rest) s.push(n);
  return s;
})();
