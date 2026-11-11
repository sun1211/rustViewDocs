import { describe, expect, it } from "vitest";
import { CancelledError, ValidationError } from "../../src/errors/index.js";
import type { OutlineItem } from "../../src/domain/models.js";
import {
  HybridIndex, evaluate, filterOutline, matchedSignals, parseSearchQuery, rankEntries, selectTop,
  type HybridSearchOptions, type RankableEntry,
} from "../../src/features/search/index.js";
import { PASSAGES, QUERIES } from "../fixtures/search-labelled.js";

/** Metadata the tests attach to passages. */
interface Meta { readonly doc: string; readonly label: string }

/** An index with one passage per text, all in one segment, labelled by position. */
function indexOf(texts: readonly string[], segment = "a"): HybridIndex<Meta> {
  const index = new HybridIndex<Meta>();
  texts.forEach((text, i) => index.add(segment, { text, meta: { doc: segment, label: `p${i}` } }));
  return index;
}

/** Runs a query and returns the labels of the page, best first. */
function labels(index: HybridIndex<Meta>, query: string, options: HybridSearchOptions<Meta> = {}): string[] {
  return index.search(parseSearchQuery(query), options).hits.map((h) => h.meta.label);
}

describe("hybrid index: lexical signal (BM25)", () => {
  it("[F-SEARCH-03] ORs the terms and ranks the passage with more of them first", () => {
    const index = indexOf(["the renewal notice period is sixty days", "notice of termination", "payment terms net thirty", "renewal options and rates"]);
    const result = index.search(parseSearchQuery("renewal notice"));
    // The passage with both words leads; passages with one of them still appear; the unrelated one does not
    expect(result.hits.map((h) => h.meta.label)).toEqual(expect.arrayContaining(["p0", "p1", "p3"]));
    expect(result.hits[0]?.meta.label).toBe("p0");
    expect(result.hits.map((h) => h.meta.label)).not.toContain("p2");
    // p1 was found by BM25 alone (no exact phrase), p0 by both
    expect(result.hits.find((h) => h.meta.label === "p1")?.ranks.exact).toBeUndefined();
    expect(result.hits.find((h) => h.meta.label === "p1")?.ranks.lexical).toBeDefined();
    expect(result.hits[0]?.ranks.exact).toBe(1);
  });

  it("[F-SEARCH-03] prefers the rarer word and the shorter passage", () => {
    // "zebra" is in one passage, "the" in all: the rare word decides
    const index = indexOf(["the cat and the dog", "the zebra", "the cat sat on the long mat near the door of the house"]);
    expect(labels(index, "the zebra")[0]).toBe("p1");
    // Same word, different lengths: the shorter passage scores higher (length normalisation)
    const lengths = indexOf(["cat", "cat and many other unrelated words filling the passage up"]);
    expect(labels(lengths, "cat")).toEqual(["p0", "p1"]);
  });

  it("[F-SEARCH-03] shares document statistics across segments and orders equal scores by id", () => {
    const index = new HybridIndex<Meta>();
    // The same text in two documents scores the same; the segment id then decides
    index.add("b", { text: "quarterly budget review", meta: { doc: "b", label: "b0" } });
    index.add("a", { text: "quarterly budget review", meta: { doc: "a", label: "a0" } });
    const hits = index.search(parseSearchQuery("budget")).hits;
    expect(hits.map((h) => h.id)).toEqual(["a#0", "b#0"]);
    // Equal BM25 scores still get consecutive ranks in each signal, so the fused scores differ only by that one rank
    expect(hits.map((h) => h.ranks.lexical)).toEqual([1, 2]);
  });

  it("[F-SEARCH-03] forgets a removed segment: passages, vocabulary and statistics", () => {
    const index = new HybridIndex<Meta>();
    index.add("a", { text: "renewal notice", meta: { doc: "a", label: "a0" } });
    index.add("b", { text: "renewal terms", meta: { doc: "b", label: "b0" } });
    expect(index.vocabularyOf().get("renewal")).toBe(2);
    index.removeSegment("b");
    // Only the other segment answers now, and the document frequency dropped with the segment
    expect(labels(index, "renewal")).toEqual(["a0"]);
    expect(index.vocabularyOf().get("renewal")).toBe(1);
    expect(index.size).toBe(1);
    index.removeSegment("a");
    expect(index.size).toBe(0);
    expect(index.vocabularySize).toBe(0);
    // Removing something that is not there is harmless; searching an empty index finds nothing
    index.removeSegment("zzz");
    expect(labels(index, "renewal")).toEqual([]);
  });

  it("[F-SEARCH-03] matches without regard to case or accents, and CJK by character pairs", () => {
    const index = indexOf(["Un café très agréable", "今日は東京タワーへ行った", "GX-1234 fixed in a3f9c21d"]);
    expect(labels(index, "CAFE")).toEqual(["p0"]);
    expect(labels(index, "agreable")).toEqual(["p0"]);
    // A two-character CJK query and a bigram from the middle of a word both find it
    expect(labels(index, "東京")).toEqual(["p1"]);
    expect(labels(index, "京タ")).toEqual(["p1"]);
    // Identifiers: the compound, a part of it, and an abbreviated hash
    expect(labels(index, "GX-1234")).toEqual(["p2"]);
    expect(labels(index, "1234")).toEqual(["p2"]);
    expect(labels(index, "a3f9c21d")).toEqual(["p2"]);
  });

  it("[F-SEARCH-03] counts a title three times as much as the same words in the body", () => {
    const index = new HybridIndex<Meta>();
    // Same word, once in a title and once in a body of the same length: the title wins
    index.add("a", { text: "zoom controls explained here", meta: { doc: "a", label: "body" } });
    index.add("a", { text: "controls explained here", title: "zoom", meta: { doc: "a", label: "title" } });
    expect(labels(index, "zoom")[0]).toBe("title");
  });
});

describe("hybrid index: approximate signal (typos and prefixes)", () => {
  const corpus = ["the renewal notice period", "annual license invoice", "ticket 1234 closed", "banks and bunks"];

  it("[F-SEARCH-04] finds a passage through a typo although no exact word matches (a one-signal hit still ranks)", () => {
    const index = indexOf(corpus);
    const hit = index.search(parseSearchQuery("renewl")).hits[0];
    // Only the approximate signal found it
    expect(hit?.meta.label).toBe("p0");
    expect(hit?.ranks).toEqual({ approximate: 1 });
    expect(labels(index, "invoise")).toEqual(["p1"]);
    // A swap of neighbouring letters is one edit
    expect(labels(index, "licesne")).toEqual(["p1"]);
  });

  it("[F-SEARCH-04] expands the word being typed to longer words, and stops when the word is finished", () => {
    const index = indexOf(corpus);
    // "renew" is two edits from "renewal" (too many for a 5-letter word), so only prefix matching finds it
    expect(labels(index, "renew")).toEqual(["p0"]);
    expect(index.search(parseSearchQuery("renew")).hits[0]?.ranks.approximate).toBe(1);
    // A trailing space says the word is finished: no prefix, no match
    expect(labels(index, "renew ")).toEqual([]);
  });

  it("[F-SEARCH-04] never fuzzes identifiers or numbers", () => {
    const index = indexOf(corpus);
    // 1235 is one digit away from 1234 but must not match; 1234 does
    expect(labels(index, "1235")).toEqual([]);
    expect(labels(index, "1234")).toEqual(["p2"]);
    // Three-letter words are exact too: "ban" is a prefix only while typing
    expect(labels(index, "ban ")).toEqual([]);
  });

  it("[F-SEARCH-04] reports the near words that matched, for highlighting", () => {
    const index = indexOf(corpus);
    const result = index.search(parseSearchQuery("renewl"));
    // The query's own term and the word it matched are both worth emphasising
    expect(result.highlight.has("renewl")).toBe(true);
    expect(result.highlight.has("renewal")).toBe(true);
    // A near word that is in no returned passage is not offered
    expect(result.highlight.has("license")).toBe(false);
  });

  it("[F-SEARCH-04] does not repeat the exact terms, so it adds recall instead of duplicating lexical", () => {
    const index = indexOf(corpus);
    // "notice" is an exact word: lexical and exact find it, approximate has nothing to add
    const ranks = index.search(parseSearchQuery("notice ")).hits[0]?.ranks;
    expect(ranks?.approximate).toBeUndefined();
    expect(ranks?.lexical).toBe(1);
  });
});

describe("hybrid index: exact signal, filters, exclusions and paging", () => {
  it("[F-SEARCH-08] gives the exact signal to passages that contain the words together, as whole words", () => {
    const index = indexOf(["retry logic with exponential backoff", "logic for the retry path, with logic", "retrying logic"]);
    const hits = index.search(parseSearchQuery("retry logic")).hits;
    // Only the first holds "retry logic" as a phrase; "retrying" is not "retry"
    expect(hits.find((h) => h.meta.label === "p0")?.ranks.exact).toBe(1);
    expect(hits.find((h) => h.meta.label === "p1")?.ranks.exact).toBeUndefined();
    expect(hits[0]?.meta.label).toBe("p0");
    // Punctuation between the words does not break the phrase
    expect(indexOf(["Retry, logic!"]).search(parseSearchQuery("retry logic")).hits[0]?.ranks.exact).toBe(1);
  });

  it("[F-SEARCH-08] applies the filter inside every signal, so a page is full instead of short", () => {
    const index = new HybridIndex<Meta>();
    // Document A has 40 strong matches, document B has 12 weaker ones
    for (let i = 0; i < 40; i++) index.add("A", { text: `invoice total invoice total number ${i}`, meta: { doc: "A", label: `a${i}` } });
    for (let i = 0; i < 12; i++) index.add("B", { text: `invoice summary ${i}`, meta: { doc: "B", label: `b${i}` } });
    const query = parseSearchQuery("invoice total ");
    const inside = index.search(query, { accept: (m) => m.doc === "B", candidateLimit: 20, limit: 10 });
    // Filtered inside: ten results, all from B
    expect(inside.hits).toHaveLength(10);
    expect(inside.hits.every((h) => h.meta.doc === "B")).toBe(true);
    // Filtered after fusion (the pitfall): the pool of 20 is all A, so almost nothing is left
    const after = index.search(query, { candidateLimit: 20, limit: 100 }).hits.filter((h) => h.meta.doc === "B");
    expect(after.length).toBeLessThan(10);
  });

  it("[F-SEARCH-08] applies an exclusion to every signal, including the typo one", () => {
    const index = indexOf(["invoice draft copy", "invoice final copy", "invoice drafts archive"]);
    // "draft" is a whole word: "drafts" is another word and stays
    expect(labels(index, "invoice -draft ").sort()).toEqual(["p1", "p2"]);
    // The typo query reaches p0 through the approximate signal; the exclusion must remove it there too
    expect(labels(index, "invoise -draft ").sort()).toEqual(["p1", "p2"]);
    // An excluded phrase
    expect(labels(indexOf(["dry run of the plan", "dry paint, run later"]), 'plan dry -"dry run"')).toEqual(["p1"]);
  });

  it("[F-SEARCH-08] requires quoted phrases in every signal", () => {
    const index = indexOf(["the notice period is long", "notice of the long period", "period then notice"]);
    // Only the passage with the words adjacent and in order survives
    expect(labels(index, '"notice period"')).toEqual(["p0"]);
    // Free words alongside a phrase narrow nothing further: the phrase is the requirement
    expect(labels(index, '"notice period" long')).toEqual(["p0"]);
    // Two phrases are both required
    expect(labels(indexOf(["red apple and green pear", "red apple only"]), '"red apple" "green pear"')).toEqual(["p0"]);
  });

  it("[F-SEARCH-08] returns nothing for an exclusion-only or empty query instead of everything", () => {
    // Scenario: nothing can be matched positively, so nothing is returned (the filter is not inverted)
    const index = indexOf(["draft one", "final one"]);
    expect(index.search(parseSearchQuery("-draft"))).toEqual({ hits: [], total: 0, offset: 0, highlight: new Set(), typed: new Set() });
    expect(labels(index, "")).toEqual([]);
    expect(labels(index, "   ")).toEqual([]);
  });

  it("[F-SEARCH-08] keeps one fixed candidate pool: pages never reorder, never grow, and a page past the pool is an error", () => {
    const texts = Array.from({ length: 30 }, (_, i) => `alpha beta number ${i}`);
    const index = indexOf(texts);
    const query = parseSearchQuery("alpha ");
    // 30 passages match but each signal contributes only 10 candidates: the pool is those 10
    const whole = index.search(query, { candidateLimit: 10, limit: 10 });
    expect(whole.total).toBe(10);
    const pages = [0, 4, 8].map((offset) => index.search(query, { candidateLimit: 10, limit: 4, offset }));
    // The pages are consecutive slices of the same ordering, and the pool size does not change with the offset
    expect(pages.flatMap((p) => p.hits.map((h) => h.id))).toEqual(whole.hits.map((h) => h.id));
    expect(pages.map((p) => p.total)).toEqual([10, 10, 10]);
    // Beyond the pool is an error that says "raise the candidate limit", not an empty page
    expect(() => index.search(query, { candidateLimit: 10, offset: 10 })).toThrow(ValidationError);
    // Raising the pool exposes the rest
    expect(index.search(query, { candidateLimit: 50, limit: 5 }).total).toBe(30);
    // An absurd pool size is capped, not honoured
    expect(index.search(query, { candidateLimit: 1e9, limit: 1 }).total).toBe(30);
  });

  it("[F-SEARCH-08] orders equal scores by id and gives the same answer every time", () => {
    // Identical passages cannot be told apart by score: the id decides, and it decides the same way twice
    const index = indexOf(Array.from({ length: 12 }, () => "same words here"));
    const first = JSON.stringify(index.search(parseSearchQuery("same words")));
    const second = JSON.stringify(index.search(parseSearchQuery("same words")));
    expect(first).toBe(second);
    const ids = index.search(parseSearchQuery("same words"), { limit: 12 }).hits.map((h) => h.id);
    // Natural order: a#2 before a#10, so equal passages of a document keep their reading order
    expect(ids).toEqual(Array.from({ length: 12 }, (_, i) => `a#${i}`));
  });

  it("[F-SEARCH-08] stops when the caller cancels", () => {
    // Scenario: the caller gave up before the query ran
    const index = indexOf(["alpha", "beta"]);
    const controller = new AbortController();
    controller.abort();
    expect(() => index.search(parseSearchQuery("alpha"), { signal: controller.signal })).toThrow(CancelledError);
  });

  it("[F-SEARCH-08] selects the best items with a bounded heap, ties by id", () => {
    // 1000 items with repeated scores: the heap keeps the 5 best, best first, equal scores by id
    const items: Array<[string, number]> = Array.from({ length: 1000 }, (_, i) => [`id${String(i).padStart(4, "0")}`, i % 7]);
    const top = selectTop(items, 5, (s) => s);
    // Score 6 appears for i = 6, 13, 20, ...: the five smallest ids among them
    expect(top).toEqual(["id0006", "id0013", "id0020", "id0027", "id0034"]);
    expect(selectTop([], 5, (s: string) => s)).toEqual([]);
    expect(selectTop([["a", 1]], 5, (s: string) => s)).toEqual(["a"]);
  });
});

describe("hybrid index: suggestions", () => {
  it("[F-SEARCH-10] suggests the vocabulary word nearest to an unknown query word", () => {
    const index = indexOf(["the renewal notice period", "the notice board"]);
    expect(index.suggest("renewl")).toEqual(["renewal"]);
    // A known word needs no help
    expect(index.suggest("notice")).toEqual([]);
    // One unknown word among known ones is replaced in place
    expect(index.suggest("renewl period")).toEqual(["renewal period"]);
    // Several unknown words are corrected together into one suggestion
    expect(index.suggest("renewl nottice")).toEqual(["renewal notice"]);
  });

  it("[F-SEARCH-10] offers several alternatives, the more common word first, and none for what is not correctable", () => {
    const index = indexOf(["banks open", "banks close", "bunks beds"]);
    // "bonks" is one edit from both: the word in more passages comes first
    expect(index.suggest("bonks")).toEqual(["banks", "bunks"]);
    // Operators, quoted parts, identifiers and far-off words are left alone
    expect(index.suggest("-draft")).toEqual([]);
    expect(index.suggest('"bonks"')).toEqual([]);
    expect(index.suggest("xyzzyqq")).toEqual([]);
    expect(index.suggest("")).toEqual([]);
  });

  it("[F-SEARCH-10] uses only one document's vocabulary when asked", () => {
    const index = new HybridIndex<Meta>();
    index.add("a", { text: "renewal notice", meta: { doc: "a", label: "a0" } });
    index.add("b", { text: "payment terms", meta: { doc: "b", label: "b0" } });
    // Scenario: two documents, only one of which has a word near the typo
    // Document b has no word near "renewl": nothing to suggest there, though the index as a whole has one
    expect(index.suggest("renewl", "b")).toEqual([]);
    expect(index.suggest("renewl", "a")).toEqual(["renewal"]);
    expect(index.suggest("renewl")).toEqual(["renewal"]);
    expect(index.vocabularyOf("missing").size).toBe(0);
  });
});

describe("ranking the app's own lists", () => {
  const commands: Array<RankableEntry<string>> = [
    { id: "open", title: "Open file…", keywords: "load document browse", value: "open" },
    { id: "close-tab", title: "Close tab", keywords: "quit", value: "close-tab" },
    { id: "zoom-in", title: "Zoom in", keywords: "magnify bigger", value: "zoom-in" },
    { id: "zoom-out", title: "Zoom out", keywords: "smaller", value: "zoom-out" },
    { id: "goto", title: "Go to page", keywords: "jump navigate", value: "goto" },
    { id: "page-setup", title: "Page setup", keywords: "zoom", value: "page-setup" },
  ];
  const ids = (query: string, options?: Parameters<typeof rankEntries>[2]): string[] => rankEntries(query, commands, options).map((r) => r.id);

  it("[F-SEARCH-11] keeps the given order for a blank query and honours the limit", () => {
    expect(ids("")).toEqual(commands.map((c) => c.id));
    expect(ids("  ", { limit: 2 })).toEqual(["open", "close-tab"]);
    // Only operators say nothing either
    expect(ids("-zoom")).toEqual(commands.map((c) => c.id));
  });

  it("[F-SEARCH-11] matches titles, keywords, typos and the word being typed", () => {
    // Title words: both zoom commands lead (the shorter entry scores a little higher, so the order inside the pair is not fixed here)
    expect(ids("zoom").slice(0, 2).sort()).toEqual(["zoom-in", "zoom-out"]);
    // A typo of a four-letter word (three-letter words are matched exactly, to keep noise down)
    expect(ids("zoon").slice(0, 2).sort()).toEqual(["zoom-in", "zoom-out"]);
    // Keywords find what the title does not say
    expect(ids("jump")).toEqual(["goto"]);
    // The word being typed finds longer words; a finished word does not
    expect(ids("clo")).toEqual(["close-tab"]);
    expect(ids("clo", { prefix: false })).toEqual([]);
    // Nothing matches
    expect(ids("qqqqq")).toEqual([]);
  });

  it("[F-SEARCH-11] ranks a title match above a keyword match and supports exclusions", () => {
    // "zoom" is the title of two commands and only a keyword of "Page setup"
    expect(ids("zoom")[2]).toBe("page-setup");
    expect(ids("zoom -out ")).toEqual(["zoom-in", "page-setup"]);
  });

  it("[F-SEARCH-11] reports which signals found an entry and which title letters to emphasise", () => {
    const [first] = rankEntries("zoom", commands);
    expect(first?.titleMarks).toEqual([{ start: 0, end: 4 }]);
    expect(first && matchedSignals(Object.fromEntries(first.matchedBy.map((s) => [s, 1])))).toEqual(["exact", "lexical"]);
    // A typo is found only by the approximate signal and its mark covers the real word
    const typo = rankEntries("zoon", commands)[0];
    expect(typo?.matchedBy).toEqual(["approximate"]);
    expect(typo?.titleMarks).toEqual([{ start: 0, end: 4 }]);
  });

  const outline: OutlineItem[] = [
    { title: "Introduction", level: 1, target: { kind: "page", index: 0 }, children: [
      { title: "Background", level: 2, target: { kind: "page", index: 0 }, children: [] },
      { title: "Scope", level: 2, target: { kind: "page", index: 1 }, children: [] },
    ] },
    { title: "Methods", level: 1, target: { kind: "page", index: 2 }, children: [
      { title: "Interviews", level: 2, target: { kind: "page", index: 2 }, children: [] },
      { title: "Survey design", level: 2, target: { kind: "page", index: 3 }, children: [] },
    ] },
    { title: "Results", level: 1, target: { kind: "page", index: 4 }, children: [] },
  ];

  it("[F-SEARCH-11] filters an outline to the matching entries and their ancestors, in document order", () => {
    // The match keeps its parent for context and drops everything else
    const survey = filterOutline(outline, "survey");
    expect(survey.map((i) => i.title)).toEqual(["Methods"]);
    expect(survey[0]?.children.map((c) => c.title)).toEqual(["Survey design"]);
    // A parent that matches is kept without children that do not
    const intro = filterOutline(outline, "intro");
    expect(intro.map((i) => i.title)).toEqual(["Introduction"]);
    expect(intro[0]?.children).toEqual([]);
    // Typos and prefixes work like everywhere else; several matches stay in document order
    expect(filterOutline(outline, "resuts").map((i) => i.title)).toEqual(["Results"]);
    expect(filterOutline(outline, "me").map((i) => i.title)).toEqual(["Methods"]);
    expect(filterOutline(outline, "design results").map((i) => i.title)).toEqual(["Methods", "Results"]);
    // Blank returns the outline itself; nothing matching returns nothing
    expect(filterOutline(outline, "  ")).toBe(outline);
    expect(filterOutline(outline, "zzzzzz")).toEqual([]);
  });
});

describe("search quality on the labelled set", () => {
  // The fixture's passages in three documents, indexed once; a query returns passage labels
  const index = new HybridIndex<{ readonly label: string }>();
  for (const p of PASSAGES) index.add(p.doc, { text: p.text, meta: { label: p.label } });
  const run = (weights: HybridSearchOptions<{ label: string }>["weights"]) => (query: string): readonly string[] =>
    index.search(parseSearchQuery(query), { weights, limit: 10, candidateLimit: 100 }).hits.map((h) => h.meta.label);
  const set = QUERIES.map((q) => ({ query: q.query, relevant: new Set(q.relevant) }));

  it("[F-SEARCH-09] hybrid wins or ties every single signal on Recall@10, MRR and nDCG@10", () => {
    // Each configuration silences the other signals by giving them weight zero
    const hybrid = evaluate(set, run(undefined));
    const exact = evaluate(set, run({ lexical: 0, approximate: 0 }));
    const lexical = evaluate(set, run({ exact: 0, approximate: 0 }));
    const approximate = evaluate(set, run({ exact: 0, lexical: 0 }));
    // The gate of the research (§8): a signal that beats the hybrid is a pipeline bug
    for (const alone of [exact, lexical, approximate]) {
      expect(hybrid.recallAt10).toBeGreaterThanOrEqual(alone.recallAt10 - 1e-9);
      expect(hybrid.mrr).toBeGreaterThanOrEqual(alone.mrr - 1e-9);
      expect(hybrid.ndcgAt10).toBeGreaterThanOrEqual(alone.ndcgAt10 - 1e-9);
    }
    // And the hybrid is good in absolute terms on this set
    expect(hybrid.recallAt10).toBeGreaterThanOrEqual(0.95);
    expect(hybrid.mrr).toBeGreaterThanOrEqual(0.85);
  });

  it("[F-SEARCH-09] the signals complement each other: typos and word forms need the approximate one", () => {
    const lexical = run({ exact: 0, approximate: 0 });
    const hybrid = run(undefined);
    // Lexical alone cannot answer a misspelling; the hybrid can
    expect(lexical("utilties")).toEqual([]);
    expect(hybrid("utilties")[0]).toBe("c7");
    expect(hybrid("maintanence request")[0]).toBe("c6");
    // A partial word ("sublet" for "subletting") and a spelling variant
    expect(hybrid("sublet")[0]).toBe("c8");
    expect(hybrid("licence renewal december")[0]).toBe("b8");
    // An identifier still needs the exact one
    expect(hybrid("INV-20944")[0]).toBe("b6");
    // A quoted phrase is a requirement
    expect(hybrid('"written notice"')).toEqual(["c1"]);
  });
});
