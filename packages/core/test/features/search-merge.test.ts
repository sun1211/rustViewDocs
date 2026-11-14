import { describe, expect, it } from "vitest";
import type { SearchHit, SearchResponse, SearchSignal } from "../../src/domain/search.js";
import { mergeSearchResponses } from "../../src/features/search/index.js";

/** A hit with the given ranks per signal (rank inside its own response). */
function hit(id: string, docName: string, ranks: Partial<Record<SearchSignal, number>>, score = 1): SearchHit {
  return {
    // Every hit names the signals that found it, which are the keys of its ranks
    id, docId: docName, docName, docKind: "word", location: { kind: "page", index: 0 }, part: "body", title: undefined, score, ranks,
    matchedBy: (["exact", "lexical", "approximate"] as const).filter((s) => ranks[s] !== undefined),
    snippet: { text: id, marks: [], cutBefore: false, cutAfter: false },
  };
}

/** A response of one document's hits. */
function response(hits: readonly SearchHit[], extra: Partial<SearchResponse> = {}): SearchResponse {
  return { query: "renewal", hits, total: hits.length, offset: 0, coverage: [], pending: 0, truncatedQuery: false, ignored: [], ...extra };
}

describe("mergeSearchResponses", () => {
  it("[F-SEARCH-25] interleaves the best hit of every document first, by the same fusion rule as one index", () => {
    // Scenario: two documents each answer with two hits; each document's best hit must lead the merged page, ahead of any second hit
    const a = response([hit("a#1", "a", { exact: 1, lexical: 1 }, 0.03), hit("a#2", "a", { lexical: 2 }, 0.01)]);
    const b = response([hit("b#1", "b", { exact: 1, lexical: 1 }, 0.03), hit("b#2", "b", { lexical: 2 }, 0.01)]);
    const merged = mergeSearchResponses([a, b]);
    expect(merged.hits.map((h) => h.id)).toEqual(["a#1", "b#1", "a#2", "b#2"]);
    // The merged ranks are across documents: the second document's best hit is second for each signal
    expect(merged.hits[1]?.ranks).toEqual({ exact: 2, lexical: 2 });
    expect(merged.hits[1]?.matchedBy).toEqual(["exact", "lexical"]);
    // Scores are recomputed (not the per-document ones) and fall as the rank falls
    expect(merged.hits[0]?.score).toBeGreaterThan(merged.hits[1]?.score ?? 0);
  });

  it("[F-SEARCH-25] a hit found by more signals beats one found by fewer, whichever document it is in", () => {
    // Scenario: b's only hit is an exact phrase match found by all signals; a's is lexical only
    const a = response([hit("a#1", "a", { lexical: 1 }, 0.016)]);
    const b = response([hit("b#1", "b", { exact: 1, lexical: 1, approximate: 1 }, 0.05)]);
    expect(mergeSearchResponses([a, b]).hits.map((h) => h.id)).toEqual(["b#1", "a#1"]);
  });

  it("[F-SEARCH-25] ids reused by two responses stay two hits, and the order does not depend on the order of the responses", () => {
    // Scenario: both documents number their passages the same way (a counter), and the responses arrive in either order
    const a = response([hit("p#1", "a", { exact: 1 }, 0.02)]);
    const b = response([hit("p#1", "b", { exact: 1 }, 0.02)]);
    const ab = mergeSearchResponses([a, b]);
    expect(ab.hits).toHaveLength(2);
    expect(new Set(ab.hits.map((h) => h.docName))).toEqual(new Set(["a", "b"]));
    // Two runs of the same input agree (deterministic), and swapping the inputs keeps the same pair
    expect(mergeSearchResponses([a, b]).hits.map((h) => h.docName)).toEqual(ab.hits.map((h) => h.docName));
    expect(new Set(mergeSearchResponses([b, a]).hits.map((h) => h.docName))).toEqual(new Set(["a", "b"]));
  });

  it("[F-SEARCH-25] cuts the page to the limit, sums the totals, joins coverage, and keeps notes and flags", () => {
    // Scenario: three documents, one still indexing, one with an unknown filter; only two hits are asked for
    const cov = (name: string, state: "ready" | "indexing") => ({ docId: name, name, state, done: 1, total: 2, chunks: 3, truncated: false });
    const a = response([hit("a#1", "a", { exact: 1 }), hit("a#2", "a", { exact: 2 })], { total: 5, coverage: [cov("a", "ready")] });
    const b = response([hit("b#1", "b", { exact: 1 })], { total: 1, coverage: [cov("b", "indexing")], pending: 1, ignored: ["foo:bar"] });
    const c = response([], { total: 0, truncatedQuery: true, ignored: ["foo:bar"] });
    const merged = mergeSearchResponses([a, b, c], 2);
    expect(merged.hits).toHaveLength(2);
    expect(merged.total).toBe(6);
    expect(merged.coverage.map((x) => x.name)).toEqual(["a", "b"]);
    expect(merged.pending).toBe(1);
    expect(merged.truncatedQuery).toBe(true);
    // The same ignored part reported by two documents is shown once
    expect(merged.ignored).toEqual(["foo:bar"]);
    expect(merged.query).toBe("renewal");
  });

  it("[F-SEARCH-25] no responses, or a limit of zero, give an empty page", () => {
    // Scenario: edge cases with nothing to merge
    expect(mergeSearchResponses([])).toMatchObject({ hits: [], total: 0, query: "", pending: 0 });
    expect(mergeSearchResponses([response([hit("a#1", "a", { exact: 1 })])], 0).hits).toEqual([]);
  });
});
