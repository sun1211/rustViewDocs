import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { CancelledError, NotFoundError, ValidationError } from "../../src/errors/index.js";
import { searchLimitsFor } from "../../src/formats/limits.js";
import type { SearchLimits } from "../../src/domain/search.js";
import type { EngineDocument } from "../../src/interfaces/document-engine.js";
import type { Clock, LogEntry } from "../../src/interfaces/platform.js";
import { createLog } from "../../src/log/log.js";
import { HybridSearchService } from "../../src/services/hybrid-search-service.js";
import { IndexingService, type IndexEvent, type IndexableDocument } from "../../src/services/indexing-service.js";
import { createViewer } from "../../src/services/create-viewer.js";
import type { ViewerService } from "../../src/services/viewer-service.js";
import { SearchSession, isAtOrAfter } from "../../src/features/search/index.js";
import type { FindHit } from "../../src/domain/models.js";
import {
  FakeClipboard, FakeClock, FakeDocumentEngine, FakeLinkLauncher, MemoryFileSource, MemoryKeyValueStore, TEST_LIMITS, fakeSheet, fakeWord, scriptedSheet, scriptedSlides, scriptedWord,
} from "../../src/testing/fakes.js";

// Minimal packages so format detection routes each file to its kind
const docx = zipSync({ "word/document.xml": strToU8("<w:document/>") });
const xlsx = zipSync({ "xl/workbook.xml": strToU8("<workbook/>") });
const pptx = zipSync({ "ppt/presentation.xml": strToU8("<p:presentation/>") });

/** A clock that moves forward by `step` ms on every read, so indexing sees time pass without real waiting. */
function steppingClock(step: number): Clock {
  let t = 0;
  return { now: () => { t += step; return t; } };
}

/** An indexing service over `limits` with a recording of its events and a counting no-op yield. */
function indexer(overrides: Partial<SearchLimits> = {}, clock: Clock = new FakeClock(), yieldToHost: () => Promise<void> = async () => undefined) {
  // The desktop limits with the test's overrides; the service and the query side share them
  const limits = { ...searchLimitsFor("desktop"), ...overrides };
  const indexing = new IndexingService({ limits, openLimits: TEST_LIMITS, clock, yieldToHost });
  const events: IndexEvent[] = [];
  indexing.onChange((e) => events.push(e));
  return { indexing, events, search: new HybridSearchService(indexing, limits) };
}

/** An indexable document around a handle. */
function doc(id: string, name: string, handle: EngineDocument, revision = 0): IndexableDocument {
  return { id, name, kind: handle.kind, revision, handle };
}

describe("IndexingService", () => {
  it("[F-SEARCH-12] indexes pages: runs become lines become passages, with their page", async () => {
    const { indexing, search } = indexer();
    const handle = scriptedWord([["Welcome to the contract", "The tenant shall give sixty days written notice"], ["Rent is due monthly"], []]);
    await indexing.ensure(doc("d1", "lease.docx", handle));
    // One passage per non-empty page; the empty page adds none; progress counts every page
    expect(indexing.coverage()).toEqual([{ docId: "d1", name: "lease.docx", state: "ready", done: 3, total: 3, chunks: 2, truncated: false }]);
    const res = search.search({ query: "written notice", scope: { kind: "all" } });
    // The hit knows its document and page; the snippet's marks spell the matched words; both exact and lexical found it
    expect(res.hits[0]).toMatchObject({ docId: "d1", docName: "lease.docx", docKind: "word", location: { kind: "page", index: 0 }, part: "body" });
    expect(res.hits[0]?.snippet.marks.map((m) => res.hits[0]?.snippet.text.slice(m.start, m.end))).toEqual(["written", "notice"]);
    expect(res.hits[0]?.matchedBy).toEqual(["exact", "lexical"]);
    expect(res.pending).toBe(0);
  });

  it("[F-SEARCH-12] indexes slides: title with body, notes and comments, hidden slides included, no repeated title", async () => {
    const { indexing, search } = indexer();
    const handle = scriptedSlides([
      { title: "Roadmap", lines: ["Roadmap", "Launch in March"], notes: "Remember the demo" },
      { title: "Hidden plan", hidden: true, lines: ["Secret budget"], comments: ["Check numbers"] },
    ]);
    await indexing.ensure(doc("d1", "roadmap.pptx", handle));
    // Slide 0: body + notes; slide 1: body + comment. The title line of the body is not counted twice
    expect(indexing.coverage()[0]?.chunks).toBe(4);
    expect(search.search({ query: "roadmap", scope: { kind: "all" } }).hits[0]?.snippet.text).toBe("Roadmap Launch in March");
    // Notes and comments are found and labelled, on the slide they belong to
    expect(search.search({ query: "demo", scope: { kind: "all" } }).hits[0]).toMatchObject({ part: "notes", location: { kind: "slide", index: 0 }, title: "Roadmap" });
    expect(search.search({ query: "check numbers", scope: { kind: "all" } }).hits[0]).toMatchObject({ part: "comment", location: { kind: "slide", index: 1 } });
    // A hidden slide is searchable (like the find)
    expect(search.search({ query: "secret budget", scope: { kind: "all" } }).hits[0]?.location).toEqual({ kind: "slide", index: 1 });
  });

  it("[F-SEARCH-12] indexes visible sheets by row and lands a hit on the cell that matched", async () => {
    const { indexing, search } = indexer();
    const handle = scriptedSheet([
      { name: "Budget", rows: [["Item", "Q1", "Q2"], ["Marketing", "48,200", "3,100"], ["Travel", "7,950", ""], ["Hidden row", "1", "2"]], hiddenRows: [3] },
      { name: "Archive", visibility: "hidden", rows: [["old data"]] },
    ]);
    await indexing.ensure(doc("d1", "budget.xlsx", handle));
    // The sheet name, three visible rows; the hidden row and the hidden sheet are not indexed; progress counts rows
    expect(indexing.coverage()[0]).toMatchObject({ state: "ready", chunks: 4, total: 4, done: 4 });
    const where = (query: string): unknown => search.search({ query, scope: { kind: "all" } }).hits[0]?.location;
    expect(where("marketing")).toEqual({ kind: "cell", sheet: 0, row: 1, col: 0 });
    // The row passage holds several cells: the hit is the cell whose text matched, not the row's first cell
    expect(where("48,200")).toEqual({ kind: "cell", sheet: 0, row: 1, col: 1 });
    expect(where("Q2")).toEqual({ kind: "cell", sheet: 0, row: 0, col: 2 });
    // The sheet's own name is searchable and lands on its first cell
    expect(where("budget")).toEqual({ kind: "cell", sheet: 0, row: 0, col: 0 });
    // Hidden rows and sheets have nothing to land on
    expect(search.search({ query: "hidden", scope: { kind: "all" } }).hits).toEqual([]);
    expect(search.search({ query: "old data", scope: { kind: "all" } }).hits).toEqual([]);
  });

  it("[F-SEARCH-12] works in slices, reports its states in order, and yields between slices", async () => {
    // Each clock read costs 5 ms and a slice is 12 ms: indexing must hand control back every few pages
    let yields = 0;
    const { indexing, events } = indexer({ sliceMillis: 12 }, steppingClock(5), async () => { yields += 1; });
    const handle = scriptedWord(Array.from({ length: 40 }, (_, i) => [`page ${i} of the long contract`]));
    const done = indexing.ensure(doc("d1", "long.docx", handle));
    // Before the work starts, the document is known and not yet read
    expect(indexing.pending()).toBe(1);
    await done;
    expect(yields).toBeGreaterThan(5);
    expect(events.map((e) => e.state)).toEqual(["pending", "indexing", "ready"]);
    expect(indexing.pending()).toBe(0);
    expect(indexing.coverage()[0]?.done).toBe(40);
  });

  it("[F-PERF-17] a host that makes indexing wait between slices changes the time it takes and nothing else", async () => {
    // The same document indexed by an idle host and by a host that is busy for a while before each slice may go on
    const pages = Array.from({ length: 30 }, (_, i) => [`page ${i} says the tenant shall give notice`, `clause ${i} about rent`]);
    const idle = indexer({ sliceMillis: 8 }, steppingClock(5));
    let waits = 0;
    const busy = indexer({ sliceMillis: 8 }, steppingClock(5), async () => { waits += 1; await new Promise((r) => setTimeout(r, 1)); });
    await idle.indexing.ensure(doc("d1", "lease.docx", scriptedWord(pages)));
    await busy.indexing.ensure(doc("d1", "lease.docx", scriptedWord(pages)));
    // The busy host really did make it wait, between many slices
    expect(waits).toBeGreaterThan(5);
    // The index is the same: coverage, size and the answer to a query
    expect(busy.indexing.coverage()).toEqual(idle.indexing.coverage());
    expect(busy.indexing.index.size).toBe(idle.indexing.index.size);
    const query = { query: "tenant notice", scope: { kind: "all" } } as const;
    expect(busy.search.search(query).hits.map((h) => [h.docId, h.location, h.snippet.text])).toEqual(idle.search.search(query).hits.map((h) => [h.docId, h.location, h.snippet.text]));
  });

  it("[F-SEARCH-12] stops reading and keeps nothing when the document is dropped while it waits for its turn", async () => {
    // Drop the document at the second yield: the run must notice before it adds more
    let textRunCalls = 0;
    let yields = 0;
    const holder: { indexing?: IndexingService } = {};
    const handle = { ...scriptedWord(Array.from({ length: 30 }, () => ["words on a page"])), textRuns: () => { textRunCalls += 1; return [{ rect: { x: 0, y: 0, w: 10, h: 10 }, text: "words on a page", edgesPt: [] }]; } };
    const made = indexer({ sliceMillis: 1 }, steppingClock(5), async () => { yields += 1; if (yields === 2) holder.indexing?.drop("d1"); });
    holder.indexing = made.indexing;
    await made.indexing.ensure(doc("d1", "a.docx", handle));
    // Reading stopped early, nothing remains, and the last event is the drop, never "ready"
    expect(textRunCalls).toBeLessThan(30);
    expect(made.indexing.index.size).toBe(0);
    expect(made.indexing.coverage()).toEqual([]);
    expect(made.events.at(-1)).toEqual({ docId: "d1", state: "dropped" });
    expect(made.events.map((e) => e.state)).not.toContain("ready");
  });

  it("[F-SEARCH-12] keeps what it has and says truncated when a limit is reached", async () => {
    const pages = Array.from({ length: 6 }, (_, i) => [`passage number ${i}`]);
    // Too many passages
    const chunks = indexer({ maxChunksPerDocument: 2 });
    await chunks.indexing.ensure(doc("d1", "a.docx", scriptedWord(pages)));
    expect(chunks.indexing.coverage()[0]).toMatchObject({ state: "ready", chunks: 2, truncated: true });
    // Too much text
    const chars = indexer({ maxCharsPerDocument: 40 });
    await chars.indexing.ensure(doc("d1", "a.docx", scriptedWord(pages)));
    expect(chars.indexing.coverage()[0]?.truncated).toBe(true);
    expect(chars.indexing.coverage()[0]?.chunks).toBeLessThan(6);
    // Too slow: the clock jumps past the budget after the first page
    const slow = indexer({ maxIndexMillis: 100 }, steppingClock(80));
    await slow.indexing.ensure(doc("d1", "a.docx", scriptedWord(pages)));
    expect(slow.indexing.coverage()[0]).toMatchObject({ state: "ready", truncated: true });
    expect(slow.indexing.coverage()[0]?.done).toBeLessThan(6);
  });

  it("[F-SEARCH-12] skips a page the engine cannot read, and fails only when nothing could be read", async () => {
    // Page 1 throws: the other pages stay searchable
    const good = scriptedWord([["alpha page"], ["beta page"], ["gamma page"]]);
    const flaky = { ...good, textRuns: (p: number) => { if (p === 1) throw new Error("damaged content stream"); return good.textRuns(p); } };
    const first = indexer();
    await first.indexing.ensure(doc("d1", "a.docx", flaky));
    expect(first.indexing.coverage()[0]).toMatchObject({ state: "ready", chunks: 2 });
    expect(first.search.search({ query: "gamma", scope: { kind: "all" } }).hits).toHaveLength(1);
    // Every page throws: the document is marked failed, other documents are unaffected, and the log carries no text
    const logged: LogEntry[] = [];
    const log = createLog([{ write: (e) => { logged.push(e); } }], "test");
    const limits = searchLimitsFor("desktop");
    const indexing = new IndexingService({ limits, openLimits: TEST_LIMITS, clock: new FakeClock(), yieldToHost: async () => undefined, log });
    await indexing.ensure(doc("d1", "secret-name.docx", { ...good, textRuns: () => { throw new Error("secret text in message"); } }));
    await indexing.ensure(doc("d2", "ok.docx", good));
    expect(indexing.coverage().map((c) => [c.docId, c.state])).toEqual([["d1", "failed"], ["d2", "ready"]]);
    // A whole-run failure (not a per-page one) is the only thing logged, and never with document text or names
    expect(JSON.stringify(logged)).not.toContain("secret");
  });

  it("[F-SEARCH-12] shares one run per revision and replaces the old text when the revision changes", async () => {
    let calls = 0;
    const text = { value: "old wording" };
    const handle = { ...scriptedWord([["x"]]), textRuns: () => { calls += 1; return [{ rect: { x: 0, y: 0, w: 10, h: 10 }, text: text.value, edgesPt: [] }]; } };
    const { indexing, search } = indexer();
    // The same revision twice is one run (and the very same promise)
    const first = indexing.ensure(doc("d1", "a.docx", handle, 0));
    expect(indexing.ensure(doc("d1", "a.docx", handle, 0))).toBe(first);
    await first;
    await indexing.ensure(doc("d1", "a.docx", handle, 0));
    expect(calls).toBe(1);
    expect(search.search({ query: "old wording", scope: { kind: "all" } }).hits).toHaveLength(1);
    // A new revision reads again: the old passages are gone, the new ones found
    text.value = "new wording";
    await indexing.ensure(doc("d1", "a.docx", handle, 1));
    expect(calls).toBe(2);
    expect(search.search({ query: "old", scope: { kind: "all" } }).hits).toEqual([]);
    expect(search.search({ query: "new wording", scope: { kind: "all" } }).hits).toHaveLength(1);
  });
});

describe("HybridSearchService", () => {
  /** Two indexed documents: a lease (word) and a budget (sheet), both mentioning invoices. */
  async function two(limits: Partial<SearchLimits> = {}) {
    // A word document and a sheet that both mention invoices, fully indexed
    const made = indexer(limits);
    await made.indexing.ensure(doc("d1", "Lease.docx", scriptedWord([["The invoice is due monthly"], ["Late invoice fee applies"]])));
    await made.indexing.ensure(doc("d2", "budget.xlsx", scriptedSheet([{ name: "Totals", rows: [["Invoice", "12,480"], ["Travel", "950"]] }])));
    return made;
  }

  it("[F-SEARCH-13] searches every document, or one, and filters by name, kind, page and sheet inside the signals", async () => {
    const { search } = await two();
    const docs = (query: string, scope: { kind: "all" } | { kind: "document"; docId: string } = { kind: "all" }): string[] =>
      [...new Set(search.search({ query, scope }).hits.map((h) => h.docId))].sort();
    expect(docs("invoice")).toEqual(["d1", "d2"]);
    expect(docs("invoice", { kind: "document", docId: "d2" })).toEqual(["d2"]);
    // Filters written in the query narrow the same way
    expect(docs("invoice in:lease")).toEqual(["d1"]);
    expect(docs("invoice kind:xlsx")).toEqual(["d2"]);
    expect(docs("invoice sheet:totals")).toEqual(["d2"]);
    // A page filter keeps only passages that have a page (the sheet has none)
    const page2 = search.search({ query: "invoice page:2", scope: { kind: "all" } });
    expect(page2.hits.map((h) => h.location)).toEqual([{ kind: "page", index: 1 }]);
    // Accents and case in the document name do not matter
    expect(docs("invoice in:LEASE")).toEqual(["d1"]);
  });

  it("[F-SEARCH-13] clamps what a request asks for and passes on what it could not understand", async () => {
    const { search } = await two({ maxPageSize: 2 });
    // A page size above the platform limit is cut to it
    const big = search.search({ query: "invoice", scope: { kind: "all" }, limit: 500 });
    expect(big.hits).toHaveLength(2);
    expect(big.total).toBeGreaterThanOrEqual(3);
    // An offset past the pool is an error, not an empty page
    expect(() => search.search({ query: "invoice", scope: { kind: "all" }, offset: 500 })).toThrow(ValidationError);
    // Unknown filter values come back as a hint; an over-long query says it was cut
    const hint = search.search({ query: "invoice kind:nonsense", scope: { kind: "all" } });
    expect(hint.ignored).toEqual(["kind:nonsense"]);
    expect(search.search({ query: "x".repeat(400), scope: { kind: "all" } }).truncatedQuery).toBe(true);
    // Non-finite numbers cannot widen anything
    expect(search.search({ query: "invoice", scope: { kind: "all" }, limit: Number.NaN }).hits).toHaveLength(1);
  });

  it("[F-SEARCH-13] answers while indexing is unfinished, and says how far it has come", async () => {
    // A gate holds the indexer after its first slice
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const made = indexer({ sliceMillis: 1 }, steppingClock(5), () => gate);
    const done = made.indexing.ensure(doc("d1", "long.docx", scriptedWord(Array.from({ length: 10 }, (_, i) => [`page ${i} marker${i}`]))));
    // Let the run reach its first yield
    await Promise.resolve();
    await Promise.resolve();
    const partial = made.search.search({ query: "marker0", scope: { kind: "all" } });
    // The first page is searchable already; the response says one document is still being read
    expect(partial.hits).toHaveLength(1);
    expect(partial.pending).toBe(1);
    expect(partial.coverage[0]).toMatchObject({ state: "indexing" });
    expect(partial.coverage[0]?.done).toBeLessThan(10);
    release();
    await done;
    expect(made.search.search({ query: "marker9", scope: { kind: "all" } })).toMatchObject({ pending: 0 });
  });

  it("[F-SEARCH-13] stops for a cancelled request and suggests spellings from one document's words", async () => {
    const { search } = await two();
    const controller = new AbortController();
    controller.abort();
    expect(() => search.search({ query: "invoice", scope: { kind: "all" } }, controller.signal)).toThrow(CancelledError);
    // Suggestions come from the named document only
    expect(search.suggest("d1", "invoise")).toEqual(["invoice"]);
    expect(search.suggest("d2", "monthy")).toEqual([]);
  });
});

describe("ViewerApi search", () => {
  /** A viewer over scripted documents: each file name picks its handle. */
  async function setup(extra: Partial<Parameters<typeof createViewer>[0]> = {}) {
    // The engine fake builds a scripted handle from the file name; the word handle counts its text reads
    const files = new MemoryFileSource();
    const textRuns = { calls: 0 };
    const make = (name: string): EngineDocument => {
      // Sheets and slides are scripted; anything else is a two-page word document
      if (name.endsWith(".xlsx")) return scriptedSheet([{ name: "Totals", rows: [["Invoice", "12,480"]] }]);
      if (name.endsWith(".pptx")) return scriptedSlides([{ title: "Plan", lines: ["Invoice review"] }]);
      const word = scriptedWord([["The invoice is due monthly"], ["Late fee"]]);
      return { ...word, textRuns: (p: number) => { textRuns.calls += 1; return word.textRuns(p); } };
    };
    let n = 0;
    const viewer = await createViewer({
      engine: new FakeDocumentEngine((req) => make(req.name)), files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(),
      launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: { "open.word": "full" }, fontPack: [], newId: () => `d${++n}`,
      yieldToHost: async () => undefined, ...extra,
    });
    return { viewer, textRuns, word: files.add("w", "lease.docx", docx), sheet: files.add("s", "budget.xlsx", xlsx), slides: files.add("p", "deck.pptx", pptx), files };
  }

  /** Waits until no document is being indexed. */
  async function settled(viewer: ViewerService): Promise<void> {
    // Poll the snapshot (a few milliseconds at most with the no-op yield)
    for (let i = 0; i < 200; i++) {
      if ((await viewer.snapshot()).searchIndex.pending === 0) return;
      await new Promise((r) => setTimeout(r, 1));
    }
    throw new Error("indexing did not finish");
  }

  it("[F-SEARCH-14] starts quiet, indexes on first use and reports progress through the snapshot", async () => {
    const { viewer, word, sheet } = await setup();
    await viewer.openFiles([word, sheet]);
    // Nothing is read until search is used
    expect(await viewer.snapshot().then((s) => s.searchIndex)).toEqual({ pending: 0, revision: 0 });
    await viewer.prepareSearch();
    const during = await viewer.snapshot();
    expect(during.searchIndex.pending).toBeGreaterThan(0);
    await settled(viewer);
    // Done: nothing pending, and the revision moved so a UI that watches it asks again
    const after = await viewer.snapshot();
    expect(after.searchIndex.pending).toBe(0);
    expect(after.searchIndex.revision).toBeGreaterThan(0);
    expect(after.searchIndex.revision).toBeGreaterThanOrEqual(during.searchIndex.revision);
    const res = await viewer.searchAll({ query: "invoice", scope: { kind: "all" } });
    expect([...new Set(res.hits.map((h) => h.docName))].sort()).toEqual(["budget.xlsx", "lease.docx"]);
    expect(res.coverage.map((c) => c.state)).toEqual(["ready", "ready"]);
  });

  it("[F-SEARCH-14] drops a closed document's passages and indexes documents opened later by itself", async () => {
    const { viewer, word, sheet, slides } = await setup();
    await viewer.openFiles([word, sheet]);
    await viewer.prepareSearch();
    await settled(viewer);
    // Closing frees the document's passages
    await viewer.close("d1");
    const afterClose = await viewer.searchAll({ query: "invoice", scope: { kind: "all" } });
    expect(afterClose.hits.map((h) => h.docName)).toEqual(["budget.xlsx"]);
    // A document opened while search is in use is indexed without another request
    await viewer.openFiles([slides]);
    await settled(viewer);
    const afterOpen = await viewer.searchAll({ query: "invoice", scope: { kind: "all" } });
    expect([...new Set(afterOpen.hits.map((h) => h.docName))].sort()).toEqual(["budget.xlsx", "deck.pptx"]);
  });

  it("[F-SEARCH-14] reads a Word document again when its layout changes, and not before", async () => {
    const { viewer, word, textRuns } = await setup();
    await viewer.openFiles([word]);
    await viewer.prepareSearch();
    await settled(viewer);
    const afterFirst = textRuns.calls;
    expect(afterFirst).toBe(2);
    // Asking again reads nothing new
    await viewer.prepareSearch();
    await settled(viewer);
    expect(textRuns.calls).toBe(afterFirst);
    // A view change moves the pages: the old text is dropped and read again
    await viewer.setWordView("d1", { mode: "web" });
    await settled(viewer);
    expect(textRuns.calls).toBe(afterFirst * 2);
    expect((await viewer.searchAll({ query: "late fee", scope: { kind: "all" } })).hits[0]?.location).toEqual({ kind: "page", index: 1 });
  });

  it("[F-SEARCH-14] validates the scope, honours cancellation, suggests spellings and keeps queries out of the log", async () => {
    const logged: LogEntry[] = [];
    const log = createLog([{ write: (e) => { logged.push(e); } }], "test");
    const { viewer, word } = await setup({ log });
    await viewer.openFiles([word]);
    // A scope naming a document that is not open is a typed error; an open one works
    await expect(viewer.searchAll({ query: "invoice", scope: { kind: "document", docId: "nope" } })).rejects.toBeInstanceOf(NotFoundError);
    await viewer.searchAll({ query: "invoice", scope: { kind: "document", docId: "d1" } });
    await settled(viewer);
    // A cancelled request is a CancelledError
    const controller = new AbortController();
    controller.abort();
    await expect(viewer.searchAll({ query: "invoice", scope: { kind: "all" } }, controller.signal)).rejects.toBeInstanceOf(CancelledError);
    // Suggestions come from the document's own words; an unknown document is a typed error
    expect(await viewer.suggest("d1", "invoise")).toEqual(["invoice"]);
    await expect(viewer.suggest("nope", "x")).rejects.toBeInstanceOf(NotFoundError);
    // Neither the query nor the document's text reaches the log (convention §13)
    await viewer.searchAll({ query: "zzsecretquery invoice", scope: { kind: "all" } });
    expect(JSON.stringify(logged)).not.toContain("zzsecretquery");
    expect(JSON.stringify(logged)).not.toContain("monthly");
  });

  it("[F-SEARCH-14] leaves the existing in-document find untouched", async () => {
    // The plain fake word answers the engine find for "hello" with one hit
    // The hybrid surface is new: find, step and clear behave exactly as before
    const files = new MemoryFileSource();
    const viewer = await createViewer({
      engine: new FakeDocumentEngine(() => fakeWord()), files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(),
      launcher: new FakeLinkLauncher(), limits: TEST_LIMITS, platform: {}, fontPack: [], newId: () => "d1", yieldToHost: async () => undefined,
    });
    await viewer.openFiles([files.add("w", "a.docx", docx)]);
    const found = await viewer.search("d1", "hello", {});
    expect(found.hits).toHaveLength(1);
    expect((await viewer.searchStep("d1", "next")).position).toBe(0);
    await viewer.clearSearch("d1");
    expect((await viewer.searchStep("d1", "next")).total).toBe(0);
  });
});

describe("find anchor", () => {
  /** A viewer whose word find hits pages 0, 2 and 4 and whose sheet find hits three cells. */
  async function anchored() {
    const files = new MemoryFileSource();
    // Hits are scripted: the word find reports pages 0, 2 and 4, the sheet find three cells on two tabs
    const pagedHit = (index: number): FindHit => ({ kind: "paged", index, rect: { x: 0, y: 0, w: 10, h: 10 }, text: "term" });
    const cellHit = (sheet: number, row: number, col: number): FindHit => ({ kind: "cell", sheet, row, col, text: "term" });
    // The engine fake hands out a sheet or a word document by file name; ids are d1 (word) and d2 (sheet)
    let n = 0;
    const viewer = await createViewer({
      engine: new FakeDocumentEngine((req) => (req.name.endsWith(".xlsx")
        ? { ...fakeSheet(), find: async () => [cellHit(0, 1, 2), cellHit(0, 3, 0), cellHit(1, 0, 0)] }
        : { ...fakeWord(5), find: async () => [pagedHit(0), pagedHit(2), pagedHit(4)] })),
      files, store: new MemoryKeyValueStore(), clock: new FakeClock(), clipboard: new FakeClipboard(), launcher: new FakeLinkLauncher(), limits: TEST_LIMITS,
      platform: {}, fontPack: [], newId: () => `d${++n}`, yieldToHost: async () => undefined,
    });
    await viewer.openFiles([files.add("w", "a.docx", docx), files.add("s", "b.xlsx", xlsx)]);
    return viewer;
  }

  it("[F-SEARCH-16] starts stepping at the first hit on or after the anchor, and wraps like any find", async () => {
    const viewer = await anchored();
    // Anchor on page 3: pages 0 and 2 are before it, so the first step lands on page 4
    const outcome = await viewer.search("d1", "term", { anchor: { kind: "page", index: 3 } });
    expect(outcome.hits).toHaveLength(3);
    expect(outcome.position).toBe(-1);
    expect((await viewer.searchStep("d1", "next")).current).toMatchObject({ index: 4 });
    // Stepping on wraps to the first hit
    expect((await viewer.searchStep("d1", "next")).current).toMatchObject({ index: 0 });
    // An anchor on a page that has a hit starts at that hit; a slide anchor means the same as a page anchor
    await viewer.search("d1", "term", { anchor: { kind: "slide", index: 2 } });
    expect((await viewer.searchStep("d1", "next")).current).toMatchObject({ index: 2 });
    // An anchor after every hit changes nothing: the first step lands on the first hit
    await viewer.search("d1", "term", { anchor: { kind: "page", index: 9 } });
    expect((await viewer.searchStep("d1", "next")).current).toMatchObject({ index: 0 });
    // Without an anchor the find behaves as before
    await viewer.search("d1", "term", {});
    expect((await viewer.searchStep("d1", "next")).current).toMatchObject({ index: 0 });
  });

  it("[F-SEARCH-16] orders cell hits by sheet, row and column, and lets a cell anchor ignore paged hits", async () => {
    const viewer = await anchored();
    // Anchor on sheet 0, row 2, column 0: the hit at (0,1,2) is before it, (0,3,0) is the first at or after
    await viewer.search("d2", "term", { anchor: { kind: "cell", sheet: 0, row: 2, col: 0 } });
    expect((await viewer.searchStep("d2", "next")).current).toMatchObject({ sheet: 0, row: 3, col: 0 });
    // Same row, a later column is still "at or after"; an earlier column is not
    await viewer.search("d2", "term", { anchor: { kind: "cell", sheet: 0, row: 1, col: 2 } });
    expect((await viewer.searchStep("d2", "next")).current).toMatchObject({ row: 1, col: 2 });
    await viewer.search("d2", "term", { anchor: { kind: "cell", sheet: 0, row: 1, col: 3 } });
    expect((await viewer.searchStep("d2", "next")).current).toMatchObject({ row: 3, col: 0 });
    // The comparison itself, including paged hits against a cell anchor and cell hits against a page anchor
    const paged: FindHit = { kind: "paged", index: 1, rect: { x: 0, y: 0, w: 1, h: 1 }, text: "t" };
    const cell: FindHit = { kind: "cell", sheet: 1, row: 0, col: 0, text: "t" };
    expect(isAtOrAfter(paged, { kind: "cell", sheet: 0, row: 0, col: 0 })).toBe(true);
    expect(isAtOrAfter(cell, { kind: "page", index: 99 })).toBe(true);
    expect(isAtOrAfter(cell, { kind: "cell", sheet: 2, row: 0, col: 0 })).toBe(false);
  });

  it("[F-SEARCH-16] seeks inside a session without changing it when nothing qualifies", () => {
    const session = new SearchSession("q", [10, 20, 30]);
    // Seek to the first value above 15: the next step lands on 20
    session.seek((v) => v > 15);
    expect(session.next()).toBe(20);
    // Nothing above 99: the cursor stays where it was (here: on 20), so stepping continues from there
    session.seek((v) => v > 99);
    expect(session.next()).toBe(30);
    // Seeking to the very first hit means "before the first", so the next step is the first
    session.seek((v) => v >= 10);
    expect(session.next()).toBe(10);
  });
});
