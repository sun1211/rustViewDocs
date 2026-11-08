// PDF reader (F-PDF-01…06): detection, cross-reference forms, repair, filters, encryption, page tree and geometry.
import { deflateSync } from "node:zlib";
import { describe, expect, it } from "vitest";
import { CorruptDocumentError, LimitError, NeedsPasswordError, WrongPasswordError, detectKind, formatForExtension, limitsFor, type PdfHandle } from "@viewdocs/core";
import { PdfDocument, pdfLimits } from "../src/pdf/document.js";
import { decodeStream, inflate, lzwDecode } from "../src/pdf/filters.js";
import { PdfName, PdfStream, type PdfObj } from "../src/pdf/objects.js";
import { Lexer } from "../src/pdf/parser.js";
import { appendRevision, buildPdf, pageWith, simplePdf, type Scheme } from "./fixtures/pdf.js";
import { engine, LIMITS, openBytes } from "./helpers.js";

const enc = new TextEncoder();
const textOf = (h: PdfHandle): string => h.text();
const open = async (name: string, bytes: Uint8Array, password?: string): Promise<PdfHandle> => (await openBytes(name, bytes, password)) as PdfHandle;

describe("F-PDF-01 open and detect", () => {
  it("[F-PDF-01] detects PDFs by content, whatever the extension says", async () => {
    // A renamed file is still a PDF: the %PDF- header decides
    const bytes = simplePdf();
    const d = detectKind(bytes, "report.bin");
    expect(d.kind).toBe("pdf");
    expect(d.format).toBe("pdf");
    expect(d.container).toBe("pdf");
    // The engine's own sniff agrees and reports an unencrypted PDF
    const det = await (await engine()).detect(bytes, "report.bin");
    expect(det).toEqual({ kind: "pdf", format: "pdf", encrypted: false });
  });

  it("[F-PDF-01] accepts junk before the header only when the extension says pdf", () => {
    // Acrobat tolerates up to a KiB of junk before %PDF-; without the extension that is too weak a signal
    const junky = simplePdf({ junk: 100 });
    expect(detectKind(junky, "a.pdf").kind).toBe("pdf");
    expect(detectKind(junky, "a.dat").kind).toBeUndefined();
    // The format matrix lists the extension as openable with password support
    expect(formatForExtension("x.PDF")).toMatchObject({ kind: "pdf", openable: true, password: true });
  });

  it("[F-PDF-01] opens as the pdf kind with title, author and counts", async () => {
    // Info strings are PDF text strings; the counts come from the page tree
    const h = await open("a.pdf", simplePdf());
    expect(h.kind).toBe("pdf");
    expect(h.pageCount).toBe(1);
    expect(h.info).toMatchObject({ kind: "pdf", sourceFormat: "pdf", encrypted: false, title: "Test Title", author: "Test Author" });
    expect(h.warnings).toEqual([]);
  });
});

describe("F-PDF-02 syntax", () => {
  const variants: [string, Parameters<typeof simplePdf>[0]][] = [
    ["classic table", { xref: "table" }], ["xref stream", { xref: "stream" }], ["xref stream with object streams", { xref: "objstm" }], ["junk before the header", { junk: 300 }],
  ];
  for (const [name, o] of variants) {
    it(`[F-PDF-02] opens a file with ${name}`, async () => {
      // Every structural form gives the same page text and no repair warning
      const h = await open("a.pdf", simplePdf(o));
      expect(textOf(h)).toBe("Hello PDF world");
      expect(h.warnings.some((w) => w.code === "repaired")).toBe(false);
    });
  }

  it("[F-PDF-02] follows /Prev through an incremental update", async () => {
    // The update replaces the content stream; the newest definition of object 4 wins
    const base = simplePdf();
    // The appended section lists only object 4 and chains to the original table through /Prev
    const updated = appendRevision(base, { 4: (c) => c.stream("", "BT /F1 24 Tf 72 700 Td (Updated text) Tj ET") }, 1, 7);
    expect(textOf(await open("a.pdf", updated))).toBe("Updated text");
  });

  it("[F-PDF-02] reads a hybrid file: a classic table plus /XRefStm for objects in an object stream", async () => {
    // Objects 1 and 2 (catalog, page tree) live in an object stream listed only by the XRefStm; the table covers the rest
    const parts: string[] = [];
    let pos = 0;
    const out: Uint8Array[] = [];
    const emit = (s: string | Uint8Array): void => { const b = typeof s === "string" ? enc.encode(s) : s; out.push(b); pos += b.length; };
    emit("%PDF-1.5\n");
    const off: Record<number, number> = {};
    const content = "BT /F1 20 Tf 10 100 Td (Hybrid ok) Tj ET";
    off[3] = pos; emit("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n");
    off[4] = pos; emit(`4 0 obj\n<< /Length ${content.length} >>\nstream\n${content}\nendstream\nendobj\n`);
    off[5] = pos; emit("5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n");
    // Objects 1 and 2 are stored inside object stream 6, whose offsets start after the header pairs
    const inner1 = "<< /Type /Catalog /Pages 2 0 R >>", inner2 = "<< /Type /Pages /Kids [3 0 R] /Count 1 >>";
    const head = `1 0 2 ${inner1.length + 1} `;
    const objstm = head + inner1 + "\n" + inner2 + "\n";
    off[6] = pos; emit(`6 0 obj\n<< /Type /ObjStm /N 2 /First ${head.length} /Length ${objstm.length} >>\nstream\n${objstm}\nendstream\nendobj\n`);
    // The cross-reference stream: entries for objects 1 and 2 only (type 2, in stream 6, index 0 and 1)
    // Rows are (type, stream number, index): both entries are type 2, in stream 6, at index 0 and 1
    const rows = Uint8Array.from([2, 6, 0, 0, 2, 6, 0, 1]);
    off[7] = pos;
    emit(`7 0 obj\n<< /Type /XRef /Size 8 /W [1 1 2] /Index [1 2] /Length ${rows.length} >>\nstream\n`);
    emit(rows);
    emit("\nendstream\nendobj\n");
    const tableAt = pos;
    // Objects 1 and 2 are marked free in the table (as hybrid files do for compressed objects); the XRefStm supplies them
    let table = "xref\n0 8\n0000000000 65535 f \n0000000000 65535 f \n0000000000 65535 f \n";
    for (const n of [3, 4, 5, 6, 7]) table += `${String(off[n]).padStart(10, "0")} 00000 n \n`;
    emit(table + `trailer\n<< /Size 8 /Root 1 0 R /XRefStm ${off[7]} >>\nstartxref\n${tableAt}\n%%EOF\n`);
    void parts;
    const bytes = new Uint8Array(pos);
    let o = 0;
    for (const b of out) { bytes.set(b, o); o += b.length; }
    const h = await open("hybrid.pdf", bytes);
    expect(textOf(h)).toBe("Hybrid ok");
    expect(h.warnings.some((w) => w.code === "repaired")).toBe(false);
  });

  it("[F-PDF-02] parses names, strings, numbers and nested containers leniently", () => {
    // Escapes, hex strings, odd numbers and a reference are read as the spec (and Acrobat) read them
    // A name with a #xx escape, a string with parentheses, octal and \n escapes, an odd-length hex string, odd numbers and a reference
    const lex = new Lexer(enc.encode("<< /A#42C (a\\(b\\)\\101\\n) /H <48 65 6C6C6F7> /N [ -.5 +3 --2 4. 1 0 R ] /T true /Z null >>"));
    const d = lex.readObject(true) as ReadonlyMap<string, PdfObj>;
    expect([...d.keys()]).toEqual(["ABC", "H", "N", "T", "Z"]);
    // The name decoded #42 to B; the string decoded its escapes
    const s = d.get("ABC") as { bytes: Uint8Array };
    expect(new TextDecoder().decode(s.bytes)).toBe("a(b)A\n");
    expect(new TextDecoder().decode((d.get("H") as { bytes: Uint8Array }).bytes)).toBe("Hellop");
    const n = d.get("N") as PdfObj[];
    expect(n.slice(0, 4)).toEqual([-0.5, 3, -2, 4]);
    expect(n[4]).toMatchObject({ num: 1, gen: 0 });
    expect(d.get("T")).toBe(true);
    expect(d.get("Z")).toBeUndefined();
  });
});

describe("F-PDF-03 repair", () => {
  const cases: [string, Parameters<typeof simplePdf>[0]][] = [
    ["offsets that point at the wrong bytes", { xref: "badoffsets" }], ["no cross-reference data at all", { xref: "none" }], ["no trailer", { xref: "notrailer" }],
  ];
  for (const [name, o] of cases) {
    it(`[F-PDF-03] rebuilds the table for ${name} and records a repair`, async () => {
      // The page still renders its text; the warning tells the UI the file was damaged
      const h = await open("a.pdf", simplePdf(o));
      expect(textOf(h)).toBe("Hello PDF world");
      expect(h.warnings.find((w) => w.code === "repaired")?.count).toBeGreaterThan(0);
    });
  }

  it("[F-PDF-03] repairs a file cut off before its xref and trailer", async () => {
    // A truncated download: everything after the objects is gone
    const full = simplePdf();
    const text = new TextDecoder("latin1").decode(full);
    const cut = full.subarray(0, text.indexOf("xref\n0 "));
    expect(textOf(await open("a.pdf", Uint8Array.from(cut)))).toBe("Hello PDF world");
  });

  it("[F-PDF-03] repairs object-stream files whose whole tail (xref stream and trailer) is lost", async () => {
    // The catalog sits in an object stream and nothing names it any more: it is found among the compressed objects
    const full = simplePdf({ xref: "objstm" });
    const text = new TextDecoder("latin1").decode(full);
    const xrefObj = text.lastIndexOf("obj\n<< /Type /XRef");
    const cutAt = text.lastIndexOf("\n", xrefObj - 1) + 1;
    expect(textOf(await open("a.pdf", Uint8Array.from(full.subarray(0, cutAt))))).toBe("Hello PDF world");
  });

  it("[F-PDF-03] fails with CorruptDocumentError when there is no catalog at all", async () => {
    // Nothing to show: a typed error, not a crash
    await expect(open("a.pdf", enc.encode("%PDF-1.4\n1 0 obj\n<< /Foo /Bar >>\nendobj\n%%EOF"))).rejects.toBeInstanceOf(CorruptDocumentError);
  });
});

/** A stream object over raw bytes for filter tests. */
const stream = (filters: string[], data: Uint8Array, parms?: ReadonlyMap<string, PdfObj>): PdfStream => {
  const d = new Map<string, PdfObj>([["Filter", filters.map((f) => new PdfName(f))]]);
  if (parms) d.set("DecodeParms", [parms]);
  return new PdfStream(d, data, 1, 0);
};
const id = (o: PdfObj): PdfObj => o;
const run = (s: PdfStream): Uint8Array => decodeStream(s, id, 1 << 20).data;

describe("F-PDF-04 filters", () => {
  it("[F-PDF-04] decodes LZW (the ISO 32000 example), ASCII85, ASCIIHex and RunLength", () => {
    // Known vectors: LZW example of §7.4.4.2; "Man " in ASCII85; "Hello" in hex; a literal run and a repeat run
    expect([...lzwDecode(Uint8Array.from([0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01]), true, 100).data]).toEqual([45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
    expect(new TextDecoder().decode(run(stream(["ASCII85Decode"], enc.encode("<~9jqo^~>"))))).toBe("Man ");
    expect(new TextDecoder().decode(run(stream(["AHx"], enc.encode("48 65 6C6c 6F>"))))).toBe("Hello");
    expect([...run(stream(["RunLengthDecode"], Uint8Array.from([2, 1, 2, 3, 254, 9, 128])))]).toEqual([1, 2, 3, 9, 9, 9]);
  });

  it("[F-PDF-04] undoes PNG and TIFF predictors after Flate", () => {
    // PNG "Up" rows (type 2) and TIFF predictor 2 with four columns of one byte each
    const png = deflateSync(Uint8Array.from([2, 1, 2, 3, 4, 2, 1, 1, 1, 1]));
    const parms = new Map<string, PdfObj>([["Predictor", 12], ["Columns", 4]]);
    expect([...run(stream(["FlateDecode"], Uint8Array.from(png), parms))]).toEqual([1, 2, 3, 4, 2, 3, 4, 5]);
    const tiff = deflateSync(Uint8Array.from([10, 1, 1, 1]));
    expect([...run(stream(["Fl"], Uint8Array.from(tiff), new Map<string, PdfObj>([["Predictor", 2], ["Columns", 4]])))]).toEqual([10, 11, 12, 13]);
  });

  it("[F-PDF-04] keeps what a damaged Flate stream decoded and flags it partial", () => {
    // Cutting the compressed data in the middle still yields the leading bytes
    // Poorly compressible text (a pseudo-random letter sequence) so a 60 % cut still leaves hundreds of decoded bytes
    const text = Array.from({ length: 4000 }, (_, i) => String.fromCharCode(97 + ((i * 7919 + (i >> 3) * 31 + (i % 13) * 5) % 26))).join("");
    const z = Uint8Array.from(deflateSync(enc.encode(text)));
    const r = decodeStream(stream(["FlateDecode"], z.subarray(0, Math.floor(z.length * 0.6))), id, 1 << 20);
    expect(r.partial).toBe(true);
    expect(r.data.length).toBeGreaterThan(100);
    expect(new TextDecoder().decode(r.data).startsWith(text.slice(0, 40))).toBe(true);
    // A stream with a bad zlib header is tried as raw deflate
    expect(inflate(Uint8Array.from(deflateSync(enc.encode("raw"), { }).subarray(2)), 100).data.length).toBe(3);
  });

  it("[F-PDF-04] refuses a decompression bomb before it fills memory", () => {
    // 20 MB of zeros compresses to ~20 KB; the 1 MB cap stops the decoder with a typed error
    const bomb = Uint8Array.from(deflateSync(new Uint8Array(20 * 1024 * 1024)));
    expect(() => decodeStream(stream(["FlateDecode"], bomb), id, 1 << 20)).toThrow(LimitError);
  });

  it("[F-PDF-04] decodes ASCII85 then Flate chains", () => {
    // A two-filter chain is applied in order: ASCII85 text → Flate bytes
    const z = Uint8Array.from(deflateSync(enc.encode("chained")));
    // A tiny ASCII85 encoder for the test: five characters per four bytes, a final partial group shortened
    let a85 = "";
    for (let i = 0; i < z.length; i += 4) {
      const chunk = z.subarray(i, i + 4);
      const n = chunk.length;
      let v = 0;
      for (let k = 0; k < 4; k++) v = v * 256 + (chunk[k] ?? 0);
      let s = "";
      for (let k = 0; k < 5; k++) { s = String.fromCharCode(33 + (v % 85)) + s; v = Math.floor(v / 85); }
      a85 += s.slice(0, n + 1);
    }
    expect(new TextDecoder().decode(run(stream(["ASCII85Decode", "FlateDecode"], enc.encode(a85 + "~>"))))).toBe("chained");
  });
});

const schemes: [string, Scheme][] = [
  ["RC4 40-bit (R2)", { kind: "rc4", bits: 40, user: "", owner: "owner" }],
  ["RC4 128-bit (R3)", { kind: "rc4", bits: 128, user: "", owner: "owner" }],
  ["AES-128 (R4)", { kind: "aesv2", user: "", owner: "owner" }],
  ["AES-256 (R5)", { kind: "aesv3", rev: 5, user: "", owner: "owner" }],
  ["AES-256 (R6)", { kind: "aesv3", rev: 6, user: "", owner: "owner" }],
];

describe("F-PDF-05 encryption", () => {
  for (const [name, s] of schemes) {
    it(`[F-PDF-05] opens ${name} with the empty user password and decrypts text and metadata`, async () => {
      // Strings (the /Info entries) and streams (the page content) are decrypted with their per-object keys
      const h = await open("a.pdf", simplePdf({ encrypt: s }));
      expect(h.info.encrypted).toBe(true);
      expect(h.info.title).toBe("Test Title");
      expect(textOf(h)).toBe("Hello PDF world");
    });
  }

  for (const [name, s] of schemes) {
    it(`[F-PDF-05] asks for the password of ${name}, rejects a wrong one, accepts the user and the owner password`, async () => {
      // The same file with a non-empty user password: NeedsPassword → WrongPassword → success
      const locked: Scheme = { ...s, user: "secret" } as Scheme;
      const bytes = simplePdf({ encrypt: locked });
      await expect(open("a.pdf", bytes)).rejects.toBeInstanceOf(NeedsPasswordError);
      await expect(open("a.pdf", bytes, "nope")).rejects.toBeInstanceOf(WrongPasswordError);
      expect(textOf(await open("a.pdf", bytes, "secret"))).toBe("Hello PDF world");
      expect(textOf(await open("a.pdf", bytes, "owner"))).toBe("Hello PDF world");
    });
  }

  it("[F-PDF-05] decrypts a cross-reference-stream file with AES (strings in object streams are not double-decrypted)", async () => {
    // Object streams are encrypted as a whole; the strings inside them must not be decrypted again
    const h = await open("a.pdf", simplePdf({ encrypt: { kind: "aesv2", user: "", owner: "o" }, xref: "stream" }));
    expect(textOf(h)).toBe("Hello PDF world");
  });
});

describe("F-PDF-06 pages and geometry", () => {
  it("[F-PDF-06] applies /Rotate to the displayed size", async () => {
    // A 200x100 page turned 90° is shown 100 wide and 200 high; 180° keeps the size
    for (const [rot, w, h] of [[0, 200, 100], [90, 100, 200], [180, 200, 100], [270, 100, 200], [45, 200, 100]] as const) {
      const pdf = await open("a.pdf", pageWith("0 0 1 rg 0 0 50 50 re f", "", {}, `/Rotate ${rot}`, "[0 0 200 100]"));
      expect(pdf.pageSize(0)).toEqual({ w, h });
    }
  });

  it("[F-PDF-06] puts the bottom-left corner where the rotation sends it", async () => {
    // A blue square in the user-space bottom-left corner lands in a different display corner for each rotation
    const px = async (rot: number): Promise<string> => {
      const h = await open("a.pdf", pageWith("0 0 1 rg 0 0 40 40 re f", "", {}, `/Rotate ${rot}`, "[0 0 200 100]"));
      const b = await h.render({ page: 0, scale: 1 });
      // A pixel is blue when its blue channel is full and red is empty
      const blue = (x: number, y: number): boolean => { const i = (y * b.width + x) * 4; return b.rgba[i + 2] === 255 && b.rgba[i] === 0; };
      return [blue(5, 5), blue(b.width - 5, 5), blue(5, b.height - 5), blue(b.width - 5, b.height - 5)].map((v) => (v ? "1" : "0")).join("");
    };
    // [top-left, top-right, bottom-left, bottom-right]
    expect(await px(0)).toBe("0010");
    expect(await px(90)).toBe("1000");
    expect(await px(180)).toBe("0100");
    expect(await px(270)).toBe("0001");
  });

  it("[F-PDF-06] uses the crop box, clipped to the media box, and /UserUnit", async () => {
    // CropBox [10 10 110 60] in a 200x100 media box shows 100x50; UserUnit 2 doubles the point size; units below 1 are ignored
    expect((await open("a.pdf", pageWith("", "", {}, "/CropBox [10 10 110 60]", "[0 0 200 100]"))).pageSize(0)).toEqual({ w: 100, h: 50 });
    expect((await open("a.pdf", pageWith("", "", {}, "/UserUnit 2", "[0 0 200 100]"))).pageSize(0)).toEqual({ w: 400, h: 200 });
    expect((await open("a.pdf", pageWith("", "", {}, "/UserUnit 0.5", "[0 0 200 100]"))).pageSize(0)).toEqual({ w: 200, h: 100 });
    // A crop box outside the media box falls back to the media box
    expect((await open("a.pdf", pageWith("", "", {}, "/CropBox [500 500 600 600]", "[0 0 200 100]"))).pageSize(0)).toEqual({ w: 200, h: 100 });
  });

  it("[F-PDF-06] inherits resources and boxes through nested page tree nodes", async () => {
    // Pages → Pages → two leaves; MediaBox and Rotate live on the root node only
    const bytes = buildPdf({
      1: "<< /Type /Catalog /Pages 2 0 R >>",
      2: "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 3 /MediaBox [0 0 300 150] /Rotate 90 >>",
      3: "<< /Type /Pages /Parent 2 0 R /Kids [4 0 R 5 0 R] /Count 2 >>",
      4: "<< /Type /Page /Parent 3 0 R >>",
      5: "<< /Type /Page /Parent 3 0 R /MediaBox [0 0 100 100] /Rotate 0 >>",
      6: "<< /Type /Page /Parent 2 0 R >>",
    }, { root: 1 });
    const h = await open("a.pdf", bytes);
    // Leaves 4 and 6 inherit MediaBox [0 0 300 150] and /Rotate 90 from the root node (shown 150 × 300); leaf 5 overrides both
    expect(h.pageCount).toBe(3);
    expect([0, 1, 2].map((i) => h.pageSize(i))).toEqual([{ w: 150, h: 300 }, { w: 100, h: 100 }, { w: 150, h: 300 }]);
  });

  it("[F-PDF-06] survives a page tree that points at itself and caps the page count", async () => {
    // A node that lists an ancestor as a kid is visited once; maxPages truncates with a warning
    // Node 2 lists itself and page 3 twice among its kids
    const looped = buildPdf({
      1: "<< /Type /Catalog /Pages 2 0 R >>",
      2: "<< /Type /Pages /Kids [2 0 R 3 0 R 3 0 R] /Count 1 >>",
      3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50 50] >>",
    }, { root: 1 });
    expect((await open("a.pdf", looped)).pageCount).toBe(1);
    // Twenty pages with a limit of five: the walk stops at the cap and says so
    const many = buildPdf({
      1: "<< /Type /Catalog /Pages 2 0 R >>",
      2: `<< /Type /Pages /Kids [${Array.from({ length: 20 }, (_, i) => `${i + 3} 0 R`).join(" ")}] /Count 20 >>`,
      ...Object.fromEntries(Array.from({ length: 20 }, (_, i) => [i + 3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50 50] >>"])),
    }, { root: 1 });
    // Only the page cap differs from the usual open limits
    const h = (await (await engine()).open({ name: "a.pdf", bytes: many, limits: { ...LIMITS, maxPages: 5 } })) as PdfHandle;
    expect(h.pageCount).toBe(5);
    expect(h.warnings.some((w) => w.code === "pages-truncated")).toBe(true);
  });

  it("[F-PDF-06] falls back to scanning for page objects when the page tree is missing", async () => {
    // The catalog's /Pages points nowhere; pages are found by their /Type /Page
    const bytes = buildPdf({
      1: "<< /Type /Catalog /Pages 99 0 R >>",
      3: "<< /Type /Page /MediaBox [0 0 120 80] >>",
    }, { root: 1 });
    const h = await open("a.pdf", bytes);
    expect(h.pageSize(0)).toEqual({ w: 120, h: 80 });
  });

  it("[F-PDF-06] reads the reader limits from the open limits", () => {
    // pdfLimits derives named caps from OpenLimits (the page cap follows maxPages)
    const l = pdfLimits(limitsFor("mobile"));
    expect(l.maxPages).toBe(limitsFor("mobile").maxPages);
    expect(l.maxStreamBytes).toBeLessThanOrEqual(256 * 1024 * 1024);
    expect(PdfDocument.open(simplePdf(), undefined, l).objectCount).toBeGreaterThan(3);
  });
});
