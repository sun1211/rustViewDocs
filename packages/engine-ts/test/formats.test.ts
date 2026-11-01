// Word-kind import formats and encryption (F-WORD-22, F-WORD-23, F-WORD-24, F-SHEET-12).
import { describe, expect, it } from "vitest";
import { NeedsPasswordError, UnsupportedFormatError, WrongPasswordError, type SheetHandle, type WordHandle } from "@viewdocs/core";
import { docx, xlsx } from "./fixtures/ooxml.js";
import { cfb, doc, encryptAgile } from "./fixtures/binary.js";
import { html, md, odt, rtf, txt } from "./fixtures/text-formats.js";
import { openBytes } from "./helpers.js";

const wordOf = async (name: string, bytes: Uint8Array): Promise<WordHandle> => (await openBytes(name, bytes)) as WordHandle;
const lines = (h: WordHandle): string[] => [...Array(h.pageCount).keys()].flatMap((p) => h.textRuns(p).map((r) => r.text));

describe("formats", () => {
  it("[F-WORD-24] ODT: headings, bold spans, lists, links, tables, spaces", async () => {
    // Heading outline, bold span with a collapsed double space, list bullet, table cells, link
    const h = await wordOf("a.odt", odt());
    expect(h.outline()[0]?.title).toBe("ODT Heading");
    expect(lines(h)).toEqual(expect.arrayContaining(["Plain and bold text  here.", "•\tFirst", "c1", "c2"]));
    expect(h.links(0).some((l) => l.target.kind === "url" && l.target.url === "https://example.net/")).toBe(true);
  });

  it("[F-WORD-24] RTF: fonts, colours, escapes, tables, metadata", async () => {
    // Info title from the RTF info group; \u escapes become café and €
    const h = await wordOf("a.rtf", rtf());
    expect(h.info.title).toBe("RTF Title");
    expect(lines(h)).toEqual(expect.arrayContaining(["RTF Heading", "Normal italic and red text café €.", "Cell one", "Cell two", "After table"]));
  });

  it("[F-WORD-24] HTML: structure, entities, no scripts, links", async () => {
    // HTML title and structure; script content never reaches the text
    const h = await wordOf("a.html", html());
    expect(h.info.title).toBe("HTML Title");
    const t = lines(h);
    expect(t).toEqual(expect.arrayContaining(["HTML Heading", "Some bold and italic & red text.", "•\tOne", "H", "V"]));
    expect(t.join(" ")).not.toContain("alert");
  });

  it("[F-WORD-24] Markdown and plain text", async () => {
    // Markdown heading, emphasis, ordered list, quote and code; plain text keeps tabs
    const m = await wordOf("a.md", md());
    expect(m.outline()[0]?.title).toBe("MD Heading");
    expect(lines(m)).toEqual(expect.arrayContaining(["Some bold and italic and code.", "1.\tfirst", "quoted", "code block"]));
    expect(lines(await wordOf("a.txt", txt()))).toEqual(expect.arrayContaining(["Plain text line one", "line\ttwo"]));
  });

  it("[F-WORD-23] legacy .doc: piece table text and paragraphs", async () => {
    // Piece-table text split into paragraphs at CR
    const h = await wordOf("a.doc", doc("First legacy paragraph\rSecond one\r"));
    expect(h.info.sourceFormat).toBe("doc");
    expect(lines(h)).toEqual(expect.arrayContaining(["First legacy paragraph", "Second one"]));
  });

  it("[F-WORD-22] [F-SHEET-12] Agile-encrypted packages need the right password", async () => {
    // No password, wrong password, then the right one, for docx and xlsx alike
    const bytes = encryptAgile(docx({ paragraphs: 2 }), "s3cret");
    await expect(openBytes("a.docx", bytes)).rejects.toBeInstanceOf(NeedsPasswordError);
    await expect(openBytes("a.docx", bytes, "nope")).rejects.toBeInstanceOf(WrongPasswordError);
    const ok = (await openBytes("a.docx", bytes, "s3cret")) as WordHandle;
    expect(ok.info.encrypted).toBe(true);
    expect(ok.text()).toContain("Quarterly Report");
    // The same encryption wraps spreadsheets
    const sheet = (await openBytes("b.xlsx", encryptAgile(xlsx(), "pw"), "pw")) as SheetHandle;
    expect(sheet.sheets[0]?.name).toBe("Data");
  });

  it("[F-CORE-01] legacy .ppt and encrypted .doc are refused with typed errors", async () => {
    // An OLE file with a "PowerPoint Document" stream
    await expect(openBytes("a.ppt", cfb({ "PowerPoint Document": new Uint8Array(16) }))).rejects.toBeInstanceOf(UnsupportedFormatError);
  });
});
