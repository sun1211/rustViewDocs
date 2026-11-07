// Moving display-list items by an offset (embedding a chart or a SmartArt drawing into a page or a slide).
// Path data is translated command by command, so arc radii and flags are left untouched.

import type { DrawItem } from "@viewdocs/core";
import type { SceneItem } from "./scene.js";

/** Number of arguments of each SVG path command and which of them are x (1) / y (2) coordinates. */
const ARGS: Record<string, readonly number[]> = {
  M: [1, 2], L: [1, 2], T: [1, 2], H: [1], V: [2], C: [1, 2, 1, 2, 1, 2], S: [1, 2, 1, 2], Q: [1, 2, 1, 2],
  // Arcs: rx ry (3 = a length) rotation large-arc sweep (0 = not a coordinate) x y
  A: [3, 3, 0, 0, 0, 1, 2], Z: [],
};

/** Rewrites every number of path data by its role (1 = x, 2 = y, 3 = length, 0 = other); relative flags the command. */
function mapPath(d: string, f: (v: number, role: number, relative: boolean) => number): string {
  // Tokens: command letters and numbers (with exponents); absurdly long data is returned unchanged
  const tokens = d.match(/[MLHVCSQTAZmlhvcsqtaz]|-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  if (tokens.length > 200_000) return d;
  const out: string[] = [];
  let cmd = "", argi = 0;
  for (const tk of tokens) {
    // A letter switches the command; numbers cycle through its argument roles (implicit repeats)
    if (/[A-Za-z]/.test(tk)) { cmd = tk; argi = 0; out.push(tk); continue; }
    const roles = ARGS[cmd.toUpperCase()] ?? [];
    const role = roles.length ? roles[argi % roles.length] ?? 0 : 0;
    argi++;
    out.push(String(Math.round(f(Number(tk), role, cmd !== cmd.toUpperCase()) * 1000) / 1000));
  }
  return out.join(" ");
}

/** Scales path data about the origin by s: coordinates and arc radii scale, rotations and flags do not. */
export function scalePath(d: string, s: number): string {
  return mapPath(d, (v, role) => (role ? v * s : v));
}

/** Translates absolute path data by (dx, dy); relative commands and arc radii are unchanged. */
export function translatePath(d: string, dx: number, dy: number): string {
  return mapPath(d, (v, role, relative) => (relative ? v : role === 1 ? v + dx : role === 2 ? v + dy : v));
}

/** Moves one drawing primitive (core `DrawItem` or engine `SceneItem`) by (dx, dy). */
export function offsetItem(it: DrawItem | SceneItem, dx: number, dy: number): SceneItem {
  // A clip box moves with its item
  const moved = offsetShape(it, dx, dy);
  return "clip" in it && it.clip ? { ...moved, clip: { ...it.clip, x: it.clip.x + dx, y: it.clip.y + dy } } : moved;
}

/** Moves the geometry of one primitive (without its clip). */
function offsetShape(it: DrawItem | SceneItem, dx: number, dy: number): SceneItem {
  // Boxes and text move by their origin, lines by both ends, paths command by command
  switch (it.type) {
    case "rect": case "image": return { ...it, x: it.x + dx, y: it.y + dy } as SceneItem;
    // Turned text rotates about an origin in the same space as its position, so the origin moves with it
    case "text": return { ...it, x: it.x + dx, y: it.y + dy, ...("origin" in it && it.origin ? { origin: { x: it.origin.x + dx, y: it.origin.y + dy } } : {}) } as SceneItem;
    case "line": return { ...it, x1: it.x1 + dx, y1: it.y1 + dy, x2: it.x2 + dx, y2: it.y2 + dy };
    case "path": return { ...it, d: translatePath(it.d, dx, dy) };
  }
}

/** A point turned `deg` degrees clockwise (y points down) about (cx, cy). */
export function turnPoint(x: number, y: number, deg: number, cx: number, cy: number): readonly [number, number] {
  const r = (deg * Math.PI) / 180, cos = Math.cos(r), sin = Math.sin(r);
  // Standard rotation of the offset from the centre; with y down a positive angle reads clockwise
  return [cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos];
}

/**
 * Turns one primitive `deg` degrees clockwise about (cx, cy): text gets the scene's own rotation, lines turn at both ends and
 * boxes become polygons. Pictures and free paths are returned as they are (the scene has no transform for them).
 */
export function turnItem(it: SceneItem, deg: number, cx: number, cy: number): SceneItem {
  // A clip box becomes the box around its turned corners (clips stay axis-aligned)
  const turned = turnShape(it, deg, cx, cy);
  if (!it.clip) return turned;
  const c = it.clip, pts = [[c.x, c.y], [c.x + c.w, c.y], [c.x, c.y + c.h], [c.x + c.w, c.y + c.h]].map(([x, y]) => turnPoint(x!, y!, deg, cx, cy));
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
  return { ...turned, clip: { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) } };
}

/** Turns the geometry of one primitive (without its clip). */
function turnShape(it: SceneItem, deg: number, cx: number, cy: number): SceneItem {
  switch (it.type) {
    // Text carries its rotation; one already turned about its own origin (a watermark) is left alone
    case "text": return it.rotate ? it : { ...it, rotate: deg, origin: { x: cx, y: cy } };
    case "line": {
      const [x1, y1] = turnPoint(it.x1, it.y1, deg, cx, cy), [x2, y2] = turnPoint(it.x2, it.y2, deg, cx, cy);
      return { ...it, x1, y1, x2, y2 };
    }
    case "rect": {
      // The four corners in order, as a closed polygon with the same paint and outline
      const { type: _t, x, y, w, h, radius: _r, ...rest } = it;
      const d = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(([px, py], i) => `${i ? "L" : "M"}${turnPoint(px!, py!, deg, cx, cy).map((v) => Math.round(v * 1000) / 1000).join(" ")}`).join(" ") + " Z";
      return { type: "path", d, ...rest };
    }
    case "image": case "path": return it;
  }
}
