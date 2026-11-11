// Does a passage satisfy the filters written in the query? Applied inside every signal, never after fusion.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.6 (filter handling) and §1.4 (filter applied after fusion).

import type { DocumentKind } from "../../domain/models.js";
import type { ChunkLocation, ChunkPart, SearchFilters, SearchScope } from "../../domain/search.js";
import { foldText } from "./fold.js";

/** What a filter looks at: the passage's document and position. */
export interface ChunkSubject {
  readonly docId: string;
  readonly docName: string;
  readonly docKind: DocumentKind;
  readonly location: ChunkLocation;
  /** Name of the sheet of a cell passage. */
  readonly sheetName?: string;
}

/** Everything the index keeps next to a passage of an open document (internal to core; hits expose the serialisable part). */
export interface ChunkMeta extends ChunkSubject {
  readonly part: ChunkPart;
  /** Slide title or sheet name. */
  readonly title: string | undefined;
  /** Cell passages: the column each cell starts at inside the text, so a hit can land on the cell that matched. */
  readonly cells?: ReadonlyArray<{ readonly col: number; readonly start: number }>;
}

/** Builds the predicate for a scope and the query's filters. Names are folded once, not per passage. */
export function makeChunkFilter(scope: SearchScope, filters: SearchFilters): (subject: ChunkSubject) => boolean {
  // Names in the query are already folded by the parser; the document names are folded here once per call
  const nameCache = new Map<string, string>();
  const foldedName = (name: string): string => {
    let folded = nameCache.get(name);
    if (folded === undefined) { folded = foldText(name); nameCache.set(name, folded); }
    return folded;
  };
  return (s) => {
    // 1. Scope: one document or all of them
    if (scope.kind === "document" && s.docId !== scope.docId) return false;
    // 2. Document name and kind (alternatives within a key, all keys must hold)
    if (filters.docs.length > 0 && !filters.docs.some((d) => foldedName(s.docName).includes(d))) return false;
    if (filters.kinds.length > 0 && !filters.kinds.includes(s.docKind)) return false;
    // 3. Page or slide number: only passages that have one can satisfy it
    if (filters.pages !== undefined) {
      if (s.location.kind === "cell") return false;
      const number = s.location.index + 1;
      if (number < filters.pages.from || number > filters.pages.to) return false;
    }
    // 4. Sheet name: only cell passages have one
    if (filters.sheets.length > 0) {
      if (s.location.kind !== "cell") return false;
      const sheet = foldText(s.sheetName ?? "");
      if (!filters.sheets.some((f) => sheet.includes(f))) return false;
    }
    return true;
  };
}
