// Reading a Figma `.fig` file into the design model: the container and its message (decoded keeping only the node fields the viewer uses), then a lazy
// scene of design nodes. The file is data: nothing in it is fetched or executed, and every count is bounded.
// Engine: $FIGCRAFT format (fig: import, decode_canvas, layer_budget).

import { CorruptDocumentError, type OpenLimits } from "@viewdocs/core";
import { arr, isRec } from "../../vector/model.js";
import type { DDocument } from "../model.js";
import { readFigFile } from "./container.js";
import type { KeepField } from "./kiwi.js";
import { Scene } from "./scene.js";

/** Most node changes one file may hold (the reference stops at two million layers). */
const MAX_CHANGES = 2_000_000;
/** Most design nodes made from one file, instance expansion included. */
const MAX_MADE = 400_000;
const EMPTY = new Uint8Array(0);

/** The fields of a node change the viewer reads; every other field is skipped while decoding, which keeps a large file's tree a fraction of its size. */
const NODE_FIELDS: ReadonlySet<string> = new Set([
  "guid", "phase", "parentIndex", "type", "name", "visible", "opacity", "blendMode", "mask", "size", "transform", "fillPaints", "strokePaints", "strokeWeight",
  "strokeAlign", "strokeCap", "strokeJoin", "dashPattern", "miterLimit", "borderStrokeWeightsIndependent", "borderTopWeight", "borderRightWeight",
  "borderBottomWeight", "borderLeftWeight", "effects", "cornerRadius", "rectangleTopLeftCornerRadius", "rectangleTopRightCornerRadius",
  "rectangleBottomRightCornerRadius", "rectangleBottomLeftCornerRadius", "rectangleCornerRadiiIndependent", "cornerSmoothing", "arcData", "count",
  "starInnerScale", "booleanOperation", "frameMaskDisabled", "resizeToFit", "fillGeometry", "strokeGeometry", "symbolData", "derivedSymbolData",
  "overriddenSymbolID", "overrideKey", "internalOnly", "backgroundColor", "backgroundOpacity", "backgroundEnabled", "fontSize", "fontName", "lineHeight",
  "letterSpacing", "textAlignHorizontal", "textAlignVertical", "textAutoResize", "textCase", "textDecoration", "textData", "derivedTextData",
  "componentPropDefs", "componentPropRefs", "componentPropAssignments",
  // Override and derived-layout rows are node changes themselves: they name the layer they restate by its id path
  "guidPath", "overrideLevel",
]);

/** Keeps the message's node changes and blobs, and of each node change only the fields above (everything below those is kept whole). */
const keep: KeepField = (definition, field) => {
  if (definition === "Message") return field === "nodeChanges" || field === "blobs";
  if (definition === "NodeChange") return NODE_FIELDS.has(field);
  return true;
};

/** Reads a Figma file into the document model. Throws typed errors only. */
export function readFigDocument(bytes: Uint8Array, limits: OpenLimits): DDocument {
  // 1. The container and the decoded message
  const file = readFigFile(bytes, limits, keep);
  const changes = arr(file.message["nodeChanges"]);
  if (changes.length > MAX_CHANGES) throw new CorruptDocumentError("too many nodes");
  // 2. Blobs (outlines, glyphs, embedded images) by index
  const blobs = arr(file.message["blobs"]).map((b) => (isRec(b) && b["bytes"] instanceof Uint8Array ? b["bytes"] : EMPTY));
  // 3. The scene and its pages; screens are made when they are drawn
  const scene = new Scene(blobs, changes, MAX_MADE);
  const name = file.name ?? "";
  const pages = scene.pages(name);
  return { source: "fig", name, version: 0, pages, nodes: scene, image: (hash) => scene.embedded.get(hash) ?? file.image(hash), nodeCount: scene.size, notes: scene.notes };
}
