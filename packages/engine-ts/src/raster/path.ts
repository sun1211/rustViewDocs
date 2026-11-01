// SVG-style path data → flattened polygons in device space. Curves and arcs are subdivided adaptively.

/** Affine transform from scene units to device pixels: x' = a·x + c·y + e, y' = b·x + d·y + f. */
export interface Transform { readonly a: number; readonly b: number; readonly c: number; readonly d: number; readonly e: number; readonly f: number }

/** Applies a transform to a point. */
export function apply(t: Transform, x: number, y: number): [number, number] {
  return [t.a * x + t.c * y + t.e, t.b * x + t.d * y + t.f];
}

/** A flattened subpath: [x0, y0, x1, y1, …] in device pixels, plus whether it was closed. */
export interface Polyline { readonly pts: number[]; readonly closed: boolean }

/** Maximum command tokens accepted (paths come from documents). */
const MAX_TOKENS = 200_000;

/** Number of line segments for a curve whose control polygon is `len` device pixels long. */
function segmentsFor(len: number): number {
  // About one segment per 3 px, bounded so hostile curves cannot explode
  return Math.max(2, Math.min(64, Math.ceil(len / 3)));
}

/** Parses path data and flattens it under `t`. Unknown characters end parsing (the rest is ignored). */
export function flattenPath(d: string, t: Transform): Polyline[] {
  // SVG path tokens; a path with too many tokens is dropped
  const tokens = d.match(/[MLHVCSQTAZmlhvcsqtaz]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  if (tokens.length > MAX_TOKENS) return [];
  const out: Polyline[] = [];
  let cur: number[] = [];
  let i = 0, cmd = "", x = 0, y = 0, sx = 0, sy = 0, lcx = 0, lcy = 0;
  const num = (): number => { const v = Number(tokens[i++]); return Number.isFinite(v) ? v : 0; };
  const emit = (px: number, py: number): void => { const [a, b] = apply(t, px, py); cur.push(a, b); };
  const flush = (closed: boolean): void => { if (cur.length >= 4) out.push({ pts: cur, closed }); cur = []; };
  const cubic = (x1: number, y1: number, x2: number, y2: number, x3: number, y3: number): void => {
    // Segment count from the device-space length of the control polygon
    const [p0x, p0y] = apply(t, x, y), [p1x, p1y] = apply(t, x1, y1), [p2x, p2y] = apply(t, x2, y2), [p3x, p3y] = apply(t, x3, y3);
    const n = segmentsFor(Math.hypot(p1x - p0x, p1y - p0y) + Math.hypot(p2x - p1x, p2y - p1y) + Math.hypot(p3x - p2x, p3y - p2y));
    for (let k = 1; k <= n; k++) {
      const s = k / n, u = 1 - s;
      cur.push(u * u * u * p0x + 3 * u * u * s * p1x + 3 * u * s * s * p2x + s * s * s * p3x, u * u * u * p0y + 3 * u * u * s * p1y + 3 * u * s * s * p2y + s * s * s * p3y);
    }
  };
  const quad = (x1: number, y1: number, x2: number, y2: number): void => {
    // Elevate the quadratic to a cubic
    cubic(x + (2 / 3) * (x1 - x), y + (2 / 3) * (y1 - y), x2 + (2 / 3) * (x1 - x2), y2 + (2 / 3) * (y1 - y2), x2, y2);
  };
  // Commands with implicit repeats: a new letter switches command, numbers repeat the last one
  while (i < tokens.length) {
    const tk = tokens[i]!;
    // A letter switches the command; numbers repeat the previous command
    if (/[A-Za-z]/.test(tk)) { cmd = tk; i++; if (cmd === "Z" || cmd === "z") { flush(true); x = sx; y = sy; continue; } }
    const rel = cmd === cmd.toLowerCase();
    const ox = rel ? x : 0, oy = rel ? y : 0;
    switch (cmd.toUpperCase()) {
      case "M": {
        flush(false);
        x = ox + num(); y = oy + num(); sx = x; sy = y; emit(x, y);
        // Further pairs after a moveto are implicit linetos
        cmd = rel ? "l" : "L";
        break;
      }
      case "L": x = ox + num(); y = oy + num(); emit(x, y); break;
      case "H": x = ox + num(); emit(x, y); break;
      case "V": y = oy + num(); emit(x, y); break;
      case "C": { const x1 = ox + num(), y1 = oy + num(), x2 = ox + num(), y2 = oy + num(), x3 = ox + num(), y3 = oy + num(); cubic(x1, y1, x2, y2, x3, y3); lcx = x2; lcy = y2; x = x3; y = y3; break; }
      case "S": { const x2 = ox + num(), y2 = oy + num(), x3 = ox + num(), y3 = oy + num(); cubic(2 * x - lcx, 2 * y - lcy, x2, y2, x3, y3); lcx = x2; lcy = y2; x = x3; y = y3; break; }
      case "Q": { const x1 = ox + num(), y1 = oy + num(), x2 = ox + num(), y2 = oy + num(); quad(x1, y1, x2, y2); lcx = x1; lcy = y1; x = x2; y = y2; break; }
      case "T": { const x1 = 2 * x - lcx, y1 = 2 * y - lcy, x2 = ox + num(), y2 = oy + num(); quad(x1, y1, x2, y2); lcx = x1; lcy = y1; x = x2; y = y2; break; }
      case "A": {
        const rx = Math.abs(num()), ry = Math.abs(num()), rot = num(), large = num() !== 0, sweep = num() !== 0, x2 = ox + num(), y2 = oy + num();
        // Each Bézier piece must start where the previous one ended: advance the current point per piece
        arc(x, y, rx, ry, rot, large, sweep, x2, y2, (a, b, c2, d2, e, f) => { cubic(a, b, c2, d2, e, f); x = e; y = f; });
        x = x2; y = y2;
        break;
      }
      default: return out;
    }
    if (!/[CSQTcsqt]/.test(cmd)) { lcx = x; lcy = y; }
  }
  flush(false);
  return out;
}

/** SVG endpoint arc → cubic Béziers (W3C implementation notes F.6). */
function arc(x1: number, y1: number, rx: number, ry: number, rotDeg: number, large: boolean, sweep: boolean, x2: number, y2: number, cubic: (a: number, b: number, c: number, d: number, e: number, f: number) => void): void {
  // A zero radius is a straight line (SVG implementation notes F.6.6)
  // Zero radii degrade to a straight line
  if (rx === 0 || ry === 0) { cubic(x1, y1, x2, y2, x2, y2); return; }
  const phi = (rotDeg * Math.PI) / 180, cos = Math.cos(phi), sin = Math.sin(phi);
  const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2;
  const x1p = cos * dx + sin * dy, y1p = -sin * dx + cos * dy;
  // Scale radii up when they cannot span the endpoints
  const lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lambda > 1) { rx *= Math.sqrt(lambda); ry *= Math.sqrt(lambda); }
  const sign = large === sweep ? -1 : 1;
  const num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
  const coef = sign * Math.sqrt(Math.max(0, num / (rx * rx * y1p * y1p + ry * ry * x1p * x1p)));
  const cxp = (coef * rx * y1p) / ry, cyp = (-coef * ry * x1p) / rx;
  const cx = cos * cxp - sin * cyp + (x1 + x2) / 2, cy = sin * cxp + cos * cyp + (y1 + y2) / 2;
  const angle = (ux: number, uy: number, vx: number, vy: number): number => {
    const a = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
    return a;
  };
  const t1 = angle(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry);
  let dt = angle((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
  if (!sweep && dt > 0) dt -= 2 * Math.PI; else if (sweep && dt < 0) dt += 2 * Math.PI;
  // Split into ≤90° pieces, each approximated by one cubic
  const n = Math.max(1, Math.ceil(Math.abs(dt) / (Math.PI / 2)));
  const step = dt / n, k = (4 / 3) * Math.tan(step / 4);
  let a = t1;
  for (let s = 0; s < n; s++) {
    const a2 = a + step;
    const p = (ang: number): [number, number] => [cx + rx * Math.cos(ang) * cos - ry * Math.sin(ang) * sin, cy + rx * Math.cos(ang) * sin + ry * Math.sin(ang) * cos];
    const d = (ang: number): [number, number] => [-rx * Math.sin(ang) * cos - ry * Math.cos(ang) * sin, -rx * Math.sin(ang) * sin + ry * Math.cos(ang) * cos];
    const [ax, ay] = p(a), [bx, by] = p(a2), [dax, day] = d(a), [dbx, dby] = d(a2);
    cubic(ax + k * dax, ay + k * day, bx - k * dbx, by - k * dby, bx, by);
    a = a2;
  }
}
