// Writes the font pack the way the extension ships it: every `files/<name>.ttf` becomes `files/<name>.ttf.br` (brotli, font mode), next to the
// unchanged manifest and licences. The fonts are 80 % of the VSIX; brotli stores them in 3.7 MB where the zip's deflate needs 4.5 MB, and the
// bytes are exactly the same after decoding (`src/engine/font-pack.ts` decodes them and checks the manifest's SHA-256 before a font is used).
// Used by scripts/build.mjs; a unit test runs it on the real pack.
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

/** Brotli quality of a shipped pack: the slowest and smallest, affordable because a result is cached by content. */
export const SHIPPED_QUALITY = 11;

/** What the copied ATTRIBUTION.md says about the compression, so the hashes in its table still read right. */
const COMPRESSION_NOTE = [
  "",
  "## Compression in this extension",
  "",
  "To keep the download small the extension stores each font file brotli-compressed, as `files/<name>.br` (for example `files/Carlito-Bold.ttf.br`). Decompressed, the bytes are identical to the files listed above: the SHA-256 in the table is the hash of the decompressed file, and the extension checks it before it uses a font. No font is modified or subset.",
  "",
].join("\n");

/**
 * Compresses one font file with brotli in font mode.
 * @param {Uint8Array} bytes the TrueType file
 * @param {number} quality brotli quality, 0 to 11
 * @returns {Buffer} the compressed bytes
 */
export function compressFont(bytes, quality) {
  // 1. Font mode tunes brotli's modelling for glyph tables; the quality is the caller's choice
  // 2. The window only has to span the file (the largest font is about 1.2 MB), so 4 MB is plenty and keeps the decoder's memory small
  return brotliCompressSync(bytes, {
    params: {
      [constants.BROTLI_PARAM_MODE]: constants.BROTLI_MODE_FONT,
      [constants.BROTLI_PARAM_QUALITY]: quality,
      [constants.BROTLI_PARAM_LGWIN]: 22,
      [constants.BROTLI_PARAM_SIZE_HINT]: bytes.length,
    },
  });
}

/**
 * Writes the compressed font pack into `target`.
 * @param {{ source: string, target: string, cache?: string, quality?: number }} options `source` is packages/fonts, `target` is dist/fonts,
 *   `cache` a folder that keeps compressed files by content hash (so a rebuild does not recompress an unchanged font)
 * @returns {{ files: number, plainBytes: number, packedBytes: number }} totals of the written pack
 */
export function packFonts({ source, target, cache, quality = SHIPPED_QUALITY }) {
  // 1. The manifest and the licence texts are copied as they are; the attribution gets a note that the files are stored compressed
  mkdirSync(join(target, "files"), { recursive: true });
  for (const item of ["manifest.json", "licenses"]) cpSync(join(source, item), join(target, item), { recursive: true });
  writeFileSync(join(target, "ATTRIBUTION.md"), readFileSync(join(source, "ATTRIBUTION.md"), "utf8").trimEnd() + "\n" + COMPRESSION_NOTE);
  if (cache !== undefined) mkdirSync(cache, { recursive: true });
  // 2. Each font: the cached result for its content and quality, or a fresh compression (then cached)
  const totals = { files: 0, plainBytes: 0, packedBytes: 0 };
  for (const name of readdirSync(join(source, "files")).sort()) {
    const bytes = readFileSync(join(source, "files", name));
    const key = `${createHash("sha256").update(bytes).digest("hex")}-q${quality}.br`;
    const cached = cache === undefined ? undefined : join(cache, key);
    const packed = cached !== undefined && existsSync(cached) ? readFileSync(cached) : compressFont(bytes, quality);
    if (cached !== undefined && !existsSync(cached)) writeFileSync(cached, packed);
    writeFileSync(join(target, "files", `${name}.br`), packed);
    totals.files += 1;
    totals.plainBytes += bytes.length;
    totals.packedBytes += packed.length;
  }
  // 3. The totals let the build report the size of the pack
  return totals;
}
