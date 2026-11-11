// Where an in-document find starts: the hits of a document come in reading order, so "start at this place" means
// "the first hit that is not before it". Pure comparison of a hit with a search result's location.

import type { FindHit } from "../../domain/models.js";
import type { ChunkLocation } from "../../domain/search.js";

/** True when `hit` is at or after `anchor` in reading order (page or slide by index, cells by sheet, row, column). */
export function isAtOrAfter(hit: FindHit, anchor: ChunkLocation): boolean {
  // A paged hit compares by page or slide; against a cell anchor there is no order, so it does not hold the search back
  if (hit.kind === "paged") return anchor.kind === "cell" ? true : hit.index >= anchor.index;
  // A cell hit compares sheet first, then row, then column
  if (anchor.kind !== "cell") return true;
  if (hit.sheet !== anchor.sheet) return hit.sheet > anchor.sheet;
  if (hit.row !== anchor.row) return hit.row > anchor.row;
  return hit.col >= anchor.col;
}
