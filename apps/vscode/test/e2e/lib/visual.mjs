// Ported from apps/desktop/e2e/lib/visual.mjs @ 42fc6d7; keep behaviour in step.
// Pixel baselines (convention §15 "Visual"): a screenshot is compared with the stored one for this platform, with a small tolerance.
// UI text depends on the system font, which is why baselines are kept per platform. A missing baseline fails unless the run was started
// with --update-baselines.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import pixelmatch from "pixelmatch";
import { PNG } from "pngjs";

const here = dirname(fileURLToPath(import.meta.url));
/** Where baselines live, one folder per platform. */
export const BASELINES = join(here, "..", "visual", process.platform);
/** Where actual and diff images of failures are written. */
const FAILURES = join(here, "..", "screenshots", "visual-failures");

/** Per-pixel colour distance (0..1) above which a pixel counts as different. */
const PIXEL_THRESHOLD = 0.12;
/** Share of pixels that may differ (anti-aliasing noise) before the comparison fails. */
const MAX_DIFF_RATIO = 0.004;

/** Compares an image with its baseline; returns `{ ok, message }`. */
export function compareToBaseline(name, actualPng, update) {
  const file = join(BASELINES, `${name}.png`);
  // 1. No baseline yet: write it when updating, otherwise report the gap
  if (!existsSync(file)) {
    if (!update) return { ok: false, message: `no baseline for "${name}" (run with --update-baselines)` };
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, actualPng);
    return { ok: true, message: "baseline created" };
  }
  // 2. Decode both and compare sizes first: a different size is always a failure
  const expected = PNG.sync.read(readFileSync(file));
  const actual = PNG.sync.read(actualPng);
  if (expected.width !== actual.width || expected.height !== actual.height) {
    if (update) { writeFileSync(file, actualPng); return { ok: true, message: "baseline updated (size changed)" }; }
    saveFailure(name, actualPng);
    return { ok: false, message: `"${name}" is ${actual.width}x${actual.height}, baseline ${expected.width}x${expected.height}` };
  }
  // 3. Count differing pixels and keep the diff image for a human to look at
  const diff = new PNG({ width: actual.width, height: actual.height });
  const differing = pixelmatch(expected.data, actual.data, diff.data, actual.width, actual.height, { threshold: PIXEL_THRESHOLD });
  const ratio = differing / (actual.width * actual.height);
  if (ratio <= MAX_DIFF_RATIO) return { ok: true, message: `${(ratio * 100).toFixed(3)}% differ` };
  // 4. Updating accepts the new look; otherwise the failure keeps actual and diff next to each other
  if (update) { writeFileSync(file, actualPng); return { ok: true, message: "baseline updated" }; }
  saveFailure(name, actualPng, PNG.sync.write(diff));
  return { ok: false, message: `"${name}": ${(ratio * 100).toFixed(2)}% of pixels differ (limit ${(MAX_DIFF_RATIO * 100).toFixed(1)}%), see screenshots/visual-failures` };
}

/** Writes the actual image (and the diff) of a failed comparison. */
function saveFailure(name, actualPng, diffPng) {
  mkdirSync(FAILURES, { recursive: true });
  writeFileSync(join(FAILURES, `${name}.actual.png`), actualPng);
  if (diffPng) writeFileSync(join(FAILURES, `${name}.diff.png`), diffPng);
}
