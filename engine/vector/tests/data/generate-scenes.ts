// Writes scenes.json: one small VectorCraft file per option, and the pixels v1.0 draws for it (every tenth, from 5).
// Run in a v1.0 checkout: npx vite-node <this file> <where to write scenes.json>
import { writeFileSync } from "node:fs";

const v1 = process.cwd();
const { createTsEngine } = await import(v1 + "/packages/engine-ts/src/index.ts");
const { readFontPack } = await import(v1 + "/packages/node/src/fonts.ts");
const { limitsFor } = await import(v1 + "/packages/core/src/index.ts");

// Colours, paints and appearance items
const rgb = (r: number, g: number, b: number) => ({ model: "rgb", r: r / 255, g: g / 255, b: b / 255 });
const solid = (r: number, g: number, b: number) => ({ type: "solid", color: rgb(r, g, b) });
const fill = (paint: any, more = {}) => ({ kind: "fill", paint, opacity: 1, visible: true, ...more });
const stroke = (paint: any, width: number, more = {}) => ({ kind: "stroke", paint, width, opacity: 1, visible: true, ...more });
const stop = (offset: number, color: any, midpoint = 0.5, opacity = 1) => ({ offset, color, opacity, midpoint });
const ramp = [stop(0, rgb(255, 0, 0)), stop(0.6, rgb(0, 200, 0)), stop(1, rgb(0, 0, 255))];
const gradient = (kind: string, more = {}, stops = ramp, how = {}) => ({ type: "gradient", gradient: { kind, stops, ...how }, angle: 0, ...more });
const [red, blue, black, grey] = [solid(230, 40, 30), solid(20, 60, 220), solid(0, 0, 0), solid(120, 120, 120)];

// Nodes
const node = (kind: any, items: any[] = [], more: any = {}) =>
  ({ visible: true, opacity: 1, blend: "Normal", kind, ...more, appearance: { items, effects: more.effects ?? [] } });
const subpath = (points: number[][], closed: boolean) => ({ closed, anchors: points.map(([x, y]) => ({ p: { x, y } })) });
const path = (points: number[][], closed: boolean, items: any[], more = {}, kind = {}) =>
  node({ type: "path", path: { subpaths: [subpath(points, closed)] }, rule: "NonZero", ...kind }, items, more);
const box = (x0: number, y0: number, x1: number, y1: number, items: any[], more = {}) =>
  path([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true, items, more);
const star = (cx: number, cy: number, r: number) =>
  [0, 2, 4, 1, 3].map((k) => [cx + r * Math.sin((k * 2 * Math.PI) / 5), cy - r * Math.cos((k * 2 * Math.PI) / 5)]);
const blend = (a: any, b: any, spec: any) => node({ type: "blend", children: [a, b], spec });
const text = (s: string, style = {}, record = {}) => node({
  type: "text", kind: { kind: "point" }, xf: [1, 0, 0, 1, 20, 100],
  runs: [{ text: s, style: { font_family: "Liberation Sans", size: 40, fill: black, ...style } }], ...record,
});
const area = { kind: "area", frame: { subpaths: [subpath([[0, 0], [160, 0], [160, 90], [0, 90]], true)] } };
const geom = (more = {}) => ({ geom: { start: { x: 100, y: 100 }, end: { x: 180, y: 130 }, aspect: 1, ...more } });
const flood = (paint: any) => [box(0, 0, 200, 200, [fill(paint)])];
const shadow = (more = {}) => ({ id: "stylize.dropShadow", visible: true, params: { x: 60, y: 10, blur: 6, opacity: 80, mode: "normal", color: "#204080", ...more } });
const half = { type: "path", path: { subpaths: [subpath([[60, 60], [140, 60], [140, 140], [60, 140]], true)] }, rule: "NonZero" };
const maskArt = node(half, [fill(solid(190, 190, 190))]);
const scaled = (nodes: any[]) => ({
  layers: [node({ type: "symbolinstance", symbol: "s", xf: [2, 0, 0, 2, 10, 10] })],
  symbols: [{ name: "s", art: node({ type: "group", children: nodes }) }],
});
const tile = (name: string, xf?: number[]) => ({ type: "pattern", pattern: name, ...(xf ? { xf } : {}) });
const hatch = { name: "h", tile: { x0: 0, y0: 0, x1: 20, y1: 30 }, art: [box(0, 0, 20, 12, [fill(red)]), box(4, 14, 12, 28, [fill(blue)])] };
const repeat = (kind: any, source: any[]) => node({ type: "repeat", source, kind });
const flag = path([[90, 20], [130, 30], [90, 50]], true, [fill(red)]);
const warp = (kind: any) => node({ type: "envelope", kind, frame: [1, 0, 0, 1, 0, 0], content: [box(30, 60, 170, 140, [fill(blue), stroke(black, 6)])] });

const scenes: Record<string, any> = {
  // Gradients
  "gradient-focal-outside": flood(gradient("Radial", geom({ focal: { x: 300, y: 140 } }))),
  "gradient-focal-just-outside": flood(gradient("Radial", geom({ focal: { x: 190, y: 140 } }))),
  "gradient-focal-inside": flood(gradient("Radial", geom({ focal: { x: 130, y: 90 } }))),
  "gradient-aspect": flood(gradient("Radial", geom({ aspect: 0.4 }))),
  "gradient-angle-30": flood(gradient("Linear", { angle: 30 })),
  "gradient-perceptual": flood(gradient("Linear", {}, ramp, { method: "Perceptual" })),
  "gradient-midpoints": flood(gradient("Linear", {}, [stop(0.1, rgb(255, 0, 0), 0.2, 0.3), stop(0.8, rgb(0, 0, 255), 0.9)])),
  "gradient-no-extent": flood(gradient("Linear", { geom: { start: { x: 50, y: 50 }, end: { x: 50, y: 50 } } })),
  // Strokes
  "stroke-dash-offset-scaled": scaled([path([[0, 20], [90, 20]], false, [stroke(black, 8, { dash: { pattern: [12, 7], offset: 5 } })])]),
  "stroke-miter-over-the-edge": [path([[-60, 40], [-5, 100], [-60, 160]], false, [stroke(black, 30, { miter_limit: 10 })])],
  "stroke-align-compound": [node({ type: "compound", rule: "EvenOdd", children: [box(30, 30, 170, 170, []), box(70, 70, 130, 130, [])] }, [stroke(red, 16, { align: "Inside" })])],
  "stroke-outside": [path(star(100, 105, 70), true, [fill(grey), stroke(blue, 12, { align: "Outside", join: "Round" })])],
  // Appearance and transparency
  "object-blend-and-opacity": [box(20, 20, 150, 150, [fill(red)]), box(70, 70, 190, 190, [fill(blue)], { blend: "Multiply", opacity: 0.7 })],
  "two-items-half-opaque": [box(30, 30, 170, 170, [fill(red), stroke(blue, 40)], { opacity: 0.5 })],
  "item-opacity-and-blend": [box(20, 20, 150, 150, [fill(red), fill(solid(90, 200, 90), { opacity: 0.6, blend: "Difference" })])],
  "mask-clip": [box(20, 20, 180, 180, [fill(red)], { mask: { art: maskArt, clip: true } })],
  "mask-no-clip": [box(20, 20, 180, 180, [fill(red)], { mask: { art: maskArt, clip: false } })],
  "mask-no-clip-inverted": [box(20, 20, 180, 180, [fill(red)], { mask: { art: maskArt, clip: false, invert: true } })],
  // Effects
  "shadow-from-outside": [box(-45, 40, -5, 160, [fill(red)], { effects: [shadow({ x: 30 })] })],
  "shadow-scaled": scaled([box(10, 10, 40, 40, [fill(red)], { effects: [shadow({ x: 10, y: 8 })] })]),
  "item-effect": [box(40, 40, 120, 120, [fill(red, { effects: [shadow({ x: 30, mode: "multiply" })] }), stroke(blue, 6)])],
  // Clips
  "clip-hidden-items": [node({ type: "group", clip: true, children: [
    path(star(100, 105, 80), true, [fill(red, { visible: false }), fill(grey), stroke(blue, 6, { visible: false }), stroke(black, 4)]), box(0, 90, 200, 120, [fill(blue)])] })],
  "clip-even-odd": [node({ type: "group", clip: true, children: [path(star(100, 105, 80), true, [], {}, { rule: "EvenOdd" }), box(0, 0, 200, 200, [fill(blue)])] })],
  // Live objects
  "blend-open-to-closed": [blend(path([[10, 40], [50, 40], [30, 90]], false, [stroke(red, 5)]), path([[150, 100], [190, 100], [170, 150]], true, [stroke(blue, 5)]), { spacing: { steps: 4 } })],
  "blend-gradient-angle": [blend(box(5, 60, 45, 140, [fill(gradient("Linear"))]), box(155, 60, 195, 140, [fill(gradient("Linear", { angle: 90 }))]), { spacing: { steps: 2 } })],
  "blend-reversed-winding": [blend(path(star(40, 60, 35), true, [fill(red)]), path(star(160, 140, 35).reverse(), true, [fill(blue)]), { spacing: { steps: 3 } })],
  "blend-ease": [blend(box(5, 80, 25, 120, [fill(red)]), box(175, 60, 195, 140, [fill(blue)], { opacity: 0.4 }), { spacing: { steps: 5 }, ease: { type: "in", ramp: 0.8 }, colorShift: 40 })],
  "repeat-radial-part": [repeat({ type: "radial", instances: 5, radius: 60, center: [100, 100], startAngle: 30, endAngle: 250, reverseOverlap: true }, [flag])],
  "repeat-grid-flipped": [repeat({ type: "grid", rows: 3, cols: 3, hSpacing: 8, vSpacing: 12, flipRows: true, flipCols: true }, [path([[5, 5], [45, 15], [5, 45]], true, [fill(red)])])],
  "repeat-mirror-angle": [repeat({ type: "mirror", angle: 30, center: [100, 100] }, [flag])],
  "pattern-placed": [box(10, 10, 190, 190, [fill(tile("h", [0.8, 0.3, -0.3, 0.8, 7, 3]))])],
  // Text
  "text-black-italic": [text("Hamburg", { font_style: "Black Italic" })],
  "text-tracking-and-scale": [text("Hamb", { tracking: 200, h_scale: 60, v_scale: 170, baseline_shift: 12 })],
  "text-stroke-and-rules": [text("Hamb", { stroke: red, stroke_width: 3, underline: true, strikethrough: true })],
  "text-area-justify-right": [text("one two three four", { size: 26 }, { kind: area, para: { justify: "JustifyRight", auto_leading: 150 } })],
  "text-area-center": [text("one two three four", { size: 26 }, { kind: area, para: { justify: "Center" } })],
};
for (const style of ["arc", "arcLower", "arcUpper", "shellLower", "shellUpper", "arch", "bulge", "flag", "wave", "fish", "rise", "fisheye", "inflate", "squeeze", "twist"]) {
  scenes["warp-" + style] = [warp({ type: "warp", style, bend: 45, h: 20, v: -15, horizontal: style !== "wave" })];
}
scenes["warp-arc-down"] = [warp({ type: "warp", style: "arc", bend: -60 })];

const engine = createTsEngine();
await engine.registerFonts(readFontPack(v1 + "/packages/fonts"));
const out: Record<string, any> = {};
for (const [name, scene] of Object.entries(scenes)) {
  const document = {
    version: 1, title: "", units: "Points", color_mode: "Rgb", artboards: [{ name: "A", rect: { x0: 0, y0: 0, x1: 200, y1: 200 } }],
    symbols: [], patterns: [hatch], ...(Array.isArray(scene) ? { layers: scene } : scene),
  };
  const file = { format: "vectorcraft", version: 4, images: {}, document };
  const handle: any = await engine.open({ name: "a.vectorcraft", bytes: new TextEncoder().encode(JSON.stringify(file)), limits: limitsFor("desktop") });
  const b = await handle.render({ page: 0, scale: 1 });
  // Rows of 20 samples, six hex digits each
  const rows: string[] = [];
  for (let y = 5; y < 200; y += 10) {
    let row = "";
    for (let x = 5; x < 200; x += 10) row += Buffer.from(b.rgba.slice((y * 200 + x) * 4, (y * 200 + x) * 4 + 3)).toString("hex");
    rows.push(row);
  }
  out[name] = { file, warnings: handle.warnings, rows };
  if (new Set(rows.join("").match(/.{6}/g)).size < 2) console.log("BLANK", name);
}
writeFileSync(process.argv[process.argv.length - 1]!, JSON.stringify(out).replaceAll('"file"', '\n"file"') + "\n");
