// Preset geometry -> polygon/path helpers.

export type Pt = [number, number];

const star = (n: number, inner: number): Pt[] => {
  // Normalised (0..1) polygon points, scaled to the shape's box when drawn
  const out: Pt[] = [];
  for (let i = 0; i < n * 2; i++) {
    // Even points sit on the outer radius, odd ones on the inner radius
    const r = i % 2 === 0 ? 0.5 : 0.5 * inner;
    // Start at the top (-90 degrees) and step half a point each time
    const a = -Math.PI / 2 + (i * Math.PI) / n;
    out.push([0.5 + r * Math.cos(a), 0.5 + r * Math.sin(a)]);
  }
  return out;
};
const regular = (n: number): Pt[] => Array.from({ length: n }, (_, i) => {
  const a = -Math.PI / 2 + (i * 2 * Math.PI) / n;
  return [0.5 + 0.5 * Math.cos(a), 0.5 + 0.5 * Math.sin(a)] as Pt;
});

export const POLY: Record<string, Pt[]> = {
  triangle: [[0.5, 0], [1, 1], [0, 1]],
  rtTriangle: [[0, 0], [0, 1], [1, 1]],
  diamond: [[0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]],
  flowChartDecision: [[0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]],
  parallelogram: [[0.25, 0], [1, 0], [0.75, 1], [0, 1]],
  flowChartData: [[0.2, 0], [1, 0], [0.8, 1], [0, 1]],
  trapezoid: [[0.2, 0], [0.8, 0], [1, 1], [0, 1]],
  hexagon: [[0.25, 0], [0.75, 0], [1, 0.5], [0.75, 1], [0.25, 1], [0, 0.5]],
  pentagon: regular(5),
  octagon: [[0.3, 0], [0.7, 0], [1, 0.3], [1, 0.7], [0.7, 1], [0.3, 1], [0, 0.7], [0, 0.3]],
  homePlate: [[0, 0], [0.75, 0], [1, 0.5], [0.75, 1], [0, 1]],
  chevron: [[0, 0], [0.7, 0], [1, 0.5], [0.7, 1], [0, 1], [0.3, 0.5]],
  rightArrow: [[0, 0.3], [0.6, 0.3], [0.6, 0], [1, 0.5], [0.6, 1], [0.6, 0.7], [0, 0.7]],
  leftArrow: [[1, 0.3], [0.4, 0.3], [0.4, 0], [0, 0.5], [0.4, 1], [0.4, 0.7], [1, 0.7]],
  upArrow: [[0.3, 1], [0.3, 0.4], [0, 0.4], [0.5, 0], [1, 0.4], [0.7, 0.4], [0.7, 1]],
  downArrow: [[0.3, 0], [0.3, 0.6], [0, 0.6], [0.5, 1], [1, 0.6], [0.7, 0.6], [0.7, 0]],
  plus: [[0.35, 0], [0.65, 0], [0.65, 0.35], [1, 0.35], [1, 0.65], [0.65, 0.65], [0.65, 1], [0.35, 1], [0.35, 0.65], [0, 0.65], [0, 0.35], [0.35, 0.35]],
  mathPlus: [[0.35, 0], [0.65, 0], [0.65, 0.35], [1, 0.35], [1, 0.65], [0.65, 0.65], [0.65, 1], [0.35, 1], [0.35, 0.65], [0, 0.65], [0, 0.35], [0.35, 0.35]],
  star4: star(4, 0.4), star5: star(5, 0.4), star6: star(6, 0.5), star8: star(8, 0.7),
};

export const LINES = new Set(["line", "straightConnector1", "bentConnector2", "bentConnector3", "curvedConnector3"]);
export const ROUND = new Set(["roundRect", "flowChartTerminator", "round1Rect", "round2SameRect", "round2DiagRect", "flowChartAlternateProcess"]);
export const ELLIPSE = new Set(["ellipse", "flowChartConnector", "donut", "flowChartOr"]);

export function polyPath(pts: Pt[], x: number, y: number, w: number, h: number, rot: number, flipH: boolean, flipV: boolean): string {
  // Rotation happens about the shape centre, after flipping
  const cx = x + w / 2, cy = y + h / 2;
  // Degrees -> radians
  const r = (rot * Math.PI) / 180, cos = Math.cos(r), sin = Math.sin(r);
  const num = (n: number) => Math.round(n * 100) / 100;
  return pts.map(([u, v], i) => {
    // Normalised point -> slide coordinates, with horizontal/vertical flips
    let px = x + (flipH ? 1 - u : u) * w, py = y + (flipV ? 1 - v : v) * h;
    // Rotate around the centre
    if (rot) { const dx = px - cx, dy = py - cy; px = cx + dx * cos - dy * sin; py = cy + dx * sin + dy * cos; }
    return `${i ? "L" : "M"}${num(px)} ${num(py)}`;
  }).join(" ") + " Z";
}

export function ellipsePath(x: number, y: number, w: number, h: number): string {
  // An ellipse as two SVG arcs (a single arc cannot draw a full circle)
  const rx = w / 2, ry = h / 2, cx = x + rx, cy = y + ry;
  const n = (v: number) => Math.round(v * 100) / 100;
  return `M${n(cx - rx)} ${n(cy)} A${n(rx)} ${n(ry)} 0 1 0 ${n(cx + rx)} ${n(cy)} A${n(rx)} ${n(ry)} 0 1 0 ${n(cx - rx)} ${n(cy)} Z`;
}
