// Hostile PDF input (F-PDF-20; convention §11.2, §11.6): crafted and mutated files must end quickly with a typed error or a
// best-effort result. Nothing in a document is executed or fetched. Every case here is a regression test for a limit.
import { deflateSync } from "node:zlib";
import { describe, expect, it } from "vitest";
import { ViewDocsError, type PdfHandle } from "@viewdocs/core";
import { PdfDocument, pdfLimits } from "../src/pdf/document.js";
import { createPdfHandle } from "../src/pdf/handle.js";
import { FontDb } from "../src/fonts/font-db.js";
import { buildPdf, pageWith, simplePdf } from "./fixtures/pdf.js";
import { LIMITS, PACK, engine, openBytes } from "./helpers.js";

const open = async (bytes: Uint8Array): Promise<PdfHandle> => (await openBytes("a.pdf", bytes)) as PdfHandle;
const enc = new TextEncoder();

/** Opens, renders, extracts and searches; any outcome is fine except an untyped error. */
async function exercise(bytes: Uint8Array, limits = LIMITS): Promise<"ok" | string> {
  try {
    // Open, render up to three pages, then touch every other part of the handle (text, links, outline, find)
    const h = (await (await engine()).open({ name: "a.pdf", bytes, limits })) as PdfHandle;
    for (let i = 0; i < Math.min(h.pageCount, 3); i++) { await h.render({ page: i, scale: 0.5 }); h.textRuns(i); h.links(i); }
    h.outline();
    await h.find("a", {});
    h.dispose();
    return "ok";
  } catch (e) {
    // A typed error is a valid, expected outcome; anything else is a bug
    if (e instanceof ViewDocsError) return e.kind;
    throw e;
  }
}

/** Builds a document handle with custom reader limits (the open limits do not carry operator budgets). */
function withLimits(bytes: Uint8Array, over: Partial<ReturnType<typeof pdfLimits>>): PdfHandle {
  const fonts = new FontDb();
  fonts.add(PACK);
  return createPdfHandle(PdfDocument.open(bytes, undefined, { ...pdfLimits(LIMITS), ...over }), { fonts });
}

describe("F-PDF-20 hostile input", () => {
  it("[F-PDF-20] bounds nesting depth in content streams and in objects (no stack overflow)", async () => {
    // 100 000 open brackets in the page content: the page is blank with a warning; in an object: a typed corrupt-document error
    // Deep nesting inside a content stream is caught per page: the page is blank and the document stays usable
    const deepContent = await open(pageWith("[".repeat(100_000) + " 0 g 0 0 10 10 re f"));
    const r = await deepContent.render({ page: 0, scale: 1 });
    expect(r.width).toBe(200);
    expect(deepContent.warnings.some((w) => w.code === "object-not-drawn")).toBe(true);
    // Deep nesting in a file object makes that object unreadable: a typed error (or, if it is not needed, a normal open)
    const deepObject = buildPdf({ 1: "<< /Type /Catalog /Pages 2 0 R /X " + "[".repeat(100_000) + " >>", 2: "<< /Type /Pages /Kids [] /Count 0 >>" }, { root: 1 });
    expect(await exercise(deepObject)).toMatch(/corrupt|ok/);
  });

  it("[F-PDF-20] survives cross-reference loops, absurd subsection counts and bad /Length values", async () => {
    // /Prev points at the section itself; a subsection claims 2 billion entries; a stream says its length is 10^12
    const base = new TextDecoder("latin1").decode(simplePdf());
    // The trailer's /Prev points back at the same cross-reference section
    const prevLoop = base.replace(/trailer\n<< /, (m) => m + `/Prev ${base.lastIndexOf("xref\n0 ")} `);
    expect(await exercise(enc.encode(prevLoop))).toBe("ok");
    // A table subsection claims two billion entries: more than the file can hold, so the table is rejected and rebuilt
    const hugeCount = base.replace("xref\n0 7", "xref\n0 2000000000");
    expect(await exercise(enc.encode(hugeCount))).toBe("ok");
    const badLength = base.replace(/\/Length \d+/, "/Length 999999999999");
    expect(await exercise(enc.encode(badLength))).toBe("ok");
  });

  it("[F-PDF-20] refuses a decompression bomb in a page's content stream and keeps the document open", async () => {
    // 60 MB of spaces compress to ~60 KB; with a 1 MB stream cap the page is blank and the open still succeeds
    // A ~60 KB stream that inflates to 60 MB
    const bomb = Uint8Array.from(deflateSync(new Uint8Array(60 * 1024 * 1024).fill(32)));
    const bytes = buildPdf({ 1: "<< /Type /Catalog /Pages 2 0 R >>", 2: "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", 3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R >>", 4: (c) => c.stream("/Filter /FlateDecode", bomb) }, { root: 1 });
    const h = (await (await engine()).open({ name: "a.pdf", bytes, limits: { ...LIMITS, maxPartBytes: 1024 * 1024 } })) as PdfHandle;
    const b = await h.render({ page: 0, scale: 1 });
    expect(b.width).toBe(100);
    expect(h.warnings.some((w) => w.code === "part-missing")).toBe(true);
  });

  it("[F-PDF-20] checks image dimensions before allocating (a 10^6 × 10^6 image is skipped)", async () => {
    // The pixel cap is checked from /Width × /Height before any buffer exists
    // Timing guard: skipping must not allocate or loop over a million-pixel-side image
    const t0 = Date.now();
    const h = await open(pageWith("q 100 0 0 100 0 0 cm /Im Do Q", "/XObject << /Im 6 0 R >>", { 6: (c) => c.stream("/Type /XObject /Subtype /Image /Width 1000000 /Height 1000000 /BitsPerComponent 8 /ColorSpace /DeviceRGB", new Uint8Array(10)) }));
    await h.render({ page: 0, scale: 1 });
    expect(Date.now() - t0).toBeLessThan(2000);
    expect(h.warnings.some((w) => w.code === "image-skipped")).toBe(true);
  });

  it("[F-PDF-20] caps graphics-state depth, operator count and path size", async () => {
    // 20 000 unmatched q operators; an operator budget of 1 000 stops a longer stream and says so; a 3-million-segment path
    expect(await exercise(pageWith("q ".repeat(20_000) + "0 0 10 10 re f"))).toBe("ok");
    // With the operator budget lowered to 1 000, a 5 000-operator page is stopped and the warning says so
    const h = withLimits(pageWith("0 0 10 10 re f ".repeat(5_000)), { maxOperators: 1_000 });
    await h.render({ page: 0, scale: 1 });
    expect(h.warnings.some((w) => w.code === "object-not-drawn")).toBe(true);
    expect(await exercise(pageWith("0 0 m " + "1 1 l ".repeat(3_000_000) + "S"))).toBe("ok");
  });

  it("[F-PDF-20] stops recursive forms and patterns", async () => {
    // A form that draws itself, and a pattern whose cell uses the pattern: depth limits end the recursion
    const formLoop = pageWith("/Fm Do 1 0 0 rg 0 0 10 10 re f", "/XObject << /Fm 6 0 R >>", { 6: (c) => c.stream("/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /XObject << /Fm 6 0 R >> >>", "/Fm Do 0 0 5 5 re f") });
    expect(await exercise(formLoop)).toBe("ok");
    // A tiling pattern whose cell selects the pattern itself
    const patLoop = pageWith("/Pattern cs /P scn 0 0 100 100 re f", "/Pattern << /P 6 0 R >>", { 6: (c) => c.stream("/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << /Pattern << /P 6 0 R >> >>", "/Pattern cs /P scn 0 0 10 10 re f") });
    expect(await exercise(patLoop)).toBe("ok");
  });

  it("[F-PDF-20] rejects unsupported and malformed encryption with typed errors", async () => {
    // Public-key security is unsupported; an /Encrypt without keys is corrupt; neither crashes
    // Adding an /Encrypt dictionary to an otherwise valid file
    const pubkey = simplePdf().slice();
    const t = new TextDecoder("latin1").decode(pubkey);
    const withEnc = (dict: string): Uint8Array => enc.encode(t.replace("/Root 1 0 R", `/Root 1 0 R /Encrypt << ${dict} >> /ID [<00> <00>]`));
    expect(await exercise(withEnc("/Filter /Adobe.PubSec /V 4 /SubFilter /adbe.pkcs7.s5"))).toBe("unsupported-format");
    const r = await exercise(withEnc("/Filter /Standard /V 2 /R 3 /Length 128 /P -4"));
    expect(["corrupt", "needs-password", "wrong-password"]).toContain(r);
  });

  it("[F-PDF-20] executes and fetches nothing: JavaScript, launch actions, external file specs and XFA are ignored", async () => {
    // The document asks for everything at once; it opens and renders its page, and no link is created from the actions
    // A catalog with JavaScript and launch actions, an XFA form, a page action and a link whose action launches a remote file
    const evil = buildPdf({
      1: "<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (app.alert(1)) >> /AA << /WC << /S /Launch /F (cmd.exe) >> >> /AcroForm << /XFA [(template) 6 0 R] >> >>",
      2: "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
      3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R /Annots [7 0 R] /AA << /O << /S /JavaScript /JS (x) >> >> >>",
      4: (c) => c.stream("", "1 0 0 rg 0 0 50 50 re f"),
      6: (c) => c.stream("", "<xdp:xdp/>"),
      7: "<< /Type /Annot /Subtype /Link /Rect [0 0 100 100] /A << /S /Launch /F << /F (http://evil.example/x.exe) /FS /URL >> >> >>",
    }, { root: 1 });
    const h = await open(evil);
    expect((await h.render({ page: 0, scale: 1 })).width).toBe(100);
    // The launch action produced no link: nothing is offered that could open it
    expect(h.links(0)).toEqual([]);
  });

  it("[F-PDF-20] ends every truncation of a valid file with a result or a typed error", async () => {
    // The same file cut at 40 evenly spaced lengths, with and without encryption
    // Plain, object-stream and encrypted variants, each cut at 40 evenly spaced lengths
    for (const bytes of [simplePdf(), simplePdf({ xref: "objstm" }), simplePdf({ encrypt: { kind: "aesv2", user: "", owner: "o" } })]) {
      for (let k = 1; k <= 40; k++) {
        const cut = Math.floor((bytes.length * k) / 41);
        const r = await exercise(Uint8Array.from(bytes.subarray(0, cut)));
        expect(r === "ok" || typeof r === "string").toBe(true);
      }
    }
  });

  it("[F-PDF-20] survives 300 seeded byte mutations of valid files", async () => {
    // Deterministic fuzz: flip, drop and repeat bytes at pseudo-random places; only typed errors may surface
    let seed = 12345;
    // A fixed-seed linear congruential generator keeps the run reproducible
    const rnd = (): number => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
    const bases = [simplePdf(), simplePdf({ xref: "objstm" }), simplePdf({ encrypt: { kind: "rc4", bits: 128, user: "", owner: "o" } })];
    for (let i = 0; i < 300; i++) {
      let b: number[] = Array.from(bases[i % bases.length]!);
      // Three random edits per iteration: change a byte, delete a byte, or duplicate a byte
      for (let e = 0; e < 3; e++) {
        const at = Math.floor(rnd() * b.length);
        const kind = Math.floor(rnd() * 3);
        if (kind === 0) b[at] = Math.floor(rnd() * 256);
        else if (kind === 1) b = [...b.slice(0, at), ...b.slice(at + 1)];
        else b = [...b.slice(0, at), b[at]!, ...b.slice(at)];
      }
      // One file in five is also cut short at a random point
      const cut = rnd() < 0.2 ? Math.floor(rnd() * b.length) : b.length;
      await exercise(Uint8Array.from(b.slice(0, cut)));
    }
  }, 60_000);
});
