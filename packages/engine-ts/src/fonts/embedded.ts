// Fonts embedded in documents: Word's obfuscated .odttf parts and PowerPoint's .fntdata parts.
// Engine: $WORDCRAFT docx::fonts (font_key, the 32-byte XOR), $DECKCRAFT fonts::embedded_sfnt (EOT payload or sfnt).

/** Largest embedded font accepted (bytes); bigger parts are skipped. */
export const MAX_EMBEDDED_FONT_BYTES = 32 * 1024 * 1024;

/**
 * The 16-byte key of an obfuscated font: the GUID's 32 hex digits (braces and dashes removed) read as bytes in
 * reverse order. Undefined when the GUID is malformed.
 */
export function fontKey(guid: string): Uint8Array | undefined {
  const digits = guid.replace(/[{}-]/g, "");
  if (!/^[0-9a-fA-F]{32}$/.test(digits)) return undefined;
  // Byte i of the digit string lands at position 15 − i
  const key = new Uint8Array(16);
  for (let i = 0; i < 16; i++) key[15 - i] = parseInt(digits.slice(i * 2, i * 2 + 2), 16);
  return key;
}

/** De-obfuscates an .odttf part (ECMA-376 Part 1 §17.8.1): the first 32 bytes are XORed with the key. */
export function deobfuscateFont(bytes: Uint8Array, key: Uint8Array): Uint8Array {
  const out = Uint8Array.from(bytes);
  for (let i = 0; i < Math.min(32, out.length); i++) out[i] = out[i]! ^ key[i % 16]!;
  return out;
}

/** True for a TrueType/OpenType font or collection header. */
function isSfnt(b: Uint8Array): boolean {
  if (b.length < 12) return false;
  const tag = String.fromCharCode(b[0]!, b[1]!, b[2]!, b[3]!);
  return (b[0] === 0 && b[1] === 1 && b[2] === 0 && b[3] === 0) || tag === "OTTO" || tag === "true" || tag === "typ1" || tag === "ttcf";
}

/**
 * The font inside a .fntdata part: an uncompressed Embedded OpenType blob (magic 0x504C, versions 1.0/2.1/2.2, the
 * font at its end) or a plain sfnt. MicroType Express-compressed EOT has no plain font inside and yields undefined.
 */
export function embeddedSfnt(part: Uint8Array): Uint8Array | undefined {
  // EOT header: EOTSize, FontDataSize, Version, …, MagicNumber at offset 34
  if (part.length >= 82 && (part[34]! | (part[35]! << 8)) === 0x504c) {
    const u32 = (o: number): number => (part[o]! | (part[o + 1]! << 8) | (part[o + 2]! << 16) | (part[o + 3]! << 24)) >>> 0;
    const version = u32(8), eotSize = u32(0), fontSize = u32(4);
    if (![0x00010000, 0x00020001, 0x00020002].includes(version)) return undefined;
    if (fontSize < 12 || eotSize < fontSize + 82 || eotSize > part.length) return undefined;
    // The font data is the last FontDataSize bytes of the EOT structure
    const font = part.subarray(eotSize - fontSize, eotSize);
    return isSfnt(font) ? font : undefined;
  }
  return isSfnt(part) ? part : undefined;
}
