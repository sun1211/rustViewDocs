// Shared test helpers: an engine with the OFL pack registered, and pixel probes.
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { limitsFor, type Bitmap, type EngineDocument, type SlidesHandle } from "@viewdocs/core";
import { createTsEngine, type TsDocumentEngine } from "../src/index.js";
import { FontDb } from "../src/fonts/font-db.js";
import { decodeImage } from "../src/image/decode.js";
import type { JpegScale } from "../src/image/jpeg.js";
import { OpcPackage } from "../src/package/opc.js";
import { ImageCache } from "../src/scene/render-scene.js";
import { readPptx } from "../src/slides/deck.js";
import { createSlidesHandle } from "../src/slides/handle.js";
import { readFontPack } from "../../node/src/fonts.js";

/** The bundled font pack (read once per test file). */
export const PACK = readFontPack(join(dirname(fileURLToPath(import.meta.url)), "../../fonts"));
/** Desktop limits used by engine tests. */
export const LIMITS = limitsFor("desktop");

/** A fresh engine with the pack registered. */
export async function engine(): Promise<TsDocumentEngine> {
  const e = createTsEngine();
  await e.registerFonts(PACK);
  return e;
}

/** Opens bytes with desktop limits. */
export async function openBytes(name: string, bytes: Uint8Array, password?: string): Promise<EngineDocument> {
  return (await engine()).open({ name, bytes, limits: LIMITS, ...(password ? { password } : {}) });
}

/** Number of pixels that are not near-white (something was drawn). */
export function inked(b: Bitmap, threshold = 200): number {
  let n = 0;
  for (let i = 0; i < b.rgba.length; i += 4) if (b.rgba[i]! < threshold || b.rgba[i + 1]! < threshold || b.rgba[i + 2]! < threshold) n++;
  return n;
}

/** RGBA of one pixel. */
export function pixel(b: Bitmap, x: number, y: number): [number, number, number, number] {
  const i = (Math.floor(y) * b.width + Math.floor(x)) * 4;
  return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!, b.rgba[i + 3]!];
}

/** A picture cache that counts what the engine asks of it: `decodes` (decoder calls) and `draws` (one lookup per picture drawn). */
export class CountingImages extends ImageCache {
  decodes = 0;
  draws = 0;
  constructor() { super((b, d) => { this.decodes++; return decodeImage(b, undefined, d); }); }
  override get(bytes: Uint8Array, scaleDenom?: JpegScale): ReturnType<ImageCache["get"]> { this.draws++; return super.get(bytes, scaleDenom); }
}

/** A slides handle over `bytes` with a counting picture cache, so tests can observe how often pictures are decoded and drawn. */
export function countingSlides(bytes: Uint8Array): { readonly handle: SlidesHandle; readonly images: CountingImages } {
  // The counting cache goes in where the engine's own picture cache would be; fonts are the test pack
  const images = new CountingImages();
  const fonts = new FontDb(); fonts.add(PACK);
  const handle = createSlidesHandle(readPptx(new OpcPackage(bytes, LIMITS)), { fonts, images, limits: LIMITS, encrypted: false });
  return { handle, images };
}
