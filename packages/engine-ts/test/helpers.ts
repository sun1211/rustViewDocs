// Shared test helpers: an engine with the OFL pack registered, and pixel probes.
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { limitsFor, type Bitmap, type EngineDocument } from "@viewdocs/core";
import { createTsEngine, type TsDocumentEngine } from "../src/index.js";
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
