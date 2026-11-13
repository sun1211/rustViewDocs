// Fakes for every interface (convention §12): used by core tests, UI development and E2E (VIEWDOCS_E2E_FAKE_ENGINE).

import type { Bitmap, DocumentInfo, EngineDetection, FindHit, FindOptions, FontFile, OpenLimits, TextRun } from "../domain/models.js";
import type { PdfView } from "../domain/pdf.js";
import type { CellView } from "../domain/sheet.js";
import type { ShowStartOptions, ShowStep, SlideInfo } from "../domain/slides.js";
import { NeedsPasswordError, NotFoundError, WrongPasswordError } from "../errors/index.js";
import { limitsFor } from "../formats/limits.js";
import { findInText } from "../features/search/query.js";
import { ENGINE_API_VERSION, type DocumentEngine, type EngineCapabilities, type EngineDocument, type EngineOpenRequest, type PdfHandle, type SheetHandle, type SlideShowController, type SlidesHandle, type VectorHandle, type WordHandle, type DesignHandle } from "../interfaces/document-engine.js";
import type { Clipboard, Clock, FileSource, KeyValueStore, LinkConfirmRequest, LinkLauncher, OpenedFile, PasswordRequest, SafeUrl, ViewInteraction, WarningsRequest, LargeFileRequest } from "../interfaces/platform.js";

/** Limits used by tests (desktop profile). */
export const TEST_LIMITS: OpenLimits = limitsFor("desktop");

/** A white bitmap of the requested size (tests only check sizes and identity). */
export function blankBitmap(w: number, h: number): Bitmap {
  const rgba = new Uint8Array(w * h * 4).fill(255);
  return { width: w, height: h, rgba };
}

/** In-memory read-only file source. */
export class MemoryFileSource implements FileSource {
  private readonly files = new Map<string, Uint8Array>();
  private readonly names = new Map<string, string>();
  private readonly watchers = new Map<string, Set<() => void>>();
  readonly reads: string[] = [];
  /** Adds a file and returns its OpenedFile descriptor. */
  add(id: string, name: string, bytes: Uint8Array): OpenedFile {
    this.files.set(id, bytes);
    this.names.set(id, name);
    return { id, name, size: bytes.length };
  }
  async pick(): Promise<readonly OpenedFile[] | undefined> { return undefined; }
  /** Starts watching a file; `touch(id)` simulates it changing on disk. */
  watch(file: OpenedFile, listener: () => void): () => void {
    // 1. Listeners of one file share a set, created on first use
    const set = this.watchers.get(file.id) ?? new Set<() => void>();
    set.add(listener);
    this.watchers.set(file.id, set);
    // 2. Stopping removes only this listener
    return () => { set.delete(listener); };
  }
  /** Simulates a change of the stored file on disk. */
  touch(id: string): void { for (const l of [...(this.watchers.get(id) ?? [])]) l(); }
  /** Current size of a stored file, like a real file source's stat. */
  async describe(id: string): Promise<OpenedFile> {
    const b = this.files.get(id);
    // A missing file is the typed "not found" a real file source reports (the path is never in the message)
    if (!b) throw new NotFoundError("file");
    return { id, name: this.names.get(id) ?? id, size: b.length };
  }
  async read(file: OpenedFile): Promise<Uint8Array> {
    // Record reads so tests can prove a size check happened before reading
    this.reads.push(file.id);
    const b = this.files.get(file.id);
    if (!b) throw new Error("no such file");
    return b;
  }
}

/** A clock tests can move forward. */
export class FakeClock implements Clock {
  constructor(private t = 1_000) {}
  now(): number { return this.t; }
  /** Moves time forward. */
  advance(ms: number): void { this.t += ms; }
}

/** Manual timers for tests: callbacks run when `runDue` is called. */
export class FakeScheduler {
  private seq = 0;
  private readonly timers = new Map<number, { readonly at: number; readonly fn: () => void }>();
  constructor(private readonly clock: FakeClock) {}
  setTimeout(fn: () => void, ms: number): unknown {
    const id = ++this.seq;
    this.timers.set(id, { at: this.clock.now() + ms, fn });
    return id;
  }
  clearTimeout(h: unknown): void { this.timers.delete(h as number); }
  /** Runs every timer whose time has come. */
  runDue(): void {
    for (const [id, t] of [...this.timers]) if (t.at <= this.clock.now()) { this.timers.delete(id); t.fn(); }
  }
  /** Pending timer count. */
  get pending(): number { return this.timers.size; }
}

/** In-memory key-value store. */
export class MemoryKeyValueStore implements KeyValueStore {
  readonly data = new Map<string, string>();
  get(k: string): string | undefined { return this.data.get(k); }
  set(k: string, v: string): void { this.data.set(k, v); }
  delete(k: string): void { this.data.delete(k); }
}

/** Records copied text. */
export class FakeClipboard implements Clipboard {
  text = "";
  async writeText(t: string): Promise<void> { this.text = t; }
}

/** Records opened URLs. */
export class FakeLinkLauncher implements LinkLauncher {
  readonly opened: SafeUrl[] = [];
  async open(url: SafeUrl): Promise<void> { this.opened.push(url); }
}

/** Scripted answers for the user-facing flows; records every request. */
export class ScriptedViewInteraction implements ViewInteraction {
  readonly passwordRequests: PasswordRequest[] = [];
  readonly linkRequests: LinkConfirmRequest[] = [];
  readonly warnings: WarningsRequest[] = [];
  readonly largeFiles: LargeFileRequest[] = [];
  constructor(private readonly script: { passwords?: (string | undefined)[]; confirmLinks?: boolean; confirmLarge?: boolean } = {}) {}
  async requestPassword(req: PasswordRequest): Promise<string | undefined> { this.passwordRequests.push(req); return this.script.passwords?.shift(); }
  async confirmExternalLink(req: LinkConfirmRequest): Promise<boolean> { this.linkRequests.push(req); return this.script.confirmLinks ?? false; }
  async showWarnings(req: WarningsRequest): Promise<void> { this.warnings.push(req); }
  async confirmLargeFile(req: LargeFileRequest): Promise<boolean> { this.largeFiles.push(req); return this.script.confirmLarge ?? false; }
}

/** Capabilities of the fake engine (everything on). */
export const FAKE_CAPABILITIES: EngineCapabilities = {
  word: { formats: ["docx", "doc", "rtf", "odt", "html", "md", "txt"], password: true, legacy: ["doc"], recalc: false },
  sheet: { formats: ["xlsx", "xlsb", "xls", "ods", "csv", "tsv"], password: true, legacy: ["xls"], recalc: true },
  slides: { formats: ["pptx"], password: false, legacy: [], recalc: false },
  pdf: { formats: ["pdf"], password: true, legacy: [], recalc: false },
  vector: { formats: ["vectorcraft", "drawcraft"], password: false, legacy: [], recalc: false },
  design: { formats: ["figcraft"], password: false, legacy: [], recalc: false },
};

/** A Word handle with `pages` blank letter pages and one heading. */
export function fakeWord(pages = 3, info: Partial<DocumentInfo> = {}): WordHandle {
  // Dispose calls are counted only to prove the handle was released
  let disposed = 0;
  return {
    // Fixed US Letter pages with blank bitmaps, one text run per page and one "hello" hit
    kind: "word", info: { kind: "word", sourceFormat: "docx", encrypted: false, ...info }, warnings: [], missingFonts: [],
    pageCount: pages,
    pageSize: () => ({ w: 612, h: 792 }),
    setView: () => undefined,
    render: async (req) => blankBitmap(Math.ceil(612 * req.scale), Math.ceil(792 * req.scale)),
    renderArea: async (req) => blankBitmap(Math.ceil(req.area.w * req.scale), Math.ceil(req.area.h * req.scale)),
    hitTest: () => undefined,
    selectionRects: () => [],
    // One run per page: "page N" with 7 px characters
    textRuns: (p) => [{ rect: { x: 72, y: 72, w: 42, h: 14 }, text: `page ${p}`, edgesPt: Array.from({ length: 7 }, (_, i) => 72 + i * 6) }],
    text: () => "hello world",
    find: async (q) => (q === "hello" ? [{ kind: "paged", index: 0, rect: { x: 72, y: 72, w: 30, h: 14 }, text: "hello" }] : []),
    outline: () => [{ title: "Intro", level: 1, target: { kind: "page", index: 0 }, children: [] }],
    links: () => [],
    dispose: () => { disposed++; void disposed; },
  };
}

/** A vector-art handle with `artboards` blank artboards (square 800 pt), the PDF fake's shape with its own kind and text. */
export function fakeVector(artboards = 2, views: PdfView[] = [], info: Partial<DocumentInfo> = {}): VectorHandle {
  return {
    // Square artboards with blank bitmaps, one text run per artboard, no links
    kind: "vector", info: { kind: "vector", sourceFormat: "vectorcraft", encrypted: false, ...info }, warnings: [], missingFonts: [],
    pageCount: artboards,
    pageSize: () => ({ w: 800, h: 800 }),
    // The engine's only view setting is the paper theme; every call is recorded for the test
    setView: (v) => { views.push(v); },
    render: async (req) => blankBitmap(Math.ceil(800 * req.scale), Math.ceil(800 * req.scale)),
    renderArea: async (req) => blankBitmap(Math.ceil(req.area.w * req.scale), Math.ceil(req.area.h * req.scale)),
    hitTest: () => undefined,
    selectionRects: (from, to) => [{ page: from.page, rect: { x: 40, y: 40, w: (to.offset - from.offset) * 6, h: 14 } }],
    textRuns: (p) => [{ rect: { x: 40, y: 40, w: 60, h: 14 }, text: `board ${p}`, edgesPt: Array.from({ length: 8 }, (_, i) => 40 + i * 6) }],
    text: (range) => (range ? `range ${range.from.offset}-${range.to.offset}` : "vector text"),
    // Only the query "board" has a hit (on the second artboard)
    find: async (q) => (q === "board" ? [{ kind: "paged", index: 1, rect: { x: 40, y: 40, w: 30, h: 14 }, text: "board" }] : []),
    outline: () => [{ title: "Artboard 1", level: 1, target: { kind: "page", index: 0 }, children: [] }, { title: "Artboard 2", level: 1, target: { kind: "page", index: 1 }, children: [] }],
    links: () => [],
    dispose: () => undefined,
  };
}

/** A design handle with `screens` blank 390 × 844 screens (a phone), the PDF fake's shape with its own kind and text. */
export function fakeDesign(screens = 2, views: PdfView[] = [], info: Partial<DocumentInfo> = {}): DesignHandle {
  return {
    // Phone-sized screens with blank bitmaps, one text run per screen, no links
    kind: "design", info: { kind: "design", sourceFormat: "figcraft", encrypted: false, ...info }, warnings: [], missingFonts: [],
    pageCount: screens,
    pageSize: () => ({ w: 390, h: 844 }),
    // The engine's only view setting is the paper theme; every call is recorded for the test
    setView: (v) => { views.push(v); },
    render: async (req) => blankBitmap(Math.ceil(390 * req.scale), Math.ceil(844 * req.scale)),
    renderArea: async (req) => blankBitmap(Math.ceil(req.area.w * req.scale), Math.ceil(req.area.h * req.scale)),
    hitTest: () => undefined,
    selectionRects: (from, to) => [{ page: from.page, rect: { x: 24, y: 40, w: (to.offset - from.offset) * 8, h: 18 } }],
    textRuns: (p) => [{ rect: { x: 24, y: 40, w: 80, h: 18 }, text: `screen ${p}`, edgesPt: Array.from({ length: 9 }, (_, i) => 24 + i * 8) }],
    text: (range) => (range ? `range ${range.from.offset}-${range.to.offset}` : "design text"),
    // Only the query "screen" has a hit (on the second screen)
    find: async (q) => (q === "screen" ? [{ kind: "paged", index: 1, rect: { x: 24, y: 40, w: 48, h: 18 }, text: "screen" }] : []),
    outline: () => [{ title: "Page 1", level: 1, target: { kind: "page", index: 0 }, children: [{ title: "Home", level: 2, target: { kind: "page", index: 0 }, children: [] }, { title: "Detail", level: 2, target: { kind: "page", index: 1 }, children: [] }] }],
    links: () => [],
    dispose: () => undefined,
  };
}

/** A PDF handle with `pages` blank pages; `views` records every `setView` call so tests can see what the engine was told. */
export function fakePdf(pages = 2, views: PdfView[] = [], info: Partial<DocumentInfo> = {}): PdfHandle {
  return {
    // A4 pages with blank bitmaps, one text run per page, and one link on the first page
    kind: "pdf", info: { kind: "pdf", sourceFormat: "pdf", encrypted: false, ...info }, warnings: [], missingFonts: [],
    pageCount: pages,
    pageSize: () => ({ w: 595, h: 842 }),
    // The engine's only view setting is the paper theme; every call is recorded for the test
    setView: (v) => { views.push(v); },
    render: async (req) => blankBitmap(Math.ceil(595 * req.scale), Math.ceil(842 * req.scale)),
    renderArea: async (req) => blankBitmap(Math.ceil(req.area.w * req.scale), Math.ceil(req.area.h * req.scale)),
    hitTest: () => undefined,
    selectionRects: (from, to) => [{ page: from.page, rect: { x: 72, y: 72, w: (to.offset - from.offset) * 6, h: 14 } }],
    textRuns: (p) => [{ rect: { x: 72, y: 72, w: 42, h: 14 }, text: `page ${p}`, edgesPt: Array.from({ length: 7 }, (_, i) => 72 + i * 6) }],
    text: (range) => (range ? `range ${range.from.offset}-${range.to.offset}` : "pdf text"),
    // Only the query "pdf" has a hit (on the second page)
    find: async (q) => (q === "pdf" ? [{ kind: "paged", index: 1, rect: { x: 72, y: 72, w: 20, h: 14 }, text: "pdf" }] : []),
    outline: () => [{ title: "Bookmark", level: 1, target: { kind: "page", index: 1 }, children: [] }],
    links: (p) => (p === 0 ? [{ rect: { x: 10, y: 10, w: 40, h: 12 }, target: { kind: "url", url: "https://example.org/" } }] : []),
    dispose: () => undefined,
  };
}

/** A show controller over slide infos (hidden slides skipped, click steps counted). */
export function fakeShow(infos: readonly SlideInfo[]): SlideShowController {
  let seq: number[] = [], pos = 0, click = 0, cur: ShowStep | undefined;
  // The current step reads the slide's click count from the infos
  const step = (): ShowStep => ({ slide: seq[pos] ?? 0, click, clicks: infos[seq[pos] ?? 0]?.clickSteps ?? 0, durationMs: 0 });
  return {
    start(o: ShowStartOptions = {}) {
      // Build the play order, then start at the first playable slide at or after `fromSlide`
      // Hidden slides are skipped unless asked for; start at the first slide at or after fromSlide
      seq = infos.map((_, i) => i).filter((i) => o.showHidden || !infos[i]?.hidden);
      pos = Math.max(0, seq.findIndex((s) => s >= (o.fromSlide ?? 0)));
      click = 0;
      return (cur = step());
    },
    get current() { return cur; },
    next() {
      const s = step();
      // Clicks on this slide first, then the next slide, then the end
      if (click < s.clicks) { click++; return (cur = step()); }
      if (pos + 1 >= seq.length) return (cur = undefined);
      pos++; click = 0;
      return (cur = step());
    },
    previous() {
      // Back one click, or to the previous slide's last click
      if (click > 0) { click--; return (cur = step()); }
      if (pos === 0) return cur;
      pos--; click = infos[seq[pos] ?? 0]?.clickSteps ?? 0;
      return (cur = step());
    },
    goto(slide: number) { pos = Math.max(0, seq.indexOf(slide)); click = 0; return (cur = step()); },
    frame: async (_t, scale) => blankBitmap(Math.ceil(720 * scale), Math.ceil(540 * scale)),
    customShows: () => [],
  };
}

/** A Slides handle with configurable hidden slides and click steps. */
export function fakeSlides(hidden: readonly number[] = [], clicks: Readonly<Record<number, number>> = {}, count = 4): SlidesHandle {
  // Titled slides with notes; the listed slides are hidden and clicks set per slide
  const infos: SlideInfo[] = Array.from({ length: count }, (_, i) => ({ title: `Slide ${i + 1}`, hidden: hidden.includes(i), clickSteps: clicks[i] ?? 0, comments: [], notes: `notes ${i + 1}` }));
  return {
    // 4:3 slides with blank bitmaps and no content
    kind: "slides", info: { kind: "slides", sourceFormat: "pptx", encrypted: false }, warnings: [], missingFonts: [],
    slideCount: count, slideSize: { w: 720, h: 540 },
    slideInfo: (i) => infos[i] ?? { hidden: false, clickSteps: 0, comments: [] },
    render: async (req) => blankBitmap(Math.ceil(720 * req.scale), Math.ceil(540 * req.scale)),
    links: () => [], textRuns: () => [], hitTest: () => undefined, media: () => [],
    find: async () => [], outline: () => [],
    show: fakeShow(infos),
    dispose: () => undefined,
  };
}

/** A Sheet handle with two tabs (one hidden) and a small grid: a header row and three rows of numbers in columns A-C. */
export function fakeSheet(hiddenRows: readonly number[] = []): SheetHandle {
  // Cell text for the 4 x 3 block: a header row, a label column and numbers
  // Header "Item/Q1/Q2" then rows of integers; every other cell is empty
  const text = (r: number, c: number): string => (r === 0 ? ["Item", "Q1", "Q2"][c] ?? "" : c === 0 ? `Row ${r}` : String(r * 10 + c));
  const cell = (row: number, col: number): CellView => ({ row, col, text: text(row, col), numeric: row > 0 && col > 0, styleId: 0 });
  return {
    kind: "sheet", info: { kind: "sheet", sourceFormat: "xlsx", encrypted: false }, warnings: [], missingFonts: [],
    sheets: [{ name: "Summary", visibility: "visible" }, { name: "Archive", visibility: "hidden" }],
    styles: () => [{ font: { name: "Carlito", size: 11, bold: false, italic: false, underline: "none", strike: false, color: "#000000" }, borders: {}, align: { h: "general", v: "bottom", wrap: false, shrink: false, indent: 0, rotation: 0 }, numFmt: "General" }],
    geometry: () => ({ colWidthsCss: new Float32Array(0), rowHeightsCss: new Float32Array(0), defaultColWidthCss: 64, defaultRowHeightCss: 20, hiddenCols: [], hiddenRows: [...hiddenRows], freeze: { rows: 1, cols: 0 }, merges: [], showGridlines: true, showHeadings: true, rightToLeft: false, zoom: 1, usedRows: 4, usedCols: 3 }),
    // Cells of the 4 x 3 block that fall inside the requested range
    window: (_sheet, range) => {
      const out: CellView[] = [];
      for (let r = range.firstRow; r <= Math.min(range.lastRow, 3); r++) for (let c = range.firstCol; c <= Math.min(range.lastCol, 2); c++) out.push(cell(r, c));
      return out;
    },
    objects: () => ({ charts: [], images: [], comments: [], links: [], sparklines: [], tables: [], autoFilters: [], outline: { rows: [], cols: [] } }),
    cellInfo: (_sheet, row, col) => ({ raw: text(row, col), text: text(row, col), ...(row > 0 && col > 0 ? { formula: `=${row}*10+${col}` } : {}) }),
    // "Q1" matches the header cell; "Row" matches the label of each data row
    find: async (q) => (q === "Q1" ? [{ kind: "cell", sheet: 0, row: 0, col: 1, text: "Q1" }] : q === "Row" ? [1, 2, 3].map((row) => ({ kind: "cell" as const, sheet: 0, row, col: 0, text: `Row ${row}` })) : []),
    outline: () => [{ title: "Summary", level: 1, target: { kind: "sheet", index: 0 }, children: [] }],
    recalc: async () => undefined,
    dispose: () => undefined,
  };
}

/** One text run per line, top to bottom, 12 pt high (what the search tests and scripted handles feed the indexer). */
export function textLines(lines: readonly string[]): TextRun[] {
  // Characters are not measured: search only reads the text and the baseline
  return lines.map((text, i) => ({ rect: { x: 72, y: 72 + i * 16, w: text.length * 6, h: 12 }, text, edgesPt: [] }));
}

/** Hits of `query` in the scripted lines of each page, as the engines report them (one rectangle per match on the line's baseline). */
function findInPages(pages: readonly (readonly string[])[], query: string, opts: FindOptions): FindHit[] {
  // Every line is searched on its own, so a match never spans two lines (like the engines' text runs)
  const hits: FindHit[] = [];
  pages.forEach((lines, index) => {
    lines.forEach((line, row) => {
      // One hit per match, on the line's baseline and as wide as the query
      for (const at of findInText(line, query, opts)) hits.push({ kind: "paged", index, rect: { x: 72 + at * 6, y: 72 + row * 16, w: query.length * 6, h: 12 }, text: line.slice(at, at + query.length) });
    });
  });
  return hits;
}

/** A Word handle whose page `p` holds the lines `pages[p]` (blank pages when a page has none). */
export function scriptedWord(pages: readonly (readonly string[])[], info: Partial<DocumentInfo> = {}): WordHandle {
  // The plain fake with its text runs replaced; everything else (sizes, bitmaps) stays as in `fakeWord`
  return { ...fakeWord(pages.length, info), textRuns: (p) => textLines(pages[p] ?? []), find: async (q, opts) => findInPages(pages, q, opts) };
}

/** What a scripted slide shows. */
export interface ScriptedSlide {
  readonly title?: string;
  readonly lines?: readonly string[];
  readonly notes?: string;
  readonly comments?: readonly string[];
  readonly hidden?: boolean;
}

/** A Slides handle with the given titles, text, notes and comments. */
export function scriptedSlides(slides: readonly ScriptedSlide[]): SlidesHandle {
  // Every other member (rendering, links, show) is the plain fake
  const base = fakeSlides([], {}, slides.length);
  return {
    ...base,
    // Slide info carries title, notes, comments and the hidden flag; the text runs carry the body lines
    slideInfo: (i) => {
      // An unknown index gets an empty slide, like the plain fake
      const slide = slides[i];
      return { ...(slide?.title !== undefined ? { title: slide.title } : {}), ...(slide?.notes !== undefined ? { notes: slide.notes } : {}), hidden: slide?.hidden ?? false, clickSteps: 0, comments: (slide?.comments ?? []).map((text) => ({ text })) };
    },
    textRuns: (i) => textLines(slides[i]?.lines ?? []),
    // The find looks in the body lines of every slide, hidden ones included
    find: async (q, opts) => findInPages(slides.map((sl) => sl.lines ?? []), q, opts),
  };
}

/** What a scripted sheet holds: rows of cell texts (empty string = empty cell). */
export interface ScriptedSheet {
  readonly name: string;
  readonly visibility?: "visible" | "hidden" | "veryHidden";
  readonly rows: readonly (readonly string[])[];
  readonly hiddenRows?: readonly number[];
}

/** A Sheet handle whose tabs hold the given rows. */
export function scriptedSheet(sheets: readonly ScriptedSheet[]): SheetHandle {
  // Everything not scripted (styles, objects, find) is the plain fake
  const base = fakeSheet();
  return {
    ...base,
    sheets: sheets.map((s) => ({ name: s.name, visibility: s.visibility ?? "visible" })),
    // Used area, hidden rows: from the script
    geometry: (sheet) => {
      // Used rows and columns come from the longest script row
      const s = sheets[sheet];
      return { ...base.geometry(0), hiddenRows: [...(s?.hiddenRows ?? [])], usedRows: s?.rows.length ?? 0, usedCols: Math.max(0, ...(s?.rows ?? []).map((r) => r.length)) };
    },
    // The non-empty cells of the requested range
    window: (sheet, range) => {
      // Only cells inside both the script and the requested range exist
      const out: CellView[] = [];
      const rows = sheets[sheet]?.rows ?? [];
      for (let r = range.firstRow; r <= Math.min(range.lastRow, rows.length - 1); r++) {
        const cells = rows[r] ?? [];
        for (let c = range.firstCol; c <= Math.min(range.lastCol, cells.length - 1); c++) {
          // Empty strings are empty cells and are not returned
          const text = cells[c] ?? "";
          if (text !== "") out.push({ row: r, col: c, text, numeric: false, styleId: 0 });
        }
      }
      return out;
    },
    // The find looks in every cell of every tab, in reading order
    find: async (q, opts) => {
      // Sheets, rows and cells in reading order; a cell holds a match when its text does
      const hits: FindHit[] = [];
      sheets.forEach((sheet, si) => sheet.rows.forEach((cells, r) => cells.forEach((text, c) => {
        if (findInText(text, q, opts).length > 0) hits.push({ kind: "cell", sheet: si, row: r, col: c, text });
      })));
      return hits;
    },
  };
}

/** Scripted engine: a factory decides the handle (or error) for each request; every request is recorded. */
export class FakeDocumentEngine implements DocumentEngine {
  readonly engineApiVersion = ENGINE_API_VERSION;
  capabilities: EngineCapabilities = FAKE_CAPABILITIES;
  readonly requests: EngineOpenRequest[] = [];
  readonly fonts: FontFile[] = [];
  disposed = 0;
  /** How many times the viewer asked the engine to give back memory (a test observable for `releaseMemory`). */
  released = 0;
  constructor(private readonly make: (req: EngineOpenRequest) => EngineDocument | Promise<EngineDocument> = () => fakeWord()) {}
  async detect(_head: Uint8Array, name: string): Promise<EngineDetection | undefined> {
    return name.endsWith(".docx") ? { kind: "word", format: "docx", encrypted: false } : undefined;
  }
  async open(req: EngineOpenRequest): Promise<EngineDocument> {
    // Record the request without keeping the password around longer than the test needs
    this.requests.push(req);
    const h = await this.make(req);
    // Count disposals so tests can prove handles are released on close/reload
    const dispose = h.dispose.bind(h);
    return Object.assign(h, { dispose: () => { this.disposed++; dispose(); } });
  }
  async registerFonts(fonts: readonly FontFile[]): Promise<void> { this.fonts.push(...fonts); }
  /** Counts the request; the fake has no caches of its own to drop. */
  releaseMemory(): void { this.released++; }
}

/** Engine factory that demands `password` and reports a wrong one otherwise. */
export function passwordProtected(password: string, make: () => EngineDocument = () => fakeWord()): (req: EngineOpenRequest) => EngineDocument {
  return (req) => {
    // No password: ask; wrong password: say so; right password: open
    if (req.password === undefined) throw new NeedsPasswordError();
    if (req.password !== password) throw new WrongPasswordError();
    return make();
  };
}
