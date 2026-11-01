// Chart XML (DrawingML chart) -> drawing primitives (GridCraft chart::render → Prim). Bar/column (clustered, stacked), line, area, pie/doughnut, scatter.

import type { DrawFont, DrawItem, Drawing } from "@viewdocs/core";
import { heuristicWidth } from "../fonts/font-db.js";
import { colorOf, parseTheme } from "../slides/theme.js";
import { attr, kid, kids, numAttr, path, textOf, type XNode } from "../package/xml.js";
import { formatValue } from "../sheet/numfmt.js";
import { mix } from "../color.js";

interface Series { name: string; cats: string[]; vals: (number | undefined)[]; xs?: (number | undefined)[] | undefined; color?: string | undefined }
interface Group { kind: "bar" | "line" | "area" | "pie" | "doughnut" | "scatter"; horizontal: boolean; grouping: string; series: Series[]; marker?: boolean }

/** Office default theme (charts without a theme of their own). */
const THEME = parseTheme(undefined, undefined);
const PALETTE = ["accent1", "accent2", "accent3", "accent4", "accent5", "accent6"].map((n) => THEME.colors[n]!);
/** Text width estimate for chart labels (GridCraft chart::ApproxMeasure equivalent). */
const m = { measure: (t: string, f: DrawFont): number => heuristicWidth(t, f) };
const FONT = (size: number, bold = false): DrawFont => ({ family: "Calibri", size, bold, italic: false });

function cache(n: XNode | undefined): { idx: number; v: string }[] {
  // Values are read from the chart's cached points (strCache/numCache); the live range is never evaluated
  const c = kid(kid(n, "strRef"), "strCache") ?? kid(kid(n, "numRef"), "numCache") ?? kid(n, "strLit") ?? kid(n, "numLit") ?? kid(n, "strCache") ?? kid(n, "numCache");
  return kids(c, "pt").map((p, i) => ({ idx: numAttr(p, "idx") ?? i, v: textOf(kid(p, "v")) }));
}
function nums(n: XNode | undefined): (number | undefined)[] {
  const c = kid(kid(n, "numRef"), "numCache") ?? kid(n, "numLit");
  // Allocate by point count (capped) and fill present points by index: missing points stay undefined (gaps)
  const count = numAttr(kid(c, "ptCount"), "val") ?? 0;
  const out: (number | undefined)[] = new Array(Math.min(count, 100_000)).fill(undefined);
  for (const p of cache(n)) { const x = Number(p.v); if (p.idx < out.length && Number.isFinite(x)) out[p.idx] = x; }
  return out;
}

function readSeries(g: XNode, kind: Group["kind"]): Series[] {
  // Cap the number of series so a hostile chart cannot create thousands
  return kids(g, "ser").slice(0, 64).map((s) => {
    // Series name, colour and data; scatter uses x/y value lists, others use categories and values
    const name = cache(kid(s, "tx"))[0]?.v ?? "";
    const color = colorOf(kid(kid(s, "spPr"), "solidFill") ? kid(s, "spPr") : undefined, THEME) ?? colorOf(kid(kid(s, "spPr"), "ln") ? kid(kid(s, "spPr"), "ln") : undefined, THEME);
    const fillNode = kid(kid(s, "spPr"), "solidFill");
    const c = fillNode ? colorOf(fillNode, THEME) : color;
    if (kind === "scatter") {
      const xs = nums(kid(s, "xVal")), ys = nums(kid(s, "yVal"));
      return { name, cats: [], vals: ys, xs, color: c };
    }
    const vals = nums(kid(s, "val"));
    const catNode = kid(s, "cat");
    // Category labels aligned by point index
    const cats = new Array<string>(vals.length).fill("");
    for (const p of cache(catNode)) if (p.idx < cats.length) cats[p.idx] = p.v;
    return { name, cats, vals, color: c };
  });
}

function niceScale(min: number, max: number, ticks = 5): { lo: number; hi: number; step: number } {
  if (min === max) { max = min + 1; }
  // "Nice" axis: pick 1, 2, 5 or 10 times a power of ten for the step so ticks are round numbers
  const raw = (max - min) / ticks;
  const mag = Math.pow(10, Math.floor(Math.log10(raw)));
  const norm = raw / mag;
  const step = (norm < 1.5 ? 1 : norm < 3 ? 2 : norm < 7 ? 5 : 10) * mag;
  return { lo: Math.floor(min / step) * step, hi: Math.ceil(max / step) * step, step };
}

/** Renders a chart part to drawing primitives at w × h. */
export function chartDrawing(chartSpace: XNode, w: number, h: number): { readonly drawing: Drawing; readonly title?: string } {
  // The chart is drawn into a flat list of primitives (background, axes, series, legend)
  const items: DrawItem[] = [];
  const chart = kid(chartSpace, "chart");
  const plot = kid(chart, "plotArea");
  items.push({ type: "rect", x: 0, y: 0, w, h, fill: "#ffffff", stroke: "#d9d9d9", strokeWidth: 0.75 });

  const groups: Group[] = [];
  // Detect each chart group in the plot area; several groups make a combo chart
  for (const n of kids(plot)) {
    const t = n.name;
    if (t === "barChart" || t === "bar3DChart") groups.push({ kind: "bar", horizontal: attr(kid(n, "barDir"), "val") === "bar", grouping: attr(kid(n, "grouping"), "val") ?? "clustered", series: readSeries(n, "bar") });
    else if (t === "lineChart" || t === "line3DChart") groups.push({ kind: "line", horizontal: false, grouping: attr(kid(n, "grouping"), "val") ?? "standard", series: readSeries(n, "line"), marker: attr(kid(n, "marker"), "val") !== "0" });
    else if (t === "areaChart" || t === "area3DChart") groups.push({ kind: "area", horizontal: false, grouping: attr(kid(n, "grouping"), "val") ?? "standard", series: readSeries(n, "area") });
    else if (t === "pieChart" || t === "pie3DChart" || t === "ofPieChart") groups.push({ kind: "pie", horizontal: false, grouping: "", series: readSeries(n, "pie") });
    else if (t === "doughnutChart") groups.push({ kind: "doughnut", horizontal: false, grouping: "", series: readSeries(n, "pie") });
    else if (t === "scatterChart" || t === "bubbleChart") groups.push({ kind: "scatter", horizontal: false, grouping: attr(kid(n, "scatterStyle"), "val") ?? "", series: readSeries(n, "scatter") });
  }

  // Title text from the rich text paragraphs
  const titleNode = kid(chart, "title");
  const title = kids(path(titleNode, "tx", "rich"), "p").map((p) => textOf(p)).join(" ").trim() || undefined;
  let top = 8, bottom = h - 8, right = w - 8;
  const left = 8;
  if (title && attr(kid(chart, "autoTitleDeleted"), "val") !== "1") {
    items.push({ type: "text", x: w / 2, y: 22, text: title, font: FONT(14, true), color: "#404040", width: m.measure(title, FONT(14, true)), anchor: "middle" });
    top = 34;
  }
  const allSeries = groups.flatMap((g) => g.series);
  // Unsupported chart types show a placeholder label instead of a blank box
  if (groups.length === 0 || allSeries.length === 0) {
    const t = "Chart type not drawn";
    items.push({ type: "text", x: w / 2, y: h / 2, text: t, font: FONT(11), color: "#808080", width: m.measure(t, FONT(11)), anchor: "middle" });
    return { drawing: { width: w, height: h, items }, ...(title ? { title } : {}) };
  }
  // Series colour: explicit fill first, then the Office palette (lightened after six series)
  const colorFor = (i: number) => allSeries[i]?.color ?? (i < PALETTE.length ? PALETTE[i]! : mix(PALETTE[i % PALETTE.length]!, "#ffffff", 0.35));

  // Legend
  // Legend position decides which side of the plot area it takes
  const legendPos = attr(path(chart, "legend", "legendPos"), "val") ?? (kid(chart, "legend") ? "r" : undefined);
  const pieLike = groups[0]!.kind === "pie" || groups[0]!.kind === "doughnut";
  const legendEntries = pieLike ? groups[0]!.series[0]?.cats.map((c, i) => ({ name: c, color: i < PALETTE.length ? PALETTE[i]! : mix(PALETTE[i % PALETTE.length]!, "#ffffff", 0.4) })) ?? [] : allSeries.map((s, i) => ({ name: s.name || `Series ${i + 1}`, color: colorFor(i) }));
  if (legendPos && legendEntries.length) {
    const lf = FONT(10);
    // Horizontal legend: entries flow left to right until the width runs out
    if (legendPos === "b" || legendPos === "t") {
      let x = left + 8;
      const y = legendPos === "b" ? h - 14 : top + 10;
      for (const e of legendEntries) {
        const tw = m.measure(e.name, lf);
        if (x + tw + 24 > right) break;
        items.push({ type: "rect", x, y: y - 8, w: 9, h: 9, fill: e.color });
        items.push({ type: "text", x: x + 13, y, text: e.name, font: lf, color: "#404040", width: tw });
        x += tw + 26;
      }
      if (legendPos === "b") bottom -= 22; else top += 20;
    } else {
      // Vertical legend: reserve a column on the right sized to the longest label
      const lw = Math.min(140, Math.max(...legendEntries.map((e) => m.measure(e.name, lf))) + 28);
      let y = top + 16;
      for (const e of legendEntries) {
        if (y > bottom) break;
        items.push({ type: "rect", x: right - lw + 4, y: y - 8, w: 9, h: 9, fill: e.color });
        items.push({ type: "text", x: right - lw + 17, y, text: e.name, font: lf, color: "#404040", width: m.measure(e.name, lf) });
        y += 16;
      }
      right -= lw + 4;
    }
  }

  const g0 = groups[0]!;
  // Pie and doughnut: slices proportional to the values, starting at 12 o'clock
  if (pieLike) {
    const s = g0.series[0]!;
    const vals = s.vals.map((v) => Math.max(0, v ?? 0));
    const total = vals.reduce((a, b) => a + b, 0) || 1;
    const cx = (left + right) / 2, cy = (top + bottom) / 2, r = Math.max(10, Math.min(right - left, bottom - top) / 2 - 6);
    // Doughnut hole size is a percentage of the radius
    const inner = g0.kind === "doughnut" ? r * (((numAttr(kid(kids(plot, "doughnutChart")[0], "holeSize"), "val") ?? 50) / 100)) : 0;
    let a0 = -Math.PI / 2;
    vals.forEach((v, i) => {
      const a1 = a0 + (v / total) * Math.PI * 2;
      const pt = (rad: number, a: number) => `${Math.round((cx + rad * Math.cos(a)) * 100) / 100} ${Math.round((cy + rad * Math.sin(a)) * 100) / 100}`;
      // SVG arc flag: use the long way round when the slice is larger than half the circle
      const large = a1 - a0 > Math.PI ? 1 : 0;
      if (v > 0) {
        // A single 100% slice would collapse into zero length: stop just short of a full circle
        const full = v / total > 0.9999;
        const end = full ? a0 + Math.PI * 2 - 0.0001 : a1;
        const d = inner
          ? `M${pt(r, a0)} A${r} ${r} 0 ${large} 1 ${pt(r, end)} L${pt(inner, end)} A${inner} ${inner} 0 ${large} 0 ${pt(inner, a0)} Z`
          : `M${Math.round(cx * 100) / 100} ${Math.round(cy * 100) / 100} L${pt(r, a0)} A${r} ${r} 0 ${large} 1 ${pt(r, end)} Z`;
        items.push({ type: "path", d, fill: i < PALETTE.length ? PALETTE[i]! : mix(PALETTE[i % PALETTE.length]!, "#ffffff", 0.4), stroke: "#ffffff", strokeWidth: 1 });
      }
      a0 = a1;
    });
    return { drawing: { width: w, height: h, items }, ...(title ? { title } : {}) };
  }

  // Axes
  // Horizontal bars swap the roles of the two axes
  const horizontal = g0.kind === "bar" && g0.horizontal;
  // Stacked charts need the per-category sum to size the value axis
  const stacked = g0.grouping === "stacked" || g0.grouping === "percentStacked";
  const percent = g0.grouping === "percentStacked";
  const nCats = Math.max(...allSeries.map((s) => (g0.kind === "scatter" ? 0 : s.vals.length)), 1);
  let vmin = 0, vmax = 0;
  // Scatter charts size the axis from the y values (x is handled separately)
  if (g0.kind === "scatter") {
    const ys = allSeries.flatMap((s) => s.vals.filter((v): v is number => v !== undefined));
    vmin = Math.min(...ys, 0); vmax = Math.max(...ys, 1);
  } else if (stacked) {
    for (let i = 0; i < nCats; i++) {
      let pos = 0, neg = 0;
      for (const s of g0.series) { const v = s.vals[i] ?? 0; if (v >= 0) pos += v; else neg += v; }
      vmax = Math.max(vmax, percent ? 1 : pos); vmin = Math.min(vmin, percent ? 0 : neg);
    }
  } else {
    for (const s of allSeries) for (const v of s.vals) if (v !== undefined) { vmax = Math.max(vmax, v); vmin = Math.min(vmin, v); }
  }
  const scaling = kid(kid(plot, "valAx"), "scaling");
  const userMin = numAttr(kid(scaling, "min"), "val"), userMax = numAttr(kid(scaling, "max"), "val");
  // The axis honours an explicit min/max from the file, otherwise it is derived from the data
  const sc = niceScale(userMin ?? vmin, userMax ?? (vmax === 0 && vmin === 0 ? 1 : vmax));
  const fmtCode = attr(kid(kid(plot, "valAx"), "numFmt"), "formatCode") ?? "General";
  // Tick labels use the axis number format from the file
  const fmt = (v: number) => formatValue(percent ? v : v, percent ? "0%" : fmtCode === "" ? "General" : fmtCode).text;

  const tickFont = FONT(9);
  // Reserve room for the widest tick label
  const labelW = Math.max(...[sc.lo, sc.hi].map((v) => m.measure(fmt(v), tickFont))) + 8;
  const px0 = left + (horizontal ? 8 : labelW), px1 = right - 10;
  const py0 = top + 6, py1 = bottom - (horizontal ? 18 : 22);
  const plotW = Math.max(10, px1 - px0), plotH = Math.max(10, py1 - py0);
  // Value -> pixel position along the value axis
  const valPos = (v: number) => horizontal ? px0 + ((v - sc.lo) / (sc.hi - sc.lo)) * plotW : py1 - ((v - sc.lo) / (sc.hi - sc.lo)) * plotH;

  for (let v = sc.lo; v <= sc.hi + sc.step / 2; v += sc.step) {
    const p = valPos(v);
    if (horizontal) {
      items.push({ type: "line", x1: p, y1: py0, x2: p, y2: py1, color: "#e0e0e0", width: 0.5 });
      items.push({ type: "text", x: p, y: py1 + 12, text: fmt(v), font: tickFont, color: "#595959", width: m.measure(fmt(v), tickFont), anchor: "middle" });
    } else {
      items.push({ type: "line", x1: px0, y1: p, x2: px1, y2: p, color: "#e0e0e0", width: 0.5 });
      items.push({ type: "text", x: px0 - 4, y: p + 3, text: fmt(v), font: tickFont, color: "#595959", width: m.measure(fmt(v), tickFont), anchor: "end" });
    }
  }
  // The zero line (or the lowest tick if all values are positive) is drawn as the category axis
  const zero = valPos(Math.min(Math.max(0, sc.lo), sc.hi));
  items.push(horizontal ? { type: "line", x1: zero, y1: py0, x2: zero, y2: py1, color: "#808080", width: 0.75 } : { type: "line", x1: px0, y1: zero, x2: px1, y2: zero, color: "#808080", width: 0.75 });

  if (g0.kind === "scatter") {
    const xsAll = allSeries.flatMap((s) => (s.xs ?? []).filter((v): v is number => v !== undefined));
    // Scatter x axis gets its own scale
    const xs = niceScale(Math.min(...xsAll, 0), Math.max(...xsAll, 1));
    const xPos = (v: number) => px0 + ((v - xs.lo) / (xs.hi - xs.lo)) * plotW;
    for (let v = xs.lo; v <= xs.hi + xs.step / 2; v += xs.step) items.push({ type: "text", x: xPos(v), y: py1 + 14, text: String(Math.round(v * 1000) / 1000), font: tickFont, color: "#595959", width: 10, anchor: "middle" });
    allSeries.forEach((s, si) => {
      const pts = s.vals.map((y, i) => [s.xs?.[i], y] as const).filter((p): p is readonly [number, number] => p[0] !== undefined && p[1] !== undefined);
      // scatterStyle with "line" connects the points
      const lineMode = (g0.grouping || "").includes("line");
      if (lineMode && pts.length > 1) items.push({ type: "path", d: pts.map(([x, y], i) => `${i ? "L" : "M"}${xPos(x).toFixed(2)} ${valPos(y).toFixed(2)}`).join(" "), stroke: colorFor(si), strokeWidth: 1.75 });
      for (const [x, y] of pts) items.push({ type: "rect", x: xPos(x) - 3, y: valPos(y) - 3, w: 6, h: 6, fill: colorFor(si), radius: 3 });
    });
    return { drawing: { width: w, height: h, items }, ...(title ? { title } : {}) };
  }

  // Category labels come from the first series that has them, otherwise 1..N
  const cats = allSeries.find((s) => s.cats.some(Boolean))?.cats ?? Array.from({ length: nCats }, (_, i) => String(i + 1));
  // Each category gets an equal band of the axis
  const band = (horizontal ? plotH : plotW) / nCats;
  const catPos = (i: number) => (horizontal ? py0 + band * (nCats - 1 - i) : px0 + band * i);
  const lf = tickFont;
  // Skip labels when they would overlap their neighbours
  const skip = Math.max(1, Math.ceil(Math.max(...cats.map((c) => m.measure(c, lf)), 1) / Math.max(band, 1)));
  cats.forEach((c, i) => {
    if (i % skip) return;
    if (horizontal) items.push({ type: "text", x: px0 - 4, y: catPos(i) + band / 2 + 3, text: c, font: lf, color: "#595959", width: m.measure(c, lf), anchor: "end" });
    else items.push({ type: "text", x: catPos(i) + band / 2, y: py1 + 14, text: c, font: lf, color: "#595959", width: m.measure(c, lf), anchor: "middle" });
  });

  // Combo charts continue the colour sequence across groups
  let seriesIndex = 0;
  for (const g of groups) {
    const base = seriesIndex;
    // Bars: clustered series sit side by side, stacked series pile up inside one bar
    if (g.kind === "bar") {
      const n = g.series.length;
      // gapWidth is the space between bars as a percentage of the bar width
      const gap = (numAttr(kid(kids(plot).find((k) => k.name.startsWith("bar")), "gapWidth"), "val") ?? 150) / 100;
      const stack = g.grouping === "stacked" || g.grouping === "percentStacked";
      const barW = stack ? band / (1 + gap) : band / (n + gap);
      for (let i = 0; i < nCats; i++) {
        let pos = 0, neg = 0;
        // 100% stacked charts normalise each category to its total
        const tot = percent ? g.series.reduce((a, s) => a + Math.abs(s.vals[i] ?? 0), 0) || 1 : 1;
        g.series.forEach((s, si) => {
          const raw = s.vals[i];
          if (raw === undefined) return;
          const v = percent ? raw / tot : raw;
          // Positive and negative values stack in opposite directions from zero
          const from = stack ? (v >= 0 ? pos : neg) : 0, to = from + v;
          if (stack) { if (v >= 0) pos = to; else neg = to; }
          // Convert the value span to pixel positions along the value axis
          const a = valPos(from), b = valPos(to);
          // Offset inside the category band: centred for stacked bars, side by side for clustered ones
          const off = stack ? (band - barW) / 2 : (band - barW * n) / 2 + barW * si;
          const col = colorFor(base + si);
          if (horizontal) items.push({ type: "rect", x: Math.min(a, b), y: catPos(i) + off, w: Math.abs(b - a), h: barW, fill: col });
          else items.push({ type: "rect", x: catPos(i) + off, y: Math.min(a, b), w: barW, h: Math.abs(b - a), fill: col });
        });
      }
    // Lines connect category centres; gaps (missing values) break the line
    } else if (g.kind === "line" || g.kind === "area") {
      g.series.forEach((s, si) => {
        const col = colorFor(base + si);
        const pts = s.vals.map((v, i) => (v === undefined ? undefined : ([px0 + band * i + band / 2, valPos(v)] as const)));
        let d = "", pen = false;
        // Lift the pen across missing points so gaps are not bridged
        for (const p of pts) { if (!p) { pen = false; continue; } d += `${pen ? "L" : "M"}${p[0].toFixed(2)} ${p[1].toFixed(2)} `; pen = true; }
        // Areas fill down to the zero line, semi-transparent so overlapping series stay visible
        if (g.kind === "area") {
          const real = pts.filter((p): p is readonly [number, number] => !!p);
          if (real.length > 1) items.push({ type: "path", d: `M${real[0]![0]} ${zero} ${real.map((p) => `L${p[0].toFixed(2)} ${p[1].toFixed(2)}`).join(" ")} L${real[real.length - 1]![0]} ${zero} Z`, fill: col + "99", stroke: col, strokeWidth: 1 });
        } else {
          if (d) items.push({ type: "path", d: d.trim(), stroke: col, strokeWidth: 2 });
          if (g.marker) for (const p of pts) if (p) items.push({ type: "rect", x: p[0] - 2.5, y: p[1] - 2.5, w: 5, h: 5, fill: col, radius: 2.5 });
        }
      });
    }
    seriesIndex += g.series.length;
  }
  return { drawing: { width: w, height: h, items }, ...(title ? { title } : {}) };
}
