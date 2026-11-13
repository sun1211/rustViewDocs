// WORKAROUND: Hermes' TextDecoder knows UTF-8 only (and may be missing); the engine decodes UTF-16 text parts, latin1
// font programs and legacy code pages. This installs a small decoder with those labels when the platform one lacks them.

/** windows-1252 code points for bytes 0x80..0x9F (the rest of the table equals ISO-8859-1). */
const CP1252_HIGH = [
  0x20ac, 0x81, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8d, 0x017d, 0x8f,
  0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0x9d, 0x017e, 0x0178,
] as const;

/** Decodes the bytes as windows-1252 (what the web platform calls "latin1"). */
function decodeCp1252(bytes: Uint8Array): string {
  // Bytes 0x80 to 0x9F map through the table; every other byte is its own code point
  // Chunks keep `String.fromCharCode` below the engine's argument limit
  let out = "";
  for (let i = 0; i < bytes.length; i += 4096) {
    const codes: number[] = [];
    for (let j = i; j < Math.min(bytes.length, i + 4096); j++) {
      const b = bytes[j] ?? 0;
      codes.push(b >= 0x80 && b <= 0x9f ? (CP1252_HIGH[b - 0x80] ?? b) : b);
    }
    out += String.fromCharCode(...codes);
  }
  return out;
}

/** Decodes UTF-16 in either byte order; a trailing odd byte is dropped (the web platform emits U+FFFD, which never matters for XML). */
function decodeUtf16(bytes: Uint8Array, littleEndian: boolean): string {
  // Each pair of bytes is one UTF-16 code unit in the chosen byte order
  // A final odd byte is dropped: it can only come from a truncated part
  let out = "";
  for (let i = 0; i < bytes.length; i += 8192) {
    const codes: number[] = [];
    const end = Math.min(bytes.length - 1, i + 8192);
    for (let j = i; j < end; j += 2) {
      const a = bytes[j] ?? 0;
      const b = bytes[j + 1] ?? 0;
      codes.push(littleEndian ? a | (b << 8) : (a << 8) | b);
    }
    out += String.fromCharCode(...codes);
  }
  return out;
}

/** Decodes UTF-8 by hand: invalid sequences become U+FFFD, or throw when `fatal`. */
function decodeUtf8(bytes: Uint8Array, fatal: boolean): string {
  const codes: number[] = [];
  let out = "";
  const flush = (): void => { out += String.fromCharCode(...codes); codes.length = 0; };
  const bad = (): void => { if (fatal) throw new TypeError("The encoded data was not valid utf-8"); codes.push(0xfffd); };
  for (let i = 0; i < bytes.length; ) {
    const b = bytes[i] ?? 0;
    // 1. Work out the sequence length from the lead byte
    const need = b < 0x80 ? 0 : b >= 0xc2 && b < 0xe0 ? 1 : b >= 0xe0 && b < 0xf0 ? 2 : b >= 0xf0 && b < 0xf5 ? 3 : -1;
    if (need < 0) { bad(); i++; continue; }
    // 2. Gather the continuation bytes; any that is missing or malformed ends the sequence early
    let cp = need === 0 ? b : b & (0x3f >> need);
    let ok = i + need < bytes.length;
    for (let k = 1; ok && k <= need; k++) {
      const c = bytes[i + k] ?? 0;
      if ((c & 0xc0) !== 0x80) ok = false; else cp = (cp << 6) | (c & 0x3f);
    }
    // 3. Overlong forms, surrogates and values past U+10FFFF are invalid
    const minimum = need === 2 ? 0x800 : need === 3 ? 0x10000 : 0;
    if (!ok || cp < minimum || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) { bad(); i++; continue; }
    // 4. Code points above the BMP become a surrogate pair
    if (cp >= 0x10000) { const v = cp - 0x10000; codes.push(0xd800 + (v >> 10), 0xdc00 + (v & 0x3ff)); } else codes.push(cp);
    i += need + 1;
    if (codes.length >= 4096) flush();
  }
  flush();
  return out;
}

/** The decoder class installed when the platform's does not know every label the engine uses. */
export class PolyfillTextDecoder {
  private readonly label: string;
  private readonly fatal: boolean;

  /** `label` is a WHATWG encoding label; unknown labels throw `RangeError`, as the platform class does. */
  constructor(label = "utf-8", options?: { fatal?: boolean }) {
    // Anything the platform class cannot do is replaced as a whole, so behaviour never differs between labels
    const l = label.trim().toLowerCase();
    if (!["utf-8", "utf8", "utf-16le", "utf-16be", "latin1", "iso-8859-1", "windows-1252", "ascii", "us-ascii"].includes(l)) throw new RangeError("The encoding label provided is not supported");
    this.label = l;
    this.fatal = options?.fatal === true;
  }

  /** Decodes a whole buffer (no streaming). */
  decode(input?: Uint8Array): string {
    // An empty call decodes to the empty string
    if (!input) return "";
    if (this.label === "utf-8" || this.label === "utf8") return decodeUtf8(input, this.fatal);
    if (this.label === "utf-16le") return decodeUtf16(input, true);
    if (this.label === "utf-16be") return decodeUtf16(input, false);
    return decodeCp1252(input);
  }
}

/** Constructor shape of a platform TextDecoder. */
type DecoderClass = new (label?: string, options?: { fatal?: boolean }) => { decode(input?: Uint8Array): string };

/** True when the platform class knows the labels the engine uses and honours `fatal` (an invalid byte must throw). */
function isPlatformDecoderComplete(ctor: unknown): boolean {
  // 1. Missing class: nothing to keep
  if (typeof ctor !== "function") return false;
  // Boundary cast: the probe below checks the behaviour the cast promises
  const Native = ctor as DecoderClass;
  // 2. The labels the engine uses must be known
  try {
    new Native("utf-16le").decode(new Uint8Array([65, 0]));
    new Native("latin1").decode(new Uint8Array([65]));
  } catch {
    return false;
  }
  // 3. A fatal decoder must throw on an invalid byte; one that does not would silently accept a wrong encoding guess
  try {
    new Native("utf-8", { fatal: true }).decode(new Uint8Array([0xff]));
    return false;
  } catch {
    return true;
  }
}

/** Installs the polyfill on `target` when its TextDecoder does not cover what the engine needs. */
export function installTextDecoder(target: { TextDecoder?: unknown }): void {
  // Keep the platform class when it is complete: it is faster than the hand-written one
  if (isPlatformDecoderComplete(target.TextDecoder)) return;
  target.TextDecoder = PolyfillTextDecoder;
}
