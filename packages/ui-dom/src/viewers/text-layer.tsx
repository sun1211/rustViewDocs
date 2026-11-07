// The text layer (architect §4.1, §11 Accessibility): transparent, positioned spans from the engine's text runs.
// It gives native selection, find-in-page and screen-reader access to pages drawn as bitmaps.
import { useLayoutEffect, type ReactElement } from "react";
import type { TextRun } from "@viewdocs/core/domain";
import { useElement } from "../dom-hooks.js";

/** Props of the text layer. */
export interface TextLayerProps {
  readonly page: number;
  readonly runs: readonly TextRun[];
  /** CSS pixels per point at the current zoom. */
  readonly cssPerPt: number;
}

/** One span per run, placed at the run's rectangle; `data-run` lets the copy handler map a selection back to a position. */
export function TextLayer({ page, runs, cssPerPt }: TextLayerProps): ReactElement {
  // Spans are placed in CSS px from point rectangles
  // Their width is adjusted after layout
  const [layer, ref] = useElement<HTMLDivElement>();
  // Stretch each span horizontally so its width matches the engine's measurement (fonts differ from the page's)
  useLayoutEffect(() => { if (layer) fitSpans(layer, runs, cssPerPt); }, [layer, runs, cssPerPt]);
  return (
    <div ref={ref} className="vd-textlayer" data-page={page} data-testid="text-layer">
      {runs.map((run, i) => <span key={i} data-run={i} style={getRunStyle(run, cssPerPt)}>{run.text}</span>)}
    </div>
  );
}

/** Position and size of a run in CSS pixels. */
function getRunStyle(run: TextRun, k: number): { left: number; top: number; fontSize: number; lineHeight: string; transform?: string } {
  const h = run.rect.h * k;
  // The font box is the run's height; line-height equals it so the span is exactly one line tall
  const base = { left: run.rect.x * k, top: run.rect.y * k, fontSize: h, lineHeight: `${h}px` };
  // Turned text (rotated or vertical text boxes) turns its span the same way, until fitSpans adds the width fit
  const turn = turnTransform(run, k);
  return turn ? { ...base, transform: turn } : base;
}

/** The CSS turn of a run's span (about the run's turn centre, relative to the span's top-left corner), or "". */
export function turnTransform(run: TextRun, k: number): string {
  if (!run.turn || run.turn.deg % 360 === 0) return "";
  const ox = (run.turn.cx - run.rect.x) * k, oy = (run.turn.cy - run.rect.y) * k;
  return `translate(${ox.toFixed(2)}px, ${oy.toFixed(2)}px) rotate(${run.turn.deg}deg) translate(${(-ox).toFixed(2)}px, ${(-oy).toFixed(2)}px)`;
}

/** Scales every span horizontally to its run's width (reads all widths first, then writes, to avoid layout thrashing). */
export function fitSpans(layer: HTMLElement, runs: readonly TextRun[], k: number): void {
  const spans = Array.from(layer.children) as HTMLElement[];
  // 1. Read phase: natural width of each span
  const natural = spans.map((s) => s.getBoundingClientRect().width);
  // 2. Write phase: scaleX from natural to target width; skip spans that are already close
  spans.forEach((span, i) => {
    // Positions are relative to the page box
    const target = (runs[i]?.rect.w ?? 0) * k;
    const width = natural[i] ?? 0;
    const scale = width > 0 && target > 0 ? target / width : 1;
    // A turned run keeps its turn; the width fit applies in the run's own frame (rightmost transform first)
    const fit = Math.abs(scale - 1) > 0.01 ? `scaleX(${scale.toFixed(4)})` : "";
    const turn = runs[i] ? turnTransform(runs[i]!, k) : "";
    span.style.transform = [turn, fit].filter(Boolean).join(" ");
  });
}

/** A text position in a page: which run and which character offset. */
export interface DomPosition {
  readonly page: number;
  readonly run: number;
  readonly offset: number;
}

/** Maps a DOM selection point (a text node inside a run span) back to a document position. */
export function positionFromNode(node: Node, offset: number): DomPosition | undefined {
  // The text node's parent is the run span; the span's parent is the page layer
  const span = node.nodeType === Node.TEXT_NODE ? node.parentElement : (node as Element);
  const layer = span?.closest<HTMLElement>(".vd-textlayer");
  const runAttr = span?.closest<HTMLElement>("[data-run]")?.dataset.run;
  const pageAttr = layer?.dataset.page;
  if (runAttr === undefined || pageAttr === undefined) return undefined;
  return { page: Number(pageAttr), run: Number(runAttr), offset };
}
