// The scene of a Figma file as a node source for the design engine. The message lists node changes (id, parent, position among siblings); this indexes them and
// makes design nodes lazily, the first time the lowering asks for one, so a file with many screens costs only the screens that are drawn. Component instances
// store only their overrides: their layers are expanded here from the main component, with the override rows and the derived layout rows (sizes, places,
// outlines and text layouts the editor saved) matched by id path, as the editor shows them.
// Engine: $FIGCRAFT format (fig/map, fig/map/layer, fig/map/component: Mapper, View, instance, override_scope, layer).

import { PdfPath, multiply, type Matrix } from "../../pdf/geometry.js";
import { arr, isRec, num, str } from "../../vector/model.js";
import { MAX_DEPTH, type DNode, type NodeSource } from "../model.js";
import { outlinesOf, pathFromBlob } from "./geometry.js";
import { effectsOf, paintsOf, strokeOf, blendOf, type PaintEnv } from "./paints.js";
import { storedTextOf, textStyleOf } from "./text.js";
import { View, colorOf, guidKey, matrixOf, sizeOf, type K } from "./values.js";

/** Separator of the guids of an id path (a guid key holds only digits and one colon). */
const SEP = ";";
/** Most rows of overrides one instance may bring (a hostile file could name millions). */
const MAX_ROWS = 200_000;

/** An override or derived-layout row addressed to a layer of an instance. */
interface Row {
  readonly row: K;
  /** An explicit override, derived layout, or derived layout of a nested instance for a size it no longer has (its size and place do not hold; the rest does). */
  readonly kind: "override" | "derived" | "stale";
  /** How many mains are expanded around the instance that wrote the row: the rows of outer instances win. */
  readonly depth: number;
  /** How many levels below the writing instance the row restates. */
  readonly level: number;
  /** Position among the writing instance's rows; later wins. */
  readonly ordinal: number;
}

/** Where an instance's expanded layers are: the rows by id path of the outermost instance, the path of the instance being expanded, the mains on the way. */
interface Inst {
  readonly root: string;
  readonly path: readonly string[];
  readonly overrides: ReadonlyMap<string, readonly Row[]>;
  readonly symbols: readonly string[];
  /** Component property values by the root definition's key (a BOOL, TEXT or INSTANCE_SWAP value as the file writes it); outer instances' values win. */
  readonly props: ReadonlyMap<string, unknown>;
}

/** What a node id stands for: the file node, the instance it is expanded in, and a transform folded in from a flattened section. */
interface Recipe { readonly key: string; readonly inst: Inst | undefined; readonly extra: Matrix | undefined }

/** The layers of a main by current guid and by `overrideKey` (a row may name a layer by the key it had when the row was written). */
interface Scope { readonly current: ReadonlySet<string>; readonly aliases: ReadonlyMap<string, string | undefined> }

/** Types that are plain containers: the ones that make a screen when they sit at the top of a page. */
const CONTAINERS: ReadonlySet<string> = new Set(["FRAME", "SYMBOL", "INSTANCE"]);

/** Design node types by Figma type. */
const TYPES: Readonly<Record<string, string>> = {
  FRAME: "frame", SYMBOL: "component", INSTANCE: "instance", RECTANGLE: "rectangle", ROUNDED_RECTANGLE: "rectangle", ELLIPSE: "ellipse", LINE: "line", STAR: "star",
  REGULAR_POLYGON: "polygon", VECTOR: "vector", BOOLEAN_OPERATION: "booleanOp", TEXT: "text", SECTION: "section", SLICE: "slice", GROUP: "group",
};

/** The scene: indexes of the file's nodes and the nodes made so far. */
export class Scene implements NodeSource {
  private readonly nodes = new Map<string, K>();
  private readonly kids = new Map<string, string[]>();
  private readonly recipes = new Map<number, Recipe>();
  private readonly made = new Map<number, DNode>();
  private readonly scopes = new Map<string, Scope>();
  private readonly glyphs = new Map<number, PdfPath | undefined>();
  /** Copies of component property definitions (variants keep one per definition of their set) by the definition they copy. */
  private readonly propParents = new Map<string, string>();
  private next = 1;
  private issued = 0;
  /** Distinct approximations and skipped features met while making nodes. */
  readonly notes = new Set<string>();
  /** Image bytes that travel inside the message, by hash. */
  readonly embedded = new Map<string, Uint8Array>();
  private readonly paintEnv: PaintEnv;

  constructor(private readonly blobs: readonly Uint8Array[], changes: readonly unknown[], private readonly maxNodes: number) {
    // 1. The last change of a guid wins; a removal deletes it
    for (const c of changes) {
      if (!isRec(c)) continue;
      const id = guidKey(c["guid"]);
      if (!id) continue;
      if (str(c["phase"], "") === "REMOVED") this.nodes.delete(id); else this.nodes.set(id, c);
    }
    // 1b. A property definition without a name is a variant's copy of its set's definition
    for (const n of this.nodes.values()) {
      for (const d of arr(n["componentPropDefs"])) {
        if (!isRec(d) || typeof d["name"] === "string") continue;
        const id = guidKey(d["id"]), parent = guidKey(d["parentPropDefId"]);
        if (id && parent) this.propParents.set(id, parent);
      }
    }
    // 2. Children by parent, in the order of their position strings (back to front)
    const order = new Map<string, { pos: string; key: string }[]>();
    for (const [key, n] of this.nodes) {
      const pi = n["parentIndex"];
      const parent = isRec(pi) ? guidKey(pi["guid"]) : undefined;
      if (!parent) continue;
      const t = str(n["type"], "");
      if (t === "VARIABLE" || t === "VARIABLE_SET" || t === "VARIABLE_COLLECTION") continue;
      let list = order.get(parent);
      if (!list) { list = []; order.set(parent, list); }
      list.push({ pos: isRec(pi) ? str(pi["position"], "") : "", key });
    }
    for (const [parent, list] of order) {
      list.sort((a, b) => (a.pos < b.pos ? -1 : a.pos > b.pos ? 1 : a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
      this.kids.set(parent, list.map((x) => x.key));
    }
    // What paint mapping may ask of the scene: blob bytes, and a place to keep embedded images
    this.paintEnv = { notes: this.notes, blobBytes: (i) => this.blobs[i], embed: (h, b) => { if (!this.embedded.has(h) && this.embedded.size < 4096) this.embedded.set(h, b); } };
  }

  /** The number of nodes the file stores. */
  get size(): number { return this.nodes.size; }

  /** The node with a design id, made on first use. */
  get(id: number): DNode | undefined {
    // A node made before is returned as it is
    const hit = this.made.get(id);
    if (hit) return hit;
    // Not made yet: make it from its recipe and remember it
    const r = this.recipes.get(id);
    if (!r) return undefined;
    const n = this.build(id, r);
    if (n) this.made.set(id, n);
    return n;
  }

  /** The id of a new node for a recipe, or undefined once the budget is spent. */
  private issue(r: Recipe): number | undefined {
    if (this.issued >= this.maxNodes) { this.notes.add("nodes-capped"); return undefined; }
    // Every id issued counts against the node budget
    this.issued++;
    const id = this.next++;
    this.recipes.set(id, r);
    return id;
  }

  // ---- pages and screens ----------------------------------------------------------------------------------------

  /** Makes the pages (canvases) of the file as page nodes: ids in order. A pasted file without a document gets the canvases it has, or one page of its top-level nodes. */
  pages(name: string): readonly number[] {
    // 1. The canvases under the document node, else any canvas, else the roots
    const doc = [...this.nodes].find(([, n]) => str(n["type"], "") === "DOCUMENT")?.[0];
    let canvases = (doc ? this.kids.get(doc) ?? [] : []).filter((k) => str(this.nodes.get(k)?.["type"], "") === "CANVAS");
    if (canvases.length === 0) canvases = [...this.nodes].filter(([, n]) => str(n["type"], "") === "CANVAS").map(([k]) => k);
    canvases = canvases.filter((k) => this.nodes.get(k)?.["internalOnly"] !== true);
    const out: number[] = [];
    for (const k of canvases) out.push(this.page(k));
    // 2. A document with no canvas: its parentless nodes are the page
    if (out.length === 0) {
      const roots = [...this.nodes].filter(([, n]) => !isRec(n["parentIndex"]) || !this.nodes.has(guidKey((n["parentIndex"] as K)["guid"]) ?? "")).map(([k]) => k).filter((k) => str(this.nodes.get(k)?.["type"], "") !== "DOCUMENT");
      out.push(this.pageOf(name || "Page", roots, undefined));
    }
    return out;
  }

  /** A page node for a canvas. */
  private page(canvas: string): number {
    const n = this.nodes.get(canvas) ?? {};
    // The canvas colour, with its own opacity folded into the alpha
    const a = num(n["backgroundOpacity"], 1);
    const bg = n["backgroundEnabled"] === false ? undefined : isRec(n["backgroundColor"]) ? { ...colorOf(n["backgroundColor"]), a: colorOf(n["backgroundColor"]).a * a } : undefined;
    return this.pageOf(str(n["name"], ""), this.kids.get(canvas) ?? [], bg);
  }

  /** A page node holding the screens among `tops` (sections are looked through: their frames are screens). */
  private pageOf(name: string, tops: readonly string[], background: DNode["background"]): number {
    // 1. Flatten sections into their members, composing the section transforms
    const flat: { key: string; extra: Matrix | undefined }[] = [];
    const walk = (keys: readonly string[], extra: Matrix | undefined, depth: number): void => {
      // Each key is a screen candidate, or a section whose members are looked through
      for (const k of keys) {
        const n = this.nodes.get(k);
        if (!n) continue;
        if (str(n["type"], "") === "SECTION" && depth < MAX_DEPTH) { const t = matrixOf(n["transform"]) ?? [1, 0, 0, 1, 0, 0] as Matrix; walk(this.kids.get(k) ?? [], extra ? multiply(t, extra) : t, depth + 1); } else flat.push({ key: k, extra });
      }
    };
    walk(tops, undefined, 0);
    // 2. Screens are the containers; a page with none shows whatever it has
    const containers = flat.filter((f) => CONTAINERS.has(str(this.nodes.get(f.key)?.["type"], "")));
    const screens = containers.length > 0 ? containers : flat.filter((f) => TYPES[str(this.nodes.get(f.key)?.["type"], "")] !== undefined || this.hasGeometry(f.key));
    // 3. The page node
    const children: number[] = [];
    for (const f of screens) { const id = this.issue({ key: f.key, inst: undefined, extra: f.extra }); if (id !== undefined) children.push(id); }
    const id = this.next++;
    this.made.set(id, this.node(id, { name, type: "page", children, background }));
    return id;
  }

  /** True when a node of an unknown type carries outlines (a connector, a brush stroke), so it can draw as a vector. */
  private hasGeometry(key: string): boolean {
    const n = this.nodes.get(key);
    return n !== undefined && (arr(n["fillGeometry"]).length > 0 || arr(n["strokeGeometry"]).length > 0);
  }

  // ---- instances ------------------------------------------------------------------------------------------------

  /** The layers of main `sym` by current guid and by `overrideKey`; an instance nested in the main is not entered (its layers belong to another main). */
  private scope(sym: string): Scope {
    const hit = this.scopes.get(sym);
    if (hit) return hit;
    const current = new Set<string>();
    const aliases = new Map<string, string | undefined>();
    // Walk the main's layers from its children, never into a nested instance
    const stack: { key: string; depth: number }[] = (this.kids.get(sym) ?? []).map((key) => ({ key, depth: 1 }));
    let complete = true;
    while (stack.length > 0) {
      const { key, depth } = stack.pop()!;
      if (depth > MAX_DEPTH || current.size >= this.maxNodes) { complete = false; break; }
      if (current.has(key)) continue;
      const n = this.nodes.get(key);
      if (!n) continue;
      current.add(key);
      // A key claimed by two layers names neither
      const alias = guidKey(n["overrideKey"]);
      if (alias) aliases.set(alias, aliases.has(alias) ? undefined : key);
      if (str(n["type"], "") !== "INSTANCE") for (const c of this.kids.get(key) ?? []) stack.push({ key: c, depth: depth + 1 });
    }
    // A scope cut short could name the wrong layer for a key: no keys then
    const s: Scope = { current, aliases: complete ? aliases : new Map() };
    this.scopes.set(sym, s);
    return s;
  }

  /** The definition a copy of a property definition was made from, followed to the original. */
  private propRoot(def: string): string {
    let d = def;
    for (let i = 0; i <= MAX_DEPTH; i++) { const p = this.propParents.get(d); if (!p) break; d = p; }
    return d;
  }

  /** Rows from the property values of the instance a layer sits in: visibility, text and the main an instance swap picks. They sit above every other row. */
  private propRows(base: K, inst: Inst): readonly K[] {
    // One row per property the layer refers to and the instance sets
    const out: K[] = [];
    for (const ref of arr(base["componentPropRefs"]).slice(0, 64)) {
      if (!isRec(ref)) continue;
      const def = guidKey(ref["defID"]);
      const val = def ? inst.props.get(this.propRoot(def)) : undefined;
      if (!isRec(val)) continue;
      // The field the property drives: visibility, the text, or the main of an instance
      const field = str(ref["componentPropNodeField"], "");
      if (field === "VISIBLE" && typeof val["boolValue"] === "boolean") out.push({ visible: val["boolValue"] });
      else if (field === "TEXT_DATA") { const t = val["textValue"] ?? val["textDataValue"]; if (isRec(t)) out.push({ textData: t }); }
      else if (field === "OVERRIDDEN_SYMBOL_ID") { const sv = val["symbolIdValue"]; const g = val["guidValue"] ?? (isRec(sv) ? sv["guid"] : undefined); if (guidKey(g)) out.push({ overriddenSymbolID: g }); }
    }
    return out;
  }

  /** The main and the context of an instance's expanded layers; undefined when it has no main in the file or is its own ancestor. */
  private enter(key: string, base: K, view: View, outer: Inst | undefined): { inst: Inst; sym: string } | undefined {
    // 1. The main: an overridden id wins over the stored one
    const sd = view.rec("symbolData");
    const sym = guidKey(view.get("overriddenSymbolID")) ?? guidKey(sd?.["symbolID"]);
    if (!sym) { this.notes.add("instance-without-main"); return undefined; }
    if (!this.nodes.has(sym)) { this.notes.add("instance-main-missing"); return undefined; }
    if (outer?.symbols.includes(sym)) return undefined;
    // The path of this instance below the outermost one (the outermost is not addressed)
    const ownPath = outer ? [...outer.path, key] : [];
    const scope = this.scope(sym);
    const normalize = (path: string[], i: number): void => { const seg = path[i]; if (seg !== undefined && !scope.current.has(seg)) { const a = scope.aliases.get(seg); if (a) path[i] = a; } };
    // 2. Rows the outer instances wrote for layers below this one
    const overrides = new Map<string, Row[]>();
    let total = 0;
    if (outer) {
      for (const [p, rows] of outer.overrides) {
        const segs = p.split(SEP);
        if (segs.length <= ownPath.length || !ownPath.every((s, i) => segs[i] === s)) continue;
        normalize(segs, ownPath.length);
        const k = segs.join(SEP);
        const list = overrides.get(k) ?? [];
        list.push(...rows);
        overrides.set(k, list);
        total += rows.length;
      }
    }
    // 3. This instance's own rows: explicit overrides, then the derived layout (stale in a nested instance that was resized)
    const sizeOfBase = sizeOf(base["size"]), sizeOfView = sizeOf(view.get("size"));
    const differs = (a: number, b: number): boolean => Math.abs(a - b) > 1e-6 * Math.max(Math.abs(a), Math.abs(b), 1);
    const resized = outer !== undefined && (sizeOfBase && sizeOfView ? differs(sizeOfBase[0], sizeOfView[0]) || differs(sizeOfBase[1], sizeOfView[1]) : (sizeOfBase === undefined) !== (sizeOfView === undefined));
    const depth = outer ? outer.symbols.length : 0;
    let ordinal = 0;
    const lists: readonly (readonly unknown[])[] = [arr(sd?.["symbolOverrides"]), arr(view.get("derivedSymbolData"))];
    for (let layer = 0; layer < lists.length; layer++) {
      for (const ov of lists[layer]!) {
        if (!isRec(ov) || ++total > MAX_ROWS) continue;
        const gp = ov["guidPath"];
        const rel = arr(isRec(gp) ? gp["guids"] : undefined).map(guidKey).filter((g): g is string => g !== undefined);
        const order = ordinal++;
        if (rel.length === 0 || (rel.length === 1 && rel[0] === sym)) continue;
        normalize(rel, 0);
        const kind: Row["kind"] = layer === 0 ? "override" : resized ? "stale" : "derived";
        const k = [...ownPath, ...rel].join(SEP);
        const list = overrides.get(k) ?? [];
        list.push({ row: ov, kind, depth, level: Math.min(MAX_DEPTH, Math.max(0, Math.floor(num(ov["overrideLevel"], 0)))), ordinal: order });
        overrides.set(k, list);
      }
    }
    // 3b. This instance's property values, with the outer instances' on top
    const props = new Map<string, unknown>();
    for (const a of arr(view.get("componentPropAssignments"))) {
      if (!isRec(a)) continue;
      const def = guidKey(a["defID"]);
      // The value, or the variable form that holds it when `value` is empty
      const v = isRec(a["value"]) && Object.keys(a["value"]).length > 0 ? a["value"] : isRec(a["varValue"]) ? a["varValue"]["value"] : undefined;
      if (def && v !== undefined && props.size < 10_000) props.set(this.propRoot(def), v);
    }
    if (outer) for (const [k, v] of outer.props) props.set(k, v);
    // 4. Deeper rows apply first and outer rows win (equal depths keep wire order)
    for (const rows of overrides.values()) rows.sort((a, b) => (b.depth + b.level) - (a.depth + a.level) || b.depth - a.depth || a.ordinal - b.ordinal);
    return { inst: { root: outer?.root ?? key, path: ownPath, overrides, symbols: [...(outer?.symbols ?? []), sym], props }, sym };
  }

  // ---- nodes ----------------------------------------------------------------------------------------------------

  /** The design node of a recipe. */
  private build(id: number, r: Recipe): DNode | undefined {
    // 1. The file node and the rows addressed to it inside the instance being expanded
    const base = this.nodes.get(r.key);
    if (!base) return undefined;
    const figma = str(base["type"], "");
    const rows = r.inst ? r.inst.overrides.get([...r.inst.path, r.key].join(SEP)) ?? [] : [];
    const byProp = r.inst ? this.propRows(base, r.inst) : [];
    const view = new View([base, ...rows.map((x) => x.row), ...byProp]);
    // Size and place come from the rows that hold for this size (a stale derived layout does not)
    const fixed = rows.some((x) => x.kind === "stale") ? new View([base, ...rows.filter((x) => x.kind !== "stale").map((x) => x.row), ...byProp]) : view;
    // 2. The design type; a frame that resizes to fit is a group; unknown types draw as vectors when they carry outlines
    let type = TYPES[figma];
    if (figma === "FRAME" && view.bool("resizeToFit", false)) type = "group";
    if (!type && this.hasGeometry(r.key)) type = "vector";
    if (!type) { if (figma !== "DOCUMENT" && figma !== "CANVAS") this.notes.add(`layer:${figma.toLowerCase()}`); return undefined; }
    // 3. The children: an instance shows its main's layers; any other node its own
    const kids: number[] = [];
    let childInst = r.inst;
    let childKeys: readonly string[] = this.kids.get(r.key) ?? [];
    if (figma === "INSTANCE") {
      const entered = this.enter(r.key, base, view, r.inst);
      if (entered) { childInst = entered.inst; childKeys = this.kids.get(entered.sym) ?? []; } else childKeys = [];
    }
    if (type !== "booleanOp" || !arr(view.get("fillGeometry")).length) for (const c of childKeys) { const cid = this.issue({ key: c, inst: childInst, extra: undefined }); if (cid !== undefined) kids.push(cid); }
    // 4. The node
    return this.node(id, { view, fixed, name: str(base["name"], ""), type, children: kids, extra: r.extra });
  }

  /** The glyph or shape outline of a blob (decoded once). */
  private blobPath(index: number): PdfPath | undefined {
    if (this.glyphs.has(index)) return this.glyphs.get(index);
    // Decoded on first use; the cache is bounded
    const b = this.blobs[index];
    const p = b ? pathFromBlob(b) : undefined;
    if (this.glyphs.size < 100_000) this.glyphs.set(index, p);
    return p;
  }

  /** A design node from its parts (a view of the file node, or a few plain fields for a page). */
  private node(id: number, o: { view?: View; fixed?: View; name: string; type: string; children: readonly number[]; extra?: Matrix | undefined; background?: DNode["background"] }): DNode {
    const { view, type } = o;
    const fixed = o.fixed ?? view;
    // Pages have no file node of their own to read
    if (!view || !fixed) {
      return { id, name: o.name, type, children: o.children, visible: true, opacity: 1, blend: "Normal", isMask: false, clip: false, transform: [1, 0, 0, 1, 0, 0], width: 0, height: 0, fills: [], strokes: [], stroke: strokeOf(() => undefined, false), effects: [], radii: [0, 0, 0, 0], smoothing: 0, arc: [0, Math.PI * 2, 0], points: [5, 0.5], network: undefined, fillPaths: undefined, strokePaths: undefined, op: "union", text: undefined, background: o.background };
    }
    // 1. Box and place: the node's own transform, then the section it was flattened out of
    const t = matrixOf(fixed.get("transform")) ?? [1, 0, 0, 1, 0, 0] as Matrix;
    const size = sizeOf(fixed.get("size")) ?? [0, 0] as const;
    // 2. Corner radii: one for all, or one per corner (top left, top right, bottom right, bottom left)
    const solo = Math.max(0, view.num("cornerRadius", 0));
    const indep = view.bool("rectangleCornerRadiiIndependent", false);
    const corner = (k: string): number => Math.max(0, view.num(k, solo));
    const radii: DNode["radii"] = indep ? [corner("rectangleTopLeftCornerRadius"), corner("rectangleTopRightCornerRadius"), corner("rectangleBottomRightCornerRadius"), corner("rectangleBottomLeftCornerRadius")] : [solo, solo, solo, solo];
    // 3. Shapes: ellipse arc and star points
    const arc = view.rec("arcData");
    const start = num(arc?.["startingAngle"], 0), endAngle = num(arc?.["endingAngle"], Math.PI * 2);
    // 4. Stored outlines (present even when empty: the file says there is nothing to fill or stroke)
    const fillGeometry = view.get("fillGeometry"), strokeGeometry = view.get("strokeGeometry");
    const isText = type === "text";
    const blob = (i: number): PdfPath | undefined => this.blobPath(i);
    const op = view.str("booleanOperation", "UNION");
    const container = type === "frame" || type === "component" || type === "instance" || type === "section";
    return {
      id, name: o.name, type, children: o.children, visible: view.bool("visible", true), opacity: Math.min(1, Math.max(0, view.num("opacity", 1))),
      blend: blendOf(view.get("blendMode"), this.notes), isMask: view.bool("mask", false), clip: container && !view.bool("frameMaskDisabled", false),
      transform: o.extra ? multiply(t, o.extra) : t, width: Math.max(0, Math.min(1e6, size[0])), height: Math.max(0, Math.min(1e6, size[1])),
      fills: paintsOf(view.get("fillPaints"), this.paintEnv), strokes: isText ? [] : paintsOf(view.get("strokePaints"), this.paintEnv),
      stroke: strokeOf((k) => view.get(k), view.bool("borderStrokeWeightsIndependent", false)), effects: effectsOf(view.get("effects"), this.notes),
      radii, smoothing: view.num("cornerSmoothing", 0), arc: [start, endAngle - start, Math.min(1, Math.max(0, num(arc?.["innerRadius"], 0)))],
      points: [Math.min(120, Math.max(3, Math.floor(view.num("count", 5)))), type === "star" ? Math.min(1, Math.max(0.001, view.num("starInnerScale", 0.5))) : 1],
      network: undefined,
      fillPaths: !isText && Array.isArray(fillGeometry) ? outlinesOf(fillGeometry, blob) : undefined,
      strokePaths: !isText && Array.isArray(strokeGeometry) ? outlinesOf(strokeGeometry, blob) : undefined,
      op: op === "SUBTRACT" ? "subtract" : op === "INTERSECT" ? "intersect" : op === "XOR" ? "exclude" : "union",
      text: isText ? { ...textStyleOf(view), stored: storedTextOf(view, blob, this.paintEnv) } : undefined,
      background: undefined,
    };
  }
}
