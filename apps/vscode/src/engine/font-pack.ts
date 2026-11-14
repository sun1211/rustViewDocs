// Reads the font pack as the extension ships it (scripts/pack-fonts.mjs): each font stored brotli-compressed as `<manifest file>.br`.
// The desktop reader (`readFontPack` of @viewdocs/node) reads plain files; this one decodes first, and keeps its integrity rule: a font whose
// decoded bytes do not match the manifest's SHA-256 is skipped. Decoding runs on libuv's thread pool, so the fonts decode in parallel
// (about 15 ms for the whole pack, against 45 ms one after the other) and the worker can create its engine meanwhile.
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import { brotliDecompress } from "node:zlib";
import type { FontFile } from "@viewdocs/core/domain";

/** Promise form of the callback API; the async call is what runs on the thread pool. */
const decompress = promisify(brotliDecompress);

/** One manifest row of the font pack (the same file as the desktop app's). */
interface ManifestFont {
  readonly file: string;
  readonly family: string;
  readonly style: FontFile["style"];
  readonly sha256: string;
}

/**
 * Reads the compressed font pack in `packDir`, decodes every font and verifies it against the manifest.
 * A missing file rejects (the worker then fails to boot and the host's restart policy applies, as with a missing plain file);
 * a font that does not decode, or whose SHA-256 differs from the manifest, is left out.
 */
export async function readCompressedFontPack(packDir: string): Promise<readonly FontFile[]> {
  // 1. The manifest lists each font with its family, style and the SHA-256 of the decoded file
  const manifest = JSON.parse(await readFile(join(packDir, "manifest.json"), "utf8")) as { fonts: ManifestFont[] };
  // 2. Read and decode every font at once; the manifest's order is kept
  const decoded = await Promise.all(manifest.fonts.map(async (font): Promise<FontFile | undefined> => {
    const packed = await readFile(join(packDir, `${font.file}.br`));
    let bytes: Uint8Array;
    try {
      bytes = new Uint8Array(await decompress(packed));
    } catch {
      // A damaged stream is treated like a tampered file: the font is skipped, the others still load
      return undefined;
    }
    // 3. Integrity: the manifest hash must match the bytes registered with the engine
    if (createHash("sha256").update(bytes).digest("hex") !== font.sha256) return undefined;
    return { id: `pack:${font.file}`, family: font.family, style: font.style, bytes };
  }));
  return decoded.filter((font): font is FontFile => font !== undefined);
}
