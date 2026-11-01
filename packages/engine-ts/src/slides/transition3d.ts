// 3-D slide transitions as layers of textured quads: each layer maps a source (old slide, new slide, black, white)
// onto a quad in slide units (0..1, y down) with an opacity per corner; cards turned in 3-D are projected by a
// perspective camera and drawn with a projective texture map, so their pictures stay straight.
// Engine: $DECKCRAFT anim::transition (Layer, Source), anim::transition_geom (easing, V3, Cam, card, facing_shade,
// rot_quad, scaled), anim::transition_fx (flip, prism: cube/box/rotate/orbit, gallery, conveyor, switch, doors,
// window, ferris, flythrough, fall over, drape, curtains, wind, prestige), anim::mesh (the projective map; here per
// pixel instead of a triangle grid). Deliberate difference: the reference draws some effects from the slides'
// backgrounds and contents rendered apart; this engine renders whole slides, so a background or content source is
// the whole slide (rotate, orbit, window, conveyor, ferris and flythrough move the whole slide over a cross-fade).

import type { Bitmap } from "@viewdocs/core";

/** What a layer shows. */
type Source = "old" | "new" | "black" | "white";
/** A point in slide units, a quad (tl, tr, br, bl) and a rectangle (l, t, r, b). */
type P = readonly [number, number];
type Q = readonly [P, P, P, P];
type R = readonly [number, number, number, number];

/** One textured quad: the source's `uv` corners drawn onto `quad`, with an opacity and per-corner fades. */
interface Layer { readonly source: Source; readonly quad: Q; readonly uv: Q; readonly alpha: number; readonly fade: readonly [number, number, number, number] }

const FULL: R = [0, 0, 1, 1];
/** The corners of a rectangle. */
const corners = (r: R): Q => [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
/** A rectangle of the source drawn onto a quad. */
const quadLayer = (source: Source, src: R, quad: Q, alpha: number): Layer => ({ source, quad, uv: corners(src), alpha, fade: [1, 1, 1, 1] });
/** The whole source over the whole slide. */
const full = (source: Source, alpha: number): Layer => quadLayer(source, FULL, corners(FULL), alpha);

// ---- easing (reference transition_geom) ----

const clamp01 = (x: number): number => (Number.isFinite(x) ? Math.min(1, Math.max(0, x)) : 0);
/** Smoothstep (PowerPoint's fades). */
const ss = (x: number): number => { const t = clamp01(x); return t * t * (3 - 2 * t); };
/** Quadratic ease in-out (PowerPoint's moves). */
const q2 = (x: number): number => { const t = clamp01(x); return t < 0.5 ? 2 * t * t : 1 - 2 * (1 - t) * (1 - t); };
/** Quadratic ease-in. */
const ein = (x: number): number => { const t = clamp01(x); return t * t; };
/** Progress through the window [a, b] of t. */
const win = (t: number, a: number, b: number): number => (b <= a ? (t >= b ? 1 : 0) : clamp01((t - a) / (b - a)));

// ---- 3-D cards ----

/** A point in the 3-D scene: x right and y down in slide heights (the slide spans x ∈ [−a/2, a/2]), z away. */
interface V3 { readonly x: number; readonly y: number; readonly z: number }
const v3 = (x: number, y: number, z: number): V3 => ({ x, y, z });
const rad = (deg: number): number => (deg * Math.PI) / 180;
/** Rotation about the vertical axis through c (positive turns the right side away). */
function yaw(p: V3, c: V3, deg: number): V3 {
  const s = Math.sin(rad(deg)), co = Math.cos(rad(deg)), x = p.x - c.x, z = p.z - c.z;
  return v3(x * co - z * s + c.x, p.y, x * s + z * co + c.z);
}
/** Rotation about the horizontal axis through c (positive turns the top away). */
function pitch(p: V3, c: V3, deg: number): V3 {
  const s = Math.sin(rad(deg)), co = Math.cos(rad(deg)), y = p.y - c.y, z = p.z - c.z;
  return v3(p.x, y * co + z * s + c.y, -y * s + z * co + c.z);
}
/** Rotation in the screen plane about c (clockwise). */
function roll(p: V3, c: V3, deg: number): V3 {
  const s = Math.sin(rad(deg)), co = Math.cos(rad(deg)), x = p.x - c.x, y = p.y - c.y;
  return v3(x * co - y * s + c.x, x * s + y * co + c.y, p.z);
}

/** A perspective camera `d` slide heights in front of a slide `a` wide per unit of height. */
interface Cam { readonly a: number; readonly d: number }
/** Projects a scene point to slide units. */
function project(cam: Cam, v: V3): P {
  // Points behind the camera are clamped just in front of it
  const k = cam.d / Math.max(cam.d + v.z, cam.d * 0.02);
  return [(v.x * k) / cam.a + 0.5, v.y * k + 0.5];
}
/** The 3-D corners of a slide-unit rectangle on the slide plane. */
const rect3 = (cam: Cam, r: R): [V3, V3, V3, V3] => corners(r).map((p) => v3((p[0] - 0.5) * cam.a, p[1] - 0.5, 0)) as [V3, V3, V3, V3];
/** A slide-unit point on the slide plane. */
const unit3 = (cam: Cam, x: number, y: number): V3 => v3((x - 0.5) * cam.a, y - 0.5, 0);
type C4 = readonly [V3, V3, V3, V3];
const map4 = (c: C4, f: (p: V3) => V3): C4 => [f(c[0]), f(c[1]), f(c[2]), f(c[3])];

/** Signed area of a quad (positive: its front faces the viewer). */
function area(q: Q): number {
  let s = 0;
  for (let i = 0; i < 4; i++) { const a = q[i]!, b = q[(i + 1) % 4]!; s += a[0] * b[1] - b[0] * a[1]; }
  return s / 2;
}

/** A card: `src` of the source on 3-D corners, when it faces the viewer (or `back`), darkened by `shade`. */
function card(cam: Cam, source: Source, src: R, c: C4, alpha: number, shade: number, back: boolean): Layer[] {
  const q = c.map((v) => project(cam, v)) as unknown as Q;
  // Unprojectable or back-facing cards are left out
  if (!q.every((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]))) return [];
  if (area(q) <= 0 && !back) return [];
  const l = quadLayer(source, src, q, alpha);
  return shade > 0.001 ? [l, { ...l, source: "black", alpha: alpha * clamp01(shade) }] : [l];
}

/** How much a card is darkened by the light behind the viewer: 0 facing straight on, up to k edge-on. */
function facingShade(c: C4, k: number): number {
  // The card's normal from two edges; its tilt from the view axis sets the shade
  const u = v3(c[1].x - c[0].x, c[1].y - c[0].y, c[1].z - c[0].z), w = v3(c[3].x - c[0].x, c[3].y - c[0].y, c[3].z - c[0].z);
  const n = v3(u.y * w.z - u.z * w.y, u.z * w.x - u.x * w.z, u.x * w.y - u.y * w.x), len = Math.hypot(n.x, n.y, n.z);
  return len < 1e-12 ? 0 : clamp01(k * (1 - Math.abs(n.z / len)));
}

/** The whole source scaled by s about (cx, cy). */
function scaled(source: Source, s: number, cx: number, cy: number, alpha: number): Layer {
  return quadLayer(source, FULL, corners([cx + (0 - cx) * s, cy + (0 - cy) * s, cx + (1 - cx) * s, cy + (1 - cy) * s]), alpha);
}
/** Rotation of a slide-unit point about c on a slide `a` wide (angles stay true). */
function rot(p: P, c: P, deg: number, a: number): P {
  const s = Math.sin(rad(deg)), co = Math.cos(rad(deg)), x = (p[0] - c[0]) * a, y = p[1] - c[1];
  return [c[0] + (x * co - y * s) / a, c[1] + x * s + y * co];
}
const rotQuad = (q: Q, c: P, deg: number, a: number): Q => [rot(q[0], c, deg, a), rot(q[1], c, deg, a), rot(q[2], c, deg, a), rot(q[3], c, deg, a)];
/** Movement direction of an option (l, r, u, d). */
function dir(o: string, d: [number, number]): [number, number] {
  const x = /(^|-)l/.test(o) ? -1 : /(^|-)r/.test(o) ? 1 : 0, y = /(^|-)u/.test(o) ? -1 : /(^|-)d/.test(o) ? 1 : 0;
  return x || y ? [x, y] : d;
}

// ---- the transitions (reference transition_fx) ----

/** The slide turns over like a card, the new slide on its back. */
function flip(right: boolean, t: number, a: number): Layer[] {
  const cam = { a, d: 2.5 }, s = q2(t), deg = 180 * s * (right ? 1 : -1), back = 0.6 * Math.sin(s * Math.PI), c = v3(0, 0, 0);
  const pts = map4(rect3(cam, FULL), (p) => { const q = yaw(p, c, deg); return v3(q.x, q.y, q.z + back); });
  // The back face shows the new slide mirrored so it reads the right way round
  if (s < 0.5) return [full("black", 1), ...card(cam, "old", FULL, pts, 1, facingShade(pts, 0.5), true)];
  const m: C4 = [pts[1], pts[0], pts[3], pts[2]];
  return [full("black", 1), ...card(cam, "new", FULL, m, 1, facingShade(m, 0.5), true)];
}

/** Cube (faces of a turning cube), box (inside walls), rotate and orbit (the same over a cross-fade). */
function prism(content: boolean, inverted: boolean, o: string, t: number, a: number): Layer[] {
  const [dx, dy] = dir(o, [-1, 0]), vertical = dy !== 0 && dx === 0;
  const cam = { a, d: 2.5 }, s = q2(t), half = vertical ? 0.5 : a / 2, inv = inverted ? -1 : 1;
  // Faces around the cube's centre (outside) or the box's (inside); positive turns the right or top side away
  const c = v3(0, 0, inverted ? -half : half), sign = vertical ? -dy : dx, deg = 90 * s * sign * inv;
  const turn = (p: V3, base: number): V3 => (vertical ? pitch(p, c, base + deg) : yaw(p, c, base + deg));
  const sideBase = -90 * sign * inv;
  let old = map4(rect3(cam, FULL), (p) => turn(p, 0)), nw = map4(rect3(cam, FULL), (p) => turn(p, sideBase));
  // Keep the nearest edge on the screen plane; the box is seen from further back mid-turn
  const near = Math.min(...old.map((p) => p.z), ...nw.map((p) => p.z));
  const lift = inverted ? 0 : -Math.min(near, 0) - Math.max(near, 0), back = (inverted ? 0.5 : 0.15) * Math.sin(s * Math.PI);
  const push = (q: C4): C4 => map4(q, (p) => v3(p.x, p.y, p.z + lift + back));
  old = push(old); nw = push(nw);
  const base = content ? [full("old", 1), full("new", ss(t))] : [full("black", 1)];
  return [...base, ...card(cam, "old", FULL, old, 1, content ? 0 : facingShade(old, 0.6), false), ...card(cam, "new", FULL, nw, 1, content ? 0 : facingShade(nw, 0.6), false)];
}

/** The slides hang on a wall that turns away, slides along and turns back, with a faint reflection below. */
function gallery(right: boolean, t: number, a: number, belt: boolean): Layer[] {
  const cam = { a, d: 2.5 }, side = right ? 1 : -1;
  // Conveyor uses a shallower turn and a cross-fading backdrop, gallery a black wall with reflections
  const k = ss(win(t, 0, 0.35)) * (1 - ss(win(t, belt ? 0.65 : 0.7, 1))), s = q2(win(t, belt ? 0.33 : 0.3, belt ? 0.75 : 0.8));
  const back = (belt ? 0.45 : 0.7) * k, turn = -side * (belt ? 18 : 22) * k, gap = belt ? 0.05 * a : 0.15;
  const out: Layer[] = belt ? [full("old", 1), full("new", ss(t))] : [full("black", 1)];
  for (const [src, shift] of [["old", side * s], ["new", side * (s - 1)]] as const) {
    const x0 = shift * (a + gap);
    const pts = map4(rect3(cam, FULL), (p) => yaw(v3(p.x + x0, p.y, p.z + back), v3(0, 0, back), turn));
    if (!belt) {
      // Reflection: the bottom quarter mirrored below the bottom edge, fading out
      const refl: C4 = [pts[3], pts[2], v3(pts[2].x, pts[2].y + 0.25, pts[2].z), v3(pts[3].x, pts[3].y + 0.25, pts[3].z)];
      out.push({ source: src, quad: refl.map((v) => project(cam, v)) as unknown as Q, uv: [[0, 1], [1, 1], [1, 0.75], [0, 0.75]], alpha: 0.3 * k, fade: [1, 1, 0, 0] });
    }
    out.push(...card(cam, src, FULL, pts, 1, 0, true));
  }
  return out;
}

/** Switching cards: the old slide is pulled out to one side and slipped behind the new one. */
function switchCards(right: boolean, t: number, a: number): Layer[] {
  const cam = { a, d: 2.5 }, side = right ? -1 : 1, u = (t + ss(t)) / 2, k = Math.sin(u * Math.PI), shift = 0.5 * k * a;
  const old = map4(rect3(cam, FULL), (p) => { const q = yaw(p, v3(0, 0, 0), side * 14 * k); return v3(q.x - side * shift, q.y, q.z + 0.12 * k); });
  const nw = map4(rect3(cam, FULL), (p) => { const q = yaw(p, v3(0, 0, 0), -side * 14 * k); return v3(q.x + side * shift, q.y, q.z + 0.12 * k); });
  const o = card(cam, "old", FULL, old, 1, facingShade(old, 0.3), true), n = card(cam, "new", FULL, nw, 1, facingShade(nw, 0.3), true);
  // The card in front changes half-way
  return u < 0.5 ? [full("black", 1), ...n, ...o] : [full("black", 1), ...o, ...n];
}

/** Doors (window: over a cross-fade): the halves swing open towards the viewer, the new slide comes forward. */
function doors(window: boolean, horz: boolean, t: number, a: number): Layer[] {
  const cam = { a, d: 2.2 }, open = ein(win(t, 0.05, 0.68)), come = q2(win(t, 0, 0.72));
  const out: Layer[] = window ? [full("old", 1), full("new", ss(t))] : [full("black", 1)];
  const halves: [R, number][] = horz ? [[[0, 0, 1, 0.5], -1], [[0, 0.5, 1, 1], 1]] : [[[0, 0, 0.5, 1], -1], [[0.5, 0, 1, 1], 1]];
  if (open < 1) for (const [r, sgn] of halves) {
    // Each half turns about its outer edge and slides outwards
    const hinge = horz ? unit3(cam, 0.5, sgn < 0 ? 0 : 1) : unit3(cam, sgn < 0 ? 0 : 1, 0.5), ang = 30 * open, slide = 0.55 * open;
    const pts = map4(rect3(cam, r), (p) => { const q = horz ? pitch(p, hinge, sgn * ang) : yaw(p, hinge, -sgn * ang); return horz ? v3(q.x, q.y + sgn * slide, q.z) : v3(q.x + sgn * slide * a, q.y, q.z); });
    out.push(...card(cam, "old", r, pts, window ? 1 - ss(win(t, 0.2, 0.6)) : 1, window ? 0 : 0.7 * open, true));
  }
  // The new slide grows from half size in the middle while it fades in
  out.push(scaled("new", 0.5 + 0.5 * come, 0.5, 0.5, window ? ss(t) : ss(win(t, 0.05, 0.62))));
  return out;
}

/** Ferris wheel: the old slide drops away round a far hub, the new one comes down from the top. */
function ferris(right: boolean, t: number, a: number): Layer[] {
  const side = right ? -1 : 1, out: Layer[] = [full("old", 1), full("new", ss(t))];
  const o = ein(win(t, 0, 0.5));
  if (o < 1) {
    // The old slide: down and sideways, turning
    const dx = -side * 0.45 * o ** 1.5, dy = 0.9 * o;
    out.push(quadLayer("old", FULL, rotQuad(corners([dx, dy, 1 + dx, 1 + dy]), [0.5 + dx, 0.5 + dy], side * -15 * o, a), 1));
  }
  const inn = q2(win(t, 0.5, 1));
  if (inn > 0) {
    // The new slide: from above, growing to full size as it settles
    const k = 1 - inn, dx = -side * 0.5 * k ** 1.3, dy = -0.75 * k, sc = 1 - 0.25 * k;
    const r: R = [0.5 - 0.5 * sc + dx, 0.5 - 0.5 * sc + dy, 0.5 + 0.5 * sc + dx, 0.5 + 0.5 * sc + dy];
    out.push(quadLayer("new", FULL, rotQuad(corners(r), [(r[0] + r[2]) / 2, (r[1] + r[3]) / 2], side * -18 * k, a), 1));
  }
  return out;
}

/** Fly through: the old slide flies past (in) or recedes (out), the new one arrives, over a cross-fade. */
function flythrough(o: string, t: number): Layer[] {
  const bounce = o.includes("bounce"), out = o.includes("out"), s = q2(t), b = bounce ? 0.08 * Math.sin(win(t, 0.6, 1) * Math.PI) : 0;
  const [os, ns] = out ? [1 - 0.5 * s, 1.8 - 0.8 * s - b] : [1 + 1.5 * s, 0.4 + 0.6 * s + b];
  return [full("black", 1), scaled("new", ns, 0.5, 0.5, ss(win(t, 0.3, 0.95))), scaled("old", os, 0.5, 0.5, 1 - ss(win(t, 0, 0.6)))];
}

/** Fall over: the old slide tips forward about its bottom edge. */
function fallOver(right: boolean, t: number, a: number): Layer[] {
  const cam = { a, d: 2.2 }, u = ein(win(t, 0, 0.88)), pivot = v3(0, 0.5, 0), side = right ? 1 : -1;
  const pts = map4(rect3(cam, FULL), (p) => roll(pitch(p, pivot, 92 * u), pivot, side * 6 * u));
  return [full("new", 1), ...(u < 1 ? card(cam, "old", FULL, pts, 1, facingShade(pts, 0.4), true) : [])];
}

/** Drape: the new slide drops from its top edge like cloth, with a small wobble. */
function drape(right: boolean, t: number, a: number): Layer[] {
  // The drop, then a decaying swing once it hangs
  const cam = { a, d: 2.2 }, u = q2(win(t, 0.25, 0.62)), w = win(t, 0.6, 1), wob = 4 * (1 - w) * Math.sin(w * Math.PI * 2);
  const ang = 90 * (1 - u) + wob * u, pivot = v3(0, -0.5, 0), side = right ? -1 : 1;
  const pts = map4(rect3(cam, FULL), (p) => roll(pitch(p, pivot, -ang), pivot, side * 3 * (1 - u)));
  return [full("old", 1), ...(u > 0 ? card(cam, "new", FULL, pts, 1, facingShade(pts, 0.5), true) : [])];
}

/** Curtains: the old slide parts in the middle, is drawn to the sides, then lifted away. */
function curtains(t: number): Layer[] {
  // Opening (the inner edges move out, more at the top), then lifting off to the sides
  const open = q2(win(t, 0, 0.35)), lift = ein(win(t, 0.62, 0.9));
  const wTop = 0.5 - 0.22 * open, wBot = 0.5 - 0.12 * open, up = 0.15 * lift, sw = 0.75 * lift;
  const left: Q = [[-sw, -up], [wTop - sw, -up], [wBot - 0.6 * sw, 1 - up], [-0.6 * sw, 1 - up]];
  const right: Q = [[1 - wTop + sw, -up], [1 + sw, -up], [1 + 0.6 * sw, 1 - up], [1 - wBot + 0.6 * sw, 1 - up]];
  return [full("new", 1), quadLayer("old", [0, 0, 0.5, 1], left, 1), quadLayer("old", [0.5, 0, 1, 1], right, 1)];
}

/** Wind: the old slide blows away like a sheet towards one side. */
function wind(right: boolean, t: number, a: number): Layer[] {
  const cam = { a, d: 2.2 }, u = ein(win(t, 0.12, 0.8)), side = right ? 1 : -1;
  const pts = map4(rect3(cam, FULL), (p) => { const w = yaw(pitch(p, v3(0, -0.5, 0), -25 * u), v3(0, 0, 0), -side * 20 * u); return v3(w.x + (side * 1.6 * u * a) / 2, w.y - 0.8 * u, w.z + 0.5 * u); });
  return [full("new", 1), ...(u < 1 ? card(cam, "old", FULL, pts, 1, 0, true) : [])];
}

/** Prestige: the old slide lifts at its bottom edge and flies off upwards. */
function prestige(t: number, a: number): Layer[] {
  const cam = { a, d: 2.2 }, lift = q2(win(t, 0.4, 0.62)), fly = ein(win(t, 0.5, 0.85)), pivot = v3(0, -0.5, 0);
  const pts = map4(rect3(cam, FULL), (p) => { const w = roll(pitch(p, pivot, -40 * lift), pivot, -12 * fly); return v3(w.x - (0.4 * fly * a) / 2, w.y - 1.3 * fly, w.z - 0.2 * fly); });
  return [full("new", 1), ...(fly < 1 ? card(cam, "old", FULL, pts, 1, facingShade(pts, 0.3), true) : [])];
}

/** Preset transitions whose "left" variant is written with invX (the others write it for "right"). */
const INVX_LEFT = new Set(["wind", "airplane", "origami"]);

/**
 * The layers of a 3-D transition at progress t on a slide `a` wide per unit of height, or undefined when the kind
 * is not one of them. `option` is the joined option string of TransitionInfo (direction, "content", "inverted",
 * "invX", "bounce", "out").
 */
export function layers3d(type: string, option: string, t: number, a: number): Layer[] | undefined {
  const o = option, right = /(^|-)r($|-)/.test(o), invX = o.includes("invX");
  // p15 presets: left or right from invX (its meaning differs per preset, as PowerPoint writes them)
  const presetRight = INVX_LEFT.has(type) ? !invX : invX;
  // Flip and switch default to the right, the others to the left
  switch (type) {
    case "flip": return flip(right || !/(^|-)l($|-)/.test(o), t, a);
    case "prism": return prism(o.includes("content"), o.includes("inverted"), o, t, a);
    case "gallery": return gallery(right, t, a, false);
    case "conveyor": return gallery(right, t, a, true);
    case "switch": return switchCards(right || !/(^|-)l($|-)/.test(o), t, a);
    case "doors": case "window": return doors(type === "window", !o.includes("vert"), t, a);
    case "ferris": return ferris(right, t, a);
    case "flythrough": return flythrough(o, t);
    case "fallOver": return fallOver(presetRight, t, a);
    case "drape": return drape(presetRight, t, a);
    case "curtains": return curtains(t);
    case "wind": return wind(presetRight, t, a);
    case "prestige": return prestige(t, a);
    // Not a layered 3-D transition: the 2-D compositor handles it
    default: return undefined;
  }
}

// ---- compositing ----

/** Homography from the unit square to a quad: x = (a·u + b·v + c) / (g·u + h·v + 1), y likewise with d, e, f. */
function squareToQuad(q: Q): number[] | undefined {
  const [p0, p1, p2, p3] = q, sx = p0[0] - p1[0] + p2[0] - p3[0], sy = p0[1] - p1[1] + p2[1] - p3[1];
  // Parallelograms are affine; otherwise solve for the perspective terms g and h (Heckbert)
  if (Math.abs(sx) < 1e-12 && Math.abs(sy) < 1e-12) return [p1[0] - p0[0], p3[0] - p0[0], p0[0], p1[1] - p0[1], p3[1] - p0[1], p0[1], 0, 0, 1];
  const dx1 = p1[0] - p2[0], dx2 = p3[0] - p2[0], dy1 = p1[1] - p2[1], dy2 = p3[1] - p2[1], den = dx1 * dy2 - dx2 * dy1;
  if (Math.abs(den) < 1e-15) return undefined;
  const g = (sx * dy2 - dx2 * sy) / den, h = (dx1 * sy - sx * dy1) / den;
  return [p1[0] - p0[0] + g * p1[0], p3[0] - p0[0] + h * p3[0], p0[0], p1[1] - p0[1] + g * p1[1], p3[1] - p0[1] + h * p3[1], p0[1], g, h, 1];
}

/** Inverse of a 3 × 3 matrix (row-major), undefined when singular. */
function invert3(m: readonly number[]): number[] | undefined {
  const [a, b, c, d, e, f, g, h, i] = m as [number, number, number, number, number, number, number, number, number];
  // Adjugate over the determinant
  const A = e * i - f * h, B = -(d * i - f * g), C = d * h - e * g, det = a * A + b * B + c * C;
  if (!Number.isFinite(det) || Math.abs(det) < 1e-18) return undefined;
  return [A / det, -(b * i - c * h) / det, (b * f - c * e) / det, B / det, (a * i - c * g) / det, -(a * f - c * d) / det, C / det, -(a * h - b * g) / det, (a * e - b * d) / det];
}

/** Draws one layer onto `out` (w × h, opaque RGBA) with a projective texture map and bilinear sampling. */
function drawLayer(out: Uint8Array, w: number, h: number, l: Layer, from: Bitmap, to: Bitmap): void {
  const src = l.source === "old" ? from : l.source === "new" ? to : undefined;
  const flat = l.source === "white" ? 255 : 0;
  // Pixel quad and its bounding box on the frame
  const px: Q = l.quad.map((p) => [p[0] * w, p[1] * h] as const) as unknown as Q;
  const hm = squareToQuad(px), inv = hm ? invert3(hm) : undefined;
  if (!inv || !(l.alpha > 0)) return;
  const xs = px.map((p) => p[0]), ys = px.map((p) => p[1]);
  const x0 = Math.max(0, Math.floor(Math.min(...xs))), x1 = Math.min(w, Math.ceil(Math.max(...xs))), y0 = Math.max(0, Math.floor(Math.min(...ys))), y1 = Math.min(h, Math.ceil(Math.max(...ys)));
  const [uv0, uv1, uv2, uv3] = l.uv, [f0, f1, f2, f3] = l.fade;
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
    // Pixel centre → square coordinates; outside the unit square is outside the quad
    const X = x + 0.5, Y = y + 0.5, ww = inv[6]! * X + inv[7]! * Y + inv[8]!;
    if (Math.abs(ww) < 1e-12) continue;
    const u = (inv[0]! * X + inv[1]! * Y + inv[2]!) / ww, v = (inv[3]! * X + inv[4]! * Y + inv[5]!) / ww;
    if (u < 0 || u > 1 || v < 0 || v > 1) continue;
    // Texture coordinate and corner fade, bilinear over the square
    const tu = (uv0[0] * (1 - u) + uv1[0] * u) * (1 - v) + (uv3[0] * (1 - u) + uv2[0] * u) * v;
    const tv = (uv0[1] * (1 - u) + uv1[1] * u) * (1 - v) + (uv3[1] * (1 - u) + uv2[1] * u) * v;
    const fade = (f0 * (1 - u) + f1 * u) * (1 - v) + (f3 * (1 - u) + f2 * u) * v;
    const o = (y * w + x) * 4;
    let r = flat, g = flat, b = flat, sa = 1;
    if (src) {
      // Bilinear sample with clamped edges
      const sx = Math.min(src.width - 1, Math.max(0, tu * src.width - 0.5)), sy = Math.min(src.height - 1, Math.max(0, tv * src.height - 0.5));
      const ix = Math.floor(sx), iy = Math.floor(sy), fx = sx - ix, fy = sy - iy, ix1 = Math.min(src.width - 1, ix + 1), iy1 = Math.min(src.height - 1, iy + 1);
      const at = (cx: number, cy: number, k: number): number => src.rgba[(cy * src.width + cx) * 4 + k]!;
      const mix = (k: number): number => (at(ix, iy, k) * (1 - fx) + at(ix1, iy, k) * fx) * (1 - fy) + (at(ix, iy1, k) * (1 - fx) + at(ix1, iy1, k) * fx) * fy;
      r = mix(0); g = mix(1); b = mix(2); sa = mix(3) / 255;
    }
    const al = clamp01(l.alpha * fade * sa);
    out[o] = Math.round(out[o]! * (1 - al) + r * al); out[o + 1] = Math.round(out[o + 1]! * (1 - al) + g * al); out[o + 2] = Math.round(out[o + 2]! * (1 - al) + b * al); out[o + 3] = 255;
  }
}

/** Composites a 3-D transition frame (layers over black); undefined when the kind is not a 3-D transition. */
export function composite3d(type: string, option: string, from: Bitmap, to: Bitmap, p: number): Bitmap | undefined {
  const w = to.width, h = to.height;
  // The slide's aspect sets the camera's width
  const layers = layers3d(type, option, clamp01(p), w / Math.max(1, h));
  if (!layers) return undefined;
  // The frame starts black (opaque); layers draw in order
  const out = new Uint8Array(w * h * 4);
  for (let i = 3; i < out.length; i += 4) out[i] = 255;
  for (const l of layers) drawLayer(out, w, h, l, from, to);
  return { width: w, height: h, rgba: out };
}
