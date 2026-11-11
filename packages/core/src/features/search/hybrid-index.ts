// The hybrid index: passages in per-document segments, an inverted index with BM25, a vocabulary for typo and prefix
// tolerance, and the three signals (exact, lexical, approximate) fused by weighted RRF. In memory only, pure, deterministic.
//
// Rules carried over from the research (every one has a test):
//  - terms are ORed; precision comes from ranking (§1.4)
//  - fusion is a union: a passage found by one signal still competes (§1.3)
//  - filters, quoted phrases and exclusions are applied inside every signal, never after fusion (§1.4, §4.6)
//  - the candidate pool is fixed per query and paging reads the same pool; an offset past it is an error (§1.4, SD-10)
//  - every ordering ends in the passage id (§1.4 "no tiebreaker")
// Reference: gitextension/docs/researchs/hybrid_search.md §1.2 (pipeline), §2.3 (design decisions), §4.3 (bm25.ts, fusion.ts).

import type { SearchSignal } from "../../domain/search.js";
import { CancelledError, ValidationError } from "../../errors/index.js";
import { countPhrase, phraseText } from "./fold.js";
import { compareIds, fuseRanks, RRF_K, type FusedEntry, type RankedSignal } from "./fusion.js";
import { editDistance, maxEditsFor, MIN_PREFIX_LENGTH } from "./fuzzy.js";
import type { ParsedQuery, PhraseQuery } from "./query-parser.js";
import { termsOf } from "./tokenizer.js";

/** BM25 term-frequency saturation. */
export const BM25_K1 = 1.2;
/** BM25 length normalisation. */
export const BM25_B = 0.75;
/** A title counts this many times as much as the same words in the body. */
export const TITLE_BOOST = 3;
/** Default candidates per signal before fusion. */
export const DEFAULT_CANDIDATES = 100;
/** Default page size. */
export const DEFAULT_PAGE_SIZE = 20;
/** Highest candidate pool the index accepts whatever the caller asks. */
export const MAX_CANDIDATES = 5000;
/** Vocabulary entries compared against one query term; a hostile vocabulary cannot make a query unbounded. */
export const MAX_VOCABULARY_SCAN = 500_000;
/** Near words one query term may expand to. */
export const MAX_EXPANSIONS = 16;
/** Passages whose text is checked for one phrase; the best by BM25 are kept when more contain all its terms. */
export const MAX_PHRASE_VERIFY = 5000;
/** Weight of a near word relative to an exact one, by edit distance (index = distance). */
const EDIT_WEIGHTS: readonly number[] = [1, 0.7, 0.45];
/** Weight of a word that continues the term being typed. */
const PREFIX_WEIGHT = 0.6;

/** Default weight of each signal's vote. Equal at first (§4.6); tuned only against the labelled set. */
export const DEFAULT_WEIGHTS: Readonly<Record<SearchSignal, number>> = { exact: 1, lexical: 1, approximate: 0.5 };

/** What is added to the index. */
export interface IndexedChunk<M> {
  readonly text: string;
  /** Counted `TITLE_BOOST` times, so a title match outranks a body match. */
  readonly title?: string;
  readonly meta: M;
}

/** Options of one search. */
export interface HybridSearchOptions<M> {
  /** Narrows every signal (scope and query filters); passages it rejects do not exist for this query. */
  readonly accept?: (meta: M) => boolean;
  readonly candidateLimit?: number;
  readonly limit?: number;
  readonly offset?: number;
  readonly weights?: Partial<Record<SearchSignal, number>>;
  readonly rrfK?: number;
  readonly signal?: AbortSignal;
}

/** One fused result. */
export interface HybridHit<M> {
  readonly id: string;
  readonly segment: string;
  readonly text: string;
  readonly title: string | undefined;
  readonly meta: M;
  readonly score: number;
  readonly ranks: Readonly<Partial<Record<SearchSignal, number>>>;
  readonly contributions: Readonly<Partial<Record<SearchSignal, number>>>;
}

/** The answer of one search. */
export interface HybridResult<M> {
  readonly hits: readonly HybridHit<M>[];
  /** Size of the fused pool (not just the page). */
  readonly total: number;
  readonly offset: number;
  /** Terms to emphasise in snippets: the query's own and the near words that actually matched. */
  readonly highlight: ReadonlySet<string>;
  /** The terms the user typed (a subset of `highlight`): a typed compound is marked whole, a near-word compound only by its parts. */
  readonly typed: ReadonlySet<string>;
}

/** An indexed passage (internal to the index; exported only because the index's methods mention it). */
export interface IndexChunk<M> {
  readonly id: string;
  readonly segment: IndexSegment<M>;
  readonly local: number;
  readonly text: string;
  readonly title: string | undefined;
  readonly length: number;
  readonly meta: M;
  /** `phraseText` of title + text, computed the first time a phrase is checked against it. */
  phrase: string | undefined;
}

/** One document's passages and postings. `postings[term]` is flat `[chunk, tf, chunk, tf, …]` with chunks ascending. */
export interface IndexSegment<M> {
  readonly id: string;
  readonly chunks: IndexChunk<M>[];
  readonly postings: Map<string, number[]>;
  totalLength: number;
}

/** In-memory hybrid index over passages with metadata `M`. */
export class HybridIndex<M> {
  private readonly segments = new Map<string, IndexSegment<M>>();
  /** Term → number of passages containing it, across all segments. */
  private readonly vocabulary = new Map<string, number>();
  private totalChunks = 0;
  private totalLength = 0;

  /** Number of passages indexed. */
  get size(): number { return this.totalChunks; }

  /** Number of distinct terms. */
  get vocabularySize(): number { return this.vocabulary.size; }

  /** Ids of the segments, in insertion order. */
  segmentIds(): readonly string[] { return [...this.segments.keys()]; }

  /** Passages in one segment (0 when it does not exist). */
  segmentSize(segmentId: string): number { return this.segments.get(segmentId)?.chunks.length ?? 0; }

  /** Adds a passage to a segment (created on first use) and returns its global id, `<segment>#<n>` with `n` counting from 0. */
  add(segmentId: string, chunk: IndexedChunk<M>): string {
    let seg = this.segments.get(segmentId);
    if (!seg) {
      seg = { id: segmentId, chunks: [], postings: new Map(), totalLength: 0 };
      this.segments.set(segmentId, seg);
    }
    // 1. Term frequencies: the title is counted extra so title matches rise
    const tf = new Map<string, number>();
    let length = 0;
    for (const term of termsOf(chunk.title ?? "")) { tf.set(term, (tf.get(term) ?? 0) + TITLE_BOOST); length += TITLE_BOOST; }
    for (const term of termsOf(chunk.text)) { tf.set(term, (tf.get(term) ?? 0) + 1); length += 1; }
    // 2. The passage record and its place in the segment
    const local = seg.chunks.length;
    const id = `${segmentId}#${local}`;
    seg.chunks.push({ id, segment: seg, local, text: chunk.text, title: chunk.title, length, meta: chunk.meta, phrase: undefined });
    // 3. Postings and the global vocabulary (document frequency is the number of passages containing the term)
    for (const [term, count] of tf) {
      let list = seg.postings.get(term);
      if (!list) { list = []; seg.postings.set(term, list); }
      list.push(local, count);
      this.vocabulary.set(term, (this.vocabulary.get(term) ?? 0) + 1);
    }
    seg.totalLength += length;
    this.totalChunks += 1;
    this.totalLength += length;
    return id;
  }

  /** Removes a whole segment (a closed document) and everything it contributed to the statistics. */
  removeSegment(segmentId: string): void {
    const seg = this.segments.get(segmentId);
    if (!seg) return;
    // Each term loses one document frequency per passage of this segment that held it
    for (const [term, list] of seg.postings) {
      const left = (this.vocabulary.get(term) ?? 0) - list.length / 2;
      if (left > 0) this.vocabulary.set(term, left);
      else this.vocabulary.delete(term);
    }
    // The segment leaves the shared statistics: its passage count and its length
    this.totalChunks -= seg.chunks.length;
    this.totalLength -= seg.totalLength;
    this.segments.delete(segmentId);
  }

  /** The text of a passage by global id (for snippets after the page is chosen). */
  textOf(id: string): string | undefined {
    const hash = id.lastIndexOf("#");
    const seg = this.segments.get(id.slice(0, hash));
    return seg?.chunks[Number(id.slice(hash + 1))]?.text;
  }

  /** Terms with their document frequency inside one segment (or the whole index): the vocabulary suggestions draw from. */
  vocabularyOf(segmentId?: string): ReadonlyMap<string, number> {
    if (segmentId === undefined) return this.vocabulary;
    const seg = this.segments.get(segmentId);
    const out = new Map<string, number>();
    // Document frequency inside the segment is the number of passages in the posting list
    if (seg) for (const [term, list] of seg.postings) out.set(term, list.length / 2);
    return out;
  }

  /** Runs a parsed query: the three signals, fused, one page of the fixed pool. */
  search(query: ParsedQuery, options: HybridSearchOptions<M> = {}): HybridResult<M> {
    const offset = Math.max(0, Math.floor(options.offset ?? 0));
    const limit = Math.max(1, Math.floor(options.limit ?? DEFAULT_PAGE_SIZE));
    const candidates = Math.min(MAX_CANDIDATES, Math.max(1, Math.floor(options.candidateLimit ?? DEFAULT_CANDIDATES)));
    // A query with nothing to match positively (empty, or only exclusions) returns nothing: it never inverts into "everything"
    if (!query.hasPositive || this.totalChunks === 0) return this.page([], offset, limit, new Set(), new Set());
    const run = new Run<M>(this, query, options.accept, options.signal);
    // 1. Eligible passages: scope and filters, every quoted phrase, no excluded phrase (applied before any signal ranks)
    run.prepare();
    // 2. The three signals, each limited to the same candidate count
    const lexicalScores = run.score(new Map<string, number>(query.terms.map((t): [string, number] => [t, 1])));
    const lexical = run.top(lexicalScores, candidates);
    const near = run.expand();
    const approximate = run.top(run.score(near.weights), candidates);
    const exact = run.exact(lexicalScores, candidates);
    // 3. Fuse by rank: union of the lists, weights applied, ties by id
    const weights = { ...DEFAULT_WEIGHTS, ...options.weights };
    const signals: RankedSignal[] = [
      { name: "exact", weight: weights.exact, ranked: exact.map((c) => c.id) },
      { name: "lexical", weight: weights.lexical, ranked: lexical.map((c) => c.id) },
      { name: "approximate", weight: weights.approximate, ranked: approximate.map((c) => c.id) },
    ];
    run.checkCancelled();
    const fused = fuseRanks(signals, options.rrfK ?? RRF_K);
    // 4. The page, with the terms worth highlighting
    const highlight = new Set<string>([...query.terms, ...near.matched(approximate)]);
    return this.page(fused.map((f) => ({ entry: f, chunk: this.chunkById(f.id) })), offset, limit, highlight, new Set(query.terms));
  }

  /** Suggests corrections for the words of a query that match no term: up to three alternative query strings. */
  suggest(raw: string, segmentId?: string, limit = 3): readonly string[] {
    const vocab = this.vocabularyOf(segmentId);
    const words = raw.replace(/\s+/g, " ").trim().split(" ").filter((w) => w !== "");
    // 1. Which words are unknown, and what could each be
    const options = words.map((word) => this.correctionsFor(word, vocab));
    const unknown = options.map((o, i) => (o.length > 0 ? i : -1)).filter((i) => i >= 0);
    if (unknown.length === 0) return [];
    // 2. One unknown word: its best alternatives each make a suggestion. Several: correct each with its best and offer one
    if (unknown.length === 1) {
      const at = unknown[0] ?? 0;
      return (options[at] ?? []).slice(0, limit).map((fix) => words.map((w, i) => (i === at ? fix : w)).join(" "));
    }
    return [words.map((w, i) => (options[i]?.[0] ?? w)).join(" ")];
  }

  /** Near words for one query word that is not in the vocabulary, best first; empty when it is known or not correctable. */
  private correctionsFor(word: string, vocab: ReadonlyMap<string, number>): string[] {
    // Operators and quoted parts are not words to correct
    if (/^-|[":]/.test(word)) return [];
    const folded = termsOf(word)[0];
    if (folded === undefined || (vocab.get(folded) ?? 0) > 0) return [];
    const max = maxEditsFor(folded);
    if (max === 0) return [];
    const found: Array<{ term: string; distance: number; df: number }> = [];
    let scanned = 0;
    for (const [term, df] of vocab) {
      if (++scanned > MAX_VOCABULARY_SCAN) break;
      const distance = editDistance(folded, term, max);
      if (distance <= max) found.push({ term, distance, df });
    }
    // Closest first, then the more common word, then alphabetical so the list never reorders between runs
    found.sort((a, b) => a.distance - b.distance || b.df - a.df || compareIds(a.term, b.term));
    return found.map((f) => f.term);
  }

  /** The chunk for a global id (the id came from this index a moment ago). */
  private chunkById(id: string): IndexChunk<M> {
    // Ids look like "<segment>#<n>": the segment is everything before the last #, n is the position in it
    const hash = id.lastIndexOf("#");
    const chunk = this.segments.get(id.slice(0, hash))?.chunks[Number(id.slice(hash + 1))];
    if (!chunk) throw new ValidationError("chunk");
    return chunk;
  }

  /** Cuts the fused pool into the requested page; an offset past the pool is an error, not an empty page. */
  private page(pool: ReadonlyArray<{ entry: FusedEntry; chunk: IndexChunk<M> }>, offset: number, limit: number, highlight: ReadonlySet<string>, typed: ReadonlySet<string>): HybridResult<M> {
    // Paging reads the same fixed pool; asking beyond it means the caller must raise `candidateLimit` instead
    if (offset > 0 && offset >= pool.length) throw new ValidationError("offset");
    const hits = pool.slice(offset, offset + limit).map(({ entry, chunk }): HybridHit<M> => ({
      id: chunk.id, segment: chunk.segment.id, text: chunk.text, title: chunk.title, meta: chunk.meta,
      score: entry.score, ranks: entry.ranks, contributions: entry.contributions,
    }));
    return { hits, total: pool.length, offset, highlight, typed };
  }

  // ---- internals used by Run ---------------------------------------------------------------------

  /** Iterates the segments. */
  allSegments(): IterableIterator<IndexSegment<M>> { return this.segments.values(); }

  /** Document frequency of a term across all segments. */
  documentFrequency(term: string): number { return this.vocabulary.get(term) ?? 0; }

  /** Average passage length. */
  averageLength(): number { return this.totalChunks === 0 ? 1 : this.totalLength / this.totalChunks; }

  /** Number of passages. */
  chunkCount(): number { return this.totalChunks; }

  /** Iterates the vocabulary. */
  vocabularyEntries(): IterableIterator<[string, number]> { return this.vocabulary.entries(); }
}

/** The state of one query: eligibility sets and scoring helpers. Created per search, so the index holds no per-query state. */
class Run<M> {
  private required: Set<IndexChunk<M>> | undefined;
  private excluded = new Set<IndexChunk<M>>();

  constructor(private readonly index: HybridIndex<M>, private readonly query: ParsedQuery, private readonly accept: ((meta: M) => boolean) | undefined, private readonly signal: AbortSignal | undefined) {}

  /** Throws when the caller gave up. */
  checkCancelled(): void {
    if (this.signal?.aborted) throw new CancelledError();
  }

  /** Computes the required and excluded sets (verified on folded text, among passages that pass the filters). */
  prepare(): void {
    // Required: the intersection over the quoted phrases
    for (const phrase of this.query.phrases) {
      const hits = new Set(this.phraseMatches(phrase).keys());
      this.required = this.required === undefined ? hits : new Set([...this.required].filter((c) => hits.has(c)));
    }
    // Excluded: the union over the excluded phrases (applies to every signal because every signal asks `eligible`)
    for (const phrase of this.query.excludes) for (const chunk of this.phraseMatches(phrase).keys()) this.excluded.add(chunk);
    this.checkCancelled();
  }

  /** True when a passage may appear in any signal for this query. */
  eligible(chunk: IndexChunk<M>): boolean {
    if (this.accept && !this.accept(chunk.meta)) return false;
    if (this.required && !this.required.has(chunk)) return false;
    return !this.excluded.has(chunk);
  }

  /** BM25 over weighted terms with statistics shared by every segment (so scores compare across documents). */
  score(terms: ReadonlyMap<string, number>): Map<IndexChunk<M>, number> {
    const scores = new Map<IndexChunk<M>, number>();
    const n = this.index.chunkCount();
    const avg = this.index.averageLength();
    for (const [term, weight] of terms) {
      const df = this.index.documentFrequency(term);
      if (df === 0) continue;
      // idf stays positive even for terms in most passages (the "1 +" form)
      const idf = Math.log(1 + (n - df + 0.5) / (df + 0.5));
      // Every segment is read with the same idf, so a score means the same in every document
      for (const seg of this.index.allSegments()) {
        const list = seg.postings.get(term);
        if (!list) continue;
        for (let i = 0; i < list.length; i += 2) {
          const chunk = seg.chunks[list[i] ?? 0];
          if (!chunk || !this.eligible(chunk)) continue;
          // BM25: term frequency saturates (k1) and is divided by the passage length relative to the average (b)
          const tf = list[i + 1] ?? 0;
          const part = (idf * weight * tf * (BM25_K1 + 1)) / (tf + BM25_K1 * (1 - BM25_B + (BM25_B * chunk.length) / avg));
          scores.set(chunk, (scores.get(chunk) ?? 0) + part);
        }
      }
    }
    this.checkCancelled();
    return scores;
  }

  /** The best `limit` passages by score; equal scores order by id. */
  top(scores: ReadonlyMap<IndexChunk<M>, number>, limit: number): IndexChunk<M>[] {
    // A bounded heap keeps the work at n log(limit) even when a common word matches most of the index
    return selectTop(scores.entries(), limit, (chunk) => chunk.id);
  }

  /** Near words of the query terms: typos within the allowed edits and words continuing the term being typed. */
  expand(): { weights: Map<string, number>; matched: (chunks: readonly IndexChunk<M>[]) => Set<string> } {
    const weights = new Map<string, number>();
    const exactTerms = new Set(this.query.terms);
    const prefixes = new Set(this.query.prefixTerms);
    // Per query term: candidates from one pass over the vocabulary, best kept
    for (const term of exactTerms) {
      const max = maxEditsFor(term);
      const prefix = prefixes.has(term) && Array.from(term).length >= MIN_PREFIX_LENGTH;
      if (max === 0 && !prefix) continue;
      const found: Array<{ near: string; weight: number; df: number; distance: number }> = [];
      let scanned = 0;
      for (const [candidate, df] of this.index.vocabularyEntries()) {
        if (++scanned > MAX_VOCABULARY_SCAN) break;
        // Exact terms are the lexical signal's job; this signal only adds what it cannot find
        if (candidate === term || exactTerms.has(candidate)) continue;
        const distance = max > 0 ? editDistance(term, candidate, max) : max + 1;
        if (distance <= max) found.push({ near: candidate, weight: EDIT_WEIGHTS[distance] ?? 0.4, df, distance });
        else if (prefix && candidate.startsWith(term)) found.push({ near: candidate, weight: PREFIX_WEIGHT, df, distance: max + 1 });
      }
      // Closest first, then the more common word, then alphabetical (deterministic cut at the expansion cap)
      found.sort((a, b) => a.distance - b.distance || b.df - a.df || compareIds(a.near, b.near));
      for (const f of found.slice(0, MAX_EXPANSIONS)) weights.set(f.near, Math.max(weights.get(f.near) ?? 0, f.weight));
    }
    this.checkCancelled();
    // Which near words are actually present in the chosen passages: those are worth highlighting
    const matched = (chunks: readonly IndexChunk<M>[]): Set<string> => {
      // Only near words that occur in one of the chosen passages are worth emphasising
      // Binary search over the posting list tells whether a passage holds the word
      const present = new Set<string>();
      for (const chunk of chunks) {
        for (const near of weights.keys()) {
          if (present.has(near)) continue;
          const list = chunk.segment.postings.get(near);
          if (list && hasChunk(list, chunk.local)) present.add(near);
        }
      }
      return present;
    };
    return { weights, matched };
  }

  /** The exact signal: passages containing the free text (or a quoted phrase) as whole words, most occurrences first. */
  exact(lexical: ReadonlyMap<IndexChunk<M>, number>, limit: number): IndexChunk<M>[] {
    const phrases: PhraseQuery[] = [...this.query.phrases];
    if (this.query.freePhrase) phrases.push(this.query.freePhrase);
    // Sum the occurrences of every exact phrase per passage
    const counts = new Map<IndexChunk<M>, number>();
    for (const phrase of phrases) {
      for (const [chunk, count] of this.phraseMatches(phrase, lexical)) counts.set(chunk, (counts.get(chunk) ?? 0) + count);
    }
    const entries = [...counts.entries()];
    // More occurrences first; then the better BM25 passage; then id
    entries.sort((a, b) => b[1] - a[1] || (lexical.get(b[0]) ?? 0) - (lexical.get(a[0]) ?? 0) || compareIds(a[0].id, b[0].id));
    return entries.slice(0, limit).map(([chunk]) => chunk);
  }

  /**
   * Passages that contain `phrase` as whole words, with the number of occurrences. Candidates come from intersecting the
   * posting lists of the phrase's terms; only those (bounded by `MAX_PHRASE_VERIFY`) have their text checked.
   */
  phraseMatches(phrase: PhraseQuery, bm25?: ReadonlyMap<IndexChunk<M>, number>): Map<IndexChunk<M>, number> {
    const out = new Map<IndexChunk<M>, number>();
    if (phrase.terms.length === 0) return out;
    let candidates: IndexChunk<M>[] = [];
    for (const seg of this.index.allSegments()) {
      const lists = phrase.terms.map((t) => seg.postings.get(t));
      // A segment lacking any term of the phrase cannot hold the phrase
      if (lists.some((l) => l === undefined)) continue;
      const defined = lists as number[][];
      // Walk the shortest list and test membership in the others (posting lists are sorted by chunk)
      const base = defined.reduce((a, b) => (b.length < a.length ? b : a));
      for (let i = 0; i < base.length; i += 2) {
        const local = base[i] ?? 0;
        const chunk = seg.chunks[local];
        if (!chunk || !defined.every((l) => hasChunk(l, local)) || !this.passesFilters(chunk)) continue;
        candidates.push(chunk);
      }
    }
    // Too many candidates (a very common word): verify the passages that score best for the query
    if (candidates.length > MAX_PHRASE_VERIFY) {
      candidates.sort((a, b) => (bm25?.get(b) ?? 0) - (bm25?.get(a) ?? 0) || compareIds(a.id, b.id));
      candidates = candidates.slice(0, MAX_PHRASE_VERIFY);
    }
    for (const chunk of candidates) {
      // The comparison key of a passage is computed once and kept (title and body together)
      chunk.phrase ??= phraseText(`${chunk.title ?? ""} ${chunk.text}`);
      const count = countPhrase(chunk.phrase, phrase.key);
      if (count > 0 && this.eligibleForPhrase(chunk)) out.set(chunk, count);
    }
    return out;
  }

  /** Scope and filters only (phrases are what is being computed, so they cannot be part of this test). */
  private passesFilters(chunk: IndexChunk<M>): boolean {
    return this.accept === undefined || this.accept(chunk.meta);
  }

  /** Once `required` and `excluded` exist, a verified phrase match must still respect them (the exact signal asks this). */
  private eligibleForPhrase(chunk: IndexChunk<M>): boolean {
    if (this.required && !this.required.has(chunk)) return false;
    return !this.excluded.has(chunk);
  }
}

/** True when the flat posting list `[chunk, tf, …]` (chunks ascending) holds `chunk` (binary search over the pairs). */
function hasChunk(list: readonly number[], chunk: number): boolean {
  // Pairs are [chunk, tf]; search over the pair index, not the flat index
  // The bounds are pair positions, so `mid * 2` is where a pair starts
  let lo = 0;
  let hi = list.length / 2 - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const value = list[mid * 2] ?? 0;
    if (value === chunk) return true;
    if (value < chunk) lo = mid + 1;
    else hi = mid - 1;
  }
  return false;
}

/**
 * The `limit` best items by score (higher first, then smaller id first), using a bounded heap whose root is the worst kept item.
 * The result is sorted best first.
 */
export function selectTop<T>(items: Iterable<[T, number]>, limit: number, idOf: (item: T) => string): T[] {
  // `worse(a, b)` is true when a ranks below b
  const worse = (a: [T, number], b: [T, number]): boolean => a[1] < b[1] || (a[1] === b[1] && compareIds(idOf(a[0]), idOf(b[0])) > 0);
  const heap: Array<[T, number]> = [];
  const swap = (i: number, j: number): void => { const t = heap[i]; heap[i] = heap[j] as [T, number]; heap[j] = t as [T, number]; };
  const siftUp = (from: number): void => {
    // Move a new item up while it is worse than its parent (the root must be the worst)
    for (let i = from; i > 0;) {
      const parent = (i - 1) >> 1;
      if (!worse(heap[i] as [T, number], heap[parent] as [T, number])) break;
      swap(i, parent);
      i = parent;
    }
  };
  const siftDown = (from: number): void => {
    // The root is the worst kept item; after a replacement it sinks until both children are better
    // Move the replaced root down while a child is worse than it
    for (let i = from;;) {
      const l = i * 2 + 1;
      const r = l + 1;
      let worst = i;
      if (l < heap.length && worse(heap[l] as [T, number], heap[worst] as [T, number])) worst = l;
      if (r < heap.length && worse(heap[r] as [T, number], heap[worst] as [T, number])) worst = r;
      if (worst === i) break;
      swap(i, worst);
      i = worst;
    }
  };
  for (const item of items) {
    if (heap.length < limit) {
      heap.push(item);
      siftUp(heap.length - 1);
    } else if (heap[0] !== undefined && worse(heap[0], item)) {
      // Better than the worst kept item: replace it
      heap[0] = item;
      siftDown(0);
    }
  }
  // Best first: higher score, then smaller id
  return heap.sort((a, b) => b[1] - a[1] || compareIds(idOf(a[0]), idOf(b[0]))).map(([item]) => item);
}
