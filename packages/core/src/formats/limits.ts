import { DEFAULT_LIMITS, type OpenLimits } from "../domain/models.js";

export function resolveLimits(partial?: Partial<OpenLimits>): OpenLimits {
  const out: OpenLimits = { ...DEFAULT_LIMITS };
  if (!partial) return out;
  for (const k of Object.keys(partial) as (keyof OpenLimits)[]) {
    const v = partial[k];
    if (typeof v === "number" && Number.isFinite(v) && v > 0) out[k] = v;
  }
  return out;
}
