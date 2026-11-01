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
  // Boxes and text move by their origin, lines by both ends, paths command by command
  switch (it.type) {
    case "rect": case "image": case "text": return { ...it, x: it.x + dx, y: it.y + dy } as SceneItem;
    case "line": return { ...it, x1: it.x1 + dx, y1: it.y1 + dy, x2: it.x2 + dx, y2: it.y2 + dy };
    case "path": return { ...it, d: translatePath(it.d, dx, dy) };
  }
}
