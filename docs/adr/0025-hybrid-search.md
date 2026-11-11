# ADR 0025: Hybrid search across open documents

- **Status:** Accepted (2026-11-11)
- **Deciders:** project (owner request: adapt `gitextension/docs/researchs/hybrid_search.md` to ViewDocs, core first, then the whole app)
- **Supersedes:** nothing. Extends the in-document find of `SearchService` (architect §4.6); `ViewerApi`, the protocol snapshot and
  the protocol method list change (convention §14, §17).

## Context

The research document studies hybrid search (keyword plus semantic, fused by rank) for GitExt, a git client: commits are
the documents, a local index persists, and an embedding model is optional. ViewDocs differs in four ways that decide
what can be taken over:

1. **The documents are open files in memory.** Architect §5.1: "No document content is stored except in memory while
   open." A persistent index (`SearchIndexStore`, manifests, tokenizer-version rebuilds) would store document text.
2. **Privacy and no network.** Architect §3.1 and §10: no upload destination, no AI service, no telemetry. A remote
   embedding provider is out; a bundled model is a large runtime dependency with its own licence (convention §18).
3. **The viewer already has a find.** `SearchService` asks the engine's `find` for exact matches with page geometry
   (highlight rectangles) and steps through them. That must not change (the research doc says the same: "preserve
   existing behavior, hybrid is a new surface").
4. **What is searched is different.** Pages (Word, PDF, vector, design), slides (title, body, notes, comments) and sheet
   rows, across all open documents, plus the app's own commands, tabs, recent files and outlines.

The research doc's lessons (rank-based fusion, OR terms, union not intersection, filters inside every retriever,
exclusions on all signals, deterministic tiebreak, fixed candidate pool, escaped highlights, caps against hostile
input, labelled evaluation set) all apply unchanged to this domain.

## Decision

1. **Hybrid search is composed in `@viewdocs/core`.** Pure modules in `features/search/` (tokenizer, query parser, BM25,
   fuzzy vocabulary, fusion, chunking, snippets, the `HybridIndex`, entry ranking, metrics); `IndexingService` and
   `HybridSearchService` in `services/`. No new package, no new dependency, no new capability interface.
2. **Three signals, fused by weighted Reciprocal Rank Fusion** (`k = 60`, rank 1-based, union):
   - **exact**: the chunk contains the query (or a quoted phrase) as a whole-word phrase, verified on folded text;
   - **lexical**: BM25 (`k1 = 1.2`, `b = 0.75`) over the query terms with OR semantics, document statistics shared across
     all open documents;
   - **approximate**: BM25 over *near* terms: vocabulary words within a small edit distance of a query term (typos) and
     words that continue the last, still-being-typed term (prefix). It never repeats the exact terms, so it adds
     recall instead of duplicating the lexical list.
3. **There is no semantic (embedding) signal in v1.** The fusion takes any number of signals, so one can be added later,
   but doing so needs its own ADR (a new `EmbeddingProvider` interface, a model dependency, a consent and privacy
   policy). What the user gets today is tolerance for typos, accents, case, word forms that share a stem or prefix, and
   CJK text (unigrams and bigrams), not meaning. The UI never calls the approximate signal "semantic".
4. **The index is in memory only,** one segment per open document, built lazily in time slices (`IndexingService`),
   dropped when the document closes or its layout revision changes, never written to disk, never logged. A document
   is indexed only after the user first uses search (palette or find suggestions); documents opened later join
   automatically while search is warm.
5. **Search never blocks on indexing.** A query answers from what is indexed and reports per-document coverage
   (`pending`, `indexing`, `ready`, `failed`, `truncated`); the UI shows it and asks again when coverage changes.
6. **Filters and exclusions run inside every signal,** never after fusion: scope (one document or all), `in:`, `kind:`,
   `page:`, `sheet:`, `-term`, `-"phrase"`; quoted phrases are required matches. A query that is only exclusions
   returns nothing (it never inverts into "everything without").
7. **The candidate pool is fixed per query** (`candidateLimit`, default 100); `offset` pages through the fused pool and
   an offset beyond it is a `ValidationError`, not an empty page. Ties break by chunk id.
8. **Results carry ranges, never HTML.** A snippet is plain text plus `marks` (start and end offsets); the UI renders
   spans and React escapes the text.
9. **Hostile input and limits** (convention §11.2): `SearchLimits` (`maxChunksPerDocument`, `maxCharsPerDocument`,
   `maxIndexMillis`, `sliceMillis`, `maxCandidates`, `maxPageSize`) live in `core/formats/limits` with a default per platform
   profile. The query side has named constants: 256 characters, 48 terms, 8 phrases, 16 exclusions, a bounded vocabulary scan.
   Chunks are capped in size, and an engine call that throws marks that document `failed` (one unreadable page is only skipped)
   without affecting others.
10. **Contract changes.** `ViewerApi` gains `prepareSearch`, `searchAll` and `suggest`; `ViewerSnapshot` gains
    `searchIndex` (`pending`, `revision`); the in-document find gains an optional `anchor` (a result's place) in its options, so a
    palette result opens the find bar and steps from there. The protocol gains the three methods and the anchor with zod
    schemas (query length, limits, ids) and `PROTOCOL_VERSION` goes 1 → 2. `searchStep` and `clearSearch` are unchanged.
11. **The same engine ranks the app's own lists** (`rankEntries`): the command palette, open tabs, recent files and the
    outline filter. Title matches count three times as much as keyword matches.
12. **Deliberately not in this decision:** a persisted index, a semantic signal, content search of recent files that are
    not open (their text is not available without opening them, and recents never store content), a reranker, recency
    decay, an Explain view (per-signal ranks and contributions are in every hit, so one can be built on them).

## Consequences

- Typo-tolerant, ranked, cross-document search exists without a model, a network call or stored text. Quality is bounded by
  the lexical vocabulary: synonyms and paraphrases are not found.
- Memory grows with indexed text while search is warm (bounded per document by `maxCharsPerDocument`); closing a
  document frees its segment.
- Word and PDF layout must already exist to read text runs; indexing a long document therefore costs one layout the
  first time (the same layout rendering needs), then one `textRuns` call per page.
- Adding a semantic signal later changes `SearchSignal`, `SearchLimits` and the UI badges, but not the fusion, the
  filters, the paging or the protocol shape of a hit (`ranks` is a partial record keyed by signal).

## Compliance

- Unit tests named `[F-SEARCH-nn]` for every feature id in [`plan/search-plan.md`](../plan/search-plan.md); a labelled query
  set with Recall@10, MRR and nDCG@10 gates the hybrid against each signal alone (it must win or tie).
- `pnpm check:boundaries` keeps `features/search` pure (no services, no I/O); `pnpm check:comments` enforces inline
  step comments; `[F-SEARCH-nn]` tests cover limits, hostile queries and cancellation.
- Review checklist: no query, snippet or document text reaches a log call; no HTML is built from document text; every
  ordering has an id tiebreak.
