# Plan: hybrid search (core first, then the whole app)

Inputs: `gitextension/docs/researchs/hybrid_search.md` (hybrid search for a git client: theory, the pghybrid study, GitExt
design), [ADR 0025](../adr/0025-hybrid-search.md) (what was taken over and what was changed), [`architect.md`](../architect.md)
§4.3, §4.6, [`convention.md`](../convention.md) §5.1, §7, §8, §11.2, §13.

Scope: **view only.** Search reads text from open documents; it never writes, fetches or stores document content. The index
lives in memory for as long as a document is open.

## 1. From the research to ViewDocs

| Research (GitExt) | Here | Why |
|---|---|---|
| Documents are commits; index persisted per repository (`SearchIndexStore`, manifest, rebuilds) | Documents are pages, slides and sheet rows of **open** files; index in memory, one segment per document | Architect §5.1: no document content is stored; closing a document frees everything |
| Exact + lexical (BM25) + semantic (embeddings), weighted RRF | **Exact + lexical (BM25) + approximate** (typos and word starts over the vocabulary), weighted RRF | No network and no AI service in v1 (architect §3.1); an embedding model is a runtime dependency and a privacy policy (ADR 0025 §3) |
| Tokenizer without stemming, compounds kept, parts added, SHAs and issue keys whole | Same, plus accent folding and CJK unigrams and bigrams | Documents mix languages and identifiers |
| Filters and exclusions inside every retriever; fixed pool; union; id tiebreak; escaped highlights | Same, each with a test | The research's pitfall list |
| Query syntax `author:`, `path:`, `-wip`, quotes | `in:`, `kind:`, `page:`, `sheet:`, `-word`, `"phrase"` | The filters that mean something for documents |
| Command palette, Explain view, index health | Palette (commands, tabs, recents, text), per-signal ranks in every hit, coverage per document | Explain and health UIs are developer tools; the data is there |
| Latest request wins, partial coverage shown, never block on indexing | Same (`IndexingService`, `coverage`, `pending`) | |
| Labelled query set, Recall@10, MRR, nDCG@10, hybrid must win or tie | `core/test/fixtures/search-labelled.ts`, gate in `search-index.test.ts` | |

## 2. Feature ids (tests are named `[F-SEARCH-…]`; `pnpm check:trace` enforces it)

### 2.1 Core, pure (`@viewdocs/core/features/search`)

| Id | Feature | Module | Status |
|---|---|---|---|
| F-SEARCH-01 | Tokenizer and folding: case, accents, compatibility forms; compounds kept with their parts (camelCase, snake_case, file names, issue keys); hash runs whole; CJK unigrams and bigrams; offsets into the original text; token cap; phrase keys and whole-word phrase counting | `fold`, `tokenizer` | done |
| F-SEARCH-02 | Query parser: ORed words, required quoted phrases, `-word` and `-"phrase"` exclusions, `in:` `kind:` `page:` `sheet:` filters with aliases, caps on terms, phrases, exclusions and length, what was not understood is reported, exclusion-only query matches nothing, the word being typed | `query-parser` | done |
| F-SEARCH-03 | Lexical signal: BM25 with OR semantics, statistics shared across documents, title boost, natural-order id tiebreak, a removed document leaves the statistics | `hybrid-index` | done |
| F-SEARCH-04 | Approximate signal: typos (edit distance by word length, swaps), the word being typed (prefix), never for identifiers, numbers or CJK; it does not repeat the exact terms; matched near words are highlighted; edit distance primitives | `fuzzy`, `hybrid-index` | done |
| F-SEARCH-05 | Weighted Reciprocal Rank Fusion: union, `weight / (k + rank)`, a one-signal hit still ranks, ties by id, weights, repeated ids | `fusion` | done |
| F-SEARCH-06 | Chunking: text runs to lines to passages, columns and turned text, slide parts (title and body, notes, comments), sheet rows with cell offsets, wide rows and long cells split, size caps | `chunking` | done |
| F-SEARCH-07 | Snippets: excerpt around the densest marks, ranges not HTML, specific marks for expanded words, merged ranges | `snippet` | done |
| F-SEARCH-08 | Exact signal and fixed-pool rules: whole-word phrases, filters, exclusions and required phrases inside every signal, fixed candidate pool and stable pages, offset past the pool is an error, deterministic, cancellable, bounded top-N selection | `hybrid-index` | done |
| F-SEARCH-09 | Metrics (Recall@k, reciprocal rank, nDCG@k) and the labelled-set gate: hybrid wins or ties each signal alone | `metrics`, fixture | done |
| F-SEARCH-10 | Did-you-mean from one document's own vocabulary | `hybrid-index` | done |
| F-SEARCH-11 | The same engine ranks the app's own lists: commands (title boost, keywords, typos, prefix), outline filter with ancestors | `rank-entries`, `outline-filter` | done |

### 2.2 Services, facade, protocol, hooks

| Id | Feature | Module | Status |
|---|---|---|---|
| F-SEARCH-12 | `IndexingService`: pages, slides (hidden ones included) and visible sheet rows in time slices, progress states, cancellation on drop, limits and `truncated`, a page the engine cannot read is skipped, one run per revision, logs carry no text | `indexing-service` | done |
| F-SEARCH-13 | `HybridSearchService`: scope and filters, clamped limits, hints for what was not understood, answers while indexing is unfinished with coverage, cancellation, suggestions | `hybrid-search-service` | done |
| F-SEARCH-14 | `ViewerApi`: `prepareSearch`, `searchAll`, `suggest`, `searchIndex` in the snapshot; a closed document is dropped, a document opened later is indexed, a layout change reads again, scope validated, queries never logged, the in-document find is unchanged | `viewer-service` | done |
| F-SEARCH-15 | Protocol: the three methods cross the transport; malformed arguments never reach core; version 2 | `@viewdocs/protocol` | done |
| F-SEARCH-16 | Find anchor: stepping starts at the first hit at or after a palette result's place (pages, slides, cells) | `anchor`, `search-service`, `use-search` | done |
| F-SEARCH-25 | `mergeSearchResponses`: the answers of several searches (one index per VS Code tab) merged into one page by the single index's fusion rule: interleaved per signal, found-by-more-signals first, ids reused by two responses kept apart, totals summed, coverage joined, deterministic (`docs/plan/vscode-extension-plan.md` VS3-09) | `features/search/merge` | done |

### 2.3 UI (`@viewdocs/ui-dom`, `@viewdocs/react`)

| Id | Feature | Module | Status |
|---|---|---|---|
| F-SEARCH-17 | Palette logic: commands by kind, tab count and platform; default list; ranking per group; hit labels; text parts; highlight movement; status notes; recent files filter | `logic/palette` | done |
| F-SEARCH-18 | Keys: Ctrl/⌘ K, Ctrl/⌘ Shift+F, Ctrl/⌘ F | `logic/keys` | done |
| F-SEARCH-19 | Palette component: opens on the home screen and over documents, filters, arrow keys, Enter runs, switches to an open document, no-results note, toggles with Ctrl/⌘ K | `command-palette` | done |
| F-SEARCH-20 | Text search palette: hits from every open document, ranked, places, excerpts, badges, typos, filters, unknown filters shown | `command-palette`, `use-workspace-search` | done |
| F-SEARCH-21 | Choosing a hit opens its document at the place with the find bar on the matched word | `use-search-handoff` | done |
| F-SEARCH-22 | Find bar: "Did you mean" after "No results" | `SearchBar`, `use-search` | done |
| F-SEARCH-23 | Outline filter in the sidebar | `OutlineFilter` | done |
| F-SEARCH-24 | Recent files filter on the home screen | `EmptyState` | done |

Desktop end-to-end scenarios are `F-DESK-184` to `F-DESK-191` in [`desktop-app-plan.md`](desktop-app-plan.md) (`e2e/specs/15-search.spec.mjs`).

## 3. Measured on the labelled set (28 queries over 24 passages; hand-written, so a sanity check and not a benchmark)

| Configuration | Recall@10 | MRR | nDCG@10 |
|---|---|---|---|
| exact only | 0.25 | 0.25 | 0.25 |
| lexical only | 0.89 | 0.87 | 0.87 |
| approximate only | 0.29 | 0.27 | 0.27 |
| **hybrid (weights 1 / 1 / 0.5)** | **1.00** | **1.00** | **1.00** |

Exact and approximate alone are low by design: each covers one failure of the other (literal phrases, misspellings). The
weights are the research's "start equal" with the approximate signal halved; equal weights gave MRR 0.95 on the same set.

## 4. Not in this round

- **A semantic (embedding) signal.** Needs its own ADR: interface, model dependency and licence, size, consent. The fusion, the
  paging and the hit shape already take another signal.
- **Searching recent files that are not open.** Recents store no content (convention §11.4); their names are searched.
- **A persisted index.** Would store document text (architect §5.1).
- **An Explain view and an index health screen.** Per-signal ranks and coverage are in the data.
- **Reranking, recency decay.** No signal for them in a viewer.
- **Mobile and web.** The core is pure and runs there; `SearchLimits` has web and mobile profiles; UI follows with those apps.

## 5. Known limits

- Text that spans two passages (a phrase across a 600-character boundary) is not found as a phrase; its words still match.
- A phrase of very common words is verified on the best 5,000 candidates only.
- Thai, Lao and Khmer have no spaces: a whole sentence is one word to the tokenizer; word-start and typo matching still help.
- Hidden sheets, hidden rows and hidden columns are not indexed (nothing to land on).
- Word and PDF layout must exist before text can be read: the first search in a long document pays that layout once.
