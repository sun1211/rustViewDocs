// A small writer of FigCraft documents for tests: builds the `document.json` the reference's `serde` model writes (a node table keyed by id, parent and children
// links, transforms, fills and strokes as lists of paints, effects) from nested specs, and packs it as a `.figcraft` zip or as bare JSON. The documents are written
// from the schema in the study (`research/figcraft-study-and-port.md` §5.1), not exported by FigCraft.
import { strToU8, zipSync } from "fflate";

/** A JSON object. */
export type J = Record<string, unknown>;
/** A node spec: its type, its properties and its children. */
export interface Spec { readonly type: string; readonly props: J; readonly children: readonly Spec[] }

/** A node spec. */
export const fig = (type: string, props: J = {}, children: readonly Spec[] = []): Spec => ({ type, props, children });
/** A transform that moves a node to (x, y). */
export const at = (x: number, y: number): readonly number[] => [1, 0, 0, 1, x, y];
/** A colour from 0..255 bytes. */
export const rgba = (r: number, g: number, b: number, a = 1): J => ({ r: r / 255, g: g / 255, b: b / 255, a });
/** A solid paint. */
export const solid = (r: number, g: number, b: number, a = 1, extra: J = {}): J => ({ type: "solid", color: rgba(r, g, b, a), opacity: 1, visible: true, blend: "normal", ...extra });
/** A gradient paint over `stops` ([position, colour]). */
export const gradient = (kind: string, stops: readonly (readonly [number, J])[], from: readonly number[], to: readonly number[], width: readonly number[], extra: J = {}): J => ({
  type: "gradient", kind, stops: stops.map(([position, color]) => ({ position, color })), from, to, width, opacity: 1, visible: true, blend: "normal", ...extra,
});
/** A box node of a type with a position and size. */
export const box = (type: string, x: number, y: number, w: number, h: number, props: J = {}, children: readonly Spec[] = []): Spec => fig(type, { transform: at(x, y), width: w, height: h, ...props }, children);
/** A rectangle with a fill. */
export const rect = (x: number, y: number, w: number, h: number, fill: J, props: J = {}): Spec => box("rectangle", x, y, w, h, { fills: [fill], ...props });
/** A frame. */
export const frame = (x: number, y: number, w: number, h: number, props: J = {}, children: readonly Spec[] = []): Spec => box("frame", x, y, w, h, props, children);
/** A text node with one style. */
export function textNode(x: number, y: number, w: number, h: number, characters: string, size: number, fill: J = solid(0, 0, 0), extra: J = {}, style: J = {}): Spec {
  return box("text", x, y, w, h, {
    characters, fills: [fill], style: { font_family: "Inter", font_style: "Regular", font_size: size, line_height: { unit: "percent", value: 120 }, letter_spacing: { unit: "percent", value: 0 }, decoration: "none", case: "original", fills: undefined, link: undefined, ...style }, ...extra,
  });
}
/** A stroke record. */
export const strokeOf = (weight: number, align = "inside", extra: J = {}): J => ({ weight, align, sides: undefined, cap_start: "none", cap_end: "none", join: "miter", miter_limit: 4, dashes: [], ...extra });
/** A drop shadow effect. */
export const dropShadow = (color: J, dx: number, dy: number, radius: number, extra: J = {}): J => ({ type: "dropShadow", color, offset: [dx, dy], radius, spread: 0, blend: "normal", show_behind: false, visible: true, ...extra });

/** A page spec: a canvas colour and its top-level nodes. */
export interface PageSpec { readonly name?: string; readonly background?: J; readonly children: readonly Spec[] }

/** The `document.json` object of pages of node specs (ids are assigned in order; page ids come first). */
export function figDoc(pages: readonly PageSpec[], extra: J = {}): J {
  const nodes: Record<string, J> = {};
  // Prepare next
  let next = 1;
  const add = (spec: Spec, parent: number | undefined): number => {
    const id = next++;
    // Prepare kids
    const kids = spec.children.map((c) => add(c, id));
    nodes[String(id)] = { id, name: String(spec.props["name"] ?? spec.type), type: spec.type, ...(parent === undefined ? {} : { parent }), ...(kids.length > 0 ? { children: kids } : {}), transform: [1, 0, 0, 1, 0, 0], width: 0, height: 0, ...spec.props };
    return id;
  };
  // Prepare page ids
  const pageIds = pages.map((p) => add({ type: "page", props: { name: p.name ?? "Page 1", background: p.background ?? rgba(30, 30, 30), width: 0, height: 0 }, children: p.children }, undefined));
  return { format: "figcraft", version: 1, imageIndex: [], name: "Test design", pages: pageIds, nodes, next_id: next, styles: [], variables: { collections: [], variables: [] }, current_page: pageIds[0], document_colors: [], comments: [], ...extra };
}

/** A document as bytes: the `.figcraft` zip (`document.json` plus images), or the bare JSON. */
export function figBytes(doc: J, o: { readonly zip?: boolean; readonly images?: Readonly<Record<string, Uint8Array>> } = {}): Uint8Array {
  if (o.zip === false) return strToU8(JSON.stringify(doc));
  // Prepare files
  const files: Record<string, Uint8Array> = { "document.json": strToU8(JSON.stringify(doc)), "thumbnail.png": new Uint8Array([137, 80, 78, 71]) };
  for (const [hash, data] of Object.entries(o.images ?? {})) files[`images/${hash}`] = data;
  return zipSync(files);
}
