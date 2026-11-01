// Minimal ZIP central-directory reader used only for routing (part names), never to extract content.

const u16 = (b: Uint8Array, o: number): number => (b[o] ?? 0) | ((b[o + 1] ?? 0) << 8);
const u32 = (b: Uint8Array, o: number): number => (u16(b, o) | (u16(b, o + 2) << 16)) >>> 0;

/** Entry names from the ZIP central directory, or undefined if no valid directory is found. */
export function listZipNames(bytes: Uint8Array, maxEntries = 100_000): readonly string[] | undefined {
  // The end-of-central-directory record sits within the last 64 KiB + 22 bytes (the ZIP comment is at most 65535)
  const min = Math.max(0, bytes.length - 22 - 65535);
  let eocd = -1;
  // Scan backwards for the EOCD signature "PK\x05\x06" (the last match is the real one)
  for (let i = bytes.length - 22; i >= min; i--) {
    if (u32(bytes, i) === 0x06054b50) { eocd = i; break; }
  }
  // Not a ZIP (or truncated): no directory to read
  if (eocd < 0) return undefined;
  // Entry count and directory offset are fixed EOCD fields
  const count = u16(bytes, eocd + 10);
  let p = u32(bytes, eocd + 16);
  const names: string[] = [];
  const dec = new TextDecoder();
  // Walk the directory: fixed 46-byte header + name + extra + comment per entry
  for (let n = 0; n < count && n < maxEntries; n++) {
    // A bad signature or truncated directory ends the walk; keep whatever names were read
    if (p + 46 > bytes.length || u32(bytes, p) !== 0x02014b50) return names.length ? names : undefined;
    const nl = u16(bytes, p + 28), el = u16(bytes, p + 30), cl = u16(bytes, p + 32);
    if (p + 46 + nl > bytes.length) return undefined;
    names.push(dec.decode(bytes.subarray(p + 46, p + 46 + nl)));
    p += 46 + nl + el + cl;
  }
  return names;
}

/** Reads an uncompressed ("stored") ZIP entry such as ODF `mimetype`; undefined if absent or compressed. */
export function readStoredEntry(bytes: Uint8Array, name: string): Uint8Array | undefined {
  // Local headers start with "PK\x03\x04"; ODF requires `mimetype` to be the first, stored entry
  if (u32(bytes, 0) !== 0x04034b50) return undefined;
  const method = u16(bytes, 8), size = u32(bytes, 18), nl = u16(bytes, 26), el = u16(bytes, 28);
  const entryName = new TextDecoder().decode(bytes.subarray(30, 30 + nl));
  // Only the first entry is inspected, and only when stored (method 0) with a sane size
  if (entryName !== name || method !== 0 || size > 256) return undefined;
  return bytes.subarray(30 + nl + el, 30 + nl + el + size);
}
