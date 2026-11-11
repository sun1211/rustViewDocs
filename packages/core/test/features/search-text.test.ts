import { describe, expect, it } from "vitest";
import type { TextRun } from "../../src/domain/models.js";
import { SEARCH_SIGNALS } from "../../src/domain/search.js";
import {
  CELL_SEPARATOR, MAX_CHUNK_CHARS, assemblePageLines, buildSnippet, cellAtOffset, cleanText, countPhrase, editDistance, evaluate, foldText,
  fuseRanks, highlightRanges, matchedSignals, maxEditsFor, mergeRanges, ndcgAtK, packText, parseSearchQuery, phraseText, recallAtK, reciprocalRank, rowChunks, slideChunks,
  termsOf, tokenize, MAX_QUERY_TERMS,
} from "../../src/features/search/index.js";

/** A text run on a baseline; characters are not measured here, so the edges are empty. */
function run(text: string, x: number, y: number, w = 30, h = 10, extra: Partial<TextRun> = {}): TextRun {
  return { rect: { x, y, w, h }, text, edgesPt: [], ...extra };
}

describe("search tokenizer and folding", () => {
  it("[F-SEARCH-01] folds case, accents and compatibility forms into one spelling", () => {
    // The same word typed three ways is one term; ß and İ do not decompose, so they are mapped by hand
    expect(foldText("Café")).toBe("cafe");
    expect(foldText("STRASSE")).toBe(foldText("Straße"));
    expect(foldText("İstanbul")).toBe("istanbul");
    // Full-width Latin letters are the ASCII letters (common in CJK documents)
    expect(foldText("ＡＢＣ１２３")).toBe("abc123");
    // CJK keeps its characters (marks are not stripped from kana or Hangul)
    expect(foldText("한국어")).toBe("한국어");
    expect(foldText("ガ")).toBe("ガ");
  });

  it("[F-SEARCH-01] keeps compounds and adds their parts: camelCase, snake_case, file names, issue keys", () => {
    // The compound is searchable as typed and so are its parts; the compound comes first
    expect(termsOf("retryPolicy")).toEqual(["retrypolicy", "retry", "policy"]);
    expect(termsOf("HTTPServer")).toEqual(["httpserver", "http", "server"]);
    expect(termsOf("max_retry_count")).toEqual(["max_retry_count", "max", "retry", "count"]);
    expect(termsOf("GX-1234")).toEqual(["gx-1234", "gx", "1234"]);
    expect(termsOf("src/app/main.ts")).toEqual(["src/app/main.ts", "src", "app", "main", "ts"]);
    // A lone letter between joiners is noise ("e" of "e.g."), a lone digit is a number and stays
    expect(termsOf("e.g")).toEqual(["e.g"]);
    expect(termsOf("don't")).toEqual(["don't", "don"]);
    // No stemming and no stop words: every word is a term
    expect(termsOf("the Renewals")).toEqual(["the", "renewals"]);
  });

  it("[F-SEARCH-01] keeps hash-like runs whole so abbreviated SHAs match", () => {
    // A seven-or-more digit hex run must not be cut at digit/letter changes
    expect(termsOf("fixed in a3f9c21d today")).toEqual(["fixed", "in", "a3f9c21d", "today"]);
    // Short hex-looking words are ordinary words
    expect(termsOf("face")).toEqual(["face"]);
  });

  it("[F-SEARCH-01] indexes CJK as unigrams and bigrams and splits mixed scripts", () => {
    // Every character and every neighbouring pair is a term, so "東京" and "京" both find "東京タワー"
    expect(termsOf("東京")).toEqual(["東", "東京", "京"]);
    expect(termsOf("東京タワー")).toContain("京タ");
    // A word that mixes Latin and CJK is two words to search
    expect(termsOf("abc東京")).toEqual(["abc", "東", "東京", "京"]);
  });

  it("[F-SEARCH-01] reports offsets in the original text so highlights land on what the user sees", () => {
    const text = "Fix retryPolicy now";
    const tokens = tokenize(text);
    // The part "retry" of "retryPolicy" points at its own letters, not at the whole compound
    const retry = tokens.find((t) => t.term === "retry");
    expect(text.slice(retry?.start, retry?.end)).toBe("retry");
    // Accents are folded in the term but the range covers the original letters
    const cafe = tokenize("un Café ici").find((t) => t.term === "cafe");
    expect("un Café ici".slice(cafe?.start, cafe?.end)).toBe("Café");
  });

  it("[F-SEARCH-01] stops at the token cap on hostile input", () => {
    // A million-word text never produces more tokens than the cap (and returns quickly)
    const hostile = "a1 ".repeat(150_000);
    expect(tokenize(hostile).length).toBeLessThanOrEqual(100_000);
  });

  it("[F-SEARCH-01] phrase keys ignore punctuation and respect word boundaries", () => {
    // Punctuation and spacing differences do not change a phrase
    expect(phraseText("Renewal,  Notice!")).toBe("renewal notice");
    expect(phraseText("GX-1234")).toBe("gx 1234");
    // A phrase counts only as whole words
    const text = phraseText("The renewal notice and a renewal notice period; renewals notice");
    expect(countPhrase(text, "renewal notice")).toBe(2);
    expect(countPhrase(text, "renew")).toBe(0);
    // An empty phrase never matches
    expect(countPhrase(text, "")).toBe(0);
    // Next to CJK there are no spaces, so the boundary rule does not apply
    expect(countPhrase(phraseText("東京タワーは高い"), "タワー")).toBe(1);
  });
});

describe("search query parser", () => {
  it("[F-SEARCH-02] ORs free words and keeps the whole text as one exact phrase", () => {
    const q = parseSearchQuery("renewal  notice");
    // Terms feed BM25; the phrase feeds the exact signal
    expect(q.terms).toEqual(["renewal", "notice"]);
    expect(q.freePhrase?.key).toBe("renewal notice");
    expect(q.hasPositive).toBe(true);
    expect(q.raw).toBe("renewal notice");
  });

  it("[F-SEARCH-02] requires quoted phrases and excludes -words and -\"phrases\"", () => {
    const q = parseSearchQuery('"written notice" period -draft -"dry run"');
    // A quoted phrase is required; its words are scored too
    expect(q.phrases.map((p) => p.key)).toEqual(["written notice"]);
    expect(q.terms).toEqual(["written", "notice", "period"]);
    expect(q.freePhrase?.key).toBe("period");
    // Exclusions are phrases (one word is a one-word phrase)
    expect(q.excludes.map((p) => p.key)).toEqual(["draft", "dry run"]);
  });

  it("[F-SEARCH-02] treats an exclusion-only query as nothing to match, never as 'everything else'", () => {
    const q = parseSearchQuery("-draft -wip");
    expect(q.hasPositive).toBe(false);
    expect(q.excludes).toHaveLength(2);
    // An empty and a blank query are also empty
    expect(parseSearchQuery("").hasPositive).toBe(false);
    expect(parseSearchQuery("   ").hasPositive).toBe(false);
  });

  it("[F-SEARCH-02] reads in:, kind:, page: and sheet: filters, with aliases and quoted values", () => {
    // Scenario: every filter key at once, one with a quoted value and two kind aliases
    const q = parseSearchQuery('budget in:"Q3 plan" kind:xlsx kind:deck page:2-5 sheet:Totals');
    // Folded values, kinds through their aliases, the page range inclusive
    expect(q.filters.docs).toEqual(["q3 plan"]);
    expect(q.filters.kinds).toEqual(["sheet", "slides"]);
    expect(q.filters.pages).toEqual({ from: 2, to: 5 });
    expect(q.filters.sheets).toEqual(["totals"]);
    expect(q.terms).toEqual(["budget"]);
    expect(parseSearchQuery("page:7").filters.pages).toEqual({ from: 7, to: 7 });
  });

  it("[F-SEARCH-02] reports what it could not understand instead of silently matching everything", () => {
    const q = parseSearchQuery("budget kind:spreadsheetish page:0 page:5-2 -kind:word");
    // Unknown kind, page zero, a backwards range and a negated filter are all listed
    expect(q.ignored).toEqual(["kind:spreadsheetish", "page:0", "page:5-2", "-kind:word"]);
    expect(q.filters.kinds).toEqual([]);
    expect(q.filters.pages).toBeUndefined();
  });

  it("[F-SEARCH-02] leaves URLs and other colon words as ordinary text", () => {
    const q = parseSearchQuery("see https://example.com/a");
    // "https:" is not a filter key, so the whole word stays text
    expect(q.terms).toContain("example.com/a");
    expect(q.ignored).toEqual([]);
  });

  it("[F-SEARCH-02] caps terms, phrases, exclusions and length, and says so", () => {
    // 60 short distinct words fit in the length cap but exceed the term cap: only the cap is kept and the query is marked truncated
    const many = parseSearchQuery(Array.from({ length: 60 }, (_, i) => `w${String(i).padStart(2, "0")}`).join(" "));
    expect(many.terms.length).toBe(MAX_QUERY_TERMS);
    expect(many.truncated).toBe(true);
    // A very long query is cut to the shared length cap
    const long = parseSearchQuery("x".repeat(1000));
    expect(long.raw.length).toBeLessThanOrEqual(256);
    expect(long.truncated).toBe(true);
    // Too many exclusions
    const excluded = parseSearchQuery(`a ${Array.from({ length: 40 }, (_, i) => `-x${i}`).join(" ")}`);
    expect(excluded.excludes.length).toBe(16);
    expect(excluded.truncated).toBe(true);
  });

  it("[F-SEARCH-02] marks the last word as being typed only while the user is still typing it", () => {
    // No trailing space: the last free word may be a prefix
    expect(parseSearchQuery("retry pol").prefixTerms).toEqual(["pol"]);
    // A trailing space finishes the word
    expect(parseSearchQuery("retry pol ").prefixTerms).toEqual([]);
    // After an exclusion or a quoted phrase the user is not typing a free word
    expect(parseSearchQuery("retry -dra").prefixTerms).toEqual([]);
    expect(parseSearchQuery('"exact phrase"').prefixTerms).toEqual([]);
  });

  it("[F-SEARCH-02] never throws on garbage", () => {
    // Unbalanced quotes, lone operators and symbols parse to something (possibly nothing)
    for (const garbage of ['"""', "--", "::", "-", '"unterminated words', "kind:", ":::kind:word", "\u0000\u0001", "💥💥"]) {
      expect(() => parseSearchQuery(garbage)).not.toThrow();
    }
    // An unterminated quote still yields its words
    expect(parseSearchQuery('"unterminated words').terms).toEqual(["unterminated", "words"]);
  });
});

describe("search fuzzy primitives", () => {
  it("[F-SEARCH-04] allows more edits for longer words and none for identifiers or CJK", () => {
    // Short words get no edits, mid-length one, long two
    expect(maxEditsFor("cat")).toBe(0);
    expect(maxEditsFor("bank")).toBe(1);
    expect(maxEditsFor("renewal")).toBe(2);
    // Identifiers and numbers must match exactly
    expect(maxEditsFor("1234")).toBe(0);
    expect(maxEditsFor("gx-1234")).toBe(0);
    expect(maxEditsFor("report_v2")).toBe(0);
    expect(maxEditsFor("東京")).toBe(0);
  });

  it("[F-SEARCH-04] measures edit distance with swaps and stops early past the bound", () => {
    expect(editDistance("renewl", "renewal", 2)).toBe(1);
    // A swap of neighbours is one edit
    expect(editDistance("teh", "the", 1)).toBe(1);
    expect(editDistance("kitten", "sitting", 3)).toBe(3);
    expect(editDistance("same", "same", 0)).toBe(0);
    // Past the bound the answer is bound + 1, whatever the real distance
    expect(editDistance("abcdef", "uvwxyz", 2)).toBe(3);
    expect(editDistance("a", "abcdefgh", 2)).toBe(3);
  });
});

describe("search fusion", () => {
  it("[F-SEARCH-05] sums weight / (k + rank) and lets a passage found by one signal still rank", () => {
    const fused = fuseRanks([
      { name: "lexical", weight: 1, ranked: ["a", "b"] },
      { name: "exact", weight: 1, ranked: ["b"] },
    ]);
    // b: exact rank 1 + lexical rank 2; a: lexical rank 1 only. b wins, a is still present (union)
    expect(fused.map((f) => f.id)).toEqual(["b", "a"]);
    expect(fused[0]?.score).toBeCloseTo(1 / 61 + 1 / 62, 12);
    expect(fused[0]?.ranks).toEqual({ lexical: 2, exact: 1 });
    expect(fused[1]?.score).toBeCloseTo(1 / 61, 12);
    // A passage only the second signal found is in the result
    expect(fuseRanks([{ name: "lexical", weight: 1, ranked: [] }, { name: "approximate", weight: 1, ranked: ["z"] }]).map((f) => f.id)).toEqual(["z"]);
  });

  it("[F-SEARCH-05] breaks ties by id whatever the order of the signals", () => {
    // Both ids score 1/61; id order decides, and swapping the signals does not change it
    const one = fuseRanks([{ name: "lexical", weight: 1, ranked: ["y"] }, { name: "exact", weight: 1, ranked: ["x"] }]);
    const two = fuseRanks([{ name: "exact", weight: 1, ranked: ["x"] }, { name: "lexical", weight: 1, ranked: ["y"] }]);
    expect(one.map((f) => f.id)).toEqual(["x", "y"]);
    expect(two.map((f) => f.id)).toEqual(["x", "y"]);
  });

  it("[F-SEARCH-05] applies weights, ignores zero weights and keeps the best rank of a repeated id", () => {
    // A heavier signal's first place beats a lighter signal's first place
    const weighted = fuseRanks([{ name: "lexical", weight: 1, ranked: ["a"] }, { name: "exact", weight: 3, ranked: ["b"] }]);
    expect(weighted.map((f) => f.id)).toEqual(["b", "a"]);
    // Weight 0 casts no vote (the id does not even appear)
    expect(fuseRanks([{ name: "lexical", weight: 0, ranked: ["a"] }])).toEqual([]);
    // A repeated id inside one list counts once, at its first position
    const repeated = fuseRanks([{ name: "lexical", weight: 1, ranked: ["a", "b", "a"] }]);
    expect(repeated.find((f) => f.id === "a")?.ranks.lexical).toBe(1);
    expect(repeated.find((f) => f.id === "a")?.score).toBeCloseTo(1 / 61 + 1 / 63, 12);
    // The badge order is fixed
    expect(matchedSignals({ approximate: 4, exact: 1 })).toEqual(["exact", "approximate"]);
    expect([...SEARCH_SIGNALS]).toEqual(["exact", "lexical", "approximate"]);
  });
});

describe("search chunking", () => {
  it("[F-SEARCH-06] joins runs on one baseline into lines and starts a new line on a new baseline", () => {
    const lines = assemblePageLines([
      run("Hello", 0, 0),
      // 5 pt gap is wider than 15 % of the height: a word break
      run("world", 35, 0),
      run("Next", 0, 14),
      // No gap: one word split across two runs (a font change inside a word)
      run("Hel", 0, 28, 20),
      run("lo", 20, 28, 10),
    ]);
    expect(lines).toEqual(["Hello world", "Next", "Hello"]);
  });

  it("[F-SEARCH-06] starts a new line when text jumps back to the left, and keeps turned text apart", () => {
    // The second run starts far left of where the first ended: a new column, not the same line
    const columns = assemblePageLines([run("left column", 0, 0, 100), run("right column", 200, 0, 100), run("again left", 0, 0, 100)]);
    expect(columns).toEqual(["left column right column", "again left"]);
    // Turned text is always its own line
    const turned = assemblePageLines([run("normal", 0, 0), run("sideways", 40, 0, 30, 10, { turn: { deg: 90, cx: 0, cy: 0 } })]);
    expect(turned).toEqual(["normal", "sideways"]);
    // No runs, no lines; whitespace-only runs vanish
    expect(assemblePageLines([])).toEqual([]);
    expect(assemblePageLines([run("   ", 0, 0)])).toEqual([]);
  });

  it("[F-SEARCH-06] cleans control characters and packs lines up to the passage size", () => {
    expect(cleanText("a\u0000b\t c   d")).toBe("a b c d");
    // Short lines are joined; a full passage starts the next one
    const lines = Array.from({ length: 30 }, (_, i) => `line number ${i} with some words in it`);
    const packed = packText(lines);
    expect(packed.length).toBeGreaterThan(1);
    expect(packed.every((p) => p.length <= MAX_CHUNK_CHARS)).toBe(true);
    // Nothing is lost: all the words are still there
    expect(packed.join(" ")).toContain("line number 29 with some words in it");
  });

  it("[F-SEARCH-06] splits a very long line at spaces and never inside a surrogate pair", () => {
    const words = Array.from({ length: 400 }, (_, i) => `word${i}`).join(" ");
    const pieces = packText([words], 100);
    expect(pieces.every((p) => p.length <= 100)).toBe(true);
    // Rejoined, the text is intact
    expect(pieces.join(" ")).toBe(words);
    // An unbroken run of astral characters is cut on code point boundaries
    const emoji = "😀".repeat(200);
    for (const piece of packText([emoji], 51)) expect(Array.from(piece).join("")).toBe(piece);
    expect(packText([emoji], 51).join("")).toBe(emoji);
  });

  it("[F-SEARCH-06] makes slide passages: title with body, notes and comments apart", () => {
    const chunks = slideChunks({ title: "Roadmap", lines: ["Launch in March", "Hire five engineers"], notes: "Say thanks\nAsk for questions", comments: ["Check the date"] });
    // The title leads the body passage
    expect(chunks[0]).toEqual({ text: "Roadmap Launch in March Hire five engineers", part: "body" });
    expect(chunks.filter((c) => c.part === "notes").map((c) => c.text)).toEqual(["Say thanks Ask for questions"]);
    expect(chunks.filter((c) => c.part === "comment").map((c) => c.text)).toEqual(["Check the date"]);
    // An empty slide has no passages
    expect(slideChunks({ title: undefined, lines: [], notes: undefined, comments: [] })).toEqual([]);
  });

  it("[F-SEARCH-06] makes row passages that remember where each cell starts", () => {
    const [chunk] = rowChunks([{ col: 3, text: "third" }, { col: 0, text: "first" }, { col: 1, text: "  " }, { col: 2, text: "second" }]);
    // Cells are ordered by column, blanks dropped, separated by the shared separator
    expect(chunk?.text).toBe(["first", "second", "third"].join(CELL_SEPARATOR));
    expect(chunk?.col).toBe(0);
    expect(chunk?.cells).toEqual([{ col: 0, start: 0 }, { col: 2, start: 5 + CELL_SEPARATOR.length }, { col: 3, start: 5 + CELL_SEPARATOR.length + 6 + CELL_SEPARATOR.length }]);
    // An offset inside "second" belongs to column 2
    expect(chunk && cellAtOffset(chunk, chunk.text.indexOf("second") + 2)).toBe(2);
  });

  it("[F-SEARCH-06] splits a very wide row and a very long cell into several passages", () => {
    // 40 cells of 30 characters do not fit in one passage
    const wide = rowChunks(Array.from({ length: 40 }, (_, c) => ({ col: c, text: `${"x".repeat(26)}${String(c).padStart(4, "0")}` })), 200);
    expect(wide.length).toBeGreaterThan(5);
    expect(wide.every((w) => w.text.length <= 200)).toBe(true);
    // The first cell of each passage is where a hit on it would land
    expect(wide[1]?.col).toBe(wide[1]?.cells[0]?.col);
    // One cell of 5,000 characters becomes several passages of that same column
    const long = rowChunks([{ col: 4, text: "word ".repeat(1000) }], 300);
    expect(long.length).toBeGreaterThan(10);
    expect(long.every((l) => l.col === 4 && l.text.length <= 300)).toBe(true);
    expect(rowChunks([])).toEqual([]);
  });
});

describe("search snippets", () => {
  it("[F-SEARCH-07] shows short text whole and long text around the densest matches, with clipped marks", () => {
    expect(buildSnippet("short text", [{ start: 0, end: 5 }])).toEqual({ text: "short text", marks: [{ start: 0, end: 5 }], cutBefore: false, cutAfter: false });
    // 400 characters with the matches near the end: the excerpt starts before them, not at the beginning
    const text = `${"filler ".repeat(40)}the renewal notice is here ${"tail ".repeat(20)}`;
    const at = text.indexOf("renewal");
    const snip = buildSnippet(text, [{ start: at, end: at + 7 }, { start: at + 8, end: at + 14 }], 100);
    expect(snip.cutBefore).toBe(true);
    expect(snip.cutAfter).toBe(true);
    expect(snip.text.length).toBeLessThanOrEqual(100);
    // The marks are in the excerpt's own coordinates and still spell the matched words (a space keeps them apart)
    expect(snip.marks.map((m) => snip.text.slice(m.start, m.end))).toEqual(["renewal", "notice"]);
  });

  it("[F-SEARCH-07] starts at the head when nothing matched and prefers the window with the most marks", () => {
    // Scenario: no marks at all, then one early mark against a dense group of three later
    const text = `${"alpha ".repeat(60)}`;
    expect(buildSnippet(text, [], 80).text.startsWith("alpha")).toBe(true);
    expect(buildSnippet(text, [], 80).cutBefore).toBe(false);
    // One isolated match early, three close together late: the dense window wins
    const body = `needle ${"pad ".repeat(80)}needle needle needle ${"pad ".repeat(10)}`;
    const second = body.indexOf("needle needle");
    const marks = [{ start: 0, end: 6 }, { start: second, end: second + 6 }, { start: second + 7, end: second + 13 }, { start: second + 14, end: second + 20 }];
    const snip = buildSnippet(body, marks, 120);
    expect(snip.marks.length).toBe(3);
  });

  it("[F-SEARCH-07] carries ranges, never HTML: markup in the document stays inert text", () => {
    const hostile = "<img src=x onerror=alert(1)> renewal <script>boom()</script>";
    const snip = buildSnippet(hostile, highlightRanges(hostile, new Set(["renewal"])), 200);
    // The text is exactly the document's text (the UI escapes it when rendering); marks are plain numbers
    expect(snip.text).toBe(hostile);
    expect(snip.marks).toEqual([{ start: hostile.indexOf("renewal"), end: hostile.indexOf("renewal") + 7 }]);
    expect(typeof snip.marks[0]?.start).toBe("number");
  });

  it("[F-SEARCH-07] marks the specific word for an expanded term, and the whole compound for a typed one", () => {
    const text = "Open Lease.docx now";
    // The user typed "leas": the compound "lease.docx" matched only as a near word, so "Lease" is marked, not the file name
    const near = new Set(["leas", "lease", "lease.docx"]);
    expect(highlightRanges(text, near, new Set(["leas"])).map((r) => text.slice(r.start, r.end))).toEqual(["Lease"]);
    // The user typed the whole name: the compound stays whole
    const whole = new Set(["lease.docx", "lease", "docx"]);
    expect(highlightRanges(text, whole, whole).map((r) => text.slice(r.start, r.end))).toEqual(["Lease.docx"]);
  });

  it("[F-SEARCH-07] highlights by term, including parts of compounds, and merges touching ranges", () => {
    const text = "The retryPolicy sets retry limits";
    const ranges = highlightRanges(text, new Set(["retry"]));
    // Both the part of "retryPolicy" and the word "retry" are marked
    expect(ranges.map((r) => text.slice(r.start, r.end))).toEqual(["retry", "retry"]);
    // CJK bigrams that overlap become one mark
    const cjk = "今日は東京タワーへ";
    expect(highlightRanges(cjk, new Set(["東京", "京タ"])).map((r) => cjk.slice(r.start, r.end))).toEqual(["東京タ"]);
    // Ranges are sorted, merged when overlapping or touching, and empty ones dropped
    expect(mergeRanges([{ start: 5, end: 8 }, { start: 0, end: 3 }, { start: 3, end: 4 }, { start: 7, end: 10 }, { start: 12, end: 12 }])).toEqual([{ start: 0, end: 4 }, { start: 5, end: 10 }]);
  });
});

describe("search metrics", () => {
  it("[F-SEARCH-09] computes Recall@k, reciprocal rank and nDCG@k with binary relevance", () => {
    const relevant = new Set(["a", "c"]);
    expect(recallAtK(["a", "b", "c"], relevant, 2)).toBe(0.5);
    expect(recallAtK(["a", "b", "c"], relevant, 3)).toBe(1);
    expect(reciprocalRank(["b", "a"], relevant)).toBe(0.5);
    expect(reciprocalRank(["x", "y"], relevant)).toBe(0);
    // nDCG: results [a, b, c] gain at positions 1 and 3; the ideal has both first
    const dcg = 1 + 1 / Math.log2(4);
    const ideal = 1 + 1 / Math.log2(3);
    expect(ndcgAtK(["a", "b", "c"], relevant, 10)).toBeCloseTo(dcg / ideal, 12);
    expect(ndcgAtK(["a", "c"], relevant, 10)).toBe(1);
    // Nothing relevant: nothing was missed
    expect(recallAtK(["a"], new Set(), 5)).toBe(1);
    expect(ndcgAtK(["a"], new Set(), 5)).toBe(1);
  });

  it("[F-SEARCH-09] averages the metrics over a labelled set", () => {
    const set = [{ query: "one", relevant: new Set(["a"]) }, { query: "two", relevant: new Set(["b"]) }];
    // First query is answered at rank 1, the second at rank 2
    const summary = evaluate(set, (q) => (q === "one" ? ["a"] : ["x", "b"]));
    expect(summary.mrr).toBeCloseTo(0.75, 12);
    expect(summary.recallAt10).toBe(1);
    expect(evaluate([], () => [])).toEqual({ recallAt10: 0, mrr: 0, ndcgAt10: 0 });
  });
});
