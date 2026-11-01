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
  star4: star(4, 0.4), star5: star(5, 0.4), star6: star(6, 0.5), star7: star(7, 0.55), star8: star(8, 0.7), star10: star(10, 0.75),
  star12: star(12, 0.75), star16: star(16, 0.8), star24: star(24, 0.85), star32: star(32, 0.88),
  heptagon: regular(7), decagon: regular(10), dodecagon: regular(12),
  flowChartMerge: [[0, 0], [1, 0], [0.5, 1]], flowChartOfflineStorage: [[0, 0], [1, 0], [0.5, 1]], flowChartExtract: [[0.5, 0], [1, 1], [0, 1]],
  flowChartManualInput: [[0, 0.2], [1, 0], [1, 1], [0, 1]], flowChartManualOperation: [[0, 0], [1, 0], [0.8, 1], [0.2, 1]],
  flowChartPreparation: [[0.2, 0], [0.8, 0], [1, 0.5], [0.8, 1], [0.2, 1], [0, 0.5]], flowChartPunchedCard: [[0.2, 0], [1, 0], [1, 1], [0, 1], [0, 0.2]],
  flowChartSort: [[0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]], flowChartCollate: [[0, 0], [1, 0], [0, 1], [1, 1]],
  flowChartDocument: [[0, 0], [1, 0], [1, 0.83], [0.75, 0.75], [0.5, 0.83], [0.25, 0.92], [0, 0.83]],
  flowChartMultidocument: [[0.1, 0], [1, 0], [1, 0.75], [0.75, 0.7], [0.5, 0.78], [0.25, 0.86], [0, 0.78], [0, 0.1], [0.1, 0.1]],
  flowChartDelay: [[0, 0], [0.5, 0], [0.8, 0.07], [0.97, 0.3], [1, 0.5], [0.97, 0.7], [0.8, 0.93], [0.5, 1], [0, 1]],
  flowChartDisplay: [[0.17, 0], [0.83, 0], [1, 0.5], [0.83, 1], [0.17, 1], [0, 0.5]],
  snip1Rect: [[0, 0], [0.83, 0], [1, 0.17], [1, 1], [0, 1]], snip2SameRect: [[0.17, 0], [0.83, 0], [1, 0.17], [1, 1], [0, 1], [0, 0.17]],
  snip2DiagRect: [[0, 0], [0.83, 0], [1, 0.17], [1, 1], [0.17, 1], [0, 0.83]], snipRoundRect: [[0.1, 0], [0.83, 0], [1, 0.17], [1, 1], [0, 1], [0, 0.1]],
  foldedCorner: [[0, 0], [1, 0], [1, 0.83], [0.83, 1], [0, 1]], plaque: [[0.1, 0], [0.9, 0], [1, 0.1], [1, 0.9], [0.9, 1], [0.1, 1], [0, 0.9], [0, 0.1]],
  leftRightArrow: [[0, 0.5], [0.2, 0], [0.2, 0.25], [0.8, 0.25], [0.8, 0], [1, 0.5], [0.8, 1], [0.8, 0.75], [0.2, 0.75], [0.2, 1]],
  upDownArrow: [[0.5, 0], [1, 0.2], [0.75, 0.2], [0.75, 0.8], [1, 0.8], [0.5, 1], [0, 0.8], [0.25, 0.8], [0.25, 0.2], [0, 0.2]],
  quadArrow: [[0.5, 0], [0.65, 0.15], [0.57, 0.15], [0.57, 0.43], [0.85, 0.43], [0.85, 0.35], [1, 0.5], [0.85, 0.65], [0.85, 0.57], [0.57, 0.57], [0.57, 0.85], [0.65, 0.85], [0.5, 1], [0.35, 0.85], [0.43, 0.85], [0.43, 0.57], [0.15, 0.57], [0.15, 0.65], [0, 0.5], [0.15, 0.35], [0.15, 0.43], [0.43, 0.43], [0.43, 0.15], [0.35, 0.15]],
  notchedRightArrow: [[0, 0.3], [0.6, 0.3], [0.6, 0], [1, 0.5], [0.6, 1], [0.6, 0.7], [0, 0.7], [0.12, 0.5]],
  stripedRightArrow: [[0.12, 0.3], [0.6, 0.3], [0.6, 0], [1, 0.5], [0.6, 1], [0.6, 0.7], [0.12, 0.7]],
  rightArrowCallout: [[0, 0], [0.65, 0], [0.65, 0.35], [0.8, 0.35], [0.8, 0.2], [1, 0.5], [0.8, 0.8], [0.8, 0.65], [0.65, 0.65], [0.65, 1], [0, 1]],
  wedgeRectCallout: [[0, 0], [1, 0], [1, 0.75], [0.4, 0.75], [0.2, 1], [0.25, 0.75], [0, 0.75]],
  wedgeRoundRectCallout: [[0, 0], [1, 0], [1, 0.75], [0.4, 0.75], [0.2, 1], [0.25, 0.75], [0, 0.75]],
  lightningBolt: [[0.39, 0], [0.62, 0.3], [0.53, 0.35], [0.83, 0.62], [0.72, 0.67], [1, 1], [0.48, 0.73], [0.6, 0.68], [0.18, 0.42], [0.3, 0.38], [0, 0.18]],
  heart: [[0.5, 0.25], [0.65, 0.05], [0.85, 0.02], [1, 0.18], [0.98, 0.42], [0.5, 1], [0.02, 0.42], [0, 0.18], [0.15, 0.02], [0.35, 0.05]],
  irregularSeal1: [[0.5, 0], [0.62, 0.25], [0.88, 0.12], [0.8, 0.38], [1, 0.5], [0.8, 0.62], [0.92, 0.9], [0.62, 0.78], [0.5, 1], [0.38, 0.78], [0.1, 0.9], [0.2, 0.62], [0, 0.5], [0.2, 0.38], [0.12, 0.12], [0.38, 0.25]],
  irregularSeal2: [[0.45, 0], [0.6, 0.22], [0.9, 0.08], [0.78, 0.35], [1, 0.45], [0.8, 0.6], [0.95, 0.9], [0.62, 0.78], [0.48, 1], [0.35, 0.8], [0.05, 0.92], [0.18, 0.62], [0, 0.48], [0.2, 0.35], [0.08, 0.1], [0.32, 0.22]],
  halfFrame: [[0, 0], [1, 0], [0.75, 0.25], [0.25, 0.25], [0.25, 0.75], [0, 1]], corner: [[0, 0], [0.3, 0], [0.3, 0.7], [1, 0.7], [1, 1], [0, 1]],
  diagStripe: [[0, 0.5], [0.5, 0], [1, 0], [0, 1]], triangleUp: [[0.5, 0], [1, 1], [0, 1]],
};

export const LINES = new Set(["line", "straightConnector1", "bentConnector2", "bentConnector3", "curvedConnector3"]);
export const ROUND = new Set(["roundRect", "flowChartTerminator", "round1Rect", "round2SameRect", "round2DiagRect", "flowChartAlternateProcess", "bevel", "frame", "flowChartPredefinedProcess", "flowChartInternalStorage"]);
export const ELLIPSE = new Set(["ellipse", "flowChartConnector", "donut", "flowChartOr", "flowChartSummingJunction", "wedgeEllipseCallout", "cloudCallout", "cloud", "teardrop", "pie", "chord", "blockArc", "smileyFace", "noSmoking", "can", "flowChartMagneticDisk", "flowChartMagneticDrum", "moon", "sun"]);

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
