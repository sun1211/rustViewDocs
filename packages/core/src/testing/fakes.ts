// Fakes for tests and for UI development without a real engine.

import type { Scene } from "../domain/scene.js";
import type { DocumentEngine, DocumentHandle, EngineCapabilities, OpenRequest, SlidesHandle, WordHandle } from "../interfaces/engine.js";
import type { Clock, FileSource, KeyValueStore } from "../interfaces/platform.js";

export class MemoryFileSource implements FileSource {
  private files = new Map<string, { name: string; bytes: Uint8Array }>();
  add(id: string, name: string, bytes: Uint8Array): this { this.files.set(id, { name, bytes }); return this; }
  async size(id: string) { return this.must(id).bytes.length; }
  async read(id: string) { return this.must(id).bytes; }
  name(id: string) { return this.must(id).name; }
  private must(id: string) {
    const f = this.files.get(id);
    if (!f) throw new Error(`no such file ${id}`);
    return f;
  }
}

export class MemoryKeyValueStore implements KeyValueStore {
  readonly data = new Map<string, string>();
  async get(k: string) { return this.data.get(k); }
  async set(k: string, v: string) { this.data.set(k, v); }
}

export const fixedClock = (t = 1_000): Clock => ({ now: () => t });

const blank = (w: number, h: number): Scene => ({ width: w, height: h, background: "#ffffff", items: [] });

export function fakeWord(pages = 3): WordHandle {
  return {
    // A word handle returning blank letter-size pages, enough for service and UI tests
    kind: "word", pageCount: pages,
    pageSize: () => ({ w: 612, h: 792 }),
    renderScene: () => blank(612, 792),
    links: () => [], textRuns: () => [],
    outline: () => [{ title: "Intro", index: 0, level: 1, children: [] }],
    // Deterministic search: only the word "hello" matches
    find: (q) => (q === "hello" ? [{ index: 0, rect: { x: 0, y: 0, w: 10, h: 10 }, text: "hello" }] : []),
    plainText: () => "hello world",
    info: () => ({ kind: "word", warnings: [], missingFonts: [] }),
    dispose() {},
  };
}

export function fakeSlides(hidden: number[] = [], clicks: Record<number, number> = {}, count = 4): SlidesHandle {
  return {
    // A slides handle with configurable hidden slides and click counts
    kind: "slides", slideCount: count, slideSize: { w: 960, h: 540 },
    // Titles are generated so tests can assert outline and hidden-slide behaviour
    slideInfo: (i) => ({ hidden: hidden.includes(i), title: `Slide ${i + 1}` }),
    clickCount: (i) => clicks[i] ?? 0,
    renderScene: () => blank(960, 540),
    links: () => [], textRuns: () => [], hitTest: () => null,
    outline: () => [], find: () => [], plainText: () => "",
    info: () => ({ kind: "slides", warnings: [], missingFonts: [] }),
    dispose() {},
  };
}

export class FakeDocumentEngine implements DocumentEngine {
  capabilities: EngineCapabilities = { kinds: { word: true, sheet: true, slides: true }, bitmap: false, password: true, legacy: false };
  opened: OpenRequest[] = [];
  disposed = 0;
  constructor(private readonly make: (req: OpenRequest) => DocumentHandle | Promise<DocumentHandle> = () => fakeWord()) {}
  async open(req: OpenRequest): Promise<DocumentHandle> {
    // Record every open request so tests can assert what the service sent
    this.opened.push(req);
    const h = await this.make(req);
    // Wrap dispose to count calls: tests verify handles are released on close/reload
    const dispose = h.dispose.bind(h);
    h.dispose = () => { this.disposed++; dispose(); };
    return h;
  }
}
