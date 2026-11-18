// Preset geometries of worksheet shapes that need their adjust values: cylinders, arcs, callouts with a movable pointer and
// elbow/curved connectors. Every function works in an unrotated rectangle; flips and rotation are applied by the caller.

import { ellipsePath } from "../slides/shapes.js";

/** An unrotated rectangle in drawing px. */
export interface Rect { readonly x: number; readonly y: number; readonly w: number; readonly h: number }
/** Adjust values by name as the file states them (e.g. 25000 for 25%). */
export type Adjusts = Readonly<Record<string, number>>;

/** One path of a preset and whether it is filled, stroked or both. */
export interface GeoPart { readonly d: string; readonly fill: boolean; readonly stroke: boolean }

/** Rounds to two decimals for compact path data. */
const n = (v: number): number => Math.round(v * 100) / 100;
/** An adjust value as a fraction (100000 = 1), or the preset's default. */
const frac = (a: Adjusts, name: string, dflt: number): number => (a[name] ?? dflt) / 100000;

/** Cylinder ("can"): a body with an elliptical top and bottom; the top ellipse height comes from adj (25% by default). */
function can(r: Rect, a: Adjusts): GeoPart[] {
  // Top ellipse radius: adj of the shorter side, halved, never more than half the height
  const ry = Math.min(r.h / 2, Math.min(r.w, r.h) * frac(a, "adj", 25000) / 2);
  const rx = r.w / 2, top = r.y + ry, bottom = r.y + r.h - ry, right = r.x + r.w;
  return [
    // Silhouette: over the top, down the right side, under the bottom, up the left side
    { d: `M${n(r.x)} ${n(top)} A${n(rx)} ${n(ry)} 0 0 1 ${n(right)} ${n(top)} L${n(right)} ${n(bottom)} A${n(rx)} ${n(ry)} 0 0 1 ${n(r.x)} ${n(bottom)} Z`, fill: true, stroke: true },
    // Front edge of the top face
    { d: `M${n(r.x)} ${n(top)} A${n(rx)} ${n(ry)} 0 0 0 ${n(right)} ${n(top)}`, fill: false, stroke: true },
  ];
}

/** Point on the ellipse inscribed in a rectangle at an angle in degrees (clockwise from 3 o'clock). */
function onEllipse(r: Rect, deg: number): [number, number] {
  const t = (deg * Math.PI) / 180;
  return [r.x + r.w / 2 + (r.w / 2) * Math.cos(t), r.y + r.h / 2 + (r.h / 2) * Math.sin(t)];
}

/** Arc: the part of the inscribed ellipse from adj1 to adj2 (60000ths of a degree, default 270° to 0°), clockwise. */
function arc(r: Rect, a: Adjusts): GeoPart[] {
  const a1 = (a.adj1 ?? 16200000) / 60000, a2 = (a.adj2 ?? 0) / 60000;
  // Clockwise sweep from start to end, in (0, 360]
  const sweep = ((a2 - a1) % 360 + 360) % 360 || 360;
  const [x1, y1] = onEllipse(r, a1), [x2, y2] = onEllipse(r, a2);
  const big = sweep > 180 ? 1 : 0;
  const rx = n(r.w / 2), ry = n(r.h / 2);
  // A full 360° sweep would collapse to a point as one SVG arc; use two halves for it
  const arcPath = sweep >= 359.99
    ? `M${n(x1)} ${n(y1)} A${rx} ${ry} 0 1 1 ${n(r.x + r.w - (x1 - r.x))} ${n(r.y + r.h - (y1 - r.y))} A${rx} ${ry} 0 1 1 ${n(x1)} ${n(y1)}`
    : `M${n(x1)} ${n(y1)} A${rx} ${ry} 0 ${big} 1 ${n(x2)} ${n(y2)}`;
  return [
    // Filled form is the pie wedge through the centre; the outline is the arc alone
    { d: `${arcPath} L${n(r.x + r.w / 2)} ${n(r.y + r.h / 2)} Z`, fill: true, stroke: false },
    { d: arcPath, fill: false, stroke: true },
  ];
}

/** Rectangle callouts (wedgeRectCallout): a rectangle with a triangular pointer toward (adj1, adj2) from the centre. */
function wedgeRect(r: Rect, a: Adjusts): GeoPart[] {
  // Pointer tip relative to the centre, in px
  const dx = r.w * frac(a, "adj1", -20833), dy = r.h * frac(a, "adj2", 62500);
  const tx = r.x + r.w / 2 + dx, ty = r.y + r.h / 2 + dy;
  // The pointer sits on the edge the tip is closest to (compare the tip's distance in aspect-corrected terms)
  const horizontal = Math.abs(dy) > Math.abs(dx * r.h / (r.w || 1));
  const right = r.x + r.w, bottom = r.y + r.h;
  // Pointer base spans 2/12 to 5/12 of an edge on the near side of the centre and 7/12 to 10/12 on the far side
  const x1 = r.x + r.w * (dx > 0 ? 7 : 2) / 12, x2 = r.x + r.w * (dx > 0 ? 10 : 5) / 12;
  const y1 = r.y + r.h * (dy > 0 ? 7 : 2) / 12, y2 = r.y + r.h * (dy > 0 ? 10 : 5) / 12;
  const p: [number, number][] = [[r.x, r.y]];
  // Top edge, left to right (pointer when the tip is above)
  if (horizontal && dy < 0) p.push([x1, r.y], [tx, ty], [x2, r.y]);
  p.push([right, r.y]);
  // Right edge, top to bottom
  if (!horizontal && dx > 0) p.push([right, y1], [tx, ty], [right, y2]);
  p.push([right, bottom]);
  // Bottom edge, right to left
  if (horizontal && dy > 0) p.push([x2, bottom], [tx, ty], [x1, bottom]);
  p.push([r.x, bottom]);
  // Left edge, bottom to top
  if (!horizontal && dx < 0) p.push([r.x, y2], [tx, ty], [r.x, y1]);
  return [{ d: p.map(([x, y], i) => `${i ? "L" : "M"}${n(x)} ${n(y)}`).join(" ") + " Z", fill: true, stroke: true }];
}

/** Line callouts (borderCallout1-3, callout1-3, accent variants): a rectangle plus a leader line through up to four points. */
function lineCallout(r: Rect, a: Adjusts, count: number, bordered: boolean): GeoPart[] {
  // Defaults of the one-, two- and three-segment callouts: (y, x) pairs in percent of the height/width
  const defaults = count === 1 ? [[18750, -8333], [112500, -38333]]
    : count === 2 ? [[18750, -8333], [18750, -16667], [112500, -46667]]
    : [[18750, -8333], [18750, -16667], [112500, -16667], [112500, -46667]];
  // Leader line: one (x, y) point per default pair, each overridable by its adj values
  const pts = defaults.map(([dy, dx], i) => `${i ? "L" : "M"}${n(r.x + r.w * frac(a, `adj${i * 2 + 2}`, dx!))} ${n(r.y + r.h * frac(a, `adj${i * 2 + 1}`, dy!))}`).join(" ");
  // The box (outlined only for the bordered kinds) and the leader line on top
  return [
    { d: `M${n(r.x)} ${n(r.y)} L${n(r.x + r.w)} ${n(r.y)} L${n(r.x + r.w)} ${n(r.y + r.h)} L${n(r.x)} ${n(r.y + r.h)} Z`, fill: true, stroke: bordered },
    { d: pts, fill: false, stroke: true },
  ];
}

/** Cloud callout: the cloud (drawn as an ellipse) plus three shrinking bubbles toward the pointer at (adj1, adj2). */
function cloudCallout(r: Rect, a: Adjusts): GeoPart[] {
  const parts: GeoPart[] = [{ d: ellipsePath(r.x, r.y, r.w, r.h), fill: true, stroke: true }];
  const cx = r.x + r.w / 2, cy = r.y + r.h / 2;
  const dx = r.w * frac(a, "adj1", -20833), dy = r.h * frac(a, "adj2", 62500);
  // Where the line from the centre to the tip leaves the ellipse, as a fraction of that line (>= 1 means the tip is inside)
  const edge = 1 / Math.sqrt((dx / (r.w / 2 || 1)) ** 2 + (dy / (r.h / 2 || 1)) ** 2 || 1);
  if (edge >= 1) return parts;
  const small = Math.min(r.w, r.h);
  // Three bubbles at growing distances from the cloud, each smaller than the last
  [[0.3, 0.1], [0.65, 0.065], [1, 0.04]].forEach(([at, size]) => {
    const t = edge + (1 - edge) * at!, rad = small * size!;
    parts.push({ d: ellipsePath(cx + dx * t - rad, cy + dy * t - rad * 0.8, rad * 2, rad * 1.6), fill: true, stroke: true });
  });
  return parts;
}

/** The parts of a preset that needs adjust values (undefined for presets drawn by the generic polygon/ellipse/rectangle code). */
export function presetParts(prst: string, r: Rect, a: Adjusts): GeoPart[] | undefined {
  // Pick the builder by preset name; the accent variants share their plain kind's geometry
  switch (prst) {
    // Solids, arcs and callouts with a movable pointer
    case "can": return can(r, a);
    case "arc": return arc(r, a);
    case "wedgeRectCallout": case "wedgeRoundRectCallout": return wedgeRect(r, a);
    case "cloudCallout": return cloudCallout(r, a);
    case "borderCallout1": return lineCallout(r, a, 1, true);
    // Callouts with a leader line: 1, 2 or 3 segments; "border" kinds outline the box
    case "callout1": case "accentCallout1": return lineCallout(r, a, 1, false);
    case "accentBorderCallout1": return lineCallout(r, a, 1, true);
    case "borderCallout2": return lineCallout(r, a, 2, true);
    case "callout2": case "accentCallout2": return lineCallout(r, a, 2, false);
    case "accentBorderCallout2": return lineCallout(r, a, 2, true);
    case "borderCallout3": return lineCallout(r, a, 3, true);
    case "callout3": case "accentCallout3": return lineCallout(r, a, 3, false);
    case "accentBorderCallout3": return lineCallout(r, a, 3, true);
    default: return undefined;
  }
}

/** A connector's path with its end tangents (the two first and two last points) for arrowheads. */
export interface ConnectorGeo { readonly d: string; readonly p0: [number, number]; readonly p1: [number, number]; readonly pn1: [number, number]; readonly pn: [number, number] }

/** Elbow connector as a polyline from corner to corner. */
function polyline(pts: [number, number][]): ConnectorGeo {
  return { d: pts.map(([x, y], i) => `${i ? "L" : "M"}${n(x)} ${n(y)}`).join(" "), p0: pts[0]!, p1: pts[1]!, pn1: pts[pts.length - 2]!, pn: pts[pts.length - 1]! };
}

/** Bent and curved connectors from the top-left to the bottom-right corner (undefined for straight lines and unknown kinds). */
export function connectorGeo(prst: string, r: Rect, a: Adjusts): ConnectorGeo | undefined {
  const l = r.x, t = r.y, rt = r.x + r.w, b = r.y + r.h;
  switch (prst) {
    // One bend: across, then down
    case "bentConnector2": return polyline([[l, t], [rt, t], [rt, b]]);
    // Two bends: across to adj1 of the width, down, across
    case "bentConnector3": { const x1 = l + r.w * frac(a, "adj1", 50000); return polyline([[l, t], [x1, t], [x1, b], [rt, b]]); }
    // Three bends: adj1 of the width, adj2 of the height
    case "bentConnector4": {
      const x1 = l + r.w * frac(a, "adj1", 50000), y2 = t + r.h * frac(a, "adj2", 50000);
      return polyline([[l, t], [x1, t], [x1, y2], [rt, y2], [rt, b]]);
    }
    // Four bends
    case "bentConnector5": {
      const x1 = l + r.w * frac(a, "adj1", 50000), y2 = t + r.h * frac(a, "adj2", 50000), x3 = l + r.w * frac(a, "adj3", 50000);
      return polyline([[l, t], [x1, t], [x1, y2], [x3, y2], [x3, b], [rt, b]]);
    }
    // Quarter curve: leaves horizontally, arrives vertically
    case "curvedConnector2": return { d: `M${n(l)} ${n(t)} C${n(l + r.w / 2)} ${n(t)} ${n(rt)} ${n(t + r.h / 2)} ${n(rt)} ${n(b)}`, p0: [l, t], p1: [l + r.w / 2, t], pn1: [rt, t + r.h / 2], pn: [rt, b] };
    // S curve through the middle at adj1 of the width
    case "curvedConnector3": {
      const x2 = l + r.w * frac(a, "adj1", 50000), x1 = (l + x2) / 2, x3 = (rt + x2) / 2, mid = t + r.h / 2;
      return { d: `M${n(l)} ${n(t)} C${n(x1)} ${n(t)} ${n(x2)} ${n(t + r.h / 4)} ${n(x2)} ${n(mid)} C${n(x2)} ${n(t + r.h * 3 / 4)} ${n(x3)} ${n(b)} ${n(rt)} ${n(b)}`, p0: [l, t], p1: [x1, t], pn1: [x3, b], pn: [rt, b] };
    }
    default: return undefined;
  }
}
