// VML paths and formulas (v:shape path, v:shapetype formulas and adjust values) → SVG path data in a shape's box.
// Engine: $WORDCRAFT docx read/story/vml.rs (preset shapes through their shapetype) and ECMA-376 Part 4 §19.1.2 (VML
// path commands, formula operations). Reduced: the h* (hint) commands are ignored; angles follow the spec's fd units.

import { attr, kid, kids, type XNode } from "../package/xml.js";

/** One drawn part of a path: its SVG data and whether it is filled and stroked (nf / ns switch them off). */
export interface PathSegment { readonly d: string; readonly fill: boolean; readonly stroke: boolean }

/** Most formulas evaluated and path tokens read (paths come from documents). */
const MAX_FORMULAS = 128;
const MAX_TOKENS = 20_000;
/** Degrees are written in 65536ths ("fd" units). */
const FD = 65536;

/** A pair "a,b" of numbers, or the default. */
function pair(v: string | undefined, d: [number, number]): [number, number] {
  const [a, b] = (v ?? "").split(",").map((t) => parseFloat(t));
  return [Number.isFinite(a) ? a! : d[0], Number.isFinite(b) ? b! : d[1]];
}

/**
 * Evaluates the formulas (v:f eqn="op a b c") in order. Operands: numbers, #n (adjust values), @n (earlier formulas)
 * and the named quantities of the shape. Non-finite results become 0.
 */
function evalFormulas(formulas: readonly string[], adj: readonly number[], q: Readonly<Record<string, number>>): number[] {
  const out: number[] = [];
  const arg = (t: string | undefined): number => {
    // Operand kinds: adjust value, formula result, named quantity, number
    if (!t) return 0;
    if (t[0] === "#") return adj[Number(t.slice(1))] ?? 0;
    if (t[0] === "@") return out[Number(t.slice(1))] ?? 0;
    const named = q[t.toLowerCase()];
    return named ?? (Number.isFinite(parseFloat(t)) ? parseFloat(t) : 0);
  };
  // Trigonometric operands are angles in fd (65536ths of a degree)
  const rad = (fd: number): number => (fd / FD) * (Math.PI / 180);
  // Formulas are evaluated in order: each may use the results of the ones before it
  for (const eqn of formulas.slice(0, MAX_FORMULAS)) {
    const [op, ...rest] = eqn.trim().split(/\s+/);
    const a = arg(rest[0]), b = arg(rest[1]), c = arg(rest[2]);
    // The operations of ECMA-376 Part 4 §19.1.2.6
    let v: number;
    switch ((op ?? "").toLowerCase()) {
      case "val": v = a; break;
      case "sum": v = a + b - c; break;
      case "product": case "prod": v = c ? (a * b) / c : 0; break;
      case "mid": v = (a + b) / 2; break;
      case "abs": v = Math.abs(a); break;
      case "min": v = Math.min(a, b); break;
      case "max": v = Math.max(a, b); break;
      // Conditional and geometric operations
      case "if": v = a > 0 ? b : c; break;
      case "mod": v = Math.sqrt(a * a + b * b + c * c); break;
      case "atan2": v = (Math.atan2(b, a) * 180 / Math.PI) * FD; break;
      case "sin": v = a * Math.sin(rad(b)); break;
      case "cos": v = a * Math.cos(rad(b)); break;
      case "cosatan2": v = a * Math.cos(Math.atan2(c, b)); break;
      case "sinatan2": v = a * Math.sin(Math.atan2(c, b)); break;
      case "sqrt": v = Math.sqrt(Math.max(0, a)); break;
      // Angle sums take whole degrees for b and c
      case "sumangle": v = a + b * FD - c * FD; break;
      case "ellipse": v = b ? c * Math.sqrt(Math.max(0, 1 - (a / b) * (a / b))) : 0; break;
      case "tan": v = a * Math.tan(rad(b)); break;
      default: v = 0;
    }
    out.push(Number.isFinite(v) ? v : 0);
  }
  return out;
}

/** Path tokens: commands (letters) and values (with ",," meaning an empty value, which is 0). */
function tokens(path: string, value: (t: string) => number): (string | number)[] {
  const out: (string | number)[] = [];
  let lastValue = false;
  // Two-letter commands first, then single letters, references and numbers, and commas
  for (const m of path.matchAll(/(ae|al|at|ar|wa|wr|qx|qy|qb|nf|ns|h[a-i])|([mlcxetrv])|(@\d+|#\d+|-?\d+(?:\.\d+)?)|(,)/gi)) {
    if (out.length > MAX_TOKENS) break;
    // A command letter, a value, or a comma (two commas in a row stand for an empty value)
    if (m[1] || m[2]) { out.push((m[1] ?? m[2]!).toLowerCase()); lastValue = false; }
    else if (m[3]) { out.push(value(m[3])); lastValue = true; }
    else { if (!lastValue) out.push(0); lastValue = false; }
  }
  return out;
}

/**
 * The SVG segments of a VML shape's path in its box (x, y, w, h), mirrored by the flips. The path, coordinate space,
 * adjust values and formulas come from the shape or, where it leaves them out, its shapetype. Undefined without a path.
 */
export function vmlPath(shape: XNode, type: XNode | undefined, box: { x: number; y: number; w: number; h: number }, flipX: boolean, flipY: boolean): PathSegment[] | undefined {
  const get = (n: string): string | undefined => attr(shape, n) ?? attr(type, n);
  const path = get("path") ?? attr(kid(shape, "path") ?? kid(type, "path"), "v");
  if (!path) return undefined;
  // The path's coordinate space: coordsize (default 21600 square) from coordorigin
  const [cw, ch] = pair(get("coordsize"), [21600, 21600]), [ox, oy] = pair(get("coordorigin"), [0, 0]);
  const typeAdj = (attr(type, "adj") ?? "").split(","), ownAdj = (attr(shape, "adj") ?? "").split(",");
  const adj = Array.from({ length: Math.max(typeAdj.length, ownAdj.length) }, (_, i) => { const v = parseFloat(ownAdj[i] ?? ""); return Number.isFinite(v) ? v : parseFloat(typeAdj[i] ?? "") || 0; });
  // Named quantities: the coordinate space, and the box in pixels/EMU for formulas that scale by it
  const q = { width: cw, height: ch, xcenter: ox + cw / 2, ycenter: oy + ch / 2, xrange: cw, yrange: ch, xlimo: 0, ylimo: 0, hasstroke: 1, hasfill: 1, linedrawn: 1, pixelwidth: (box.w * 4) / 3, pixelheight: (box.h * 4) / 3, pixellinewidth: 1, emuwidth: box.w * 12700, emuheight: box.h * 12700, emuwidth2: box.w * 6350, emuheight2: box.h * 6350 };
  const eqns = kids(kid(shape, "formulas") ?? kid(type, "formulas"), "f").map((f) => attr(f, "eqn") ?? "");
  const f = evalFormulas(eqns, adj, q);
  const value = (t: string): number => (t[0] === "@" ? f[Number(t.slice(1))] ?? 0 : t[0] === "#" ? adj[Number(t.slice(1))] ?? 0 : parseFloat(t) || 0);
  const toks = tokens(path, value);
  // Path space → box space, mirrored when flipped; arcs keep their radii and swap direction under one flip
  const sx = cw ? box.w / cw : 1, sy = ch ? box.h / ch : 1;
  const X = (v: number): number => { const t = (v - ox) * sx; return Math.round((flipX ? box.x + box.w - t : box.x + t) * 1000) / 1000; };
  const Y = (v: number): number => { const t = (v - oy) * sy; return Math.round((flipY ? box.y + box.h - t : box.y + t) * 1000) / 1000; };
  const mirror = flipX !== flipY;
  const segs: PathSegment[] = [];
  let d = "", fill = true, stroke = true, px = 0, py = 0, sx0 = 0, sy0 = 0;
  const flush = (): void => { if (d.trim()) segs.push({ d: d.trim(), fill, stroke }); d = ""; fill = true; stroke = true; };
  const moveTo = (x: number, y: number): void => { d += `M${X(x)} ${Y(y)} `; px = x; py = y; sx0 = x; sy0 = y; };
  const lineTo = (x: number, y: number): void => { d += `L${X(x)} ${Y(y)} `; px = x; py = y; };
  const curveTo = (x1: number, y1: number, x2: number, y2: number, x: number, y: number): void => { d += `C${X(x1)} ${Y(y1)} ${X(x2)} ${Y(y2)} ${X(x)} ${Y(y)} `; px = x; py = y; };
  // An elliptical arc around (cx, cy) with radii (rx, ry) from angle a0 through `sweep` radians (positive: clockwise)
  const arc = (cx: number, cy: number, rx: number, ry: number, a0: number, sweep: number, connect: boolean): void => {
    const pt = (a: number): [number, number] => [cx + rx * Math.cos(a), cy + ry * Math.sin(a)];
    // The arc starts with a line from the pen (ae, at, wa) or a new subpath (al, ar, wr)
    const [x0, y0] = pt(a0);
    if (connect && d) lineTo(x0, y0); else moveTo(x0, y0);
    // Split at half turns so every SVG arc is unambiguous (a full ellipse is two halves)
    const steps = Math.max(1, Math.ceil(Math.abs(sweep) / Math.PI));
    for (let k = 1; k <= steps; k++) {
      const [x, y] = pt(a0 + (sweep * k) / steps);
      const cwise = (sweep > 0) !== mirror;
      d += `A${Math.abs(rx * sx)} ${Math.abs(ry * sy)} 0 0 ${cwise ? 1 : 0} ${X(x)} ${Y(y)} `;
      px = x; py = y;
    }
  };
  // The argument count of each command; values repeat the command
  const arity: Readonly<Record<string, number>> = { m: 2, l: 2, t: 2, r: 2, c: 6, v: 6, qx: 2, qy: 2, ae: 6, al: 6, at: 8, ar: 8, wa: 8, wr: 8 };
  let i = 0;
  while (i < toks.length) {
    const cmd = toks[i++];
    if (typeof cmd !== "string") continue;
    // Commands without arguments: close, end, no fill, no stroke, hints
    if (cmd === "x") { d += "Z "; px = sx0; py = sy0; continue; }
    if (cmd === "e") { flush(); continue; }
    if (cmd === "nf") { fill = false; continue; }
    if (cmd === "ns") { stroke = false; continue; }
    if (cmd === "qb") {
      // A quadratic spline: control points, the last value pair is the end; implied on-curve points between controls
      const pts: [number, number][] = [];
      while (i + 1 < toks.length && typeof toks[i] === "number" && typeof toks[i + 1] === "number") { pts.push([toks[i] as number, toks[i + 1] as number]); i += 2; }
      if (!pts.length) continue;
      const end = pts.pop()!;
      if (!pts.length) { lineTo(end[0], end[1]); continue; }
      for (let k = 0; k < pts.length; k++) {
        const c0 = pts[k]!, next = k + 1 < pts.length ? [(c0[0] + pts[k + 1]![0]) / 2, (c0[1] + pts[k + 1]![1]) / 2] as [number, number] : end;
        d += `Q${X(c0[0])} ${Y(c0[1])} ${X(next[0])} ${Y(next[1])} `; px = next[0]; py = next[1];
      }
      continue;
    }
    const n = arity[cmd];
    if (!n) { while (i < toks.length && typeof toks[i] === "number") i++; continue; }
    // Every group of `n` values is one more application of the command (qx/qy alternate)
    let quadrantX = cmd === "qx";
    while (i + n - 1 < toks.length && typeof toks[i] === "number") {
      const v = toks.slice(i, i + n) as number[];
      if (v.some((x) => typeof x !== "number")) break;
      i += n;
      switch (cmd) {
        case "m": moveTo(v[0]!, v[1]!); break;
        case "t": moveTo(px + v[0]!, py + v[1]!); break;
        case "l": lineTo(v[0]!, v[1]!); break;
        case "r": lineTo(px + v[0]!, py + v[1]!); break;
        case "c": curveTo(v[0]!, v[1]!, v[2]!, v[3]!, v[4]!, v[5]!); break;
        case "v": curveTo(px + v[0]!, py + v[1]!, px + v[2]!, py + v[3]!, px + v[4]!, py + v[5]!); break;
        case "qx": case "qy": {
          // A quarter ellipse to (x, y) leaving horizontally (qx) or vertically (qy); the next one turns the other way
          const [x, y] = [v[0]!, v[1]!], k = 0.5523;
          if (quadrantX) curveTo(px + (x - px) * k, py, x, y - (y - py) * k, x, y);
          else curveTo(px, py + (y - py) * k, x - (x - px) * k, y, x, y);
          quadrantX = !quadrantX;
          break;
        }
        case "ae": case "al": {
          // Centre, radii, start angle and sweep (fd); ae connects with a line, al starts a new subpath
          const rad = (fd: number): number => (fd / FD) * (Math.PI / 180);
          arc(v[0]!, v[1]!, v[2]!, v[3]!, rad(v[4]!), rad(v[5]!), cmd === "ae");
          break;
        }
        default: {
          // at/ar (counter-clockwise) and wa/wr (clockwise): the ellipse in the box, from the start ray to the end ray
          const [l, tp, r, b] = [v[0]!, v[1]!, v[2]!, v[3]!], cx = (l + r) / 2, cy = (tp + b) / 2, rx = (r - l) / 2 || 1, ry = (b - tp) / 2 || 1;
          const a0 = Math.atan2((v[5]! - cy) / ry, (v[4]! - cx) / rx), a1 = Math.atan2((v[7]! - cy) / ry, (v[6]! - cx) / rx);
          const clockwise = cmd === "wa" || cmd === "wr";
          let sweep = clockwise ? a1 - a0 : -(a0 - a1);
          if (clockwise) { while (sweep <= 0) sweep += 2 * Math.PI; } else { while (sweep >= 0) sweep -= 2 * Math.PI; }
          arc(cx, cy, Math.abs(rx), Math.abs(ry), a0, sweep, cmd === "at" || cmd === "wa");
        }
      }
    }
  }
  flush();
  return segs.length ? segs : undefined;
}
