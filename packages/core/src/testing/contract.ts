// Contract suite: any DocumentEngine implementation (TypeScript, wasm, napi, mobile) must pass this.
// The test API is injected so core does not depend on a test runner.

import type { DocumentEngine } from "../interfaces/engine.js";

export interface TestApi {
  describe(name: string, fn: () => void): void;
  it(name: string, fn: () => void | Promise<void>): void;
  expect(v: unknown): {
    toBe(x: unknown): void; toBeGreaterThan(n: number): void; toContain(x: unknown): void; toEqual(x: unknown): void;
    toBeTruthy(): void; toBeDefined(): void; toHaveLength(n: number): void;
  } & { rejects: { toMatchObject(x: object): Promise<void> } };
}

export interface ContractFixtures {
  word: { name: string; bytes: Uint8Array; text: string };
  sheet: { name: string; bytes: Uint8Array; text: string };
  slides: { name: string; bytes: Uint8Array; text: string };
}

export function engineContractTests(t: TestApi, makeEngine: () => DocumentEngine, fx: ContractFixtures): void {
  // The test API is injected so core does not depend on any runner
  const { describe, it, expect } = t;
  describe("DocumentEngine contract", () => {
    // Every engine must state what it supports; the app routes work by these flags
    it("declares capabilities", () => {
      const c = makeEngine().capabilities;
      expect(typeof c.bitmap).toBe("boolean");
      expect(c.kinds.word || c.kinds.sheet || c.kinds.slides).toBeTruthy();
    });

    // Plain text must produce a typed UNSUPPORTED_FORMAT error, not a crash or a corrupt-file message
    it("rejects non-Office bytes with a typed error", async () => {
      await expect(makeEngine().open({ name: "x.docx", bytes: new TextEncoder().encode("hello, not a zip") })).rejects.toMatchObject({ code: "UNSUPPORTED_FORMAT" });
    });

    // A half-downloaded file is common in practice: the error must be typed, never a thrown TypeError
    it("rejects truncated zips as corrupt", async () => {
      const cut = fx.word.bytes.slice(0, Math.floor(fx.word.bytes.length / 2));
      await expect(makeEngine().open({ name: "x.docx", bytes: cut })).rejects.toMatchObject({ name: "ViewDocsError" });
    });

    // The OLE signature with no EncryptedPackage stream means an old .doc/.xls/.ppt
    it("reports legacy OLE files", async () => {
      // 8-byte OLE signature followed by zeros is enough for detection
      const ole = new Uint8Array(600);
      ole.set([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
      await expect(makeEngine().open({ name: "old.doc", bytes: ole })).rejects.toMatchObject({ code: "LEGACY_FORMAT" });
    });

    // Word: pages exist, scenes have size and content, text is extractable, bad indexes are typed errors
    if (fx.word) it("opens a word document", async () => {
      // Open through the public contract only; no engine internals are touched
      const h = await makeEngine().open({ name: fx.word.name, bytes: fx.word.bytes });
      if (h.kind !== "word") throw new Error("expected word");
      // Pagination happened and produced at least one page
      expect(h.pageCount).toBeGreaterThan(0);
      const s = await h.renderScene(0);
      expect(s.width).toBeGreaterThan(0);
      expect(s.items.length).toBeGreaterThan(0);
      // Text extraction proves the content (not only the layout) was read
      expect(String(await h.plainText())).toContain(fx.word.text);
      let code: string | undefined;
      // An index past the end must fail with OUT_OF_RANGE (not return undefined)
      try { await h.renderScene(9999); } catch (e) { code = (e as { code?: string }).code; }
      expect(code).toBe("OUT_OF_RANGE");
      // Handles must be disposable without error
      h.dispose();
    });

    // Sheets: tabs exist, a window of cells comes back, text is extractable
    if (fx.sheet) it("opens a spreadsheet", async () => {
      // Open the spreadsheet fixture
      const h = await makeEngine().open({ name: fx.sheet.name, bytes: fx.sheet.bytes });
      if (h.kind !== "sheet") throw new Error("expected sheet");
      // At least one tab is listed
      expect(h.sheets.length).toBeGreaterThan(0);
      // Ask for a window far larger than the data: only non-empty cells may be returned
      const sh = h.sheet(0);
      expect(sh.window(0, 100, 0, 50).length).toBeGreaterThan(0);
      expect(h.plainText()).toContain(fx.sheet.text);
      h.dispose();
    });

    // Slides: slide count, a non-empty scene, extractable text
    if (fx.slides) it("opens a presentation", async () => {
      // Open the presentation fixture
      const h = await makeEngine().open({ name: fx.slides.name, bytes: fx.slides.bytes });
      if (h.kind !== "slides") throw new Error("expected slides");
      // Slides were enumerated
      expect(h.slideCount).toBeGreaterThan(0);
      expect((await h.renderScene(0)).items.length).toBeGreaterThan(0);
      expect(String(await h.plainText())).toContain(fx.slides.text);
      h.dispose();
    });
  });
}
