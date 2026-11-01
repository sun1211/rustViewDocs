// Fakes for every interface (convention §12): used by core tests, UI development and E2E (VIEWDOCS_E2E_FAKE_ENGINE).

import type { Bitmap, DocumentInfo, EngineDetection, FontFile, OpenLimits } from "../domain/models.js";
import type { ShowStartOptions, ShowStep, SlideInfo } from "../domain/slides.js";
import { NeedsPasswordError, WrongPasswordError } from "../errors/index.js";
import { limitsFor } from "../formats/limits.js";
import { ENGINE_API_VERSION, type DocumentEngine, type EngineCapabilities, type EngineDocument, type EngineOpenRequest, type SlideShowController, type SlidesHandle, type WordHandle } from "../interfaces/document-engine.js";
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
  readonly reads: string[] = [];
  /** Adds a file and returns its OpenedFile descriptor. */
  add(id: string, name: string, bytes: Uint8Array): OpenedFile {
    this.files.set(id, bytes);
    return { id, name, size: bytes.length };
  }
  async pick(): Promise<readonly OpenedFile[] | undefined> { return undefined; }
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

/** Scripted engine: a factory decides the handle (or error) for each request; every request is recorded. */
export class FakeDocumentEngine implements DocumentEngine {
  readonly engineApiVersion = ENGINE_API_VERSION;
  capabilities: EngineCapabilities = FAKE_CAPABILITIES;
  readonly requests: EngineOpenRequest[] = [];
  readonly fonts: FontFile[] = [];
  disposed = 0;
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
