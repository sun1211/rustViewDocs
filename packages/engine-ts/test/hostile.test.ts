// Hostile input (convention §11.2): limits, malformed containers, deep XML, entity bombs, traversal, huge claims.
import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { CorruptDocumentError, LimitError, ViewDocsError, type SheetHandle } from "@viewdocs/core";
import { parseXml } from "../src/package/xml.js";
import { parseCfb } from "../src/package/cfb.js";
import { decodeImage } from "../src/image/decode.js";
import { parseTrueType } from "../src/fonts/truetype.js";
import { docx, xlsx, zip } from "./fixtures/ooxml.js";
import { cfb } from "./fixtures/binary.js";
import { LIMITS, openBytes } from "./helpers.js";

describe("[F-CORE-03] hostile input", () => {
  it("rejects deep XML without overflowing the stack and never expands DOCTYPE entities", () => {
    // 100k nested elements hit the depth limit; entities stay literal text
    expect(() => parseXml("<a>".repeat(100_000))).toThrow(LimitError);
    expect(parseXml('<!DOCTYPE r [<!ENTITY a "AAAA"><!ENTITY b "&a;&a;">]><r>&b;&amp;</r>').children).toEqual(["&b;&"]);
    for (const bad of ["<a><b></a>", "<a", ""]) expect(() => parseXml(bad)).toThrow(CorruptDocumentError);
  });

  it("enforces ZIP limits (part size, compression ratio, entry count, file size)", async () => {
    // An 8 MiB zero part compresses extremely well: size, ratio and entry limits all trip
    const z = zipSync({ "[Content_Types].xml": strToU8("<x/>"), "word/document.xml": new Uint8Array(8 * 1024 * 1024) });
    const tight = { ...LIMITS };
    const { createTsEngine } = await import("../src/index.js");
    const e = createTsEngine();
    // Each limit is tested on its own
    await expect(e.open({ name: "b.docx", bytes: z, limits: { ...tight, maxPartBytes: 1024 * 1024 } })).rejects.toBeInstanceOf(LimitError);
    await expect(e.open({ name: "b.docx", bytes: z, limits: { ...tight, maxCompressionRatio: 10 } })).rejects.toBeInstanceOf(LimitError);
    await expect(e.open({ name: "b.docx", bytes: z, limits: { ...tight, maxZipEntries: 1 } })).rejects.toBeInstanceOf(LimitError);
    await expect(e.open({ name: "b.docx", bytes: docx(), limits: { ...tight, maxFileBytes: 100 } })).rejects.toBeInstanceOf(LimitError);
  });

  it("turns every truncation of valid files into typed errors only", async () => {
    // Every truncation either opens (unlikely) or fails with a ViewDocsError
    for (const [name, full] of [["a.docx", docx({ paragraphs: 5 })], ["a.xlsx", xlsx()]] as const) {
      for (const cut of [0, 1, 4, 22, 100, Math.floor(full.length / 3), full.length - 30]) {
        try { await openBytes(name, full.slice(0, cut)); } catch (e) { expect(e).toBeInstanceOf(ViewDocsError); }
      }
    }
  });

  it("ignores out-of-grid cells and does not follow relationships outside the package", async () => {
    // A cell far past the grid and an absurd column are dropped
    const sheetXml = '<worksheet><sheetData><row r="9999999"><c r="A9999999"><v>1</v></c></row><row r="1"><c r="ZZZZ1"><v>2</v></c><c r="A1"><v>3</v></c></row></sheetData></worksheet>';
    const h = (await openBytes("a.xlsx", zip({
      "xl/workbook.xml": '<workbook xmlns:r="x"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>',
      "xl/_rels/workbook.xml.rels": '<Relationships><Relationship Id="rId1" Type="http://x/worksheet" Target="worksheets/s.xml"/></Relationships>',
      "xl/worksheets/s.xml": sheetXml,
    }))) as SheetHandle;
    expect(h.geometry(0)).toMatchObject({ usedRows: 1, usedCols: 1 });
    // A relationship escaping the package root falls back to the default part
    const d = await openBytes("a.docx", zip({
      "_rels/.rels": '<Relationships><Relationship Id="rId1" Type="http://x/officeDocument" Target="../../etc/passwd"/></Relationships>',
      "word/document.xml": '<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>hi</w:t></w:r></w:p></w:body></w:document>',
    }));
    expect(d.kind === "word" && d.text()).toBe("hi");
  });

  it("detects broken compound files, looping sector chains and oversized streams", () => {
    // A zero-filled file is not a compound file
    expect(() => parseCfb(new Uint8Array(600), 1e6)).toThrow(CorruptDocumentError);
    const f = cfb({ Big: new Uint8Array(2048) });
    expect(() => parseCfb(f, 1024).stream("Big")).toThrow(LimitError);
    // Make the stream's FAT entry point at itself
    const looped = f.slice();
    looped.set([2, 0, 0, 0], 512 + 2 * 4);
    expect(() => parseCfb(looped, 1e6).stream("Big")).toThrow(CorruptDocumentError);
  });

  // A PNG claiming a gigantic size, a truncated JPEG and a non-font are all refused
  it("refuses images and fonts that claim impossible sizes or are malformed", () => {
    // PNG header claiming 100000 × 100000 pixels
    const png = new Uint8Array(40); png.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 73, 72, 68, 82, 0, 1, 0x86, 0xa0, 0, 1, 0x86, 0xa0, 8, 6]);
    expect(decodeImage(png)).toBeUndefined();
    expect(decodeImage(new Uint8Array([0xff, 0xd8, 0xff, 0xc0, 0, 5]))).toBeUndefined();
    expect(() => parseTrueType(new Uint8Array(64))).toThrow();
  });
});
