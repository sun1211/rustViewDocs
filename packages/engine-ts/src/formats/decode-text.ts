// Text decoding for plain-text formats: BOM detection (UTF-8/UTF-16), else strict UTF-8 with a Windows-1252
// fallback implemented here (Hermes' TextDecoder only knows UTF-8/UTF-16).

/** Windows-1252 code points for bytes 0x80-0x9F (the rest equals Latin-1). */
const CP1252 = [0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178];

/** Decodes Windows-1252 bytes. */
export function decodeCp1252(b: Uint8Array): string {
  let s = "";
  // Chunked fromCharCode keeps long inputs off the argument-length limit
  for (let i = 0; i < b.length; i += 8192) {
    const chunk = Array.from(b.subarray(i, i + 8192), (c) => (c >= 0x80 && c <= 0x9f ? CP1252[c - 0x80]! : c));
    s += String.fromCharCode(...chunk);
  }
  return s;
}

/** Decodes bytes to a string, honouring byte-order marks. */
export function decodeText(b: Uint8Array): string {
  // Byte-order marks select the encoding explicitly
  if (b[0] === 0xff && b[1] === 0xfe) return new TextDecoder("utf-16le").decode(b.subarray(2));
  if (b[0] === 0xfe && b[1] === 0xff) return new TextDecoder("utf-16be").decode(b.subarray(2));
  if (b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf) return new TextDecoder("utf-8").decode(b.subarray(3));
  // Strict UTF-8 first; invalid sequences mean a legacy single-byte file
  try { return new TextDecoder("utf-8", { fatal: true }).decode(b); } catch { return decodeCp1252(b); }
}
