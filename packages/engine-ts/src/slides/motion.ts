// Motion paths of slide animations: PowerPoint's `p:animMotion` path syntax (`M x y L x y C x1 y1 x2 y2 x y Z E`,
// lowercase = relative) in slide-size fractions, relative to the shape's start. Positions follow the arc length.
// Engine: $DECKCRAFT anim::path (MotionPath::parse, at). Preset default paths (`default_path`) are not ported:
// PowerPoint always writes the path into the file, so a motion effect without one does not move.

/** Largest path text, token count and point count read (hostile input). */
const MAX_TEXT = 1_000_000, MAX_TOKENS = 100_000, MAX_POINTS = 20_000;
/** Line segments per Bézier curve. */
const CURVE_STEPS = 16;

/** A flattened motion path: polyline vertices (slide fractions) and the cumulative arc length at each. */
export interface MotionPath { readonly pts: readonly (readonly [number, number])[]; readonly cum: readonly number[] }

/** Number of operands per command. */
const ARITY: Readonly<Record<string, number>> = { M: 2, L: 2, C: 6, Q: 4, H: 1, V: 1 };

/** Parses a path; malformed input yields the part read before the error (possibly empty). */
export function parseMotionPath(text: string): MotionPath {
  // Tokens: single command letters and numbers (with exponents); anything else stops the path
  const toks = text.slice(0, MAX_TEXT).match(/[A-Za-z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g)?.slice(0, MAX_TOKENS) ?? [];
  const pts: [number, number][] = [];
  const push = (p: [number, number]): void => { if (pts.length < MAX_POINTS && Number.isFinite(p[0]) && Number.isFinite(p[1])) pts.push(p); };
  let cur: [number, number] = [0, 0], start: [number, number] = [0, 0], cmd = "M";
  for (let i = 0; i < toks.length;) {
    const tk = toks[i]!;
    if (/^[A-Za-z]$/.test(tk)) {
      // A command letter: Z closes back to the subpath start, E ends the path, unknown letters stop reading
      cmd = tk; i++;
      if (cmd === "Z" || cmd === "z") { push(start); cur = start; continue; }
      if (cmd === "E" || cmd === "e" || ARITY[cmd.toUpperCase()] === undefined) break;
      continue;
    }
    // Operands of the current command (repeated commands reuse the letter); a short operand list stops reading
    const up = cmd.toUpperCase(), need = ARITY[up] ?? 0, rel = cmd !== up;
    const v = toks.slice(i, i + need).map(Number);
    if (!need || v.length < need || v.some((x) => !Number.isFinite(x))) break;
    i += need;
    const base: [number, number] = rel ? cur : [0, 0];
    const at = (k: number): [number, number] => [base[0] + v[k]!, base[1] + v[k + 1]!];
    // Every drawing command starts from the current point
    if (up !== "M" && !pts.length) push(cur);
    if (up === "M") { cur = at(0); start = cur; push(cur); cmd = rel ? "l" : "L"; }
    else if (up === "L") { cur = at(0); push(cur); }
    else if (up === "H") { cur = [base[0] + v[0]!, cur[1]]; push(cur); }
    else if (up === "V") { cur = [cur[0], (rel ? cur[1] : 0) + v[0]!]; push(cur); }
    else if (up === "C") {
      // Cubic Bézier flattened into CURVE_STEPS segments
      const p0 = cur, p1 = at(0), p2 = at(2), p3 = at(4);
      for (let k = 1; k <= CURVE_STEPS; k++) {
        const t = k / CURVE_STEPS, u = 1 - t, a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t;
        push([a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]]);
      }
      cur = p3;
    } else {
      // Quadratic Bézier, flattened the same way
      const p0 = cur, p1 = at(0), p2 = at(2);
      for (let k = 1; k <= CURVE_STEPS; k++) {
        const t = k / CURVE_STEPS, u = 1 - t;
        push([u * u * p0[0] + 2 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2 * u * t * p1[1] + t * t * p2[1]]);
      }
      cur = p2;
    }
  }
  // Cumulative arc length per vertex
  const cum: number[] = [];
  let acc = 0;
  pts.forEach((p, k) => { const q = pts[k - 1]; if (q) acc += Math.hypot(p[0] - q[0], p[1] - q[1]); cum.push(acc); });
  return { pts, cum };
}

/** Position at arc-length fraction p (0..1), in slide fractions relative to the path's origin. */
export function motionAt(m: MotionPath, p: number): readonly [number, number] {
  const first = m.pts[0] ?? [0, 0], len = m.cum[m.cum.length - 1] ?? 0;
  // A path without length stays at its first point
  if (!(len > 0) || !Number.isFinite(len)) return first;
  const target = Math.min(1, Math.max(0, Number.isFinite(p) ? p : 0)) * len;
  // Binary search for the first vertex at or past the target length, then interpolate on its segment
  let lo = 0, hi = m.cum.length;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (m.cum[mid]! < target) lo = mid + 1; else hi = mid; }
  if (lo === 0) return first;
  const a = m.pts[lo - 1], b = m.pts[lo], ca = m.cum[lo - 1], cb = m.cum[lo];
  if (!a || !b || ca === undefined || cb === undefined) return m.pts[m.pts.length - 1] ?? first;
  const f = cb > ca ? (target - ca) / (cb - ca) : 0;
  return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
}
