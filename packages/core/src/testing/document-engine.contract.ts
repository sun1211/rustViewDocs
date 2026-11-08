// Contract suite every DocumentEngine adapter runs on the same corpus (convention §12, §14).
// Asserts: detection, counts, bitmap size per scale, text content, typed errors, cancellation, dispose, no write API.

import { CancelledError, CorruptDocumentError, NeedsPasswordError, UnsupportedFormatError, ViewDocsError, WrongPasswordError } from "../errors/index.js";
import type { DocumentEngine, EngineDocument } from "../interfaces/document-engine.js";
import { ENGINE_API_VERSION } from "../interfaces/document-engine.js";
import { TEST_LIMITS } from "./fakes.js";
import { caught, type TestApi } from "./test-api.js";

/** One corpus file with what the engine must report for it. */
export interface CorpusFile {
  readonly name: string;
  readonly bytes: Uint8Array;
  readonly kind: "word" | "sheet" | "slides" | "pdf" | "vector" | "design";
  readonly format: string;
  /** Text that must appear in the document. */
  readonly text: string;
  /** Exact page/slide/sheet count when known. */
  readonly count?: number;
  readonly password?: string;
}

/** Names that would indicate a write path on a handle or the engine (convention §11.6 rule 9). */
const WRITE_NAMES = ["save", "write", "export", "setCell", "insert", "delete", "edit", "lock"];

/** Text of a handle (all kinds). */
async function textOf(h: EngineDocument): Promise<string> {
  // Word: whole text; slides: runs of every slide; sheets: every non-empty cell of every sheet's used area
  // Word, PDF and vector documents expose their text directly
  if (h.kind === "word" || h.kind === "pdf" || h.kind === "vector" || h.kind === "design") return h.text();
  if (h.kind === "slides") return Array.from({ length: h.slideCount }, (_, i) => h.textRuns(i).map((r) => r.text).join(" ")).join("\n");
  // Sheets: the first 500x50 cells of every non-empty sheet, tab-separated
  const parts: string[] = [];
  for (let s = 0; s < h.sheets.length; s++) {
    const g = h.geometry(s);
    if (g.usedRows === 0 || g.usedCols === 0) continue;
    parts.push(h.window(s, { firstRow: 0, firstCol: 0, lastRow: Math.min(g.usedRows, 500) - 1, lastCol: Math.min(g.usedCols, 100) - 1 }).map((c) => c.text).join(" "));
  }
  return parts.join("\n");
}

/** Registers the suite. `makeEngine` must return a fresh engine; `corpus` must hold at least one file per kind. */
export function documentEngineContract(t: TestApi, makeEngine: () => DocumentEngine, corpus: readonly CorpusFile[]): void {
  // The caller passes its runner's describe/it/expect so core stays test-framework free
  const { describe, it, expect } = t;
  describe("DocumentEngine contract", () => {
    it("[F-CORE-16] reports the contract version and capabilities", () => {
      // The adapter must implement the version core was built against
      const e = makeEngine();
      expect(e.engineApiVersion).toBe(ENGINE_API_VERSION);
      expect(e.capabilities.word.formats.length + e.capabilities.sheet.formats.length + e.capabilities.slides.formats.length).toBeGreaterThan(0);
    });

    it("[F-CORE-16] exposes no write API", () => {
      // Neither the engine nor its prototype may carry write-like method names
      const e = makeEngine();
      const names = [...Object.keys(e), ...Object.getOwnPropertyNames(Object.getPrototypeOf(e) ?? {})];
      for (const n of names) expect(WRITE_NAMES.some((w) => n.toLowerCase().startsWith(w.toLowerCase()))).toBe(false);
    });

    it("[F-CORE-01] rejects non-documents with UnsupportedFormatError", async () => {
      const err = await caught(() => makeEngine().open({ name: "x.docx", bytes: new TextEncoder().encode("plain text, not a zip"), limits: TEST_LIMITS }));
      expect(err).toBeInstanceOf(UnsupportedFormatError);
    });

    // One block of format tests per corpus file
    for (const f of corpus) {
      describe(`${f.kind} ${f.name}`, () => {
        it("[F-CORE-01] detects the kind and format", async () => {
          // Detection names the kind and the exact source format
          const d = await makeEngine().detect(f.bytes, f.name);
          expect(d?.kind).toBe(f.kind);
          expect(d?.format).toBe(f.format);
        });

        it("[F-CORE-16] opens, reports text and counts, renders at the requested scale", async () => {
          const h = await makeEngine().open({ name: f.name, bytes: f.bytes, limits: TEST_LIMITS, ...(f.password ? { password: f.password } : {}) });
          expect(h.kind).toBe(f.kind);
          // Text content equality: the expected text is part of the document
          expect(await textOf(h)).toContain(f.text);
          // Counts and bitmap size: width = ceil(page width × scale)
          // Kind-specific counts and a bitmap of the promised size
          if (h.kind === "word" || h.kind === "pdf" || h.kind === "vector" || h.kind === "design") {
            if (f.count !== undefined) expect(h.pageCount).toBe(f.count);
            const size = h.pageSize(0);
            const bmp = await h.render({ page: 0, scale: 0.5 });
            expect(bmp.width).toBe(Math.ceil(size.w * 0.5));
            expect(bmp.rgba.length).toBe(bmp.width * bmp.height * 4);
          } else if (h.kind === "slides") {
            if (f.count !== undefined) expect(h.slideCount).toBe(f.count);
            const bmp = await h.render({ slide: 0, scale: 0.5 });
            expect(bmp.width).toBe(Math.ceil(h.slideSize.w * 0.5));
          } else {
            if (f.count !== undefined) expect(h.sheets.length).toBe(f.count);
            expect(h.styles().length).toBeGreaterThan(0);
          }
          // Dispose is idempotent
          h.dispose();
          h.dispose();
        });

        it("[F-CORE-17] honours an aborted signal", async () => {
          // An already-aborted signal cancels before any parsing
          const ac = new AbortController();
          ac.abort();
          const err = await caught(() => makeEngine().open({ name: f.name, bytes: f.bytes, limits: TEST_LIMITS }, ac.signal));
          expect(err).toBeInstanceOf(CancelledError);
        });

        it("[F-CORE-16] fails truncated copies with typed errors only", async () => {
          // Cut at several offsets: every failure must be a ViewDocsError (never a TypeError or RangeError)
          for (const cut of [0, 1, 30, Math.floor(f.bytes.length / 2), f.bytes.length - 10]) {
            const err = await caught(() => makeEngine().open({ name: f.name, bytes: f.bytes.slice(0, Math.max(0, cut)), limits: TEST_LIMITS }));
            if (err !== undefined) expect(err).toBeInstanceOf(ViewDocsError);
          }
        });

        if (f.password) {
          it("[F-WORD-22] asks for the password and rejects a wrong one", async () => {
            // Without a password: NeedsPasswordError; with a wrong one: WrongPasswordError
            const e = makeEngine();
            expect(await caught(() => e.open({ name: f.name, bytes: f.bytes, limits: TEST_LIMITS }))).toBeInstanceOf(NeedsPasswordError);
            expect(await caught(() => e.open({ name: f.name, bytes: f.bytes, limits: TEST_LIMITS, password: `${f.password}x` }))).toBeInstanceOf(WrongPasswordError);
          });
        }
      });
    }

    it("[F-CORE-16] rejects damaged packages with CorruptDocumentError or UnsupportedFormatError", async () => {
      // A ZIP signature followed by garbage
      const bytes = new Uint8Array(64); bytes.set([0x50, 0x4b, 3, 4]);
      const err = await caught(() => makeEngine().open({ name: "a.docx", bytes, limits: TEST_LIMITS }));
      expect(err instanceof CorruptDocumentError || err instanceof UnsupportedFormatError).toBe(true);
    });
  });
}
