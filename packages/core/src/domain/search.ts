// Hybrid search data (ADR 0025): requests, hits, filters and index coverage. Plain serialisable data, no logic, so the same
// shapes cross the protocol unchanged. Reference: gitextension/docs/researchs/hybrid_search.md §4.3 (domain/models).

import type { DocumentKind, FindOptions } from "./models.js";

/** The retrievers whose rankings are fused; a hit lists the ones that found it. */
export const SEARCH_SIGNALS = ["exact", "lexical", "approximate"] as const;
/** One retriever: `exact` phrase match, `lexical` BM25, `approximate` typo and prefix tolerant BM25. */
export type SearchSignal = (typeof SEARCH_SIGNALS)[number];

/** A half-open range `[start, end)` of UTF-16 offsets in a string. */
export interface TextRange { readonly start: number; readonly end: number }

/** A plain-text excerpt with the ranges to emphasise. Never HTML: the UI renders spans and the text stays escaped. */
export interface Snippet {
  readonly text: string;
  /** Sorted, non-overlapping ranges inside `text`. */
  readonly marks: readonly TextRange[];
  /** True when the excerpt starts after the chunk's beginning (the UI shows an ellipsis). */
  readonly cutBefore: boolean;
  /** True when the excerpt ends before the chunk's end. */
  readonly cutAfter: boolean;
}

/** Where a hit lives; the UI turns it into a jump (page, slide or cell). Indices are 0-based. */
export type ChunkLocation =
  | { readonly kind: "page"; readonly index: number }
  | { readonly kind: "slide"; readonly index: number }
  | { readonly kind: "cell"; readonly sheet: number; readonly row: number; readonly col: number };

/** Options of the viewer's in-document find: the engine's own options, plus where stepping starts (a search result's place). */
export type ViewerFindOptions = FindOptions & {
  /** The first hit on or after this place is the first one stepped to (the find opens where a palette result was). */
  readonly anchor?: ChunkLocation;
};

/** Which part of a slide a chunk came from; pages and cells are always `body`. */
export type ChunkPart = "body" | "notes" | "comment";

/** Inclusive 1-based range of page or slide numbers. */
export interface PageRange { readonly from: number; readonly to: number }

/** Constraints written in the query (`in:`, `kind:`, `page:`, `sheet:`); each key narrows, values of one key are alternatives. */
export interface SearchFilters {
  /** Folded text the document name must contain (any of). */
  readonly docs: readonly string[];
  readonly kinds: readonly DocumentKind[];
  readonly pages: PageRange | undefined;
  /** Folded text the sheet name must contain (any of). */
  readonly sheets: readonly string[];
}

/** Which documents a search covers. */
export type SearchScope = { readonly kind: "all" } | { readonly kind: "document"; readonly docId: string };

/** A search request. `offset` pages through the fixed candidate pool of the query. */
export interface SearchRequest {
  readonly query: string;
  readonly scope: SearchScope;
  readonly limit?: number;
  readonly offset?: number;
  /** Candidates each signal contributes before fusion (default 100). */
  readonly candidateLimit?: number;
}

/** One ranked result: a passage of an open document. */
export interface SearchHit {
  /** Chunk id, unique and the final tiebreak of every ordering. */
  readonly id: string;
  readonly docId: string;
  readonly docName: string;
  readonly docKind: DocumentKind;
  readonly location: ChunkLocation;
  readonly part: ChunkPart;
  /** Slide title or sheet name when the chunk has one. */
  readonly title: string | undefined;
  /** Fused score (sum of weight / (k + rank)); only meaningful for ordering. */
  readonly score: number;
  /** 1-based rank in each signal that found the chunk. */
  readonly ranks: Readonly<Partial<Record<SearchSignal, number>>>;
  /** The signals in `ranks`, in `SEARCH_SIGNALS` order. */
  readonly matchedBy: readonly SearchSignal[];
  readonly snippet: Snippet;
}

/** How far a document's index has come. */
export type IndexState = "pending" | "indexing" | "ready" | "failed";

/** Index progress of one open document; a search reports it so the UI can say "searching 42 %". */
export interface DocumentCoverage {
  readonly docId: string;
  readonly name: string;
  readonly state: IndexState;
  /** Pages, slides or sheet rows read so far, and how many there are (for the percentage). */
  readonly done: number;
  readonly total: number;
  /** Passages indexed so far. */
  readonly chunks: number;
  /** True when a limit stopped indexing before the end of the document. */
  readonly truncated: boolean;
}

/** The answer to a search. */
export interface SearchResponse {
  /** The normalised query that was run (never logged). */
  readonly query: string;
  readonly hits: readonly SearchHit[];
  /** Size of the fused pool; `offset + hits.length` never exceeds it. */
  readonly total: number;
  readonly offset: number;
  readonly coverage: readonly DocumentCoverage[];
  /** Documents whose index is not finished (`pending` or `indexing`). */
  readonly pending: number;
  /** True when the query was longer than the caps and was cut. */
  readonly truncatedQuery: boolean;
  /** Query parts that were not understood (unknown filter, bad page range), shown as a hint. */
  readonly ignored: readonly string[];
}

/** What the snapshot says about the index: how many documents are unfinished, and a counter that changes with them. */
export interface SearchIndexInfo { readonly pending: number; readonly revision: number }

/** Named limits of indexing and querying (convention §11.2); defaults per platform in `formats/limits`. */
export interface SearchLimits {
  /** Passages kept per document; reading stops (and the document is marked truncated) past it. */
  readonly maxChunksPerDocument: number;
  /** Characters of text kept per document. */
  readonly maxCharsPerDocument: number;
  /** Wall-clock budget to index one document. */
  readonly maxIndexMillis: number;
  /** Longest stretch of indexing before it yields to other work. */
  readonly sliceMillis: number;
  /** Highest `candidateLimit` a request may ask for. */
  readonly maxCandidates: number;
  /** Highest `limit` (page size) a request may ask for. */
  readonly maxPageSize: number;
}
