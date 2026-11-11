// Searches the index of the open documents: parse, filter inside every signal, fuse, shape the page (ADR 0025).
// The query text is never logged (convention §13) and highlights are ranges, never HTML.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.4 (SearchService), SD-2 (hybrid query), SD-10 (latest wins, fixed pool).

import type { ChunkLocation, SearchHit, SearchLimits, SearchRequest, SearchResponse } from "../domain/search.js";
import { CancelledError } from "../errors/index.js";
import { cellAtOffset } from "../features/search/chunking.js";
import { makeChunkFilter, type ChunkMeta } from "../features/search/filters.js";
import { matchedSignals } from "../features/search/fusion.js";
import { DEFAULT_CANDIDATES, DEFAULT_PAGE_SIZE, type HybridHit } from "../features/search/hybrid-index.js";
import { parseSearchQuery } from "../features/search/query-parser.js";
import { buildSnippet, highlightRanges } from "../features/search/snippet.js";
import type { IndexingService } from "./indexing-service.js";

/** Runs hybrid queries over what `IndexingService` has indexed. */
export class HybridSearchService {
  constructor(private readonly indexing: IndexingService, private readonly limits: SearchLimits) {}

  /** Answers a request from the current index; coverage tells the caller how complete that index is. */
  search(request: SearchRequest, signal?: AbortSignal): SearchResponse {
    // 1. Parse, and clamp what the caller asked for to the platform limits (a hostile request cannot widen the work)
    if (signal?.aborted) throw new CancelledError();
    const parsed = parseSearchQuery(request.query);
    const limit = clamp(request.limit ?? DEFAULT_PAGE_SIZE, 1, this.limits.maxPageSize);
    const candidateLimit = clamp(request.candidateLimit ?? DEFAULT_CANDIDATES, 1, this.limits.maxCandidates);
    const offset = Math.max(0, Math.floor(request.offset ?? 0));
    // 2. Scope and query filters become one predicate that every signal applies to every passage
    const accept = makeChunkFilter(request.scope, parsed.filters);
    const result = this.indexing.index.search(parsed, { accept, limit, offset, candidateLimit, ...(signal ? { signal } : {}) });
    // 3. Shape the page: snippets and marks only for the hits that are shown
    const hits = result.hits.map((h) => toHit(h, result.highlight, result.typed));
    const coverage = this.indexing.coverage(request.scope.kind === "document" ? request.scope.docId : undefined);
    return {
      query: parsed.raw, hits, total: result.total, offset: result.offset, coverage,
      pending: coverage.filter((c) => c.state === "pending" || c.state === "indexing").length,
      truncatedQuery: parsed.truncated, ignored: parsed.ignored,
    };
  }

  /** Alternative spellings for a query that found nothing, drawn from one document's own words (up to three). */
  suggest(docId: string, query: string): readonly string[] {
    return this.indexing.index.suggest(query, docId);
  }
}

/** Keeps `value` inside `[min, max]`; a non-finite value becomes the minimum. */
function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, Math.floor(value)));
}

/** Turns an index hit into the serialisable hit the UI shows. */
function toHit(h: HybridHit<ChunkMeta>, highlight: ReadonlySet<string>, typed: ReadonlySet<string>): SearchHit {
  // Marks are ranges in the passage text; the snippet window is cut around the densest of them
  const ranges = highlightRanges(h.text, highlight, typed);
  // The excerpt is cut around the densest marks; the full passage text stays in the index
  const snippet = buildSnippet(h.text, ranges);
  return {
    id: h.id, docId: h.meta.docId, docName: h.meta.docName, docKind: h.meta.docKind,
    location: refineLocation(h, ranges[0]?.start),
    part: h.meta.part, title: h.meta.title, score: h.score, ranks: h.ranks, matchedBy: matchedSignals(h.ranks), snippet,
  };
}

/** A row passage spans several cells: land on the one that holds the first mark (otherwise its first cell). */
function refineLocation(h: HybridHit<ChunkMeta>, firstMark: number | undefined): ChunkLocation {
  const loc = h.meta.location;
  if (loc.kind !== "cell" || firstMark === undefined || h.meta.cells === undefined) return loc;
  return { kind: "cell", sheet: loc.sheet, row: loc.row, col: cellAtOffset({ text: h.text, col: loc.col, cells: h.meta.cells }, firstMark) };
}
