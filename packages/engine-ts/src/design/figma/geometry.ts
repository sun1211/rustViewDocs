// Geometry blobs of a Figma file: the resolved outline of every shape and glyph, as path commands. A blob is a run of commands, each one byte (0 close,
// 1 move, 2 line, 3 quadratic, 4 cubic) followed by its points as little-endian f32 pairs. Blobs are untrusted: a short, unknown or non-finite one gives
// no path.
// Engine: $FIGCRAFT format (fig/map/layer: svg_path, MAX_COMMANDS).

import { PdfPath } from "../../pdf/geometry.js";
import { isRec, num, str } from "../../vector/model.js";
import type { DPath } from "../model.js";

/** Most commands read from one blob. */
const MAX_COMMANDS = 200_000;

/** Points each command carries. */
const POINTS: readonly number[] = [0, 1, 1, 2, 3];

/** The path of a geometry blob, or undefined when it is damaged. A close with no open subpath is ignored (glyph blobs begin with one). */
export function pathFromBlob(b: Uint8Array): PdfPath | undefined {
  const out = new PdfPath();
  // Little-endian reads straight over the blob's bytes
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  let i = 0, n = 0, cx = 0, cy = 0, open = false;
  while (i < b.length) {
    // 1. The command and its points, read within bounds
    if (++n > MAX_COMMANDS) return undefined;
    const cmd = b[i++]!;
    const count = POINTS[cmd];
    if (count === undefined || i + count * 8 > b.length) return undefined;
    // The command's points, each of which must be finite
    const p: number[] = [];
    for (let k = 0; k < count * 2; k++) { const x = dv.getFloat32(i, true); if (!Number.isFinite(x)) return undefined; p.push(x); i += 4; }
    // 2. The verb: quadratics are raised to cubics
    switch (cmd) {
      case 0: if (open) { out.close(); open = false; } break;
      case 1: out.moveTo(p[0]!, p[1]!); cx = p[0]!; cy = p[1]!; open = true; break;
      case 2: if (!open) { out.moveTo(cx, cy); open = true; } out.lineTo(p[0]!, p[1]!); cx = p[0]!; cy = p[1]!; break;
      case 3: {
        if (!open) { out.moveTo(cx, cy); open = true; }
        const qx = p[0]!, qy = p[1]!, x = p[2]!, y = p[3]!;
        out.curveTo(cx + (2 / 3) * (qx - cx), cy + (2 / 3) * (qy - cy), x + (2 / 3) * (qx - x), y + (2 / 3) * (qy - y), x, y);
        cx = x; cy = y;
        break;
      }
      default: {
        if (!open) { out.moveTo(cx, cy); open = true; }
        out.curveTo(p[0]!, p[1]!, p[2]!, p[3]!, p[4]!, p[5]!);
        cx = p[4]!; cy = p[5]!;
      }
    }
  }
  return out;
}

/** The stored outlines of a node (`fillGeometry` or `strokeGeometry`): one per entry with a readable, non-empty blob; each has its winding rule. */
export function outlinesOf(list: readonly unknown[], blob: (index: number) => PdfPath | undefined): readonly DPath[] {
  // Entries become outlines in file order
  const out: DPath[] = [];
  // At most 256 entries per node; entries without a usable blob are dropped
  for (const e of list.slice(0, 256)) {
    if (!isRec(e)) continue;
    const path = blob(num(e["commandsBlob"], -1));
    if (path && !path.empty) out.push({ path, evenOdd: str(e["windingRule"], "NONZERO") === "ODD" });
  }
  return out;
}
