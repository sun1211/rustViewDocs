import { DEFAULT_LIMITS, type OpenLimits } from "../domain/models.js";

export function resolveLimits(partial?: Partial<OpenLimits>): OpenLimits {
  // Start from the defaults; callers override only some fields
  const out: OpenLimits = { ...DEFAULT_LIMITS };
  if (!partial) return out;
  // Ignore non-numeric, zero or negative overrides: a bad limit must never disable a safety check
  for (const k of Object.keys(partial) as (keyof OpenLimits)[]) {
    const v = partial[k];
    if (typeof v === "number" && Number.isFinite(v) && v > 0) out[k] = v;
  }
  return out;
}
