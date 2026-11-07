// Word drawing shapes: text boxes, shapes and groups of a w:drawing (wps / wpg / wpc) and mc:AlternateContent.
// Engine: $WORDCRAFT docx read/story/drawing.rs (read_drawing, read_group, read_canvas, read_wsp, read_textbox) and
// read/story.rs children_of_choice. Reduced: the shapes are drawn by the shared DrawingML drawer (slides/render.ts), the
// text of a text box by the Word layout (layout.ts layoutTextBox); no 3-D, no ink, no text direction other than horizontal.

import { kid, kids, numAttr, path, attr, type XNode } from "../package/xml.js";
import type { OpcPackage } from "../package/opc.js";
import { emuToPt } from "../color.js";
import { drawShapeTree, type ShapeRoot, type ShapeTextHook } from "../slides/render.js";
import { colorOf, fillOf, type Theme } from "../slides/theme.js";
import type { SceneItem } from "../scene/scene.js";
import { layoutLinkedBox, layoutTextBox, moved, type LinkedBox } from "./layout.js";
import { turnItem, turnPoint } from "../scene/offset.js";
import type { Block, DrawAt, Measurer, TextBody, VectorDraw, VectorResult } from "./model.js";

/** Most text boxes read from one drawing (a hostile group cannot make the reader parse thousands of stories). */
const MAX_TEXT_BOXES = 256;
/** Most shape-tree nodes visited while looking for text boxes. */
const MAX_SHAPE_NODES = 20_000;
/** Deepest chain of alternate-content wrappers followed. */
const MAX_ALTERNATE_DEPTH = 4;

/**
 * What a drawing needs from the document reader: its package and part (relationships of pictures), its theme, a way to
 * parse a text box's w:txbxContent with the document's styles and numbering, and warnings.
 */
export interface ShapeHost {
  readonly pkg: OpcPackage;
  readonly part: string;
  /** The document theme (colours and fonts of shape styles), read once per document. */
  theme(): Theme;
  /** Parses the content of a text box; empty when text boxes nest too deeply. */
  blocks(content: XNode): Block[];
  /** The document's chains of linked text boxes by id (shared by every drawing, which may be on other pages). */
  chains(): Map<string, Chain>;
  warn(code: string): void;
}

/** A chain of linked text boxes: the story (from the first box) and every box by its sequence number. */
export interface Chain { blocks?: readonly Block[]; readonly boxes: Map<number, XNode> }

/** Namespace prefixes a Choice may require and still be understood. Not listed: `wpi` (ink) and `w14` (ink, checkbox), whose Fallback is a picture or glyph we can draw. */
const KNOWN_REQUIRES: ReadonlySet<string> = new Set(["wps", "wpg", "wpc", "a14", "wp14", "w15", "w16se", "w16cid", "w16", "w16cex", "w16sdtdh", "v", "m"]);

/**
 * The branch of an mc:AlternateContent to read: the first Choice whose required namespaces are all known, else the
 * Fallback, else any Choice. Engine: $WORDCRAFT docx read/story.rs children_of_choice.
 */
export function chooseAlternate(ac: XNode): XNode | undefined {
  const choices = kids(ac, "Choice");
  // A Choice is usable when every prefix it requires is one the reader understands
  const usable = choices.find((c) => (attr(c, "Requires") ?? "").split(/\s+/).filter(Boolean).every((r) => KNOWN_REQUIRES.has(r)));
  return usable ?? kid(ac, "Fallback") ?? choices[0];
}

/** Children of a run (or paragraph) with every mc:AlternateContent replaced by the children of its chosen branch. */
export function expandAlternates(nodes: readonly XNode[], depth = 0): readonly XNode[] {
  // Hot path: almost no run holds alternate content, so hand the same list back without copying it
  if (!nodes.some((n) => n.name === "AlternateContent")) return nodes;
  const out: XNode[] = [];
  for (const n of nodes) {
    // Anything else stays; wrappers are followed to a bounded depth so a hostile nest cannot loop
    if (n.name !== "AlternateContent") { out.push(n); continue; }
    // Past the depth limit (or with no usable branch) the wrapper contributes nothing
    const branch = depth < MAX_ALTERNATE_DEPTH ? chooseAlternate(n) : undefined;
    if (branch) out.push(...expandAlternates(kids(branch), depth + 1));
  }
  return out;
}

/** True when the w:drawing's graphic data is a Word shape, group or drawing canvas (checked by URI, before any blip search). */
export function isShapeDrawing(drawing: XNode): boolean {
  const uri = attr(path(kid(drawing, "anchor") ?? kid(drawing, "inline"), "graphic", "graphicData"), "uri") ?? "";
  return uri.endsWith("/wordprocessingShape") || uri.endsWith("/wordprocessingGroup") || uri.endsWith("/wordprocessingCanvas");
}

/** The text boxes of a shape tree, parsed in document order (list numbering follows reading order); linked boxes join their chain. */
function collectTexts(host: ShapeHost, root: XNode, links: Map<XNode, { id: string; seq: number }>): Map<XNode, readonly Block[]> {
  const texts = new Map<XNode, readonly Block[]>();
  // Pre-order walk with an explicit stack (children pushed reversed so they pop in document order)
  const stack: XNode[] = [...kids(root)].reverse();
  let visited = 0;
  while (stack.length) {
    const n = stack.pop()!;
    if (++visited > MAX_SHAPE_NODES) { host.warn("object-not-drawn"); break; }
    if (n.name === "wsp") {
      // A shape with a story: its paragraphs are parsed now (styles and numbering are only at hand while reading)
      const story = path(n, "txbx", "txbxContent");
      // Past the cap the text is dropped and reported, so a hostile group cannot make the reader parse thousands of stories
      if (story && texts.size < MAX_TEXT_BOXES) texts.set(n, host.blocks(story));
      else if (story) host.warn("object-not-drawn");
      // Linked boxes: the first (txbx id) owns the story, the others (linkedTxbx id + seq) continue it
      const headId = attr(kid(n, "txbx"), "id"), link = kid(n, "linkedTxbx");
      const id = link ? attr(link, "id") : story ? headId : undefined, seq = link ? Math.min(1000, Math.max(1, numAttr(link, "seq") ?? 1)) : 0;
      if (id !== undefined) {
        const chains = host.chains();
        const chain = chains.get(id) ?? { boxes: new Map<number, XNode>() };
        const own = texts.get(n);
        if (!link && own) chain.blocks = own;
        if (chain.boxes.size < 64) chain.boxes.set(seq, n);
        chains.set(id, chain);
        links.set(n, { id, seq });
      }
    } else if (n.name === "grpSp" || n.name === "wgp" || n.name === "wpc") stack.push(...[...kids(n)].reverse());
    // Alternate content inside a group: the first Choice, as the drawer does
    else if (n.name === "AlternateContent") stack.push(...[...kids(kid(n, "Choice") ?? n)].reverse());
  }
  return texts;
}

/** Text placement of a text box shape: bodyPr insets (EMU, Word's defaults), anchor, wrapping, style colour and autofit. */
function bodyOf(sp: XNode, rectW: number, rectH: number, theme: Theme): TextBody {
  const bp = kid(sp, "bodyPr");
  // Insets: 0.1" left/right and 0.05" top/bottom unless stated; capped so absurd values cannot move text far away
  const inset = (name: string, dflt: number): number => Math.min(1584, Math.max(0, emuToPt(numAttr(bp, name) ?? dflt)));
  let l = inset("lIns", 91440), t = inset("tIns", 45720), r = inset("rIns", 91440), b = inset("bIns", 45720);
  // An ellipse's text rectangle is the inscribed one: 14.64 % in from each edge
  const prst = attr(kid(kid(sp, "spPr"), "prstGeom"), "prst");
  if (prst === "ellipse" || prst === "flowChartConnector") { l += rectW * 0.1464; r += rectW * 0.1464; t += rectH * 0.1464; b += rectH * 0.1464; }
  const anchor = attr(bp, "anchor");
  // The style's font reference gives the text colour (white on a dark fill); absent → runs keep their own or black
  const color = colorOf(kid(kid(sp, "style"), "fontRef"), theme);
  // normAutofit: the scale Word stored after shrinking text to fit (thousandths of a percent)
  const fit = kid(bp, "normAutofit");
  const fontScale = (numAttr(fit, "fontScale") ?? 100000) / 100000, lineReduction = (numAttr(fit, "lnSpcReduction") ?? 0) / 100000;
  const shrink = fit && fontScale > 0 && fontScale < 1 ? { fontScale, lineReduction: Math.min(0.5, Math.max(0, lineReduction)) } : undefined;
  return {
    // Text is cut off at the shape's edges unless the shape grows to fit it
    inset: { l, t, r, b }, anchor: anchor === "ctr" ? "ctr" : anchor === "b" ? "b" : "t", wrap: attr(bp, "wrap") !== "none", clip: !kid(bp, "spAutoFit"),
    ...(color ? { color } : {}), ...(shrink ? { shrink } : {}),
  };
}

/** Quarter turn of the text inside its box (bodyPr vert): "vert" runs down (90°), "vert270" up (270°); stacked and Mongolian text are approximated. */
function textTurn(sp: XNode): number {
  const v = attr(kid(sp, "bodyPr"), "vert") ?? "horz";
  return v === "vert270" ? 270 : v === "horz" || v === "" ? 0 : 90;
}

/** A result turned `deg` degrees clockwise about (cx, cy): items turn, link boxes grow to the turned bounds, text runs record the turn. */
export function turned(r: VectorResult, deg: number, cx: number, cy: number): VectorResult {
  const links = (r.links ?? []).map((l) => {
    // The link's turned corners give its new axis-aligned box
    const pts = [[l.rect.x, l.rect.y], [l.rect.x + l.rect.w, l.rect.y], [l.rect.x, l.rect.y + l.rect.h], [l.rect.x + l.rect.w, l.rect.y + l.rect.h]].map(([x, y]) => turnPoint(x!, y!, deg, cx, cy));
    const xs = pts.map((q) => q[0]), ys = pts.map((q) => q[1]);
    return { ...l, rect: { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) } };
  });
  // Runs keep their unturned geometry and say how they are turned (selection maps through it); a run turned twice
  // about different centres cannot be described that way and leaves the text layer
  const runs = (r.runs ?? []).flatMap((t) => (t.turn ? [] : [{ ...t, turn: { deg, cx, cy } }]));
  return { items: r.items.map((it) => turnItem(it, deg, cx, cy)), runs, links };
}

/**
 * Reads a shape, group or canvas drawing (`w` × `h` points, the frame's size) into a vector draw. The group's child
 * space is mapped into the frame; shapes, pictures and fills are drawn by the DrawingML drawer; text boxes are laid out
 * by the Word layout inside their boxes. `undefined` when the drawing holds nothing drawable.
 */
export function loadShapes(host: ShapeHost, drawing: XNode, w: number, h: number): VectorDraw | undefined {
  const gd = path(kid(drawing, "anchor") ?? kid(drawing, "inline"), "graphic", "graphicData");
  const group = kid(gd, "wgp"), canvas = kid(gd, "wpc"), lone = kid(gd, "wsp");
  // 1. The tree to draw and the transform of its root
  let tree: XNode, root: ShapeRoot;
  if (group) {
    // A group maps its child space (chOff/chExt) onto the frame: scale = frame / child extent, origin at -chOff × scale
    const xf = path(group, "grpSpPr", "xfrm");
    const chExt = kid(xf, "chExt"), chOff = kid(xf, "chOff");
    const cw = emuToPt(numAttr(chExt, "cx") ?? 0), ch = emuToPt(numAttr(chExt, "cy") ?? 0);
    const sx = cw > 0 ? w / cw : 1, sy = ch > 0 ? h / ch : 1;
    tree = group;
    root = { ox: -emuToPt(numAttr(chOff, "x") ?? 0) * sx, oy: -emuToPt(numAttr(chOff, "y") ?? 0) * sy, sx, sy };
  } else if (canvas) {
    // A drawing canvas keeps its members' offsets from its own top-left corner, unscaled
    tree = canvas;
    root = { ox: 0, oy: 0, sx: 1, sy: 1 };
  } else if (lone) {
    // A lone shape lands on the frame's origin whatever offset its own transform states
    const off = path(lone, "spPr", "xfrm", "off");
    tree = { name: "spTree", attrs: {}, children: [lone] };
    root = { ox: -emuToPt(numAttr(off, "x") ?? 0), oy: -emuToPt(numAttr(off, "y") ?? 0), sx: 1, sy: 1 };
  } else return undefined;
  // 2. Text boxes are parsed now, while the document's styles and numbering are at hand
  const links = new Map<XNode, { id: string; seq: number }>();
  const texts = collectTexts(host, tree, links);
  const chains = host.chains();
  const theme = host.theme();
  // A canvas paints its own background (wpc:bg) under its members
  const bg = canvas ? fillOf(kid(canvas, "bg"), theme) : undefined;
  const back: SceneItem[] = bg?.kind === "solid" ? [{ type: "rect", x: 0, y: 0, w, h, fill: bg.color }] : [];
  // 3. Drawing is deferred to layout time, when the font metrics and the page are known
  return (m: Measurer, at?: DrawAt) => {
    const hook: ShapeTextHook = (sp, box) => {
      // A box of a chain with more than one box shows its share of the chain's story
      const link = links.get(sp), chain = link ? chains.get(link.id) : undefined;
      if (link && chain && chain.blocks && chain.boxes.size > 1) {
        const order = [...chain.boxes.entries()].sort((a, b) => a[0] - b[0]);
        const size = (n: XNode): { w: number; h: number } => { const e = path(n, "spPr", "xfrm", "ext"); return { w: emuToPt(numAttr(e, "cx") ?? 0), h: emuToPt(numAttr(e, "cy") ?? 0) }; };
        const boxes: LinkedBox[] = order.map(([, n]) => { const s = n === sp ? { w: box.rect.w, h: box.rect.h } : size(n); return { ...s, body: bodyOf(n, s.w, s.h, theme) }; });
        const index = order.findIndex(([, n]) => n === sp);
        const r = moved(layoutLinkedBox(chain.blocks, boxes, index, m, at), box.rect.x, box.rect.y);
        return { items: r.items, runs: r.runs ?? [], ...(r.links ? { links: r.links } : {}) };
      }
      // Only shapes that had a w:txbxContent have text for us
      const blocks = texts.get(sp);
      if (!blocks) return undefined;
      // Vertical text is laid out as horizontal text in the box turned on its side (width and height swap), around the centre
      const quarter = textTurn(sp), swap = quarter !== 0;
      const bw = swap ? box.rect.h : box.rect.w, bh = swap ? box.rect.w : box.rect.h;
      const cx = box.rect.x + box.rect.w / 2, cy = box.rect.y + box.rect.h / 2;
      const body = bodyOf(sp, bw, bh, theme);
      // The text is laid out at its own origin, centred on the shape's centre
      const placed = moved(layoutTextBox(blocks, { w: bw, h: bh }, body, m, at), cx - bw / 2, cy - bh / 2);
      // The shape's own turn adds to the text's quarter turn; both are about the centre (flips never mirror text)
      const deg = (((box.rot + quarter) % 360) + 360) % 360;
      const out = deg === 0 ? placed : turned(placed, deg, cx, cy);
      return { items: out.items, runs: out.runs ?? [], ...(out.links ? { links: out.links } : {}) };
    };
    const drawn = drawShapeTree(host.pkg, host.part, tree, root, theme, m, hook);
    return { items: [...back, ...drawn.items], runs: drawn.runs, links: drawn.links };
  };
}
