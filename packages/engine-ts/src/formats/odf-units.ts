// ODF length units → points.

/** "2.5cm", "10mm", "1in", "12pt", "16px", "0.5em" → points; undefined when not a length. */
export function odfLength(v: string | undefined, emBase = 11): number | undefined {
  // Number with an optional unit; unitless values are points
  if (!v) return undefined;
  const m = /^(-?[\d.]+)\s*(cm|mm|in|pt|pc|px|em)?$/.exec(v.trim());
  if (!m) return undefined;
  const n = Number(m[1]);
  if (!Number.isFinite(n)) return undefined;
  // Conversion factors to points
  switch (m[2]) {
    case "cm": return n * 72 / 2.54;
    case "mm": return n * 72 / 25.4;
    case "in": return n * 72;
    case "pc": return n * 12;
    case "px": return n * 0.75;
    case "em": return n * emBase;
    default: return n;
  }
}
