// Records what `$SRC`'s small text helpers answer. Run from the `$SRC` checkout:
//   ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file> -- <units.json>
import { writeFileSync } from "node:fs";

const SRC = `${process.cwd()}/packages/engine-ts/src`;
const { formatNum } = await import(`${SRC}/word/numfmt.ts`);
const { symbolChar, mapSymbolText } = await import(`${SRC}/word/symbol-fonts.ts`);
const { decodeText } = await import(`${SRC}/formats/decode-text.ts`);
const { odfLength } = await import(`${SRC}/formats/odf-units.ts`);
const { Hyphenator } = await import(`${SRC}/word/hyphenate.ts`);

let seed = 0x7a57;
const int = (n: number): number => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
  return Math.floor((seed / 0x100000000) * n);
};
const many = <T>(n: number, make: (i: number) => T): T[] => Array.from({ length: n }, (_, i) => make(i));

const formats = ["decimal", "lowerLetter", "upperLetter", "lowerRoman", "upperRoman", "decimalZero", "none", "numberInDash", "chicago"];
const numbers = [-12, -1, 0, 1, 2, 4, 9, 14, 26, 27, 52, 53, 99, 400, 702, 703, 1999, 3999, 4000, 123456];
const nums = formats.flatMap((f) => numbers.map((n) => [n, f, formatNum(n, f)]));

const families = ["Symbol", "symbol (pcl6)", " Wingdings ", "WINGDINGS 2", "Wingdings 3", "Webdings", "Arial", ""];
const codes = [...many(0x120, (i) => i), ...many(0x110, (i) => 0xf000 + i), 0x2022, 0x1f600];
const symbols = families.map((f) => [f, codes.map((c) => symbolChar(f, c) ?? null)]);
const mapped = families.map((f) => [f, "a\u00adb• 1\uf0fc", mapSymbolText(f, "a\u00adb• 1\uf0fc")]);

const BYTES = [0x41, 0x62, 0x20, 0x0a, 0x80, 0x93, 0x9f, 0xa9, 0xc3, 0xa9, 0xe2, 0x82, 0xac, 0xff, 0xfe, 0xef, 0xbb, 0xbf, 0x00, 0xd8, 0xdc, 0x34, 0x81];
const starts = [[], [], [0xff, 0xfe], [0xfe, 0xff], [0xef, 0xbb, 0xbf], [0xff, 0xfe, 0xff, 0xfe], [0xef, 0xbb, 0xbf, 0xef, 0xbb, 0xbf]];
const decoded = many(600, () => {
  const bytes = [...starts[int(starts.length)]!, ...many(int(10), () => BYTES[int(BYTES.length)]!)];
  return [bytes, decodeText(new Uint8Array(bytes))];
});

const lengths = ["2.5cm", "10mm", "1in", "12pt", "16px", "0.5em", "3pc", "-4pt", " 7 ", "7 in", "", "cm", "1..2cm", "-", ".", ".5in", "5.in", "1e3pt", "+2pt", "2 0pt", "4 ex", "--1pt", "NaNpt"];
const odf = lengths.flatMap((v) => [[v, 11, odfLength(v) ?? null], [v, 20, odfLength(v, 20) ?? null]]);

const hyphenator = new Hyphenator();
const WORDS = ["information", "representation", "internationalization", "Donaudampfschifffahrt", "(hyphenation),", "“Computer”", "table", "project",
  "associate", "present", "reciprocity", "constitucionalità", "rappresentazione", "przedsiębiorstwo", "łódź", "naïve", "don’t", "cat", "abcde", "x86-64",
  "e-mail", "two words", "123456", "supercalifragilisticexpialidocious", "Straßenbahnhaltestelle", "ÜBERWACHUNG", "𝔘𝔫𝔦𝔠𝔬𝔡𝔢", "İstanbul",
  "a".repeat(64), "a".repeat(65),
  "'hello'", "‘wonderful’’", "rock'n'roll", "''information", "information'.", "İstanbullular", "(İnternational)"];
const points = ["en-US", "de-DE", "it-IT", "pl-PL", "fr-FR", undefined].flatMap((lang) => WORDS.map((w) => {
  // v1.0 counts UTF-16 units; the port counts bytes of the same places
  const at = hyphenator.points(w, lang).map((i: number) => new TextEncoder().encode(w.slice(0, i)).length);
  return [w, lang ?? null, at];
}));

const out = process.argv.find((a) => a.endsWith(".json") && !a.endsWith("package.json"));
if (!out) throw new Error("no output file (*.json) given");
writeFileSync(out, `${JSON.stringify({ nums, symbols, mapped, decoded, odf, points })}\n`);
console.log(Object.entries({ nums, symbols, mapped, decoded, odf, points }).map(([k, v]) => `${k} ${v.length}`).join(", "));
