// Morph transition: shapes matched between two slides move and resize from their old box to their new one, the
// others fade out or in; one scene is built from both slides' scenes and drawn with per-shape animation states.
// Engine: $DECKCRAFT anim::morph (morph_pairs: forced !!name, same name, same text; morph_xfrm: boxes interpolated
// linearly; morph_frame: unmatched shapes fade, smoothstep timing). Reduced: matched shapes cross-fade from the old
// look to the new one instead of morphing geometry, colours, crops and text word by word, and the reference's fourth
// pass (same kind and preset geometry) is skipped because rendered shapes do not keep their kind.

import type { BoxPt, Scene, SceneItem, ShapeState } from "../scene/scene.js";
import type { PlacedShape, SlideRender } from "./render.js";

/** Shape ids of the old slide's items in the combined scene: negative, so they never meet the new slide's. */
const oldId = (id: number): number => -1 - id;
/** The old slide's background and its master/layout decorations, faded out as one. */
const OLD_BG = -1e12, OLD_DECOR = -1e12 - 1;

/** Pairs (old shape id, new shape id): forced `!!` names first, then equal names, then equal non-empty text. */
export function morphPairs(a: readonly PlacedShape[], b: readonly PlacedShape[]): [number, number][] {
  // Passes from the strongest match to the weakest
  const pairs: [number, number][] = [], usedA = new Set<number>(), usedB = new Set<number>();
  const passes: ((x: PlacedShape, y: PlacedShape) => boolean)[] = [
    (x, y) => !!x.name?.startsWith("!!") && x.name === y.name,
    (x, y) => !!x.name && x.name === y.name,
    (x, y) => !!x.text?.trim() && x.text === y.text,
  ];
  // Each pass pairs the shapes still free; every shape is used once
  for (const pass of passes) for (const sa of a) {
    if (usedA.has(sa.shapeId)) continue;
    const sb = b.find((y) => !usedB.has(y.shapeId) && pass(sa, y));
    if (!sb) continue;
    usedA.add(sa.shapeId); usedB.add(sb.shapeId);
    pairs.push([sa.shapeId, sb.shapeId]);
  }
  return pairs;
}

/** Smoothstep (Morph's timing in the reference). */
const smooth = (p: number): number => { const t = Math.min(1, Math.max(0, Number.isFinite(p) ? p : 0)); return t * t * (3 - 2 * t); };

/** A state that moves and scales box `r` onto box `x` (about the centre of `r`) at an opacity. */
function onto(r: BoxPt, x: BoxPt, opacity: number): ShapeState {
  // Offset of the centres and the size ratio; a zero-size box keeps its size
  return { visible: opacity > 0, opacity, dx: x.x + x.w / 2 - (r.x + r.w / 2), dy: x.y + x.h / 2 - (r.y + r.h / 2), sx: r.w > 0 ? x.w / r.w : 1, sy: r.h > 0 ? x.h / r.h : 1, rotate: 0, box: r };
}

/** A plain state at an opacity. */
const faded = (opacity: number): ShapeState => ({ visible: opacity > 0, opacity, dx: 0, dy: 0, sx: 1, sy: 1, rotate: 0 });

/**
 * The combined scene of a Morph frame at progress t from slide `a` to slide `b`, and the state of each of its
 * shapes. Drawing order: the new background and decorations, the old background and decorations fading out, the old
 * shapes (fading, or moving towards their match), then the new shapes (fading in, or moving from their match).
 */
export function morphScene(a: SlideRender, b: SlideRender, t: number): { readonly scene: Scene; readonly state: (shape: number) => ShapeState | undefined } {
  const s = smooth(t), states = new Map<number, ShapeState>();
  const boxA = new Map(a.shapes.map((x) => [x.shapeId, x.rect] as const)), boxB = new Map(b.shapes.map((x) => [x.shapeId, x.rect] as const));
  const pairs = morphPairs(a.shapes, b.shapes), toB = new Map(pairs), toA = new Map(pairs.map(([x, y]) => [y, x] as const));
  // Matched shapes: the old copy stays opaque for the first half, the new one covers it over the first half
  const oldOp = s < 0.5 ? 1 : 2 * (1 - s), newOp = Math.min(1, 2 * s);
  const lerp = (p: BoxPt, q: BoxPt): BoxPt => ({ x: p.x + (q.x - p.x) * s, y: p.y + (q.y - p.y) * s, w: p.w + (q.w - p.w) * s, h: p.h + (q.h - p.h) * s });
  const items: SceneItem[] = [];
  // 1. The new slide's decorations, then the old background and decorations fading out over them
  const firstA = a.firstShapeItem ?? 0, firstB = b.firstShapeItem ?? 0;
  items.push(...b.scene.items.slice(0, firstB));
  items.push({ type: "rect", x: 0, y: 0, w: a.scene.width, h: a.scene.height, fill: a.scene.background ?? "#ffffff", shape: OLD_BG });
  for (const it of a.scene.items.slice(0, firstA)) items.push({ ...it, shape: OLD_DECOR });
  states.set(OLD_BG, faded(1 - s)); states.set(OLD_DECOR, faded(1 - s));
  // 2. Old shapes: unmatched ones fade out, matched ones travel towards their partner's box
  for (const it of a.scene.items.slice(firstA)) {
    const id = it.shape;
    if (id === undefined) { items.push({ ...it, shape: OLD_DECOR }); continue; }
    items.push({ ...it, shape: oldId(id) });
    if (states.has(oldId(id))) continue;
    const partner = toB.get(id), ra = boxA.get(id), rb = partner !== undefined ? boxB.get(partner) : undefined;
    states.set(oldId(id), ra && rb ? onto(ra, lerp(ra, rb), oldOp) : faded(1 - s));
  }
  // 3. New shapes: unmatched ones fade in, matched ones travel from their partner's box
  for (const it of b.scene.items.slice(firstB)) {
    items.push(it);
    const id = it.shape;
    if (id === undefined || states.has(id)) continue;
    const partner = toA.get(id), rb = boxB.get(id), ra = partner !== undefined ? boxA.get(partner) : undefined;
    states.set(id, ra && rb ? onto(rb, lerp(ra, rb), newOp) : faded(s));
  }
  return { scene: { width: b.scene.width, height: b.scene.height, ...(b.scene.background ? { background: b.scene.background } : {}), items }, state: (id) => states.get(id) };
}
