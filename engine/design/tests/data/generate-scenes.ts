// Writes scenes.json: one small FigCraft document per option, and what v1.0 answers for it (the whole picture as PNG,
// page sizes, text runs, warnings and outline).
// Run in a v1.0 checkout: npx vite-node <this file> <where to write scenes.json>
import { writeFileSync } from "node:fs";
import { deflateSync } from "node:zlib";

const v1 = process.cwd();
const { createTsEngine } = await import(v1 + "/packages/engine-ts/src/index.ts");
const { readFontPack } = await import(v1 + "/packages/node/src/fonts.ts");
const { limitsFor } = await import(v1 + "/packages/core/src/index.ts");
const d = await import(v1 + "/packages/engine-ts/test/fixtures/design.ts");
const { at, box, dropShadow, fig, figBytes, figDoc, frame, gradient, rect, rgba, solid, strokeOf, textNode } = d;

// A PNG (8-bit RGBA, unfiltered)
const crc = (b: Uint8Array): number => {
  let c = 0xffffffff;
  for (const v of b) { c ^= v; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; }
  return (c ^ 0xffffffff) >>> 0;
};
const png = (w: number, h: number, rgbaBytes: Uint8Array): Buffer => {
  const raw = Buffer.alloc(h * (w * 4 + 1));
  for (let y = 0; y < h; y++) Buffer.from(rgbaBytes.buffer, rgbaBytes.byteOffset + y * w * 4, w * 4).copy(raw, y * (w * 4 + 1) + 1);
  const chunk = (kind: string, data: Buffer): Buffer => {
    const out = Buffer.alloc(12 + data.length);
    out.writeUInt32BE(data.length, 0); out.write(kind, 4); data.copy(out, 8);
    out.writeUInt32BE(crc(out.subarray(4, 8 + data.length)), 8 + data.length);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
};

const [red, blue, black, green, grey, yellow] = [solid(230, 40, 30), solid(20, 60, 220), solid(0, 0, 0), solid(30, 180, 60), solid(130, 130, 130), solid(250, 220, 40)];
const white = rgba(255, 255, 255);
// Six by three: a different colour in each cell, so scaling and placement show
const picture = png(6, 3, new Uint8Array(Array.from({ length: 18 }, (_, i) => [(i % 6) * 45, Math.floor(i / 6) * 110, (i * 37) % 256, 255]).flat()));

const fill = (p: any, more = {}) => ({ ...p, ...more });
const stops = [[0, rgba(255, 0, 0)], [0.6, rgba(0, 200, 0)], [1, rgba(0, 0, 255)]] as const;
const grad = (kind: string, from = [0.2, 0.1], to = [0.8, 0.9], width = [0, 0.6], extra = {}, s: any = stops) => gradient(kind, s, from, to, width, extra);
const image = (mode: string, extra = {}) => ({ type: "image", image: "pic", scale_mode: mode, opacity: 1, visible: true, blend: "normal", ...extra });
const sq = (fills: any[], props = {}) => box("rectangle", 30, 30, 140, 120, { fills, ...props });
const stroked = (stroke: any, props: any = {}, type = "rectangle") => box(type, 40, 40, 120, 110, { strokes: [black], stroke, fills: [yellow], ...props });
const net = (vertices: number[][], segments: any[], regions: any[] = []) => ({
  vertices: vertices.map(([x, y]) => ({ x, y })),
  segments: segments.map(([a, b, ta = [0, 0], tb = [0, 0]]) => ({ a, b, ta, tb })),
  regions,
});
const vec = (network: any, props = {}) => box("vector", 10, 10, 180, 180, { network, fills: [red], strokes: [black], stroke: strokeOf(5, "center"), ...props });
const nested = [[10, 10], [170, 10], [170, 170], [10, 170], [50, 50], [130, 50], [130, 130], [50, 130]];
const loops = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4]];
const two = (op: string, props = {}, a: any = rect(20, 20, 100, 100, black), b: any = box("ellipse", 70, 70, 110, 110, { fills: [black] })) => box("booleanOp", 0, 0, 200, 200, { op, fills: [red], ...props }, [a, b]);
const under = [rect(0, 0, 100, 200, red), rect(100, 0, 100, 200, blue), rect(0, 90, 200, 20, green)];
const inner = (color: any, dx: number, dy: number, radius: number, extra = {}) => ({ ...dropShadow(color, dx, dy, radius, extra), type: "innerShadow" });
const blur = (type: string, radius: number, extra = {}) => ({ type, radius, blur_type: "uniform", visible: true, ...extra });
const shade = rgba(0, 0, 80, 0.8);
const para = "Hamburg fonts in a box that wraps them";
const text = (characters: string, style = {}, extra = {}, fillWith: any = black) => textNode(20, 40, 160, 130, characters, 28, fillWith, extra, style);

const scenes: Record<string, any> = {
  // Shapes
  "rect-radii": [sq([red], { corners: { radii: [10, 30, 50, 0], smoothing: 0.6 } })],
  "rect-radii-too-large": [sq([red], { corners: { radii: [500, -4, 500, 20], smoothing: 0 } })],
  "rect-flat": [box("rectangle", 30, 30, 140, 0, { fills: [red], strokes: [black], stroke: strokeOf(8, "center") })],
  "ellipse-arc": [sq([red], { start: 0.4, sweep: 2.2, inner: 0 }), ].map((n: any) => ({ ...n, type: "ellipse" })),
  "ellipse-arc-back": [box("ellipse", 30, 30, 140, 120, { fills: [red], start: 0.4, sweep: -4, inner: 0 })],
  "ellipse-arc-donut": [box("ellipse", 30, 30, 140, 120, { fills: [red], start: 2, sweep: 4, inner: 0.6 })],
  "ellipse-ring": [box("ellipse", 30, 30, 140, 120, { fills: [red], sweep: 100, inner: 0.4 })],
  "ellipse-inner-over-one": [box("ellipse", 30, 30, 140, 120, { fills: [red], start: 1, sweep: 3, inner: 4 })],
  "star-default": [box("star", 30, 30, 140, 120, { fills: [red] })],
  "star-seven": [box("star", 30, 30, 140, 120, { fills: [red], count: 7.9, inner_ratio: 0.7 })],
  "star-clamped-low": [box("star", 30, 30, 140, 120, { fills: [red], count: 1, inner_ratio: -3 })],
  "star-ratio-one": [box("star", 30, 30, 140, 120, { fills: [red], count: 6, inner_ratio: 9 })],
  "polygon-six": [box("polygon", 30, 30, 140, 120, { fills: [red], count: 6, inner_ratio: 0.2 })],
  "polygon-many": [box("polygon", 30, 30, 140, 120, { fills: [red], count: 1000 })],
  "boxes-of-every-kind": [fig("component", { transform: at(10, 10), width: 60, height: 60, fills: [red] }), fig("componentSet", { transform: at(90, 10), width: 60, height: 60, fills: [blue] }),
    fig("instance", { transform: at(10, 90), width: 60, height: 60, fills: [green] }), fig("section", { transform: at(90, 90), width: 60, height: 60, fills: [grey] }),
    fig("mystery", { transform: at(150, 150), width: 40, height: 40, fills: [black] }, [rect(2, 2, 20, 20, yellow)])],
  // Vector networks
  "network-winding-nonzero": [vec(net(nested, loops, [{ loops: [[0, 1, 2, 3], [4, 5, 6, 7]], winding: "nonZero" }]), { strokes: [] })],
  "network-winding-evenodd": [vec(net(nested, loops, [{ loops: [[0, 1, 2, 3], [4, 5, 6, 7]], winding: "evenOdd" }]), { strokes: [] })],
  "network-two-regions": [vec(net(nested, loops, [{ loops: [[0, 1, 2, 3]] }, { loops: [[4, 5, 6, 7]] }]), { fills: [solid(230, 40, 30, 0.5)], strokes: [] })],
  "network-curves-both-ways": [vec(net([[20, 90], [90, 20], [160, 90], [90, 160]], [[0, 1, [0, -40], [-40, 0]], [2, 1, [0, -20], [60, 0]], [2, 3, [0, 40], [40, 0]], [0, 3, [0, 20], [-60, 0]]], [{ loops: [[0, 1, 2, 3]] }]))],
  "network-loop-starting-backwards": [vec(net([[20, 20], [160, 30], [90, 160]], [[1, 0], [2, 1], [0, 2]], [{ loops: [[0, 1, 2], [99, -1], [], [2]] }]))],
  "network-single-segment-loop": [vec(net([[20, 20], [160, 160]], [[0, 1, [120, 0], [0, -120]]], [{ loops: [[0]] }]))],
  "network-open-runs": [vec(net([[20, 20], [90, 20], [90, 90], [160, 90], [20, 160]], [[1, 2], [0, 1], [3, 2], [4, 0]]), { stroke: strokeOf(12, "inside", { join: "round", cap_start: "round" }) })],
  "network-closed-loop": [vec(net([[30, 30], [150, 30], [90, 150]], [[0, 1], [2, 1], [2, 0]]), { stroke: strokeOf(14, "outside") })],
  "network-branches": [vec(net([[90, 90], [20, 20], [160, 20], [90, 170], [160, 170]], [[0, 1], [2, 0], [0, 3], [3, 4], [4, 0], [0, 0, [40, 30], [-40, 30]]]), { stroke: strokeOf(9, "center", { cap_start: "square" }) })],
  "network-missing-vertex": [vec(net([[20, 20], [160, 20]], [[0, 1], [1, 7], [-1, 0], [5, 6]]), { stroke: strokeOf(9, "center") })],
  "network-absent": [box("vector", 10, 10, 180, 180, { fills: [red], strokes: [black], stroke: strokeOf(8, "center") }), rect(5, 5, 10, 10, blue)],
  // Transforms
  "transform-skew": [box("rectangle", 0, 0, 80, 60, { transform: [1, 0.2, 0.5, 1.4, 30, 20], fills: [red], strokes: [black], stroke: strokeOf(6, "outside", { dashes: [10, 4] }) })],
  "transform-mirrored-gradient": [box("rectangle", 0, 0, 120, 100, { transform: [-1.3, 0, 0, 0.9, 180, 40], fills: [grad("linear")] })],
  "transform-bad": [box("rectangle", 20, 30, 80, 60, { transform: [1, 0, 0, 1, "x", 5], fills: [red] })],
  // Paints
  "paints-in-order": [sq([red, solid(20, 60, 220, 0.5), solid(30, 180, 60, 0.8, { opacity: 0.5 }), solid(0, 0, 0, 0), solid(0, 0, 0, 1, { opacity: 0 }), solid(0, 0, 0, 1, { visible: false })])],
  "paint-blend": [sq([yellow, solid(0, 200, 255, 1, { blend: "multiply" })])],
  "paint-unknown": [sq([{ type: "plaid" }, { type: "plaid", visible: false }, {}, red])],
  "paint-over-sixty-four": [sq([...Array.from({ length: 64 }, () => solid(230, 40, 30, 0.01)), black])],
  "gradient-linear": [sq([grad("linear")])],
  "gradient-radial": [sq([grad("radial", [0.4, 0.5], [0.9, 0.6], [0.3, 0.9])])],
  "gradient-angular": [sq([grad("angular", [0.4, 0.5], [0.9, 0.6], [0.3, 0.9])])],
  "gradient-diamond": [sq([grad("diamond", [0.4, 0.5], [0.9, 0.6], [0.3, 0.9])])],
  "gradient-unknown-kind": [sq([grad("spiral")])],
  "gradient-default-handles": [sq([{ type: "gradient", stops: [{ position: 0, color: rgba(255, 0, 0) }, { position: 1, color: rgba(0, 0, 255) }] }])],
  "gradient-unsorted-stops": [sq([grad("linear", [0, 0], [1, 0], [0, 1], {}, [[0.9, rgba(0, 0, 255, 0.2)], [0.1, rgba(255, 0, 0)], [0.5, rgba(0, 255, 0)], [0.5, rgba(0, 0, 0)]])])],
  "gradient-one-stop": [sq([grad("linear", [0, 0], [1, 0], [0, 1], {}, [[0.5, rgba(90, 20, 200)]])])],
  "gradient-no-stops": [sq([grey, grad("linear", [0, 0], [1, 0], [0, 1], {}, [])])],
  "gradient-no-area": [sq([grad("radial", [0, 0], [1, 1], [0.5, 0.5])])],
  "gradient-opacity": [sq([grad("linear", [0, 0], [1, 0], [0, 1], { opacity: 0.4, blend: "difference" })])],
  "gradient-invisible": [sq([grey, grad("linear", [0, 0], [1, 0], [0, 1], { opacity: 0 })])],
  "image-fill": [sq([image("fill")])],
  "image-fit": [sq([grey, image("fit")])],
  "image-crop": [sq([image("crop")])],
  "image-tile": [sq([image("tile")])],
  "image-stretch": [sq([image("stretch")])],
  "image-in-ellipse": [box("ellipse", 30, 30, 140, 120, { fills: [image("fill", { opacity: 0.6 })] })],
  "image-blend": [sq([yellow, image("fill", { blend: "multiply" })])],
  "image-twice-missing": [sq([{ ...image("fill"), image: "nope" }, red]), rect(0, 0, 20, 20, { ...image("fill"), image: "nope" })],
  "image-bad-hash": [sq([grey, { ...image("fill"), image: "../pic" }])],
  "image-zero-size": [box("rectangle", 30, 30, 0, 50, { fills: [image("fill")] }), rect(5, 5, 10, 10, blue)],
  // Strokes
  "stroke-inside": [stroked(strokeOf(16, "inside"))],
  "stroke-center": [stroked(strokeOf(16, "center"))],
  "stroke-outside": [stroked(strokeOf(16, "outside"))],
  "stroke-unknown-align": [stroked(strokeOf(16, "diagonal"))],
  "stroke-join-round": [stroked(strokeOf(24, "center", { join: "round" }))],
  "stroke-join-bevel": [stroked(strokeOf(24, "center", { join: "bevel" }))],
  "stroke-miter-low": [box("star", 30, 30, 140, 140, { strokes: [black], stroke: strokeOf(10, "center", { miter_limit: 1.2 }), count: 5 })],
  "stroke-miter-high": [box("star", 30, 30, 140, 140, { strokes: [black], stroke: strokeOf(10, "center", { miter_limit: 20 }), count: 5 })],
  "stroke-weight-default": [stroked({ align: "center" })],
  "stroke-weight-zero": [stroked(strokeOf(0, "center"))],
  "stroke-dashes": [stroked(strokeOf(8, "center", { dashes: [20, 6, "x", -3, 5] }))],
  "stroke-cap-square": [box("line", 40, 100, 100, 0, { strokes: [black], stroke: strokeOf(24, "center", { cap_start: "square" }) })],
  "stroke-cap-round": [box("line", 40, 100, 100, 0, { strokes: [black], stroke: strokeOf(24, "inside", { cap_start: "round" }) })],
  "stroke-cap-arrow": [box("line", 40, 100, 100, 0, { strokes: [black], stroke: strokeOf(24, "outside", { cap_start: "arrow" }) })],
  "stroke-gradient": [stroked(strokeOf(20, "center"), { strokes: [grad("linear")] })],
  "stroke-two-paints": [stroked(strokeOf(20, "outside"), { strokes: [red, solid(20, 60, 220, 0.5), image("fill")] })],
  "stroke-ellipse-dashed": [stroked(strokeOf(10, "inside", { dashes: [8, 8] }), {}, "ellipse")],
  "stroke-sides": [stroked(strokeOf(2, "center", { sides: [6, 12, 18, 24] }))],
  "stroke-sides-no-weight": [stroked(strokeOf(0, "center", { sides: [0, 12, 0, 6] }), { corners: { radii: [30, 30, 30, 30] } })],
  "stroke-sides-on-ellipse": [stroked(strokeOf(6, "center", { sides: [20, 20, 20, 20] }), {}, "ellipse")],
  "stroke-sides-short": [stroked(strokeOf(6, "center", { sides: [20, 20, 20] }))],
  "stroke-sides-component-set": [stroked(strokeOf(6, "center", { sides: [20, 0, 0, 0] }), {}, "componentSet")],
  "stroke-without-shape": [fig("group", {}, [box("rectangle", 30, 30, 80, 80, { fills: [red] })]), box("mystery", 100, 100, 50, 50, { strokes: [black], stroke: strokeOf(9, "center") })],
  "stroke-network-inside": [vec(net(nested, loops, [{ loops: [[0, 1, 2, 3]] }]), { stroke: strokeOf(12, "inside") })],
  "stroke-network-outside": [vec(net([[60, 60], [120, 60], [90, 120]], [[0, 1], [1, 2], [2, 0]], [{ loops: [[0, 1, 2]] }]), { stroke: strokeOf(14, "outside") })],
  "stroke-inside-evenodd": [vec(net([[90, 10], [140, 160], [10, 70], [170, 70], [40, 160]], [[0, 1], [1, 2], [2, 3], [3, 4], [4, 0]], [{ loops: [[0, 1, 2, 3, 4]], winding: "evenOdd" }]), { stroke: strokeOf(16, "inside") })],
  "stroke-align-default": [stroked({ weight: 16 })],
  "stroke-sides-instance": [fig("instance", { transform: at(40, 40), width: 120, height: 110, strokes: [black], stroke: strokeOf(2, "center", { sides: [4, 10, 16, 0] }) })],
  // The scene walk
  "frame-clip-default": [fig("frame", { transform: at(40, 40), width: 90, height: 90, fills: [grey] }, [rect(50, 50, 90, 60, red)])],
  "frame-clips-blurred-group": [frame(30.5, 30.5, 90, 90, { clip: true, fills: [grey] }, [fig("group", { opacity: 0.8, effects: [blur("layerBlur", 12)] }, [rect(40, 40, 120, 90, red)])])],
  "node-listed-twice": "twice",
  "frame-clips-rounded": [frame(30, 30, 120, 110, { clip: true, fills: [grey], corners: { radii: [40, 40, 40, 40] }, strokes: [black], stroke: strokeOf(6, "outside") }, [rect(-10, -10, 90, 200, red), frame(60, 20, 200, 60, { clip: true }, [rect(0, 0, 200, 200, blue)])])],
  "group-moves-children": [fig("group", { transform: at(40, 50) }, [rect(0, 0, 60, 40, red), rect(30, 20, 60, 40, blue)])],
  "shared-child": "shared",
  // Opacity, blend and masks
  "group-opacity": [frame(20, 20, 160, 160, { opacity: 0.5, fills: [yellow] }, [rect(10, 10, 90, 90, red), rect(50, 50, 90, 90, blue)])],
  "opacity-over-one": [sq([red], { opacity: 7 })],
  "mask": [rect(0, 0, 200, 40, blue), box("ellipse", 40, 40, 120, 120, { is_mask: true, fills: [solid(0, 0, 0, 0.3)] }), rect(0, 0, 200, 200, red), rect(0, 90, 200, 20, green)],
  "mask-group": [fig("group", { is_mask: true, transform: at(10, 10) }, [rect(20, 20, 60, 60, black), rect(90, 90, 60, 60, black)]), rect(0, 0, 200, 200, red)],
  "mask-boolean": [{ ...two("subtract"), props: { ...two("subtract").props, is_mask: true } }, rect(0, 0, 200, 200, blue)],
  "mask-hidden": [rect(0, 0, 200, 40, blue), box("ellipse", 40, 40, 120, 120, { is_mask: true, visible: false }), rect(0, 50, 200, 100, red)],
  "mask-last": [rect(20, 20, 60, 60, blue), box("ellipse", 40, 40, 120, 120, { is_mask: true })],
  "mask-two": [box("ellipse", 20, 20, 140, 140, { is_mask: true }), rect(0, 0, 200, 80, red), box("rectangle", 0, 0, 100, 200, { is_mask: true }), rect(0, 100, 200, 100, blue)],
  // Effects
  "shadow": [sq([red], { effects: [dropShadow(shade, 14, 10, 12)] })],
  "shadow-spread-and-behind": [sq([solid(230, 40, 30, 0.4)], { effects: [dropShadow(shade, 14, 10, 4, { spread: 9, show_behind: true, blend: "multiply" })] })],
  "shadow-hidden": [sq([red], { effects: [dropShadow(shade, 14, 10, 12, { visible: false }), { type: "fireworks", visible: false }] })],
  "shadow-two": [sq([red], { effects: [dropShadow(rgba(0, 200, 0), 20, 0, 0), dropShadow(rgba(0, 0, 200), 0, 20, 0)] })],
  "shadow-scaled": [box("rectangle", 0, 0, 40, 30, { transform: [3, 0, 0, 3, 30, 30], fills: [red], effects: [dropShadow(shade, 5, 4, 3, { spread: 2 })] })],
  "inner-shadow": [sq([yellow], { effects: [inner(shade, 12, 8, 10, { spread: 4, blend: "normal" })] })],
  "layer-blur": [sq([red], { effects: [blur("layerBlur", 16)] })],
  "layer-blur-progressive": [sq([red], { effects: [blur("layerBlur", 8, { blur_type: "progressive" })] })],
  "background-blur": [...under, sq([solid(255, 255, 255, 0.15)], { effects: [blur("backgroundBlur", 24)] })],
  "glass": [...under, box("ellipse", 30, 30, 140, 140, { fills: [solid(255, 255, 255, 0.15)], effects: [{ type: "glass", frost: 14, visible: true }] })],
  "backdrop-without-shape": [...under, fig("group", { effects: [blur("backgroundBlur", 24)] }, [rect(50, 50, 80, 80, solid(255, 255, 255, 0.2))])],
  "effects-together": [sq([yellow], { effects: [dropShadow(shade, 16, 16, 8), blur("layerBlur", 6), inner(shade, 8, 8, 4)] })],
  "effect-unknown": [sq([red], { effects: [{ type: "noise", visible: true }, { visible: true }, 7] })],
  "effect-on-group": [fig("group", { effects: [dropShadow(shade, 12, 12, 6)] }, [rect(20, 20, 50, 50, red), rect(100, 90, 60, 60, blue), fig("group", { transform: at(20, 100) }, [rect(0, 0, 40, 40, green), rect(0, 0, 300, 300, black, { visible: false })])])],
  "effects-over-thirty-two": [sq([red], { effects: [...Array.from({ length: 32 }, () => ({ type: "noise", visible: true })), dropShadow(shade, 20, 20, 0)] })],
  // Booleans
  "boolean-union": [two("union")],
  "boolean-subtract": [two("subtract")],
  "boolean-intersect": [two("intersect")],
  "boolean-exclude": [two("exclude")],
  "boolean-unknown-op": [two("minus")],
  "boolean-nested": [two("subtract", {}, two("union", {}, rect(20, 20, 70, 70, black), rect(110, 110, 70, 70, black)), rect(40, 40, 110, 110, black))],
  "boolean-of-group": [two("exclude", {}, fig("group", { transform: at(10, 10) }, [rect(10, 10, 60, 60, black), rect(90, 90, 60, 60, black)]), rect(40, 40, 100, 100, black))],
  "boolean-gradient-offset": [two("union", { fills: [grad("linear", [0, 0], [1, 0], [0, 1]), image("fill")] }, rect(60, 60, 60, 60, black), rect(100, 100, 80, 80, black))],
  "boolean-outside-box": [box("booleanOp", 0, 0, 10, 10, { fills: [red], transform: at(60, 60) }, [rect(-40, -40, 70, 70, black), rect(20, 20, 90, 90, black)])],
  "boolean-no-fill": [two("union", { fills: [], strokes: [black] }), rect(5, 5, 10, 10, blue)],
  "boolean-empty": [box("booleanOp", 0, 0, 100, 100, { fills: [red] }, [rect(0, 0, 50, 50, black, { visible: false })]), rect(5, 5, 10, 10, blue)],
  "boolean-shadow": [two("subtract", { effects: [dropShadow(shade, 14, 14, 6)] })],
  "boolean-half": [two("union", { opacity: 0.5 })],
  // Text
  "text-plain": [text(para)],
  "text-center": [text(para, {}, { align_h: "Center", align_v: "center" })],
  "text-right-bottom": [text(para, {}, { align_h: "right", align_v: "bottom" })],
  "text-justified-middle": [text(para, {}, { align_h: "justified", align_v: "middle" })],
  "text-line-percent": [text(para, { line_height: { unit: "percent", value: 90 } })],
  "text-line-pixels": [text(para, { line_height: { unit: "pixels", value: 40.6 } })],
  "text-line-auto": [text(para, { line_height: { unit: "auto", value: 0 } })],
  "text-line-zero": [text(para, { line_height: { unit: "pixels", value: 0 } })],
  "text-line-tiny": [text("a\nb", { line_height: { unit: "pixels", value: 0.4 } })],
  "text-line-missing": [text(para, { line_height: 5, letter_spacing: 5 })],
  "text-spacing-pixels": [text(para, { letter_spacing: { unit: "pixels", value: 3 } })],
  "text-spacing-negative": [text(para, { letter_spacing: { unit: "percent", value: -10 } })],
  "text-upper": [text("straße ok", { case: "upper" })],
  "text-lower": [text("ΣΟΦΟΣ HELLO", { case: "lower" })],
  "text-title": [text("abé étude 3d x_y ǆ ⓐ o'neil", { case: "title" })],
  "text-underline": [text("Under lined  ", { decoration: "underline" })],
  "text-strike": [text("Struck out", { decoration: "strikethrough" })],
  "text-bold": [text("Weight", { font_style: "SemiBold" })],
  "text-black-italic": [text("Weight", { font_style: "Heavy Oblique" })],
  "text-family": [text("Family", { font_family: "Liberation Serif", font_style: "Italic" })],
  "text-no-wrap": [text(para, {}, { auto_resize: "widthAndHeight" })],
  "text-no-wrap-width": [text(para, {}, { auto_resize: "width" })],
  "text-wrap-height": [text(para, {}, { auto_resize: "height" })],
  "text-breaks": [text("one\ntwo\rthree\u2028four\u2029\n\nsix")],
  "text-long-word": [text("Pneumonoultramicroscopic ok")],
  "text-spaces": [text("     lead    and trail     ", {}, { align_h: "right" })],
  "text-astral": [text("a 𝔸𝔹 ✓ 漢 b")],
  "text-tab-only": [text("\t\nx")],
  "text-size-clamped": [textNode(20, 20, 160, 160, "ab", 0.01), textNode(20, 40, 160, 160, "W", 5000)],
  "text-gradient": [text("Gradient", {}, {}, grad("linear", [0, 0], [1, 0], [0, 1]))],
  "text-two-fills": [text("Fills", {}, { fills: [red, solid(20, 60, 220, 0.5), image("fill")], strokes: [black], stroke: strokeOf(2, "center") })],
  "text-no-fill": [text("Unseen", {}, { fills: [] }), rect(5, 5, 10, 10, blue)],
  "text-empty": [text(""), rect(5, 5, 10, 10, blue)],
  "text-rotated": [box("text", 0, 0, 120, 60, { transform: [0.8, 0.6, -0.6, 0.8, 60, 20], characters: "turned", fills: [black], style: { font_size: 30 } })],
  "text-mirrored": [box("text", 0, 0, 120, 60, { transform: [-1, 0, 0, 1, 160, 20], characters: "mirror", fills: [black], style: { font_size: 30 } })],
  "text-scaled": [box("text", 0, 0, 80, 60, { transform: [2, 0, 0, 1.5, 20, 20], characters: "big one", fills: [black], style: { font_size: 20 } })],
  "text-defaults": [box("text", 20, 20, 160, 160, { characters: "defaults only", fills: [black] })],
  "ellipse-arc-almost-full": [box("ellipse", 20, 20, 160, 160, { fills: [red], start: 0, sweep: 6.2, inner: 0.5, strokes: [black], stroke: strokeOf(4, "center") })],
  "text-synthetic-italic": [textNode(10, 40, 180, 120, "\u2211\u222e\u27c2 \u2605\u2714", 48, black, {}, { font_style: "Italic", font_family: "Noto Sans Math" })],
  // Blend modes
};
for (const mode of ["multiply", "screen", "overlay", "darken", "lighten", "colorDodge", "color_dodge", "colorBurn", "color_burn", "hardLight", "hard_light", "softLight", "soft_light", "difference", "exclusion", "passThrough", "pass_through", "hue"]) {
  scenes["blend-" + mode] = [rect(0, 0, 120, 200, solid(200, 120, 40)), rect(100, 0, 100, 200, solid(60, 90, 160)), box("ellipse", 30, 30, 140, 140, { fills: [solid(120, 200, 90)], blend: mode })];
}

const engine = createTsEngine();
await engine.registerFonts(readFontPack(v1 + "/packages/fonts"));
const out: Record<string, any> = {};
const images = { pic: new Uint8Array(picture) };
for (const [name, scene] of Object.entries(scenes)) {
  // The whole screen is a 200 × 200 frame over a white canvas
  const doc: any = figDoc([{ background: white, children: [frame(0, 0, 200, 200, {}, typeof scene === "string" ? [rect(10, 10, 50, 50, red)] : scene)] }]);
  if (scene === "twice") {
    // Two records claim one id: the one with the larger key counts, whatever the order in the file
    const screen = Object.values(doc.nodes).find((n: any) => n.type === "frame") as any;
    const record = doc.nodes[screen.children[0]];
    for (const [key, paint] of [["9000", blue], ["10000", green]] as const) doc.nodes[key] = { ...record, id: 70, fills: [paint] };
    screen.children = [70];
  }
  if (scene === "shared") {
    const screen = Object.values(doc.nodes).find((n: any) => n.type === "frame") as any;
    doc.nodes["90"] = { id: 90, type: "group", children: screen.children, transform: [1, 0, 0, 1, 100, 0] };
    doc.nodes["91"] = { id: 91, type: "group", children: screen.children, transform: [1, 0, 0, 1, 0, 100] };
    screen.children = [...screen.children, 90, 91, 12345, screen.id];
  }
  const handle: any = await engine.open({ name: "a.figcraft", bytes: figBytes(doc, { images }), limits: limitsFor("desktop") });
  const b = await handle.render({ page: 0, scale: 1 });
  if (new Set(Buffer.from(b.rgba).toString("hex").match(/.{8}/g)).size < 2) console.log("BLANK", name);
  out[name] = {
    doc, size: handle.pageSize(0), png: png(b.width, b.height, b.rgba).toString("base64"),
    warnings: handle.warnings, runs: handle.textRuns(0), outline: handle.outline(),
  };
}
writeFileSync(process.argv[process.argv.length - 1]!, JSON.stringify({ images: { pic: picture.toString("base64") }, scenes: out }).replaceAll('{"doc"', '\n{"doc"') + "\n");
