// Text selection maths over engine text runs (WordCraft `layout::hit`, DeckCraft `TextLayout::hit`).

import type { Pos, TextRun } from "../../domain/models.js";
import type { PointPt, RectPt } from "../../domain/units.js";

/** Orders two positions (page, run, offset) so `from` is first. */
export function orderPositions(a: Pos, b: Pos): { readonly from: Pos; readonly to: Pos } {
  // Compare page, then run, then character offset
  const cmp = a.page - b.page || a.run - b.run || a.offset - b.offset;
  return cmp <= 0 ? { from: a, to: b } : { from: b, to: a };
}

/** A point turned `deg` degrees clockwise (y down) about (cx, cy). */
function turnPoint(x: number, y: number, deg: number, cx: number, cy: number): PointPt {
  const a = (deg * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
  return { x: cx + (x - cx) * cos - (y - cy) * sin, y: cy + (x - cx) * sin + (y - cy) * cos };
}

/** A rectangle of a turned run's frame as it appears on the page: the box around its turned corners. */
function pageRect(r: RectPt, turn: TextRun["turn"]): RectPt {
  if (!turn) return r;
  // The four corners turned; their bounds (exact for quarter turns, the usual case)
  const pts = [[r.x, r.y], [r.x + r.w, r.y], [r.x, r.y + r.h], [r.x + r.w, r.y + r.h]].map(([x, y]) => turnPoint(x!, y!, turn.deg, turn.cx, turn.cy));
  const xs = pts.map((p) => p.x), ys = pts.map((p) => p.y);
  return { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
}

/** Nearest character boundary to a point within one page's runs (used by engines and fallbacks). */
export function positionAt(page: number, runs: readonly TextRun[], pt0: PointPt): Pos | undefined {
  let best: { pos: Pos; dist: number } | undefined;
  runs.forEach((r, run) => {
    // A turned run is hit-tested in its own frame: turn the point back
    const pt = r.turn ? turnPoint(pt0.x, pt0.y, -r.turn.deg, r.turn.cx, r.turn.cy) : pt0;
    // Vertical distance from the run's line box (0 when inside it)
    const dy = pt.y < r.rect.y ? r.rect.y - pt.y : pt.y > r.rect.y + r.rect.h ? pt.y - (r.rect.y + r.rect.h) : 0;
    // Nearest boundary horizontally: the first edge to the right of the point's midpoint
    let offset = r.edgesPt.length - 1;
    for (let i = 0; i < r.edgesPt.length - 1; i++) {
      const mid = ((r.edgesPt[i] ?? 0) + (r.edgesPt[i + 1] ?? 0)) / 2;
      if (pt.x < mid) { offset = i; break; }
    }
    const x = r.edgesPt[offset] ?? r.rect.x;
    // Lines win over horizontal closeness: weight vertical distance strongly
    const dist = dy * 1000 + Math.abs(pt.x - x);
    if (!best || dist < best.dist) best = { pos: { page, run, offset }, dist };
  });
  return best?.pos;
}

/** Highlight rectangles for a selection that may span runs and pages. */
export function selectionRects(from: Pos, to: Pos, runsOf: (page: number) => readonly TextRun[]): readonly { readonly page: number; readonly rect: RectPt }[] {
  // Normalise direction, then take one rectangle per run slice across pages
  const { from: a, to: b } = orderPositions(from, to);
  const out: { page: number; rect: RectPt }[] = [];
  for (let page = a.page; page <= b.page; page++) {
    const runs = runsOf(page);
    // First and last run index of the selection on this page
    const r0 = page === a.page ? a.run : 0;
    const r1 = page === b.page ? b.run : runs.length - 1;
    for (let ri = r0; ri <= r1; ri++) {
      const run = runs[ri];
      if (!run) continue;
      // Character span within the run: clipped at the selection ends
      const c0 = page === a.page && ri === a.run ? a.offset : 0;
      const c1 = page === b.page && ri === b.run ? b.offset : run.text.length;
      if (c1 <= c0) continue;
      const x0 = run.edgesPt[c0] ?? run.rect.x, x1 = run.edgesPt[c1] ?? run.rect.x + run.rect.w;
      // Turned runs highlight the page box of their turned slice
      out.push({ page, rect: pageRect({ x: x0, y: run.rect.y, w: Math.max(0, x1 - x0), h: run.rect.h }, run.turn) });
    }
  }
  return out;
}

/** The selected text; runs on different lines are separated by newlines. */
export function selectionText(from: Pos, to: Pos, runsOf: (page: number) => readonly TextRun[]): string {
  // Same walk as selectionRects; run slices are joined with newlines
  const { from: a, to: b } = orderPositions(from, to);
  const parts: string[] = [];
  for (let page = a.page; page <= b.page; page++) {
    const runs = runsOf(page);
    const r0 = page === a.page ? a.run : 0;
    const r1 = page === b.page ? b.run : runs.length - 1;
    for (let ri = r0; ri <= r1; ri++) {
      const run = runs[ri];
      if (!run) continue;
      // Clip the first and last run at the selection ends
      const c0 = page === a.page && ri === a.run ? a.offset : 0;
      const c1 = page === b.page && ri === b.run ? b.offset : run.text.length;
      parts.push(run.text.slice(c0, c1));
    }
  }
  return parts.join("\n");
}
