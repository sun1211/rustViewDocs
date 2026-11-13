// Named limits per platform profile (convention §11.2). The engine enforces its own bounds in addition.
// Engine: $GRIDCRAFT xlsx reader caps (512 MB per part, 1 GB per package) are the upper bound for desktop.

import type { OpenLimits } from "../domain/models.js";
import type { SearchLimits } from "../domain/search.js";

/** Platform profiles with different memory budgets. */
export type LimitsProfile = "desktop" | "web" | "mobile";

const MB = 1024 * 1024;

/** Desktop defaults: generous, still bounded. */
const DESKTOP: OpenLimits = {
  maxFileBytes: 512 * MB, softFileBytes: 100 * MB, maxOpenMillis: 60_000, maxPages: 5000, maxBitmapSide: 16384,
  maxRenderScale: 16, maxCellWindow: 200_000, maxSearchResults: 10_000, maxMediaBytes: 512 * MB,
  maxZipEntries: 50_000, maxPartBytes: 512 * MB, maxTotalBytes: 1024 * MB, maxCompressionRatio: 1000,
  maxXmlDepth: 256, maxXmlNodes: 20_000_000, maxDecodedImageBytes: 256 * MB,
};

/** Per-profile limits; web and mobile use lower caps (GridCraft §12.1: 512 MB parts will not fit on a phone). */
export function limitsFor(profile: LimitsProfile): OpenLimits {
  switch (profile) {
    case "desktop":
      return DESKTOP;
    case "web":
      // Browsers: one tab's memory budget
      return { ...DESKTOP, maxFileBytes: 200 * MB, softFileBytes: 50 * MB, maxPartBytes: 256 * MB, maxTotalBytes: 512 * MB, maxBitmapSide: 8192, maxXmlNodes: 8_000_000, maxDecodedImageBytes: 128 * MB };
    case "mobile":
      // Phones: smallest caps and smaller bitmaps
      return { ...DESKTOP, maxFileBytes: 100 * MB, softFileBytes: 25 * MB, maxPages: 2000, maxBitmapSide: 4096, maxRenderScale: 8, maxCellWindow: 50_000, maxPartBytes: 128 * MB, maxTotalBytes: 256 * MB, maxMediaBytes: 128 * MB, maxXmlNodes: 4_000_000, maxDecodedImageBytes: 64 * MB };
  }
}

/** Applies overrides; non-numeric, non-finite or non-positive values are ignored so a bad override never disables a check. */
export function resolveLimits(base: OpenLimits, overrides?: Partial<OpenLimits>): OpenLimits {
  const out: { -readonly [K in keyof OpenLimits]: number } = { ...base };
  for (const k of Object.keys(overrides ?? {}) as (keyof OpenLimits)[]) {
    const v = overrides?.[k];
    // Only sane positive numbers replace a default
    if (typeof v === "number" && Number.isFinite(v) && v > 0) out[k] = v;
  }
  return out;
}

/**
 * Byte budget of the host's bitmap cache per profile (performance round 3, N-9). The UI keeps the pages it shows in its own
 * cache, so the host's copy only serves what the UI evicted: thumbnails and a few neighbours, not another full set of pages.
 */
export function renderBudgetFor(profile: LimitsProfile): number {
  // Desktop 64 MiB, web 32 MiB, mobile 16 MiB (a retina page is 13 to 19 MiB, so these hold a few pages)
  // Smaller profiles get smaller budgets, like every other limit here
  switch (profile) {
    case "desktop":
      return 64 * MB;
    case "web":
      return 32 * MB;
    case "mobile":
      return 16 * MB;
  }
}

/** Search limits per profile (ADR 0025): memory the index may take and the work one query may ask for. */
export function searchLimitsFor(profile: LimitsProfile): SearchLimits {
  // Desktop: the whole document of ordinary size, bounded by text volume and time
  const desktop: SearchLimits = { maxChunksPerDocument: 100_000, maxCharsPerDocument: 24_000_000, maxIndexMillis: 120_000, sliceMillis: 8, maxCandidates: 1000, maxPageSize: 200 };
  switch (profile) {
    case "desktop":
      return desktop;
    case "web":
      // Browsers: one tab's memory budget
      return { ...desktop, maxChunksPerDocument: 50_000, maxCharsPerDocument: 12_000_000 };
    case "mobile":
      // Phones: a quarter of the desktop text volume and a shorter wait
      return { ...desktop, maxChunksPerDocument: 20_000, maxCharsPerDocument: 6_000_000, maxIndexMillis: 60_000, maxCandidates: 400, maxPageSize: 100 };
  }
}
