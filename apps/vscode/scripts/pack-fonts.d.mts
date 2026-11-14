// Types of scripts/pack-fonts.mjs for the tests that import it.

/** Brotli quality of a shipped pack. */
export const SHIPPED_QUALITY: number;
/** Compresses one font file with brotli in font mode. */
export function compressFont(bytes: Uint8Array, quality: number): Uint8Array;
/** Totals of a written pack. */
export interface PackedFonts { files: number; plainBytes: number; packedBytes: number }
/** Writes the compressed font pack from `source` (packages/fonts) into `target` (dist/fonts). */
export function packFonts(options: { source: string; target: string; cache?: string; quality?: number }): PackedFonts;
