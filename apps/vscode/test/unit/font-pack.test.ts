// The font pack ships brotli-compressed (scripts/pack-fonts.mjs) and the worker decodes it (src/engine/font-pack.ts): the fonts the engine gets
// must be the very bytes of the plain pack, and the manifest's integrity rule must hold.
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { readFontPack } from "@viewdocs/node";
import { readCompressedFontPack } from "../../src/engine/font-pack.js";
import { compressFont, packFonts } from "../../scripts/pack-fonts.mjs";

/** The shared font pack of the repository (what the desktop app reads as it is). */
const REAL_PACK = fileURLToPath(new URL("../../../../packages/fonts", import.meta.url));

/** Folders to remove after each test. */
const made: string[] = [];
afterEach(() => { for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true }); });

/** A fresh temporary folder. */
function temp(): string {
  const dir = mkdtempSync(join(tmpdir(), "dv-fonts-"));
  made.push(dir);
  return dir;
}

/** Writes a small pack: a manifest whose hashes cover `bytes`, and one compressed file per entry (`stored` replaces what is written for the file). */
function smallPack(entries: { file: string; bytes: Uint8Array; stored?: Uint8Array }[]): string {
  const dir = temp();
  mkdirSync(join(dir, "files"));
  const fonts = entries.map((e) => ({ file: `files/${e.file}`, family: e.file.split(".")[0] ?? "x", style: "regular", sha256: createHash("sha256").update(e.bytes).digest("hex") }));
  writeFileSync(join(dir, "manifest.json"), JSON.stringify({ fonts }));
  // Each file is stored compressed, as the build writes it
  for (const e of entries) writeFileSync(join(dir, "files", `${e.file}.br`), e.stored ?? compressFont(e.bytes, 1));
  return dir;
}

describe("compressed font pack", () => {
  it("[F-VSC-26] the real pack, compressed and decoded, equals the plain pack byte for byte", async () => {
    // Scenario: compress packages/fonts as the build does (a low quality keeps the test fast), then read it back with the worker's reader
    const target = temp();
    const totals = packFonts({ source: REAL_PACK, target, quality: 1 });
    const decoded = await readCompressedFontPack(target);
    const plain = readFontPack(REAL_PACK);
    // Same fonts, same order, same ids, same bytes
    expect(plain.length).toBeGreaterThan(0);
    expect(decoded.map((f) => [f.id, f.family, f.style])).toEqual(plain.map((f) => [f.id, f.family, f.style]));
    for (const [i, font] of decoded.entries()) expect(Buffer.compare(font.bytes, plain[i]?.bytes ?? new Uint8Array())).toBe(0);
    // The pack is smaller than the plain files
    expect(totals.files).toBe(plain.length);
    expect(totals.packedBytes).toBeLessThan(totals.plainBytes);
  });

  it("[F-VSC-26] the packed folder keeps the manifest and licences, and its attribution says the files are compressed", () => {
    const target = temp();
    packFonts({ source: REAL_PACK, target, quality: 1 });
    // The manifest is the desktop app's, untouched: the worker finds the compressed file by appending ".br"
    expect(readFileSync(join(target, "manifest.json"), "utf8")).toBe(readFileSync(join(REAL_PACK, "manifest.json"), "utf8"));
    const attribution = readFileSync(join(target, "ATTRIBUTION.md"), "utf8");
    expect(attribution).toContain(readFileSync(join(REAL_PACK, "ATTRIBUTION.md"), "utf8").trimEnd());
    expect(attribution).toContain("brotli-compressed");
  });

  it("[F-VSC-26] a font whose decoded bytes do not match the manifest hash is left out; the others still load", async () => {
    const good = new Uint8Array([1, 2, 3, 4, 5]);
    // "b" is stored as the compression of other bytes: it decodes fine but is not what the manifest vouches for
    const dir = smallPack([{ file: "a.ttf", bytes: good }, { file: "b.ttf", bytes: good, stored: compressFont(new Uint8Array([9, 9, 9]), 1) }]);
    const fonts = await readCompressedFontPack(dir);
    expect(fonts.map((f) => f.id)).toEqual(["pack:files/a.ttf"]);
  });

  it("[F-VSC-26] a damaged stream is left out instead of failing the whole pack", async () => {
    const good = new Uint8Array([1, 2, 3, 4, 5]);
    // "b" is stored as bytes that are not a brotli stream at all (a truncated or overwritten file)
    const dir = smallPack([{ file: "a.ttf", bytes: good }, { file: "b.ttf", bytes: good, stored: new Uint8Array([0xde, 0xad, 0xbe, 0xef, 0x00]) }]);
    const fonts = await readCompressedFontPack(dir);
    expect(fonts.map((f) => f.id)).toEqual(["pack:files/a.ttf"]);
  });

  it("[F-VSC-26] a listed font whose file is missing rejects, so the worker fails to boot and the supervisor's restart policy applies", async () => {
    // Scenario: the manifest lists a font whose compressed file is gone (a damaged install)
    const dir = smallPack([{ file: "a.ttf", bytes: new Uint8Array([1]) }]);
    rmSync(join(dir, "files", "a.ttf.br"));
    await expect(readCompressedFontPack(dir)).rejects.toThrow();
  });

  it("[F-VSC-26] an unchanged font comes from the cache the second time, so a rebuild does not pay for the slow quality again", () => {
    // Scenario: pack once into a cache, replace one cached result with marker bytes, pack again: the marker is what gets written
    const cache = temp();
    packFonts({ source: REAL_PACK, target: temp(), cache, quality: 1 });
    const cached = readdirSync(cache);
    expect(cached.length).toBe(readdirSync(join(REAL_PACK, "files")).length);
    writeFileSync(join(cache, cached[0] ?? ""), "from the cache");
    const second = temp();
    packFonts({ source: REAL_PACK, target: second, cache, quality: 1 });
    // One packed file is the marker; a different quality is a different cache entry, so it never reuses this one
    const written = readdirSync(join(second, "files")).map((name) => readFileSync(join(second, "files", name), "utf8"));
    expect(written.filter((text) => text === "from the cache")).toHaveLength(1);
    packFonts({ source: REAL_PACK, target: temp(), cache, quality: 2 });
    expect(readdirSync(cache)).toHaveLength(2 * cached.length);
  });
});
